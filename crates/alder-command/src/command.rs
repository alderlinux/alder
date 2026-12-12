use std::collections::BTreeMap;

use alder_view::{Label, Text};
use serde_json::{Map, Value, json};

use crate::{Chord, CommandError};

fn token_ok(s: &str, extra: &[char]) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || extra.contains(&c))
}

/// A command's stable name: `file.save`, `view.zoom-in`. Lower-case ASCII, digits, `.`,
/// `-` and `_`. It is what the keymap file, the palette and the shipped JSON agree on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CommandId(String);

impl CommandId {
    /// Refuses anything else with [`CommandError::BadCommandId`].
    pub fn new(id: impl Into<String>) -> Result<Self, CommandError> {
        let id = id.into();
        if token_ok(&id, &['.', '-', '_']) {
            Ok(Self(id))
        } else {
            Err(CommandError::BadCommandId)
        }
    }

    /// The id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a chord applies: `app` everywhere in the window, `editor` while the text has
/// focus, `palette` while it is open. Lower-case ASCII, digits and `-`.
///
/// Contexts are flat names. Two commands in different contexts may share a chord; which
/// one runs is decided by [`Keymap::resolve`](crate::Keymap::resolve), which is given the
/// contexts that are active, innermost first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Context(String);

impl Context {
    /// Refuses anything else with [`CommandError::BadContext`].
    pub fn new(name: impl Into<String>) -> Result<Self, CommandError> {
        let name = name.into();
        if token_ok(&name, &['-']) {
            Ok(Self(name))
        } else {
            Err(CommandError::BadContext)
        }
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One thing an app can be told to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    id: CommandId,
    title: Label,
    subtitle: Option<Text>,
    context: Context,
    chord: Option<Chord>,
    keywords: Vec<String>,
    enabled: bool,
}

impl Command {
    /// An enabled command with no default chord. Refuses a blank title with
    /// [`CommandError::EmptyTitle`]; the title is also its accessible name.
    pub fn new(
        id: CommandId,
        title: impl Into<String>,
        context: Context,
    ) -> Result<Self, CommandError> {
        let title = title.into();
        if str::trim(&title).is_empty() {
            return Err(CommandError::EmptyTitle);
        }
        let title = Label::new(title)?;
        Ok(Self {
            id,
            title,
            subtitle: None,
            context,
            chord: None,
            keywords: Vec::new(),
            enabled: true,
        })
    }

    /// The same command with a default chord.
    #[must_use]
    pub fn with_chord(mut self, chord: Chord) -> Self {
        self.chord = Some(chord);
        self
    }

    /// The same command with a second line in the palette.
    #[must_use]
    pub fn with_subtitle(mut self, subtitle: Text) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    /// The same command, findable by more words than its title.
    #[must_use]
    pub fn with_keywords(mut self, keywords: Vec<String>) -> Self {
        self.keywords = keywords;
        self
    }

    /// The same command, not available now. A disabled command is not in the palette and
    /// answers no chord.
    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// Its id.
    pub fn id(&self) -> &CommandId {
        &self.id
    }

    /// Its title.
    pub fn title(&self) -> &Label {
        &self.title
    }

    /// The palette's second line.
    pub fn subtitle(&self) -> Option<&Text> {
        self.subtitle.as_ref()
    }

    /// Where it applies.
    pub fn context(&self) -> &Context {
        &self.context
    }

    /// The chord it ships with.
    pub fn chord(&self) -> Option<&Chord> {
        self.chord.as_ref()
    }

    /// Extra search words.
    pub fn keywords(&self) -> &[String] {
        &self.keywords
    }

    /// Whether it is available.
    pub fn enabled(&self) -> bool {
        self.enabled
    }
}

/// The version of the command file's shape.
pub const FILE_VERSION: u64 = 1;

/// An app's commands with their default chords.
///
/// Refuses, on construction, two commands with one id and two enabled commands bound to
/// one chord in one context, so a table that exists is unambiguous.
///
/// # The file
///
/// A table is generated into `/usr/share/alder/commands/<app-id>.json` so Settings can
/// list every key and the keyboard audit can read them without starting the app. The
/// shape, version 1, is an object with sorted keys:
///
/// ```json
/// {
///   "app": "dev.alderlinux.Files",
///   "commands": [
///     {
///       "chord": "Ctrl+Shift+N",
///       "context": "app",
///       "enabled": true,
///       "id": "folder.new",
///       "keywords": ["create", "directory"],
///       "subtitle": "In the current folder",
///       "title": "New folder"
///     }
///   ],
///   "version": 1
/// }
/// ```
///
/// `chord` and `subtitle` are absent when the command has none; `keywords` may be empty.
/// Titles are the already translated words of the build that wrote the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandTable {
    app: String,
    commands: Vec<Command>,
}

impl CommandTable {
    /// `app` is the application id (`dev.alderlinux.Files`).
    pub fn new(app: impl Into<String>, commands: Vec<Command>) -> Result<Self, CommandError> {
        let app = app.into();
        if app.trim().is_empty() {
            return Err(CommandError::EmptyApp);
        }
        let mut seen = BTreeMap::new();
        for c in &commands {
            if seen.insert(&c.id, ()).is_some() {
                return Err(CommandError::DuplicateCommand(c.id.clone()));
            }
        }
        let table = Self { app, commands };
        crate::keymap::check_unambiguous(&table.commands, |c| c.chord.as_ref())?;
        Ok(table)
    }

