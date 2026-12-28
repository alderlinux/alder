//! The bundled fonts (Inter and JetBrains Mono, SIL Open Font Licence 1.1;
//! the licences are in `data/fonts/`), so the look does not depend on what the
//! host has installed.
//!
//! GTK finds fonts through fontconfig, which has no call to add a font from
//! memory. So the fonts are written once to the user's cache directory and a
//! small fontconfig file, that includes the host's own configuration and adds
//! that directory, is named in `FONTCONFIG_FILE` before GTK starts. In the
//! Flatpak the fonts are also installed to `/app/share/fonts`.

use std::path::{Path, PathBuf};

const INTER: &[u8] = include_bytes!("../../../data/fonts/Inter-Variable.ttf");
const MONO: &[u8] = include_bytes!("../../../data/fonts/JetBrainsMono-Variable.ttf");

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cache")))?;
    Some(base.join("groves").join("fonts"))
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() == u64::try_from(bytes.len()).unwrap_or(0)) {
        return Ok(());
    }
    std::fs::write(path, bytes)
}

/// Make the bundled fonts visible to GTK. Call before GTK is initialised.
/// A failure is reported and leaves the host's fonts in use.
pub fn install() {
    let Some(dir) = cache_dir() else {
        return;
    };
    let result = std::fs::create_dir_all(&dir)
        .and_then(|()| write_if_changed(&dir.join("Inter-Variable.ttf"), INTER))
        .and_then(|()| write_if_changed(&dir.join("JetBrainsMono-Variable.ttf"), MONO))
        .and_then(|()| {
            let conf = format!(
                "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n<fontconfig>\n  \
                 <include ignore_missing=\"yes\">/etc/fonts/fonts.conf</include>\n  <dir>{}</dir>\n</fontconfig>\n",
                dir.display()
            );
            let file = dir.join("fonts.conf");
            std::fs::write(&file, conf)?;
            // SAFETY: called once during startup before GTK or worker threads spawn.
            unsafe {
                std::env::set_var("FONTCONFIG_FILE", &file);
            }
            Ok(())
        });
    if let Err(e) = result {
        tracing::warn!("could not install the bundled fonts: {e}");
    }
}
