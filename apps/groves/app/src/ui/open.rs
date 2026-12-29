//! Groves' "Open terminal", "Open VS Code" and "Open home in Files" are `alder-apps` offers: the
//! same plan the launcher, Files and Monitor carry out for a grove (#476). This module builds
//! the offer for one grove, plans it, and says what went wrong in Groves' words. It holds no
//! toolkit and starts nothing itself: the worker hands the plan to the adapter's launcher.

use std::path::{Path, PathBuf};

use alder_apps::door::Place;
use alder_apps::open::{
    EntryKind, Launch, LaunchError, OpenLabel, PathTarget, Refused, Role, Snapshot, Step, Target,
    offers, plan,
};
use groves_core::curated::Tile;
use groves_core::location::Roots;
use groves_core::port::{GroveInfo, GroveState};
use groves_kernel::GroveName;

/// What the user asked to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// "Open in Terminal", inside the grove.
    Terminal,
    /// "Open in VS Code", attached to the grove.
    Code,
    /// "Show in Files", the grove's home.
    Files,
}

impl Job {
    const fn label(self) -> OpenLabel {
        match self {
            Self::Terminal => OpenLabel::Terminal,
            Self::Code => OpenLabel::Code,
            Self::Files => OpenLabel::ShowInFiles,
        }
    }
}

/// The grove as the plan needs it. `folder` is where the terminal starts and VS Code opens: the
/// grove's `Projects` folder when it has one, else its home. A stopped grove is given as
/// running, because Groves starts it with its own machinery before the launch.
pub struct Subject {
    /// The grove.
    pub name: GroveName,
    /// Where the work is.
    pub folder: PathBuf,
    /// Its state.
    pub state: GroveState,
}

/// What to carry out, or why not, in the words for a toast.
///
/// # Errors
///
/// The sentence a toast shows when nothing can be opened.
pub fn launches(
    job: Job,
    subject: &Subject,
    roots: &Roots,
    snapshot: &Snapshot,
) -> Result<Vec<Launch>, String> {
    let info = GroveInfo {
        name: subject.name.clone(),
        monogram: subject.name.as_str().chars().next().unwrap_or('?'),
        dye: Tile::Slate,
        state: subject.state.clone(),
        updates: None,
        is_default: false,
        home: subject.folder.clone(),
    };
    let infos = [info];
    let target = match job {
        Job::Terminal | Job::Code => Target::Grove(subject.name.clone()),
        Job::Files => Target::Path(PathTarget::new(
            subject.folder.clone(),
            EntryKind::Folder,
            roots,
        )),
    };
    let wanted = |place: &Place| match job {
        Job::Terminal | Job::Code => *place == Place::Grove(subject.name.clone()),
        Job::Files => true,
    };
    let offer = offers(&target, snapshot, &infos)
        .into_iter()
        .find(|o| o.label == job.label() && wanted(&o.place))
        .ok_or_else(|| not_installed(job))?;
    let steps = plan(&offer, snapshot, &infos).map_err(|r| refused(job, &r))?;
    Ok(steps
        .into_iter()
        .filter_map(|s| match s {
            Step::Launch(l) => Some(l),
            // Groves starts a stopped grove itself, before it launches anything.
            Step::StartGrove(_) => None,
        })
        .collect())
}

fn not_installed(job: Job) -> String {
    match job {
        Job::Terminal => "No terminal is installed".to_owned(),
        Job::Code => "VS Code is not installed".to_owned(),
        Job::Files => "Files is not installed".to_owned(),
    }
}

fn refused(job: Job, why: &Refused) -> String {
    match why {
        Refused::NotInstalled(Role::Terminal) | Refused::NotInstalled(Role::Code) => {
            not_installed(job)
        }
        other => format!("Could not open it: {other}"),
    }
}

/// What a failed launch says in a toast.
#[must_use]
pub fn failed(job: Job, error: &LaunchError) -> String {
    match error {
        LaunchError::NoTerminal => not_installed(Job::Terminal),
        LaunchError::NotInstalled(_) => not_installed(job),
        LaunchError::Failed(why) => format!("Could not open it: {why}"),
    }
}

/// The grove a door (`groves --grove NAME`, or the `show-grove` action) names, among the groves
/// there are. An unknown name names none: the window stays where it was.
#[must_use]
pub fn grove_named<'a>(known: impl IntoIterator<Item = &'a str>, name: &str) -> Option<&'a str> {
    known.into_iter().find(|k| *k == name)
}

/// What a Groves door (`groves --grove NAME` or `groves --new-grove DISTRO [--name NAME]`)
/// asks the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrovesDoor {
    /// Focus an existing grove's detail page, if it exists.
    Show(GroveName),
    /// Open the non-creating New grove sheet pre-filled with a validated starter choice (#1085).
    NewGrove(alder_apps::door::NewGroveDraft),
}

/// Read a command line as a Groves door, if it is one.
#[must_use]
pub fn door_request(args: &[std::ffi::OsString]) -> Option<GrovesDoor> {
    match alder_apps::door::parse(alder_apps::door::DoorApp::Groves, args) {
        Ok(alder_apps::door::Door::Groves(name)) => Some(GrovesDoor::Show(name)),
        Ok(alder_apps::door::Door::GrovesNew(draft)) => Some(GrovesDoor::NewGrove(draft)),
        Ok(_) | Err(_) => None,
    }
}

