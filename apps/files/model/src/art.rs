//! How a file looks, read from its name alone: the glyph, tint and tag of mockups `15` and `15b`.

/// What a name says the file is. `Unknown` when it says nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Plain text and documents.
    Text,
    /// Markdown.
    Markdown,
    /// Source code and configuration.
    Code,
    /// A PDF.
    Pdf,
    /// A picture.
    Image,
    /// Sound.
    Audio,
    /// Film.
    Video,
    /// An archive.
    Archive,
    /// A spreadsheet or table.
    Spreadsheet,
    /// A log.
    Log,
    /// Anything else.
    Unknown,
}

impl Family {
    /// The Lucide name of the family's glyph, from `design/icons.toml`.
    #[must_use]
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Text | Self::Markdown | Self::Pdf => "file-text",
            Self::Code => "file-code",
            Self::Image => "image",
            Self::Audio => "music",
            Self::Video => "video",
            Self::Archive => "file-archive",
            Self::Spreadsheet => "file-spreadsheet",
            Self::Log => "scroll-text",
            Self::Unknown => "file",
        }
    }
}

/// A colour role for a glyph and its tag. The window looks it up in the tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    /// Rust, TOML and markup.
    Copper,
    /// Markdown.
    Heather,
    /// Pictures and stylesheets.
    Fen,
    /// Archives and logs.
    Slate,
    /// Text, locks, dot files and unknown names.
    Grey,
    /// Spreadsheets and scripts.
    Ok,
    /// Data and sound.
    Warn,
    /// PDF.
    Danger,
    /// Build recipes and word processor documents.
    Info,
}

/// Everything the window needs to draw a file that has no preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileArt {
    /// What the name says it is.
    pub family: Family,
    /// Its colour.
    pub tint: Tint,
    /// The extension shown on the page in the grid, if the name has a known one.
    pub tag: Option<&'static str>,
}

const fn art(family: Family, tint: Tint, tag: Option<&'static str>) -> FileArt {
    FileArt { family, tint, tag }
}

/// Names that say what they are without an extension.
fn whole_name(name: &str) -> Option<FileArt> {
    use {Family::Code, Family::Text, Tint::Grey, Tint::Info};
    Some(match name {
        "license" | "licence" | "copying" | "notice" | "authors" | "readme" | "changelog" => {
            art(Text, Grey, None)
        }
        "justfile" | "makefile" | "dockerfile" | "containerfile" => art(Code, Info, None),
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".editorconfig" | ".bashrc"
        | ".bash_profile" | ".profile" | ".zshrc" | ".env" | "hosts" => art(Code, Grey, None),
        _ => return None,
    })
}

