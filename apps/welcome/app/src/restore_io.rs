//! What the restore dialog asks of the backup service: each [`Command`] of the model carried out
//! against the `Backup` port, giving back the events it causes. No toolkit: the dialog runs this
//! on a worker, and a test runs it against `FakeBackup`.

use alder_backup::{Backup, Job, Location, Status};
use alder_welcome_model::restore::{Command, Event, Scan};

/// Carry out one command. `drives` says which locations to look at; `Close` is the dialog's own.
pub fn execute(backup: &dyn Backup, drives: &[Location], command: &Command) -> Vec<Event> {
    match command {
        Command::Scan => {
            let mut found = Vec::new();
            for location in drives {
                // A drive that cannot be read is one with no backup on it.
                if let Ok(mut backups) = backup.find(location) {
                    found.append(&mut backups);
                }
            }
            found.sort_by_key(|f| std::cmp::Reverse(f.at));
            vec![Event::Scanned(Scan {
                drives: drives.len(),
                found,
            })]
        }
        Command::Preview(id) => vec![Event::Previewed(*id, backup.preview_restore(*id))],
        Command::Start(id, choice) => {
            let started = backup.restore(*id, *choice);
            let ok = started.is_ok();
            let mut events = vec![Event::Started(started)];
            if ok && let Ok(status) = backup.status() {
                events.push(Event::StatusChanged(status));
            }
            events
        }
        Command::CancelJob => {
            // Nothing running is not a problem: the status says how it ended.
            drop(backup.cancel());
            backup
                .status()
                .map_or_else(|_| Vec::new(), |s| vec![Event::StatusChanged(s)])
        }
        Command::CheckRunning => match backup.status() {
            Ok(status @ Status::Running(Job::Restoring, _)) => vec![Event::Attached(status)],
            Ok(_) | Err(_) => Vec::new(),
        },
        // The dialog's own.
        Command::OpenGroves | Command::Close => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alder_backup::fake::{Fixture, stored_nothing_differs, stored_with_differences};
    use alder_backup::{Answer, BackupId, FakeBackup};
    use alder_fileops::{Name, Path};
    use alder_welcome_model::restore::{self, Restore, Step};

    fn location() -> Location {
        Location {
            volume: alder_fileops::VolumeId::new(7),
            folder: Path::root(),
        }
    }

    /// Feed events one at a time; each command's events go back in before the next.
    fn settle(backup: &dyn Backup, drives: &[Location], events: Vec<Event>) -> Restore {
        feed(Restore::default(), backup, drives, events)
    }

    fn feed(
        mut state: Restore,
        backup: &dyn Backup,
        drives: &[Location],
        events: Vec<Event>,
    ) -> Restore {
        for first in events {
            let mut queue = std::collections::VecDeque::from([first]);
            while let Some(event) = queue.pop_front() {
                let (next, commands) = restore::step(state, event);
                state = next;
                for c in &commands {
                    queue.extend(execute(backup, drives, c));
                }
            }
        }
        state
    }

    #[test]
    fn no_drive_finds_nothing_and_waits() {
        let fake = FakeBackup::new(Fixture::never_set_up());
        let s = settle(&fake, &[], vec![Event::Opened]);
        assert_eq!(s.scan.as_ref().map(|c| c.drives), Some(0));
        assert_eq!(s.step, Step::Choose);
    }

    #[test]
    fn one_backup_found_runs_to_the_result() {
        let loc = location();
        let stored =
            stored_nothing_differs(&loc, BackupId::new(1), Name::new("Rowan's laptop").unwrap());
        let fake = FakeBackup::new(Fixture::never_set_up().with_backup(stored));
        let drives = [loc];
        let s = settle(
            &fake,
            &drives,
            vec![Event::Opened, Event::NextPressed, Event::RestorePressed],
        );
        assert_eq!(s.step, Step::Done, "{s:?}");
    }

    #[test]
    fn two_found_and_differences_wait_for_the_answer_then_finish() {
        let loc = location();
        let a = stored_with_differences(
            &loc,
            BackupId::new(1),
            Name::new("Rowan's laptop").unwrap(),
            Name::new("rust").unwrap(),
            Name::new("data").unwrap(),
        );
        let b = stored_nothing_differs(&loc, BackupId::new(2), Name::new("Old desktop").unwrap());
        let fake = FakeBackup::new(Fixture::never_set_up().with_backup(a).with_backup(b));
        let drives = [loc];
        let s = settle(
            &fake,
            &drives,
            vec![
                Event::Opened,
                Event::Selected(BackupId::new(1)),
                Event::NextPressed,
                Event::RestorePressed,
            ],
        );
        assert_eq!(s.step, Step::Review, "restore waits for the question");
        assert_eq!(s.scan.as_ref().map(|c| c.found.len()), Some(2));
        let s2 = feed(
            s,
            &fake,
            &drives,
            vec![Event::Answered(Answer::KeepMine), Event::RestorePressed],
        );
        assert_eq!(s2.step, Step::Done, "{s2:?}");
    }
}
