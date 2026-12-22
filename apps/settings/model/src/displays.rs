//! The Displays page: the desks as they sit, what the chosen one can be set to, and the question
//! after a change. A change is kept only when somebody says so; every other way out puts the old
//! arrangement back ([`guard`] keeps that true when Settings itself is gone).

pub mod guard;

/// How long the question waits, in seconds.
pub const WAIT: u8 = 15;

/// The scales offered, in percent.
pub const SCALES: [u32; 5] = [100, 125, 150, 175, 200];

/// A connector's name, such as `eDP-1`: what KScreen calls a display.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Connector(pub String);

/// A mode's name in KScreen's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeId(pub String);

/// One resolution at one rate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mode {
    pub id: ModeId,
    pub width: u32,
    pub height: u32,
    /// Refresh rate in thousandths of a hertz.
    pub millihertz: u32,
}

impl Mode {
    fn hertz(&self) -> u32 {
        (self.millihertz.saturating_add(500))
            .checked_div(1000)
            .unwrap_or(0)
    }
}

/// What one connected display is set to: everything a change may touch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub connector: Connector,
    pub enabled: bool,
    pub mode: ModeId,
    /// The scale in thousandths: 1250 is 125%.
    pub scale: u32,
    pub x: i32,
    pub y: i32,
    /// 1 is the main display.
    pub priority: u32,
    /// The display whose picture this one shows.
    pub mirrors: Option<Connector>,
}

/// What every connected display is set to.
pub type Arrangement = Vec<Setting>;

/// A connected display as KScreen reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub setting: Setting,
    /// The computer's own panel.
    pub built_in: bool,
    pub modes: Vec<Mode>,
    /// The display's own choice.
    pub preferred: Option<ModeId>,
}

impl Output {
    fn mode(&self) -> Option<&Mode> {
        self.modes.iter().find(|m| m.id == self.setting.mode)
    }

    /// The size on the desk, in logical pixels.
    fn size(&self, setting: &Setting) -> (i32, i32) {
        let Some(mode) = self.modes.iter().find(|m| m.id == setting.mode) else {
            return (0, 0);
        };
        let logical = |pixels: u32| {
            let scaled = u64::from(pixels)
                .saturating_mul(1000)
                .checked_div(u64::from(setting.scale))
                .unwrap_or(0);
            i32::try_from(scaled).unwrap_or(i32::MAX)
        };
        (logical(mode.width), logical(mode.height))
    }
}

/// The arrangement in force.
pub fn arrangement(outputs: &[Output]) -> Arrangement {
    outputs.iter().map(|o| o.setting.clone()).collect()
}

/// The question that is open: what to go back to, and for how long it waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub previous: Arrangement,
    pub left: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplaysState {
    heard: Option<Vec<Output>>,
    /// The built-in panel's brightness in percent, when it can be set.
    brightness: Option<u8>,
    selected: Option<Connector>,
    question: Option<Question>,
    /// Why the last change did not happen.
    refused: Option<String>,
}

impl DisplaysState {
    /// What KScreen last reported.
    pub fn heard(&self) -> Option<&[Output]> {
        self.heard.as_deref()
    }

    pub fn question(&self) -> Option<&Question> {
        self.question.as_ref()
    }

    fn chosen(&self) -> Option<&Output> {
        let outputs = self.heard.as_deref()?;
        outputs
            .iter()
            .find(|o| Some(&o.setting.connector) == self.selected.as_ref())
            .or_else(|| main_of(outputs))
    }
}

