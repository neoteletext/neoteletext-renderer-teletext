//! The row renderer of REQ-RND-017: the writing of cells, lines, rows and
//! the screen into the caller's buffer. Every row is [`PAGE_WIDTH`] pixels
//! wide (REQ-1644).

use super::colours::palette_row_allowed;
use super::options::{ColourMode, RenderOptions};
use super::raster::{CELL_LAST_HALF_DOT, CellPlan, cell_line};
use super::{CellLine, Field, IndexBuffer, IndexFormat, RenderError};
use crate::consts::{CELL_WIDTH, INDEX_4BIT_MAX, PAGE_WIDTH, ROWS};
use crate::glyphs::GlyphSet;
use crate::level1::{Grid, Zoom};

/// Writes one cell line as twelve 8-bit indices.
#[allow(
    clippy::inline_always,
    reason = "called for every cell of every line, as `cell_line` is, and inlined for the same measured gain (REQ-TST-050, `tests/performance.rs`)"
)]
#[inline(always)]
fn fill_cell(target: &mut [u8; CELL_WIDTH], raster: CellLine) {
    for (dot, pixel) in target.iter_mut().enumerate() {
        let on = (raster.mask >> CELL_LAST_HALF_DOT.wrapping_sub(dot)) & 1 == 1;
        *pixel = if on { raster.foreground } else { raster.background };
    }
}

/// Writes one cell line at cell slot `slot` of a pixel row.
pub(super) fn write_cell(
    out: &mut [u8],
    slot: usize,
    raster: CellLine,
    format: IndexFormat,
) -> Result<(), RenderError> {
    match format {
        IndexFormat::Bits8 => {
            let start = slot.saturating_mul(CELL_WIDTH);
            let target = out.get_mut(start..start.saturating_add(CELL_WIDTH)).ok_or(RenderError::BufferTooSmall)?;
            let target = <&mut [u8; CELL_WIDTH]>::try_from(target).map_err(|_| RenderError::BufferTooSmall)?;
            fill_cell(target, raster);
        }
        IndexFormat::Bits4 => {
            // Masking would draw another colour: a flashing and a concealed
            // cell would both come out as index 12 (DEC-2129).
            if raster.foreground.max(raster.background) > INDEX_4BIT_MAX {
                return Err(RenderError::IndexTooWide);
            }
            let bytes = CELL_WIDTH / 2;
            let start = slot.saturating_mul(bytes);
            let target = out.get_mut(start..start.saturating_add(bytes)).ok_or(RenderError::BufferTooSmall)?;
            for (pair, byte) in target.iter_mut().enumerate() {
                let left = raster.index(pair.wrapping_mul(2));
                let right = raster.index(pair.wrapping_mul(2).wrapping_add(1));
                *byte = (left << 4) | right;
            }
        }
    }
    Ok(())
}

/// Writes one pixel row of a text row into `out`: 40 cells, the 40
/// character spaces of a row (EN 300 706 clause 12.1, Table 25), each of 12
/// half-dots, the SAA5050's 6-dot cell drawn at twice its width (decisions
/// E.13 and E.14), so [`PAGE_WIDTH`] pixels (REQ-1644).
fn write_line(
    grid: &Grid,
    row: usize,
    line: usize,
    glyphs: &GlyphSet,
    options: RenderOptions,
    format: IndexFormat,
    out: &mut [u8],
) -> Result<(), RenderError> {
    let needed = match format {
        IndexFormat::Bits8 => PAGE_WIDTH,
        IndexFormat::Bits4 => PAGE_WIDTH / 2,
    };
    let out = out.get_mut(..needed).ok_or(RenderError::BufferTooSmall)?;
    if row >= ROWS {
        return Err(RenderError::OutOfRange);
    }
    let cells = grid.cells.get(row).ok_or(RenderError::OutOfRange)?;
    if format == IndexFormat::Bits8 {
        // The hot path of every port: whole cells of the buffer, with no
        // per-pixel bounds checks.
        for (column, (cell, target)) in cells.iter().zip(out.as_chunks_mut::<CELL_WIDTH>().0).enumerate() {
            fill_cell(target, cell_line(cell, grid, row, column, line, glyphs, options));
        }
    } else {
        for (column, cell) in cells.iter().enumerate() {
            let raster = cell_line(cell, grid, row, column, line, glyphs, options);
            write_cell(out, column, raster, format)?;
        }
    }
    Ok(())
}

