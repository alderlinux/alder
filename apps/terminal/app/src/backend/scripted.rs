//! Deterministic session for window tests. A test advances the tape one frame at a time.

use super::search::{Error, Scrollback};
use super::{Backend, Direction, Foreground, Launch, Listener, Report, StartError, Style};
use libadwaita::gtk;
use std::collections::VecDeque;
use std::{ops::Range, rc::Rc};

pub enum Frame {
    Foreground(Foreground),
    Output(String),
    Event(Report),
}

pub struct Scripted {
    tape: VecDeque<Frame>,
    foreground: Foreground,
    notify: Option<Listener>,
    pub launch: Option<Launch>,
    pub style: Option<Style>,
    pub output: String,
    pub copies: usize,
    pub pastes: usize,
}

impl Scripted {
    pub fn new(tape: impl IntoIterator<Item = Frame>) -> Self {
        Self {
            tape: tape.into_iter().collect(),
            foreground: Foreground::Unknown,
            notify: None,
            launch: None,
            style: None,
            output: String::new(),
            copies: 0,
            pastes: 0,
        }
    }

    pub fn advance(&mut self) -> bool {
        let Some(notify) = &self.notify else {
            return false;
        };
        match self.tape.pop_front() {
            Some(Frame::Foreground(job)) => self.foreground = job,
            Some(Frame::Output(text)) => {
                self.output.push_str(&text);
                notify(Report::Output);
            }
            Some(Frame::Event(report)) => {
                let ended = matches!(report, Report::Exited(_) | Report::SpawnFailed);
                notify(report);
                if ended {
                    self.notify = None;
                }
            }
            None => return false,
        }
        true
    }
}

impl Backend for Scripted {
    fn spawn(&mut self, launch: Launch, notify: Listener) -> Result<(), StartError> {
        if self.launch.is_some() {
            return Err(StartError::AlreadyStarted);
        }
        launch.validate()?;
        self.launch = Some(launch);
        self.notify = Some(notify);
        Ok(())
    }

    fn foreground(&self) -> Foreground {
        self.foreground
    }

    fn widget(&self) -> Option<gtk::Widget> {
        None
    }

    fn apply(&mut self, style: Style) {
        self.style = Some(style);
    }

    fn copy(&mut self) {
        self.copies = self.copies.saturating_add(1);
    }

    fn paste(&mut self) {
        self.pastes = self.pastes.saturating_add(1);
    }

    fn scrollback(&self) -> Rc<dyn Scrollback> {
        Rc::new(Recording(
            self.output
                .split_inclusive('\n')
                .map(String::from)
                .collect(),
        ))
    }

    fn search(&mut self, query: &str, _: Direction) -> bool {
        !query.is_empty() && !query.contains('\0') && self.output.contains(query)
    }
}

struct Recording(Vec<String>);

