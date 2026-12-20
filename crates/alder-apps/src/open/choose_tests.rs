//! Open with: the choices for a file, and how a chosen one reaches `plan` and `run` (#1089).

use super::super::choose::{Choice, choices, plan_many};
use super::*;
use crate::catalog::Origin;

const MD: &str = "text/markdown";

fn grove_app(id: &str, grove: &str, types: &[&str]) -> AppEntry {
    AppEntry {
        origin: Origin::Grove(
            crate::catalog::GroveName::parse(grove).unwrap_or_else(|| panic!("grove {grove}")),
        ),
        ..app(id, id, types)
    }
}

/// The fixture of the mockup: a default, two others, a grove with two apps, a stopped grove with
/// one, an app that does not declare the type.
fn md_snapshot() -> Snapshot {
    let mut s = snapshot();
    s.apps.extend([
        app("org.example.Writer", "Writer", &[MD]),
        app("org.example.Notes", "Notes", &[MD, "text/plain"]),
        app("org.example.Slides", "Slides", &["application/pdf"]),
        grove_app("rust.vim", "rust", &[MD]),
        grove_app("rust.helix", "rust", &[MD]),
        grove_app("rust.other", "rust", &["image/png"]),
        grove_app("web.vim", "web", &[MD]),
        grove_app("old.vim", "old", &[MD]),
    ]);
    s.defaults
        .push((mime(MD), AppId::new("org.example.Writer")));
    s
}

fn md(path: &str) -> PathTarget {
    file(path).with_mime(mime(MD))
}

fn ids(c: &[Choice]) -> Vec<&str> {
    c.iter().map(|c| c.app.as_str()).collect()
}

#[test]
fn a_file_lists_the_default_the_others_the_running_grove_and_the_rest() {
    let c = choices(
        &md("/home/u/Groves/rust/notes.md"),
        &md_snapshot(),
        &groves(),
    );
    assert_eq!(
        c.default.as_ref().map(|d| d.app.as_str()),
        Some("org.example.Writer")
    );
    assert_eq!(ids(&c.others), ["org.example.Notes"]);
    assert_eq!(ids(&c.in_groves), ["rust.vim", "rust.helix"]);
    assert!(
        c.in_groves
            .iter()
            .all(|g| g.place == Place::Grove(g_("rust")) && g.starts.is_none())
    );
    assert!(c.stopped_groves.is_empty());
    // Other application: shown host apps that open something and were not listed above.
    let other = ids(&c.other_applications);
    assert!(other.contains(&"org.example.Slides") && other.contains(&"org.example.Viewer"));
    assert!(!other.contains(&"org.example.Writer") && !other.iter().any(|i| i.contains("vim")));
    assert!(c.other_applications.iter().all(|o| o.always.is_none()));
}

fn g_(n: &str) -> GroveName {
    g(n)
}

#[test]
fn always_is_allowed_only_on_this_computer_for_a_type_the_app_declares() {
    let c = choices(
        &md("/home/u/Groves/rust/notes.md"),
        &md_snapshot(),
        &groves(),
    );
    let host = c.default.iter().chain(&c.others);
    assert!(host.clone().count() == 2 && host.into_iter().all(|h| h.always == Some(mime(MD))));
    assert!(c.in_groves.iter().all(|g| g.always.is_none()));
    // A file of unknown type has no Always at all, and no default.
    let unknown = choices(&file("/home/u/x"), &md_snapshot(), &groves());
    assert!(unknown.default.is_none() && unknown.others.is_empty());
    assert!(!unknown.other_applications.is_empty());
    assert!(
        unknown
            .other_applications
            .iter()
            .all(|o| o.always.is_none())
    );
}

