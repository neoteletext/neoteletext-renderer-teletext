//! The teletext sixel bitmap (the script API's section 5.7, DEC-7245): a
//! raster of colour entries, two sixels across and three down in each cell
//! of rows 1 to 23, turned into the characters and attributes that draw it,
//! with only what differs from the frame shown before reported.
//!
//! A program that keeps the two buffers of a double-buffered bitmap calls
//! [`present`] with the buffer to show and the [`BitmapFrame`] of what is
//! shown. The frame becomes the new one, and the answer says which rows'
//! codes changed, whether the enhancement triplets changed, how many cells
//! look different and how many could not show what was asked.
//!
//! The path from sixels to cells:
//! 1. `cells`: each cell's six sixels are reduced to two colours by the
//!    cell rule: the commonest is the background, the next the foreground,
//!    a tie goes to the lower entry, and a sixel of any other colour is
//!    drawn in the nearer of the two.
//! 2. `spacing`: the Level 1 rule. Colours are the eight of CLUT 0 and
//!    every change is a spacing attribute that takes a cell, so a dynamic
//!    programme along the row, the one the picture converter's `level1`
//!    runs, chooses the codes whose row has the least colour error.
//! 3. `nonspacing`: the rule of Levels 2.5 and 3.5. Colours are Colour Map
//!    entries set by X/26 triplets, which take no cell, within the triplets
//!    the caller has left; a row that does not fit takes the Level 1 rule.
//!
//! All input is untrusted: the rows, every sixel and every text cell are
//! checked before anything is changed, the work of a present is fixed by
//! the page and not by the input, and nothing is allocated.

mod cells;
mod nonspacing;
mod spacing;

use core::fmt;

use neoteletext_core::consts::{
    CLUT_ENTRIES, CLUT_LEVEL_25_FIRST, CODE_MASK_7BIT, COLOUR_BLACK, COLOUR_MAP_ENTRIES, COLUMNS, PACKET_LAST_TEXT_ROW,
    SPACE,
};

use crate::options::Level;
use crate::page::{SIXELS_ACROSS, SIXELS_DOWN, SIXELS_PER_CELL};
use crate::tti::LOCAL_DATA_TRIPLETS;
use cells::{Ask, Palette};

/// The first row the bitmap may own: row 0 is the receiver's header.
pub const BITMAP_FIRST_ROW: usize = 1;
/// The last row the bitmap may own: row 24 is the receiver's.
pub const BITMAP_LAST_ROW: usize = PACKET_LAST_TEXT_ROW as usize;
/// Rows the bitmap covers: 23.
pub const BITMAP_ROWS: usize = BITMAP_LAST_ROW - BITMAP_FIRST_ROW + 1;
/// Sixels across the bitmap: 80.
pub const BITMAP_WIDTH: usize = COLUMNS * SIXELS_ACROSS;
/// Sixels down the bitmap: 69.
pub const BITMAP_HEIGHT: usize = BITMAP_ROWS * SIXELS_DOWN;
/// Sixels of the bitmap, one byte each, row by row from the top left.
pub const BITMAP_SIXELS: usize = BITMAP_WIDTH * BITMAP_HEIGHT;
/// Cells of the bitmap, row by row from row 1.
pub const BITMAP_CELLS: usize = BITMAP_ROWS * COLUMNS;
// The script API's section 12 gives the bitmap as 80 by 69.
const _: () = assert!(BITMAP_WIDTH == 80 && BITMAP_HEIGHT == 69);
/// The first Colour Map entry a script defines: entry 0 of CLUT 2
/// (EN 300 706 clause 12.4, Table 30; the script API's section 5.5).
pub const BITMAP_FIRST_DEFINED_COLOUR: u8 = CLUT_LEVEL_25_FIRST * CLUT_ENTRIES as u8;
/// The most column triplets a present writes, and the most it will take
/// from a caller: the page's own X/26 triplets less the terminator.
pub const BITMAP_MAX_TRIPLETS: usize = LOCAL_DATA_TRIPLETS;
/// Triplets a row is charged for its row address, when it has any triplet.
pub const BITMAP_ROW_ADDRESS_TRIPLETS: usize = 1;
/// The most column triplets one row can need: a foreground, a background
/// and a character in every cell.
pub const BITMAP_ROW_MAX_TRIPLETS: usize = COLUMNS * 3;

