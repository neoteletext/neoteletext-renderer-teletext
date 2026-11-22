//! What each cell is asked to show, and what a row of codes and triplets
//! does show.
//!
//! The cell rule (the script API's section 5.7): of a cell's six sixels the
//! commonest colour is the background and the next commonest the
//! foreground, a tie going to the lower entry; a sixel of any other colour
//! is drawn in whichever of the two is nearer in squared 12-bit distance.
//!
//! [`shown`] is the receiver in small: the Table 26 spacing attributes this
//! converter writes and the X/26 colours and characters over them, as the
//! core's row decoders apply them. The tests draw frames with the core
//! itself and compare.

use neoteletext_core::charset::mosaic_pattern;
use neoteletext_core::consts::{
    ALPHA_BLACK, ALPHA_WHITE, ATTRIBUTE_LAST, BLACK_BACKGROUND, CLUT_ENTRIES, COLOUR_ATTRIBUTE_MASK, COLOUR_BLACK,
    COLOUR_MAP_DEFAULTS, COLOUR_MAP_ENTRIES, COLOUR_PRIMARY_BITS, COLOUR_WHITE, COLUMNS, HOLD_MOSAICS,
    MODE_BACKGROUND_COLOUR, MODE_FOREGROUND_COLOUR, MODE_G0_NO_DIACRITIC, MODE_G1, MOSAIC_BIT5, MOSAIC_BLACK,
    MOSAIC_WHITE, NEW_BACKGROUND, SPACE,
};

use super::nonspacing::ColumnTriplet;
use super::{BITMAP_WIDTH, BitmapCell, BitmapGlyph, BitmapInput, BitmapText};
use crate::page::{SIXELS_ACROSS, SIXELS_DOWN, SIXELS_PER_CELL};

/// Every sixel of a cell in the foreground.
pub const FULL: u8 = (1 << SIXELS_PER_CELL) - 1;
/// The mask of one primary in a colour word.
const PRIMARY_MASK: u16 = (1 << COLOUR_PRIMARY_BITS) - 1;

/// The colours of a present: each entry's primaries, the nearest of the
/// eight spacing colours to each, and the distances between those eight.
pub struct Palette {
    /// Each entry's red, green and blue, 0 to 15.
    primaries: [[i32; 3]; COLOUR_MAP_ENTRIES],
    /// The entry of CLUT 0 nearest each entry: itself for those eight.
    nearest: [u8; COLOUR_MAP_ENTRIES],
    /// The squared distance between two entries of CLUT 0.
    between: [[u32; CLUT_ENTRIES]; CLUT_ENTRIES],
}

/// The squared distance between two colours of primaries 0 to 15.
#[allow(clippy::arithmetic_side_effects, reason = "primaries of four bits: three squares of at most 225")]
fn distance(first: [i32; 3], second: [i32; 3]) -> u32 {
    first.iter().zip(second).map(|(a, b)| (a - b) * (a - b)).sum::<i32>().unsigned_abs()
}

impl Palette {
    /// The palette of `colour_map`. At Levels 1 and 1.5 the eight colours
    /// are Table 30's, whatever the map says of them: no receiver of those
    /// levels redefines CLUT 0.
    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        reason = "entries within the Colour Map, and shifts within a colour word of twelve bits"
    )]
    pub fn new(colour_map: &[u16; COLOUR_MAP_ENTRIES], enhanced: bool) -> Self {
        let mut primaries = [[0; 3]; COLOUR_MAP_ENTRIES];
        for (entry, levels) in primaries.iter_mut().enumerate() {
            let word = if entry < CLUT_ENTRIES && !enhanced { COLOUR_MAP_DEFAULTS[entry] } else { colour_map[entry] };
            let primary = |place: u32| i32::from(word >> (place * COLOUR_PRIMARY_BITS) & PRIMARY_MASK);
            *levels = [primary(2), primary(1), primary(0)];
        }
        let mut nearest = [COLOUR_BLACK; COLOUR_MAP_ENTRIES];
        for (entry, slot) in nearest.iter_mut().enumerate() {
            let mut best = if entry < CLUT_ENTRIES { entry } else { 0 };
            if entry >= CLUT_ENTRIES {
                for colour in 1..CLUT_ENTRIES {
                    if distance(primaries[entry], primaries[colour]) < distance(primaries[entry], primaries[best]) {
                        best = colour;
                    }
                }
            }
            *slot = best as u8;
        }
        let mut between = [[0; CLUT_ENTRIES]; CLUT_ENTRIES];
        for (first, row) in between.iter_mut().enumerate() {
            for (second, slot) in row.iter_mut().enumerate() {
                *slot = distance(primaries[first], primaries[second]);
            }
        }
        Self { primaries, nearest, between }
    }

    /// The squared distance between two Colour Map entries.
    fn apart(&self, first: u8, second: u8) -> u32 {
        match (self.primaries.get(usize::from(first)), self.primaries.get(usize::from(second))) {
            (Some(&first), Some(&second)) => distance(first, second),
            _ => 0,
        }
    }

    /// The entry of CLUT 0 nearest `entry`.
    fn nearest(&self, entry: u8) -> u8 {
        self.nearest.get(usize::from(entry)).copied().unwrap_or(COLOUR_BLACK)
    }

    /// The distance from each of the eight spacing colours to `colour`,
    /// one of them.
    pub fn distances_to(&self, colour: u8) -> [u32; CLUT_ENTRIES] {
        self.between.get(usize::from(colour)).copied().unwrap_or([0; CLUT_ENTRIES])
    }
}