    /// The application id.
    pub fn app(&self) -> &str {
        &self.app
    }

    /// The commands, in the order the app listed them.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// One command by id.
    pub fn get(&self, id: &CommandId) -> Option<&Command> {
        self.commands.iter().find(|c| &c.id == id)
    }

    /// The file's text.
    pub fn to_json(&self) -> Result<String, CommandError> {
        let commands: Vec<Value> = self
            .commands
            .iter()
            .map(|c| {
                let mut o = Map::new();
                o.insert("id".into(), json!(c.id.as_str()));
                o.insert("title".into(), json!(c.title.as_str()));
                o.insert("context".into(), json!(c.context.as_str()));
                o.insert("enabled".into(), json!(c.enabled));
                o.insert("keywords".into(), json!(c.keywords));
                if let Some(s) = &c.subtitle {
                    o.insert("subtitle".into(), json!(s.as_str()));
                }
                if let Some(ch) = &c.chord {
                    o.insert("chord".into(), json!(ch.to_string()));
                }
                Value::Object(o)
            })
            .collect();
        let root = json!({ "version": FILE_VERSION, "app": self.app, "commands": commands });
        serde_json::to_string_pretty(&root).map_err(|e| CommandError::Shape(e.to_string()))
    }

    /// Reads the file's text, applying every check [`CommandTable::new`] does.
    pub fn from_json(text: &str) -> Result<Self, CommandError> {
        let root: Value =
            serde_json::from_str(text).map_err(|e| CommandError::Shape(e.to_string()))?;
        let version = root.get("version").and_then(Value::as_u64);
        if version != Some(FILE_VERSION) {
            return Err(shape("version", "expected 1"));
        }
        let app = str_at(&root, "app", "app")?;
        let list = root
            .get("commands")
            .and_then(Value::as_array)
            .ok_or_else(|| shape("commands", "expected an array"))?;
        let mut commands = Vec::new();
        for (i, v) in list.iter().enumerate() {
            commands.push(command_from(i, v)?);
        }
        Self::new(app, commands)
    }
}

fn shape(path: &str, what: &str) -> CommandError {
    CommandError::Shape(format!("{path}: {what}"))
}

fn str_at(v: &Value, key: &str, path: &str) -> Result<String, CommandError> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| shape(path, "expected a string"))
}

fn command_from(i: usize, v: &Value) -> Result<Command, CommandError> {
    let at = |k: &str| format!("commands[{i}].{k}");
    let id = CommandId::new(str_at(v, "id", &at("id"))?)?;
    let context = Context::new(str_at(v, "context", &at("context"))?)?;
    let mut command = Command::new(id, str_at(v, "title", &at("title"))?, context)?;
    if let Some(s) = v.get("subtitle") {
        let s = s
            .as_str()
            .ok_or_else(|| shape(&at("subtitle"), "expected a string"))?;
        command = command.with_subtitle(Text::new(s));
    }
    if let Some(c) = v.get("chord") {
        let c = c
            .as_str()
            .ok_or_else(|| shape(&at("chord"), "expected a string"))?;
        command = command.with_chord(Chord::parse(c)?);
    }
    let keywords = v
        .get("keywords")
        .and_then(Value::as_array)
        .ok_or_else(|| shape(&at("keywords"), "expected an array"))?;
    let mut words = Vec::new();
    for k in keywords {
        words.push(
            k.as_str()
                .ok_or_else(|| shape(&at("keywords"), "expected strings"))?
                .to_string(),
        );
    }
    command = command.with_keywords(words);
    match v.get("enabled").and_then(Value::as_bool) {
        Some(true) => Ok(command),
        Some(false) => Ok(command.disabled()),
        None => Err(shape(&at("enabled"), "expected a boolean")),
    }
}