/// Whether `colour` is one a sixel or a text cell may name: 0 to 7, or a
/// defined entry 16 to 31 (the script API's section 5.7, "Colours").
#[must_use]
pub const fn is_bitmap_colour(colour: u8) -> bool {
    (colour as usize) < CLUT_ENTRIES
        || (colour >= BITMAP_FIRST_DEFINED_COLOUR && (colour as usize) < COLOUR_MAP_ENTRIES)
}

/// A cell reserved for a character (the script API's `bitmap.text`): while
/// `code` is not 0 the cell shows that character and holds no sixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BitmapText {
    /// The character's seven-bit code, 0x20 to 0x7F, in the page's G0 set;
    /// 0 for a cell that is not reserved.
    pub code: u8,
    /// The character's colour, as a sixel's.
    pub ink: u8,
    /// The colour behind it, as a sixel's.
    pub paper: u8,
}

impl BitmapText {
    /// A cell that is not reserved: it shows its sixels.
    pub const NONE: Self = Self { code: 0, ink: 0, paper: 0 };
}

/// What [`present`] is given.
#[derive(Clone, Copy, Debug)]
pub struct BitmapInput<'a> {
    /// The buffer to show: each sixel's colour, [`BITMAP_WIDTH`] a line.
    pub sixels: &'a [u8; BITMAP_SIXELS],
    /// The cells reserved for characters, [`COLUMNS`] a row from row 1.
    pub text: &'a [BitmapText; BITMAP_CELLS],
    /// The first row the bitmap owns, [`BITMAP_FIRST_ROW`] or more.
    pub first_row: usize,
    /// The last row it owns, [`BITMAP_LAST_ROW`] or less.
    pub last_row: usize,
    /// The receiver's presentation level.
    pub level: Level,
    /// The Colour Map as the page has it: each entry `0xRGB`, four bits a
    /// primary, as the core's `COLOUR_MAP_DEFAULTS`.
    pub colour_map: &'a [u16; COLOUR_MAP_ENTRIES],
    /// The X/26 triplets the page has left for the bitmap. More than
    /// [`BITMAP_MAX_TRIPLETS`] is taken as that many.
    pub triplets: usize,
}

/// What a cell shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapGlyph {
    /// A mosaic: bit k set where sixel k, left to right and top to bottom,
    /// is drawn in the foreground (EN 300 706 clause 15.6.1).
    Mosaic(u8),
    /// A character of the page's G0 set.
    Character(u8),
}

/// A cell as the receiver draws it. Two cells that look the same are equal:
/// a mosaic of one colour is pattern 0 with both colours that one, and a
/// mosaic of two has the higher entry as its foreground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitmapCell {
    /// The shape.
    pub glyph: BitmapGlyph,
    /// The Colour Map entry of its foreground.
    pub foreground: u8,
    /// The Colour Map entry of its background.
    pub background: u8,
}

impl BitmapCell {
    /// An empty black cell: what a row of spaces shows.
    pub const BLANK: Self = Self { glyph: BitmapGlyph::Mosaic(0), foreground: COLOUR_BLACK, background: COLOUR_BLACK };

    /// The colour of sixel `index` of the cell, 0 to 5; `None` for a
    /// character, which has no sixels.
    #[must_use]
    pub const fn sixel(&self, index: usize) -> Option<u8> {
        match self.glyph {
            BitmapGlyph::Mosaic(pattern) if index < SIXELS_PER_CELL => {
                Some(if pattern >> index & 1 == 1 { self.foreground } else { self.background })
            }
            _ => None,
        }
    }
}

