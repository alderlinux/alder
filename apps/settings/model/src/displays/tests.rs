use proptest::prelude::*;

use super::guard::{Guarded, change, keep, restore};
use super::*;

fn mode(id: &str, width: u32, height: u32, millihertz: u32) -> Mode {
    Mode {
        id: ModeId(id.to_owned()),
        width,
        height,
        millihertz,
    }
}

fn output(name: &str, built_in: bool, priority: u32, x: i32) -> Output {
    Output {
        setting: Setting {
            connector: Connector(name.to_owned()),
            enabled: true,
            mode: ModeId("1".to_owned()),
            scale: 1000,
            x,
            y: 0,
            priority,
            mirrors: None,
        },
        built_in,
        modes: vec![
            mode("1", 1920, 1200, 60_000),
            mode("2", 1920, 1200, 119_900),
            mode("3", 1280, 800, 60_000),
        ],
        preferred: Some(ModeId("1".to_owned())),
    }
}

fn two() -> Vec<Output> {
    vec![output("eDP-1", true, 1, 0), output("DP-1", false, 2, 1920)]
}

fn heard(outputs: Vec<Output>) -> DisplaysState {
    let mut state = DisplaysState::default();
    step(&mut state, DisplaysEvent::Heard(outputs));
    state
}

fn name(n: &str) -> Connector {
    Connector(n.to_owned())
}

fn events() -> impl Strategy<Value = DisplaysEvent> {
    let connector = prop_oneof![
        Just(name("eDP-1")),
        Just(name("DP-1")),
        Just(name("nothing"))
    ];
    prop_oneof![
        connector.clone().prop_map(DisplaysEvent::Select),
        connector.clone().prop_map(DisplaysEvent::SetMain),
        prop_oneof![Just((1920, 1200)), Just((1280, 800))]
            .prop_map(|(w, h)| DisplaysEvent::SetResolution(w, h)),
        prop_oneof![Just(60), Just(120)].prop_map(DisplaysEvent::SetRate),
        prop_oneof![Just(100), Just(125), Just(200)].prop_map(DisplaysEvent::SetScale),
        any::<bool>().prop_map(DisplaysEvent::SetMirror),
        (connector, -4000..4000i32, -4000..4000i32)
            .prop_map(|(c, x, y)| DisplaysEvent::Place(c, x, y)),
        Just(DisplaysEvent::Keep),
        Just(DisplaysEvent::Revert),
        Just(DisplaysEvent::Dismiss),
        Just(DisplaysEvent::Tick),
        Just(DisplaysEvent::Refused("no".to_owned())),
        Just(DisplaysEvent::Heard(two())),
    ]
}

/// ST4 and ST5 for one question: what a step function does once `Asking(previous)`.
fn unconfirmed_goes_back(
    step: impl Fn(&mut DisplaysState, DisplaysEvent) -> Option<DisplaysCommand>,
    events: Vec<DisplaysEvent>,
) -> Result<(), TestCaseError> {
    let mut state = heard(two());
    let previous = arrangement(&two());
    let asked = step(&mut state, DisplaysEvent::SetScale(125));
    let changed = matches!(asked, Some(DisplaysCommand::Change { .. }));
    prop_assert!(changed);
    // Whatever happens, then nobody answers for as long as the question waits.
    let silence = std::iter::repeat_n(DisplaysEvent::Tick, usize::from(WAIT));
    for event in events.into_iter().chain(silence) {
        let kept = event == DisplaysEvent::Keep;
        match step(&mut state, event) {
            Some(DisplaysCommand::Restore(to)) => {
                prop_assert_eq!(to, previous);
                return Ok(());
            }
            Some(DisplaysCommand::Keep) => {
                prop_assert!(kept);
                return Ok(());
            }
            // ST6: nothing else is applied while the question is open.
            Some(DisplaysCommand::Change { .. }) => prop_assert!(false, "a second change"),
            Some(DisplaysCommand::Brightness(_)) | None => {}
        }
    }
    prop_assert!(false, "the question never ended");
    Ok(())
}

/// The mutant: a countdown that never runs.
fn without_timer(state: &mut DisplaysState, event: DisplaysEvent) -> Option<DisplaysCommand> {
    if event == DisplaysEvent::Tick {
        None
    } else {
        step(state, event)
    }
}

proptest! {
    #[test]
    fn st5_a_revert_restores_exactly_what_was_captured(
        events in proptest::collection::vec(events(), 0..24),
    ) {
        unconfirmed_goes_back(step, events)?;
    }
}