impl Scrollback for Recording {
    fn rows(&self) -> Result<Range<i64>, Error> {
        Ok(0..i64::try_from(self.0.len())?)
    }
    fn row(&self, row: i64) -> Result<String, Error> {
        self.0
            .get(usize::try_from(row)?)
            .cloned()
            .ok_or(Error::Unavailable)
    }
    fn revision(&self) -> u64 {
        0
    }
    fn cell_size(&self) -> (i64, i64) {
        (1, 1)
    }
    fn columns(&self, row: i64, bytes: Range<usize>) -> Option<Range<i64>> {
        let line = self.0.get(usize::try_from(row).ok()?)?;
        let column = |offset| i64::try_from(line.get(..offset)?.chars().count()).ok();
        Some(column(bytes.start)?..column(bytes.end)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::search::{self, Matches, Query};
    use alder_tokens::Tokens;
    use std::cell::RefCell;
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;
    use std::rc::Rc;

    fn launch() -> Launch {
        Launch {
            host_shell: false,
            program: "not-an-executable".into(),
            args: vec!["two words".into()],
            environment: vec![("LANG".into(), "C".into())],
            directory: Some("/work".into()),
        }
    }

    #[test]
    fn foreground_is_explicit_and_sampled_again_on_answer() {
        use alder_terminal_model::{Command, Event, State, Target, step, step_with_foregrounds};
        let mut session = Scripted::new([
            Frame::Foreground(Foreground::Busy),
            Frame::Foreground(Foreground::Unknown),
            Frame::Foreground(Foreground::Idle),
        ]);
        session.spawn(launch(), Rc::new(|_| {})).unwrap();
        let (state, Command::Start(pane, _)) = step(State::default(), Event::NewTab(Target::Host))
        else {
            panic!()
        };
        let mut sample = |expected| {
            assert!(session.advance());
            assert_eq!(session.foreground(), expected);
            [(pane, session.foreground())].into()
        };
        let (state, _) =
            step_with_foregrounds(state, Event::CloseFocused, &sample(Foreground::Busy));
        let (id, dialog) = state.close_question().unwrap();
        let yes = Event::CloseAnswered(id, dialog.confirm().id.clone());
        let (state, command) = step_with_foregrounds(state, yes, &sample(Foreground::Unknown));
        assert_eq!(command, Command::None);
        assert_eq!(state.focused(), Some(pane));
        assert!(state.close_question().is_none());
        let (_, command) =
            step_with_foregrounds(state, Event::CloseFocused, &sample(Foreground::Idle));
        assert_eq!(command, Command::CloseWindow);
    }

    #[test]
    fn replay_needs_neither_a_display_nor_a_child() {
        let exit = ExitStatus::from_raw(7 << 8);
        let mut session = Scripted::new([
            Frame::Event(Report::Title("server".into())),
            Frame::Output("[ready]".into()),
            Frame::Event(Report::DirectoryUri(Some("file:///work".into()))),
            Frame::Event(Report::Exited(exit)),
            Frame::Output("late".into()),
        ]);
        assert!(session.widget().is_none());
        assert!(!session.advance());
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink = events.clone();
        let notify: Listener = Rc::new(move |event| sink.borrow_mut().push(event));
        session.spawn(launch(), notify.clone()).unwrap();
        assert_eq!(
            session.spawn(launch(), notify),
            Err(StartError::AlreadyStarted)
        );
        assert_eq!(session.launch.as_ref().unwrap().args, ["two words"]);
        assert!(!session.search("ready", Direction::Next));
        while session.advance() {}
        assert_eq!(session.output, "[ready]");
        assert!(session.search("[ready]", Direction::Previous));
        assert_eq!(
            *events.borrow(),
            [
                Report::Title("server".into()),
                Report::Output,
                Report::DirectoryUri(Some("file:///work".into())),
                Report::Exited(exit)
            ]
        );
        session.copy();
        session.paste();
        assert_eq!((session.copies, session.pastes), (1, 1));
        let tokens = Tokens::load().unwrap();
        for dark in [false, true] {
            session.apply(Style::from_tokens(&tokens, dark).unwrap());
            let style = session.style.as_ref().unwrap();
            assert_eq!(Some(style.family.as_str()), tokens.font("mono"));
            assert_eq!(style.colours, tokens.terminal_colours(dark).unwrap());
        }
    }

    #[test]
    fn only_marked_commands_complete_and_the_child_exit_ends_delivery() {
        use alder_terminal_model::{
            Command, Event, State, Target,
            blocks::{Mark, Status},
            step,
        };
        use std::time::Duration;
        let (state, Command::Start(id, _)) = step(State::default(), Event::NewTab(Target::Host))
        else {
            panic!()
        };
        let (state, _) = step(state, Event::NewTab(Target::Host));
        let state = RefCell::new(state);
        let end = Mark::End {
            at: Duration::from_secs(12),
            status: Some(Status(101)),
            prompt: true,
        };
        let mark = |m| Frame::Event(Report::Mark(m));
        let mut session = Scripted::new([
            Frame::Output("unmarked prompt $\n".into()),
            mark(end),
            mark(Mark::Prompt),
            mark(Mark::Start(Duration::from_secs(2))),
            Frame::Output("ordinary output\n".into()),
            mark(end),
            mark(end),
            mark(Mark::Start(Duration::from_secs(13))),
            Frame::Event(Report::Exited(ExitStatus::from_raw(0))),
            mark(end),
        ]);
        let blocks = Rc::new(RefCell::new(Vec::new()));
        let out = blocks.clone();
        session
            .spawn(
                launch(),
                Rc::new(move |report| {
                    if let Report::Mark(m) = report {
                        let (next, command) = step(state.take(), Event::Mark(id, m));
                        state.replace(next);
                        if let Command::Completed(pane, block) = command {
                            assert_eq!(id, pane);
                            out.borrow_mut().push(block);
                        }
                    }
                }),
            )
            .unwrap();
        while session.advance() {}
        assert_eq!(blocks.borrow().len(), 1);
        assert_eq!(blocks.borrow()[0].status, Some(Status(101)));
        assert_eq!(
            blocks.borrow()[0].notification,
            Some(Duration::from_secs(10))
        );
        assert_eq!((session.copies, session.pastes), (0, 0));
    }

    fn find(session: &Scripted, text: &str, case: bool, regex: bool) -> Result<Matches, Error> {
        let source = session.scrollback();
        gtk::glib::MainContext::new().block_on(search::find(
            source.as_ref(),
            Query {
                text: text.into(),
                case,
                regex,
            },
        ))
    }

    #[test]
    fn matches_count_occurrences_and_navigate_only_the_selected_tape() {
        let mut session = Scripted::new([
            Frame::Output("Warning warning\nwarning: 2 warnings\n".into()),
            Frame::Output("warning!\n".into()),
        ]);
        session.spawn(launch(), Rc::new(|_| {})).unwrap();
        assert!(session.advance());
        let mut matches = find(&session, "warning", true, false).unwrap();
        assert_eq!(matches.hits.len(), 3);
        assert_eq!(matches.selected_row(), Some(0));
        assert_eq!(matches.hits[0][0].bytes, 8..15);
        assert_eq!(matches.hits[1][0].row, 1);
        assert_eq!(matches.hits[2][0].bytes, 11..18);
        for expected in [2, 1, 0, 2] {
            matches.navigate(Direction::Previous);
            assert_eq!(matches.current, expected);
        }
        matches.navigate(Direction::Next);
        assert_eq!(matches.current, 0);
        assert_eq!(
            find(&session, "warning", false, false).unwrap().hits.len(),
            4
        );
        assert!(
            find(&session, "^warning", false, false)
                .unwrap()
                .hits
                .is_empty()
        );
        assert_eq!(
            find(&session, "^warning", false, true).unwrap().hits.len(),
            2
        );
        assert!(
            find(&session, "warningwarning", true, false)
                .unwrap()
                .hits
                .is_empty()
        );
        assert!(session.advance());
        assert_eq!(
            find(&session, "warning", false, false).unwrap().hits.len(),
            5
        );
        assert!(
            find(&Scripted::new([]), "warning", true, false)
                .unwrap()
                .hits
                .is_empty()
        );
        assert_eq!((session.copies, session.pastes), (0, 0));
    }

    #[test]
    fn search_ignores_zero_width_matches_and_never_returns_partial_totals() {
        let mut session = Scripted::new([]);
        session.output = "å.ß\nÅ.ß\n".into();
        assert_eq!(find(&session, "å.", false, false).unwrap().hits.len(), 2);
        assert_eq!(find(&session, "[", true, true).unwrap_err(), Error::Invalid);
        for query in ["", "^", "$", "x*", "nothing"] {
            let mut result = find(&session, query, true, true).unwrap();
            result.navigate(Direction::Next);
            result.navigate(Direction::Previous);
            assert_eq!(result.selected_row(), None);
        }
        assert_eq!(find(&session, "å*", true, true).unwrap().hits.len(), 1);
        session.output = "a".repeat(40_000);
        assert_eq!(find(&session, "a", false, true).unwrap_err(), Error::Limit);
        assert_eq!(
            find(&session, &"a".repeat(5000), true, false).unwrap_err(),
            Error::Limit
        );
    }

    #[test]
    fn invalid_arguments_do_not_consume_the_session() {
        let mut session = Scripted::new([]);
        let mut bad = launch();
        bad.args.push("a\0b".into());
        assert_eq!(
            session.spawn(bad, Rc::new(|_| {})),
            Err(StartError::InvalidCommand)
        );
        assert!(session.launch.is_none());
    }
}