/// The grove a command line asks for, if it is a Groves door.
#[cfg(test)]
#[must_use]
pub fn door_grove(args: &[std::ffi::OsString]) -> Option<GroveName> {
    match door_request(args) {
        Some(GrovesDoor::Show(name)) => Some(name),
        Some(GrovesDoor::NewGrove(_)) | None => None,
    }
}

/// Where a grove's work is: its `Projects` folder when it has one, else its home.
#[must_use]
pub fn folder_of(home: &Path) -> PathBuf {
    let projects = home.join("Projects");
    if projects.is_dir() {
        projects
    } else {
        home.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_apps::open::{FakeLauncher, Launcher};
    use alder_apps::{AppEntry, FakeApps};
    use alder_domain::AppId;

    fn roots() -> Roots {
        Roots {
            home: "/home/u".into(),
            groves: "/home/u/Groves".into(),
        }
    }

    fn subject(state: GroveState) -> Subject {
        Subject {
            name: GroveName::parse("work").unwrap(),
            folder: "/home/u/Groves/work".into(),
            state,
        }
    }

    fn installed(ids: &[&str]) -> Snapshot {
        let apps = FakeApps::with_entries(
            ids.iter()
                .map(|i| AppEntry::new(AppId::new(i), i))
                .collect(),
        );
        Snapshot::read(&apps, &[]).unwrap()
    }

    #[test]
    fn the_terminal_button_is_the_terminal_offer_for_that_grove() {
        let snap = installed(&["dev.alderlinux.Terminal"]);
        let got = launches(
            Job::Terminal,
            &subject(GroveState::Running),
            &roots(),
            &snap,
        )
        .unwrap();
        assert_eq!(got.len(), 1);
        assert!(matches!(got[0], Launch::Door(_)), "{got:?}");
        // What a launcher does with it is recorded, nothing is started.
        let fake = FakeLauncher::new();
        fake.launch(&got[0]).unwrap();
        assert_eq!(fake.launched(), got);
    }

    #[test]
    fn a_stopped_grove_is_started_by_groves_so_the_plan_only_launches() {
        let snap = installed(&["dev.alderlinux.Terminal"]);
        let got = launches(
            Job::Terminal,
            &subject(GroveState::Stopped),
            &roots(),
            &snap,
        )
        .unwrap();
        assert_eq!(got.len(), 1, "no StartGrove step is carried out here");
    }

    #[test]
    fn no_terminal_and_no_vs_code_are_the_typed_refusals_in_groves_words() {
        let none = installed(&[]);
        assert_eq!(
            launches(
                Job::Terminal,
                &subject(GroveState::Running),
                &roots(),
                &none
            ),
            Err("No terminal is installed".to_owned())
        );
        assert_eq!(
            launches(Job::Code, &subject(GroveState::Running), &roots(), &none),
            Err("VS Code is not installed".to_owned())
        );
        assert_eq!(
            failed(Job::Terminal, &LaunchError::NoTerminal),
            "No terminal is installed"
        );
    }

    #[test]
    fn a_grove_that_is_not_ready_opens_nothing() {
        let snap = installed(&["dev.alderlinux.Terminal"]);
        assert!(
            launches(
                Job::Terminal,
                &subject(GroveState::Creating),
                &roots(),
                &snap
            )
            .is_err()
        );
    }

    #[test]
    fn home_in_files_shows_the_folder() {
        let snap = installed(&["dev.alderlinux.Files"]);
        let got = launches(Job::Files, &subject(GroveState::Stopped), &roots(), &snap).unwrap();
        assert_eq!(got, [Launch::ShowItems(vec!["/home/u/Groves/work".into()])]);
    }

    #[test]
    fn a_door_names_a_grove_and_an_unknown_name_names_none() {
        let args: Vec<std::ffi::OsString> = vec!["--grove".into(), "work".into()];
        assert_eq!(door_grove(&args).unwrap().as_str(), "work");
        assert_eq!(door_grove(&["--page".into(), "x".into()]), None);
        assert_eq!(door_grove(&[]), None);
        assert_eq!(grove_named(["work", "play"], "play"), Some("play"));
        assert_eq!(grove_named(["work", "play"], "ghost"), None);
    }

    #[test]
    fn a_new_grove_door_carries_a_validated_draft_and_rejects_invalid_choices() {
        use alder_apps::door::{NewGroveDraft, StarterDistro};

        let args: Vec<std::ffi::OsString> = vec![
            "--new-grove".into(),
            "fedora".into(),
            "--name".into(),
            "work".into(),
        ];
        assert_eq!(
            door_request(&args),
            Some(GrovesDoor::NewGrove(
                NewGroveDraft::new(StarterDistro::Fedora)
                    .with_name(GroveName::parse("work").unwrap())
            ))
        );
        assert_eq!(door_grove(&args), None);

        let arch_only: Vec<std::ffi::OsString> = vec!["--new-grove".into(), "arch".into()];
        assert_eq!(
            door_request(&arch_only),
            Some(GrovesDoor::NewGrove(NewGroveDraft::new(
                StarterDistro::Arch
            )))
        );

        for invalid in [
            vec!["--new-grove", "debian"],
            vec!["--new-grove", "/bin/sh"],
            vec!["--new-grove", "fedora", "--name", "../bad"],
            vec!["--name", "work"],
            vec!["--grove", "work", "--new-grove", "ubuntu"],
        ] {
            let os: Vec<std::ffi::OsString> = invalid.iter().map(Into::into).collect();
            assert_eq!(door_request(&os), None, "{invalid:?}");
        }
    }
}
