//! The way in from outside (#481): `alder_apps::door`'s arguments, as an event.

use std::ffi::OsString;

use alder_apps::door::{self, Door, DoorApp, DoorError};

use crate::{Event, Page};

/// Why a door opens nothing. The window stays where it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The shared parser refused the arguments.
    Arguments(DoorError),
    /// A well-formed page name that is not one of Settings' pages.
    UnknownPage(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Arguments(error) => error.fmt(f),
            Self::UnknownPage(name) => write!(f, "there is no page named {name}"),
        }
    }
}

/// The event that `args` (a door's, without the program's name) ask for.
///
/// # Errors
/// [`Refused`] when the arguments are not a Settings door, or name a page Settings does not have.
pub fn read(args: &[OsString]) -> Result<Event, Refused> {
    let door = door::parse(DoorApp::Settings, args).map_err(Refused::Arguments)?;
    let Door::Settings(name) = door else {
        // The parser builds only the asked app's door.
        return Err(Refused::Arguments(DoorError::Incomplete("--page".into())));
    };
    Page::from_id(name.as_str())
        .map(Event::Select)
        .ok_or_else(|| Refused::UnknownPage(name.as_str().to_owned()))
}

#[cfg(test)]
mod tests {
    use alder_apps::door::{SettingsPage, settings_page_for};

    use super::*;
    use crate::{Body, Home, State, step, view};

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    fn through(state: State, name: &str) -> State {
        match read(&args(&["--page", name])) {
            Ok(event) => step(state, event).0,
            Err(_) => state,
        }
    }

    #[test]
    fn every_page_has_a_door_of_its_own_name() {
        let listed = Page::GROUPS.into_iter().flatten();
        for page in listed.chain(&Page::UNLISTED).copied() {
            let name = SettingsPage::parse(page.id());
            assert!(name.is_some(), "{} is not a door's page name", page.id());
            if let Some(name) = name {
                let sent = Door::Settings(name).to_args();
                assert_eq!(read(&sent), Ok(Event::Select(page)));
            }
        }
    }

    #[test]
    fn every_module_a_page_falls_back_to_leads_callers_to_that_page() {
        let listed = Page::GROUPS.into_iter().flatten();
        for page in listed.chain(&Page::UNLISTED).copied() {
            if let Home::Module(modules) = page.home() {
                for module in modules.split(' ') {
                    let name = settings_page_for(module);
                    assert_eq!(
                        name.as_ref().map(SettingsPage::as_str),
                        Some(page.id()),
                        "{module}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_door_opens_the_named_page() {
        assert_eq!(through(State::default(), "sound").page(), Page::Sound);
    }

    #[test]
    fn a_page_not_written_yet_opens_its_placeholder() {
        let state = through(State::default(), "printers");
        assert!(matches!(view(&state).map(|v| v.body), Ok(Body::Empty(_))));
        let state = through(state, "keyboard");
        assert!(matches!(
            view(&state).map(|v| v.body),
            Ok(Body::Elsewhere(_))
        ));
    }

    #[test]
    fn an_unknown_page_leaves_settings_where_it_was() {
        assert_eq!(
            read(&args(&["--page", "wifi"])),
            Err(Refused::UnknownPage("wifi".into()))
        );
        let state = through(State::default(), "sound");
        assert_eq!(through(state, "wifi").page(), Page::Sound);
    }

    #[test]
    fn what_the_shared_parser_refuses_is_refused_and_never_guessed_at() {
        for list in [
            &["--page"][..],
            &["--page", "Sound"],
            &["--page=sound"],
            &["sound"],
            &["--grove", "rust"],
            &[],
        ] {
            let refused = read(&args(list));
            assert!(matches!(refused, Err(Refused::Arguments(_))), "{list:?}");
        }
    }
}
