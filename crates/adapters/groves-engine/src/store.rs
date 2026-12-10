use crate::error::EngineError;
use crate::paths::Paths;
use groves_core::definition::{Definition, DefinitionFile};
use groves_core::history::{parse_log, render_line, Entry};

/// Read the definition file; a missing file is an empty list.
///
/// # Errors
///
/// [`EngineError::Definition`] if the file is corrupt or from a newer Groves;
/// [`EngineError::Io`] if it cannot be read.
pub fn load_definitions(paths: &Paths) -> Result<Vec<Definition>, EngineError> {
    let path = paths.definitions();
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(DefinitionFile::parse(&text)?.groves),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(EngineError::io(format!("reading {}", path.display()), e)),
    }
}

/// The id of the grove that new terminal tabs open in, if one was chosen.
/// A missing or unreadable file means "none".
#[must_use]
pub fn load_default(paths: &Paths) -> Option<String> {
    let text = std::fs::read_to_string(paths.default_grove()).ok()?;
    let id = text.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// Remember (or, with `None`, forget) the default grove.
///
/// # Errors
///
/// [`EngineError::Io`] when the file cannot be written or removed.
pub fn save_default(paths: &Paths, id: Option<&str>) -> Result<(), EngineError> {
    let path = paths.default_grove();
    match id {
        Some(id) => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)
                    .map_err(|e| EngineError::io(format!("creating {}", dir.display()), e))?;
            }
            std::fs::write(&path, format!("{id}\n"))
                .map_err(|e| EngineError::io(format!("writing {}", path.display()), e))
        }
        None => match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(EngineError::io(format!("removing {}", path.display()), e)),
        },
    }
}

/// Write the definition file atomically (temp file, then rename).
///
/// # Errors
///
/// [`EngineError::Io`] when it cannot be written.
pub fn save_definitions(paths: &Paths, groves: &[Definition]) -> Result<(), EngineError> {
    let path = paths.definitions();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| EngineError::io(format!("creating {}", dir.display()), e))?;
    }
    let file = DefinitionFile {
        version: DefinitionFile::VERSION,
        groves: groves.to_vec(),
    };
    let text = file.render()?;
    let tmp = path.with_extension("json.new");
    std::fs::write(&tmp, text)
        .map_err(|e| EngineError::io(format!("writing {}", tmp.display()), e))?;
    std::fs::rename(&tmp, &path)
        .map_err(|e| EngineError::io(format!("replacing {}", path.display()), e))
}

/// Append one entry to a grove's history (`<config>/history/<id>.jsonl`).
///
/// # Errors
///
/// [`EngineError::Io`] when the log cannot be written.
pub fn append_history(paths: &Paths, id: &str, entry: &Entry) -> Result<(), EngineError> {
    use std::io::Write;
    let path = paths.history(id);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| EngineError::io(format!("creating {}", dir.display()), e))?;
    }
    let line = render_line(entry).map_err(|e| EngineError::io("rendering history", e.into()))?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| f.write_all(line.as_bytes()))
        .map_err(|e| EngineError::io(format!("writing {}", path.display()), e))
}

/// A grove's history, newest first; a missing log is empty.
#[must_use]
pub fn load_history(paths: &Paths, id: &str) -> Vec<Entry> {
    std::fs::read_to_string(paths.history(id)).map_or_else(|_| Vec::new(), |t| parse_log(&t))
}

/// Forget a deleted grove's history.
pub fn forget_history(paths: &Paths, id: &str) {
    if let Err(e) = std::fs::remove_file(paths.history(id)) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("could not remove the history of {id}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use groves_core::history::Kind;

    fn paths() -> (Paths, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("groves-store-{}", std::process::id()));
        (
            Paths {
                data_dir: root.join("data"),
                host_data_dir: root.join("data"),
                config_dir: root.join("config"),
                home: root.join("home"),
            },
            root,
        )
    }

    #[test]
    fn the_default_grove_survives_a_restart() {
        let (p, root) = paths();
        assert_eq!(load_default(&p), None);
        save_default(&p, Some("abc")).unwrap();
        assert_eq!(load_default(&p).as_deref(), Some("abc"));
        save_default(&p, None).unwrap();
        assert_eq!(load_default(&p), None);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn history_is_appended_read_back_newest_first_and_forgotten() {
        let (p, root) = paths();
        for (at, kind) in [(1, Kind::Reset), (3, Kind::LimitsChanged), (2, Kind::Reset)] {
            append_history(&p, "g1", &Entry { at, kind }).unwrap();
        }
        let h = load_history(&p, "g1");
        assert_eq!(h.iter().map(|e| e.at).collect::<Vec<_>>(), [3, 2, 1]);
        assert!(load_history(&p, "other").is_empty());
        forget_history(&p, "g1");
        assert!(load_history(&p, "g1").is_empty());
        std::fs::remove_dir_all(root).ok();
    }
}
