//! A picture of a window, shrunk for a card. Pure: no PipeWire, no Wayland.

/// The pixel layouts we ask the compositor for. All four bytes a pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    /// Bytes B, G, R, unused.
    Bgrx,
    /// Bytes B, G, R, A (premultiplied).
    Bgra,
    /// Bytes R, G, B, unused.
    Rgbx,
    /// Bytes R, G, B, A (premultiplied).
    Rgba,
}

/// One frame, tightly packed: `bytes.len() == width * height * 4`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub bytes: Vec<u8>,
}

const BYTES: usize = 4;

/// Keeps every `n`th pixel of every `n`th row, with the smallest `n` that makes the picture at
/// most `max_width` wide. `stride` is the source's bytes a row. `None` when the source is empty,
/// `max_width` is 0, or the source is shorter than its own size says.
pub fn decimate(
    src: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    format: PixelFormat,
    max_width: u32,
) -> Option<Frame> {
    if width == 0 || height == 0 || max_width == 0 {
        return None;
    }
    let step = width.div_ceil(max_width);
    let out_w = width.checked_div(step)?.max(1);
    let out_h = height.checked_div(step)?.max(1);
    let step = usize::try_from(step).ok()?;
    let mut bytes = Vec::with_capacity(
        usize::try_from(out_w)
            .ok()?
            .checked_mul(usize::try_from(out_h).ok()?)?
            .checked_mul(BYTES)?,
    );
    for oy in 0..usize::try_from(out_h).ok()? {
        let row = src.get(oy.checked_mul(step)?.checked_mul(stride)?..)?;
        for ox in 0..usize::try_from(out_w).ok()? {
            let at = ox.checked_mul(step)?.checked_mul(BYTES)?;
            bytes.extend_from_slice(row.get(at..at.checked_add(BYTES)?)?);
        }
    }
    Some(Frame {
        width: out_w,
        height: out_h,
        format,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn picture(w: usize, h: usize, stride: usize) -> Vec<u8> {
        let mut v = vec![0u8; stride * h];
        for y in 0..h {
            for x in 0..w {
                let at = y * stride + x * 4;
                v[at] = u8::try_from(x % 251).unwrap_or(0);
                v[at + 1] = u8::try_from(y % 251).unwrap_or(0);
                v[at + 2] = 7;
                v[at + 3] = 255;
            }
        }
        v
    }

    #[test]
    fn a_picture_that_fits_is_copied_without_its_row_padding() {
        let src = picture(3, 2, 16);
        let f = decimate(&src, 3, 2, 16, PixelFormat::Bgrx, 640).unwrap();
        assert_eq!((f.width, f.height, f.bytes.len()), (3, 2, 24));
        assert_eq!(f.bytes[4..8], src[4..8]);
        assert_eq!(f.bytes[12..16], src[16..20]);
    }

    #[test]
    fn nothing_to_show_is_none() {
        assert!(decimate(&[], 0, 4, 16, PixelFormat::Bgrx, 640).is_none());
        assert!(decimate(&[0; 64], 4, 4, 16, PixelFormat::Bgrx, 0).is_none());
        assert!(decimate(&[0; 8], 4, 4, 16, PixelFormat::Bgrx, 640).is_none());
    }

    proptest! {
        #[test]
        fn the_result_is_never_wider_than_asked(w in 1u32..400, h in 1u32..300, max in 1u32..200) {
            let stride = usize::try_from(w).unwrap_or(0) * 4 + 8;
            let src = picture(usize::try_from(w).unwrap_or(0), usize::try_from(h).unwrap_or(0), stride);
            let f = decimate(&src, w, h, stride, PixelFormat::Rgba, max).unwrap();
            prop_assert!(f.width <= max.max(1));
            prop_assert_eq!(f.bytes.len(), usize::try_from(f.width * f.height * 4).unwrap_or(0));
        }

        #[test]
        fn every_kept_pixel_is_the_source_pixel_it_names(w in 1u32..120, h in 1u32..90, max in 1u32..60) {
            let (uw, uh) = (usize::try_from(w).unwrap_or(0), usize::try_from(h).unwrap_or(0));
            let stride = uw * 4;
            let src = picture(uw, uh, stride);
            let f = decimate(&src, w, h, stride, PixelFormat::Bgra, max).unwrap();
            let step = usize::try_from(w.div_ceil(max)).unwrap_or(1);
            for oy in 0..usize::try_from(f.height).unwrap_or(0) {
                for ox in 0..usize::try_from(f.width).unwrap_or(0) {
                    let o = (oy * usize::try_from(f.width).unwrap_or(0) + ox) * 4;
                    let s = oy * step * stride + ox * step * 4;
                    prop_assert_eq!(&f.bytes[o..o + 4], &src[s..s + 4]);
                }
            }
        }

        #[test]
        fn a_short_source_is_refused_not_read_past(w in 1u32..50, h in 2u32..50, cut in 1usize..64) {
            let stride = usize::try_from(w).unwrap_or(0) * 4;
            let full = picture(usize::try_from(w).unwrap_or(0), usize::try_from(h).unwrap_or(0), stride);
            let cut = cut.min(full.len());
            let short = &full[..full.len() - cut];
            let r = decimate(short, w, h, stride, PixelFormat::Bgrx, 640);
            // The last row is missing a pixel or more: refused; never a panic.
            prop_assert!(r.is_none());
        }
    }
}
