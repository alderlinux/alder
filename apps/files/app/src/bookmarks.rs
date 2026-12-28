//! GTK's bookmarks file on disk: where it is, reading it with a look at each target, and
//! changing it. The lines and every edit's rules are the model's (`alder_files_model::bookmarks`).
use std::{io::Write, path::PathBuf};

use alder_files_model::bookmarks::{Bookmark, BookmarkFile};
use libadwaita::glib;

/// `~/.config/gtk-3.0/bookmarks`: the file GTK's Open dialog and GNOME's apps read.
pub fn file() -> PathBuf {
    glib::user_config_dir().join("gtk-3.0").join("bookmarks")
}

/// The file's lines; a file that is not there, or cannot be read, is no bookmarks.
pub fn read() -> BookmarkFile {
    read_at(&file())
}

fn read_at(file: &std::path::Path) -> BookmarkFile {
    match std::fs::read_to_string(file) {
        Ok(text) => BookmarkFile::parse(&text),
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(%error, "cannot read the bookmarks file");
            }
            BookmarkFile::default()
        }
    }
}

/// The bookmarks to show, each with whether its folder is there. Stats the disk: run it off the
/// main thread.
pub fn load() -> Vec<Bookmark> {
    resolve(&read())
}

fn resolve(list: &BookmarkFile) -> Vec<Bookmark> {
    list.resolve(|path| std::path::Path::new(&path.to_string()).is_dir())
}

/// Reads the file afresh, applies `edit`, and writes the result if it changed, by writing a
/// sibling and renaming it over the file so no reader sees half of it. Reading afresh means a
/// bookmark another program added a moment ago is kept.
pub fn change(edit: impl FnOnce(&mut BookmarkFile) -> bool) -> std::io::Result<bool> {
    change_at(&file(), edit)
}

fn change_at(
    target: &std::path::Path,
    edit: impl FnOnce(&mut BookmarkFile) -> bool,
) -> std::io::Result<bool> {
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let mut list = read_at(target);
    if !edit(&mut list) {
        return Ok(false);
    }
    let dir = target
        .parent()
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&dir)?;
    let pid = std::process::id();
    let mut attempt = 0u32;
    let (temp_path, mut file) = loop {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!(".bookmarks.tmp.{pid}.{seq}"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && attempt < 32 => {
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    };
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(list.render().as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp_path, target)
    })();
    if let Err(err) = write_res {
        if let Err(cleanup) = std::fs::remove_file(&temp_path) {
            tracing::debug!(error = %cleanup, "could not remove temporary bookmarks file");
        }
        return Err(err);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_fileops::Path;

    type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn a_missing_file_is_no_bookmarks_and_the_first_add_creates_it() -> Result {
        let home = tempfile::tempdir()?;
        let file = home.path().join(".config/gtk-3.0/bookmarks");
        assert_eq!(read_at(&file), BookmarkFile::default());
        let folder = Path::parse(home.path().to_str().ok_or("utf-8")?)?;
        assert!(change_at(&file, |f| f.add(&folder))?);
        assert!(!change_at(&file, |f| f.add(&folder))?);
        let text = std::fs::read_to_string(&file)?;
        assert!(
            text.starts_with("file:///") && text.ends_with('\n'),
            "{text}"
        );
        assert!(!resolve(&read_at(&file))[0].missing);
        Ok(())
    }

    #[test]
    fn an_edit_keeps_what_another_program_wrote_and_a_removal_stays() -> Result {
        let home = tempfile::tempdir()?;
        let file = home.path().join("bookmarks");
        let gone = home.path().join("unplugged");
        std::fs::write(
            &file,
            format!("sftp://pi.local/x Pi\nfile://{} Stick\n", gone.display()),
        )?;
        let marks = resolve(&read_at(&file));
        assert_eq!(
            (marks.len(), marks[0].missing, marks[0].title.as_str()),
            (1, true, "Stick")
        );
        // Another program adds a line between Files' read and its write: both survive.
        std::fs::write(
            &file,
            format!(
                "sftp://pi.local/x Pi\nfile://{} Stick\nfile:///usr Usr\n",
                gone.display()
            ),
        )?;
        let uri = marks[0].uri.clone();
        assert!(change_at(&file, |f| f.rename(&uri, "Kingston"))?);
        assert!(change_at(&file, |f| f.remove(&uri))?);
        assert_eq!(
            std::fs::read_to_string(&file)?,
            "sftp://pi.local/x Pi\nfile:///usr Usr\n"
        );
        assert!(!resolve(&read_at(&file))[0].missing);
        Ok(())
    }
}
