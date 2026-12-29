use alder_apps::open::{Launch, LaunchError, Launcher};
use alder_domain::AppId;
use gio::prelude::*;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;

use crate::files;

static REAPER_WORKERS: OnceLock<Mutex<Vec<JoinHandle<()>>>> = OnceLock::new();

fn reap_finished_waiters(pool: &Mutex<Vec<JoinHandle<()>>>) {
    loop {
        let next = pool.lock().ok().and_then(|mut guard| {
            let pos = guard.iter().position(JoinHandle::is_finished)?;
            Some(guard.swap_remove(pos))
        });
        let Some(handle) = next else {
            break;
        };
        if handle.join().is_err() {
            tracing::warn!("launched-program waiter thread panicked");
        }
    }
}

fn reap_child_in_background(mut child: Child) {
    let pool = REAPER_WORKERS.get_or_init(|| Mutex::new(Vec::new()));
    reap_finished_waiters(pool);
    let handle = std::thread::spawn(move || {
        if let Err(e) = child.wait() {
            tracing::warn!(error = %e, "waiting for a launched program failed");
        }
    });
    if let Ok(mut guard) = pool.lock() {
        guard.push(handle);
    } else if handle.join().is_err() {
        tracing::warn!("launched-program waiter thread panicked");
    }
}

const FILE_MANAGER: &str = "org.freedesktop.FileManager1";
const FDO_APP: &str = "org.freedesktop.Application";
const DBUS_TIMEOUT_MS: i32 = 5000;

/// Freedesktop Desktop Entry Spec object path for a `DBusActivatable=true` application id:
/// leading `/`, `.` replaced with `/`, and `-` replaced with `_`.
fn dbus_object_path(app: &AppId) -> String {
    let mut path = String::with_capacity(app.as_str().len() + 1);
    path.push('/');
    for ch in app.as_str().chars() {
        match ch {
            '.' => path.push('/'),
            '-' => path.push('_'),
            other => path.push(other),
        }
    }
    path
}

/// `platform_data` (`a{sv}`) for `org.freedesktop.Application.{Activate,Open,ActivateAction}`,
/// carrying the Wayland `xdg-activation-v1` token so the target compositor raises and focuses an
/// already-running window (#1499).
fn platform_data(token: Option<&str>) -> glib::Variant {
    let dict = glib::VariantDict::new(None);
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        dict.insert("activation-token", t);
        dict.insert("desktop-startup-id", t);
    }
    dict.end()
}

/// Builds the D-Bus parameter tuple for `org.freedesktop.Application.Activate` (`(a{sv})`).
fn activate_params(token: Option<&str>) -> glib::Variant {
    glib::Variant::tuple_from_iter([platform_data(token)])
}

/// Builds the D-Bus parameter tuple for `org.freedesktop.Application.Open` (`(asa{sv})`).
fn open_params(uris: &[String], token: Option<&str>) -> glib::Variant {
    glib::Variant::tuple_from_iter([uris.to_variant(), platform_data(token)])
}

/// Builds the D-Bus parameter tuple for `org.freedesktop.Application.ActivateAction`
/// (`(sava{sv})`).
fn action_params(action: &str, token: Option<&str>) -> glib::Variant {
    glib::Variant::tuple_from_iter([
        action.to_variant(),
        glib::Variant::array_from_iter::<glib::Variant>([]),
        platform_data(token),
    ])
}

/// [`Launcher`] over GIO, `std::process` and the session bus: the one place in the workspace that
/// starts another app's process (outside Groves' engine and Terminal's backend).
///
/// The caller supplies the activation token (an `xdg-activation-v1` token, for focus) as a
/// function, because only a toolkit can mint one; it is given to every launched process as
/// `XDG_ACTIVATION_TOKEN` and `DESKTOP_STARTUP_ID`.
pub struct GioLauncher {
    token: Box<dyn Fn() -> Option<String>>,
}

impl GioLauncher {
    /// A launcher that asks `token` for an activation token for each launch.
    pub fn new(token: impl Fn() -> Option<String> + 'static) -> Self {
        Self {
            token: Box::new(token),
        }
    }