/// One X/26 column triplet of a frame (EN 300 706 clause 12.3, Table 28),
/// without its place in a packet: the caller writes the row's address
/// triplet before a row's first, and merges them with its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitmapTriplet {
    /// The display row, 1 to 23.
    pub row: u8,
    /// The column, 0 to 39: the triplet's address.
    pub column: u8,
    /// The mode: the core's `MODE_FOREGROUND_COLOUR`, `MODE_BACKGROUND_COLOUR`,
    /// `MODE_G1` or `MODE_G0_NO_DIACRITIC`.
    pub mode: u8,
    /// The data: a Colour Map entry, or a character's code.
    pub data: u8,
}

impl BitmapTriplet {
    const NONE: Self = Self { row: 0, column: 0, mode: 0, data: 0 };
}

/// What the bitmap shows: the Level 1 codes of rows 1 to 23, each cell as
/// drawn, and the X/26 column triplets, in row and then column order.
///
/// The frame must match the caller's own plane on every row the bitmap
/// owns. A caller that gives the bitmap a row, or writes one itself,
/// clears the row in its plane and calls [`BitmapFrame::reset_row`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitmapFrame {
    codes: [[u8; COLUMNS]; BITMAP_ROWS],
    cells: [[BitmapCell; COLUMNS]; BITMAP_ROWS],
    triplets: [BitmapTriplet; BITMAP_MAX_TRIPLETS],
    triplet_count: usize,
}

impl Default for BitmapFrame {
    fn default() -> Self {
        Self::BLANK
    }
}

impl BitmapFrame {
    /// Rows 1 to 23 of spaces and no triplets: a cleared page.
    pub const BLANK: Self = Self {
        codes: [[SPACE; COLUMNS]; BITMAP_ROWS],
        cells: [[BitmapCell::BLANK; COLUMNS]; BITMAP_ROWS],
        triplets: [BitmapTriplet::NONE; BITMAP_MAX_TRIPLETS],
        triplet_count: 0,
    };

    /// The Level 1 codes of display row `row`, 1 to 23.
    #[must_use]
    pub fn row(&self, row: usize) -> Option<&[u8; COLUMNS]> {
        self.codes.get(row.checked_sub(BITMAP_FIRST_ROW)?)
    }

    /// The cell at display row `row` and `column` as the receiver draws it.
    #[must_use]
    pub fn cell(&self, row: usize, column: usize) -> Option<BitmapCell> {
        self.cells.get(row.checked_sub(BITMAP_FIRST_ROW)?)?.get(column).copied()
    }

    /// The colour the receiver draws sixel (`x`, `y`) in; `None` outside
    /// the bitmap and in a cell that shows a character.
    #[must_use]
    pub fn sixel(&self, x: usize, y: usize) -> Option<u8> {
        let row = y.checked_div(SIXELS_DOWN)?.checked_add(BITMAP_FIRST_ROW)?;
        let column = x.checked_div(SIXELS_ACROSS)?;
        let index =
            y.checked_rem(SIXELS_DOWN)?.checked_mul(SIXELS_ACROSS)?.checked_add(x.checked_rem(SIXELS_ACROSS)?)?;
        self.cell(row, column)?.sixel(index)
    }

    /// The X/26 column triplets, in row and then column order.
    #[must_use]
    pub fn triplets(&self) -> &[BitmapTriplet] {
        self.triplets.get(..self.triplet_count).unwrap_or(&[])
    }

    /// Makes display row `row` a row of spaces with no triplets, as a row
    /// the caller has cleared in its own plane. Other rows are ignored.
    pub fn reset_row(&mut self, row: usize) {
        let Some(index) = row.checked_sub(BITMAP_FIRST_ROW) else { return };
        if let (Some(codes), Some(cells)) = (self.codes.get_mut(index), self.cells.get_mut(index)) {
            *codes = [SPACE; COLUMNS];
            *cells = [BitmapCell::BLANK; COLUMNS];
        }
        let mut kept = 0;
        for at in 0..self.triplet_count {
            let Some(&triplet) = self.triplets.get(at) else { break };
            if usize::from(triplet.row) != row {
                if let Some(slot) = self.triplets.get_mut(kept) {
                    *slot = triplet;
                }
                kept = kept.saturating_add(1);
            }
        }
        self.triplet_count = kept;
    }
}

