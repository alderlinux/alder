//! What a `groves` command line asks for, decided before any toolkit or bus is touched. Only
//! bare invocations (plus `--grove NAME`, `--scheme ...`, and in debug/fixture builds
//! `--fixture NAME`) and `--gapplication-service` open the app: anything else that is not a
//! command below is a usage error, never a window.

use alder_apps::door::{NewGroveDraft, StarterDistro};
use alder_ui::AppScheme;
use groves_kernel::GroveName;

/// The text of `--help`, and of a usage error.
pub const USAGE: &str = "\
usage: groves                                open Groves
       groves --grove NAME                   open Groves on a grove
       groves --new-grove DISTRO [--name NAME]
       groves --scheme system|light|dark|charcoal
       groves [--json] list                  list the groves
       groves [--json] show NAME             one grove
       groves [--json] doctor                check the bus, the service, the store and Podman
       groves enter NAME [--expect ID] [--folder PATH]
       groves run NAME [--expect ID] -- PROGRAM [ARG...]
       groves default [set NAME | clear]
       groves --version
       groves --help";

/// A built-in screenshot/preview fixture selected with `--fixture <name>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixture {
    /// Four groves matching the v4 overview.
    Overview,
    /// Four groves matching the v4 dark overview (defaults to dark scheme).
    OverviewDark,
    /// First-run empty state with no groves.
    FirstRun,
    /// Overview fixture opened on the first grove's detail page.
    Detail,
    /// Overview fixture opened on the Exported apps library page.
    Apps,
    /// Overview fixture opened on the Images library page.
    Images,
}

impl Fixture {
    /// Parse a `--fixture` name.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "overview" => Some(Self::Overview),
            "overview-dark" => Some(Self::OverviewDark),
            "first-run" | "empty" => Some(Self::FirstRun),
            "detail" => Some(Self::Detail),
            "apps" => Some(Self::Apps),
            "images" => Some(Self::Images),
            _ => None,
        }
    }
}

/// Startup options for opening the Groves window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowOptions {
    /// Appearance scheme (`--scheme`), defaulting to `System` (or `Dark` for `overview-dark`).
    pub scheme: AppScheme,
    /// Whether `--scheme` was explicitly passed on the command line.
    pub scheme_explicit: bool,
    /// Optional `--grove NAME` door target.
    pub grove: Option<GroveName>,
    /// Optional non-creating New grove pre-fill (`--new-grove DISTRO [--name NAME]`, #1085).
    pub new_grove: Option<NewGroveDraft>,
    /// Optional `--fixture NAME` (only accepted in debug or `fixture` feature builds).
    pub fixture: Option<Fixture>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            scheme: AppScheme::System,
            scheme_explicit: false,
            grove: None,
            new_grove: None,
            fixture: None,
        }
    }
}

/// One command line, understood.
#[derive(Debug, PartialEq, Eq)]
pub enum Invocation<'a> {
    /// Open or raise the app.
    Window(WindowOptions),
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
        folder: Option<&'a str>,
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