#[test]
fn a_file_outside_a_grove_gets_no_grove_choices_and_a_folder_gets_none_at_all() {
    let c = choices(&md("/home/u/Documents/a.md"), &md_snapshot(), &groves());
    assert!(c.in_groves.is_empty() && c.stopped_groves.is_empty());
    let other_grove = choices(&md("/home/u/Groves/web/a.md"), &md_snapshot(), &groves());
    assert!(other_grove.in_groves.is_empty());
    assert_eq!(ids(&other_grove.stopped_groves), ["web.vim"]);
    let deleting = choices(&md("/home/u/Groves/old/a.md"), &md_snapshot(), &groves());
    assert!(deleting.in_groves.is_empty() && deleting.stopped_groves.is_empty());
    let dir = PathTarget::new("/home/u".into(), EntryKind::Folder, &roots()).with_mime(mime(MD));
    assert_eq!(choices(&dir, &md_snapshot(), &groves()), Choices::default());
}

use super::super::choose::Choices;

#[test]
fn a_grove_apps_default_is_never_the_hosts() {
    let mut snap = md_snapshot();
    snap.defaults = vec![(mime(MD), AppId::new("rust.vim"))];
    let c = choices(&md("/home/u/a.md"), &snap, &groves());
    assert_eq!(
        c.default.as_ref().map(|d| d.app.as_str()),
        Some("org.example.Writer")
    );
    assert!(
        !c.others
            .iter()
            .chain(&c.default)
            .any(|c| c.app.as_str() == "rust.vim")
    );
}

fn open_steps(
    c: &Choice,
    t: &PathTarget,
    snap: &Snapshot,
    gs: &[GroveInfo],
) -> Result<Vec<Step>, Refused> {
    plan(&c.offer(t.clone()), snap, gs)
}

#[test]
fn default_two_alternatives_and_two_grove_choices_reach_the_launcher() {
    let snap = md_snapshot();
    let gs = groves();
    let t = md("/home/u/Groves/rust/notes.md");
    let c = choices(&t, &snap, &gs);
    let pick: Vec<&Choice> = c
        .default
        .iter()
        .chain(&c.others)
        .chain(&c.in_groves)
        .collect();
    assert_eq!(pick.len(), 4);
    let fake = FakeGroves::new("/home/u/Groves", &[row("rust", "running")]);
    let launcher = FakeLauncher::new();
    for ch in &pick {
        let steps = open_steps(ch, &t, &snap, &gs).unwrap_or_default();
        assert_eq!(run(&steps, &fake, &launcher), Ok(()));
    }
    assert_eq!(
        launcher.launched(),
        [
            "org.example.Writer",
            "org.example.Notes",
            "rust.vim",
            "rust.helix"
        ]
        .map(|a| Launch::OpenWith {
            app: AppId::new(a),
            paths: vec!["/home/u/Groves/rust/notes.md".into()]
        })
    );
    assert!(fake.requests().is_empty(), "a running grove is not started");
}

#[test]
fn a_chosen_other_application_opens_a_file_it_does_not_declare() {
    let snap = md_snapshot();
    let t = md("/home/u/a.md");
    let c = choices(&t, &snap, &groves());
    let slides = c
        .other_applications
        .iter()
        .find(|o| o.app.as_str() == "org.example.Slides");
    let steps = slides.map(|s| open_steps(s, &t, &snap, &groves()));
    assert_eq!(
        steps,
        Some(Ok(vec![Step::Launch(Launch::OpenWith {
            app: AppId::new("org.example.Slides"),
            paths: vec!["/home/u/a.md".into()]
        })]))
    );
}

#[test]
fn a_stopped_grove_is_started_only_when_the_choice_said_so() {
    let snap = md_snapshot();
    let t = md("/home/u/Groves/web/a.md");
    let c = choices(&t, &snap, &groves());
    let stopped = c
        .stopped_groves
        .first()
        .cloned()
        .unwrap_or_else(|| panic!("stopped choice"));
    assert_eq!(stopped.starts, Some(g("web")));
    assert_eq!(
        stopped.offer(t.clone()).detail.text().as_deref(),
        Some("web is stopped; starts it first")
    );
    assert_eq!(
        open_steps(&stopped, &t, &snap, &groves()),
        Ok(vec![
            Step::StartGrove(g("web")),
            Step::Launch(Launch::OpenWith {
                app: AppId::new("web.vim"),
                paths: vec!["/home/u/Groves/web/a.md".into()]
            })
        ])
    );
    // The same choice made while the grove ran, now stale: no silent start.
    let running_choice = Choice {
        starts: None,
        ..stopped
    };
    assert_eq!(
        open_steps(&running_choice, &t, &snap, &groves()),
        Err(Refused::GroveStopped(g("web")))
    );
}

