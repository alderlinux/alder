//! Colour arithmetic the bridges share: CSS text, mixing and WCAG contrast.

use alder_tokens::Rgba;

/// `rgba(r, g, b, a)` for GTK's CSS, from a token colour.
pub fn rgba(c: Rgba) -> String {
    format!(
        "rgba({}, {}, {}, {:.3})",
        c.r,
        c.g,
        c.b,
        f32::from(c.a) / 255.0
    )
}

/// A colour as the shortest CSS GTK reads exactly: `#rrggbb` when opaque, else `rgba()`.
pub fn css(c: Rgba) -> String {
    if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        rgba(c)
    }
}

const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

/// `over` painted on `under`: what the eye sees of a translucent colour on a surface. The result
/// is opaque.
pub fn composite(over: Rgba, under: Rgba) -> Rgba {
    let a = u32::from(over.a);
    let mix = |o: u8, u: u8| {
        let v = u32::from(o)
            .saturating_mul(a)
            .saturating_add(u32::from(u).saturating_mul(255u32.saturating_sub(a)));
        u8::try_from(v.saturating_add(127).checked_div(255).unwrap_or(0)).unwrap_or(255)
    };
    Rgba {
        r: mix(over.r, under.r),
        g: mix(over.g, under.g),
        b: mix(over.b, under.b),
        a: 255,
    }
}

/// `from` moved `permille` thousandths of the way to `to`. Alpha is `from`'s.
pub fn mix(from: Rgba, to: Rgba, permille: u16) -> Rgba {
    let p = u32::from(permille.min(1000));
    let q = 1000u32.saturating_sub(p);
    let ch = |a: u8, b: u8| {
        let v = u32::from(a)
            .saturating_mul(q)
            .saturating_add(u32::from(b).saturating_mul(p));
        u8::try_from(v.saturating_add(500).checked_div(1000).unwrap_or(0)).unwrap_or(255)
    };
    Rgba {
        r: ch(from.r, to.r),
        g: ch(from.g, to.g),
        b: ch(from.b, to.b),
        a: from.a,
    }
}

/// WCAG relative luminance of an opaque colour (alpha is ignored; composite first).
pub fn luminance(c: Rgba) -> f32 {
    let lin = |v: u8| {
        let s = f32::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// WCAG contrast ratio between two opaque colours, 1.0 to 21.0.
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Whichever of `options` has the most contrast against `bg`.
pub fn most_legible(bg: Rgba, options: &[Rgba]) -> Rgba {
    options.iter().copied().fold(WHITE, |best, c| {
        if contrast(c, bg) > contrast(best, bg) {
            c
        } else {
            best
        }
    })
}
