---
rfc: "2026-12-10-notification-model"
title: "Notification model: a service that remembers, a presenter that can restart"
status: draft
implementation: partial
authors: [Claude]
created: 2026-12-10
updated: 2026-12-10
issue: https://github.com/alderlinux/alder/issues/12
milestone: "M1: alpha, the author lives in it"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Notification model: a service that remembers, a presenter that can restart

## Summary and motivation

Notifications are where a desktop is most often rude: toasts that cover what you are doing, a pile that grows without order, and history that vanishes when the shell restarts. Alder's model has three rules.

1. **Nothing is lost.** Every notification is either on screen, counted in the collapsed stack, or in history, until the user dismisses it.
2. **Never more than three toasts**, newest on top; the rest collapse into a count.
3. **Do not disturb collects.** With it on, nothing appears, and everything is waiting in the notification centre.

It is split into two processes so the restart rule holds: `alder-notifyd` owns the D-Bus name and the state; `alder-notifications` draws toasts and the notification centre and can be killed at any moment.

This needs an RFC because it implements a public D-Bus contract that every app uses, and because the grouping and expiry rules are decision logic.

## Observable behaviour

Drawn in design v3: [the toast](../../design/mockups/06b-toast.png) and [the notification centre with the calendar](../../design/mockups/06-notifications.png), described in [v3.md](../../design/v3.md#notifications). M1 builds toasts ([`m1-1-desk.png`](../../design/mockups/m1-1-desk.png)); the centre, the count and do not disturb are M2. Positions and shapes are the design's; the rules are this RFC's.

- **Toasts** appear at the bottom right, 8 px above the taskbar, 372 px wide, for six seconds. Each shows the app's icon, a title, one or two lines and up to two actions, and the grove chip when it came from a grove. Hovering pauses the timeout; an urgent one stays until dismissed. At most three are on screen, newest on top; the rest wait their turn. (v3 draws one toast. How a waiting fourth is shown, if at all, is not drawn.)
- **The count.** A toast that times out without being opened adds one to a small copper count beside the clock. Nothing else is written into the taskbar.
- **The notification centre** opens above the clock as two stacked cards. The first holds notifications grouped by app, newest group first, with inline actions and reply, a quiet one-line form for low-priority notices, and Clear all. The second holds the date, a month grid that starts on Monday, and today's agenda when a calendar is connected. Media controls are in quick settings, not here.
- **Do not disturb** is a tile in quick settings. While it is on, no toast appears and no sound plays; notifications still arrive in the centre, and the count beside the clock gives way to a moon. Critical notifications (low battery, a failed update) still appear.
- **Replacing.** An app that updates a notification (a download's progress, a message thread) changes it in place: same position, no new toast unless the app asks.
- **Actions** work from the toast and from history, as long as the app that sent them is still running; a notification whose app has gone offers only "Open app".
- **Restart.** Kill `alder-notifications`: history and the toasts that were on screen return when it does. Kill `alder-notifyd`: apps' later notifications are received after it restarts within a second; history since sign-in is restored from its journal.
- **System notifications** follow the same rules. An update that is ready raises one notification, not one per check.

## Claims and acceptance tests

Decisions are `alder_kernel::notify::{receive, expire, present}` over a logical clock. Claims (full statements in [verification.md](../verification.md)):

| Claim | Statement | How |
| --- | --- | --- |
| N1 `conservation` | Every notification received and not dismissed is in exactly one place: a visible toast, the collapsed count, or history. Visible toasts never exceed three. | Proved |
| N2 `do_not_disturb_collects` | With do not disturb on, no non-critical toast is shown and history still grows by one per notification. | Proved |
| N3 `expiry_sound` | A toast leaves no earlier than its timeout and exactly once; a toast with no timeout never expires on its own. | Proved over a logical clock |
| N4 `replace_in_place` | A notification that replaces another keeps its ID and its position in its group. | Proved |
| N5 `grouping_stable` | Groups are by app, newest first; receiving a notification never reorders notifications inside another app's group. | Proved |
| N6 `presenter_restart` | A presenter rebuilt from the service's state shows what one that watched every signal shows. | Proved, as the window model's S1 |
| N7 `ids_fresh` | An allocated ID is never 0 and never one still in use. | Proved |

Assumed: the session bus delivers messages in order per sender. Tested, not proved: markup sanitising (fuzzed), image decoding limits, sound.

Acceptance tests:

- A conformance run against the freedesktop notification specification: `Notify`, `CloseNotification`, `GetCapabilities`, `GetServerInformation`, the `NotificationClosed` and `ActionInvoked` signals with correct reasons, `replaces_id`, expiry, urgency, and the hints Alder supports.
- Notifications from a sandboxed app through the notification portal arrive attributed to the right app.
- Send five; three are visible and the other two follow as those leave. Turn do not disturb on, send three; none appears and the notification centre holds eight.
- `kill -9` the presenter with two toasts on screen: both return.
- A body with hostile markup, a 50 MB image and ten thousand notifications in a second: the service stays within stated memory and stays responsive.

## Design and boundaries

| Part | Tier, layer | Holds |
| --- | --- | --- |
| `alder_kernel::notify` | kernel | `receive`, `expire`, `present`: the store, grouping, the three-toast window, do not disturb, expiry over a logical clock, ID allocation. |
| `alder-shell-model` | core, model | The notification types, markup sanitising (a small allowed subset becomes styled spans, everything else is text), the history journal's reader and writer, the presenter's view model. |
| `alder-system` | edge, adapter | The D-Bus server for `org.freedesktop.Notifications`, the clock, the journal file, sound. |
| `alder-notifyd` | edge, app | The service: owns the bus name, drives the kernel, publishes state on Alder's own interface. |
| `alder-notifications` | edge, app | The presenter: toast surfaces (GTK 4 on layer-shell) and the notification centre. Holds no state it cannot rebuild from the service. |

- **The service's own interface** to the presenter is snapshot plus events, exactly as the boundary to KWin is: on connect the presenter receives the whole state, then changes. That is what makes N6 a copy of the shelf's proof.
- **Identity.** A notification's app is the desktop-file ID from the `desktop-entry` hint, or from the portal for sandboxed apps; the free-text application name is display text only.
- **History** is kept for the session and journalled under the user's runtime directory so a service restart does not lose it. Whether it survives sign-out is an unresolved question.
- **Limits.** Body length, image size, notifications per app and total history are bounded, with the oldest history dropped first and never a toast.
- **Do not disturb for full-screen and screen sharing** is a later refinement of the same switch: turned on by a rule.

## Compatibility and reversibility

The D-Bus interface is the freedesktop standard, so every app works unchanged and Alder's service can be replaced by another without apps noticing. The service-to-presenter interface is private to Alder and versioned. The journal is a persisted shape with a schema version; an unreadable journal is discarded, not fatal.

## Alternatives

| Alternative | Verdict |
| --- | --- |
| Plasma's notification service | It is part of Plasma's shell, which Alder does not run. |
| An existing standalone notification daemon | Least work, and acceptable for Phase 0. None does the notification centre, the three-toast rule and do not disturb as designed, with a restartable presenter. |
| One process for service and presenter | Simpler. A crash in drawing code would then drop the bus name and the history. |
| History in a database on disk across sessions | Useful for some; a privacy and retention question. Deferred to the unresolved questions. |
| Unlimited toasts with scrolling | Rejected: the stack is the design. |

## Evidence and rollout

1. **M1:** the kernel functions with N1–N7 as property tests; the service with the conformance run; the presenter with toasts; a simple history list.
2. **M2:** the notification centre complete with grouping and calendar; the count on the clock; do not disturb; the proofs recorded; hostile-input tests; the portal path.
3. **1.0:** rules for do not disturb (full screen, sharing, schedule); per-app settings.

Tracked under the [shell epic, #19](https://github.com/alderlinux/alder/issues/19). Nothing here has been built.

## Unresolved questions

1. Does history survive sign-out and restart, and for how long?
2. Which markup subset and which hints are supported in the first version?
3. Where do calendar events in the notification centre come from: an online-accounts service Alder ships, or nothing until 1.0?
4. Are inline replies in scope for the MVP?

## Decision log

2026-12-09: Owner adopted a design with a notification panel behind the clock, a three-toast stack and Focus, and the split between a notification service and its presenter.

2026-12-10: Owner: notification grouping and expiry are among the decisions to be formally verified.

2026-12-10: After the independent review: the presenter is GTK 4 on gtk4-layer-shell; Alder's service owns `org.freedesktop.Notifications` and Plasma's is never started; design v3 redraws the toasts and the notification centre.

2026-12-10: This text drafted. Not yet accepted.

2026-12-10: First implementation (not an acceptance): the decisions are `alder_shell_model::notify` (core, not yet the kernel), property-tested for N1 to N4 and N7 and for the markup subset; N5 and N6 are not tested yet and nothing is proved. `alder-notifyd` is one process that owns the bus name and draws the toasts, with the seam in place for the split into service and presenter. Not built: the notification centre, the count beside the clock, the journal, raw image data hints, the portal path.
