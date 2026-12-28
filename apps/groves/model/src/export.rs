//! Exporting apps and commands from a grove to the host: reading the grove's
//! desktop files, writing the host's entry for the app (carrying the grove's
//! name in a key of its own), and the wrapper for a command. All text in,
//! text out; the engine reads and writes the files.

/// A graphical app found in a grove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The desktop file's name without `.desktop`, e.g. `org.gnome.Hotspot`.
    pub id: String,
    /// `Name`.
    pub name: String,
    /// `Comment`, or empty.
    pub comment: String,
    /// `Exec`, as written (field codes included).
    pub exec: String,
    /// `Icon`, or empty.
    pub icon: String,
    /// `Terminal=true`.
    pub terminal: bool,
}

/// Parse the `[Desktop Entry]` group of one desktop file. `None` for a file
/// that is not a visible application.
#[must_use]
pub fn parse_desktop(id: &str, text: &str) -> Option<App> {
    let mut in_main = false;
    let (mut name, mut comment, mut exec, mut icon) = (None, String::new(), None, String::new());
    let (mut hidden, mut terminal, mut is_app) = (false, false, false);
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        // Keys with a locale (`Name[de]`) are not the plain one.
        match key.trim() {
            "Type" => is_app = value == "Application",
            "Name" => name = Some(value.to_owned()),
            "Comment" => comment = value.to_owned(),
            "Exec" => exec = Some(value.to_owned()),
            "Icon" => icon = value.to_owned(),
            "NoDisplay" | "Hidden" => hidden |= value.eq_ignore_ascii_case("true"),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if !is_app || hidden {
        return None;
    }
    Some(App {
        id: id.to_owned(),
        name: name?,
        comment,
        exec: exec?,
        icon,
        terminal,
    })
}

/// Split the concatenated output of the listing script: each file is preceded
/// by a line `=== <file name>`.
#[must_use]
pub fn parse_listing(text: &str) -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    let mut current: Option<(String, String)> = None;
    let flush = |cur: &mut Option<(String, String)>, apps: &mut Vec<App>| {
        if let Some((file, body)) = cur.take() {
            let id = file.strip_suffix(".desktop").unwrap_or(&file);
            if let Some(app) = parse_desktop(id, &body) {
                apps.push(app);
            }
        }
    };
    for line in text.lines() {
        if let Some(file) = line.strip_prefix("=== ") {
            flush(&mut current, &mut apps);
            current = Some((file.trim().to_owned(), String::new()));
        } else if let Some((_, body)) = current.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    flush(&mut current, &mut apps);
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.id == b.id);
    apps
}

/// The shell script that prints every visible desktop file of a grove.
pub const LIST_SCRIPT: &str = "for f in /usr/share/applications/*.desktop; do [ -f \"$f\" ] && { echo \"=== ${f##*/}\"; cat \"$f\"; }; done";

