use alder_domain::AppId;
use core::fmt;

use super::entry::AppEntry;
use super::mime::MimeType;

/// Why a call on [`Apps`] failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AppsError {
    /// No installed app has this id.
    UnknownApp(AppId),
    /// The app does not open this type (or is not shown), so it cannot be its default.
    NotAHandler {
        /// The app asked to be the default.
        app: AppId,
        /// The type it was asked to open.
        mime: MimeType,
    },
    /// The desktop's settings or app database could not be reached. Trying again may work.
    Unavailable(String),
    /// The desktop refused. The words are for a log, not for the user.
    Refused(String),
}

impl fmt::Display for AppsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownApp(app) => write!(f, "no app {app} is installed"),
            Self::NotAHandler { app, mime } => write!(f, "{app} does not open {mime}"),
            Self::Unavailable(why) => write!(f, "the app database is unavailable: {why}"),
            Self::Refused(why) => write!(f, "refused: {why}"),
        }
    }
}

impl std::error::Error for AppsError {}

/// What `watch` announces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// An app was installed.
    Installed(AppId),
    /// An app was removed.
    Removed(AppId),
    /// An installed app's entry changed (its name, icon, types, ...).
    Updated(AppId),
    /// The default app for a type changed.
    DefaultChanged(MimeType),
    /// An app was added to or removed from the startup apps.
    StartupChanged(AppId),
}

/// Keeps a `watch` alive. Dropping it ends the watch: the callback is not called afterwards.
pub type Subscription = Box<dyn core::any::Any>;

/// The installed apps, and the user's choices among them.
///
/// The one description of "what is installed": the launcher and taskbar, Files' Open with,
/// Monitor's app names, Settings' Default apps and startup apps. The adapter (`alder-apps-gio`)
/// and [`FakeApps`](super::FakeApps) both implement it, and both pass
/// [`conformance`](super::conformance), so each method's contract below is the contract of the
/// real thing. Every method takes `&self`: an implementation keeps its own interior state.
///
/// All lists are in **list order**: by name, compared without regard to case, then by id. An app
/// appears once per id.
pub trait Apps {
    /// Every installed app, including those that are not [`shown`](AppEntry::shown) (they can
    /// still handle a type). Callers that draw a list keep the shown ones.
    ///
    /// # Errors
    /// [`AppsError::Unavailable`] if the database cannot be read.
    fn list(&self) -> Result<Vec<AppEntry>, AppsError>;

    /// The shown apps that open `mime`, the one that opens it by default first and the others in
    /// list order. Empty if none does (not an error).
    ///
    /// # Errors
    /// [`AppsError::Unavailable`] if the database cannot be read.
    fn handlers_for(&self, mime: &MimeType) -> Result<Vec<AppEntry>, AppsError>;

    /// The app that opens `mime`: the one chosen with [`set_default`](Self::set_default) while it
    /// is still installed, shown and opening the type, else the first of
    /// [`handlers_for`](Self::handlers_for). `None` if nothing opens it. Always equal to
    /// `handlers_for(mime)`'s first element.
    ///
    /// # Errors
    /// [`AppsError::Unavailable`] if the database cannot be read.
    fn default_for(&self, mime: &MimeType) -> Result<Option<AppEntry>, AppsError>;

    /// Makes `app` the default for `mime`. Choosing what is already the default succeeds and
    /// announces nothing.
    ///
    /// # Errors
    /// [`AppsError::UnknownApp`] if `app` is not installed; [`AppsError::NotAHandler`] if it is
    /// not shown or does not list `mime`; [`AppsError::Unavailable`] or [`AppsError::Refused`] if
    /// the desktop will not store it. On an error nothing changed.
    fn set_default(&self, mime: &MimeType, app: &AppId) -> Result<(), AppsError>;

    /// The user's terminal, the app "Open in Terminal" starts: an installed app, or `None` if the
    /// system has none.
    ///
    /// # Errors
    /// [`AppsError::Unavailable`] if the database cannot be read.
    fn default_terminal(&self) -> Result<Option<AppEntry>, AppsError>;

    /// The apps that start when the user logs in, in list order. An app that was uninstalled is
    /// not listed.
    ///
    /// # Errors
    /// [`AppsError::Unavailable`] if the settings cannot be read.
    fn startup(&self) -> Result<Vec<AppEntry>, AppsError>;

    /// Adds `app` to (`on`) or removes it from the startup apps. Asking for the state it is in
    /// succeeds and announces nothing.
    ///
    /// # Errors
    /// [`AppsError::UnknownApp`] if `app` is not installed; [`AppsError::Unavailable`] or
    /// [`AppsError::Refused`] if the desktop will not store it. On an error nothing changed.
    fn set_startup(&self, app: &AppId, on: bool) -> Result<(), AppsError>;

    /// Calls `on_change` for every [`Change`] from now on, including those this instance made
    /// through the setters above, until the returned [`Subscription`] is dropped. The callback runs
    /// on the thread of the instance's main loop and must not call back into this instance.
    fn watch(&self, on_change: Box<dyn Fn(&Change)>) -> Subscription;
}