fn parse_window_flags(words: &[&str]) -> Result<WindowOptions, Usage> {
    let allow_fixture = cfg!(any(feature = "fixture", debug_assertions));
    let mut scheme = None;
    let mut grove = None;
    let mut starter = None;
    let mut suggested_name = None;
    let mut fixture = None;
    let mut i = 0;
    while i < words.len() {
        match words.get(i).copied() {
            Some("--scheme") => {
                if scheme.is_some() {
                    return Err(Usage);
                }
                let val = words.get(i + 1).copied().ok_or(Usage)?;
                scheme = Some(alder_ui::app::parse_scheme(val).map_err(|_| Usage)?);
                i += 2;
            }
            Some("--grove") => {
                if grove.is_some() {
                    return Err(Usage);
                }
                let val = words.get(i + 1).copied().ok_or(Usage)?;
                grove = Some(name(val)?);
                i += 2;
            }
            Some("--new-grove") => {
                if starter.is_some() {
                    return Err(Usage);
                }
                let val = words.get(i + 1).copied().ok_or(Usage)?;
                starter = Some(StarterDistro::parse(val).ok_or(Usage)?);
                i += 2;
            }
            Some("--name") => {
                if suggested_name.is_some() {
                    return Err(Usage);
                }
                let val = words.get(i + 1).copied().ok_or(Usage)?;
                suggested_name = Some(name(val)?);
                i += 2;
            }
            Some("--fixture") if allow_fixture => {
                if fixture.is_some() {
                    return Err(Usage);
                }
                let val = words.get(i + 1).copied().ok_or(Usage)?;
                fixture = Some(Fixture::parse(val).ok_or(Usage)?);
                i += 2;
            }
            _ => return Err(Usage),
        }
    }
    if suggested_name.is_some() && starter.is_none() {
        return Err(Usage);
    }
    let new_grove = starter.map(|distro| NewGroveDraft {
        distro,
        suggested_name,
    });
    if fixture.is_some() && (grove.is_some() || new_grove.is_some()) {
        return Err(Usage);
    }
    if grove.is_some() && new_grove.is_some() {
        return Err(Usage);
    }
    let scheme_explicit = scheme.is_some();
    let effective_scheme = scheme.unwrap_or(match fixture {
        Some(Fixture::OverviewDark) => AppScheme::Dark,
        _ => AppScheme::System,
    });
    Ok(WindowOptions {
        scheme: effective_scheme,
        scheme_explicit,
        grove,
        new_grove,
        fixture,
    })
}

fn parse_enter<'a>(rest: &'a [String]) -> Result<Invocation<'a>, Usage> {
    let [grove, tail @ ..] = rest else {
        return Err(Usage);
    };
    let mut expect: Option<&'a str> = None;
    let mut folder: Option<&'a str> = None;
    let mut i = 0;
    while i < tail.len() {
        match tail.get(i).map(String::as_str) {
            Some("--expect") => {
                if expect.is_some() {
                    return Err(Usage);
                }
                let val = tail.get(i + 1).map(String::as_str).ok_or(Usage)?;
                expect = Some(val);
                i += 2;
            }
            Some("--folder") => {
                if folder.is_some() {
                    return Err(Usage);
                }
                let val = tail.get(i + 1).map(String::as_str).ok_or(Usage)?;
                folder = Some(val);
                i += 2;
            }
            _ => return Err(Usage),
        }
    }
    Ok(Invocation::Enter {
        name: grove,
        expect,
        folder,
    })
}

