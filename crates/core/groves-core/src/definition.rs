//! A grove's definition: what the user chose, kept in Groves' definition
//! file (and mirrored in the container's labels), from which the container
//! specification is derived.

use groves_kernel::{GroveId, GroveName, ImageRef};
use serde::{Deserialize, Serialize};

macro_rules! text_serde {
    ($module:ident, $ty:ty) => {
        mod $module {
            use super::*;
            pub fn serialize<S: serde::Serializer>(v: &$ty, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(v.as_str())
            }
            pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<$ty, D::Error> {
                let text = String::deserialize(d)?;
                <$ty>::parse(&text).map_err(serde::de::Error::custom)
            }
        }
    };
}
text_serde!(id_text, GroveId);
text_serde!(name_text, GroveName);
text_serde!(image_text, ImageRef);

/// The options of the create dialog (design: "four options").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// Its own home under `~/Groves/<name>` (default on).
    pub own_home: bool,
    /// `~/Projects` shared into the grove (default on).
    pub share_projects: bool,
    /// New terminal tabs open in this grove (default off).
    pub default_for_tabs: bool,
    /// Whole cores the grove may use; `None` is no limit.
    pub cpu_limit: Option<u32>,
    /// Memory limit in bytes; `None` is no limit.
    pub memory_limit: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            own_home: true,
            share_projects: true,
            default_for_tabs: false,
            cpu_limit: None,
            memory_limit: None,
        }
    }
}

/// One grove.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Definition {
    /// Identity.
    #[serde(with = "id_text")]
    pub id: GroveId,
    /// Name.
    #[serde(with = "name_text")]
    pub name: GroveName,
    /// Base image.
    #[serde(with = "image_text")]
    pub image: ImageRef,
    /// Options.
    pub options: Options,
    /// An existing Distrobox box taken over as it is: never changed.
    #[serde(default)]
    pub adopted: bool,
}

/// Label: manager, shared with Distrobox so the boxes are interchangeable.
pub const LABEL_MANAGER: &str = "manager";
/// Value of [`LABEL_MANAGER`].
pub const MANAGER_DISTROBOX: &str = "distrobox";
/// Label: Groves' identity of the grove.
pub const LABEL_ID: &str = "dev.alderlinux.groves.id";
/// Label: version of the definition format.
pub const LABEL_FORMAT: &str = "dev.alderlinux.groves.format";
/// Label: the Distrobox scripts version the grove was created with.
pub const LABEL_SCRIPTS: &str = "dev.alderlinux.groves.scripts";

/// The definition file as stored. The format is a promise from the first
/// release: a change is an RFC.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionFile {
    /// Format version; 1.
    pub version: u32,
    /// The groves, in creation order.
    pub groves: Vec<Definition>,
}

/// Why the definition file was refused.
#[derive(Debug, thiserror::Error)]
pub enum DefinitionError {
    /// Not valid JSON for the format.
    #[error("the definition file is not valid: {0}")]
    Invalid(#[from] serde_json::Error),
    /// A version this build does not know.
    #[error("the definition file has version {0}, which this version of Groves does not know")]
    Version(u32),
}

impl DefinitionFile {
    /// The version this build writes.
    pub const VERSION: u32 = 1;

    /// An empty file.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            version: Self::VERSION,
            groves: Vec::new(),
        }
    }

    /// Parse the stored text.
    ///
    /// # Errors
    ///
    /// [`DefinitionError`] when the text is not valid or has an unknown version.
    pub fn parse(text: &str) -> Result<Self, DefinitionError> {
        let file: Self = serde_json::from_str(text)?;
        if file.version != Self::VERSION {
            return Err(DefinitionError::Version(file.version));
        }
        Ok(file)
    }

    /// Render for storing.
    ///
    /// # Errors
    ///
    /// [`DefinitionError::Invalid`] if serialisation fails.
    pub fn render(&self) -> Result<String, DefinitionError> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}
