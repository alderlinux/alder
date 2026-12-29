use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use proptest::prelude::*;

use crate::*;

fn caller() -> Caller {
    Caller {
        bus_name: ":1.7".to_owned(),
        uid: Some(1000),
        pid: Some(123),
    }
}

fn yes() -> FakeAuthority {
    FakeAuthority::saying(Verdict::Yes)
}

fn procs_service() -> Service<MemProcesses, FakeAuthority, MemJournal> {
    let mut p = MemProcesses::new(999);
    p.add(1, 1, "init", false);
    p.add(2, 2, "kthreadd", true);
    p.add(500, 77, "thing", false);
    p.add(999, 5, "alder-admind", false);
    Service::new(p, yes(), MemJournal::default())
}

// ---- AD3 -------------------------------------------------------------------------------------

#[test]
fn ad3_nothing_without_authority() {
    for authority in [
        FakeAuthority::saying(Verdict::No),
        FakeAuthority::failing(AdminError::Failed),
    ] {
        let mut procs = MemProcesses::new(999);
        procs.add(500, 77, "thing", false);
        let mut s = Service::new(procs, authority, MemJournal::default());
        let p = s.signal_process(&caller(), 500, 77, "kill");
        assert!(matches!(
            p,
            Err(AdminError::NotAuthorized | AdminError::Failed)
        ));
        assert!(s.procs.opened().is_empty() && s.procs.sent().is_empty());
    }
}

#[test]
fn polkit_is_asked_each_time_and_names_the_process() {
    let mut procs = MemProcesses::new(999);
    procs.add(500, 77, "packagekitd", false);
    let mut s = Service::new(procs, yes(), MemJournal::default());
    s.signal_process(&caller(), 500, 77, "terminate").unwrap();
    s.signal_process(&caller(), 500, 77, "kill").unwrap();
    let asked = s.authority.asked();
    assert_eq!(asked.len(), 2);
    assert_eq!(
        asked[0],
        (
            "dev.alderlinux.admin.end-process".to_owned(),
            "End packagekitd".to_owned()
        )
    );
    assert_eq!(asked[1], asked[0]);
}

#[test]
fn a_dialog_message_cannot_carry_control_characters() {
    assert_eq!(display_safe("a\nb\u{1b}[0m"), "a b [0m");
    assert_eq!(display_safe(&"x".repeat(500)).len(), 120);
}

// ---- AD6 -------------------------------------------------------------------------------------

#[test]
fn ad6_one_process_only() {
    let mut s = procs_service();
    // The process named: signalled once, through the handle.
    assert_eq!(s.signal_process(&caller(), 500, 77, "terminate"), Ok(true));
    assert_eq!(s.procs.sent(), &[(500, SignalKind::Terminate)]);
    // Never pid 0, pid 1, a kernel thread or the helper: refused, before anyone is asked.
    for (pid, start) in [(0, 0), (1, 1), (2, 2), (999, 5)] {
        assert_eq!(
            s.signal_process(&caller(), pid, start, "kill"),
            Err(AdminError::Refused(Refusal::ProtectedProcess)),
            "pid {pid}"
        );
    }
    assert_eq!(s.authority.asked().len(), 1);
    assert_eq!(s.procs.sent().len(), 1);
    // A reused pid (another start time) is another process: nothing is sent, nobody is asked.
    assert_eq!(s.signal_process(&caller(), 500, 78, "kill"), Ok(false));
    assert_eq!(s.signal_process(&caller(), 4000, 1, "kill"), Ok(false));
    assert_eq!(s.authority.asked().len(), 1);
    assert_eq!(s.procs.sent().len(), 1);
    // Reused between the look and the open: the start time read through the handle gives it away.
    let mut s = procs_service();
    s.procs.reuse_after_info(500, 9000);
    assert_eq!(s.signal_process(&caller(), 500, 77, "kill"), Ok(false));
    assert!(s.procs.opened().contains(&500));
    assert!(s.procs.sent().is_empty(), "a reused pid was signalled");
    // Only two signals exist.
    assert_eq!(
        s.signal_process(&caller(), 500, 9000, "hup"),
        Err(AdminError::Refused(Refusal::BadSignal))
    );
}

// ---- AsyncService concurrency ---------------------------------------------------------------

#[derive(Default)]
struct ManualSlot {
    result: Option<Result<Verdict, AdminError>>,
}

struct ManualFuture(Rc<RefCell<ManualSlot>>);

impl Future for ManualFuture {
    type Output = Result<Verdict, AdminError>;
    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.0.borrow_mut().result.take() {
            Some(r) => Poll::Ready(r),
            None => Poll::Pending,
        }
    }
}

struct PendingCheck {
    slot: Rc<RefCell<ManualSlot>>,
}

#[derive(Default)]
struct ManualAuthority {
    pending: RefCell<Vec<PendingCheck>>,
}

impl ManualAuthority {
    fn resolve(&self, idx: usize, verdict: Result<Verdict, AdminError>) {
        self.pending.borrow()[idx].slot.borrow_mut().result = Some(verdict);
    }
}

