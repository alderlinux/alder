//! `cargo xtask shot`: start a program in a headless Wayland session and write a PNG of its
//! first window. The method and what was measured are in docs/design-parity.md.
//!
//! The session is sway on its headless backend with the pixman renderer (no GPU, no seat),
//! the program draws with GTK's Cairo renderer, and the picture is taken with grim. The window
//! is made fullscreen, so its logical size is exactly `--size`.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const USAGE: &str = "usage: cargo xtask shot --out <png> --size <WxH> [--scale N] [--timeout SECS] [--bus] [--with <cmd>]... [--then <cmd>]... [--layer] [--type <text>] -- <program> [args...]
  --bus          give the session a private D-Bus session bus (needs dbus-daemon)
  --with <cmd>   start <cmd> (split on spaces) before the program, for the whole shot: a fake service
  --then <cmd>   start <cmd> 1.5 s after the program: a second run of a resident app opens it
  --layer        the program draws a layer-shell surface: wait for the picture to change instead of a window
  --type <text>  type <text> with wtype into the focused surface before the picture";

#[derive(Debug, PartialEq)]
pub struct Options {
    pub out: PathBuf,
    pub size: (u32, u32),
    pub scale: u32,
    pub timeout: Duration,
    pub program: Vec<String>,
    pub bus: bool,
    pub with: Vec<Vec<String>>,
    pub then: Vec<Vec<String>>,
    pub layer: bool,
    pub typed: Option<String>,
}

fn words(cmd: &str) -> Vec<String> {
    cmd.split_whitespace().map(String::from).collect()
}

pub fn parse(args: &[String]) -> Result<Options, String> {
    let (mut out, mut size, mut scale, mut timeout) = (None, None, 1, 30);
    let mut it = args.iter();
    let mut program = Vec::new();
    let (mut bus, mut layer, mut typed) = (false, false, None);
    let (mut with, mut then) = (Vec::new(), Vec::new());
    while let Some(a) = it.next() {
        let mut value = |what: &str| {
            it.next()
                .cloned()
                .ok_or(format!("{what} needs a value\n{USAGE}"))
        };
        match a.as_str() {
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--size" => {
                let v = value("--size")?;
                size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .filter(|(w, h)| *w > 0 && *h > 0);
                if size.is_none() {
                    return Err(format!("--size is WxH, got `{v}`"));
                }
            }
            "--scale" => {
                scale = value("--scale")?
                    .parse()
                    .ok()
                    .filter(|s| (1..=4).contains(s))
                    .ok_or("--scale is 1 to 4")?
            }
            "--timeout" => {
                timeout = value("--timeout")?
                    .parse()
                    .map_err(|e| format!("--timeout is seconds: {e}"))?
            }
            "--bus" => bus = true,
            "--layer" => layer = true,
            "--with" => with.push(words(&value("--with")?)),
            "--then" => then.push(words(&value("--then")?)),
            "--type" => typed = Some(value("--type")?),
            "--" => {
                program = it.cloned().collect();
                break;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    if program.is_empty() {
        return Err(format!("no program after `--`\n{USAGE}"));
    }
    Ok(Options {
        out: out.ok_or(format!("--out is required\n{USAGE}"))?,
        size: size.ok_or(format!("--size is required\n{USAGE}"))?,
        scale,
        timeout: Duration::from_secs(timeout),
        program,
        bus,
        with,
        then,
        layer,
        typed,
    })
}

/// The sway configuration: one headless output at the physical size, every window fullscreen.
pub fn sway_config(size: (u32, u32), scale: u32) -> String {
    format!(
        "output * resolution {}x{} scale {scale}\n\
         default_border none\n\
         default_floating_border none\n\
         titlebar_border_thickness 0\n\
         for_window [app_id=\".*\"] fullscreen enable\n",
        size.0 * scale,
        size.1 * scale
    )
}

/// A fontconfig file that sees the system fonts and Alder's own, and nothing the user added.
pub fn fonts_conf(fonts: &Path, cache: &Path) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n<fontconfig>\n\
         <include ignore_missing=\"yes\">/etc/fonts/fonts.conf</include>\n\
         <dir>{}</dir>\n<cachedir>{}</cachedir>\n</fontconfig>\n",
        fonts.display(),
        cache.display()
    )
}

/// Whether a `swaymsg -t get_tree` document holds a window of a Wayland client.
pub fn has_window(tree: &serde_json::Value) -> bool {
    let own = tree.get("type").and_then(|t| t.as_str()) == Some("con")
        && tree.get("app_id").is_some_and(|a| a.is_string());
    own || ["nodes", "floating_nodes"]
        .iter()
        .filter_map(|k| tree.get(k)?.as_array())
        .flatten()
        .any(has_window)
}

