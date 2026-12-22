//! The domain's digest (text) and the kernel's (bytes).

use alder_domain::ImageDigest;
use alder_update_kernel::Digest;

/// The kernel's form of a digest. `None` cannot happen for a parsed [`ImageDigest`], and is
/// returned instead of assuming it.
#[must_use]
pub fn to_kernel(digest: &ImageDigest) -> Option<Digest> {
    let hex = digest.as_str().strip_prefix("sha256:")?.as_bytes();
    let mut bytes = [0u8; 32];
    if hex.len() != 64 {
        return None;
    }
    for (byte, pair) in bytes.iter_mut().zip(hex.as_chunks::<2>().0) {
        let text = core::str::from_utf8(pair.as_slice()).ok()?;
        *byte = u8::from_str_radix(text, 16).ok()?;
    }
    Some(Digest(bytes))
}

/// The domain's form of a kernel digest.
#[must_use]
pub fn from_kernel(digest: Digest) -> Option<ImageDigest> {
    let mut text = String::from("sha256:");
    for byte in digest.0 {
        text.push_str(&format!("{byte:02x}"));
    }
    ImageDigest::parse(&text).ok()
}
