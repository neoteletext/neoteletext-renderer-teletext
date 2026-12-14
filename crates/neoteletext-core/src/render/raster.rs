//! The cell raster of REQ-RND-016 (decision E.14): glyph lines, mosaics,
//! loaded fonts with the rounding of decision E.13, underline, double width
//! and height, and G3 characters.

use super::CellLine;
use super::colours::{background_index, foreground_index, resolved_colours};
use super::options::{ColourMode, RenderOptions};
use crate::config::CellMode;
use crate::consts::{CELL_DOTS, CELL_HEIGHT, CELL_HEIGHT_SMALL, CELL_WIDTH, MOSAIC_ROW_TENTHS};
use crate::glyphs::{CharClass, GlyphRows, GlyphSet, class};
use crate::level1::{Cell, CellAttributes, Glyph, Grid, Size, Width};

/// The rounding rule of decision E.13 on half-dot rows.
const fn round(a: u16, b: u16) -> u16 {
    a | ((a >> 1) & b & !(b >> 1)) | ((a << 1) & b & !(b << 1))
}

/// Twelve half-dots.
pub(super) const CELL_MASK: u16 = (1 << CELL_WIDTH) - 1;
/// Shift of the leftmost half-dot in a cell mask.
pub(super) const CELL_LAST_HALF_DOT: usize = CELL_WIDTH - 1;
/// The six half-dots of each half of a cell (REQ-RND-034).
const HALF_MASK: u16 = (1 << CELL_DOTS) - 1;

/// Half-dot columns of the left and right mosaic blocks.
const MOSAIC_LEFT: u16 = 0b1111_1100_0000;
const MOSAIC_RIGHT: u16 = 0b0000_0011_1111;
/// Separated mosaics lose the leftmost half-dot pair of each block
/// (decision E.14: half-dot columns 0, 1, 6 and 7).
pub(super) const SEPARATED_COLUMNS: u16 = 0b1100_0011_0000;

/// The line after the last of each mosaic block row in a cell of
/// `height` lines, with block rows 3/10, 4/10 and 3/10 of the cell
/// (decision E.14). Evaluated at compile time for the two cell heights, so
/// that drawing a mosaic divides nothing: the Cortex-M0 has no divide
/// instruction (REQ-GEN-016).
const fn block_bottoms(height: usize) -> [usize; MOSAIC_ROW_TENTHS.len()] {
    let [first, second, third] = MOSAIC_ROW_TENTHS;
    let first = block_lines(first, height);
    let second = first.saturating_add(block_lines(second, height));
    [first, second, second.saturating_add(block_lines(third, height))]
}

/// The lines of a block row `tenths` of a cell of `height` lines high.
const fn block_lines(tenths: usize, height: usize) -> usize {
    match tenths.saturating_mul(height).checked_div(TENTHS) {
        Some(lines) => lines,
        None => 0,
    }
}

/// `MOSAIC_ROW_TENTHS` counts in tenths of a cell.
const TENTHS: usize = 10;

/// The block rows' bottoms in a cell of the SAA5050's height and of the
/// SAA5246A's (`RenderOptions::row_height`).
const BOTTOMS: [usize; MOSAIC_ROW_TENTHS.len()] = block_bottoms(CELL_HEIGHT);
const BOTTOMS_SMALL: [usize; MOSAIC_ROW_TENTHS.len()] = block_bottoms(CELL_HEIGHT_SMALL);

/// The mosaic block row (0 to 2) of line `line` in a cell of `height`
/// lines (`CELL_HEIGHT` or `CELL_HEIGHT_SMALL`), and whether the line is the
/// block's last (blank when separated).
pub(super) fn mosaic_block(line: usize, height: usize) -> (usize, bool) {
    let (bottoms, last_lines) = if height >= CELL_HEIGHT { (&BOTTOMS, 2) } else { (&BOTTOMS_SMALL, 1) };
    for (block, &bottom) in bottoms.iter().enumerate() {
        if line < bottom {
            return (block, line >= bottom.saturating_sub(last_lines));
        }
    }
    (2, true)
}

