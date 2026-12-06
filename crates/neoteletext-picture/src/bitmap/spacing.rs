//! The Level 1 rule (EN 300 706 clause 12.2, Table 26; the script API's
//! section 5.7): one row of cells as Level 1 codes, where the colours are
//! the eight of CLUT 0 and every change is a spacing attribute in a cell
//! of its own.
//!
//! **The rule.** The row written is the one with the least colour error:
//! the sum, over the row's 240 sixels, of the squared 12-bit distance
//! between the colour asked and the colour drawn, a character that is not
//! drawn counting [`TEXT_MISSING`] and one drawn in other colours half a
//! cell of each difference. Between rows of equal error the one with fewer
//! attributes is written. So a colour change goes in a cell that is empty
//! where there is one (no error), and where there is none the row gives up
//! whatever costs least: a cell to the attribute, which under Hold Mosaics
//! repeats the mosaic before it, or cells drawn in the colours in force.
//!
//! **What a change costs** (Table 26). A row starts in white
//! alphanumerics on black, so any mosaic needs a colour code before it: a
//! row that is not black gives column 0 or a later black cell to it. A new
//! foreground is one cell (the colour code, set-after). A new background
//! is two (the colour code, then New Background, set-at) and a third to
//! take the foreground back; black is one (Black Background). Hold Mosaics
//! is one cell, where it is used. Black is never a foreground: codes 0/0
//! and 1/0 do nothing at Level 1, so a black sixel is background.
//!
//! **The worst case** is a row whose every cell asks for colours the cell
//! before cannot leave in force: no row of 40 cells holds 40 changes, so
//! about every other cell is given up, and the tests pin the counts.
//!
//! **The work** is fixed: for each of 40 cells, each of the [`STATES`]
//! states of the row (mode, hold, foreground, background) is relaxed over
//! the cell's glyph and the attributes, with no division and no allocation.
//! What does not depend on a state is worked out once a column: the glyph
//! of each mode and pair of colours, and an attribute's error with no
//! mosaic held; a state's held mosaic has its sixels counted once.
//! The held mosaic is not a state: each state keeps the one of its own best
//! row, so the row written is exact for what it shows, and is the best of
//! the rows this search visits rather than of every row there is.

use neoteletext_core::consts::{
    ALPHA_BLACK, BLACK_BACKGROUND, CLUT_ENTRIES, COLOUR_BLACK, COLOUR_PRIMARY_BITS, COLOUR_WHITE, COLUMNS,
    HOLD_MOSAICS, MOSAIC_BIT5, MOSAIC_BLACK, NEW_BACKGROUND, SPACE,
};

use super::cells::{Ask, FULL, Palette};
use crate::page::{SIXELS_PER_CELL, sextant_code};

/// States of a row: mosaics or alphanumerics, Hold Mosaics on or off, and
/// each foreground and background of the eight.
pub const STATES: usize = 2 * 2 * CLUT_ENTRIES * CLUT_ENTRIES;
/// A state's index is one byte in the path back.
const _: () = assert!(STATES - 1 == u8::MAX as usize);
const BACKGROUND_BITS: u32 = CLUT_ENTRIES.trailing_zeros();
const COLOUR_BITS: u32 = 2 * BACKGROUND_BITS;
const HOLD_BIT: usize = 1 << COLOUR_BITS;
const MOSAIC_BIT: usize = HOLD_BIT << 1;
const COLOUR_MASK: usize = CLUT_ENTRIES - 1;
/// The highest level of a primary of four bits.
const PRIMARY_MAX: u32 = (1 << COLOUR_PRIMARY_BITS) - 1;
/// The greatest squared distance between two colours: three primaries, each
/// from none to full.
const FARTHEST: u32 = 3 * PRIMARY_MAX * PRIMARY_MAX;
/// The error of a character that is not drawn: more than any six sixels
/// can be wrong by, so that text is kept before the sixels beside it.
pub const TEXT_MISSING: u32 = 8192;
const _: () = assert!(TEXT_MISSING > SIXELS_PER_CELL as u32 * FARTHEST);
/// A character in other colours counts as half its cell in each.
const TEXT_HALF: u32 = SIXELS_PER_CELL as u32 / 2;
/// A row's cost is its error shifted up, plus one for each attribute, so
/// that fewer attributes break a tie of error.
const ERROR_SHIFT: u32 = 6;
const _: () = assert!(COLUMNS < 1 << ERROR_SHIFT);
/// The cost of a state no row reaches.
const UNREACHED: u32 = u32::MAX;
// The dearest row is every character missing and every cell an attribute.
const _: () = assert!(((COLUMNS as u32 * TEXT_MISSING) << ERROR_SHIFT) + (COLUMNS as u32) < UNREACHED);
/// A row's start: white alphanumerics on black, release mosaics.
const START: usize = (COLOUR_WHITE as usize) << BACKGROUND_BITS | COLOUR_BLACK as usize;