/// What a cell is asked to show.
#[derive(Clone, Copy)]
pub enum Ask {
    /// Six sixels, reduced to two colours by the cell rule.
    Sixels {
        /// Each sixel's own colour.
        colours: [u8; SIXELS_PER_CELL],
        /// The commonest colour.
        background: u8,
        /// The next commonest, or the background when there is one colour.
        foreground: u8,
        /// The sixels drawn in the foreground.
        pattern: u8,
    },
    /// A character.
    Text {
        /// Its code, 0x21 to 0x7F.
        code: u8,
        /// Its colour.
        ink: u8,
        /// The colour behind it.
        paper: u8,
    },
}

impl Ask {
    /// The cell rule on six colours.
    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "colours checked to be Colour Map entries, counted to at most six"
    )]
    fn sixels(colours: [u8; SIXELS_PER_CELL], palette: &Palette) -> Self {
        let mut counts = [0u8; COLOUR_MAP_ENTRIES];
        for &colour in &colours {
            counts[usize::from(colour) % COLOUR_MAP_ENTRIES] += 1;
        }
        // The first of the highest count is the lowest entry of a tie.
        let commonest = |without: Option<u8>| {
            let mut best: Option<u8> = None;
            for &colour in &colours {
                let better = best.is_none_or(|best| {
                    let (new, old) = (counts[usize::from(colour)], counts[usize::from(best)]);
                    new > old || new == old && colour < best
                });
                if Some(colour) != without && better {
                    best = Some(colour);
                }
            }
            best
        };
        let background = commonest(None).unwrap_or(COLOUR_BLACK);
        let foreground = commonest(Some(background)).unwrap_or(background);
        let mut pattern = 0;
        for (index, &colour) in colours.iter().enumerate() {
            let fore = colour == foreground
                || colour != background && palette.apart(colour, foreground) < palette.apart(colour, background);
            if fore && foreground != background {
                pattern |= 1 << index;
            }
        }
        Self::Sixels { colours, background, foreground, pattern }
    }

    /// Whether `cell` shows exactly what is asked.
    pub fn is_shown_by(&self, cell: BitmapCell) -> bool {
        match *self {
            Self::Sixels { colours, .. } => {
                colours.iter().enumerate().all(|(index, &colour)| cell.sixel(index) == Some(colour))
            }
            Self::Text { code, ink, paper } => cell == normal(BitmapGlyph::Character(code), ink, paper),
        }
    }
}

/// The cells of row `index` of the bitmap, 0 for row 1: as asked, and as
/// asked of the eight spacing colours, each entry taken as the nearest of
/// them before the cell rule is applied.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "the row is checked to be within the bitmap, whose sizes are constants"
)]
pub fn asks(input: &BitmapInput<'_>, index: usize, palette: &Palette) -> ([Ask; COLUMNS], [Ask; COLUMNS]) {
    let blank = Ask::Sixels {
        colours: [COLOUR_BLACK; SIXELS_PER_CELL],
        background: COLOUR_BLACK,
        foreground: COLOUR_BLACK,
        pattern: 0,
    };
    let (mut own, mut nearest) = ([blank; COLUMNS], [blank; COLUMNS]);
    for column in 0..COLUMNS {
        let text = input.text.get(index * COLUMNS + column).copied().unwrap_or(BitmapText::NONE);
        let mut colours: [u8; SIXELS_PER_CELL] = core::array::from_fn(|k| {
            let (x, y) = (column * SIXELS_ACROSS + k % SIXELS_ACROSS, index * SIXELS_DOWN + k / SIXELS_ACROSS);
            input.sixels.get(y * BITMAP_WIDTH + x).copied().unwrap_or(COLOUR_BLACK)
        });
        // A reserved space shows its paper, as a cell of that colour does.
        if text.code == SPACE {
            colours = [text.paper; SIXELS_PER_CELL];
        }
        if text.code > SPACE {
            own[column] = Ask::Text { code: text.code, ink: text.ink, paper: text.paper };
            nearest[column] =
                Ask::Text { code: text.code, ink: palette.nearest(text.ink), paper: palette.nearest(text.paper) };
        } else {
            own[column] = Ask::sixels(colours, palette);
            nearest[column] = Ask::sixels(colours.map(|colour| palette.nearest(colour)), palette);
        }
    }
    (own, nearest)
}

