//! The suite every [`Backup`] implementation passes: [`FakeBackup`](crate::FakeBackup), the
//! client over the bus, and the service's engine. Each check starts from a [`Fixture`] built with
//! `make`; `pump` lets asynchronous answers (a signal on the bus) arrive and is a no-op for an
//! implementation that answers inline. It returns the failures, empty when all pass.

use std::cell::RefCell;
use std::rc::Rc;

use alder_fileops::{Mtime, Name, Path, VolumeId};

use crate::fake::{Fixture, stored_nothing_differs, stored_with_differences};
use crate::port::{Backup, Change};
use crate::restore::{Answer, choose};
use crate::types::{
    BackupError, BackupId, Failure, Job, Location, Outcome, Reason, Settings, Status, Suitability,
};
use crate::{Exclusions, Rule};

type Make<'a> = &'a dyn Fn(Fixture) -> Box<dyn Backup>;

fn drive_location() -> Location {
    Location {
        volume: VolumeId::new(7),
        folder: Path::root(),
    }
}

fn n(t: &str) -> Name {
    Name::new(t).unwrap_or_else(|_| unreachable_name())
}

fn unreachable_name() -> Name {
    // `Name::new("x")` cannot fail; the fallback keeps the suite total.
    Name::new("x").unwrap_or_else(|_| unreachable_name())
}

/// Runs every check; returns one line for each that failed.
pub fn run(make: Make<'_>, pump: &dyn Fn()) -> Vec<String> {
    let mut failures = Vec::new();
    let mut check = |name: &str, ok: bool| {
        if !ok {
            failures.push(name.to_owned());
        }
    };
    let loc = drive_location();

    let b = make(Fixture::never_set_up());
    check(
        "never set up: status",
        b.status() == Ok(Status::NeverBackedUp),
    );
    check(
        "never set up: settings are the default",
        b.settings() == Ok(Settings::default()),
    );
    check(
        "never set up: back_up_now needs a location",
        b.back_up_now() == Err(BackupError::NoLocation),
    );
    check(
        "never set up: check of an absent drive",
        b.check(&loc) == Err(BackupError::NotConnected),
    );
    check(
        "never set up: restore of nothing",
        b.restore(BackupId::new(1), None) == Err(BackupError::NoSuchBackup(BackupId::new(1))),
    );

    let b = make(Fixture::not_connected(&loc));
    check(
        "not connected: status",
        b.status() == Ok(Status::LocationNotConnected),
    );
    check(
        "not connected: back_up_now",
        b.back_up_now() == Err(BackupError::NotConnected),
    );

    let b = make(Fixture::unsuitable(&loc, Reason::CannotHoldLinks));
    check(
        "unsuitable: check says why",
        b.check(&loc) == Ok(Suitability::Unsuitable(Reason::CannotHoldLinks)),
    );
    let refused = Settings {
        location: Some(loc.clone()),
        ..Settings::default()
    };
    check(
        "unsuitable: set_settings refuses and changes nothing",
        b.set_settings(refused) == Err(BackupError::Unsuitable(Reason::CannotHoldLinks))
            && b.settings()
                .is_ok_and(|s| s.location.as_ref() == Some(&loc)),
    );

    let b = make(Fixture::running(&loc));
    check(
        "running: status",
        matches!(b.status(), Ok(Status::Running(Job::BackingUp, _))),
    );
    check(
        "running: a second run is refused",
        b.back_up_now() == Err(BackupError::AlreadyRunning),
    );
    check("running: cancel", b.cancel().is_ok());
    check(
        "cancelled: status",
        matches!(
            b.status(),
            Ok(Status::Failed {
                job: Job::BackingUp,
                reason: Failure::Cancelled,
                ..
            })
        ),
    );
    check(
        "cancelled: nothing to cancel",
        b.cancel() == Err(BackupError::NotRunning),
    );

    let b = make(Fixture::done(&loc, Mtime::new(5), Outcome::default()));
    let mut wanted = Settings {
        location: Some(loc.clone()),
        when_connected: true,
        exclusions: Exclusions::defaults(),
    };
    wanted
        .exclusions
        .add(Rule::Folder(Path::parse("/Videos/raw").unwrap_or_default()));
    check(
        "settings round trip",
        b.set_settings(wanted.clone()).is_ok() && b.settings() == Ok(wanted),
    );

    let heard = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&heard);
    let guard = b.watch(Box::new(move |c| sink.borrow_mut().push(c.clone())));
    pump();
    let before = heard.borrow().len();
    check("a finished run can be repeated", b.back_up_now().is_ok());
    pump();
    check(
        "watch hears the status change",
        heard
            .borrow()
            .iter()
            .skip(before)
            .any(|c| *c == Change::Status),
    );
    drop(guard);
    pump();
    let after = heard.borrow().len();
    b.cancel().unwrap_or_default();
    b.back_up_now().unwrap_or_default();
    pump();
    check(
        "a dropped watch hears nothing more",
        heard.borrow().len() == after,
    );

    let f = Fixture::never_set_up().with_backup(stored_nothing_differs(
        &loc,
        BackupId::new(1),
        n("old"),
    ));
    let b = make(f);
    check(
        "restore without differences needs no choice",
        b.preview_restore(BackupId::new(1))
            .is_ok_and(|p| !p.needs_choice())
            && b.restore(BackupId::new(1), None).is_ok()
            && matches!(b.status(), Ok(Status::Restored(_))),
    );

    let f = Fixture::never_set_up().with_backup(stored_with_differences(
        &loc,
        BackupId::new(2),
        n("old"),
        n("web"),
        n("api"),
    ));
    let b = make(f);
    check(
        "restore with differences wants a choice",
        b.restore(BackupId::new(2), None) == Err(BackupError::ChoiceRequired)
            && b.status() == Ok(Status::NeverBackedUp),
    );
    check(
        "restore with a choice",
        b.restore(BackupId::new(2), Some(choose(Answer::KeepMine)))
            .is_ok()
            && matches!(b.status(), Ok(Status::Restored(r)) if r.groves.len() == 2),
    );

    let mut older = stored_nothing_differs(&loc, BackupId::new(1), n("old"));
    older.found.at = Mtime::new(10);
    let mut newer = stored_nothing_differs(&loc, BackupId::new(2), n("new"));
    newer.found.at = Mtime::new(20);
    let b = make(
        Fixture::never_set_up()
            .with_backup(older)
            .with_backup(newer),
    );
    check(
        "find lists newest first",
        b.find(&loc)
            .is_ok_and(|v| v.iter().map(|f| f.id.get()).collect::<Vec<_>>() == vec![2, 1]),
    );
    check(
        "preview of an unknown backup",
        b.preview_restore(BackupId::new(9)) == Err(BackupError::NoSuchBackup(BackupId::new(9))),
    );
    failures
}