/// A cell's ask in the terms of the search: the distance of each spacing
/// colour from what is asked.
enum Look {
    Sixels { to_background: [u32; CLUT_ENTRIES], to_foreground: [u32; CLUT_ENTRIES], pattern: u8 },
    Text { code: u8, to_ink: [u32; CLUT_ENTRIES], to_paper: [u32; CLUT_ENTRIES] },
}

impl Look {
    fn of(ask: &Ask, palette: &Palette) -> Self {
        match *ask {
            Ask::Sixels { background, foreground, pattern, .. } => Self::Sixels {
                to_background: palette.distances_to(background),
                to_foreground: palette.distances_to(foreground),
                pattern,
            },
            Ask::Text { code, ink, paper } => {
                Self::Text { code, to_ink: palette.distances_to(ink), to_paper: palette.distances_to(paper) }
            }
        }
    }

    /// The cell as a character or mosaic of its own in a state: its code,
    /// its error, and the mosaic it leaves held, if it is one.
    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "colours of three bits index tables of eight; counts of at most six sixels times distances of at most 675"
    )]
    fn glyph(&self, mosaic: bool, foreground: usize, background: usize) -> (u8, u32, Option<u8>) {
        match *self {
            Self::Sixels { to_background, to_foreground, pattern } => {
                let fore = (pattern & FULL).count_ones();
                let back = SIXELS_PER_CELL as u32 - fore;
                if !mosaic {
                    // Alphanumerics draw a space: every sixel the background.
                    return (SPACE, back * to_background[background] + fore * to_foreground[background], None);
                }
                // Each sixel in the nearer of the two colours in force; a
                // tie is background.
                let mut drawn = 0;
                let mut error = back * to_background[background];
                if to_background[foreground] < to_background[background] {
                    drawn |= !pattern & FULL;
                    error = back * to_background[foreground];
                }
                if to_foreground[foreground] < to_foreground[background] {
                    drawn |= pattern;
                    error += fore * to_foreground[foreground];
                } else {
                    error += fore * to_foreground[background];
                }
                (sextant_code(usize::from(drawn)), error, Some(drawn))
            }
            // A capital is a character in mosaics too (Table 26: codes
            // with bit 5 clear), and is never held.
            Self::Text { code, to_ink, to_paper } if !mosaic || code & MOSAIC_BIT5 == 0 => {
                (code, TEXT_HALF * to_ink[foreground] + TEXT_HALF * to_paper[background], None)
            }
            Self::Text { .. } => (SPACE, TEXT_MISSING, Some(0)),
        }
    }

    /// The error of the cell as an attribute's: the mosaic `held` in the
    /// colours in force.
    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "colours of three bits index tables of eight; counts of at most six sixels times distances of at most 675"
    )]
    fn attribute(&self, held: u8, foreground: usize, background: usize) -> u32 {
        match *self {
            Self::Sixels { to_background, to_foreground, pattern } => {
                let count = |sixels: u8| (sixels & FULL).count_ones();
                count(pattern & held) * to_foreground[foreground]
                    + count(pattern & !held) * to_foreground[background]
                    + count(!pattern & held) * to_background[foreground]
                    + count(!pattern & !held) * to_background[background]
            }
            Self::Text { .. } => TEXT_MISSING,
        }
    }
}

