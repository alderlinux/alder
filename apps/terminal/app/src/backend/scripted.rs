//! Deterministic session for window tests. A test advances the tape one frame at a time.

use super::{Backend, Direction, Launch, Listener, Report, StartError, Style};
use libadwaita::gtk;
use std::collections::VecDeque;

pub enum Frame {
    Output(String),
    Event(Report),
}

pub struct Scripted {
    tape: VecDeque<Frame>,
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

    fn search(&mut self, query: &str, _: Direction) -> bool {
        !query.is_empty() && !query.contains('\0') && self.output.contains(query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_tokens::Tokens;
    use std::cell::RefCell;
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;
    use std::rc::Rc;

    fn launch() -> Launch {
        Launch {
            program: "not-an-executable".into(),
            args: vec!["two words".into()],
            environment: vec![("LANG".into(), "C".into())],
            directory: Some("/work".into()),
        }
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