fn main_of(outputs: &[Output]) -> Option<&Output> {
    outputs
        .iter()
        .filter(|o| o.setting.enabled)
        .min_by_key(|o| o.setting.priority)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplaysEvent {
    /// KScreen reported.
    Heard(Vec<Output>),
    Brightness(Option<u8>),
    Select(Connector),
    SetMain(Connector),
    SetResolution(u32, u32),
    /// In whole hertz.
    SetRate(u32),
    /// In percent.
    SetScale(u32),
    /// Show the same picture on every display, or join them.
    SetMirror(bool),
    /// A desk was dropped this far from where it sat, in logical pixels.
    Place(Connector, i32, i32),
    SetBrightness(u8),
    Keep,
    Revert,
    /// Escape, the question's close button, the window closing or the page being left.
    Dismiss,
    /// A second passed.
    Tick,
    /// The change did not happen.
    Refused(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplaysCommand {
    /// Guard `previous`, then apply `next`.
    Change {
        previous: Arrangement,
        next: Arrangement,
    },
    /// Stop guarding: the arrangement in force stays.
    Keep,
    /// Put this back.
    Restore(Arrangement),
    Brightness(u8),
}

fn change(
    state: &mut DisplaysState,
    edit: impl FnOnce(&[Output], &mut Arrangement),
) -> Option<DisplaysCommand> {
    // One question at a time.
    if state.question.is_some() {
        return None;
    }
    let outputs = state.heard.as_deref()?;
    let previous = arrangement(outputs);
    let mut next = previous.clone();
    edit(outputs, &mut next);
    if next == previous {
        return None;
    }
    state.refused = None;
    state.question = Some(Question {
        previous: previous.clone(),
        left: WAIT,
    });
    Some(DisplaysCommand::Change { previous, next })
}

fn back(state: &mut DisplaysState) -> Option<DisplaysCommand> {
    state
        .question
        .take()
        .map(|q| DisplaysCommand::Restore(q.previous))
}

pub fn step(state: &mut DisplaysState, event: DisplaysEvent) -> Option<DisplaysCommand> {
    match event {
        DisplaysEvent::Heard(outputs) => {
            state.heard = Some(outputs);
            None
        }
        DisplaysEvent::Brightness(value) => {
            state.brightness = value;
            None
        }
        DisplaysEvent::Select(connector) => {
            state.selected = Some(connector);
            None
        }
        DisplaysEvent::SetMain(connector) => change(state, |_, next| set_main(next, &connector)),
        DisplaysEvent::SetResolution(width, height) => {
            let chosen = state.chosen().cloned()?;
            let rate = chosen.mode().map_or(0, Mode::hertz);
            let mode = chosen
                .modes
                .iter()
                .filter(|m| (m.width, m.height) == (width, height))
                .min_by_key(|m| m.hertz().abs_diff(rate))?
                .id
                .clone();
            change(state, |outputs, next| {
                edit_one(next, &chosen.setting.connector, |s| s.mode = mode);
                settle(outputs, next);
            })
        }
        DisplaysEvent::SetRate(hertz) => {
            let chosen = state.chosen().cloned()?;
            let now = chosen.mode()?;
            let mode = chosen
                .modes
                .iter()
                .find(|m| (m.width, m.height) == (now.width, now.height) && m.hertz() == hertz)?
                .id
                .clone();
            change(state, |_, next| {
                edit_one(next, &chosen.setting.connector, |s| s.mode = mode);
            })
        }
        DisplaysEvent::SetScale(percent) => {
            let connector = state.chosen()?.setting.connector.clone();
            change(state, |outputs, next| {
                edit_one(next, &connector, |s| s.scale = percent.saturating_mul(10));
                settle(outputs, next);
            })
        }
        DisplaysEvent::SetMirror(on) => change(state, |outputs, next| mirror(outputs, next, on)),
        DisplaysEvent::Place(connector, dx, dy) => change(state, |outputs, next| {
            place(outputs, next, &connector, dx, dy);
        }),
        DisplaysEvent::SetBrightness(percent) => {
            state.brightness?;
            state.brightness = Some(percent);
            Some(DisplaysCommand::Brightness(percent))
        }
        DisplaysEvent::Keep => state.question.take().map(|_| DisplaysCommand::Keep),
        DisplaysEvent::Revert | DisplaysEvent::Dismiss => back(state),
        DisplaysEvent::Tick => {
            let question = state.question.as_mut()?;
            question.left = question.left.saturating_sub(1);
            if question.left == 0 {
                back(state)
            } else {
                None
            }
        }
        // A change already undone by hand has nothing left to say.
        DisplaysEvent::Refused(reason) => {
            let command = back(state)?;
            state.refused = Some(reason);
            Some(command)
        }
    }
}

fn edit_one(next: &mut Arrangement, connector: &Connector, edit: impl FnOnce(&mut Setting)) {
    if let Some(setting) = next.iter_mut().find(|s| &s.connector == connector) {
        edit(setting);
    }
}

/// `connector` first, the rest after it in the order they had.
fn set_main(next: &mut Arrangement, connector: &Connector) {
    let mut order: Vec<(bool, u32, Connector)> = next
        .iter()
        .map(|s| (&s.connector != connector, s.priority, s.connector.clone()))
        .collect();
    order.sort();
    for (priority, (_, _, name)) in (1u32..).zip(order) {
        edit_one(next, &name, |s| s.priority = priority);
    }
}

/// A rectangle on the desk.
#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }

    fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }
}

fn rect(outputs: &[Output], setting: &Setting) -> Rect {
    let (w, h) = outputs
        .iter()
        .find(|o| o.setting.connector == setting.connector)
        .map_or((0, 0), |o| o.size(setting));
    Rect {
        x: setting.x,
        y: setting.y,
        w,
        h,
    }
}

/// Moves everything so that the leftmost and topmost edges are at zero.
fn normalise(next: &mut Arrangement) {
    let left = next.iter().map(|s| s.x).min().unwrap_or(0);
    let top = next.iter().map(|s| s.y).min().unwrap_or(0);
    for setting in next {
        setting.x = setting.x.saturating_sub(left);
        setting.y = setting.y.saturating_sub(top);
    }
}

/// After a size changed: displays that sat beside or below one another still touch it.
fn settle(outputs: &[Output], next: &mut Arrangement) {
    let before: Vec<Rect> = outputs.iter().map(|o| rect(outputs, &o.setting)).collect();
    for index in 0..next.len() {
        let Some(setting) = next.get(index).cloned() else {
            continue;
        };
        let Some(was) = before.get(index) else {
            continue;
        };
        let (mut x, mut y) = (setting.x, setting.y);
        for (other, old) in before.iter().enumerate() {
            let Some(now) = next.get(other).map(|s| rect(outputs, s)) else {
                continue;
            };
            if other != index && was.x == old.right() {
                x = now.right();
            }
            if other != index && was.y == old.bottom() {
                y = now.bottom();
            }
        }
        if let Some(setting) = next.get_mut(index) {
            (setting.x, setting.y) = (x, y);
        }
    }
    normalise(next);
}

/// Drops `connector` at an offset: it lands against the nearest side of the others.
fn place(outputs: &[Output], next: &mut Arrangement, connector: &Connector, dx: i32, dy: i32) {
    let Some(moved) = next.iter().find(|s| &s.connector == connector) else {
        return;
    };
    if moved.mirrors.is_some() {
        return;
    }
    let moved = rect(outputs, moved);
    let others: Vec<Rect> = next
        .iter()
        .filter(|s| &s.connector != connector && s.enabled && s.mirrors.is_none())
        .map(|s| rect(outputs, s))
        .collect();
    let (Some(left), Some(top), Some(right), Some(bottom)) = (
        others.iter().map(|r| r.x).min(),
        others.iter().map(|r| r.y).min(),
        others.iter().map(|r| r.right()).max(),
        others.iter().map(|r| r.bottom()).max(),
    ) else {
        return;
    };
    let x = moved.x.saturating_add(dx);
    let y = moved.y.saturating_add(dy);
    // Twice the distance between the centres, so that nothing is halved.
    let across = i64::from(x.saturating_mul(2).saturating_add(moved.w))
        .saturating_sub(i64::from(left.saturating_add(right)));
    let down = i64::from(y.saturating_mul(2).saturating_add(moved.h))
        .saturating_sub(i64::from(top.saturating_add(bottom)));
    let wide = i64::from(right.saturating_sub(left).saturating_add(moved.w));
    let tall = i64::from(bottom.saturating_sub(top).saturating_add(moved.h));
    // Which side it is nearer, each way measured against how far it could be.
    let sideways =
        across.saturating_abs().saturating_mul(tall) >= down.saturating_abs().saturating_mul(wide);
    // Along that side it stays where it was dropped, touching; near an end it lines up.
    let along = |at: i32, size: i32, low: i32, high: i32| {
        let near = size.checked_div(8).unwrap_or(0);
        if at.abs_diff(low) <= near.unsigned_abs() {
            low
        } else if at.saturating_add(size).abs_diff(high) <= near.unsigned_abs() {
            high.saturating_sub(size)
        } else {
            at.clamp(
                low.saturating_sub(size).saturating_add(1),
                high.saturating_sub(1),
            )
        }
    };
    let (x, y) = if sideways {
        let x = if across < 0 {
            left.saturating_sub(moved.w)
        } else {
            right
        };
        (x, along(y, moved.h, top, bottom))
    } else {
        let y = if down < 0 {
            top.saturating_sub(moved.h)
        } else {
            bottom
        };
        (along(x, moved.w, left, right), y)
    };
    edit_one(next, connector, |s| (s.x, s.y) = (x, y));
    normalise(next);
}

/// Mirrored: every other display shows the main one. Joined: side by side, the main one first.
fn mirror(outputs: &[Output], next: &mut Arrangement, on: bool) {
    let Some(main) = next
        .iter()
        .filter(|s| s.enabled)
        .min_by_key(|s| s.priority)
        .cloned()
    else {
        return;
    };
    if on {
        for setting in next.iter_mut() {
            if setting.connector != main.connector && setting.enabled {
                setting.mirrors = Some(main.connector.clone());
                (setting.x, setting.y) = (main.x, main.y);
            }
        }
    } else if next.iter().any(|s| s.mirrors.is_some()) {
        let mut x = rect(outputs, &main).w;
        for setting in next.iter_mut() {
            if setting.connector == main.connector {
                (setting.x, setting.y) = (0, 0);
                continue;
            }
            setting.mirrors = None;
            (setting.x, setting.y) = (x, 0);
            x = x.saturating_add(rect(outputs, setting).w);
        }
    }
}

/// One desk in the picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desk {
    pub connector: Connector,
    pub label: String,
    /// Logical size and place, for drawing in proportion.
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub selected: bool,
    pub main: bool,
}

