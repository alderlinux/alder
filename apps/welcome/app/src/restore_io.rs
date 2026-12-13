//! What the restore dialog asks of the backup service: each [`Command`] of the model carried out
//! against the `Backup` port, giving back the events it causes. No toolkit: the dialog runs this
//! on a worker, and a test runs it against `FakeBackup`.

use alder_backup::{Backup, BackupError, BackupId, Found, Location};
use alder_welcome_model::restore::{Command, Event, Scan};

/// Run `op` on the id the service gives the backup `id` now. The service numbers what its last
/// `find` returned, and forgets the numbers when it exits (it does, when idle) or looks at another
/// drive, so an id from the scan can be stale or can name another backup. Look again, drive by
/// drive, and use the id of the one with the same computer and time before looking at the next.
fn with_fresh_id<T>(
    backup: &dyn Backup,
    drives: &[Location],
    known: &[Found],
    id: BackupId,
    op: impl Fn(BackupId) -> Result<T, BackupError>,
) -> Result<T, BackupError> {
    let Some(wanted) = known.iter().find(|f| f.id == id) else {
        return op(id);
    };
    for location in drives {
        let Ok(now) = backup.find(location) else {
            continue;
        };
        if let Some(same) = now
            .iter()
            .find(|f| f.computer == wanted.computer && f.at == wanted.at)
        {
            return op(same.id);
        }
    }
    Err(BackupError::NoSuchBackup(id))
}

/// Carry out one command. `drives` says which locations to look at, `known` is what the scan
/// found; `Close` is the dialog's own.
pub fn execute(
    backup: &dyn Backup,
    drives: &[Location],
    known: &[Found],
    command: &Command,
) -> Vec<Event> {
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
        Command::Preview(id) => vec![Event::Previewed(
            *id,
            with_fresh_id(backup, drives, known, *id, |b| backup.preview_restore(b)),
        )],
        Command::Start(id, choice) => {
            let started = with_fresh_id(backup, drives, known, *id, |b| backup.restore(b, *choice));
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
        Command::Close => Vec::new(),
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

    fn known_of(state: &Restore) -> Vec<alder_backup::Found> {
        state
            .scan
            .as_ref()
            .map(|s| s.found.clone())
            .unwrap_or_default()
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
                    queue.extend(execute(backup, drives, &known_of(&state), c));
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
    fn an_id_the_service_no_longer_knows_is_looked_up_again() {
        let loc = location();
        let stored =
            stored_nothing_differs(&loc, BackupId::new(1), Name::new("Rowan's laptop").unwrap());
        let fake = FakeBackup::new(Fixture::never_set_up().with_backup(stored));
        let drives = [loc];
        let real = fake.find(&drives[0]).unwrap();
        // The scan saw the backup as number 41 (the service has since exited and renumbered).
        let stale = alder_backup::Found {
            id: BackupId::new(41),
            ..real[0].clone()
        };
        let events = execute(
            &fake,
            &drives,
            &[stale],
            &Command::Preview(BackupId::new(41)),
        );
        assert!(
            matches!(events.as_slice(), [Event::Previewed(_, Ok(_))]),
            "{events:?}"
        );
        let gone = execute(&fake, &drives, &[], &Command::Preview(BackupId::new(41)));
        assert!(
            matches!(
                gone.as_slice(),
                [Event::Previewed(_, Err(BackupError::NoSuchBackup(_)))]
            ),
            "{gone:?}"
        );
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
