use crate::error::EngineError;
use crate::paths::Paths;
use groves_core::definition::{Definition, DefinitionFile};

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
