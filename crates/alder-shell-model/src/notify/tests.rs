use super::*;
use proptest::prelude::*;

fn inc(summary: &str) -> Incoming {
    Incoming {
        app_name: "app".into(),
        desktop_entry: None,
        replaces: None,
        icon: String::new(),
        summary: summary.into(),
        body: String::new(),
        actions: vec![],
        urgency: Urgency::Normal,
        timeout: None,
    }
}
fn at(ms: u64) -> Millis {
    Millis(ms)
}

#[test]
fn three_show_and_two_wait_then_follow_as_the_first_leave() {
    let mut n = Notifications::new();
    let ids: Vec<_> = (0..5)
        .map(|i| n.receive(inc(&format!("n{i}")), at(0)))
        .collect();
    assert_eq!(n.visible().len(), 3);
    assert_eq!(n.waiting(), 2);
    // Newest on top.
    assert_eq!(n.visible()[0].id, ids[2]);
    let closed = n.tick(at(6000));
    assert_eq!(closed.len(), 3);
    assert!(closed.iter().all(|c| c.reason == CloseReason::Expired));
    assert_eq!(n.visible().len(), 2);
    assert_eq!(n.waiting(), 0);
    assert_eq!(n.history().len(), 3);
    assert_eq!(n.unread(), 3);
}

#[test]
fn do_not_disturb_collects_but_critical_still_shows() {
    let mut n = Notifications::new();
    n.set_do_not_disturb(true);
    let a = n.receive(inc("quiet"), at(0));
    let mut c = inc("battery");
    c.urgency = Urgency::Critical;
    let b = n.receive(c, at(0));
    assert_eq!(n.place(a), Some(Where::History));
    assert_eq!(n.place(b), Some(Where::Visible));
    assert_eq!(n.unread(), 1);
}

#[test]
fn critical_stays_until_dismissed_and_zero_timeout_never_expires() {
    let mut n = Notifications::new();
    let mut c = inc("c");
    c.urgency = Urgency::Critical;
    let a = n.receive(c, at(0));
    let mut z = inc("z");
    z.timeout = Some(Millis(0));
    let b = n.receive(z, at(0));
    assert!(n.tick(at(10_000_000)).is_empty());
    assert_eq!(n.next_deadline(), None);
    assert_eq!(n.place(a), Some(Where::Visible));
    assert_eq!(
        n.close(b, CloseReason::Dismissed, at(1)).map(|c| c.reason),
        Some(CloseReason::Dismissed)
    );
}

#[test]
fn a_replacement_keeps_its_id_and_its_place() {
    let mut n = Notifications::new();
    let a = n.receive(inc("a"), at(0));
    let b = n.receive(inc("b"), at(0));
    let mut r = inc("b2");
    r.replaces = Some(b);
    assert_eq!(n.receive(r, at(1000)), b);
    assert_eq!(
        n.visible()
            .iter()
            .map(|x| x.summary.as_str())
            .collect::<Vec<_>>(),
        ["b2", "a"]
    );
    assert_eq!(n.place(a), Some(Where::Visible));
    // Replacing an id that is not live is a new notification.
    let mut r = inc("x");
    r.replaces = NotificationId::new(999);
    let x = n.receive(r, at(0));
    assert_ne!(x.get(), 999);
}

#[test]
fn pausing_stops_the_timer_and_resuming_restarts_what_was_left() {
    let mut n = Notifications::new();
    let a = n.receive(inc("a"), at(0));
    n.pause(a, at(4000));
    assert!(n.tick(at(60_000)).is_empty());
    n.resume(a, at(60_000));
    assert!(n.tick(at(61_999)).is_empty());
    assert_eq!(n.tick(at(62_000)).len(), 1);
}

#[test]
fn closing_frees_a_slot_for_a_waiting_one() {
    let mut n = Notifications::new();
    let ids: Vec<_> = (0..4)
        .map(|i| n.receive(inc(&format!("{i}")), at(0)))
        .collect();
    assert_eq!(n.place(ids[3]), Some(Where::Waiting));
    n.close(ids[0], CloseReason::ClosedByApp, at(10));
    assert_eq!(n.place(ids[3]), Some(Where::Visible));
}

