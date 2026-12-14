//! Scaling at the edge (REQ-RND-024): whole-number factors, with optional
//! 4:3 aspect correction, by nearest pixel. The core never scales.

use neoteletext_core::consts::{ASPECT_DENOMINATOR, ASPECT_NUMERATOR};

/// Errors from scaling.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScaleError {
    /// The target buffer is too small.
    BufferTooSmall,
    /// A factor of zero was given.
    ZeroFactor,
}

/// The output size for an input size, factors and aspect correction.
#[must_use]
pub fn scaled_size(width: usize, height: usize, x_factor: usize, y_factor: usize, aspect: bool) -> (usize, usize) {
    let out_width = width.saturating_mul(x_factor);
    let out_width = if aspect {
        // REQ-RND-004: on a 4:3 display a pixel is 16/13 times wider than
        // tall, so the width is stretched.
        out_width.saturating_mul(ASPECT_NUMERATOR) / ASPECT_DENOMINATOR
    } else {
        out_width
    };
    (out_width, height.saturating_mul(y_factor))
}

/// Scales an image of single-byte pixels (palette indices) by nearest
/// pixel. `out` is `out_width` by `out_height` as given by
/// [`scaled_size`], tightly packed.
///
/// # Errors
/// [`ScaleError::ZeroFactor`] for a factor of zero, and
/// [`ScaleError::BufferTooSmall`] when `input` or `out` is shorter than its
/// image.
pub fn scale_indices(
    input: &[u8],
    width: usize,
    height: usize,
    x_factor: usize,
    y_factor: usize,
    aspect: bool,
    out: &mut [u8],
) -> Result<(usize, usize), ScaleError> {
    if x_factor == 0 || y_factor == 0 {
        return Err(ScaleError::ZeroFactor);
    }
    let (out_width, out_height) = scaled_size(width, height, x_factor, y_factor, aspect);
    let needed = out_width.checked_mul(out_height).ok_or(ScaleError::BufferTooSmall)?;
    if out.len() < needed {
        return Err(ScaleError::BufferTooSmall);
    }
    let mut last_source_line = None;
    for oy in 0..out_height {
        // Map back to the source row; integer arithmetic only.
        let sy = oy.saturating_mul(height).checked_div(out_height).unwrap_or(0).min(height.saturating_sub(1));
        let start = oy.saturating_mul(out_width);
        let Some((done, rest)) = out.split_at_mut_checked(start) else { return Err(ScaleError::BufferTooSmall) };
        let Some(target) = rest.get_mut(..out_width) else { return Err(ScaleError::BufferTooSmall) };
        // A line from the same source row as the line above is a copy of
        // it: with a vertical factor above 1, most lines are. It is copied
        // pixel by pixel, which compiles to the same copy, because
        // `copy_from_slice` keeps a panic path for unequal lengths that
        // the compiler cannot rule out here, and the bare-metal builds
        // must have none (REQ-GEN-006, `cargo xtask size`).
        if last_source_line == Some(sy) {
            let above = done.get(start.saturating_sub(out_width)..).ok_or(ScaleError::BufferTooSmall)?;
            for (pixel, &copied) in target.iter_mut().zip(above) {
                *pixel = copied;
            }
            continue;
        }
        last_source_line = Some(sy);
        let source = input.get(sy.saturating_mul(width)..sy.saturating_add(1).saturating_mul(width)).unwrap_or(&[]);
        scale_line(source, width, target);
    }
    Ok((out_width, out_height))
}

/// One line of [`scale_indices`]: output pixel `ox` of `target` is source
/// pixel `ox * width / target.len()`, rounded down. The source pixel is
/// stepped along with the output pixel rather than found by a division for
/// each output pixel, which measured most of the cost of scaling
/// (DEC-8201).
fn scale_line(source: &[u8], width: usize, target: &mut [u8]) {
    let out_width = target.len();
    // `sx` is `numerator / out_width` throughout, kept as the quotient and
    // the next multiple of `out_width`, so no pixel divides; `sx` stays
    // below `width`, as the quotient does.
    let mut sx = 0usize;
    let mut numerator = 0usize;
    let mut next = out_width;
    for pixel in target.iter_mut() {
        while numerator >= next && sx.saturating_add(1) < width {
            sx = sx.saturating_add(1);
            next = next.saturating_add(out_width);
        }
        *pixel = source.get(sx).copied().unwrap_or(0);
        numerator = numerator.saturating_add(width);
    }
}

