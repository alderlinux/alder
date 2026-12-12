use super::*;
use proptest::prelude::*;

#[test]
fn handles_carry_their_epoch() {
    let a = WindowId::new(Epoch::FIRST, 7);
    let b = WindowId::new(Epoch::FIRST.next(), 7);
    assert_ne!(a, b, "same number on another connection is another handle");
    assert!(a.valid_on(Epoch::FIRST));
    assert!(!a.valid_on(Epoch::FIRST.next()));
    assert_eq!(a.to_string(), "w7");
    assert_eq!(DesktopId::new(Epoch::FIRST, 2).to_string(), "d2");
    assert_eq!(OutputId::new(Epoch::FIRST, 3).to_string(), "o3");
}

#[test]
fn app_ids_normalise() {
    assert_eq!(
        AppId::new(" org.kde.konsole.desktop ").as_str(),
        "org.kde.konsole"
    );
    assert_eq!(AppId::new(""), AppId::unknown());
    assert_eq!(AppId::parse(".desktop"), None);
    assert!(AppId::parse("org.gnome.Nautilus").is_some());
}

#[test]
fn notification_id_is_never_zero() {
    assert!(NotificationId::new(0).is_none());
    assert_eq!(NotificationId::new(5).map(NotificationId::get), Some(5));
}

const HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn digests() {
    assert!(ImageDigest::parse(&format!("sha256:{HEX}")).is_ok());
    assert!(ImageDigest::parse(HEX).is_err());
    assert!(ImageDigest::parse("sha256:abc").is_err());
    assert!(ImageDigest::parse(&format!("sha256:{}", HEX.to_uppercase())).is_err());
    assert!(ImageDigest::parse(&format!("sha512:{HEX}")).is_err());
}

#[test]
fn image_refs() {
    let r = ImageRef::parse(&format!("ghcr.io/alderlinux/alder:43@sha256:{HEX}")).unwrap();
    assert_eq!(r.repository(), "ghcr.io/alderlinux/alder");
    assert_eq!(r.tag(), Some("43"));
    assert!(r.identity().is_some());
    let t = ImageRef::parse("localhost:5000/alder:dev").unwrap();
    assert_eq!(t.repository(), "localhost:5000/alder");
    assert_eq!(t.tag(), Some("dev"));
    assert!(t.identity().is_none(), "a tag is never an identity");
    assert!(ImageRef::parse("alder").unwrap().tag().is_none());
    for bad in [
        "",
        "Alder",
        "a//b",
        "a:",
        "a:-x",
        "a@sha256:00",
        "/a",
        "a b",
    ] {
        assert!(ImageRef::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn versions_order_numerically() {
    let v = |s| Version::parse(s).unwrap();
    assert!(v("43.10") > v("43.9"));
    assert!(v("43.20261211.0") > v("43.20261210.3"));
    assert!(Version::parse("").is_err());
    assert!(Version::parse("1..2").is_err());
    assert!(Version::parse("1.x").is_err());
    assert!(Version::parse("99999999999").is_err());
}

#[test]
fn scale_and_pixels() {
    assert!(Scale::from_120ths(0).is_none());
    assert!(Scale::from_integer(0).is_none());
    assert_eq!(Scale::from_integer(2).map(Scale::as_120ths), Some(240));
    let s125 = Scale::from_120ths(150).unwrap();
    assert_eq!(Logical(10).to_physical(s125), Some(Physical(13))); // 12.5 rounds away from zero
    assert_eq!(Logical(-10).to_physical(s125), Some(Physical(-13)));
    assert_eq!(
        Logical(i32::MAX).to_physical(Scale::from_integer(2).unwrap()),
        None
    );
    assert_eq!(Scale::ONE.to_string(), "1.000");
    assert_eq!(s125.to_string(), "1.250");
}

proptest! {
    #[test]
    fn digest_roundtrip(hex in "[0-9a-f]{64}") {
        let s = format!("sha256:{hex}");
        prop_assert_eq!(ImageDigest::parse(&s).unwrap().to_string(), s);
    }

    #[test]
    fn digest_rejects_wrong_length(hex in "[0-9a-f]{0,63}|[0-9a-f]{65,80}") {
        let s = format!("sha256:{hex}");
        prop_assert!(ImageDigest::parse(&s).is_err());
    }

    #[test]
    fn image_ref_roundtrip(
        host in "[a-z][a-z0-9]{0,8}(\\.[a-z]{2,4})?",
        path in "[a-z][a-z0-9-]{0,8}(/[a-z][a-z0-9_-]{0,8}){0,2}",
        tag in proptest::option::of("[a-zA-Z0-9][a-zA-Z0-9._-]{0,20}"),
        digest in proptest::option::of("[0-9a-f]{64}"),
    ) {
        let mut s = format!("{host}/{path}");
        if let Some(t) = &tag { s.push(':'); s.push_str(t); }
        if let Some(d) = &digest { s.push_str("@sha256:"); s.push_str(d); }
        let r = ImageRef::parse(&s).unwrap();
        prop_assert_eq!(r.to_string(), s);
        prop_assert_eq!(r.tag(), tag.as_deref());
    }

    #[test]
    fn parsers_never_panic(s in "\\PC{0,40}") {
        let _ = ImageRef::parse(&s);
        let _ = ImageDigest::parse(&s);
        let _ = Version::parse(&s);
    }

    #[test]
    fn version_roundtrip(parts in proptest::collection::vec(0u32..1_000_000, 1..5)) {
        let s = parts.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
        let v = Version::parse(&s).unwrap();
        prop_assert_eq!(v.to_string(), s);
        prop_assert_eq!(v.parts(), &parts[..]);
    }

    /// G1 for the shipped function: converting preserves order.
    #[test]
    fn to_physical_monotone(a in -100_000i32..100_000, b in -100_000i32..100_000, n in 1u32..1000) {
        let s = Scale::from_120ths(n).unwrap();
        let (pa, pb) = (Logical(a).to_physical(s).unwrap(), Logical(b).to_physical(s).unwrap());
        if a <= b { prop_assert!(pa <= pb); }
    }

    #[test]
    fn whole_scales_are_exact(a in -100_000i32..100_000, n in 1u32..8) {
        let s = Scale::from_integer(n).unwrap();
        let p = Logical(a).to_physical(s).unwrap();
        prop_assert_eq!(p, Physical(a * n as i32));
        prop_assert_eq!(p.to_logical(s), Some(Logical(a)));
    }
}