#[test]
fn changed_missing_and_inaccessible_choices_are_refused() {
    let snap = md_snapshot();
    let t = md("/home/u/Groves/rust/notes.md");
    let gs = groves();
    let c = choices(&t, &snap, &gs);
    let vim = c
        .in_groves
        .first()
        .cloned()
        .unwrap_or_else(|| panic!("grove choice"));
    let host = c.default.clone().unwrap_or_else(|| panic!("default"));

    // The app was uninstalled.
    let mut gone = snap.clone();
    gone.apps.retain(|a| a.id != vim.app);
    assert_eq!(
        open_steps(&vim, &t, &gone, &gs),
        Err(Refused::AppGone(vim.app.clone()))
    );
    // The app is no longer the grove's (re-exported from the host, or from another grove).
    let mut moved = snap.clone();
    for a in &mut moved.apps {
        if a.id == vim.app {
            a.origin = Origin::Host;
        }
    }
    assert_eq!(
        open_steps(&vim, &t, &moved, &gs),
        Err(Refused::AppNotHere(vim.app.clone()))
    );
    let mut elsewhere = snap.clone();
    for a in &mut elsewhere.apps {
        if a.id == vim.app {
            a.origin = grove_app("x", "web", &[]).origin;
        }
    }
    assert_eq!(
        open_steps(&vim, &t, &elsewhere, &gs),
        Err(Refused::AppNotHere(vim.app.clone()))
    );
    // A host choice whose app became a grove's would start that grove: refused.
    let mut became = snap.clone();
    for a in &mut became.apps {
        if a.id == host.app {
            a.origin = grove_app("x", "rust", &[]).origin;
        }
    }
    assert_eq!(
        open_steps(&host, &t, &became, &gs),
        Err(Refused::AppNotHere(host.app.clone()))
    );
    // The grove is gone, is being deleted, or lives somewhere else than the path says.
    assert_eq!(
        open_steps(&vim, &t, &snap, &[]),
        Err(Refused::GroveGone(g("rust")))
    );
    let mut moved_home = gs.clone();
    for i in &mut moved_home {
        i.home = "/srv/other/rust".into();
    }
    assert_eq!(
        open_steps(&vim, &t, &snap, &moved_home),
        Err(Refused::PathOutsidePlace)
    );
    // The file is not in the grove the choice is for: no host path is passed into it.
    let outside = md("/home/u/Documents/a.md");
    assert_eq!(
        open_steps(&vim, &outside, &snap, &gs),
        Err(Refused::PathOutsidePlace)
    );
    let sibling = md("/home/u/Groves/web/a.md");
    assert_eq!(
        open_steps(&vim, &sibling, &snap, &gs),
        Err(Refused::PathOutsidePlace)
    );
}

