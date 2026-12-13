//! Where a hover card's picture comes from: a live stream, or the 1 s still (#245).
//!
//! Core tier, sans-IO. Each card starts as [`Source::Starting`] with its stream asked for. The
//! stream's first frame makes it [`Source::Live`]; a stream that fails, closes, or says nothing
//! within [`START_WITHIN`] makes it [`Source::Still`], and a card that fell back stays on the still
//! until its cards are shown again (no flapping between the two). A live card never falls back
//! for being quiet: the compositor sends a frame when the window changes, so a window that does not
//! change sends none.
//!
//! The caller takes a still for every card that is not [`Source::Live`] (a starting card shows the
//! still until its first frame, so it is never blank).

use crate::notify::Millis;

/// How long a stream may take to deliver its first frame before the card gives up on it.
pub const START_WITHIN: Millis = Millis(3000);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The stream was asked for at `since`; no frame yet.
    Starting {
        since: Millis,
    },
    Live,
    Still,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A frame arrived.
    Frame,
    /// The compositor refused the stream, or the stream broke.
    Failed,
    /// The stream ended (the window closed, or the compositor stopped it).
    Closed,
    /// The caller's clock, at `now`.
    Tick(Millis),
}

/// The next source. Total: every state meets every event.
pub fn step(source: Source, event: Event) -> Source {
    match (source, event) {
        (Source::Still, _) => Source::Still,
        (_, Event::Failed | Event::Closed) => Source::Still,
        (_, Event::Frame) => Source::Live,
        (Source::Live, Event::Tick(_)) => Source::Live,
        (Source::Starting { since }, Event::Tick(now)) => {
            if now.0.saturating_sub(since.0) >= START_WITHIN.0 {
                Source::Still
            } else {
                Source::Starting { since }
            }
        }
    }
}

/// Whether the card needs a still now.
pub fn wants_still(source: Source) -> bool {
    !matches!(source, Source::Live)
}

/// When the caller must send [`Event::Tick`] next, if a tick can change anything.
pub fn deadline(source: Source) -> Option<Millis> {
    match source {
        Source::Starting { since } => Some(Millis(since.0.saturating_add(START_WITHIN.0))),
        Source::Live | Source::Still => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn source() -> impl Strategy<Value = Source> {
        prop_oneof![
            any::<u64>().prop_map(|n| Source::Starting { since: Millis(n) }),
            Just(Source::Live),
            Just(Source::Still),
        ]
    }

    fn event() -> impl Strategy<Value = Event> {
        prop_oneof![
            Just(Event::Frame),
            Just(Event::Failed),
            Just(Event::Closed),
            any::<u64>().prop_map(|n| Event::Tick(Millis(n))),
        ]
    }

    proptest! {
        #[test]
        fn a_card_that_fell_back_stays_on_the_still(e in event()) {
            prop_assert_eq!(step(Source::Still, e), Source::Still);
        }

        #[test]
        fn a_failed_or_closed_stream_is_never_live(s in source()) {
            prop_assert_eq!(step(s, Event::Failed), Source::Still);
            prop_assert_eq!(step(s, Event::Closed), Source::Still);
        }

        #[test]
        fn a_frame_makes_a_card_live_unless_it_already_fell_back(s in source()) {
            let next = step(s, Event::Frame);
            prop_assert_eq!(next, if s == Source::Still { Source::Still } else { Source::Live });
        }

        #[test]
        fn a_quiet_live_card_stays_live(now in any::<u64>()) {
            prop_assert_eq!(step(Source::Live, Event::Tick(Millis(now))), Source::Live);
        }

        #[test]
        fn a_starting_card_gives_up_exactly_at_its_deadline(since in 0u64..u64::MAX / 2, wait in 0u64..10_000) {
            let s = Source::Starting { since: Millis(since) };
            let now = Millis(since + wait);
            let next = step(s, Event::Tick(now));
            if wait >= START_WITHIN.0 {
                prop_assert_eq!(next, Source::Still);
            } else {
                prop_assert_eq!(next, s);
            }
            if let Some(d) = deadline(s) {
                prop_assert_eq!(step(s, Event::Tick(d)), Source::Still);
            }
        }

        #[test]
        fn only_a_live_card_goes_without_a_still(s in source()) {
            prop_assert_eq!(wants_still(s), s != Source::Live);
        }

        #[test]
        fn the_clock_going_backwards_changes_nothing(since in any::<u64>(), back in 1u64..1000) {
            let s = Source::Starting { since: Millis(since) };
            prop_assert_eq!(step(s, Event::Tick(Millis(since.saturating_sub(back)))), s);
        }
    }
}
