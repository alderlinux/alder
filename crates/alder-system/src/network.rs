//! What NetworkManager offers no D-Bus call for: importing a VPN file, which its editor plugins
//! do, through `nmcli`.

use std::path::Path;
use std::process::Command;

/// The `nmcli` connection type of a VPN file, from its name: `.ovpn` is OpenVPN's and `.conf`
/// WireGuard's.
pub fn vpn_file_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "ovpn" => Some("openvpn"),
        "conf" => Some("wireguard"),
        _ => None,
    }
}

/// Imports a VPN file as a connection profile. The error is what `nmcli` said.
pub fn import_vpn(path: &Path) -> Result<(), String> {
    let kind =
        vpn_file_type(path).ok_or("Only .ovpn and WireGuard .conf files can be imported.")?;
    let out = Command::new("nmcli")
        .args(["connection", "import", "type", kind, "file"])
        .arg(path)
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map_err(|e| format!("nmcli did not run: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let line = said.lines().next().unwrap_or("no reason given").trim();
    Err(line.trim_start_matches("Error: ").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_name_picks_the_importer() {
        assert_eq!(vpn_file_type(Path::new("a/work.ovpn")), Some("openvpn"));
        assert_eq!(vpn_file_type(Path::new("wg0.CONF")), Some("wireguard"));
        assert_eq!(vpn_file_type(Path::new("notes.txt")), None);
        assert_eq!(vpn_file_type(Path::new("conf")), None);
    }
}