/// One choice of a control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice<T> {
    pub value: T,
    pub label: String,
    pub chosen: bool,
}

/// What the chosen display can be set to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Detail {
    /// The group's title; empty when there is only one display.
    pub title: String,
    /// The main-display switch: `None` when there is only one display.
    pub main: Option<(Connector, bool)>,
    /// The built-in panel's brightness, when it is the only display.
    pub brightness: Option<u8>,
    pub resolutions: Vec<Choice<(u32, u32)>>,
    pub scales: Vec<Choice<u32>>,
    pub rates: Vec<Choice<u32>>,
}

/// The question over the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub title: &'static str,
    pub lead: String,
    /// How much of the wait is left, in percent.
    pub left: u8,
    pub note: &'static str,
    pub foot: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Displays {
    pub desks: Vec<Desk>,
    /// The line under the desks.
    pub hint: Option<&'static str>,
    /// Whether the displays show the same picture; `None` with fewer than two.
    pub mirrored: Option<bool>,
    pub detail: Option<Detail>,
    /// The line for one display.
    pub alone: Option<&'static str>,
    pub ask: Option<Ask>,
    pub refused: Option<String>,
}

fn labels(outputs: &[Output]) -> Vec<String> {
    let externals = outputs.iter().filter(|o| !o.built_in).count();
    outputs
        .iter()
        .map(|o| {
            if o.built_in {
                "Laptop".to_owned()
            } else if externals == 1 {
                if outputs.len() == 1 {
                    "Display".to_owned()
                } else {
                    "Desk display".to_owned()
                }
            } else {
                o.setting.connector.0.clone()
            }
        })
        .collect()
}