/// One line of a mosaic in a cell of `height` lines.
pub(super) fn mosaic_line(pattern: u8, separated: bool, line: usize, height: usize) -> u16 {
    let (block, last) = mosaic_block(line, height);
    let left = (pattern >> block.wrapping_mul(2)) & 1 == 1;
    let right = (pattern >> block.wrapping_mul(2).wrapping_add(1)) & 1 == 1;
    let mut mask = 0u16;
    if left {
        mask |= MOSAIC_LEFT;
    }
    if right {
        mask |= MOSAIC_RIGHT;
    }
    if separated {
        if last {
            return 0;
        }
        mask &= !SEPARATED_COLUMNS;
    }
    mask
}

/// Line `source` of a 12 by 20 glyph: line for line in the 12-by-20 cell,
/// and the upper line of each pair in the 12-by-10 cell (decision E.77).
fn tall_line(rows: &GlyphRows, source: usize, mode: CellMode) -> u16 {
    let line = match mode {
        CellMode::Saa5050 => source,
        CellMode::Saa5246a => source.saturating_mul(2),
    };
    rows.get(line).copied().unwrap_or(0) & CELL_MASK
}

/// A loaded font's character line (REQ-FNT-008): a 12 by 10 glyph drawn
/// as given, each line twice in the 12-by-20 cell, or a 12 by 20 glyph line
/// for line (decision E.77), and rounded with the rule of decision E.13
/// when the font is a doubled dot matrix (issue #209); a character no loaded
/// font has is drawn from the compiled font. Cold and out of line, so that
/// the common case, no loaded font, costs the renderer one test
/// (REQ-TST-050).
#[cold]
#[inline(never)]
fn font_or_text_line(cell: &Cell, glyphs: &GlyphSet<'_>, source: usize, options: RenderOptions) -> u16 {
    let Glyph::Char(character) = cell.glyph else { return 0 };
    let Some(loaded) = glyphs.loaded(character) else {
        return tall_line(&glyphs.glyph(character), source, options.mode);
    };
    match (options.mode, loaded.tall) {
        // A 12 by 10 glyph doubles its lines in the 12-by-20 cell, rounded
        // when it is a doubled dot matrix (issue #209).
        (CellMode::Saa5050, false) => font_line_20(&loaded.rows, source, options.rounding && loaded.dot_matrix),
        // A 12 by 10 glyph in the 12-by-10 cell is its own line.
        (CellMode::Saa5246a, false) => loaded.rows.get(source).copied().unwrap_or(0) & CELL_MASK,
        (_, true) => tall_line(&loaded.rows, source, options.mode),
    }
}

/// Line `line` (0 to 19) of a 12 by 10 loaded glyph, whose lines are the
/// first ten of `rows`, in the 12-by-20 cell: each of its ten lines twice,
/// and with `rounding` the rule of decision E.13, never across the cell's
/// edge.
#[must_use]
pub(crate) fn font_line_20(rows: &[u16], line: usize, rounding: bool) -> u16 {
    let cell_line = line / 2;
    let row = |index: Option<usize>| index.and_then(|index| rows.get(index)).copied().unwrap_or(0) & CELL_MASK;
    let a = row(Some(cell_line));
    if !rounding {
        return a;
    }
    let neighbour = if line.is_multiple_of(2) { cell_line.checked_sub(1) } else { Some(cell_line.saturating_add(1)) };
    round(a, row(neighbour)) & CELL_MASK
}

/// The underline (REQ-RND-035) of a G0 or G2 character's line, after
/// rounding. Kept out of line: Level 1 cells never have it, and the Level 1
/// path is every port's hot path.
#[inline(never)]
fn styled_line(mask: u16, cell: &Cell, source: usize, height: usize, underline: bool) -> u16 {
    let mut mask = mask;
    if underline && cell.attributes.underline() && source == height.saturating_sub(1) {
        // Underline: the last dot line, across the whole cell (decision
        // E.47).
        mask = CELL_MASK;
    }
    mask & CELL_MASK
}

