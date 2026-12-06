//! `naplps-convert`'s verification by drawing (DEC-7716 item 15), as the
//! NAPLPS renderer's `naplps-render convert` verifies: the original is
//! drawn in PP3's view of the unit screen on a canvas of 1,382 by 1,080,
//! which shows the old visible unit screen at the converted picture's
//! scale, and the result in NeoTeletext's view on 1,920 by 1,080, the
//! raster doubled; the result's columns 269 to 1,650, where the old screen
//! lands (7/50 and 43/50 of 1,920 are 268.8 and 1,651.2), are compared with
//! the original's 1,382, pixel by pixel in colour. The report gives the
//! share of pixels that differ, the mean square error over the three
//! primaries (0 to 65,025), and the pixels of the side bands, columns 0 to
//! 263 and 1,656 to 1,919 (two dots beyond each edge of the old screen),
//! that are not the page's background (or the entry the bands were cropped
//! in): drawing the old screen never showed.

use std::fmt::Write as _;
use std::sync::Arc;

use naplps::{Canvas, Rgb, Terminal, UnitScreenView};

/// The converted picture's canvas: the raster doubled, 1,920 by 1,080.
const WIDE_WIDTH: u32 = 2 * naplps::limits::RASTER_WIDTH;
/// See [`WIDE_WIDTH`].
const WIDE_HEIGHT: u32 = 2 * naplps::limits::RASTER_HEIGHT;
/// The first column of the converted canvas compared: 7/50 of 1,920 is
/// 268.8, so 269 is the first column wholly inside the old screen.
const COMPARED_FIRST: u32 = 269;
/// The original's canvas width, and the columns compared: 18/25 of 1,920
/// is 1,382.4.
const ORIGINAL_WIDTH: u32 = 1382;
/// The last column of the left band. The old screen's edges land on dots
/// 134.4 and 825.6; a shape that reaches an edge rounds to the dot beside
/// it, and a one-dot line on it is a dot wide (the NAPLPS renderer's
/// measurement over its 226 samples, 6 December 2026). The bands are what
/// lies two dots beyond: dots 0 to 131 and 828 to 959, columns 0 to 263
/// and 1,656 to 1,919 at twice the raster's size.
const LEFT_BAND_END: u32 = 263;
/// The first column of the right band: see [`LEFT_BAND_END`].
const RIGHT_BAND_START: u32 = 1656;
/// Hundredths, of a per cent and of the mean square error, as whole
/// numbers.
const HUNDREDTHS: u64 = 100;
/// The share of pixels as hundredths of a per cent.
const PER_CENT_HUNDREDTHS: u64 = 100 * HUNDREDTHS;
/// The primaries a colour's square error is taken over.
const PRIMARIES: u64 = 3;

// The compared columns fit both canvases, and the bands lie outside them.
const _: () = assert!(COMPARED_FIRST + ORIGINAL_WIDTH <= RIGHT_BAND_START);
const _: () = assert!(LEFT_BAND_END < COMPARED_FIRST && RIGHT_BAND_START < WIDE_WIDTH);
// 25/32 of 1,920 by 1,080 (PP3's view) is 1,382.4 across.
const _: () = assert!(WIDE_HEIGHT == 1080 && WIDE_WIDTH * 18 / 25 == ORIGINAL_WIDTH);

/// A stream drawn on a canvas, with the colour map it ends with.
struct Drawing {
    canvas: Canvas,
    colours: Vec<Rgb>,
    background: Rgb,
}

impl Drawing {
    fn new(
        stream: &[u8],
        (width, height): (u32, u32),
        view: UnitScreenView,
        font: &Arc<naplps::StrokeFont>,
        sets: &[Arc<naplps::BitmapSet>],
        band_entry: Option<u8>,
    ) -> Result<Self, String> {
        let mut canvas = Canvas::new(width, height, view).map_err(|error| error.to_string())?;
        let mut terminal = Terminal::new(crate::picture::NAPLPS_PALETTE_BITS);
        terminal.set_font(Arc::clone(font));
        for (number, set) in (0_u8..).zip(sets) {
            terminal.set_teletext_set(number, Arc::clone(set)).map_err(|error| error.to_string())?;
        }
        terminal.feed(&mut canvas, stream);
        terminal.finish(&mut canvas);
        let colours = terminal.palette().colours().to_vec();
        let entry = band_entry.unwrap_or_else(|| terminal.screen_colour());
        let background = colours.get(usize::from(entry)).copied().unwrap_or([0, 0, 0]);
        Ok(Self { canvas, colours, background })
    }

    fn at(&self, x: u32, y: u32) -> Rgb {
        self.canvas.pixel(x, y).and_then(|entry| self.colours.get(usize::from(entry)).copied()).unwrap_or([0, 0, 0])
    }
}

/// The report's lines comparing `original`, drawn as PP3 showed it, with
/// `converted`, drawn as NeoTeletext shows it.
pub(super) fn verify(
    original: &[u8],
    converted: &[u8],
    font: &Arc<naplps::StrokeFont>,
    sets: &[Arc<naplps::BitmapSet>],
    band_entry: Option<u8>,
) -> Result<String, String> {
    let old = Drawing::new(original, (ORIGINAL_WIDTH, WIDE_HEIGHT), UnitScreenView::PP3, font, sets, None)?;
    let new = Drawing::new(converted, (WIDE_WIDTH, WIDE_HEIGHT), UnitScreenView::NEOTELETEXT, font, sets, band_entry)?;
    let mut differing: u64 = 0;
    let mut squares: u64 = 0;
    for y in 0..WIDE_HEIGHT {
        for x in 0..ORIGINAL_WIDTH {
            let (before, after) = (old.at(x, y), new.at(x.saturating_add(COMPARED_FIRST), y));
            if before != after {
                differing = differing.saturating_add(1);
            }
            for (a, b) in before.iter().zip(after) {
                let difference = u64::from(a.abs_diff(b));
                squares = squares.saturating_add(difference.saturating_mul(difference));
            }
        }
    }
    let mut band: u64 = 0;
    for y in 0..WIDE_HEIGHT {
        for x in (0..=LEFT_BAND_END).chain(RIGHT_BAND_START..WIDE_WIDTH) {
            if new.at(x, y) != new.background {
                band = band.saturating_add(1);
            }
        }
    }
    let compared = u64::from(ORIGINAL_WIDTH).saturating_mul(u64::from(WIDE_HEIGHT));
    let share = differing.saturating_mul(PER_CENT_HUNDREDTHS).checked_div(compared).unwrap_or(0);
    let error = squares.saturating_mul(HUNDREDTHS).checked_div(compared.saturating_mul(PRIMARIES)).unwrap_or(0);
    let mut lines = String::new();
    let (whole, part) = (share / HUNDREDTHS, share % HUNDREDTHS);
    let _ = writeln!(lines, "differing: {differing} of {compared} pixels, {whole}.{part:02} %");
    let _ = writeln!(lines, "mean square error: {}.{:02}", error / HUNDREDTHS, error % HUNDREDTHS);
    let _ = writeln!(lines, "band pixels not the background: {band}");
    Ok(lines)
}