fn detail(state: &DisplaysState, outputs: &[Output], title: String) -> Option<Detail> {
    let chosen = state.chosen()?;
    let now = chosen.mode();
    let several = outputs.len() > 1;
    let mut sizes: Vec<(u32, u32)> = chosen.modes.iter().map(|m| (m.width, m.height)).collect();
    sizes.sort_by_key(|&(w, h)| (std::cmp::Reverse(w), std::cmp::Reverse(h)));
    sizes.dedup();
    let preferred = chosen
        .preferred
        .as_ref()
        .and_then(|id| chosen.modes.iter().find(|m| &m.id == id))
        .map(|m| (m.width, m.height));
    let resolutions = sizes
        .into_iter()
        .map(|size| Choice {
            value: size,
            label: if Some(size) == preferred {
                format!("{} × {} (recommended)", size.0, size.1)
            } else {
                format!("{} × {}", size.0, size.1)
            },
            chosen: now.is_some_and(|m| (m.width, m.height) == size),
        })
        .collect();
    let mut hertz: Vec<u32> = chosen
        .modes
        .iter()
        .filter(|m| now.is_some_and(|n| (n.width, n.height) == (m.width, m.height)))
        .map(Mode::hertz)
        .collect();
    hertz.sort_unstable();
    hertz.dedup();
    Some(Detail {
        title: if several { title } else { String::new() },
        main: several.then(|| {
            let main =
                main_of(outputs).is_some_and(|m| m.setting.connector == chosen.setting.connector);
            (chosen.setting.connector.clone(), main)
        }),
        brightness: (!several && chosen.built_in)
            .then_some(state.brightness)
            .flatten(),
        resolutions,
        scales: SCALES
            .iter()
            .map(|&percent| Choice {
                value: percent,
                label: format!("{percent}%"),
                chosen: chosen.setting.scale == percent.saturating_mul(10),
            })
            .collect(),
        rates: hertz
            .into_iter()
            .map(|h| Choice {
                value: h,
                label: format!("{h} Hz"),
                chosen: now.is_some_and(|m| m.hertz() == h),
            })
            .collect(),
    })
}