/// What a present changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Presented {
    /// The rows whose Level 1 codes changed: bit r for display row r. Only
    /// these rows' packets need sending.
    pub rows: u32,
    /// Whether the X/26 column triplets changed, so that the page's
    /// enhancement packets need sending.
    pub enhancement: bool,
    /// Cells that look different from the frame before.
    pub cells: usize,
    /// Cells of the rows owned that do not show exactly what was asked:
    /// a sixel in another colour than its own, or a character not shown.
    /// At Levels 1 and 1.5 what is asked is each sixel's colour as the
    /// nearest of the eight.
    pub lossy: usize,
    /// The triplets the frame takes from the page: its column triplets and
    /// [`BITMAP_ROW_ADDRESS_TRIPLETS`] for each row that has any.
    pub triplets: usize,
}

/// Why a present was refused. Nothing is changed when one is returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapError {
    /// The rows are not within [`BITMAP_FIRST_ROW`] to [`BITMAP_LAST_ROW`],
    /// first before last.
    Rows {
        /// The first row given.
        first: usize,
        /// The last row given.
        last: usize,
    },
    /// A sixel names a colour that is not 0 to 7 or 16 to 31.
    Colour {
        /// The sixel's place across.
        x: usize,
        /// Its place down.
        y: usize,
        /// The colour it names.
        colour: u8,
    },
    /// A text cell's code is not 0 or 0x20 to 0x7F, or one of its colours
    /// is not 0 to 7 or 16 to 31.
    Text {
        /// The display row.
        row: usize,
        /// The column.
        column: usize,
    },
}

impl fmt::Display for BitmapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Rows { first, last } => {
                write!(f, "rows {first} to {last} are not within {BITMAP_FIRST_ROW} to {BITMAP_LAST_ROW}")
            }
            Self::Colour { x, y, colour } => write!(f, "sixel ({x}, {y}) names colour {colour}"),
            Self::Text { row, column } => write!(f, "the text cell at row {row}, column {column} is not valid"),
        }
    }
}

impl core::error::Error for BitmapError {}

/// The first invalid thing in `input`, in the rows it owns.
#[allow(clippy::arithmetic_side_effects, reason = "rows checked to be within the bitmap, whose sizes are constants")]
fn check(input: &BitmapInput<'_>) -> Result<(), BitmapError> {
    let (first, last) = (input.first_row, input.last_row);
    if first < BITMAP_FIRST_ROW || last > BITMAP_LAST_ROW || first > last {
        return Err(BitmapError::Rows { first, last });
    }
    let lines = (first - BITMAP_FIRST_ROW) * SIXELS_DOWN..(last - BITMAP_FIRST_ROW + 1) * SIXELS_DOWN;
    for y in lines {
        for x in 0..BITMAP_WIDTH {
            let colour = input.sixels.get(y * BITMAP_WIDTH + x).copied().unwrap_or(COLOUR_BLACK);
            if !is_bitmap_colour(colour) {
                return Err(BitmapError::Colour { x, y, colour });
            }
        }
    }
    for row in first..=last {
        for column in 0..COLUMNS {
            let text = input.text.get((row - BITMAP_FIRST_ROW) * COLUMNS + column).copied().unwrap_or(BitmapText::NONE);
            let shown = (SPACE..=CODE_MASK_7BIT).contains(&text.code)
                && is_bitmap_colour(text.ink)
                && is_bitmap_colour(text.paper);
            if text.code != 0 && !shown {
                return Err(BitmapError::Text { row, column });
            }
        }
    }
    Ok(())
}

