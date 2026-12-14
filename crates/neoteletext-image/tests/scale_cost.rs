//! The cost of scaling a rendered page at the edge (REQ-RND-024, REQ-TST-050):
//! a whole 480 by 500 screen, scaled as `neottx` scales
//! each frame it shows, at the factors and aspect a viewer uses. A
//! checksum of every scaled image is printed, so that a change meant to be
//! faster can be shown to change no pixel. Run with
//! `cargo test -p neoteletext-image --release --test scale_cost -- --ignored --nocapture`.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good and arithmetic on small sizes it chose"
)]

use neoteletext_core::config::Config;
use neoteletext_core::consts::{COLOURS, COLUMNS, PAGE_WIDTH, ROWS};
use neoteletext_core::glyphs::GlyphSet;
use neoteletext_core::level1::{Glyph, Grid};
use neoteletext_core::render::{ALL_ROWS, IndexBuffer, IndexFormat, RenderOptions, render_screen};
use neoteletext_image::scale::{scale_indices, scaled_size};
use std::time::Instant as Clock;

/// Timed runs of each scale; the median is reported.
const RUNS: usize = 15;
/// Images scaled in each run.
const IMAGES: u32 = 20;
/// The patterns of a mosaic's six blocks.
const MOSAIC_PATTERNS: usize = 1 << 6;
/// A step through the colours for the backgrounds, coprime to their count,
/// so that a cell's background differs from its foreground's sequence.
const BACKGROUND_STEP: usize = 3;

/// A screen of mosaics in every pattern and colour on rows 1 to 24, drawn
/// by the row renderer: the scaler's cost does not depend on what it shows.
fn screen() -> (Vec<u8>, usize) {
    let config = Config::default();
    let mut grid = Grid::EMPTY;
    for (row, cells) in grid.cells.iter_mut().enumerate().skip(1) {
        for (column, cell) in cells.iter_mut().enumerate() {
            cell.foreground = u8::try_from((row + column) % COLOURS).unwrap();
            cell.background = u8::try_from((row * BACKGROUND_STEP + column) % COLOURS).unwrap();
            cell.glyph = Glyph::Mosaic {
                pattern: u8::try_from((row * COLUMNS + column) % MOSAIC_PATTERNS).unwrap(),
                separated: column % 2 == 0,
            };
        }
    }
    let options = RenderOptions::from_config(&config, false);
    let height = ROWS * options.row_height();
    let mut pixels = vec![0u8; PAGE_WIDTH * height];
    let mut buffer = IndexBuffer { format: IndexFormat::Bits8, data: &mut pixels, stride: PAGE_WIDTH };
    render_screen(&grid, ALL_ROWS, &GlyphSet::noto_teletext(), options, &mut buffer).unwrap();
    (pixels, height)
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3))
}

#[test]
#[ignore = "measurement; run in release mode"]
fn scaling_a_screen() {
    let (pixels, height) = screen();
    for (x, y, aspect) in [(1, 1, true), (2, 2, false), (2, 2, true), (3, 3, true)] {
        let (width, out_height) = scaled_size(PAGE_WIDTH, height, x, y, aspect);
        let mut out = vec![0u8; width * out_height];
        let mut times = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            let start = Clock::now();
            for _ in 0..IMAGES {
                scale_indices(std::hint::black_box(&pixels), PAGE_WIDTH, height, x, y, aspect, &mut out).unwrap();
            }
            times.push(start.elapsed().as_secs_f64() * 1e6 / f64::from(IMAGES));
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{x} by {y}, aspect {aspect}: {width} by {out_height}, median {:.1} µs an image; checksum {:016x}",
            times[RUNS / 2],
            fnv(&out)
        );
    }
}