/// One column's look, worked out once for the column rather than once
/// for each of the [`STATES`] states that meet it: the glyph of every mode,
/// foreground and background, and what an attribute's cell costs in each
/// pair of colours with no mosaic held.
struct Column {
    /// [`Look::glyph`] for each mode, foreground and background, by
    /// [`Column::at`]: the code, the error, and the mosaic held (bit
    /// [`HOLDS`] set) or none.
    glyphs: [(u8, u32, u16); 2 * CLUT_ENTRIES * CLUT_ENTRIES],
    /// [`Look::attribute`] with nothing held, by background: with nothing
    /// held the foreground draws nothing, and with the two colours the
    /// same the held mosaic draws in the one colour, so this is also the
    /// cost of an attribute whose colours are both `background`.
    plain: [u32; CLUT_ENTRIES],
    look: Look,
}

/// The flag of a held mosaic in [`Column::glyphs`].
const HOLDS: u16 = 1 << u8::BITS;

impl Column {
    fn of(look: Look) -> Self {
        let mut glyphs = [(SPACE, 0, 0); 2 * CLUT_ENTRIES * CLUT_ENTRIES];
        for (index, glyph) in glyphs.iter_mut().enumerate() {
            let (code, error, holds) =
                look.glyph(index & MOSAIC_GLYPH != 0, index >> BACKGROUND_BITS & COLOUR_MASK, index & COLOUR_MASK);
            *glyph = (code, error, holds.map_or(0, |held| HOLDS | u16::from(held)));
        }
        let plain = core::array::from_fn(|background| look.attribute(0, background, background));
        Self { glyphs, plain, look }
    }

    /// The index of a mode, foreground and background in [`Column::glyphs`].
    const fn at(mosaic: bool, foreground: usize, background: usize) -> usize {
        (if mosaic { MOSAIC_GLYPH } else { 0 }) | foreground << BACKGROUND_BITS | background
    }
}

/// The mode's bit in [`Column::glyphs`]' index.
const MOSAIC_GLYPH: usize = 1 << COLOUR_BITS;

/// [`Look::attribute`] for one held mosaic: its sixels counted once, then
/// the cost in any two colours.
enum Held {
    Sixels { to_background: [u32; CLUT_ENTRIES], to_foreground: [u32; CLUT_ENTRIES], counts: [u32; 4] },
    Text,
}

impl Held {
    fn of(look: &Look, held: u8) -> Self {
        match *look {
            Look::Sixels { to_background, to_foreground, pattern } => {
                let count = |sixels: u8| (sixels & FULL).count_ones();
                Self::Sixels {
                    to_background,
                    to_foreground,
                    counts: [
                        count(pattern & held),
                        count(pattern & !held),
                        count(!pattern & held),
                        count(!pattern & !held),
                    ],
                }
            }
            Look::Text { .. } => Self::Text,
        }
    }

    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "colours of three bits index tables of eight; counts of at most six sixels times distances of at most 675"
    )]
    fn attribute(&self, foreground: usize, background: usize) -> u32 {
        match *self {
            Self::Sixels { to_background, to_foreground, counts: [on_held, on_not, off_held, off_not] } => {
                on_held * to_foreground[foreground]
                    + on_not * to_foreground[background]
                    + off_held * to_background[foreground]
                    + off_not * to_background[background]
            }
            Self::Text => TEXT_MISSING,
        }
    }
}

/// The search's front: each state's least cost and the mosaic held on the
/// row that has it.
struct Front {
    cost: [u32; STATES],
    held: [u8; STATES],
}