#[test]
fn st4_the_check_catches_a_dropped_timer() {
    assert!(unconfirmed_goes_back(without_timer, Vec::new()).is_err());
}

/// The computer, for the guard: what is on the screens, the files, the unit, and how many more
/// steps Settings lives. Steps after its death do nothing.
#[derive(Clone)]
struct Computer {
    screens: Arrangement,
    /// What to go back to and what to try.
    file: Option<(Arrangement, Arrangement)>,
    running: bool,
    steps_left: usize,
    /// The unit applies what it tries just before this step, if it has not already.
    applies_at: usize,
    /// The unit's wait runs out just before this step.
    expires_at: usize,
    /// The step that fails without Settings dying.
    fails_at: usize,
    step: usize,
}

impl Computer {
    fn new(screens: Arrangement) -> Self {
        Self {
            screens,
            file: None,
            running: false,
            steps_left: usize::MAX,
            applies_at: usize::MAX,
            expires_at: usize::MAX,
            fails_at: usize::MAX,
            step: 0,
        }
    }

    /// The unit's first command.
    fn unit_applies(&mut self) {
        if self.running
            && let Some((_, next)) = &self.file
        {
            self.screens = next.clone();
        }
    }

    /// The unit's last command, however it ends; also what runs when a session starts.
    fn unit_ends(&mut self) {
        if let Some((previous, _)) = self.file.take() {
            self.screens = previous;
        }
        self.running = false;
    }

    /// Takes a step; false when Settings is dead or the step fails.
    fn takes_a_step(&mut self) -> bool {
        if self.applies_at == self.step {
            self.unit_applies();
        }
        if self.expires_at == self.step && self.running {
            self.unit_ends();
        }
        let fails = self.fails_at == self.step;
        self.step += 1;
        let alive = self.steps_left > 0;
        self.steps_left = self.steps_left.saturating_sub(1);
        alive && !fails
    }
}

impl Guarded for Computer {
    fn held(&mut self) -> bool {
        self.file.is_some()
    }

    fn hold(&mut self, previous: &Arrangement, next: &Arrangement) -> Result<(), String> {
        if !self.takes_a_step() {
            return Err("hold".to_owned());
        }
        self.file = Some((previous.clone(), next.clone()));
        Ok(())
    }

    fn start(&mut self) -> Result<(), String> {
        if !self.takes_a_step() {
            return Err("start".to_owned());
        }
        self.running = true;
        Ok(())
    }

    fn applied(&mut self, next: &Arrangement) -> Result<(), String> {
        self.unit_applies();
        if !self.takes_a_step() || &self.screens != next {
            return Err("applied".to_owned());
        }
        Ok(())
    }

    fn release(&mut self) {
        if self.takes_a_step() {
            self.file = None;
        }
    }

    fn stop(&mut self) {
        if self.takes_a_step() {
            self.unit_ends();
        }
    }
}

fn arrangements() -> (Arrangement, Arrangement) {
    let previous = arrangement(&two());
    let mut next = previous.clone();
    edit_one(&mut next, &name("eDP-1"), |s| s.scale = 2000);
    (previous, next)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    Nothing,
    Keep,
    Revert,
}

type Change = fn(&mut Computer, &Arrangement, &Arrangement) -> Result<(), String>;

/// Every way one change can go: each answer, Settings dying after any step, any one step
/// failing, the unit applying and its wait running out before any step, and the computer being
/// turned off. Returns the first case in which the screens end up unconfirmed.
fn explore(change: Change) -> Option<String> {
    const STEPS: usize = 7;
    let (previous, next) = arrangements();
    for answer in [Answer::Nothing, Answer::Keep, Answer::Revert] {
        for dies in 0..STEPS {
            for applies in 0..STEPS {
                for expires in 0..STEPS {
                    for fails in 0..STEPS {
                        let mut computer = Computer::new(previous.clone());
                        computer.steps_left = dies;
                        computer.applies_at = applies;
                        computer.expires_at = expires;
                        computer.fails_at = fails;
                        let changed = change(&mut computer, &previous, &next);
                        // The user answers a question that Settings, alive, is showing.
                        let mut kept = false;
                        if changed.is_ok() && computer.steps_left > 0 {
                            match answer {
                                Answer::Keep => {
                                    keep(&mut computer);
                                    kept = computer.file.is_none() && computer.screens == next;
                                }
                                Answer::Revert => restore(&mut computer),
                                Answer::Nothing => {}
                            }
                        }
                        // Nobody does anything more: the wait runs out, or, after the computer
                        // was off, the same is done at sign-in.
                        computer.unit_applies();
                        computer.unit_ends();
                        let wanted = if kept { &next } else { &previous };
                        if &computer.screens != wanted {
                            return Some(format!(
                                "answer {answer:?}, dies after {dies}, applies at {applies}, \
                                 expires at {expires}, fails at {fails}"
                            ));
                        }
                    }
                }
            }
        }
    }
    None
}

