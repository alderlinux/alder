//! Values, their kinds, and the one place a value is checked against a kind.

use std::collections::BTreeMap;

use alder_command::Chord;
use alder_domain::AppId;

/// A configuration value. Numbers are 64-bit; a table is a map from names to values.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Num(f64),
    Text(String),
    List(Vec<Value>),
    Table(BTreeMap<String, Value>),
}

impl Value {
    /// A text value.
    pub fn text(s: &str) -> Value {
        Value::Text(s.to_owned())
    }
}

/// What a key may hold. The set is closed: a new kind is a change to this contract.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    /// An integer within `min..=max`.
    Int {
        min: i64,
        max: i64,
    },
    /// A number within `min..=max` (an integer is accepted and read as a number).
    Num {
        min: f64,
        max: f64,
    },
    Text,
    /// One of a list of words.
    OneOf(&'static [&'static str]),
    /// A font as `Family Size`, such as `Inter 11`.
    Font,
    /// The name of one of the tokens' accents.
    Accent,
    /// An application id.
    App,
    /// A key chord in `alder-command`'s notation.
    Chord,
    /// A path, no NUL; the empty text means none.
    Path,
    /// A key chord, or the word `none` for a command with no chord.
    Binding,
    /// A list whose items are all of one kind.
    List(&'static Kind),
    /// A table whose values are all of one kind, merged key by key across layers.
    Table(&'static Kind),
}

/// Why a value was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// The text is not TOML.
    Syntax(String),
    /// The value is of another kind than the key's.
    WrongKind { expected: &'static str },
    /// A number outside the key's range.
    OutOfRange { min: String, max: String },
    /// A word not in the key's list (or an accent the tokens do not have).
    UnknownValue { found: String, allowed: Vec<String> },
    /// A key this schema does not have; `nearest` is the closest one it does.
    UnknownKey { nearest: Option<String> },
    /// A key under a name it used to have; `current` is the name to use.
    EarlierName { current: String },
}

/// How serious a [`Reason`] is. Notes never make a file wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Note,
    Error,
}

impl Reason {
    /// An unknown key and an earlier name are notes; everything else is an error.
    pub fn severity(&self) -> Severity {
        match self {
            Reason::UnknownKey { .. } | Reason::EarlierName { .. } => Severity::Note,
            Reason::Syntax(_)
            | Reason::WrongKind { .. }
            | Reason::OutOfRange { .. }
            | Reason::UnknownValue { .. } => Severity::Error,
        }
    }
}

/// The accents the tokens define, sorted, and the default one. The tokens are embedded in the
/// binary, so this reads no file.
fn accents() -> (Vec<String>, String) {
    match alder_tokens::Tokens::load() {
        Ok(t) => {
            let (names, default) = t.accent_names();
            (
                names.into_iter().map(str::to_owned).collect(),
                default.to_owned(),
            )
        }
        Err(_) => (Vec::new(), String::new()),
    }
}

/// The tokens' own default accent.
pub fn default_accent() -> String {
    accents().1
}