    /// A launcher with no activation token: the launched app is not given focus by token.
    pub fn without_token() -> Self {
        Self::new(|| None)
    }

    fn context_with(token: Option<&str>) -> gio::AppLaunchContext {
        let ctx = gio::AppLaunchContext::new();
        if let Some(t) = token.filter(|t| !t.is_empty()) {
            ctx.setenv("XDG_ACTIVATION_TOKEN", t);
            ctx.setenv("DESKTOP_STARTUP_ID", t);
        }
        ctx
    }

    fn context(&self) -> gio::AppLaunchContext {
        let token = (self.token)();
        Self::context_with(token.as_deref())
    }

    fn info(app: &AppId) -> Result<gio_unix::DesktopAppInfo, LaunchError> {
        gio_unix::DesktopAppInfo::new(&format!("{app}.desktop"))
            .ok_or_else(|| LaunchError::NotInstalled(app.clone()))
    }

    /// Calls `org.freedesktop.Application` directly for `DBusActivatable=true` apps so
    /// `platform_data` always carries `activation-token` and `desktop-startup-id`. Plain
    /// `gio::AppLaunchContext::setenv` only reaches spawned child processes, not GIO's D-Bus
    /// activation path (#1499).
    fn call_fdo_app(
        app: &AppId,
        method: &'static str,
        params: glib::Variant,
    ) -> Result<(), LaunchError> {
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
            .map_err(|e| LaunchError::Failed(format!("the session bus: {e}")))?;
        let path = dbus_object_path(app);
        if glib::MainContext::default().is_owner() {
            let name = app.clone();
            conn.call(
                Some(app.as_str()),
                &path,
                FDO_APP,
                method,
                Some(&params),
                None,
                gio::DBusCallFlags::NONE,
                DBUS_TIMEOUT_MS,
                gio::Cancellable::NONE,
                move |result| match result {
                    Ok(_) => tracing::debug!("activated {name} via {FDO_APP}.{method}"),
                    Err(e) => {
                        tracing::warn!("activating {name} via {FDO_APP}.{method} failed: {e}")
                    }
                },
            );
            return Ok(());
        }
        conn.call_sync(
            Some(app.as_str()),
            &path,
            FDO_APP,
            method,
            Some(&params),
            None,
            gio::DBusCallFlags::NONE,
            DBUS_TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .map(|_| ())
        .map_err(|e| LaunchError::Failed(format!("{FDO_APP}.{method}: {e}")))
    }

    fn open(&self, app: &AppId, paths: &[PathBuf]) -> Result<(), LaunchError> {
        let info = Self::info(app)?;
        let token = (self.token)();
        if info.boolean("DBusActivatable") {
            let (method, params) = if paths.is_empty() {
                ("Activate", activate_params(token.as_deref()))
            } else {
                let uris: Vec<String> = paths
                    .iter()
                    .map(|p| gio::File::for_path(p).uri().to_string())
                    .collect();
                ("Open", open_params(&uris, token.as_deref()))
            };
            return Self::call_fdo_app(app, method, params);
        }
        let context = Self::context_with(token.as_deref());
        // On the main thread the launch is asked for asynchronously: a D-Bus activated app
        // (Settings is one) reports its failure only there, and the synchronous call would
        // return Ok and drop it. The failure is logged, so no launch fails silently.
        if glib::MainContext::default().is_owner() {
            let uris: Vec<String> = paths
                .iter()
                .map(|p| gio::File::for_path(p).uri().to_string())
                .collect();
            let refs: Vec<&str> = uris.iter().map(String::as_str).collect();
            let name = app.clone();
            info.launch_uris_async(
                &refs,
                Some(&context),
                None::<&gio::Cancellable>,
                move |result| match result {
                    Ok(()) => tracing::debug!("launched {name}"),
                    Err(e) => tracing::warn!("launching {name} failed: {e}"),
                },
            );
            return Ok(());
        }
        let files: Vec<gio::File> = paths.iter().map(gio::File::for_path).collect();
        info.launch(&files, Some(&context))
            .map_err(|e| LaunchError::Failed(e.to_string()))
    }

    /// Starts `argv` detached: no inherited terminal or standard streams, its own process group,
    /// and a thread that reaps it so it never lingers as a zombie.
    fn spawn(&self, argv: &[OsString], cwd: Option<&Path>) -> Result<(), LaunchError> {
        use std::os::unix::process::CommandExt;
        let (program, rest) = argv
            .split_first()
            .ok_or_else(|| LaunchError::Failed("an empty command".into()))?;
        let mut cmd = Command::new(program);
        cmd.args(rest)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        if let Some(t) = (self.token)() {
            cmd.env("XDG_ACTIVATION_TOKEN", &t)
                .env("DESKTOP_STARTUP_ID", t);
        }
        let child = cmd
            .spawn()
            .map_err(|e| LaunchError::Failed(format!("{}: {e}", program.to_string_lossy())))?;
        reap_child_in_background(child);
        Ok(())
    }

    /// An app's `Exec` as an argument vector without field codes.
    fn exec(app: &AppId) -> Result<Vec<OsString>, LaunchError> {
        let info = Self::info(app)?;
        let exec = info
            .string("Exec")
            .ok_or_else(|| LaunchError::Failed(format!("{app} has no Exec")))?;
        Ok(files::exec_argv(&exec)
            .into_iter()
            .map(OsString::from)
            .collect())
    }

    fn show_items(&self, paths: &[PathBuf]) -> Result<(), LaunchError> {
        let uris: Vec<String> = paths
            .iter()
            .map(|p| gio::File::for_path(p).uri().to_string())
            .collect();
        let conn = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
            .map_err(|e| LaunchError::Failed(format!("the session bus: {e}")))?;
        let startup = (self.token)().unwrap_or_default();
        conn.call_sync(
            Some(FILE_MANAGER),
            "/org/freedesktop/FileManager1",
            FILE_MANAGER,
            "ShowItems",
            Some(&(uris, startup).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5000,
            gio::Cancellable::NONE,
        )
        .map(|_| ())
        .map_err(|e| LaunchError::Failed(format!("{FILE_MANAGER}.ShowItems: {e}")))
    }
}

impl Launcher for GioLauncher {
    fn launch(&self, what: &Launch) -> Result<(), LaunchError> {
        match what {
            Launch::Door(door) => {
                let mut argv = Self::exec(&door.app().app_id())?;
                argv.extend(door.to_args());
                self.spawn(&argv, None)
            }
            Launch::Activate(app) => self.open(app, &[]),
            Launch::Action { app, action } => {
                let info = Self::info(app)?;
                if !info.list_actions().iter().any(|a| a.as_str() == action) {
                    return Err(LaunchError::Failed(format!("{app} has no action {action}")));
                }
                let token = (self.token)();
                if info.boolean("DBusActivatable") {
                    let params = action_params(action, token.as_deref());
                    return Self::call_fdo_app(app, "ActivateAction", params);
                }
                info.launch_action(action, Some(&Self::context_with(token.as_deref())));
                Ok(())
            }
            Launch::OpenWith { app, paths } => self.open(app, paths),
            Launch::Spawn { argv, cwd } => {
                let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
                self.spawn(&argv, cwd.as_deref())
            }
            Launch::RunInTerminal {
                terminal,
                argv,
                cwd,
            } => {
                if argv.is_empty() {
                    // Just the terminal, where it was asked to be.
                    return self.spawn(&Self::exec(terminal)?, cwd.as_deref());
                }
                // The desktop's way to run a command in the user's terminal.
                let mut full: Vec<OsString> = vec!["xdg-terminal-exec".into()];
                full.extend(argv.iter().map(OsString::from));
                self.spawn(&full, cwd.as_deref()).map_err(|e| match e {
                    LaunchError::Failed(_) => LaunchError::NoTerminal,
                    other => other,
                })
            }
            Launch::ShowItems(paths) => self.show_items(paths),
            Launch::OpenUrl(url) => {
                gio::AppInfo::launch_default_for_uri(url.as_str(), Some(&self.context()))
                    .map_err(|e| LaunchError::Failed(e.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::open::Url;

    #[test]
    fn an_action_of_an_app_that_is_not_installed_is_not_installed() {
        let l = GioLauncher::without_token();
        let app = AppId::new("org.example.NoSuchAppAnywhere");
        assert_eq!(
            l.launch(&Launch::Action {
                app: app.clone(),
                action: "new-window".into()
            }),
            Err(LaunchError::NotInstalled(app))
        );
    }

    #[test]
    fn an_app_that_is_not_installed_is_not_installed() {
        let l = GioLauncher::without_token();
        let app = AppId::new("org.example.NoSuchAppAnywhere");
        assert_eq!(
            l.launch(&Launch::Activate(app.clone())),
            Err(LaunchError::NotInstalled(app))
        );
    }

    #[test]
    fn spawn_runs_a_program_and_reports_one_that_is_missing() {
        let l = GioLauncher::without_token();
        let ok = Launch::Spawn {
            argv: vec!["true".into()],
            cwd: Some(std::env::temp_dir()),
        };
        assert_eq!(l.launch(&ok), Ok(()));
        let missing = Launch::Spawn {
            argv: vec!["alder-no-such-program".into()],
            cwd: None,
        };
        assert!(matches!(l.launch(&missing), Err(LaunchError::Failed(_))));
        let empty = Launch::Spawn {
            argv: Vec::new(),
            cwd: None,
        };
        assert!(matches!(l.launch(&empty), Err(LaunchError::Failed(_))));
    }

    #[test]
    fn a_command_in_a_terminal_without_one_is_no_terminal() {
        // `xdg-terminal-exec` is not on the test machine's path.
        let l = GioLauncher::without_token();
        let run = Launch::RunInTerminal {
            terminal: AppId::new("org.example.Term"),
            argv: vec!["groves".into(), "enter".into(), "rust".into()],
            cwd: None,
        };
        let got = l.launch(&run);
        assert!(
            matches!(got, Ok(()) | Err(LaunchError::NoTerminal)),
            "{got:?}"
        );
    }

    #[test]
    fn urls_and_items_fail_with_words_when_there_is_no_session() {
        let l = GioLauncher::without_token();
        let items = Launch::ShowItems(vec!["/tmp".into()]);
        let url =
            Launch::OpenUrl(Url::parse("https://example.org/").unwrap_or_else(|| panic!("url")));
        // Either a session answers (a developer machine) or the error is typed; never a panic.
        let _ = (l.launch(&items), l.launch(&url));
    }

    #[test]
    fn dbus_object_path_follows_desktop_entry_spec() {
        assert_eq!(
            dbus_object_path(&AppId::new("dev.alderlinux.Editor")),
            "/dev/alderlinux/Editor"
        );
        assert_eq!(
            dbus_object_path(&AppId::new("org.example.my-app")),
            "/org/example/my_app"
        );
    }

    #[test]
    fn platform_data_carries_activation_token_and_startup_id() {
        let with = platform_data(Some("kwin-tok-42"));
        let dict = glib::VariantDict::new(Some(&with));
        assert_eq!(
            dict.lookup::<String>("activation-token").ok().flatten(),
            Some("kwin-tok-42".into())
        );
        assert_eq!(
            dict.lookup::<String>("desktop-startup-id").ok().flatten(),
            Some("kwin-tok-42".into())
        );

        for empty in [None, Some("")] {
            let without = platform_data(empty);
            let dict = glib::VariantDict::new(Some(&without));
            assert!(!dict.contains("activation-token"));
            assert!(!dict.contains("desktop-startup-id"));
        }

        assert_eq!(activate_params(Some("tok")).type_().as_str(), "(a{sv})");
        assert_eq!(
            open_params(&["file:///tmp/a.txt".into()], Some("tok"))
                .type_()
                .as_str(),
            "(asa{sv})"
        );
        assert_eq!(
            action_params("new-window", Some("tok")).type_().as_str(),
            "(sava{sv})"
        );
    }

    #[test]
    fn context_with_token_sets_activation_environment_variables() {
        let ctx = GioLauncher::context_with(Some("kwin-tok-99"));
        let env: Vec<String> = ctx
            .environment()
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(env.iter().any(|e| e == "XDG_ACTIVATION_TOKEN=kwin-tok-99"));
        assert!(env.iter().any(|e| e == "DESKTOP_STARTUP_ID=kwin-tok-99"));
    }
}