/// One row as encoded: its codes, its column triplets and its cells.
struct Encoded {
    codes: [u8; COLUMNS],
    triplets: nonspacing::RowTriplets,
    cells: [BitmapCell; COLUMNS],
}

impl Encoded {
    fn of(codes: [u8; COLUMNS], triplets: nonspacing::RowTriplets) -> Self {
        let cells = cells::shown(&codes, triplets.as_slice());
        Self { codes, triplets, cells }
    }

    /// The triplets the row takes from the page.
    fn charge(&self) -> usize {
        match self.triplets.as_slice().len() {
            0 => 0,
            columns => columns.saturating_add(BITMAP_ROW_ADDRESS_TRIPLETS),
        }
    }
}

/// The row of `asks` under the rule of the level, with `left` triplets.
///
/// At Levels 2.5 and 3.5 (section 5.7, "The colour rule"): the Level 1 row
/// when the row with colours by X/26 triplets would draw the same cells, so
/// that no triplet is spent on what spacing attributes already show; else
/// the row with triplets when they fit in what is left, and the Level 1
/// row when they do not.
fn encode_row(
    asks: &[Ask; COLUMNS],
    nearest: &[Ask; COLUMNS],
    palette: &Palette,
    enhanced: bool,
    left: usize,
) -> Encoded {
    let with_attributes = Encoded::of(spacing::encode(nearest, palette), nonspacing::RowTriplets::NONE);
    if !enhanced {
        return with_attributes;
    }
    let (codes, triplets) = nonspacing::encode(asks);
    let with_triplets = Encoded::of(codes, triplets);
    if with_attributes.cells == with_triplets.cells || with_triplets.charge() > left {
        with_attributes
    } else {
        with_triplets
    }
}

/// Converts the bitmap of `input` to cells, makes `frame` what it shows and
/// says what changed from what `frame` showed before.
///
/// Rows the bitmap does not own keep their codes and cells in `frame` and
/// are never reported; the frame's triplets are those of the rows owned.
/// The work is the same whatever the sixels are: every owned row is
/// encoded, then compared.
///
/// # Errors
///
/// [`BitmapError`] when the rows, a sixel or a text cell of an owned row is
/// not valid; `frame` is then unchanged.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "rows and columns checked to be within the bitmap, whose sizes are constants far below the integers' range"
)]
pub fn present(input: &BitmapInput<'_>, frame: &mut BitmapFrame) -> Result<Presented, BitmapError> {
    check(input)?;
    let enhanced = input.level.is_enhanced();
    let palette = Palette::new(input.colour_map, enhanced);
    let budget = input.triplets.min(BITMAP_MAX_TRIPLETS);
    let mut out = Presented::default();
    let mut triplets = [BitmapTriplet::NONE; BITMAP_MAX_TRIPLETS];
    let mut count = 0;
    for row in input.first_row..=input.last_row {
        let index = row - BITMAP_FIRST_ROW;
        let (asks, nearest) = cells::asks(input, index, &palette);
        let encoded = encode_row(&asks, &nearest, &palette, enhanced, budget - out.triplets);
        out.triplets += encoded.charge();
        for triplet in encoded.triplets.as_slice() {
            triplets[count] =
                BitmapTriplet { row: row as u8, column: triplet.column, mode: triplet.mode, data: triplet.data };
            count += 1;
        }
        // What is asked at Levels 1 and 1.5 is the nearest of the eight.
        let asked = if enhanced { &asks } else { &nearest };
        for ((cell, ask), before) in encoded.cells.iter().zip(asked).zip(&frame.cells[index]) {
            out.lossy += usize::from(!ask.is_shown_by(*cell));
            out.cells += usize::from(cell != before);
        }
        if encoded.codes != frame.codes[index] {
            out.rows |= 1 << row;
        }
        frame.codes[index] = encoded.codes;
        frame.cells[index] = encoded.cells;
    }
    out.enhancement = triplets[..count] != *frame.triplets();
    frame.triplets = triplets;
    frame.triplet_count = count;
    Ok(out)
}