pub fn view(state: &DisplaysState) -> Displays {
    let outputs = state.heard.as_deref().unwrap_or(&[]);
    let names = labels(outputs);
    let chosen = state.chosen().map(|o| o.setting.connector.clone());
    let main = main_of(outputs).map(|o| o.setting.connector.clone());
    let several = outputs.len() > 1;
    let mirrored = several.then(|| outputs.iter().any(|o| o.setting.mirrors.is_some()));
    // Mirrored displays share one place; they are drawn side by side.
    let mut beside = 0i32;
    let desks = (1u32..)
        .zip(outputs.iter().zip(&names))
        .map(|(number, (output, name))| {
            let (width, height) = output.size(&output.setting);
            let (x, y) = if mirrored == Some(true) {
                let x = beside;
                beside = beside.saturating_add(width);
                (x, 0)
            } else {
                (output.setting.x, output.setting.y)
            };
            let connector = output.setting.connector.clone();
            Desk {
                label: if several {
                    format!("{number} · {name}")
                } else {
                    name.clone()
                },
                width,
                height,
                x,
                y,
                selected: chosen.as_ref() == Some(&connector),
                main: several && main.as_ref() == Some(&connector),
                connector,
            }
        })
        .collect();
    let title = outputs
        .iter()
        .zip(&names)
        .find(|(o, _)| Some(&o.setting.connector) == chosen.as_ref())
        .map(|(_, name)| name.clone())
        .unwrap_or_default();
    Displays {
        desks,
        hint: (mirrored == Some(false)).then_some("Drag a display to where it sits on your desk."),
        mirrored,
        detail: detail(state, outputs, title),
        alone: (outputs.len() == 1)
            .then_some("Plug in another display and it appears here, joined to this one."),
        ask: state.question.as_ref().map(|q| Ask {
            title: "Keep these display settings?",
            lead: if q.left == 1 {
                "Going back in 1 second".to_owned()
            } else {
                format!("Going back in {} seconds", q.left)
            },
            left: u8::try_from(
                u32::from(q.left)
                    .saturating_mul(100)
                    .checked_div(u32::from(WAIT))
                    .unwrap_or(0),
            )
            .unwrap_or(100),
            note: "If the screen is unreadable, wait: the old settings return.",
            foot: "Esc reverts.",
        }),
        refused: state.refused.clone(),
    }
}

#[cfg(test)]
mod tests;
