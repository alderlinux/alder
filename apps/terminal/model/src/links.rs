//! Untrusted web links (OSC 8 hyperlinks and plain `http`/`https` URLs) (#1010).
//!
//! Independent of file/path recognition and OSC 7 working directories: works on the host,
//! in any grove, over `ssh`, and with no shell integration. Only `http` and `https` targets
//! with a valid authority are accepted; all other schemes and malformed/spoofed inputs fail
//! closed. Browser handoff goes solely through `alder_apps::open`.

use alder_apps::open::{self, Launch, Offer, OpenLabel, Snapshot, Step, Target, Url};

#[cfg(test)]
mod tests;

/// Maximum accepted raw URI length, preventing unbounded work on adversarial terminal output.
const MAX_URI_BYTES: usize = 4096;
/// Maximum display length in hover/chooser previews; the scheme and host are never truncated.
const MAX_PREVIEW_CHARS: usize = 120;

/// How a link was discovered in the terminal grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkKind {
    /// Explicit OSC 8 terminal hyperlink (`ESC ] 8 ; params ; URI ST`).
    Osc8,
    /// Plain `http://` or `https://` URL printed in cell text.
    PlainUrl,
}

/// A validated web link ready for destination preview and browser handoff.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WebLink {
    url: Url,
    kind: LinkKind,
}

/// Unicode bidirectional control and isolate characters that can visually reorder a URL.
fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

fn is_valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|n| n >= 1)
}

fn is_valid_ipv6(inner: &str) -> bool {
    !inner.is_empty()
        && inner.contains(':')
        && !inner.contains(":::")
        && inner
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
}

fn is_valid_hostname(host: &str) -> bool {
    if host.is_empty()
        || host.len() > 253
        || host.starts_with(['.', '-'])
        || host.ends_with(['.', '-'])
        || host.contains("..")
    {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn is_valid_authority(authority: &str) -> bool {
    // Reject empty authority and embedded userinfo (`user@host`, a URL-spoofing vector).
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((addr, after)) = rest.split_once(']') else {
            return false;
        };
        if !is_valid_ipv6(addr) {
            return false;
        }
        return match after {
            "" => true,
            tail => tail.strip_prefix(':').is_some_and(is_valid_port),
        };
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if host.contains(':') {
        return false;
    }
    if let Some(p) = port
        && !is_valid_port(p)
    {
        return false;
    }
    is_valid_hostname(host)
}

fn parse_web_url(raw: &str, kind: LinkKind) -> Option<WebLink> {
    if raw.is_empty() || raw.len() > MAX_URI_BYTES {
        return None;
    }
    if raw
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || is_bidi_control(c))
    {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    let canonical_scheme = if scheme.eq_ignore_ascii_case("https") {
        "https"
    } else if scheme.eq_ignore_ascii_case("http") {
        "http"
    } else {
        return None;
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if !is_valid_authority(authority) {
        return None;
    }
    let normalized = format!("{canonical_scheme}://{rest}");
    let url = Url::parse(&normalized)?;
    Some(WebLink { url, kind })
}

/// Trim prose punctuation accidentally attached to a plain printed URL, preserving
/// balanced delimiters such as `https://en.wikipedia.org/wiki/Rust_(programming_language)`.
fn trim_plain_trailing(mut s: &str) -> &str {
    loop {
        let Some(last) = s.chars().next_back() else {
            return s;
        };
        let strip = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '>' | '…' => true,
            ')' => {
                s.bytes().filter(|&b| b == b')').count() > s.bytes().filter(|&b| b == b'(').count()
            }
            ']' => {
                s.bytes().filter(|&b| b == b']').count() > s.bytes().filter(|&b| b == b'[').count()
            }
            '}' => {
                s.bytes().filter(|&b| b == b'}').count() > s.bytes().filter(|&b| b == b'{').count()
            }
            _ => false,
        };
        if !strip {
            return s;
        }
        s = &s[..s.len() - last.len_utf8()];
    }
}

/// Validate an explicit OSC 8 hyperlink target strictly as given (no heuristic trimming).
/// Only `http` and `https` destinations are allowed; all other schemes fail closed.
pub fn recognise_osc8(uri: &str) -> Option<WebLink> {
    parse_web_url(uri, LinkKind::Osc8)
}

/// Validate a plain `http://` or `https://` URL matched from terminal output.
pub fn recognise_plain(raw: &str) -> Option<WebLink> {
    parse_web_url(trim_plain_trailing(raw), LinkKind::PlainUrl)
}

impl WebLink {
    /// The validated destination URL.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// The exact destination URI text.
    pub fn as_str(&self) -> &str {
        self.url.as_str()
    }

    /// Whether this link came from OSC 8 or a plain printed URL.
    pub fn kind(&self) -> LinkKind {
        self.kind
    }

    /// Destination URI for preview tooltips and the keyboard chooser.
    /// Always shows the full scheme and authority so a long path cannot obscure the real host.
    pub fn display_destination(&self) -> String {
        let full = self.as_str();
        if full.chars().count() <= MAX_PREVIEW_CHARS {
            return full.to_owned();
        }
        // Keep at least `scheme://authority` intact even if the hostname is unusually long.
        let origin_end = full
            .find("://")
            .and_then(|i| {
                let after = i + 3;
                full[after..]
                    .find(['/', '?', '#'])
                    .map(|rel| after + rel)
                    .or(Some(full.len()))
            })
            .unwrap_or(full.len());
        let origin_chars = full[..origin_end].chars().count();
        let limit = MAX_PREVIEW_CHARS.max(origin_chars.saturating_add(1));
        if full.chars().count() <= limit {
            return full.to_owned();
        }
        let mut out: String = full.chars().take(limit.saturating_sub(1)).collect();
        out.push('…');
        out
    }

    /// True when an OSC 8 link's visible cell text differs from its actual target destination.
    pub fn display_text_differs(&self, displayed: Option<&str>) -> bool {
        self.kind == LinkKind::Osc8
            && displayed
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .is_some_and(|t| t != self.as_str())
    }

    /// Accessible name for tooltips and keyboard-chooser entries: always speaks the actual target.
    pub fn accessible_label(&self) -> String {
        format!("Open {} in Browser", self.as_str())
    }

    /// Offer to open this URL in the host's web browser via `alder-apps`.
    /// Returns `None` when no host browser is available.
    pub fn offer(&self, apps: &Snapshot) -> Option<Offer> {
        open::offers(&Target::Url(self.url.clone()), apps, &[])
            .into_iter()
            .find(|o| o.label == OpenLabel::Browser)
    }

    /// Revalidate the exact previously shown offer against fresh catalogue evidence.
    /// Fails closed if the browser became unavailable or anything in the offer changed.
    pub fn confirm(&self, shown: &Offer, apps: &Snapshot) -> Option<Launch> {
        let current = self.offer(apps)?;
        if &current != shown {
            return None;
        }
        let steps = open::plan(&current, apps, &[]).ok()?;
        let [Step::Launch(launch)] = steps.as_slice() else {
            return None;
        };
        match launch {
            Launch::OpenUrl(url) if url == &self.url => Some(launch.clone()),
            _ => None,
        }
    }
}

/// Human action label for a browser offer (`"Open in Browser"`).
pub fn title(offer: &Offer) -> &'static str {
    offer.label.text()
}