#[test]
fn st4_the_old_arrangement_comes_back_however_settings_ends() {
    assert_eq!(explore(change), None);
}

/// The mutant that applies the change from Settings and guards it afterwards.
fn apply_first(c: &mut Computer, previous: &Arrangement, next: &Arrangement) -> Result<(), String> {
    if !c.takes_a_step() {
        return Err("apply".to_owned());
    }
    c.screens = next.clone();
    c.hold(previous, next)?;
    c.start()
}

/// The mutant with no guard: only Settings' own countdown.
fn unguarded(c: &mut Computer, _: &Arrangement, next: &Arrangement) -> Result<(), String> {
    if !c.takes_a_step() {
        return Err("apply".to_owned());
    }
    c.screens = next.clone();
    Ok(())
}

#[test]
fn st4_the_exploration_catches_a_wrong_order_and_a_missing_guard() {
    assert!(explore(apply_first).is_some());
    assert!(explore(unguarded).is_some());
}

#[test]
fn st6_a_change_waiting_to_go_back_is_not_written_over() {
    let (previous, next) = arrangements();
    let mut computer = Computer::new(previous.clone());
    change(&mut computer, &previous, &next).unwrap();
    // Settings died and started again: what is in force is not confirmed.
    assert!(change(&mut computer, &next, &previous).is_err());
    computer.unit_ends();
    assert_eq!(computer.screens, previous);
}

#[test]
fn a_scale_change_keeps_the_displays_touching() {
    let mut state = heard(two());
    step(&mut state, DisplaysEvent::Select(name("eDP-1")));
    let Some(DisplaysCommand::Change { next, .. }) = step(&mut state, DisplaysEvent::SetScale(125))
    else {
        panic!("no change");
    };
    assert_eq!(next.iter().map(|s| s.x).collect::<Vec<_>>(), [0, 1536]);
}

#[test]
fn a_dropped_desk_lands_beside_above_or_below() {
    let placed = |dx, dy| {
        let mut state = heard(two());
        step(&mut state, DisplaysEvent::Place(name("DP-1"), dx, dy)).map(|c| match c {
            DisplaysCommand::Change { next, .. } => {
                next.iter().map(|s| (s.x, s.y)).collect::<Vec<_>>()
            }
            _ => Vec::new(),
        })
    };
    assert_eq!(placed(-3840, 0), Some(vec![(1920, 0), (0, 0)]));
    assert_eq!(placed(-1920, -1200), Some(vec![(0, 1200), (0, 0)]));
    assert_eq!(placed(-1920, 1300), Some(vec![(0, 0), (0, 1200)]));
    // Dropped where it was: nothing to apply and nothing to ask.
    assert_eq!(placed(10, 0), None);
}

#[test]
fn mirrored_and_joined_again() {
    let mut state = heard(two());
    let Some(DisplaysCommand::Change { next, .. }) =
        step(&mut state, DisplaysEvent::SetMirror(true))
    else {
        panic!("no change");
    };
    assert_eq!(
        next.get(1).and_then(|s| s.mirrors.clone()),
        Some(name("eDP-1"))
    );
    let mut mirrored = two();
    for (output, setting) in mirrored.iter_mut().zip(next) {
        output.setting = setting;
    }
    let mut state = heard(mirrored);
    assert_eq!(view(&state).mirrored, Some(true));
    assert_eq!(view(&state).hint, None);
    let places: Vec<i32> = view(&state).desks.iter().map(|d| d.x).collect();
    assert_eq!(places, [0, 1920]);
    let Some(DisplaysCommand::Change { next, .. }) =
        step(&mut state, DisplaysEvent::SetMirror(false))
    else {
        panic!("no change");
    };
    assert_eq!(next, arrangement(&two()));
}

#[test]
fn one_display_has_no_arrangement() {
    let mut state = heard(vec![output("eDP-1", true, 1, 0)]);
    step(&mut state, DisplaysEvent::Brightness(Some(78)));
    let page = view(&state);
    assert_eq!(page.mirrored, None);
    assert_eq!(page.hint, None);
    assert!(page.alone.is_some());
    let detail = page.detail.unwrap();
    assert_eq!((detail.main, detail.brightness), (None, Some(78)));
    assert_eq!(detail.rates.len(), 2);
}
