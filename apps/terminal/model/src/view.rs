use crate::{Activity, PaneId, State, TabId, Target};
use alder_view::{Chip, EmptyState, IconName, Text, ViewError};

/// A tab button, from the session last selected in that tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabView {
    /// The tab button's action target.
    pub id: TabId,
    /// The remembered pane this tab would focus.
    pub pane: PaneId,
    /// Whether this is the active tab.
    pub current: bool,
    /// Grove chip or the locked system tag.
    pub target: Chip,
    /// Last title reported by the remembered session.
    pub title: Text,
    /// Mark shown after the title.
    pub activity: Activity,
}
/// The window's tab strip, or its empty page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowView {
    /// No session has been opened.
    Empty(EmptyState),
    /// The tab strip in display order.
    Tabs(Vec<TabView>),
}

/// The plain view of the window. Split layout is not part of the M1 tab strip.
pub fn view(state: &State) -> Result<WindowView, ViewError> {
    if state.tabs.is_empty() {
        return Ok(WindowView::Empty(EmptyState {
            icon: IconName::new("utilities-terminal-symbolic")?,
            title: Text::new("No shell running"),
            body: None,
            actions: Vec::new(),
        }));
    }
    let tabs = state
        .tabs
        .iter()
        .map(|(&id, tab)| {
            let session = tab
                .root
                .get(tab.selected)
                .unwrap_or_else(|| tab.root.first());
            let current = state.active == Some(id);
            let target = match &session.target {
                Target::Host => Chip::Tag {
                    icon: Some(IconName::new("lock")?),
                    text: Text::new("Alder (system)"),
                },
                Target::Grove {
                    name,
                    dye,
                    monogram,
                } => Chip::Grove {
                    name: Text::new(name.as_str()),
                    dye: *dye,
                    monogram: *monogram,
                },
            };
            Ok(TabView {
                id,
                pane: session.id,
                current,
                target,
                title: if session.waiting.is_some() {
                    Text::new("Starting…")
                } else {
                    session.title.clone()
                },
                activity: tab.activity(),
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(WindowView::Tabs(tabs))
}