/// A cell in the one form of its look (see [`BitmapCell`]).
pub fn normal(glyph: BitmapGlyph, foreground: u8, background: u8) -> BitmapCell {
    match glyph {
        BitmapGlyph::Character(code) if code != SPACE => BitmapCell { glyph, foreground, background },
        BitmapGlyph::Character(_) | BitmapGlyph::Mosaic(0) => {
            BitmapCell { glyph: BitmapGlyph::Mosaic(0), foreground: background, background }
        }
        BitmapGlyph::Mosaic(pattern) if pattern & FULL == FULL || foreground == background => {
            BitmapCell { glyph: BitmapGlyph::Mosaic(0), foreground, background: foreground }
        }
        BitmapGlyph::Mosaic(pattern) if foreground < background => {
            BitmapCell { glyph: BitmapGlyph::Mosaic(!pattern & FULL), foreground: background, background: foreground }
        }
        BitmapGlyph::Mosaic(pattern) => {
            BitmapCell { glyph: BitmapGlyph::Mosaic(pattern & FULL), foreground, background }
        }
    }
}

/// What a receiver draws for a row of `codes` with the column triplets
/// `triplets` over it, which are in column order.
///
/// EN 300 706 clause 12.2 and Table 26: New Background, Black Background
/// and Hold Mosaics are set-at; the colour codes are set-after, and a
/// change between alphanumerics and mosaics forgets the held mosaic; an
/// attribute's cell shows a space, or under Hold Mosaics in mosaics mode the
/// last mosaic of the row; a capital, whose code has bit 5 clear, is a
/// character in either mode. Clause 12.3 and Table 28: an X/26 colour holds
/// from its column until a later attribute of either kind changes it, and
/// an X/26 character replaces the cell's own.
#[allow(clippy::similar_names, reason = "hold and held are the standard's own words for the two things")]
pub fn shown(codes: &[u8; COLUMNS], triplets: &[ColumnTriplet]) -> [BitmapCell; COLUMNS] {
    let mut cells = [BitmapCell::BLANK; COLUMNS];
    let (mut mosaic, mut hold, mut held) = (false, false, 0u8);
    let (mut foreground, mut background, mut spacing_foreground) = (COLOUR_WHITE, COLOUR_BLACK, COLOUR_WHITE);
    let mut pending = triplets.iter().peekable();
    for ((column, &code), cell) in (0u8..).zip(codes).zip(&mut cells) {
        match code {
            BLACK_BACKGROUND => background = COLOUR_BLACK,
            NEW_BACKGROUND => background = spacing_foreground,
            HOLD_MOSAICS => hold = true,
            _ => {}
        }
        let mut glyph = if code <= ATTRIBUTE_LAST {
            BitmapGlyph::Mosaic(if hold && mosaic { held } else { 0 })
        } else if mosaic && code & MOSAIC_BIT5 != 0 {
            held = mosaic_pattern(code);
            BitmapGlyph::Mosaic(held)
        } else {
            BitmapGlyph::Character(code)
        };
        while let Some(triplet) = pending.next_if(|triplet| triplet.column <= column) {
            match triplet.mode {
                MODE_FOREGROUND_COLOUR => foreground = triplet.data,
                MODE_BACKGROUND_COLOUR => background = triplet.data,
                MODE_G1 => glyph = BitmapGlyph::Mosaic(mosaic_pattern(triplet.data)),
                MODE_G0_NO_DIACRITIC => glyph = BitmapGlyph::Character(triplet.data),
                _ => {}
            }
        }
        *cell = normal(glyph, foreground, background);
        let to_mosaic = (MOSAIC_BLACK..=MOSAIC_WHITE).contains(&code);
        if to_mosaic || (ALPHA_BLACK..=ALPHA_WHITE).contains(&code) {
            if mosaic != to_mosaic {
                held = 0;
            }
            mosaic = to_mosaic;
            spacing_foreground = code & COLOUR_ATTRIBUTE_MASK;
            foreground = spacing_foreground;
        }
    }
    cells
}