/// Doubles six half-dots into twelve (REQ-RND-034).
fn double_half(six: u16) -> u16 {
    (0..CELL_DOTS).fold(0u16, |acc, dot| if (six >> dot) & 1 == 1 { acc | (0b11 << dot.wrapping_mul(2)) } else { acc })
}

/// Double width (REQ-RND-034): the left or right six half-dots of the
/// normal-width line, each drawn twice, since a double-width character is
/// stretched to occupy the next character space (EN 300 706 Table 26, code
/// 0/E; Table 29, column mode 01100 bit D6). Kept out of line, like
/// [`styled_line`].
#[inline(never)]
fn widen_mask(mask: u16, width: Width) -> u16 {
    match width {
        Width::Normal => mask,
        Width::LeftHalf => double_half(mask >> CELL_DOTS),
        Width::RightHalf => double_half(mask & HALF_MASK),
    }
}

/// The line of the normal-height character that output line `line` of a
/// cell shows: the vertical part of the size (REQ-RND-011). Double height
/// stretches a character into the row below, its origin the upper cell
/// (EN 300 706 Table 26, code 0/D), so each half draws each source line of
/// its half twice.
const fn source_line(size: Size, line: usize, height: usize) -> usize {
    match size {
        Size::Normal => line,
        Size::DoubleTop => line / 2,
        Size::DoubleBottom => (height / 2).saturating_add(line / 2),
    }
}

/// A G3 character's line (REQ-RND-037): no underline. Kept out of line, like [`styled_line`].
#[inline(never)]
fn g3_line(glyphs: &GlyphSet, code: u8, source: usize, mode: CellMode) -> u16 {
    let glyph = glyphs.g3(code);
    let line = match mode {
        CellMode::Saa5050 => glyph.large.get(source),
        CellMode::Saa5246a => glyph.small.get(source),
    };
    line.copied().unwrap_or(0) & CELL_MASK
}

/// The cell raster (REQ-RND-016): line `line` of the cell at text row `row`
/// and column `column`, where `line` is 0 to 19 in the 12-by-20 mode and 0
/// to 9 in the 12-by-10 mode; a line past the cell's last draws only its
/// gaps. `row` (below [`ROWS`](crate::consts::ROWS)) and `column` (below [`COLUMNS`](crate::consts::COLUMNS)) are the
/// cell's place in `grid`, read only to keep row 0, columns 0 to 7, the
/// receiver's and to apply row colours; a place outside the grid is drawn
/// as an ordinary cell. Size, glyphs, mosaics, G3, underline and, in
/// the resolved mode, invert, flash, conceal and the display planes are
/// all applied here.
///
/// It is not forced inline: the row renderer's 8-bit path, the hot one,
/// draws from `CellPlan` directly (DEC-8201), and with this inlined too
/// into every line loop that still calls it, the plan's code was copied
/// into each and the Level 1.5 build on `thumbv6m-none-eabi` grew past its
/// 64 kilobyte flash budget (REQ-2850; 65,903 bytes at 3f7fe4d7).
#[must_use]
#[inline]
pub fn cell_line(
    cell: &Cell,
    grid: &Grid,
    row: usize,
    column: usize,
    line: usize,
    glyphs: &GlyphSet,
    options: RenderOptions,
) -> CellLine {
    CellPlan::new(cell, grid, row, column, glyphs, options).line(line, glyphs, options)
}

/// Where a cell's dots come from, the same on every line of the cell.
#[derive(Clone, Copy)]
enum Shape {
    /// A space: no dots.
    Space,
    /// A block mosaic.
    Mosaic { pattern: u8, separated: bool },
    /// A G0 or G2 character drawn from the compiled font: its glyph, found
    /// once for the cell.
    Compiled(GlyphRows),
    /// A G0 or G2 character a loaded font may draw (REQ-FNT-008).
    Loaded,
    /// A G3 character (REQ-RND-037).
    G3(u8),
}