/// Scales an RGB888 image by whole numbers with a 2 by 2 box filter
/// applied after nearest scaling, the "smoothed" option of REQ-RND-024.
///
/// # Errors
/// [`ScaleError::ZeroFactor`] for a factor of zero, and
/// [`ScaleError::BufferTooSmall`] when `input` or `out` is shorter than its
/// image.
pub fn scale_rgb_smoothed(
    input: &[u8],
    width: usize,
    height: usize,
    x_factor: usize,
    y_factor: usize,
    aspect: bool,
    out: &mut [u8],
) -> Result<(usize, usize), ScaleError> {
    if x_factor == 0 || y_factor == 0 {
        return Err(ScaleError::ZeroFactor);
    }
    let (out_width, out_height) = scaled_size(width, height, x_factor, y_factor, aspect);
    let needed = out_width.saturating_mul(out_height).saturating_mul(3);
    if out.len() < needed {
        return Err(ScaleError::BufferTooSmall);
    }
    let sample = |x: usize, y: usize, channel: usize| -> u16 {
        let sx = x.saturating_mul(width).checked_div(out_width).unwrap_or(0).min(width.saturating_sub(1));
        let sy = y.saturating_mul(height).checked_div(out_height).unwrap_or(0).min(height.saturating_sub(1));
        let index = sy.saturating_mul(width).saturating_add(sx).saturating_mul(3).saturating_add(channel);
        u16::from(input.get(index).copied().unwrap_or(0))
    };
    for oy in 0..out_height {
        for ox in 0..out_width {
            for channel in 0..3 {
                let x1 = ox.saturating_add(1).min(out_width.saturating_sub(1));
                let y1 = oy.saturating_add(1).min(out_height.saturating_sub(1));
                let sum = sample(ox, oy, channel)
                    .saturating_add(sample(x1, oy, channel))
                    .saturating_add(sample(ox, y1, channel))
                    .saturating_add(sample(x1, y1, channel));
                let index = oy.saturating_mul(out_width).saturating_add(ox).saturating_mul(3).saturating_add(channel);
                if let Some(slot) = out.get_mut(index) {
                    *slot = (sum >> 2) as u8;
                }
            }
        }
    }
    Ok((out_width, out_height))
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "a test reports a failure by panicking, so it uses indexing into data it built to a known size, `unwrap` on results it expects to be good and arithmetic on small sizes it chose, where an overflow would also fail it"
)]
mod tests {
    use super::*;

    /// REQ-399: the smoothed option: a whole-number scale whose edge pixels
    /// blend their neighbours, and a flat image stays flat.
    #[test]
    fn smoothed_scaling_blends_at_edges() {
        const RGB: usize = 3;
        let input = [0_u8, 0, 0, 200, 100, 40];
        let mut out = [0_u8; 4 * 2 * RGB];
        assert_eq!(scale_rgb_smoothed(&input, 2, 1, 2, 2, false, &mut out).unwrap(), (4, 2));
        let pixel = |x: usize, y: usize| &out[(y * 4 + x) * RGB..(y * 4 + x + 1) * RGB];
        assert_eq!(pixel(0, 0), [0, 0, 0], "inside the first colour");
        assert_eq!(pixel(1, 0), [100, 50, 20], "the edge blends the two");
        assert_eq!(pixel(3, 1), [200, 100, 40], "inside the second colour");
        let flat = [90_u8; 2 * RGB];
        let mut out = [0_u8; 4 * 2 * RGB];
        scale_rgb_smoothed(&flat, 2, 1, 2, 2, false, &mut out).unwrap();
        assert_eq!(out, [90; 4 * 2 * RGB]);
        assert_eq!(scale_rgb_smoothed(&flat, 2, 1, 0, 2, false, &mut out), Err(ScaleError::ZeroFactor));
        assert_eq!(scale_rgb_smoothed(&flat, 2, 1, 4, 4, false, &mut out), Err(ScaleError::BufferTooSmall));
    }

    /// REQ-399: scaling by whole numbers, nearest pixel by default, and the
    /// aspect stretch on request.
    #[test]
    fn nearest_scaling_and_aspect() {
        let input = [1u8, 2, 3, 4];
        let mut out = [0u8; 16];
        assert_eq!(scale_indices(&input, 2, 2, 2, 2, false, &mut out).unwrap(), (4, 4));
        assert_eq!(&out[..8], &[1, 1, 2, 2, 1, 1, 2, 2]);
        // REQ-RND-004: the width is stretched by 16/13 for a 4:3 display.
        assert_eq!(scaled_size(480, 500, 1, 1, true), (590, 500));
        let mut stretched = [0u8; 4 * 2];
        assert_eq!(scale_indices(&input, 2, 2, 2, 1, true, &mut stretched).unwrap(), (4, 2));
        assert_eq!(&stretched[..4], &[1, 1, 2, 2], "columns map back to the source");
        assert_eq!(scale_indices(&input, 2, 2, 0, 1, false, &mut out), Err(ScaleError::ZeroFactor));
    }

    /// REQ-399: every pixel of a scaled image is the source pixel the
    /// nearest-pixel rule names, `(ox * width / out_width, oy * height /
    /// out_height)` rounded down, for every size, factor and aspect tried.
    #[test]
    fn scaled_pixels_are_the_nearest_source_pixels() {
        for (width, height) in [(1, 1), (2, 3), (7, 5), (13, 2), (40, 3), (480, 2)] {
            let input: std::vec::Vec<u8> =
                (0..width * height).map(|index| u8::try_from(index % 251).unwrap()).collect();
            for (x_factor, y_factor) in [(1, 1), (2, 2), (3, 1), (1, 3), (4, 2)] {
                for aspect in [false, true] {
                    let (out_width, out_height) = scaled_size(width, height, x_factor, y_factor, aspect);
                    let mut out = std::vec![0u8; out_width * out_height];
                    scale_indices(&input, width, height, x_factor, y_factor, aspect, &mut out).unwrap();
                    for oy in 0..out_height {
                        for ox in 0..out_width {
                            let source = input[(oy * height / out_height) * width + ox * width / out_width];
                            assert_eq!(
                                out[oy * out_width + ox],
                                source,
                                "{width}x{height} by {x_factor}x{y_factor}, aspect {aspect}, at ({ox}, {oy})"
                            );
                        }
                    }
                }
            }
        }
    }
}
