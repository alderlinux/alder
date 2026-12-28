//! The sidebar's pages, and the whole window as data.

use alder_view::{
    EmptyState, IconName, Label, Lead, Row, RowId, Section, Sidebar, Text, Trailing, ViewError,
};

use crate::power::{self, Power};
use crate::sound::{self, Sound};
use crate::updates::{self, Updates};
use crate::{About, Appearance, State, about, appearance};

/// A page of Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Network.
    Network,
    /// Bluetooth.
    Bluetooth,
    /// Sharing.
    Sharing,
    /// Displays.
    Displays,
    /// Sound.
    Sound,
    /// Printers.
    Printers,
    /// Power.
    Power,
    /// Appearance.
    Appearance,
    /// Desk & Taskbar.
    DeskAndTaskbar,
    /// Notifications.
    Notifications,
    /// Windows & Workspaces.
    WindowsAndWorkspaces,
    /// Keyboard.
    Keyboard,
    /// Mouse & Touchpad.
    MouseAndTouchpad,
    /// Apps.
    Apps,
    /// Privacy & Security.
    PrivacyAndSecurity,
    /// Accounts.
    Accounts,
    /// Backup.
    Backup,
    /// System Updates.
    SystemUpdates,
    /// Firmware.
    Firmware,
    /// About.
    About,
    /// Night light: a page with no sidebar row, for the door (quick settings' chevron).
    NightLight,
}

impl Page {
    /// The sidebar's three groups, in the order of `13-settings-appearance`.
    pub const GROUPS: [&'static [Self]; 3] = [
        &[
            Self::Network,
            Self::Bluetooth,
            Self::Sharing,
            Self::Displays,
            Self::Sound,
            Self::Printers,
            Self::Power,
        ],
        &[
            Self::Appearance,
            Self::DeskAndTaskbar,
            Self::Notifications,
            Self::WindowsAndWorkspaces,
            Self::Keyboard,
            Self::MouseAndTouchpad,
        ],
        &[
            Self::Apps,
            Self::PrivacyAndSecurity,
            Self::Accounts,
            Self::Backup,
            Self::SystemUpdates,
            Self::Firmware,
            Self::About,
        ],
    ];

    /// The pages with no sidebar row of their own: only the door opens them.
    pub const UNLISTED: [Self; 1] = [Self::NightLight];

    /// The sidebar row that is highlighted while the page is shown. Night light stands under
    /// Displays until it is drawn (#1450).
    pub const fn row(self) -> Self {
        if matches!(self, Self::NightLight) {
            Self::Displays
        } else {
            self
        }
    }

    /// The page's id: the sidebar row's, and the door's name for it.
    pub const fn id(self) -> &'static str {
        self.words().0
    }

    /// The page's name.
    pub const fn title(self) -> &'static str {
        self.words().1
    }

    /// The row's symbolic icon.
    pub const fn icon(self) -> &'static str {
        self.words().2
    }

    /// Where the page's settings are. Every page is named here: a page Alder writes moves its own
    /// line to [`Home::Written`].
    pub const fn home(self) -> Home {
        match self {
            Self::Appearance => Home::Written,
            Self::About => Home::Written,
            Self::Network => Home::Module("kcm_networkmanagement"),
            Self::Bluetooth => Home::Module("kcm_bluetooth"),
            Self::Sharing => Home::Nowhere(
                "To share a folder meanwhile, use net usershare add in a terminal. Others can reach it on a network marked Home or Work.",
            ),
            Self::Displays => Home::Module("kcm_kscreen"),
            Self::Sound => Home::Written,
            Self::Printers => Home::Nowhere(
                "To add or manage a printer meanwhile, open localhost:631 in a web browser and sign in with your own name and password.",
            ),
            Self::Power => Home::Written,
            Self::DeskAndTaskbar => Home::Nowhere(
                "Meanwhile, right-click an app on the taskbar to pin or unpin it. The desk\u{2019}s other choices are in the file ~/.config/alder/desk.toml.",
            ),
            Self::Notifications => Home::Module("kcm_notifications"),
            Self::WindowsAndWorkspaces => Home::Module("kcm_kwinoptions"),
            Self::Keyboard => Home::Module("kcm_keyboard"),
            Self::MouseAndTouchpad => Home::Module("kcm_mouse kcm_touchpad"),
            Self::Apps => Home::Module("kcm_componentchooser"),
            Self::PrivacyAndSecurity => Home::Module("kcm_screenlocker"),
            Self::Accounts => Home::Module("kcm_users"),
            Self::Backup => Home::Nowhere(
                "Meanwhile, use Files to copy what you want to keep to another drive.",
            ),
            Self::SystemUpdates => Home::Written,
            Self::Firmware => Home::Nowhere(
                "Meanwhile, run fwupdmgr update in a terminal to install what your machine\u{2019}s maker has published.",
            ),
            Self::NightLight => Home::Module("kcm_nightlight"),
        }
    }

    /// The page with this id.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::GROUPS
            .into_iter()
            .flatten()
            .chain(&Self::UNLISTED)
            .copied()
            .find(|page| page.id() == id)
    }

    const fn words(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Network => ("network", "Network", "wifi"),
            Self::Bluetooth => ("bluetooth", "Bluetooth", "bluetooth"),
            Self::Sharing => ("sharing", "Sharing", "share-2"),
            Self::Displays => ("displays", "Displays", "monitor"),
            Self::Sound => ("sound", "Sound", "volume-2"),
            Self::Printers => ("printers", "Printers", "printer"),
            Self::Power => ("power", "Power", "battery-medium"),
            Self::Appearance => ("appearance", "Appearance", "palette"),
            Self::DeskAndTaskbar => ("desk", "Desk & Taskbar", "panel-bottom"),
            Self::Notifications => ("notifications", "Notifications", "bell"),
            Self::WindowsAndWorkspaces => ("windows", "Windows & Workspaces", "app-window"),
            Self::Keyboard => ("keyboard", "Keyboard", "keyboard"),
            Self::MouseAndTouchpad => ("mouse", "Mouse & Touchpad", "mouse"),
            Self::Apps => ("apps", "Apps", "layout-grid"),
            Self::PrivacyAndSecurity => ("privacy", "Privacy & Security", "shield"),
            Self::Accounts => ("accounts", "Accounts", "users"),
            Self::Backup => ("backup", "Backup", "hard-drive"),
            Self::SystemUpdates => ("updates", "System Updates", "refresh-cw"),
            Self::Firmware => ("firmware", "Firmware", "cpu"),
            Self::About => ("about", "About", "info"),
            Self::NightLight => ("nightlight", "Night light", "moon"),
        }
    }
}