/// Refuses the palette mode for a row that needs the resolved mode.
pub(super) fn check_mode(grid: &Grid, row: usize, options: RenderOptions) -> Result<(), RenderError> {
    if options.colour == ColourMode::Palette && !palette_row_allowed(grid, row) {
        return Err(RenderError::NeedsResolvedMode);
    }
    Ok(())
}

/// Renders text row `row`, 0 to [`ROWS`] − 1, into `buffer` at the
/// buffer's row stride (REQ-RND-017). In the 12-by-20 mode this draws 20 lines for
/// [`Field::Both`] and 10 for one field: the even lines are the first field
/// and the odd ones the second, as an interlaced SAA5050 display draws them,
/// so the line number alone carries the field (DEC-553, DEC-2458). Each line is [`PAGE_WIDTH`] pixels.
/// On an error the buffer's contents are unspecified.
///
/// # Errors
/// [`RenderError::OutOfRange`] for `row` not below [`ROWS`],
/// [`RenderError::NeedsResolvedMode`] when the palette mode is asked for a
/// row that needs the resolved mode, [`RenderError::BufferTooSmall`] when
/// the buffer does not hold the row's lines at its stride, and
/// [`RenderError::IndexTooWide`] when the 4-bit format is asked to hold an
/// index above 15.
pub fn render_row(
    grid: &Grid,
    row: usize,
    field: Field,
    glyphs: &GlyphSet,
    options: RenderOptions,
    buffer: &mut IndexBuffer<'_>,
) -> Result<(), RenderError> {
    if row >= ROWS {
        return Err(RenderError::OutOfRange);
    }
    check_mode(grid, row, options)?;
    // A stride shorter than a line makes the lines overlap, and then only
    // drawing line by line leaves the last line on top.
    if buffer.format == IndexFormat::Bits8 && buffer.stride >= PAGE_WIDTH {
        return write_row_bits8(grid, row, field, glyphs, options, buffer);
    }
    let mut target = 0usize;
    for line in field_lines(field, options) {
        let start = target.saturating_mul(buffer.stride);
        let slice = buffer.data.get_mut(start..).ok_or(RenderError::BufferTooSmall)?;
        write_line(grid, row, line, glyphs, options, buffer.format, slice)?;
        target = target.saturating_add(1);
    }
    Ok(())
}

/// The lines of a row in `field`: every line, or the even lines of the
/// first field, or the odd lines of the second (DEC-553, DEC-2458).
fn field_lines(field: Field, options: RenderOptions) -> impl Iterator<Item = usize> + Clone {
    (0..options.row_height()).filter(move |line| match field {
        Field::Both => true,
        Field::First => line.is_multiple_of(2),
        Field::Second => !line.is_multiple_of(2),
    })
}

/// [`render_row`] in the 8-bit format, the hot path of every port: cell by
/// cell, each cell's colours and glyph worked out once ([`CellPlan`]) and
/// the lines of `field` drawn from them, one below the other at the buffer's stride
/// (DEC-8201). The buffer is checked first to hold every line, so
/// that it fails exactly where drawing line by line failed; the stride is
/// at least a line, so that no line overlaps another.
fn write_row_bits8(
    grid: &Grid,
    row: usize,
    field: Field,
    glyphs: &GlyphSet,
    options: RenderOptions,
    buffer: &mut IndexBuffer<'_>,
) -> Result<(), RenderError> {
    let lines = field_lines(field, options);
    let count = lines.clone().count();
    let last_start = count.checked_sub(1).map_or(Some(0), |last| last.checked_mul(buffer.stride));
    let needed = last_start.and_then(|start| start.checked_add(PAGE_WIDTH)).ok_or(RenderError::BufferTooSmall)?;
    if count > 0 && buffer.data.len() < needed {
        return Err(RenderError::BufferTooSmall);
    }
    let cells = grid.cells.get(row).ok_or(RenderError::OutOfRange)?;
    for (column, cell) in cells.iter().enumerate() {
        let plan = CellPlan::new(cell, grid, row, column, glyphs, options);
        let left = column.saturating_mul(CELL_WIDTH);
        for (target, line) in lines.clone().enumerate() {
            let start = target.saturating_mul(buffer.stride).saturating_add(left);
            let pixels = buffer.data.get_mut(start..start.saturating_add(CELL_WIDTH));
            let pixels = pixels.and_then(|pixels| <&mut [u8; CELL_WIDTH]>::try_from(pixels).ok());
            fill_cell(pixels.ok_or(RenderError::BufferTooSmall)?, plan.line(line, glyphs, options));
        }
    }
    Ok(())
}

