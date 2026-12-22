//! The line at the foot of the left panel, read from `os-release(5)`: what the installed image says
//! it is, and nothing it does not say.

/// The value of `key`, unquoted. The last assignment wins, as in a shell.
fn field<'a>(os_release: &'a str, key: &str) -> Option<&'a str> {
    let value = os_release
        .lines()
        .rev()
        .filter_map(|line| line.trim().split_once('='))
        .find_map(|(name, value)| (name == key).then_some(value))?;
    ['"', '\'']
        .iter()
        .find_map(|&q| value.strip_prefix(q)?.strip_suffix(q))
        .or(Some(value))
}

/// The release stage: what `PRETTY_NAME` ends with in brackets ("(development)").
fn stage(os_release: &str) -> Option<&str> {
    let name = field(os_release, "PRETTY_NAME")?;
    let (_, stage) = name.strip_suffix(')')?.rsplit_once('(')?;
    Some(stage.trim()).filter(|s| !s.is_empty())
}

/// "26.12 · development": `VERSION_ID`, then the stage if `PRETTY_NAME` names one. Empty without
/// a `VERSION_ID`, so that no version is made up.
#[must_use]
pub fn version_line(os_release: &str) -> String {
    let Some(version) = field(os_release, "VERSION_ID").filter(|v| !v.is_empty()) else {
        return String::new();
    };
    stage(os_release).map_or_else(
        || version.to_owned(),
        |stage| format!("{version} · {stage}"),
    )
}