/// The part of [`cell_line`] that is the same on every line of a cell: its
/// colours and the glyph its dots come from. The row renderer works it out
/// once for each cell of a row and draws the cell's lines from it, where
/// working it out for each line looked the character up in the font twenty
/// times and measured most of the cost of a screen of text (DEC-8201).
/// [`cell_line`] is this and one line of it, so both ways draw the same dots.
#[derive(Clone, Copy)]
pub(super) struct CellPlan<'cell> {
    cell: &'cell Cell,
    shape: Shape,
    /// Level 1 cells have no Level 2.5 attributes: one test skips them all.
    plain: bool,
    foreground: u8,
    background: u8,
}

impl<'cell> CellPlan<'cell> {
    /// The plan of the cell at text row `row` and column `column` of `grid`, as
    /// [`cell_line`] takes them.
    #[allow(
        clippy::inline_always,
        reason = "inlined into the 8-bit row renderer's loop: left to the compiler, a whole screen measured 2.3 times slower (render_cost, 103 against 236 microseconds)"
    )]
    #[inline(always)]
    pub(super) fn new(
        cell: &'cell Cell,
        grid: &Grid,
        row: usize,
        column: usize,
        glyphs: &GlyphSet,
        options: RenderOptions,
    ) -> Self {
        let shape = match cell.glyph {
            Glyph::Space => Shape::Space,
            Glyph::Mosaic { pattern, separated } => Shape::Mosaic { pattern, separated },
            Glyph::Char(character) => match class(character) {
                // REQ-FNT-005, DEC-596: row 0 is the receiver's, always in
                // the compiled font, so that no loaded font can redraw what the
                // status area says (REQ-SEC-005).
                CharClass::Text if glyphs.has_fonts() && row != 0 => Shape::Loaded,
                CharClass::Text => Shape::Compiled(glyphs.glyph(character)),
                CharClass::G3(code) => Shape::G3(code),
            },
        };
        let (foreground, background) = match options.colour {
            ColourMode::Palette => (foreground_index(cell, grid, options.reveal), background_index(cell, grid)),
            ColourMode::Resolved(flash) => resolved_colours(cell, grid, row, column, flash, options.reveal),
        };
        Self { cell, shape, plain: cell.attributes == CellAttributes::DEFAULT, foreground, background }
    }

    /// Line `line` of the cell, as [`cell_line`] gives it; `glyphs` and
    /// `options` are those the plan was made with.
    #[allow(
        clippy::inline_always,
        reason = "inlined into the 8-bit row renderer's loop: left to the compiler, a whole screen measured 2.3 times slower (render_cost, 103 against 236 microseconds)"
    )]
    #[inline(always)]
    pub(super) fn line(&self, line: usize, glyphs: &GlyphSet, options: RenderOptions) -> CellLine {
        let cell = self.cell;
        let height = options.row_height();
        let source = source_line(cell.size, line, height);
        let mut mask = match self.shape {
            Shape::Space => 0,
            Shape::Mosaic { pattern, separated } => mosaic_line(pattern, separated, source, height),
            Shape::Compiled(rows) => {
                let mask = tall_line(&rows, source, options.mode);
                if self.plain { mask } else { styled_line(mask, cell, source, height, options.underline) }
            }
            Shape::Loaded => {
                let mask = font_or_text_line(cell, glyphs, source, options);
                if self.plain { mask } else { styled_line(mask, cell, source, height, options.underline) }
            }
            Shape::G3(code) => g3_line(glyphs, code, source, options.mode),
        };
        if !self.plain {
            mask = widen_mask(mask, cell.attributes.width());
        }
        CellLine { mask, foreground: self.foreground, background: self.background }
    }
}

#[cfg(test)]
mod tests;