/// Remove the desktop file field codes (`%f`, `%U`...) from an `Exec` line;
/// `%%` becomes `%`.
#[must_use]
pub fn strip_field_codes(exec: &str) -> String {
    let mut out = String::new();
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.next() == Some('%') {
            out.push('%');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Quote one word for a desktop file `Exec` line (the Desktop Entry
/// specification's double-quote rules).
fn exec_quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@+,".contains(c));
    if plain {
        return word.to_owned();
    }
    let mut q = String::from("\"");
    for c in word.chars() {
        if "\"`$\\".contains(c) {
            q.push('\\');
        }
        q.push(c);
    }
    q.push('"');
    q
}

/// How the host starts Groves' `run` command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Runner {
    /// `groves` is a program the host can run, at this path.
    Program(String),
    /// Through Flatpak.
    Flatpak,
}

impl Runner {
    fn words(&self) -> Vec<String> {
        match self {
            Self::Program(p) => vec![p.clone()],
            Self::Flatpak => [
                "flatpak",
                "run",
                "--command=groves",
                "dev.alderlinux.Groves",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        }
    }
}

/// The desktop file name Groves gives an exported app.
#[must_use]
pub fn host_file_name(grove: &str, app_id: &str) -> String {
    format!("dev.alderlinux.groves.{grove}.{app_id}.desktop")
}

/// The icon name the exported entry uses (the file is copied to the host).
#[must_use]
pub fn host_icon_name(grove: &str, icon: &str) -> String {
    format!("dev.alderlinux.groves.{grove}.{icon}")
}

/// The host's desktop entry for an app of a grove. `has_icon` says whether
/// its icon was copied (otherwise the entry has none).
#[must_use]
pub fn host_entry(grove: &str, app: &App, runner: &Runner, has_icon: bool) -> String {
    let mut words = runner.words();
    words.extend(["run".to_owned(), grove.to_owned(), "--".to_owned()]);
    let inner = strip_field_codes(&app.exec);
    // `sh -c` keeps the app's own quoting and arguments exactly as its file wrote them.
    words.extend(["sh".to_owned(), "-c".to_owned(), format!("exec {inner}")]);
    let exec: Vec<String> = words.iter().map(|w| exec_quote(w)).collect();
    let mut t = String::new();
    t.push_str("[Desktop Entry]\nType=Application\n");
    t.push_str(&format!("Name={} (on {grove})\n", app.name));
    if !app.comment.is_empty() {
        t.push_str(&format!("Comment={}\n", app.comment));
    }
    t.push_str(&format!("Exec={}\n", exec.join(" ")));
    if has_icon {
        t.push_str(&format!("Icon={}\n", host_icon_name(grove, &app.icon)));
    }
    t.push_str(&format!("Terminal={}\n", app.terminal));
    t.push_str("Categories=Development;\n");
    t.push_str(&format!(
        "X-Groves-Grove={grove}\nX-Groves-App={}\n",
        app.id
    ));
    t.push_str("X-Groves-Exported=true\n");
    t
}

/// What an exported entry on the host says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    /// The grove it runs in.
    pub grove: String,
    /// The app's id in the grove.
    pub app_id: String,
    /// Its name, without the " (on grove)" suffix.
    pub name: String,
    /// The icon name written, or empty.
    pub icon: String,
}

/// Read a host desktop file back; `None` unless Groves wrote it.
#[must_use]
pub fn parse_exported(text: &str) -> Option<Exported> {
    let (mut grove, mut app_id, mut name, mut icon, mut ours) =
        (None, None, None, String::new(), false);
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "X-Groves-Grove" => grove = Some(v.trim().to_owned()),
            "X-Groves-App" => app_id = Some(v.trim().to_owned()),
            "X-Groves-Exported" => ours = v.trim() == "true",
            "Name" => name = Some(v.trim().to_owned()),
            "Icon" => icon = v.trim().to_owned(),
            _ => {}
        }
    }
    if !ours {
        return None;
    }
    let grove = grove?;
    let name = name?;
    let app_id = app_id?;
    // These become part of a file name: never a path.
    if [&grove, &app_id]
        .iter()
        .any(|v| v.contains('/') || v.is_empty())
    {
        return None;
    }
    let suffix = format!(" (on {grove})");
    Some(Exported {
        name: name.strip_suffix(&suffix).unwrap_or(&name).to_owned(),
        app_id,
        icon,
        grove,
    })
}

/// First line of a wrapper script written for a command.
pub const WRAPPER_MARK: &str = "# Exported by Groves";

/// Why a command name was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadCommand {
    /// Empty.
    Empty,
    /// Not a plain file name (a path, a space, a quote...).
    NotAName,
}

/// A command name is a plain file name: it becomes `~/.local/bin/<name>`.
///
/// # Errors
///
/// [`BadCommand`] says what is wrong.
pub fn check_command(name: &str) -> Result<(), BadCommand> {
    if name.is_empty() {
        return Err(BadCommand::Empty);
    }
    let ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c))
        && !name.starts_with('.')
        && !name.starts_with('-');
    if ok {
        Ok(())
    } else {
        Err(BadCommand::NotAName)
    }
}

/// The wrapper script for a command of a grove.
#[must_use]
pub fn wrapper_script(grove: &str, command: &str, runner: &Runner) -> String {
    let mut words = runner.words();
    words.extend(["run".to_owned(), grove.to_owned(), "--".to_owned()]);
    words.push(command.to_owned());
    let sh: Vec<String> = words.iter().map(|w| sh_quote(w)).collect();
    format!(
        "#!/bin/sh\n{WRAPPER_MARK}: grove={grove} command={command}\nexec {} \"$@\"\n",
        sh.join(" ")
    )
}

fn sh_quote(word: &str) -> String {
    if !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:@+,".contains(c))
    {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// Read a wrapper back: `(grove, command)`; `None` unless Groves wrote it.
#[must_use]
pub fn parse_wrapper(text: &str) -> Option<(String, String)> {
    let line = text.lines().nth(1)?;
    let rest = line.strip_prefix(WRAPPER_MARK)?.strip_prefix(": grove=")?;
    let (grove, command) = rest.split_once(" command=")?;
    Some((grove.to_owned(), command.to_owned()))
}