struct Session {
    dir: PathBuf,
    children: Vec<Child>,
}

impl Drop for Session {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best-effort cleanup of a throwaway session"
    )]
    fn drop(&mut self) {
        for c in self.children.iter_mut().rev() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn tool(name: &str) -> Result<(), String> {
    Command::new(name)
        .arg("--version")
        .output()
        .map(|_| ())
        .map_err(|e| {
            format!(
                "`{name}` did not start ({e}). `cargo xtask shot` needs sway and grim (on Fedora: \
                 dnf install sway grim); image/vm/dev-build.sh's container has them."
            )
        })
}

fn find(dir: &Path, prefix: &str, suffix: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(suffix))
        })
}

fn wait_for<T>(
    deadline: Instant,
    what: &str,
    mut f: impl FnMut() -> Option<T>,
) -> Result<T, String> {
    loop {
        if let Some(v) = f() {
            return Ok(v);
        }
        if Instant::now() > deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        sleep(Duration::from_millis(100));
    }
}

fn grim(wayland: &str, runtime: &Path, dest: &str) -> Result<Vec<u8>, String> {
    let out = Command::new("grim")
        .env("XDG_RUNTIME_DIR", runtime)
        .env("WAYLAND_DISPLAY", wayland)
        .args(["-t", "png", dest])
        .output()
        .map_err(|e| format!("grim: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "grim failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(out.stdout)
}

pub fn run(args: &[String], root: &Path) -> Result<(), Box<dyn Error>> {
    let o = parse(args)?;
    tool("sway")?;
    tool("grim")?;
    let deadline = Instant::now() + o.timeout;

    let dir = std::env::temp_dir().join(format!("alder-shot-{}", std::process::id()));
    let runtime = dir.join("run");
    fs::create_dir_all(&runtime)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    }
    let mut session = Session {
        dir: dir.clone(),
        children: Vec::new(),
    };
    fs::write(dir.join("sway.conf"), sway_config(o.size, o.scale))?;
    let fonts = root.join("design/fonts");
    fs::write(
        dir.join("fonts.conf"),
        fonts_conf(&fonts, &dir.join("fc-cache")),
    )?;

    let sway = Command::new("sway")
        .arg("--config")
        .arg(dir.join("sway.conf"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("WLR_BACKENDS", "headless")
        .env("WLR_RENDERER", "pixman")
        .env("WLR_LIBINPUT_NO_DEVICES", "1")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env_remove("SWAYSOCK")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start sway: {e}"))?;
    session.children.push(sway);

    let socket = wait_for(deadline, "sway's IPC socket", || {
        find(&runtime, "sway-ipc.", ".sock")
    })?;
    let wayland = wait_for(deadline, "sway's Wayland socket", || {
        fs::read_dir(&runtime).ok()?.flatten().find_map(|e| {
            let n = e.file_name().into_string().ok()?;
            (n.starts_with("wayland-") && !n.ends_with(".lock")).then_some(n)
        })
    })?;

    let bus_address = format!("unix:path={}", runtime.join("bus").display());
    if o.bus {
        tool("dbus-daemon")?;
        let daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork"])
            .arg(format!("--address={bus_address}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start dbus-daemon: {e}"))?;
        session.children.push(daemon);
        wait_for(deadline, "the private session bus", || {
            runtime.join("bus").exists().then_some(())
        })?;
    }
    let env = |c: &mut Command| {
        c.env("XDG_RUNTIME_DIR", &runtime)
            .env("XDG_CONFIG_HOME", dir.join("config"))
            .env("XDG_CACHE_HOME", dir.join("cache"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("WAYLAND_DISPLAY", &wayland)
            .env("GDK_BACKEND", "wayland")
            .env("GSK_RENDERER", "cairo")
            .env("GTK_A11Y", "none")
            .env("NO_AT_BRIDGE", "1")
            .env("GSETTINGS_BACKEND", "keyfile")
            .env("LC_ALL", "C.UTF-8")
            .env("FONTCONFIG_FILE", dir.join("fonts.conf"))
            .env_remove("DISPLAY");
        if o.bus {
            c.env("DBUS_SESSION_BUS_ADDRESS", &bus_address);
        }
    };
    let baseline = if o.layer {
        Some(grim(&wayland, &runtime, "-")?)
    } else {
        None
    };
    for cmd in &o.with {
        let mut c = Command::new(&cmd[0]);
        c.args(&cmd[1..]);
        env(&mut c);
        let child = c
            .spawn()
            .map_err(|e| format!("cannot start `{}`: {e}", cmd[0]))?;
        session.children.push(child);
    }
    if !o.with.is_empty() {
        sleep(Duration::from_millis(500));
    }
    let main_index = session.children.len();
    let mut main = Command::new(&o.program[0]);
    main.args(&o.program[1..]);
    env(&mut main);
    let child = main
        .spawn()
        .map_err(|e| format!("cannot start `{}`: {e}", o.program[0]))?;
    session.children.push(child);

    if !o.then.is_empty() {
        sleep(Duration::from_millis(1500));
    }
    for cmd in &o.then {
        let mut c = Command::new(&cmd[0]);
        c.args(&cmd[1..]);
        env(&mut c);
        let child = c
            .spawn()
            .map_err(|e| format!("cannot start `{}`: {e}", cmd[0]))?;
        session.children.push(child);
    }

    // The first window; or, for a layer-shell surface, a picture that is not the empty output.
    wait_for(
        deadline,
        "the program's first window (does it open one?)",
        || {
            if let Ok(Some(status)) = session.children[main_index].try_wait() {
                return Some(Err(format!(
                    "`{}` exited ({status}) before opening a window",
                    o.program[0]
                )));
            }
            if let Some(empty) = &baseline {
                let now = grim(&wayland, &runtime, "-").ok()?;
                return (&now != empty).then_some(Ok(()));
            }
            let out = Command::new("swaymsg")
                .args(["-s"])
                .arg(&socket)
                .args(["-t", "get_tree"])
                .output()
                .ok()?;
            let tree: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
            has_window(&tree).then_some(Ok(()))
        },
    )??;

    if let Some(text) = &o.typed {
        tool("wtype")?;
        sleep(Duration::from_millis(1000));
        let mut c = Command::new("wtype");
        c.arg(text);
        env(&mut c);
        let status = c.status().map_err(|e| format!("cannot run wtype: {e}"))?;
        if !status.success() {
            return Err(format!("wtype failed ({status})").into());
        }
    }

    // Settled: two pictures 250 ms apart are the same, and at least 500 ms have passed.
    let started = Instant::now();
    let mut last = grim(&wayland, &runtime, "-")?;
    let png = wait_for(deadline, "the window to stop changing", || {
        sleep(Duration::from_millis(250));
        let now = grim(&wayland, &runtime, "-").ok()?;
        if now == last && started.elapsed() > Duration::from_millis(500) {
            Some(now)
        } else {
            last = now;
            None
        }
    })?;
    if let Some(parent) = o.out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(&o.out, &png)?;
    println!(
        "{} ({}x{} px)",
        o.out.display(),
        o.size.0 * o.scale,
        o.size.1 * o.scale
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn parses_everything() {
        let o = parse(&args(
            "--out a.png --size 800x600 --scale 2 -- prog --flag x",
        ))
        .unwrap();
        assert_eq!(o.size, (800, 600));
        assert_eq!(o.scale, 2);
        assert_eq!(o.program, ["prog", "--flag", "x"]);
        assert!(!o.bus && !o.layer && o.with.is_empty() && o.typed.is_none());
    }

    #[test]
    fn parses_the_session_steps() {
        let o = parse(&args(
            "--out a.png --size 800x600 --bus --layer --with fake-groves --with svc --then prog --type rust -- prog",
        ))
        .unwrap();
        assert!(o.bus && o.layer);
        assert_eq!(o.with, [vec!["fake-groves"], vec!["svc"]]);
        assert_eq!(o.then, [vec!["prog"]]);
        assert_eq!(o.typed.as_deref(), Some("rust"));
        assert!(parse(&args("--out a --size 8x6 --type")).is_err());
    }

    #[test]
    fn refuses_what_it_cannot_run() {
        assert!(parse(&args("--out a.png --size 800x600")).is_err());
        assert!(parse(&args("--size 800x600 -- p")).is_err());
        assert!(parse(&args("--out a --size 0x600 -- p")).is_err());
        assert!(parse(&args("--out a --size 8x6 --scale 9 -- p")).is_err());
    }

    #[test]
    fn config_scales_the_output_not_the_window() {
        let c = sway_config((800, 600), 2);
        assert!(c.contains("resolution 1600x1200 scale 2"));
    }

    #[test]
    fn finds_a_window_in_the_tree() {
        let empty = serde_json::json!({"type":"root","nodes":[{"type":"output","nodes":[
            {"type":"workspace","nodes":[],"floating_nodes":[]}]}]});
        assert!(!has_window(&empty));
        let with = serde_json::json!({"type":"root","nodes":[{"type":"output","nodes":[
            {"type":"workspace","nodes":[{"type":"con","app_id":"x","nodes":[]}]}]}]});
        assert!(has_window(&with));
    }
}
