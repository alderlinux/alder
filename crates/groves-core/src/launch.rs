//! Choosing a terminal and building the VS Code request, as pure functions.
//! The engine supplies what is installed and spawns the result.

/// Terminals Groves knows, in order of preference after `xdg-terminal-exec`,
/// with the argument that introduces a command. Ghostty leads: it is Alder's.
pub const TERMINALS: [(&str, &[&str]); 11] = [
    ("ghostty", &["-e"]),
    ("kgx", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("xfce4-terminal", &["-x"]),
    ("alacritty", &["-e"]),
    ("kitty", &[]),
    ("foot", &[]),
    ("wezterm", &["start", "--"]),
    ("tilix", &["-e"]),
    ("xterm", &["-e"]),
];

/// The command line that opens `argv` in a host terminal: Ghostty if
/// present, otherwise `xdg-terminal-exec`, otherwise the first terminal of
/// the table that is installed. `None` when nothing is found.
#[must_use]
pub fn terminal_command(installed: &dyn Fn(&str) -> bool, argv: &[String]) -> Option<Vec<String>> {
    let (name, flags): (&str, &[&str]) = if installed("ghostty") {
        ("ghostty", &["-e"])
    } else if installed("xdg-terminal-exec") {
        ("xdg-terminal-exec", &[])
    } else {
        *TERMINALS.iter().find(|(n, _)| installed(n))?
    };
    let mut cmd = vec![name.to_owned()];
    cmd.extend(flags.iter().map(|f| (*f).to_owned()));
    cmd.extend(argv.iter().cloned());
    Some(cmd)
}

/// `vscode-remote://attached-container+<hex>/<path>`: VS Code attached to a
/// running container. The hex is the container name wrapped as JSON, without the leading slash
/// Docker reports: Podman does not know a container by `/name`, Docker takes both (#308).
/// Best effort: two encodings circulate (RFC, "Not verified").
#[must_use]
pub fn vscode_folder_uri(container: &str, folder: &str) -> String {
    let json = format!("{{\"containerName\":\"{container}\"}}");
    let mut hex = String::new();
    for b in json.bytes() {
        hex.push_str(&format!("{b:02x}"));
    }
    format!("vscode-remote://attached-container+{hex}{folder}")
}

/// The same folder as a link the desktop can hand to VS Code when the `code`
/// command is not on the path (a Flatpak or Snap install registers the
/// `vscode://` scheme). Best effort, like [`vscode_folder_uri`].
#[must_use]
pub fn vscode_link(container: &str, folder: &str) -> String {
    let uri = vscode_folder_uri(container, folder);
    uri.replacen("vscode-remote://", "vscode://vscode-remote/", 1)
}