/// Where a page's settings are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Home {
    /// Alder's own page.
    Written,
    /// Not written yet: the KDE module (or modules, spaced) opens in its place.
    Module(&'static str),
    /// Not written yet, and KDE has no module for it in the image: what to use meanwhile.
    Nowhere(&'static str),
}

/// The modules' names as a sentence says them.
fn said(modules: &str) -> String {
    modules.replace(' ', " and ")
}

/// The one row of a page that opens in KDE's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere {
    /// "This page opens in KDE’s settings".
    pub title: Text,
    /// The module it opens, or that it would not open.
    pub hint: Text,
    /// The row's name for assistive technology.
    pub label: Label,
}

/// The content of the selected page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// The Appearance page.
    Appearance(Box<Appearance>),
    /// The Sound page.
    Sound(Box<Sound>),
    /// The Power page.
    Power(Box<Power>),
    /// The System Updates page.
    Updates(Box<Updates>),
    /// The About page.
    About(Box<About>),
    /// A page that opens in KDE's settings.
    Elsewhere(Elsewhere),
    /// A page that is not written yet and has nowhere else to go.
    Empty(EmptyState),
}

/// The whole window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// The navigation column.
    pub sidebar: Sidebar,
    /// The header's title: the selected page's name.
    pub title: Text,
    /// The page.
    pub body: Body,
}

fn row(page: Page, updates: u32) -> Result<Row, ViewError> {
    let (trailing, label) = if page == Page::SystemUpdates && updates > 0 {
        (
            Trailing::Count(updates),
            format!("{}, {updates} waiting", page.title()),
        )
    } else {
        (Trailing::None, page.title().to_owned())
    };
    Ok(Row {
        id: RowId::new(page.id())?,
        lead: Lead::Icon(IconName::new(page.icon())?),
        title: Text::new(page.title()),
        subtitle: None,
        trailing,
        label: Label::new(label)?,
        enabled: true,
    })
}

/// What the window shows. Refuses only if a literal here is not a valid view name, which a test
/// rules out for every page.
pub fn view(state: &State) -> Result<View, ViewError> {
    let sections = Page::GROUPS
        .into_iter()
        .map(|group| {
            Ok(Section {
                heading: None,
                rows: group
                    .iter()
                    .map(|page| row(*page, state.updates))
                    .collect::<Result<_, ViewError>>()?,
            })
        })
        .collect::<Result<Vec<_>, ViewError>>()?;
    let sidebar = Sidebar::new(
        Label::new("Settings pages")?,
        None,
        sections,
        Some(RowId::new(state.page.row().id())?),
    )?;
    let body = body(state)?;
    Ok(View {
        sidebar,
        title: Text::new(state.page.title()),
        body,
    })
}

fn body(state: &State) -> Result<Body, ViewError> {
    let page = state.page;
    Ok(match page.home() {
        Home::Written if page == Page::About => {
            Body::About(Box::new(about::view(state.machine.as_ref())?))
        }
        Home::Written if page == Page::Sound => Body::Sound(Box::new(sound::view(&state.sound)?)),
        Home::Written if page == Page::Power => Body::Power(Box::new(power::view(&state.power)?)),
        Home::Written if page == Page::SystemUpdates => {
            Body::Updates(Box::new(updates::view(&state.updates_page)?))
        }
        Home::Written => Body::Appearance(Box::new(appearance::view(state)?)),
        Home::Module(modules) => Body::Elsewhere(Elsewhere {
            title: Text::new("This page opens in KDE\u{2019}s settings"),
            hint: Text::new(if state.unopened == Some(page) {
                format!("{} could not be started.", said(modules))
            } else {
                format!("Opens {}.", said(modules))
            }),
            label: Label::new(format!("Open {} in KDE\u{2019}s settings", page.title()))?,
        }),
        Home::Nowhere(meanwhile) => Body::Empty(EmptyState {
            icon: IconName::new(page.icon())?,
            title: Text::new(page.title()),
            body: Some(Text::new(format!(
                "Alder hasn\u{2019}t written this page yet. {meanwhile}"
            ))),
            actions: Vec::new(),
        }),
    })
}
