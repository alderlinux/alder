//! Which apps are installed, and (in later modules) how work is handed to them.
//!
//! Ring 1 (model and ports), tier core. No filesystem, clock, environment, process or toolkit
//! access: the adapter (`alder-apps-gio`) provides those and implements the ports.
//!
//! - [`catalog`]: [`AppEntry`], [`MimeType`], the [`Apps`] port, its in-memory [`FakeApps`], the
//!   desktop-entry parser [`parse_entry`] and the conformance suite an adapter must pass.
//!
//! - [`open`]: `Target`, `offers`, `plan`, `Launcher` with `FakeLauncher`, and the driver `run`.
//! - [`door`]: [`Door`](door::Door), each Alder app's way in, with `to_args` and [`door::parse`].
//!
//! # Public API of `open` and `door`
//!
//! | Name | What it is |
//! | --- | --- |
//! | [`open::Target`], [`open::PathTarget`], [`open::Url`], [`open::NewGroveDraft`], [`open::StarterDistro`] | what to open: a path (with its `Location`, kind, line and column, type), a link, an app, a grove, a non-creating New grove pre-fill, a Settings page |
//! | [`open::Role`] | what an app is for: Terminal, Editor, Code, Files, Browser, Groves, Monitor, Settings |
//! | [`open::Snapshot`] | what is installed, as data; [`open::Snapshot::read`] fills it from [`Apps`] |
//! | [`open::offers`] | `(target, snapshot, groves) -> Vec<Offer>`, pure and total |
//! | [`open::Offer`], [`open::OpenLabel`], [`open::Detail`], [`open::What`] | one thing to do, its closed-set label and second line; `Offer::action()` is the kit's `Action` |
//! | [`open::plan`] | `(offer, snapshot, groves) -> Result<Vec<Step>, Refused>`, pure and total |
//! | [`open::Step`], [`open::Launch`], [`open::Refused`] | the plan's closed vocabulary |
//! | [`open::choices`], [`open::Choices`], [`open::Choice`] | the rows of Open with for one file: the default, the other host handlers, the apps of **running** groves (`in_groves`; `stopped_groves` apart), and "Other application…"; `Choice::always` is `Some(mime)` exactly where Always may be offered (see below) |
//! | [`open::Choice::offer`], [`open::plan_many`] | a chosen row to the [`open::Offer`] for [`open::plan`] (one file), or several files of one known type to one plan with one launch |
//! | [`open::Launcher`], [`open::FakeLauncher`], [`open::LaunchError`] | the port that starts another app's process, and its recording fake |
//! | [`open::run`], [`open::RunError`] | carries a plan out against `Groves` and a `Launcher`, stopping at the first failure |
//! | [`open::OpenProvider`], [`open::commands`], [`open::command`], [`open::entry_id`] | the palette rows for a target as an `alder_command::Provider`; the shared commands and default chords (Open in Terminal Ctrl+Alt+T, Open in VS Code Ctrl+Alt+C) to add to an app's `CommandTable`; running an entry gives back the `Offer`, and nothing is launched |
//! | [`door::Door`], [`door::DoorApp`], [`door::parse`] | each Alder app's way in; `parse(app, &door.to_args()) == Ok(door)` |
//!
//! # First-run New grove handoff for Terminal (16g, #1085)
//!
//! Terminal's first-run sheet lets the user pick a starting distribution (`StarterDistro::Fedora`,
//! `StarterDistro::Ubuntu`, or `StarterDistro::Arch`) and hand off to Groves' New grove sheet
//! without creating anything on its own:
//!
//! 1. Build `NewGroveDraft::new(distro).with_name(GroveName::parse("work")?)` (or omit `with_name`
//!    to use Groves' default name for that distribution).
//! 2. Pass `Target::NewGrove(draft)` to [`open::offers`] and [`open::plan`] against the app
//!    catalogue [`open::Snapshot`], then run the plan through [`open::run`] with a [`open::Launcher`].
//! 3. The plan produces `[Step::Launch(Launch::Door(Door::GrovesNew(draft)))]`, serialized as
//!    `--new-grove <fedora|ubuntu|arch> [--name <grove>]` — never a command, path, or arbitrary
//!    image. If Groves is not installed, `offers` is empty and `plan` returns
//!    `Err(Refused::NotInstalled(Role::Groves))`.
//! 4. Groves receives the door on both cold launch and forwarded existing-window activation and
//!    opens its New grove sheet pre-filled with that distribution and name. Confirmation,
//!    duplicate-name collision handling, and default-for-tabs selection stay inside Groves;
//!    activating or cancelling changes zero user data.
//! 5. Generic activation (`Target::App(DoorApp::Groves.app_id())` -> `Launch::Activate(...)`, used
//!    by Welcome and Terminal's generic "New grove…" entry) is unchanged.
//!
//! # Open with: how a choice reaches `plan` and `run`
//!
//! `choices(&path_target, &snapshot, &groves)` lists; the dialog filters and draws; the person's
//! row is a [`open::Choice`]; `choice.offer(target)` (or `choice.offers(&targets)` and
//! `plan_many`) gives the offers `plan` accepts, and [`open::run`] carries the steps out with a
//! `Launcher`. `Always` calls `Apps::set_default(type, app)` first, only when `choice.always` is
//! `Some`, which is: on this computer, the app declares the file's type. A grove's app and
//! "Other application…" never offer it.
//!
//! - A grove's exported app is listed only for a file inside that grove, and is launched with the
//!   path the grove's home has on the host (it is bound onto itself); `plan` refuses any other
//!   path, a changed or missing app, an app that is not that grove's, and a home that moved. No
//!   host handler is assumed to be installed in a grove, no mapping is made up (#1074), and a
//!   host choice never launches a grove's app.
//! - Running only: a stopped grove's choices are in `stopped_groves`, carry `starts`, and `plan`
//!   starts the grove only for an offer that says so. A choice made while the grove ran, and
//!   stale, is refused with `GroveStopped`.
//! - A file's existence and identity are not known here: the caller checks the file at selection.
//! - Example with fakes: `open::tests::choose_tests` (default, two alternatives, two grove
//!   choices, several files).
//!
//! # Public API of `catalog`
//!
//! The app issues are written against these names. After this crate's first release a change to
//! a signature below is a new issue, not a drive-by.
//!
//! | Name | What it is |
//! | --- | --- |
//! | [`AppEntry`] | one installed app: id, names, keywords, icon, categories, MIME types, actions, `shown`, [`Origin`] |
//! | [`Origin`] | [`Origin::Host`], [`Origin::Flatpak`], [`Origin::Grove`] with a [`GroveName`] |
//! | [`MimeType`] | `type/subtype`, grammar checked, lower case |
//! | [`Apps`] | the port: `list`, `handlers_for`, `default_for`, `set_default`, `default_terminal`, `startup`, `set_startup`, `watch` |
//! | [`AppsError`] | the one error type of the port |
//! | [`Change`], [`Subscription`] | what `watch` announces, and the guard that ends it |
//! | [`FakeApps`], [`Fixture`], [`Request`] | the in-memory implementation, its starting state and the log of changes it was asked for |
//! | [`parse_entry`] | desktop-entry text to an [`AppEntry`], total |
//! | [`conformance`] | the suite every [`Apps`] implementation passes |

pub mod catalog;
pub mod door;
pub mod open;

pub use catalog::{
    Action, AppEntry, Apps, AppsError, Change, FakeApps, Fixture, GroveName, IconName, MimeError,
    MimeType, Origin, Request, Subscription, conformance, parse_entry,
};