/// The codes of the least-error row for `asks`, whose colours are among the
/// eight.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "hold and held are the standard's own words; states below 256 index tables of 256 and columns below 40 tables of 40; costs are bounded by the assertion beside UNREACHED; one dynamic programme"
)]
pub fn encode(asks: &[Ask; COLUMNS], palette: &Palette) -> [u8; COLUMNS] {
    let mut codes = [SPACE; COLUMNS];
    // A black row is a row of spaces: what the search would find, found
    // without it.
    if asks.iter().all(|ask| matches!(ask, Ask::Sixels { colours, .. } if *colours == [COLOUR_BLACK; SIXELS_PER_CELL]))
    {
        return codes;
    }
    let last_text = asks.iter().rposition(|ask| matches!(ask, Ask::Text { .. }));
    let mut front = Front { cost: [UNREACHED; STATES], held: [0; STATES] };
    front.cost[START] = 0;
    let mut from = [[0u8; STATES]; COLUMNS];
    let mut written = [[SPACE; STATES]; COLUMNS];
    for (column, ask) in asks.iter().enumerate() {
        let look = Column::of(Look::of(ask, palette));
        // An alphanumeric colour is of use only before a character.
        let text_ahead = last_text.is_some_and(|last| column < last);
        let mut next = Front { cost: [UNREACHED; STATES], held: [0; STATES] };
        let (from, written) = (&mut from[column], &mut written[column]);
        let mut relax = |to: usize, cost: u32, held: u8, source: usize, code: u8| {
            if cost < next.cost[to] {
                next.cost[to] = cost;
                next.held[to] = held;
                from[to] = source as u8;
                written[to] = code;
            }
        };
        // The best state to leave by a colour code, for each mode, hold
        // and background: the code is set-after, so its cell shows the
        // colours before it.
        let mut leaving = [(UNREACHED, 0usize); STATES >> BACKGROUND_BITS];
        for state in 0..STATES {
            let cost = front.cost[state];
            if cost == UNREACHED {
                continue;
            }
            let (mosaic, hold) = (state & MOSAIC_BIT != 0, state & HOLD_BIT != 0);
            let (foreground, background) = (state >> BACKGROUND_BITS & COLOUR_MASK, state & COLOUR_MASK);
            let held = front.held[state];
            let shown = if mosaic && hold { held } else { 0 };
            let charge = |error: u32| cost + (error << ERROR_SHIFT) + 1;
            // What an attribute's cell shows in colours of its own: the
            // mosaic in force, held or none.
            let showing = (shown != 0).then(|| Held::of(&look.look, shown));
            let attribute = |foreground: usize, background: usize| match &showing {
                Some(showing) => showing.attribute(foreground, background),
                None => look.plain[background],
            };
            let (code, error, holds) = look.glyphs[Column::at(mosaic, foreground, background)];
            relax(
                state,
                cost + (error << ERROR_SHIFT),
                if holds & HOLDS != 0 { holds as u8 } else { held },
                state,
                code,
            );
            if !hold {
                // Set-at: its own cell already repeats the held mosaic.
                let error = if mosaic && held != 0 {
                    Held::of(&look.look, held).attribute(foreground, background)
                } else {
                    look.plain[background]
                };
                relax(state | HOLD_BIT, charge(error), held, state, HOLD_MOSAICS);
            }
            if background != usize::from(COLOUR_BLACK) {
                let to = state & !COLOUR_MASK;
                relax(to, charge(attribute(foreground, usize::from(COLOUR_BLACK))), held, state, BLACK_BACKGROUND);
            }
            if background != foreground {
                let to = state & !COLOUR_MASK | foreground;
                // Both colours the foreground: whatever is held draws in it.
                relax(to, charge(look.plain[foreground]), held, state, NEW_BACKGROUND);
            }
            let group = (state >> COLOUR_BITS) << BACKGROUND_BITS | background;
            let leave = charge(attribute(foreground, background));
            if leave < leaving[group].0 {
                leaving[group] = (leave, state);
            }
        }
        for (group, &(cost, source)) in leaving.iter().enumerate() {
            if cost == UNREACHED {
                continue;
            }
            let was_mosaic = source & MOSAIC_BIT != 0;
            let rest = source & HOLD_BIT | group & COLOUR_MASK;
            for colour in 1..CLUT_ENTRIES {
                // A change of mode forgets the held mosaic.
                let held = if was_mosaic { front.held[source] } else { 0 };
                relax(MOSAIC_BIT | rest | colour << BACKGROUND_BITS, cost, held, source, MOSAIC_BLACK + colour as u8);
                if text_ahead {
                    relax(rest | colour << BACKGROUND_BITS, cost, 0, source, ALPHA_BLACK + colour as u8);
                }
            }
        }
        front = next;
    }
    let mut state = 0;
    for candidate in 1..STATES {
        if front.cost[candidate] < front.cost[state] {
            state = candidate;
        }
    }
    for column in (0..COLUMNS).rev() {
        codes[column] = written[column][state];
        state = usize::from(from[column][state]);
    }
    codes
}