#[test]
fn several_files_of_one_type_open_in_one_launch() {
    let snap = md_snapshot();
    let gs = groves();
    let ts = [
        md("/home/u/Groves/rust/a.md"),
        md("/home/u/Groves/rust/b/c.md"),
    ];
    let c = choices(&ts[0], &snap, &gs);
    for ch in c.default.iter().chain(&c.in_groves) {
        let steps = plan_many(&ch.offers(&ts), &snap, &gs);
        assert_eq!(
            steps,
            Ok(vec![Step::Launch(Launch::OpenWith {
                app: ch.app.clone(),
                paths: vec![
                    "/home/u/Groves/rust/a.md".into(),
                    "/home/u/Groves/rust/b/c.md".into()
                ],
            })])
        );
    }
    // One of them outside the grove: nothing opens.
    let vim = c
        .in_groves
        .first()
        .cloned()
        .unwrap_or_else(|| panic!("grove choice"));
    let mixed_place = [ts[0].clone(), md("/home/u/Documents/c.md")];
    assert_eq!(
        plan_many(&vim.offers(&mixed_place), &snap, &gs),
        Err(Refused::PathOutsidePlace)
    );
    // Mixed types, unknown types, nothing, and a folder are refused.
    let mixed_type = [
        ts[0].clone(),
        file("/home/u/Groves/rust/x.png").with_mime(mime("image/png")),
    ];
    let host = c.default.clone().unwrap_or_else(|| panic!("default"));
    assert_eq!(
        plan_many(&host.offers(&mixed_type), &snap, &gs),
        Err(Refused::MixedSelection)
    );
    assert_eq!(
        plan_many(&host.offers(&[file("/home/u/a")]), &snap, &gs),
        Err(Refused::MixedSelection)
    );
    assert_eq!(plan_many(&[], &snap, &gs), Err(Refused::MixedSelection));
    let dir = PathTarget::new("/home/u".into(), EntryKind::Folder, &roots()).with_mime(mime(MD));
    assert_eq!(
        plan_many(&host.offers(&[dir]), &snap, &gs),
        Err(Refused::MixedSelection)
    );
    // Offers that differ in more than the path are not one choice.
    let mut two = host.offers(&ts);
    if let Some(o) = two.last_mut() {
        o.what = What::Open(AppId::new("org.example.Notes"));
    }
    assert_eq!(plan_many(&two, &snap, &gs), Err(Refused::MixedSelection));
    // The generic chooser action is still there for callers that only want the dialog.
    let asks = offers(&Target::Path(ts[0].clone()), &snap, &gs);
    assert!(
        asks.iter()
            .any(|o| o.what == What::Choose && o.label == OpenLabel::OpenWith)
    );
}

proptest! {
    // OP5 choice_stays_put: whatever the catalogue and the groves, a choice from `choices` either
    // is refused or runs exactly where it says: a host choice never starts a grove or a grove's
    // app; a grove choice names only its own grove's app and a path under that grove's home.
    #[test]
    fn op5_choice_stays_put(t in any_target(), drop_groves in 0usize..4, mutate in 0usize..12) {
        let Target::Path(mut p) = t else { return Ok(()) };
        p.mime = Some(mime(MD));
        let mut snap = md_snapshot();
        if let Some(a) = snap.apps.get_mut(mutate) {
            a.origin = Origin::Host; // a changed catalogue between listing and choosing
        }
        let mut gs = groves();
        gs.truncate(gs.len().saturating_sub(drop_groves));
        let listed = choices(&p, &md_snapshot(), &groves());
        let all = listed.default.iter().chain(&listed.others).chain(&listed.in_groves)
            .chain(&listed.stopped_groves).chain(&listed.other_applications);
        for ch in all {
            let Ok(steps) = plan(&ch.offer(p.clone()), &snap, &gs) else { continue };
            for s in &steps {
                match (s, &ch.place) {
                    (Step::StartGrove(n), Place::Grove(placed)) => {
                        prop_assert_eq!(n, placed);
                        prop_assert_eq!(&ch.starts, &Some(placed.clone()));
                    }
                    (Step::StartGrove(_), Place::Host) => prop_assert!(false, "host started a grove"),
                    (Step::Launch(Launch::OpenWith { app, paths }), place) => {
                        let origin = snap.find(app).map(|a| a.origin.clone());
                        match place {
                            Place::Host => prop_assert!(!matches!(origin, Some(Origin::Grove(_)))),
                            Place::Grove(placed) => {
                                prop_assert!(matches!(origin, Some(Origin::Grove(n)) if n.as_str() == placed.as_str()));
                                prop_assert_eq!(p.location.grove(), Some(placed));
                                let home = gs.iter().find(|i| &i.name == placed).map(|i| i.home.clone());
                                prop_assert!(home.is_some_and(|h| paths.iter().all(|x| x.starts_with(&h))));
                            }
                        }
                    }
                    (Step::Launch(_), _) => prop_assert!(false, "an Open choice launches OpenWith only"),
                }
            }
        }
    }
}
