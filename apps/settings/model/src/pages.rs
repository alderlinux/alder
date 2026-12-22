//! The sidebar's pages, and the whole window as data.

use alder_view::{
    EmptyState, IconName, Label, Lead, Row, RowId, Section, Sidebar, Text, Trailing, ViewError,
};

use crate::power::{self, Power};
use crate::sound::{self, Sound};
use crate::{Appearance, State, appearance};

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

    /// The sidebar row's id.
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

    /// The page whose row has this id.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::GROUPS
            .into_iter()
            .flatten()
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
        }
    }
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
    /// A page that is not written yet.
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
        Some(RowId::new(state.page.id())?),
    )?;
    let body = match state.page {
        Page::Appearance => Body::Appearance(Box::new(appearance::view(state)?)),
        Page::Sound => Body::Sound(Box::new(sound::view(&state.sound)?)),
        Page::Power => Body::Power(Box::new(power::view(&state.power)?)),
        Page::Network
        | Page::Bluetooth
        | Page::Sharing
        | Page::Displays
        | Page::Printers
        | Page::DeskAndTaskbar
        | Page::Notifications
        | Page::WindowsAndWorkspaces
        | Page::Keyboard
        | Page::MouseAndTouchpad
        | Page::Apps
        | Page::PrivacyAndSecurity
        | Page::Accounts
        | Page::Backup
        | Page::SystemUpdates
        | Page::Firmware
        | Page::About => Body::Empty(EmptyState {
            icon: IconName::new(state.page.icon())?,
            title: Text::new(state.page.title()),
            body: Some(Text::new("This page is not written yet.")),
            actions: Vec::new(),
        }),
    };
    Ok(View {
        sidebar,
        title: Text::new(state.page.title()),
        body,
    })
}