/// Read the arguments after the program's name.
pub fn parse(args: &[String]) -> Result<Invocation<'_>, Usage> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let read = |query, json| Ok(Invocation::Read { query, json });
    match words.as_slice() {
        [] => Ok(Invocation::Window(WindowOptions::default())),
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
            [verb, rest @ ..] if verb == "enter" => parse_enter(rest),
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
            _ => parse_window_flags(&words).map(Invocation::Window),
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
    fn only_the_window_and_service_forms_open_the_app() {
        assert_eq!(
            parse(&owned(&[])),
            Ok(Invocation::Window(WindowOptions::default()))
        );
        assert_eq!(
            parse(&owned(&["--grove", "work"])),
            Ok(Invocation::Window(WindowOptions {
                grove: Some(GroveName::parse("work").unwrap()),
                ..WindowOptions::default()
            }))
        );
        assert_eq!(
            parse(&owned(&["--gapplication-service"])),
            Ok(Invocation::Service)
        );
    }

    #[test]
    fn scheme_and_fixture_flags_parse_consistently() {
        for (value, expected) in [
            ("system", AppScheme::System),
            ("light", AppScheme::Light),
            ("dark", AppScheme::Dark),
            ("charcoal", AppScheme::Dark),
        ] {
            let Ok(Invocation::Window(opts)) = parse(&owned(&["--scheme", value])) else {
                panic!("expected window for --scheme {value}");
            };
            assert_eq!(opts.scheme, expected);
            assert!(opts.scheme_explicit);
        }
        let Ok(Invocation::Window(opts)) = parse(&owned(&["--scheme", "dark", "--grove", "work"]))
        else {
            panic!("expected window with scheme and grove");
        };
        assert_eq!(opts.scheme, AppScheme::Dark);
        assert_eq!(opts.grove.as_ref().map(GroveName::as_str), Some("work"));

        #[cfg(any(feature = "fixture", debug_assertions))]
        {
            let Ok(Invocation::Window(opts)) = parse(&owned(&["--fixture", "overview-dark"]))
            else {
                panic!("expected fixture");
            };
            assert_eq!(opts.fixture, Some(Fixture::OverviewDark));
            assert_eq!(opts.scheme, AppScheme::Dark);
            assert!(!opts.scheme_explicit);

            let Ok(Invocation::Window(opts)) =
                parse(&owned(&["--fixture", "first-run", "--scheme", "light"]))
            else {
                panic!("expected first-run fixture");
            };
            assert_eq!(opts.fixture, Some(Fixture::FirstRun));
            assert_eq!(opts.scheme, AppScheme::Light);
            assert!(opts.scheme_explicit);

            for name in ["overview", "detail", "apps", "images", "empty"] {
                assert!(matches!(
                    parse(&owned(&["--fixture", name])),
                    Ok(Invocation::Window(_))
                ));
            }
            assert_eq!(parse(&owned(&["--fixture", "unknown"])), Err(Usage));
            assert_eq!(parse(&owned(&["--fixture"])), Err(Usage));
            assert_eq!(
                parse(&owned(&["--fixture", "overview", "--grove", "work"])),
                Err(Usage)
            );
        }
    }

    #[test]
    fn anything_else_is_a_usage_error_never_a_window() {
        for words in [
            vec!["lsit"],
            vec![""],
            vec!["--verbose"],
            vec!["--scheme"],
            vec!["--scheme", "neon"],
            vec!["--scheme", "dark", "--scheme", "light"],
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
            vec!["enter", "work", "--folder"],
            vec!["enter", "work", "--folder", "/a", "--folder", "/b"],
            vec!["enter", "work", "--expect", "a", "--expect", "b"],
            vec!["--new-grove"],
            vec!["--new-grove", "debian"],
            vec!["--new-grove", "/bin/sh"],
            vec!["--new-grove", "quay.io/toolbx/fedora-toolbox:45"],
            vec!["--name", "work"],
            vec!["--new-grove", "fedora", "--name", "../bad"],
            vec!["--grove", "work", "--new-grove", "fedora"],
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

    #[test]
    fn enter_accepts_expect_and_folder_in_either_order() {
        let a = owned(&[
            "enter",
            "work",
            "--expect",
            "adopted:abc",
            "--folder",
            "/home/u/Groves/work/my dir/café",
        ]);
        assert_eq!(
            parse(&a),
            Ok(Invocation::Enter {
                name: "work",
                expect: Some("adopted:abc"),
                folder: Some("/home/u/Groves/work/my dir/café"),
            })
        );
        let b = owned(&[
            "enter",
            "work",
            "--folder",
            "/home/u/Groves/work/Projects",
            "--expect",
            "adopted:abc",
        ]);
        assert_eq!(
            parse(&b),
            Ok(Invocation::Enter {
                name: "work",
                expect: Some("adopted:abc"),
                folder: Some("/home/u/Groves/work/Projects"),
            })
        );
    }

    #[test]
    fn new_grove_window_flags_accept_validated_starter_choices_and_optional_name() {
        let args = owned(&["--new-grove", "fedora", "--name", "work"]);
        assert_eq!(
            parse(&args),
            Ok(Invocation::Window(WindowOptions {
                new_grove: Some(
                    NewGroveDraft::new(StarterDistro::Fedora)
                        .with_name(GroveName::parse("work").unwrap())
                ),
                ..WindowOptions::default()
            }))
        );
        let args = owned(&["--new-grove", "arch"]);
        assert_eq!(
            parse(&args),
            Ok(Invocation::Window(WindowOptions {
                new_grove: Some(NewGroveDraft::new(StarterDistro::Arch)),
                ..WindowOptions::default()
            }))
        );
    }
}
