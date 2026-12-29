use super::*;

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn words_are_kept_exactly_as_given() {
    let odd = [
        "sh",
        "-c",
        "echo $HOME; rm -rf *",
        "",
        " spaced arg ",
        "a'b\"c",
        "--",
        "-e",
    ];
    let command = HostCommand::new(words(&odd), None).unwrap();
    assert_eq!(command.program(), "sh");
    assert_eq!(command.args(), &words(&odd[1..])[..]);
}

#[test]
fn a_command_needs_a_program() {
    assert_eq!(
        HostCommand::new(Vec::new(), None),
        Err(CommandError::Missing)
    );
    assert_eq!(
        HostCommand::new(words(&[""]), None),
        Err(CommandError::NoProgram)
    );
    assert_eq!(
        HostCommand::new(words(&["", "htop"]), None),
        Err(CommandError::NoProgram)
    );
}

#[test]
fn a_nul_byte_is_refused_in_any_word() {
    assert_eq!(
        HostCommand::new(words(&["ht\0op"]), None),
        Err(CommandError::Nul)
    );
    assert_eq!(
        HostCommand::new(words(&["htop", "a\0b"]), None),
        Err(CommandError::Nul)
    );
}

#[test]
fn the_callers_directory_is_absolute() {
    assert!(HostCommand::new(words(&["ls"]), Some("/tmp".into())).is_ok());
    assert_eq!(
        HostCommand::new(words(&["ls"]), Some("tmp".into())),
        Err(CommandError::Directory)
    );
}

#[test]
fn command_environment_is_filtered_and_redacted_in_debug() {
    let command = HostCommand::with_environment(
        words(&["env"]),
        Some("/tmp".into()),
        vec![
            ("FOO".into(), "secret-value-123".into()),
            ("PATH".into(), "/custom/bin:/usr/bin".into()),
            ("LD_PRELOAD".into(), "/tmp/evil.so".into()),
            ("BASH_ENV".into(), "/tmp/evil.sh".into()),
        ],
    )
    .unwrap();
    assert_eq!(
        command.environment(),
        &[
            ("PATH".into(), "/custom/bin:/usr/bin".into()),
            ("FOO".into(), "secret-value-123".into()),
        ]
    );
    let debug = format!("{command:?}");
    assert!(debug.contains("FOO") && debug.contains("PATH"));
    assert!(
        !debug.contains("secret-value-123"),
        "Debug must never expose env values"
    );
}

#[test]
fn the_title_is_the_programs_file_name() {
    let name = |program: &str| {
        HostCommand::new(words(&[program]), None)
            .map(|c| c.name().to_owned())
            .unwrap()
    };
    assert_eq!(name("htop"), "htop");
    assert_eq!(name("/usr/bin/htop"), "htop");
    assert_eq!(name("./run.sh"), "run.sh");
    assert_eq!(name("/"), "/");
}

#[test]
fn exits_say_how_the_child_ended() {
    assert_eq!(Exit::Code(0).label(), "exited 0");
    assert_eq!(Exit::Code(127).label(), "exited 127");
    assert_eq!(Exit::Signal(9).label(), "killed by signal 9");
    assert_eq!(Exit::NotStarted.label(), "could not start");
}

mod machine {
    use super::*;
    use crate::{Activity, Event, PaneId, State, Target, WindowView, view};

    fn command(list: &[&str]) -> HostCommand {
        HostCommand::new(words(list), Some("/work".into())).unwrap()
    }

    fn open(state: &mut State, list: &[&str]) -> PaneId {
        match state.event(Event::RunCommand(command(list))) {
            crate::Command::Run(id, run) => {
                assert_eq!(run, command(list));
                id
            }
            other => panic!("expected Run, got {other:?}"),
        }
    }

    fn tab_titles(state: &State) -> Vec<String> {
        match view(state).unwrap() {
            WindowView::Tabs(tabs) => tabs.iter().map(|t| t.title.as_str().to_owned()).collect(),
            WindowView::Empty(_) => Vec::new(),
        }
    }

    #[test]
    fn a_command_opens_a_host_tab_titled_by_its_program() {
        let mut state = State::default();
        let id = open(&mut state, &["/usr/bin/htop", "-d", "5"]);
        assert_eq!(state.focused(), Some(id));
        assert_eq!(state.place(id), Some(groves_core::location::Place::Host));
        assert_eq!(tab_titles(&state), ["htop"]);
        let WindowView::Tabs(tabs) = view(&state).unwrap() else {
            panic!("expected tabs");
        };
        assert_eq!(tabs[0].target, Target::Host.chip().unwrap());
    }

    #[test]
    fn a_program_title_replaces_the_name() {
        let mut state = State::default();
        let id = open(&mut state, &["htop"]);
        state.event(Event::Title(id, alder_view::Text::new("htop: 4 cores")));
        assert_eq!(tab_titles(&state), ["htop: 4 cores"]);
    }

    #[test]
    fn an_ended_command_stays_and_says_how_it_ended() {
        let mut state = State::default();
        let id = open(&mut state, &["make", "test"]);
        assert_eq!(
            state.event(Event::Exited(id, Exit::Code(2))),
            crate::Command::None
        );
        assert_eq!(state.exit(id), Some(Exit::Code(2)));
        assert_eq!(tab_titles(&state), ["make (exited 2)"]);
        // A second report does not rewrite what already happened.
        state.event(Event::Exited(id, Exit::Signal(9)));
        assert_eq!(state.exit(id), Some(Exit::Code(2)));
        // It goes only when closed, and closing it asks nothing: nothing is running.
        assert_eq!(
            state.event(Event::CloseCurrent),
            crate::Command::CloseWindow
        );
        assert!(state.close_question().is_none());
    }

    #[test]
    fn a_shell_that_exits_still_leaves_its_tab() {
        let mut state = State::default();
        state.event(Event::NewTab(Target::Host));
        let shell = state.focused().unwrap();
        assert_eq!(
            state.event(Event::Exited(shell, Exit::Code(0))),
            crate::Command::CloseWindow
        );
        assert!(state.focused().is_none());
    }

    #[test]
    fn a_running_command_asks_before_it_is_closed() {
        let mut state = State::default();
        open(&mut state, &["sleep", "100"]);
        assert_eq!(state.event(Event::CloseCurrent), crate::Command::None);
        assert!(state.close_question().is_some());
    }

    #[test]
    fn a_command_that_could_not_start_stays_to_be_read() {
        let mut state = State::default();
        let id = open(&mut state, &["no-such-program"]);
        assert_eq!(state.event(Event::SpawnFailed(id)), crate::Command::None);
        assert_eq!(state.exit(id), Some(Exit::NotStarted));
        assert_eq!(tab_titles(&state), ["no-such-program (could not start)"]);
    }

    #[test]
    fn a_hidden_command_that_ends_is_marked_finished() {
        let mut state = State::default();
        let id = open(&mut state, &["make"]);
        state.event(Event::NewTab(Target::Host));
        state.event(Event::Exited(id, Exit::Code(0)));
        let WindowView::Tabs(tabs) = view(&state).unwrap() else {
            panic!("expected tabs");
        };
        assert_eq!(tabs[0].activity, Activity::Finished);
    }

    #[test]
    fn each_command_gets_a_tab_of_its_own() {
        let mut state = State::default();
        let a = open(&mut state, &["ls"]);
        let b = open(&mut state, &["ls"]);
        assert_ne!(a, b);
        assert_eq!(tab_titles(&state).len(), 2);
        assert_eq!(state.focused(), Some(b));
    }
}