impl AsyncAuthority for ManualAuthority {
    fn check(&self, _caller: Caller, _action_id: &'static str, _message: String) -> AuthFuture {
        let slot = Rc::new(RefCell::new(ManualSlot::default()));
        self.pending.borrow_mut().push(PendingCheck {
            slot: Rc::clone(&slot),
        });
        Box::pin(ManualFuture(slot))
    }
}

#[test]
fn async_service_handles_concurrent_polkit_checks_without_refcell_panic() {
    let mut procs = MemProcesses::new(999);
    procs.add(500, 77, "first", false);
    procs.add(501, 88, "second", false);
    let svc = AsyncService::new(procs, ManualAuthority::default(), MemJournal::default());
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);

    // Start two overlapping calls; both pass precheck and suspend awaiting polkit.
    let mut fut1 = svc.signal_process(caller(), 500, 77, "terminate".to_owned());
    let mut fut2 = svc.signal_process(caller(), 501, 88, "kill".to_owned());
    assert!(matches!(fut1.as_mut().poll(&mut cx), Poll::Pending));
    assert!(matches!(fut2.as_mut().poll(&mut cx), Poll::Pending));

    // A third call that fails precheck completes immediately while both polkit checks are open.
    let mut fut3 = svc.signal_process(caller(), 1, 1, "kill".to_owned());
    assert_eq!(
        fut3.as_mut().poll(&mut cx),
        Poll::Ready(Err(AdminError::Refused(Refusal::ProtectedProcess)))
    );

    // Second polkit check resolves first (out of order) with Yes; first resolves with No.
    svc.authority.resolve(1, Ok(Verdict::Yes));
    assert_eq!(fut2.as_mut().poll(&mut cx), Poll::Ready(Ok(true)));
    assert!(matches!(fut1.as_mut().poll(&mut cx), Poll::Pending));

    svc.authority.resolve(0, Ok(Verdict::No));
    assert_eq!(
        fut1.as_mut().poll(&mut cx),
        Poll::Ready(Err(AdminError::NotAuthorized))
    );

    svc.with_core(|core| {
        assert_eq!(core.procs.sent(), &[(501, SignalKind::Kill)]);
        assert_eq!(core.journal.0.len(), 3);
    });
}

#[test]
fn async_service_catches_pid_reuse_during_polkit_wait() {
    let mut procs = MemProcesses::new(999);
    procs.add(500, 77, "shortlived", false);
    let svc = AsyncService::new(procs, ManualAuthority::default(), MemJournal::default());
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);

    let mut fut = svc.signal_process(caller(), 500, 77, "kill".to_owned());
    assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Pending));

    // While the user is typing their password, pid 500 is reused by another process.
    svc.with_core_mut(|core| core.procs.add(500, 9999, "reused", false));
    svc.authority.resolve(0, Ok(Verdict::Yes));
    assert_eq!(fut.as_mut().poll(&mut cx), Poll::Ready(Ok(false)));
    svc.with_core(|core| {
        assert!(core.procs.sent().is_empty());
    });
}

// ---- the journal and the port ----------------------------------------------------------------

#[test]
fn every_call_is_journalled() {
    let mut s = procs_service();
    s.signal_process(&caller(), 500, 77, "terminate").unwrap();
    s.signal_process(&caller(), 1, 1, "kill").unwrap_err();
    s.signal_process(&caller(), 4000, 1, "kill").unwrap();
    assert_eq!(s.journal.0.len(), 3);
    let text = format!("{:?}", s.journal.0);
    assert!(text.contains("refused: protected-process"));
}

#[test]
fn the_fake_admin_conforms() {
    let mut procs = MemProcesses::new(999);
    procs.add(500, 77, "thing", false);
    let mut fake = FakeAdmin::new(procs, yes());
    assert_eq!(conformance::admin(&mut fake, 500, 77), Ok(()));
}

#[test]
fn refusal_codes_round_trip_through_a_message() {
    for r in [Refusal::ProtectedProcess, Refusal::BadSignal] {
        assert_eq!(
            Refusal::from_message(&format!("{}: detail", r.code())),
            Some(r)
        );
    }
    assert_eq!(Refusal::from_message("nonsense"), None);
}

#[test]
fn stat_is_read_by_the_last_bracket_and_never_panics() {
    let line = "7 (a) b (c)) S 1 1 1 0 -1 4194560 0 0 0 0 5 6 0 0 20 0 1 0 999 1 1 1\n";
    let info = parse_stat(line).unwrap();
    assert_eq!(
        (info.name.as_str(), info.start, info.kernel_thread),
        ("a) b (c)", 999, false)
    );
    let kthread = "2 (kthreadd) S 0 0 0 0 -1 2097216 0 0 0 0 0 0 0 0 20 0 1 0 5 0 0 0\n";
    assert!(parse_stat(kthread).unwrap().kernel_thread);
    assert!(
        parse_stat("").is_none() && parse_stat(") (").is_none() && parse_stat("1 (x) S").is_none()
    );
}

proptest! {
    #[test]
    fn parse_stat_is_total(text in "(?s).{0,200}") {
        let _ = parse_stat(&text);
    }
}