fn extension(extension: &str) -> Option<FileArt> {
    use Family::{Archive, Audio, Code, Image, Log, Markdown, Pdf, Spreadsheet, Text, Video};
    use Tint::{Copper, Danger, Fen, Grey, Heather, Info, Ok, Slate, Warn};
    let (family, tint, tag) = match extension {
        "txt" => (Text, Grey, "TXT"),
        "odt" => (Text, Info, "ODT"),
        "doc" => (Text, Info, "DOC"),
        "docx" => (Text, Info, "DOCX"),
        "rtf" => (Text, Info, "RTF"),
        "md" | "markdown" => (Markdown, Heather, "MD"),
        "rs" => (Code, Copper, "RS"),
        "toml" => (Code, Copper, "TOML"),
        "html" => (Code, Copper, "HTML"),
        "xml" => (Code, Copper, "XML"),
        "java" => (Code, Copper, "JAVA"),
        "json" => (Code, Warn, "JSON"),
        "yaml" | "yml" => (Code, Warn, "YAML"),
        "css" => (Code, Fen, "CSS"),
        "c" => (Code, Fen, "C"),
        "h" => (Code, Fen, "H"),
        "cpp" => (Code, Fen, "CPP"),
        "go" => (Code, Fen, "GO"),
        "py" => (Code, Fen, "PY"),
        "js" => (Code, Ok, "JS"),
        "mjs" => (Code, Ok, "MJS"),
        "ts" => (Code, Ok, "TS"),
        "sh" => (Code, Ok, "SH"),
        "qml" => (Code, Ok, "QML"),
        "lock" => (Code, Grey, "LOCK"),
        "conf" => (Code, Grey, "CONF"),
        "ini" => (Code, Grey, "INI"),
        "pdf" => (Pdf, Danger, "PDF"),
        "png" => (Image, Fen, "PNG"),
        "jpg" | "jpeg" => (Image, Fen, "JPG"),
        "gif" => (Image, Fen, "GIF"),
        "webp" => (Image, Fen, "WEBP"),
        "heic" | "heif" => (Image, Fen, "HEIC"),
        "avif" => (Image, Fen, "AVIF"),
        "svg" => (Image, Fen, "SVG"),
        "bmp" => (Image, Fen, "BMP"),
        "tif" | "tiff" => (Image, Fen, "TIFF"),
        "mp3" => (Audio, Warn, "MP3"),
        "flac" => (Audio, Warn, "FLAC"),
        "ogg" => (Audio, Warn, "OGG"),
        "opus" => (Audio, Warn, "OPUS"),
        "wav" => (Audio, Warn, "WAV"),
        "m4a" => (Audio, Warn, "M4A"),
        "mp4" => (Video, Heather, "MP4"),
        "mkv" => (Video, Heather, "MKV"),
        "mov" => (Video, Heather, "MOV"),
        "webm" => (Video, Heather, "WEBM"),
        "avi" => (Video, Heather, "AVI"),
        "zip" => (Archive, Slate, "ZIP"),
        "tar" => (Archive, Slate, "TAR"),
        "gz" | "tgz" => (Archive, Slate, "GZ"),
        "xz" => (Archive, Slate, "XZ"),
        "bz2" => (Archive, Slate, "BZ2"),
        "zst" => (Archive, Slate, "ZST"),
        "7z" => (Archive, Slate, "7Z"),
        "rar" => (Archive, Slate, "RAR"),
        "ods" => (Spreadsheet, Ok, "ODS"),
        "xls" => (Spreadsheet, Ok, "XLS"),
        "xlsx" => (Spreadsheet, Ok, "XLSX"),
        "csv" => (Spreadsheet, Ok, "CSV"),
        "tsv" => (Spreadsheet, Ok, "TSV"),
        "log" => (Log, Slate, "LOG"),
        _ => return None,
    };
    Some(art(family, tint, Some(tag)))
}

/// The art for a file of this name. Total: it never reads the file, and a name it does not know
/// gives the plain `file` glyph with no tag. Case is ignored.
#[must_use]
pub fn file_art(name: &str) -> FileArt {
    let name = name.to_ascii_lowercase();
    whole_name(&name)
        .or_else(|| {
            // A leading dot hides a file; it does not start an extension.
            name.rsplit_once('.')
                .filter(|(stem, _)| !stem.is_empty())
                .and_then(|(_, end)| extension(end))
        })
        .unwrap_or(art(Family::Unknown, Tint::Grey, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_names_the_mockups_draw() {
        for (name, family, tint, tag) in [
            ("Cargo.toml", Family::Code, Tint::Copper, Some("TOML")),
            ("Cargo.lock", Family::Code, Tint::Grey, Some("LOCK")),
            ("README.md", Family::Markdown, Tint::Heather, Some("MD")),
            ("LICENSE", Family::Text, Tint::Grey, None),
            ("Justfile", Family::Code, Tint::Info, None),
            (".gitignore", Family::Code, Tint::Grey, None),
            (
                "fonts-backup.zip",
                Family::Archive,
                Tint::Slate,
                Some("ZIP"),
            ),
            ("build.log", Family::Log, Tint::Slate, Some("LOG")),
            ("IMG_4790.HEIC", Family::Image, Tint::Fen, Some("HEIC")),
            (
                "budget-2027.ods",
                Family::Spreadsheet,
                Tint::Ok,
                Some("ODS"),
            ),
            (
                "tax-return-2025.pdf",
                Family::Pdf,
                Tint::Danger,
                Some("PDF"),
            ),
            (".zip", Family::Unknown, Tint::Grey, None),
            ("trailing.", Family::Unknown, Tint::Grey, None),
            ("", Family::Unknown, Tint::Grey, None),
        ] {
            assert_eq!(file_art(name), art(family, tint, tag), "{name}");
        }
        assert_eq!(Family::Unknown.glyph(), "file");
    }

    proptest! {
        #[test]
        fn every_name_has_art_and_only_known_ones_a_tag(name in "\\PC*", end in "[a-zA-Z0-9.]{0,6}") {
            for name in [name.clone(), format!("{name}.{end}")] {
                let found = file_art(&name);
                prop_assert_eq!(found, file_art(&name.clone()));
                if found.family == Family::Unknown {
                    prop_assert_eq!(found.tag, None);
                    prop_assert_eq!(found.tint, Tint::Grey);
                }
                if found.tag.is_some() {
                    prop_assert!(name.contains('.'));
                }
            }
        }
    }
}