impl Kind {
    /// A short name for messages: "a boolean", "a whole number".
    pub fn describe(&self) -> &'static str {
        match self {
            Kind::Bool => "true or false",
            Kind::Int { .. } => "a whole number",
            Kind::Num { .. } => "a number",
            Kind::Text => "text",
            Kind::OneOf(_) => "one of a list of words",
            Kind::Font => "a font such as \"Inter 11\"",
            Kind::Accent => "the name of an accent",
            Kind::App => "an application id",
            Kind::Chord => "a key chord",
            Kind::Path => "a path",
            Kind::Binding => "a key chord, or none",
            Kind::List(_) => "a list",
            Kind::Table(_) => "a table",
        }
    }

    /// Checks `value` against this kind and returns it in its normal form (an integer given for
    /// a number becomes a number; an application id loses a `.desktop` suffix). The one place a
    /// value is judged: resolving, editing and the stores all come here.
    pub fn coerce(&self, value: &Value) -> Result<Value, Reason> {
        let wrong = Reason::WrongKind {
            expected: self.describe(),
        };
        match (self, value) {
            (Kind::Bool, Value::Bool(_)) => Ok(value.clone()),
            (Kind::Int { min, max }, Value::Int(i)) => {
                if (*min..=*max).contains(i) {
                    Ok(value.clone())
                } else {
                    Err(Reason::OutOfRange {
                        min: min.to_string(),
                        max: max.to_string(),
                    })
                }
            }
            (Kind::Num { min, max }, Value::Num(_) | Value::Int(_)) => {
                let n = match value {
                    Value::Num(n) => *n,
                    // Whole numbers in a number's range are small; anything beyond i32 is out of it.
                    Value::Int(i) => match i32::try_from(*i) {
                        Ok(small) => f64::from(small),
                        Err(_) => {
                            return Err(Reason::OutOfRange {
                                min: min.to_string(),
                                max: max.to_string(),
                            });
                        }
                    },
                    Value::Bool(_) | Value::Text(_) | Value::List(_) | Value::Table(_) => {
                        return Err(wrong);
                    }
                };
                if n >= *min && n <= *max {
                    Ok(Value::Num(n))
                } else {
                    Err(Reason::OutOfRange {
                        min: min.to_string(),
                        max: max.to_string(),
                    })
                }
            }
            (Kind::Text, Value::Text(_)) => Ok(value.clone()),
            (Kind::OneOf(words), Value::Text(t)) => {
                if words.contains(&t.as_str()) {
                    Ok(value.clone())
                } else {
                    Err(Reason::UnknownValue {
                        found: t.clone(),
                        allowed: words.iter().map(|w| (*w).to_owned()).collect(),
                    })
                }
            }
            (Kind::Font, Value::Text(t)) => {
                if !t.trim().is_empty() && !t.chars().any(char::is_control) {
                    Ok(value.clone())
                } else {
                    Err(wrong)
                }
            }
            (Kind::Accent, Value::Text(t)) => {
                let (names, _) = accents();
                if names.contains(t) {
                    Ok(value.clone())
                } else {
                    Err(Reason::UnknownValue {
                        found: t.clone(),
                        allowed: names,
                    })
                }
            }
            (Kind::App, Value::Text(t)) => match AppId::parse(t) {
                Some(id) => Ok(Value::Text(id.as_str().to_owned())),
                None => Err(wrong),
            },
            (Kind::Chord, Value::Text(t)) => {
                if Chord::parse(t).is_ok() {
                    Ok(value.clone())
                } else {
                    Err(wrong)
                }
            }
            (Kind::Path, Value::Text(t)) => {
                if !t.contains('\0') {
                    Ok(value.clone())
                } else {
                    Err(wrong)
                }
            }
            (Kind::Binding, Value::Text(t)) => {
                if t == "none" || Chord::parse(t).is_ok() {
                    Ok(value.clone())
                } else {
                    Err(wrong)
                }
            }
            (Kind::List(item), Value::List(items)) => items
                .iter()
                .map(|v| item.coerce(v))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::List),
            (Kind::Table(item), Value::Table(map)) => map
                .iter()
                .map(|(k, v)| item.coerce(v).map(|c| (k.clone(), c)))
                .collect::<Result<BTreeMap<_, _>, _>>()
                .map(Value::Table),
            (
                Kind::Bool
                | Kind::Int { .. }
                | Kind::Num { .. }
                | Kind::Text
                | Kind::OneOf(_)
                | Kind::Font
                | Kind::Accent
                | Kind::App
                | Kind::Chord
                | Kind::Path
                | Kind::Binding
                | Kind::List(_)
                | Kind::Table(_),
                Value::Bool(_)
                | Value::Int(_)
                | Value::Num(_)
                | Value::Text(_)
                | Value::List(_)
                | Value::Table(_),
            ) => Err(wrong),
        }
    }
}