/// Renders screen line `y` (0 to 499 in the 12-by-20 mode) into `out`,
/// applying page zoom (REQ-L1-020). EN 300 706 defines no zoom; it is the
/// SAA5050 and SAA5246A's, and belongs to this call alone (DEC-2458), with
/// the leftover lines of DEC-2197.
///
/// # Errors
/// [`RenderError::OutOfRange`] when `y` is past the page's last line for
/// `zoom`, [`RenderError::NeedsResolvedMode`] when the palette mode is
/// asked for a row that needs the resolved mode, [`RenderError::BufferTooSmall`]
/// when `out` is shorter than a line in `format`, and
/// [`RenderError::IndexTooWide`] when the 4-bit format is asked to hold an
/// index above 15.
pub fn render_line(
    grid: &Grid,
    y: usize,
    zoom: Zoom,
    glyphs: &GlyphSet,
    options: RenderOptions,
    format: IndexFormat,
    out: &mut [u8],
) -> Result<(), RenderError> {
    let height = options.row_height();
    let (row, line) = match zoom {
        Zoom::Off => (y.checked_div(height).unwrap_or(0), y.checked_rem(height).unwrap_or(0)),
        Zoom::Top | Zoom::Bottom => {
            // Rows 0 to 11 or 12 to 23 doubled; each output line shows half
            // a source line, the way double height does.
            let first = if zoom == Zoom::Top { 0 } else { ZOOM_ROWS };
            let doubled = y / 2;
            (first.saturating_add(doubled.checked_div(height).unwrap_or(0)), doubled.checked_rem(height).unwrap_or(0))
        }
    };
    if row >= ROWS {
        return Err(RenderError::OutOfRange);
    }
    check_mode(grid, row, options)?;
    write_line(grid, row, line, glyphs, options, format, out)
}

/// Rows in each half of a zoomed page (REQ-L1-020): rows 0 to 11 or 12 to
/// 23, each shown double height as the SAA5050 and SAA5246A did (DEC-2197).
pub const ZOOM_ROWS: usize = 12;

/// Renders every row, or only changed rows, into a whole-screen framebuffer
/// (REQ-RND-022), the reference caller of REQ-RND-021. The port asks for
/// pixels and the library never pushes them (DEC-553). `rows` is a bitmask
/// of rows to draw: bit n for row n, rows 0 to [`ROWS`] − 1, higher bits
/// ignored. Each row is [`PAGE_WIDTH`] pixels wide from the start of
/// the framebuffer's lines; filling any border beyond it with
/// [`border_index`](super::border_index) is for the caller.
///
/// # Errors
/// [`RenderError::BufferTooSmall`] when the framebuffer does not hold every
/// row asked for at its stride, and [`render_row`]'s other errors for a
/// row; rows before it are drawn, the rest are not.
pub fn render_screen(
    grid: &Grid,
    rows: u32,
    glyphs: &GlyphSet,
    options: RenderOptions,
    framebuffer: &mut IndexBuffer<'_>,
) -> Result<(), RenderError> {
    let height = options.row_height();
    for row in 0..ROWS {
        if rows.checked_shr(row as u32).is_some_and(|bits| bits & 1 == 1) {
            let start = row.saturating_mul(height).saturating_mul(framebuffer.stride);
            let data = framebuffer.data.get_mut(start..).ok_or(RenderError::BufferTooSmall)?;
            let mut slice = IndexBuffer { format: framebuffer.format, data, stride: framebuffer.stride };
            render_row(grid, row, Field::Both, glyphs, options, &mut slice)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