#[test]
fn markup_keeps_balanced_basic_tags_and_escapes_the_rest() {
    assert_eq!(
        body_markup("a <b>bold</b> & <i>it"),
        "a <b>bold</b> &amp; <i>it</i>"
    );
    assert_eq!(
        body_markup("<script>x</script>"),
        "&lt;script&gt;x&lt;/script&gt;"
    );
    assert_eq!(body_markup("</b>x"), "&lt;/b&gt;x");
    assert_eq!(body_markup("5 &lt; 6 &copy;"), "5 &lt; 6 &amp;copy;");
    assert_eq!(
        body_markup("<a href=\"x\">l</a>"),
        "&lt;a href=&quot;x&quot;&gt;l&lt;/a&gt;"
    );
}

#[derive(Clone, Debug)]
enum Op {
    Receive {
        urgency: u8,
        timeout: Option<u32>,
        replaces: Option<usize>,
    },
    Advance(u64),
    Close(usize),
    Dnd(bool),
    Pause(usize),
    Resume(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0u8..3, prop::option::of(prop::sample::select(vec![0u32, 500, 6000, 20_000])), prop::option::of(0usize..8))
            .prop_map(|(urgency, timeout, replaces)| Op::Receive { urgency, timeout, replaces }),
        3 => (0u64..8000).prop_map(Op::Advance),
        1 => (0usize..8).prop_map(Op::Close),
        1 => any::<bool>().prop_map(Op::Dnd),
        1 => (0usize..8).prop_map(Op::Pause),
        1 => (0usize..8).prop_map(Op::Resume),
    ]
}

proptest! {
    /// N1, N2, N3, N4, N7 over arbitrary histories.
    #[test]
    fn claims(ops in prop::collection::vec(op(), 0..80)) {
        let mut n = Notifications::new();
        let mut now = 0u64;
        let mut ids: Vec<NotificationId> = Vec::new();
        // Model of what must still exist: received and not dismissed.
        let mut alive: std::collections::BTreeSet<NotificationId> = Default::default();
        for o in ops {
            match o {
                Op::Receive { urgency, timeout, replaces } => {
                    let mut i = inc("s");
                    i.urgency = Urgency::from_hint(urgency);
                    i.timeout = timeout.map(|ms| Millis(u64::from(ms)));
                    i.replaces = replaces.and_then(|k| ids.get(k).copied());
                    let was_alive = i.replaces.is_some_and(|r| alive.contains(&r));
                    let dnd = n.do_not_disturb();
                    let before = n.visible().len();
                    let id = n.receive(i.clone(), at(now));
                    prop_assert!(id.get() != 0);
                    if was_alive {
                        // N4: same id.
                        prop_assert_eq!(Some(id), i.replaces);
                    } else {
                        // N7: a new id was not in use.
                        prop_assert!(!alive.contains(&id));
                        // N2: DND collects.
                        if dnd && i.urgency != Urgency::Critical {
                            prop_assert_eq!(n.place(id), Some(Where::History));
                            prop_assert_eq!(n.visible().len(), before);
                        }
                    }
                    alive.insert(id);
                    ids.push(id);
                }
                Op::Advance(dt) => {
                    let prev = now;
                    now += dt;
                    let before: Vec<_> = n.visible().iter().map(|x| x.id).collect();
                    let deadline = n.next_deadline();
                    let closed = n.tick(at(now));
                    // N3: nothing leaves before its deadline, and each leaves once.
                    if let Some(d) = deadline {
                        if d.0 > now { prop_assert!(closed.is_empty()); }
                    }
                    let mut seen = std::collections::BTreeSet::new();
                    for c in &closed {
                        prop_assert!(seen.insert(c.id));
                        prop_assert!(before.contains(&c.id));
                        prop_assert_eq!(c.reason, CloseReason::Expired);
                    }
                    let _ = prev;
                }
                Op::Close(k) => {
                    if let Some(id) = ids.get(k).copied() {
                        let r = n.close(id, CloseReason::Dismissed, at(now));
                        prop_assert_eq!(r.is_some(), alive.remove(&id));
                    }
                }
                Op::Dnd(on) => n.set_do_not_disturb(on),
                Op::Pause(k) => if let Some(id) = ids.get(k).copied() { n.pause(id, at(now)); },
                Op::Resume(k) => if let Some(id) = ids.get(k).copied() { n.resume(id, at(now)); },
            }
            // N1: everything alive is in exactly one place (bounded queues aside), at most 3 visible.
            prop_assert!(n.visible().len() <= MAX_VISIBLE);
            let total = n.visible().len() + n.waiting() + n.history().len();
            prop_assert_eq!(total, n.len());
            if n.len() < MAX_WAITING.min(MAX_HISTORY) {
                prop_assert_eq!(n.len(), alive.len());
                for id in &alive { prop_assert!(n.place(*id).is_some()); }
            }
            // Free slots are filled while anything waits.
            prop_assert!(n.waiting() == 0 || n.visible().len() == MAX_VISIBLE);
        }
    }

    /// The markup is always well formed: only our three tags, balanced, no stray `<`.
    #[test]
    fn markup_is_well_formed(s in "[a-z<>/&;biu ]{0,40}") {
        let m = body_markup(&s);
        let mut depth: Vec<char> = Vec::new();
        let mut chars = m.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '<' {
                let closing = chars.peek() == Some(&'/');
                if closing { chars.next(); }
                let name = chars.next().unwrap_or('?');
                prop_assert!(matches!(name, 'b' | 'i' | 'u'));
                prop_assert_eq!(chars.next(), Some('>'));
                if closing { prop_assert_eq!(depth.pop(), Some(name)); } else { depth.push(name); }
            } else {
                prop_assert!(c != '>');
            }
        }
        prop_assert!(depth.is_empty());
    }
}

