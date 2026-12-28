//! What a `groves` command line asks for, decided before any toolkit or bus is touched. Only the
//! three ways into the app (bare, `--grove NAME`, `--gapplication-service`) open it: anything
//! else that is not a command below is a usage error, never a window.

use groves_kernel::GroveName;

/// The text of `--help`, and of a usage error.
pub const USAGE: &str = "\
usage: groves                          open Groves
       groves --grove NAME             open Groves on a grove
       groves [--json] list            list the groves
       groves [--json] show NAME       one grove
       groves [--json] doctor          check the bus, the service, the store and Podman
       groves enter NAME [--expect ID]
       groves run NAME [--expect ID] -- PROGRAM [ARG...]
       groves default [set NAME | clear]
       groves --version
       groves --help";

/// One command line, understood.
#[derive(Debug, PartialEq, Eq)]
pub enum Invocation<'a> {
    /// Open or raise the app.
    Window,
    /// What D-Bus activation runs.
    Service,
    Version,
    Help,
    /// A command that only reads.
    Read {
        query: Query,
        json: bool,
    },
    Enter {
        name: &'a str,
        expect: Option<&'a str>,
    },
    Run {
        name: &'a str,
        expect: Option<&'a str>,
        program: &'a [String],
    },
    Default(DefaultChange<'a>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Query {
    List,
    Show(GroveName),
    Doctor,
}

impl Query {
    /// The word of the command, as the JSON result names it.
    pub const fn word(&self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Show(_) => "show",
            Self::Doctor => "doctor",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum DefaultChange<'a> {
    Print,
    Set(&'a str),
    Clear,
}

/// The command line is not one of Groves'.
#[derive(Debug, PartialEq, Eq)]
pub struct Usage;

fn name(text: &str) -> Result<GroveName, Usage> {
    GroveName::parse(text).ok().ok_or(Usage)
}

/// Read the arguments after the program's name.
pub fn parse(args: &[String]) -> Result<Invocation<'_>, Usage> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let read = |query, json| Ok(Invocation::Read { query, json });
    match words.as_slice() {
        [] => Ok(Invocation::Window),
        ["--grove", grove] => name(grove).map(|_| Invocation::Window),
        ["--gapplication-service"] => Ok(Invocation::Service),
        ["--version"] => Ok(Invocation::Version),
        ["--help" | "-h"] => Ok(Invocation::Help),
        ["list"] => read(Query::List, false),
        ["--json", "list"] => read(Query::List, true),
        ["show", grove] => read(Query::Show(name(grove)?), false),
        ["--json", "show", grove] => read(Query::Show(name(grove)?), true),
        ["doctor"] => read(Query::Doctor, false),
        ["--json", "doctor"] => read(Query::Doctor, true),
        ["default"] => Ok(Invocation::Default(DefaultChange::Print)),
        ["default", "clear"] => Ok(Invocation::Default(DefaultChange::Clear)),
        _ => match args {
            [verb, set, grove] if verb == "default" && set == "set" => {
                Ok(Invocation::Default(DefaultChange::Set(grove)))
            }
            [verb, grove] if verb == "enter" => Ok(Invocation::Enter {
                name: grove,
                expect: None,
            }),
            [verb, grove, flag, id] if verb == "enter" && flag == "--expect" => {
                Ok(Invocation::Enter {
                    name: grove,
                    expect: Some(id),
                })
            }
            [verb, grove, dashes, program @ ..]
                if verb == "run" && dashes == "--" && !program.is_empty() =>
            {
                Ok(Invocation::Run {
                    name: grove,
                    expect: None,
                    program,
                })
            }
            [verb, grove, flag, id, dashes, program @ ..]
                if verb == "run" && flag == "--expect" && dashes == "--" && !program.is_empty() =>
            {
                Ok(Invocation::Run {
                    name: grove,
                    expect: Some(id),
                    program,
                })
            }
            _ => Err(Usage),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn only_the_three_ways_in_open_the_app() {
        for words in [vec![], vec!["--grove", "work"]] {
            assert_eq!(parse(&owned(&words)), Ok(Invocation::Window), "{words:?}");
        }
        assert_eq!(
            parse(&owned(&["--gapplication-service"])),
            Ok(Invocation::Service)
        );
    }

    #[test]
    fn anything_else_is_a_usage_error_never_a_window() {
        for words in [
            vec!["lsit"],
            vec![""],
            vec!["--verbose"],
            vec!["--grove"],
            vec!["--grove", "No Such"],
            vec!["--grove", "work", "extra"],
            vec!["--gapplication-service", "x"],
            vec!["--version", "x"],
            vec!["--json"],
            vec!["--json", "enter", "work"],
            vec!["list", "--json"],
            vec!["list", "extra"],
            vec!["show"],
            vec!["show", "../etc"],
            vec!["show", "work", "extra"],
            vec!["doctor", "fix"],
            vec!["enter"],
            vec!["enter", "work", "--expect"],
            vec!["run", "work"],
            vec!["run", "work", "--"],
            vec!["default", "set"],
            vec!["default", "unset"],
            vec!["create", "work", "alpine"],
        ] {
            assert_eq!(parse(&owned(&words)), Err(Usage), "{words:?}");
        }
    }

    #[test]
    fn a_program_keeps_every_argument_as_given() {
        let args = owned(&["run", "work", "--", "sh", "-c", "a b", "--", "--json"]);
        let Ok(Invocation::Run { program, .. }) = parse(&args) else {
            panic!("a run");
        };
        assert_eq!(program, owned(&["sh", "-c", "a b", "--", "--json"]));
    }

    #[test]
    fn json_goes_before_the_verb() {
        assert_eq!(
            parse(&owned(&["--json", "list"])),
            Ok(Invocation::Read {
                query: Query::List,
                json: true
            })
        );
    }
}
