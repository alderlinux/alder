//! Named states for screenshots and tests: `--fixture <name>` with the app's `fixture` feature.

use crate::{AppKey, State, Status, Why};

/// The state a fixture names.
pub fn named(name: &str) -> Option<State> {
    let apps = |t, v, c| {
        vec![
            (AppKey::Terminal, t),
            (AppKey::VsCode, v),
            (AppKey::Chrome, c),
        ]
    };
    let base = State::default();
    Some(match name {
        "installing" => State {
            apps: apps(
                Status::Ready,
                Status::Ready,
                Status::Installing {
                    done: 148_000_000,
                    total: 231_000_000,
                },
            ),
            ..base
        },
        "ready" => State {
            apps: apps(Status::Ready, Status::Ready, Status::Ready),
            ..base
        },
        "offline" => State {
            apps: apps(
                Status::Ready,
                Status::Waiting(Why::NoNetwork),
                Status::Waiting(Why::NoNetwork),
            ),
            ..base
        },
        _ => return None,
    })
}