#[test]
fn history_groups_by_app_newest_first() {
    let mut n = Notifications::new();
    n.set_do_not_disturb(true);
    for (app, summary) in [("Chat", "a1"), ("Mail", "b1"), ("Chat", "a2")] {
        let mut i = inc(summary);
        i.app_name = app.into();
        n.receive(i, at(0));
    }
    let h = n.history();
    let g = group_by_app(&h);
    assert_eq!(g.len(), 2);
    assert_eq!(g[0].app_name, "Chat");
    assert_eq!(g[0].items[0].summary, "a2");
    assert_eq!(g[0].items[1].summary, "a1");
    assert_eq!(g[1].app_name, "Mail");
}

#[test]
fn groups_follow_their_newest_member() {
    let mk = |id: u32, app: &str| Notification {
        id: NotificationId::new(id).unwrap(),
        app_name: app.into(),
        desktop_entry: None,
        icon: String::new(),
        summary: format!("{app}{id}"),
        body: String::new(),
        actions: vec![],
        urgency: Urgency::Normal,
        timeout: None,
    };
    let list = [mk(5, "Mail"), mk(4, "Chat"), mk(3, "Mail"), mk(2, "Chat")];
    let refs: Vec<&Notification> = list.iter().collect();
    let g = group_by_app(&refs);
    assert_eq!(g.len(), 2);
    assert_eq!(g[0].app_name, "Mail");
    assert_eq!(g[0].items.len(), 2);
    assert_eq!(g[1].items[0].id.get(), 4);
}

#[test]
fn age_labels() {
    assert_eq!(age_label(5), "just now");
    assert_eq!(age_label(120), "2 min ago");
    assert_eq!(age_label(7200), "2 h ago");
    assert_eq!(age_label(90_000), "yesterday");
    assert_eq!(age_label(86_400 * 5), "5 days ago");
}

#[test]
fn restored_history_keeps_ids_and_unread_and_never_collides() {
    let mut n = Notifications::new();
    let id7 = NotificationId::new(7).unwrap();
    n.restore_history(vec![(id7, inc("old"), true), (id7, inc("dup"), false)]);
    assert_eq!(n.history().len(), 1);
    assert_eq!(n.unread(), 1);
    assert!(n.is_unread(id7));
    let fresh = n.receive(inc("new"), at(0));
    assert!(fresh.get() > 7);
    n.mark_all_read();
    assert!(!n.is_unread(id7));
}
