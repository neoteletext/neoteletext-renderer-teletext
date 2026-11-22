//! The rule of Levels 2.5 and 3.5 (EN 300 706 clause 12.3, Tables 27 and
//! 28; the script API's section 5.7): one row of cells as Level 1 codes
//! with X/26 column triplets over them. A triplet takes no cell, so every
//! cell shows its two colours, whichever Colour Map entries they are.
//!
//! The row's Level 1 codes are a mosaic colour code in column 0 and a
//! mosaic in every other cell, so its Level 1 state is one foreground on
//! black from column 1 to the end. A foreground or background triplet is
//! written only where a cell's colour differs from the colour in force,
//! which is that state until a triplet changes it and the triplet's colour
//! from there on (Table 28: a colour holds to the end of the row). Column
//! 0, which the colour code takes, shows its mosaic by a G1 character
//! triplet. A character is a capital in the row itself, drawn through the
//! mosaics, or a G0 character triplet.
//!
//! To write fewer triplets a cell of two colours is drawn either way
//! round, whichever the colours in force make cheaper, and a cell of one
//! colour as a full mosaic when that colour is the foreground in force.

use neoteletext_core::consts::{
    CLUT_ENTRIES, COLOUR_BLACK, COLOUR_WHITE, COLUMNS, MODE_BACKGROUND_COLOUR, MODE_FOREGROUND_COLOUR,
    MODE_G0_NO_DIACRITIC, MODE_G1, MOSAIC_BIT5, MOSAIC_BLACK, SPACE,
};

use super::BITMAP_ROW_MAX_TRIPLETS;
use super::cells::{Ask, FULL};
use crate::page::sextant_code;

/// A column triplet of one row: its address is the column.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ColumnTriplet {
    pub column: u8,
    pub mode: u8,
    pub data: u8,
}

/// The column triplets of one row, in column order.
pub struct RowTriplets {
    items: [ColumnTriplet; BITMAP_ROW_MAX_TRIPLETS],
    count: usize,
}

impl RowTriplets {
    /// No triplets: a row of Level 1 codes alone.
    pub const NONE: Self =
        Self { items: [ColumnTriplet { column: 0, mode: 0, data: 0 }; BITMAP_ROW_MAX_TRIPLETS], count: 0 };

    pub fn as_slice(&self) -> &[ColumnTriplet] {
        self.items.get(..self.count).unwrap_or(&[])
    }

    /// At most three a column are pushed, which the array holds.
    fn push(&mut self, column: u8, mode: u8, data: u8) {
        if let Some(slot) = self.items.get_mut(self.count) {
            *slot = ColumnTriplet { column, mode, data };
            self.count = self.count.saturating_add(1);
        }
    }
}

/// Whether a spacing colour code can name `colour`: one of CLUT 0 but
/// black, whose code does nothing on a Level 1 receiver (Table 26).
const fn is_spacing_foreground(colour: u8) -> bool {
    colour != COLOUR_BLACK && (colour as usize) < CLUT_ENTRIES
}

/// The foreground the row's colour code sets: the first foreground a cell
/// after column 0 asks for, so that it needs no triplet; white when that is
/// not a colour a code can name.
fn row_foreground(asks: &[Ask; COLUMNS]) -> u8 {
    for ask in asks.iter().skip(1) {
        let (first, second) = match *ask {
            Ask::Sixels { pattern: 0, .. } => continue,
            Ask::Sixels { foreground, background, .. } => (foreground, background),
            Ask::Text { ink, .. } => (ink, ink),
        };
        return [first, second].into_iter().find(|&colour| is_spacing_foreground(colour)).unwrap_or(COLOUR_WHITE);
    }
    COLOUR_WHITE
}

/// The codes and column triplets of the row for `asks`.
#[allow(clippy::arithmetic_side_effects, reason = "a count of two differences")]
pub fn encode(asks: &[Ask; COLUMNS]) -> ([u8; COLUMNS], RowTriplets) {
    let mut codes = [SPACE; COLUMNS];
    let mut triplets = RowTriplets::NONE;
    let row_foreground = row_foreground(asks);
    // Column 0 is white alphanumerics on black; the colour code there is
    // set-after, so from column 1 the foreground is the code's, whatever a
    // triplet made it in column 0.
    let (mut foreground, mut background) = (COLOUR_WHITE, COLOUR_BLACK);
    for ((column, ask), code) in (0u8..).zip(asks).zip(&mut codes) {
        let first = column == 0;
        if column == 1 {
            foreground = row_foreground;
        }
        // The colours and shape the cell is drawn with.
        let (ink, paper, character, mosaic) = match *ask {
            Ask::Text { code, ink, paper } => (Some(ink), paper, Some(code), 0),
            Ask::Sixels { pattern: 0, background: colour, .. }
                if !first && colour == foreground && colour != background =>
            {
                (None, background, None, FULL)
            }
            Ask::Sixels { pattern: 0, background: colour, .. } => (None, colour, None, 0),
            Ask::Sixels { foreground: ink, background: paper, pattern, .. } => {
                let changes = |ink: u8, paper: u8| u8::from(ink != foreground) + u8::from(paper != background);
                if !first && changes(paper, ink) < changes(ink, paper) {
                    (Some(paper), ink, None, !pattern & FULL)
                } else {
                    (Some(ink), paper, None, pattern)
                }
            }
        };
        if let Some(ink) = ink.filter(|&ink| ink != foreground) {
            triplets.push(column, MODE_FOREGROUND_COLOUR, ink);
            foreground = ink;
        }
        if paper != background {
            triplets.push(column, MODE_BACKGROUND_COLOUR, paper);
            background = paper;
        }
        *code = match character {
            _ if first => MOSAIC_BLACK.saturating_add(row_foreground),
            // A capital is drawn through the mosaics (Table 26).
            Some(character) if character & MOSAIC_BIT5 == 0 => character,
            Some(_) => SPACE,
            None => sextant_code(usize::from(mosaic)),
        };
        match character {
            Some(character) if first || character & MOSAIC_BIT5 != 0 => {
                triplets.push(column, MODE_G0_NO_DIACRITIC, character);
            }
            None if first && mosaic != 0 => triplets.push(column, MODE_G1, sextant_code(usize::from(mosaic))),
            _ => {}
        }
    }
    (codes, triplets)
}
