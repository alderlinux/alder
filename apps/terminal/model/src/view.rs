use crate::{Activity, PaneId, State, TabId, Target, Tree};
use alder_view::{Chip, EmptyState, IconName, Text, ViewError};

/// A tab button, from the session last selected in that tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabView {
    /// The tab button's action target.
    pub id: TabId,
    /// The remembered pane this tab would focus.
    pub pane: PaneId,
    /// Every leaf in display order, even when this tab is hidden.
    pub panes: Vec<PaneView>,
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

/// One terminal grid and its label in a split.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneView {
    /// Session identity, independent of its position in the tree.
    pub id: PaneId,
    /// Grove or locked system chip.
    pub target: Chip,
    /// A reported directory, or the waiting status before the child starts.
    pub detail: Text,
    /// Session title, independent of the currently selected leaf.
    pub title: Text,
}

impl Target {
    /// The same identity in a pane label and its tab.
    pub fn chip(&self) -> Result<Chip, ViewError> {
        Ok(match self {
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
        })
    }
}

impl Tree {
    fn pane_views(&self, panes: &mut Vec<PaneView>) -> Result<(), ViewError> {
        match self {
            Self::Pane(session) => panes.push(PaneView {
                id: session.id,
                target: session.target.chip()?,
                detail: if session.waiting.is_some() {
                    Text::new("Starting…")
                } else {
                    Text::new(
                        session
                            .directory
                            .as_deref()
                            .and_then(|path| path.to_str())
                            .unwrap_or_default(),
                    )
                },
                title: session.shown_title(),
            }),
            Self::Split(_, a, b) => {
                a.pane_views(panes)?;
                b.pane_views(panes)?;
            }
        }
        Ok(())
    }
}

/// The plain view of the tab strip and its panes.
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
            let mut panes = Vec::new();
            tab.root.pane_views(&mut panes)?;
            Ok(TabView {
                id,
                pane: session.id,
                current,
                target: session.target.chip()?,
                panes,
                title: if session.waiting.is_some() {
                    Text::new("Starting…")
                } else {
                    session.shown_title()
                },
                activity: tab.activity(),
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(WindowView::Tabs(tabs))
}
