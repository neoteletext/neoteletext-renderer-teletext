//! The teletext sixel bitmap (the script API's section 5.7, DEC-7245; work
//! package T3, TODO-7297): the cell rule, the Level 1 rule and what it
//! gives up when a row has more colour changes than cells for them, the
//! rule of Levels 2.5 and 3.5 and its triplet budget, text cells, frame
//! differences, and every frame as the core's own receiver draws it.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good, indexing into data it built to a known size and arithmetic and casts on small values it chose, where an overflow would also fail it"
)]

use std::time::{Duration, Instant};

use neoteletext_core::config::PresentationLevel;
use neoteletext_core::consts::{
    ALPHA_WHITE, ATTRIBUTE_LAST, BLACK_BACKGROUND, COLOUR_MAP_DEFAULTS, COLUMNS, HOLD_MOSAICS, MODE_BACKGROUND_COLOUR,
    MODE_FOREGROUND_COLOUR, MODE_G0_NO_DIACRITIC, MODE_G1, MOSAIC_BLACK, NEW_BACKGROUND, PRESENTATION_TICKS_PER_SECOND,
    SPACE,
};
use neoteletext_picture::Level;
use neoteletext_picture::bitmap::{
    BITMAP_CELLS, BITMAP_FIRST_ROW, BITMAP_HEIGHT, BITMAP_LAST_ROW, BITMAP_MAX_TRIPLETS, BITMAP_ROW_ADDRESS_TRIPLETS,
    BITMAP_ROWS, BITMAP_SIXELS, BITMAP_WIDTH, BitmapCell, BitmapError, BitmapFrame, BitmapGlyph, BitmapInput,
    BitmapText, Presented, is_bitmap_colour, present,
};

mod bitmap_support;
mod common;
use bitmap_support::{ACROSS, Canvas, DOWN, differences};

const BLACK: u8 = 0;
const RED: u8 = 1;
const GREEN: u8 = 2;
const YELLOW: u8 = 3;
const BLUE: u8 = 4;
const WHITE: u8 = 7;
/// Two defined entries of the default Colour Map (EN 300 706 Table 30):
/// CLUT 2 entry 1, 0xF70, an orange nearest red of the eight (49 from
/// 0xF00, 64 from 0xFF0); and CLUT 3 entry 4, 0x77F, a light blue nearest
/// blue (98 from 0x00F, 128 from 0xFFF).
const ORANGE: u8 = 17;
const LIGHT_BLUE: u8 = 28;
/// Every triplet the page has.
const ALL: usize = BITMAP_MAX_TRIPLETS;
/// A mosaic of each kind used below: bit k is sixel k.
const LEFT: u8 = 0b01_0101;
const TOP: u8 = 0b00_0011;
const DOT: u8 = 0b00_0001;

/// The frame of `canvas` at `level` from a blank page, and what changed.
fn shown(canvas: &Canvas, level: Level, triplets: usize) -> (BitmapFrame, Presented) {
    let mut frame = BitmapFrame::BLANK;
    let presented = canvas.present(level, triplets, &mut frame);
    (frame, presented)
}

/// The attribute codes of a row with their columns.
fn attributes(frame: &BitmapFrame, row: usize) -> Vec<(usize, u8)> {
    frame.row(row).unwrap().iter().copied().enumerate().filter(|&(_, code)| code <= ATTRIBUTE_LAST).collect()
}

/// The cells of `row` that do not show the sixels of `canvas`.
fn lost(canvas: &Canvas, frame: &BitmapFrame, row: usize) -> Vec<usize> {
    (0..COLUMNS)
        .filter(|&column| {
            (0..6).any(|k| {
                let (x, y) = (column * ACROSS + k % ACROSS, (row - BITMAP_FIRST_ROW) * DOWN + k / ACROSS);
                frame.sixel(x, y) != Some(canvas.sixels[y * BITMAP_WIDTH + x])
            })
        })
        .collect()
}

fn graphics(colour: u8) -> u8 {
    MOSAIC_BLACK + colour
}

/// Section 5.7 and section 12: the bitmap is 80 by 69 sixels over rows 1
/// to 23, and a sixel's colour is 0 to 7 or 16 to 31.
#[test]
fn the_bitmap_is_80_by_69_over_rows_1_to_23() {
    assert_eq!((BITMAP_WIDTH, BITMAP_HEIGHT, BITMAP_ROWS), (80, 69, 23));
    assert_eq!((BITMAP_FIRST_ROW, BITMAP_LAST_ROW), (1, 23));
    assert_eq!((BITMAP_SIXELS, BITMAP_CELLS), (80 * 69, 23 * 40));
    let colours: Vec<u8> = (0..=u8::MAX).filter(|&colour| is_bitmap_colour(colour)).collect();
    assert_eq!(colours, (0..8).chain(16..32).collect::<Vec<u8>>());
}

/// Section 5.7, all input untrusted: rows outside 1 to 23, a colour that is
/// no sixel's and a text cell that is no character are refused, the frame
/// unchanged; what is outside the rows owned is not read.
#[test]
fn a_bad_input_is_refused_and_changes_nothing() {
    let mut canvas = Canvas::new();
    canvas.mosaic(2, 3, LEFT, RED, BLACK);
    let (before, _) = shown(&canvas, Level::One, 0);
    let mut frame = before.clone();
    for (first, last) in [(0, 23), (1, 24), (5, 4), (usize::MAX, usize::MAX)] {
        let input = BitmapInput { first_row: first, last_row: last, ..canvas.input(Level::One, 0) };
        assert_eq!(present(&input, &mut frame), Err(BitmapError::Rows { first, last }));
    }
    for colour in [8, 15, 32, 255] {
        let mut bad = Canvas::new();
        bad.set(79, 68, colour);
        assert_eq!(present(&bad.input(Level::One, 0), &mut frame), Err(BitmapError::Colour { x: 79, y: 68, colour }));
        // Row 23 is not owned, so its sixel is not read.
        let input = BitmapInput { last_row: 22, ..bad.input(Level::One, 0) };
        assert!(present(&input, &mut frame.clone()).is_ok());
    }
    for text in [
        BitmapText { code: 0x1F, ink: WHITE, paper: BLACK },
        BitmapText { code: 0x80, ink: WHITE, paper: BLACK },
        BitmapText { code: b'a', ink: 8, paper: BLACK },
        BitmapText { code: b'a', ink: WHITE, paper: 32 },
    ] {
        let mut bad = Canvas::new();
        bad.text[39] = text;
        assert_eq!(present(&bad.input(Level::One, 0), &mut frame), Err(BitmapError::Text { row: 1, column: 39 }));
    }
    assert_eq!(frame, before);
}

/// Section 5.7 "The colour rule": the commonest colour of a cell's six
/// sixels is the background and the next the foreground; a tie goes to the
/// lower entry. Read at Level 2.5, where no attribute cell intervenes: the
/// frame's cell is in its one form, the higher entry the foreground.
#[test]
fn the_cell_rule_takes_the_two_commonest_colours() {
    let mut canvas = Canvas::new();
    // Four red and two green: red behind, green in front.
    canvas.cell(1, 5, [RED, RED, GREEN, RED, GREEN, RED]);
    // Three each: the lower entry, red, is the background.
    canvas.cell(1, 7, [GREEN, RED, GREEN, RED, GREEN, RED]);
    // One colour: no foreground.
    canvas.cell(1, 9, [BLUE; 6]);
    // A tie for second between green and blue: green, the lower.
    canvas.cell(1, 11, [RED, RED, RED, RED, BLUE, GREEN]);
    let (frame, presented) = shown(&canvas, Level::TwoPointFive, ALL);
    let cell = |column| frame.cell(1, column).unwrap();
    assert_eq!(cell(5), BitmapCell { glyph: BitmapGlyph::Mosaic(0b01_0100), foreground: GREEN, background: RED });
    assert_eq!(cell(7), BitmapCell { glyph: BitmapGlyph::Mosaic(0b01_0101), foreground: GREEN, background: RED });
    assert_eq!(cell(9), BitmapCell { glyph: BitmapGlyph::Mosaic(0), foreground: BLUE, background: BLUE });
    // Blue (0x00F) is as far from green (0x0F0) as from red (0xF00): a tie
    // of distance is background.
    assert_eq!(cell(11), BitmapCell { glyph: BitmapGlyph::Mosaic(0b10_0000), foreground: GREEN, background: RED });
    assert_eq!(presented.lossy, 1, "only the cell of three colours");
    assert_eq!(lost(&canvas, &frame, 1), [11]);
}

/// Section 5.7 "The colour rule": a sixel of a third colour is drawn in
/// whichever of the cell's two is nearer in squared 12-bit distance, and
/// the cell is counted lossy.
#[test]
fn a_third_colour_is_drawn_in_the_nearer_of_the_two() {
    let mut canvas = Canvas::new();
    // Black behind, white in front; light blue (0x77F) is nearer white
    // (64 + 64) than black (49 + 49 + 225), and red (0xF00) nearer black
    // (225) than white (450).
    canvas.cell(1, 5, [BLACK, BLACK, BLACK, WHITE, WHITE, LIGHT_BLUE]);
    canvas.cell(1, 7, [BLACK, BLACK, BLACK, WHITE, WHITE, RED]);
    let (frame, presented) = shown(&canvas, Level::TwoPointFive, ALL);
    assert_eq!(frame.sixel(11, 2), Some(WHITE));
    assert_eq!(frame.sixel(15, 2), Some(BLACK));
    assert_eq!(presented.lossy, 2);
}

/// Section 5.7: a black bitmap is a page of spaces, at every level, and
/// showing it again changes nothing.
#[test]
fn a_black_bitmap_is_spaces_and_changes_nothing() {
    for level in [Level::One, Level::OnePointFive, Level::TwoPointFive, Level::ThreePointFive] {
        let (frame, presented) = shown(&Canvas::new(), level, ALL);
        assert_eq!(frame, BitmapFrame::BLANK);
        assert_eq!(presented, Presented::default());
    }
}

/// Section 5.7 "At levels 10 and 15": the mosaic colour is placed in a
/// cell before the first that needs it when one is empty, and nothing is
/// lost.
#[test]
fn level_1_puts_a_colour_code_in_an_empty_cell() {
    let mut canvas = Canvas::new();
    for column in 5..10 {
        canvas.mosaic(1, column, LEFT + column as u8 % 2, RED, BLACK);
    }
    let (frame, presented) = shown(&canvas, Level::One, 0);
    let codes = attributes(&frame, 1);
    assert_eq!(codes.len(), 1, "{codes:?}");
    assert!(codes[0].0 < 5 && codes[0].1 == graphics(RED), "{codes:?}");
    assert_eq!(presented.lossy, 0);
    assert_eq!((presented.rows, presented.cells, presented.triplets), (1 << 1, 5, 0));
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
}

/// Section 5.7 "At levels 10 and 15": with no empty cell before it the
/// colour goes in the cell itself, which loses its sixels. A row that is
/// not black always gives up a cell to its first colour code: here
/// column 0.
#[test]
fn level_1_gives_up_column_0_when_the_row_is_full() {
    let mut canvas = Canvas::new();
    for column in 0..COLUMNS {
        canvas.mosaic(1, column, LEFT + column as u8 % 2, GREEN, BLACK);
    }
    let (frame, presented) = shown(&canvas, Level::One, 0);
    assert_eq!(attributes(&frame, 1), [(0, graphics(GREEN))]);
    assert_eq!(lost(&canvas, &frame, 1), [0]);
    assert_eq!(presented.lossy, 1);
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
}

/// Section 5.7 "At levels 10 and 15": a change of foreground costs one
/// cell. With an empty cell between two colours nothing is lost; with none,
/// one cell is.
#[test]
fn level_1_a_foreground_change_costs_one_cell() {
    let row = |gap: bool| {
        let mut canvas = Canvas::new();
        for column in 5..10 {
            canvas.mosaic(1, column, LEFT + column as u8 % 2, RED, BLACK);
        }
        for column in 10 + usize::from(gap)..16 {
            canvas.mosaic(1, column, TOP + column as u8 % 2, GREEN, BLACK);
        }
        canvas
    };
    let (frame, presented) = shown(&row(true), Level::One, 0);
    assert_eq!(presented.lossy, 0);
    assert!(attributes(&frame, 1).contains(&(10, graphics(GREEN))), "{:?}", attributes(&frame, 1));
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
    let canvas = row(false);
    let (frame, presented) = shown(&canvas, Level::One, 0);
    assert_eq!(presented.lossy, 1);
    let lost = lost(&canvas, &frame, 1);
    assert!(lost == [9] || lost == [10], "{lost:?}");
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
}

/// Section 5.7 "At levels 10 and 15": each row may use Hold Mosaics so
/// that an attribute cell repeats the last mosaic. Two solid bars that
/// touch lose nothing: the colour code between them shows the bar before
/// it again.
#[test]
fn level_1_hold_mosaics_repeats_the_mosaic_in_an_attribute_cell() {
    let mut canvas = Canvas::new();
    for column in 5..10 {
        canvas.cell(1, column, [RED; 6]);
        canvas.cell(1, column + 5, [GREEN; 6]);
    }
    let (frame, presented) = shown(&canvas, Level::One, 0);
    assert_eq!(presented.lossy, 0, "{:?}", attributes(&frame, 1));
    assert!(attributes(&frame, 1).iter().any(|&(_, code)| code == HOLD_MOSAICS));
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
}

/// Section 5.7 "At levels 10 and 15": a background change costs two cells,
/// the colour code and New Background. Where the two cells before the
/// first mosaic on the new background are plain in that colour nothing is
/// lost; where they are not, two cells are. Black Background, one cell,
/// ends it in the first black cell after.
#[test]
fn level_1_a_background_change_costs_two_cells() {
    let row = |lead: bool| {
        let mut canvas = Canvas::new();
        for column in 8..10 {
            canvas.cell(1, column, [if lead { BLUE } else { BLACK }; 6]);
        }
        for column in 10..20 {
            canvas.mosaic(1, column, DOT << (column % 5), RED, BLUE);
        }
        canvas
    };
    let (frame, presented) = shown(&row(true), Level::One, 0);
    let codes = attributes(&frame, 1);
    assert_eq!(presented.lossy, 0, "{codes:?}");
    assert!(codes.contains(&(8, NEW_BACKGROUND)) && codes.contains(&(9, graphics(RED))), "{codes:?}");
    assert!(codes.contains(&(20, BLACK_BACKGROUND)), "{codes:?}");
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
    let canvas = row(false);
    let (frame, presented) = shown(&canvas, Level::One, 0);
    println!("background change with no lead: lost {:?}, {:?}", lost(&canvas, &frame, 1), attributes(&frame, 1));
    assert_eq!(presented.lossy, 2);
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
}

/// Section 5.7 "At levels 10 and 15", the worst cases: rows that ask for a
/// change of colour at every cell, which no row of 40 cells has the cells
/// for. The rule gives up the cells that cost least; the counts are pinned
/// and printed.
#[test]
fn level_1_worst_cases_lose_a_stated_number_of_cells() {
    // Every cell a block of the next of the seven colours.
    let mut blocks = Canvas::new();
    // Every cell a different mosaic in the next colour, on black.
    let mut shapes = Canvas::new();
    // Every cell two colours, neither of them the cell before's.
    let mut pairs = Canvas::new();
    for column in 0..COLUMNS {
        let colour = 1 + column as u8 % 7;
        blocks.cell(1, column, [colour; 6]);
        shapes.mosaic(1, column, 1 + column as u8, colour, BLACK);
        pairs.mosaic(1, column, 1 + column as u8, colour, 1 + (column as u8 + 3) % 7);
    }
    let mut counts = Vec::new();
    for (name, canvas) in [("blocks", &blocks), ("shapes", &shapes), ("pairs", &pairs)] {
        let (frame, presented) = shown(canvas, Level::One, 0);
        assert_eq!(presented.lossy, lost(canvas, &frame, 1).len());
        assert_eq!(differences(&frame, PresentationLevel::Level1), []);
        println!(
            "worst case {name}: {} of {COLUMNS} cells lost, {} attributes",
            presented.lossy,
            attributes(&frame, 1).len()
        );
        counts.push(presented.lossy);
    }
    assert_eq!(counts, WORST_CASES);
}
/// The cells each worst case loses, measured on 22 November 2026. Blocks
/// lose few: a block is a full mosaic or an empty one, so two colours are
/// in force at once and Hold Mosaics repeats a block in an attribute's
/// cell. Shapes lose more than the every other cell a count would give
/// up, because the rule weighs colour error, not cells: a shape drawn in
/// the colour in force keeps its shape. Pairs lose all but one: a new
/// background at every cell is three attributes a cell.
const WORST_CASES: [usize; 3] = [3, 27, 39];

/// Section 5.7 "At levels 10 and 15": only the eight colours exist, and a
/// defined entry is drawn in the nearest of them. That is not counted
/// lossy: lossy is what the row's cells cost.
#[test]
fn level_1_draws_a_defined_entry_in_the_nearest_of_the_eight() {
    let mut canvas = Canvas::new();
    canvas.mosaic(1, 5, LEFT, ORANGE, BLACK);
    canvas.mosaic(1, 7, LEFT, LIGHT_BLUE, BLACK);
    let (frame, presented) = shown(&canvas, Level::OnePointFive, 0);
    assert_eq!(frame.cell(1, 5).unwrap().foreground, RED);
    assert_eq!(frame.cell(1, 7).unwrap().foreground, BLUE);
    assert_eq!(presented.lossy, 0);
    assert_eq!(differences(&frame, PresentationLevel::Level15), []);
}

/// Section 5.7 `text`: a reserved cell shows its character. At Level 1 the
/// row changes to alphanumerics in the cell before and back to mosaics
/// after, each in an empty cell here, so nothing is lost; capitals need no
/// change, being characters in mosaics too (EN 300 706 Table 26).
#[test]
fn level_1_text_cells_show_their_characters() {
    let mut canvas = Canvas::new();
    canvas.mosaic(1, 2, LEFT, RED, BLACK);
    canvas.write(1, 5, "score", WHITE, BLACK);
    canvas.mosaic(1, 12, LEFT, RED, BLACK);
    canvas.mosaic(2, 2, LEFT, RED, BLACK);
    canvas.write(2, 3, "HI", RED, BLACK);
    canvas.mosaic(2, 5, TOP, RED, BLACK);
    let (frame, presented) = shown(&canvas, Level::One, 0);
    assert_eq!(presented.lossy, 0, "{:?} {:?}", attributes(&frame, 1), attributes(&frame, 2));
    assert_eq!(&frame.row(1).unwrap()[5..10], b"score");
    assert!(attributes(&frame, 1).iter().any(|&(column, code)| column < 5 && code == ALPHA_WHITE));
    assert_eq!(
        frame.cell(1, 5).unwrap(),
        BitmapCell { glyph: BitmapGlyph::Character(b's'), foreground: WHITE, background: BLACK }
    );
    assert_eq!(&frame.row(2).unwrap()[3..5], b"HI");
    assert_eq!(attributes(&frame, 2).len(), 1, "capitals are drawn through the mosaics");
    assert_eq!(differences(&frame, PresentationLevel::Level1), []);
}

/// Section 5.7 "At levels 25 and 35": the two colours are set by X/26
/// foreground and background triplets, only where they differ from the
/// colours in force, so every cell shows its own colours, defined entries
/// included, and column 0 its mosaic.
#[test]
fn level_25_sets_colours_by_triplets_and_loses_nothing() {
    let mut canvas = Canvas::new();
    for column in 0..COLUMNS {
        let ink = [RED, ORANGE, LIGHT_BLUE, GREEN][column / 10];
        canvas.mosaic(1, column, 1 + column as u8, ink, if column < 20 { BLACK } else { BLUE });
    }
    let (frame, presented) = shown(&canvas, Level::TwoPointFive, ALL);
    assert_eq!(presented.lossy, 0);
    assert_eq!(lost(&canvas, &frame, 1), [] as [usize; 0]);
    let triplets: Vec<(u8, u8, u8)> = frame.triplets().iter().map(|t| (t.column, t.mode, t.data)).collect();
    // Column 0 is white on black by the row's start: its foreground, then
    // its mosaic. The row's colour code is red, so column 1 needs nothing.
    assert_eq!(
        triplets,
        [
            (0, MODE_FOREGROUND_COLOUR, RED),
            (0, MODE_G1, frame.row(1).unwrap()[1] - 1),
            (10, MODE_FOREGROUND_COLOUR, ORANGE),
            (20, MODE_FOREGROUND_COLOUR, LIGHT_BLUE),
            (20, MODE_BACKGROUND_COLOUR, BLUE),
            (30, MODE_FOREGROUND_COLOUR, GREEN),
        ]
    );
    assert!(frame.triplets().iter().all(|triplet| triplet.row == 1));
    assert_eq!(frame.row(1).unwrap()[0], graphics(RED));
    assert_eq!(presented.triplets, triplets.len() + BITMAP_ROW_ADDRESS_TRIPLETS);
    assert!(presented.enhancement);
    assert_eq!(differences(&frame, PresentationLevel::Level25), []);
    assert_eq!(differences(&frame, PresentationLevel::Level35), []);
}

/// Section 5.7 "At levels 25 and 35": triplets are written "only where
/// they differ from the row's Level 1 state". A row the Level 1 rule draws
/// exactly spends none.
#[test]
fn level_25_spends_no_triplet_on_what_level_1_shows() {
    let mut canvas = Canvas::new();
    for column in 5..10 {
        canvas.mosaic(1, column, LEFT + column as u8 % 2, RED, BLACK);
        canvas.cell(2, column, [RED; 6]);
        canvas.cell(2, column + 5, [GREEN; 6]);
    }
    let (frame, presented) = shown(&canvas, Level::TwoPointFive, ALL);
    assert_eq!((presented.lossy, presented.triplets), (0, 0));
    assert_eq!(frame.triplets(), []);
    assert!(!presented.enhancement);
    assert_eq!(differences(&frame, PresentationLevel::Level25), []);
}

/// Section 5.7 "At levels 25 and 35": "when the triplets run out the
/// remaining cells take the Level 1 rule and are counted lossy if that
/// changes them". Rows are served from the top; a row whose triplets do
/// not fit in what is left is written by the Level 1 rule, whole, and a
/// later row that does fit still has its triplets.
#[test]
fn level_25_rows_take_the_level_1_rule_when_the_triplets_run_out() {
    let mut canvas = Canvas::new();
    for column in 0..COLUMNS {
        // Rows 1 and 2 need a triplet at every cell; row 3 needs three:
        // column 0's foreground and mosaic, and column 1's foreground,
        // since no colour code names a defined entry.
        canvas.mosaic(1, column, 1 + column as u8, 16 + column as u8 % 16, BLACK);
        canvas.mosaic(2, column, 1 + column as u8, 16 + column as u8 % 16, BLACK);
        canvas.mosaic(3, column, 1 + column as u8, ORANGE, BLACK);
    }
    let (all, presented) = shown(&canvas, Level::TwoPointFive, ALL);
    assert_eq!(presented.lossy, 0);
    let row_cost = |frame: &BitmapFrame, row: u8| frame.triplets().iter().filter(|triplet| triplet.row == row).count();
    let (first, third) =
        (row_cost(&all, 1) + BITMAP_ROW_ADDRESS_TRIPLETS, row_cost(&all, 3) + BITMAP_ROW_ADDRESS_TRIPLETS);
    assert_eq!((first, third), (42, 4));
    // Room for row 1 and row 3, not for row 2 between them.
    let (frame, presented) = shown(&canvas, Level::TwoPointFive, first + third);
    assert_eq!(presented.triplets, first + third);
    assert_eq!((row_cost(&frame, 1), row_cost(&frame, 2), row_cost(&frame, 3)), (first - 1, 0, third - 1));
    assert_eq!(lost(&canvas, &frame, 1), [] as [usize; 0]);
    assert_eq!(lost(&canvas, &frame, 3), [] as [usize; 0]);
    // Row 2 is the Level 1 row: the eight colours, column 0 given up.
    let (level_1, _) = shown(&canvas, Level::One, 0);
    assert_eq!(frame.row(2), level_1.row(2));
    assert_eq!(presented.lossy, lost(&canvas, &frame, 2).len());
    assert_eq!(presented.lossy, COLUMNS, "every cell asks for a defined entry");
    assert_eq!(differences(&frame, PresentationLevel::Level25), []);
    // No triplets at all: every row by the Level 1 rule.
    let (frame, presented) = shown(&canvas, Level::ThreePointFive, 0);
    assert_eq!((presented.triplets, frame.triplets().len()), (0, 0));
    assert_eq!([frame.row(1), frame.row(2), frame.row(3)], [level_1.row(1), level_1.row(2), level_1.row(3)]);
    // More than the page has is taken as what it has.
    assert_eq!(shown(&canvas, Level::TwoPointFive, usize::MAX).0, all);
}

/// Section 5.7 `text` at Levels 2.5 and 3.5: a character is an X/26 G0
/// character triplet over the row's mosaics, a capital the row's own code,
/// each in its own ink and paper.
#[test]
fn level_25_text_cells_show_their_characters() {
    let mut canvas = Canvas::new();
    for column in 0..COLUMNS {
        canvas.mosaic(1, column, 1 + column as u8, ORANGE, BLUE);
    }
    canvas.write(1, 0, "a", WHITE, RED);
    canvas.write(1, 10, "Go", LIGHT_BLUE, BLACK);
    let (frame, presented) = shown(&canvas, Level::TwoPointFive, ALL);
    assert_eq!(presented.lossy, 0);
    let cell = |column| frame.cell(1, column).unwrap();
    assert_eq!(cell(0), BitmapCell { glyph: BitmapGlyph::Character(b'a'), foreground: WHITE, background: RED });
    assert_eq!(cell(10), BitmapCell { glyph: BitmapGlyph::Character(b'G'), foreground: LIGHT_BLUE, background: BLACK });
    assert_eq!(cell(11), BitmapCell { glyph: BitmapGlyph::Character(b'o'), foreground: LIGHT_BLUE, background: BLACK });
    assert_eq!(&frame.row(1).unwrap()[10..12], [b'G', SPACE]);
    let characters: Vec<(u8, u8)> =
        frame.triplets().iter().filter(|t| t.mode == MODE_G0_NO_DIACRITIC).map(|t| (t.column, t.data)).collect();
    assert_eq!(characters, [(0, b'a'), (11, b'o')]);
    assert_eq!(differences(&frame, PresentationLevel::Level25), []);
}

/// Section 5.7 `present`: "compares with what is shown, sends only the
/// rows that changed, and returns the cells changed". The frame is the
/// same whatever was shown before.
#[test]
fn only_what_differs_from_the_frame_before_is_reported() {
    let mut canvas = Canvas::new();
    for row in [3, 9, 20] {
        for column in 5..30 {
            canvas.mosaic(row, column, 1 + column as u8, GREEN, BLACK);
        }
    }
    let mut frame = BitmapFrame::BLANK;
    let first = canvas.present(Level::One, 0, &mut frame);
    assert_eq!(first.rows, 1 << 3 | 1 << 9 | 1 << 20);
    assert_eq!(first.cells, 3 * 25);
    // The same bitmap again: nothing.
    assert_eq!(canvas.present(Level::One, 0, &mut frame), Presented { lossy: first.lossy, ..Presented::default() });
    // One sixel: one row, one cell.
    canvas.set(20, (9 - BITMAP_FIRST_ROW) * DOWN, RED - RED);
    let second = canvas.present(Level::One, 0, &mut frame);
    assert_eq!((second.rows, second.cells, second.enhancement), (1 << 9, 1, false));
    assert_eq!(frame, shown(&canvas, Level::One, 0).0, "the frame does not depend on the one before");
    // At Level 2.5 a change of colour alone changes triplets and no row.
    let mut frame = BitmapFrame::BLANK;
    for column in 5..30 {
        canvas.mosaic(3, column, 1 + column as u8, ORANGE, BLACK);
    }
    canvas.present(Level::TwoPointFive, ALL, &mut frame);
    for column in 5..30 {
        canvas.mosaic(3, column, 1 + column as u8, LIGHT_BLUE, BLACK);
    }
    let recoloured = canvas.present(Level::TwoPointFive, ALL, &mut frame);
    assert_eq!((recoloured.rows, recoloured.cells, recoloured.enhancement), (0, 25, true));
}

/// Section 5.7 `rows`: only the rows the bitmap owns are read, written or
/// reported, and a row the caller has cleared is forgotten by `reset_row`.
#[test]
fn rows_the_bitmap_does_not_own_are_left_alone() {
    let mut canvas = Canvas::new();
    for row in BITMAP_FIRST_ROW..=BITMAP_LAST_ROW {
        canvas.mosaic(row, 5, LEFT, ORANGE, BLACK);
    }
    let mut frame = BitmapFrame::BLANK;
    let input = BitmapInput { first_row: 4, last_row: 6, ..canvas.input(Level::TwoPointFive, ALL) };
    let presented = present(&input, &mut frame).unwrap();
    assert_eq!((presented.rows, presented.cells), (1 << 4 | 1 << 5 | 1 << 6, 3));
    assert_eq!(frame.row(3), BitmapFrame::BLANK.row(3));
    assert_eq!(frame.row(7), BitmapFrame::BLANK.row(7));
    assert_eq!(frame.triplets().iter().map(|triplet| triplet.row).collect::<Vec<u8>>(), [4, 5, 6]);
    assert_eq!((frame.row(0), frame.row(24), frame.cell(1, 40)), (None, None, None));
    frame.reset_row(5);
    assert_eq!(frame.row(5), BitmapFrame::BLANK.row(5));
    assert_eq!(frame.triplets().iter().map(|triplet| triplet.row).collect::<Vec<u8>>(), [4, 6]);
    let again = present(&input, &mut frame).unwrap();
    assert_eq!((again.rows, again.cells, again.enhancement), (1 << 5, 1, true));
}

/// A frame of an animation with something in every cell: bands of colour
/// that move a sixel a frame, defined entries among them when `defined`,
/// and a line of text.
fn animation(tick: usize, defined: bool) -> Canvas {
    let mut canvas = Canvas::new();
    for y in 0..BITMAP_HEIGHT {
        for x in 0..BITMAP_WIDTH {
            let band = ((x + tick) / 7 + (y + 2 * tick) / 5) % 11;
            let wave = (x * x + y * 3 + tick * 5) % 13;
            let colour = if wave < 4 { band % 8 } else { (band + wave / 6) % 8 };
            canvas.set(x, y, if defined && colour == 5 { 16 + ((x / 9 + tick) % 16) as u8 } else { colour as u8 });
        }
    }
    canvas.write(1 + tick % 23, 3, "Score 0123 LIVES", YELLOW, BLUE);
    canvas
}

/// REQ-2335's check, for the bitmap: at each level the core's own receiver
/// draws every sixel of every frame of an animation in the colour the
/// frame says, text cells in their two colours; so `lossy`, counted from
/// the frame, is what a viewer loses.
#[test]
fn every_frame_draws_as_the_frame_says() {
    for (level, receiver, triplets) in [
        (Level::One, PresentationLevel::Level1, 0),
        (Level::OnePointFive, PresentationLevel::Level15, 0),
        (Level::TwoPointFive, PresentationLevel::Level25, ALL),
        (Level::TwoPointFive, PresentationLevel::Level25, 60),
        (Level::ThreePointFive, PresentationLevel::Level35, ALL),
    ] {
        let mut frame = BitmapFrame::BLANK;
        for tick in 0..6 {
            let presented = animation(tick * 5, level.is_enhanced()).present(level, triplets, &mut frame);
            assert!(presented.triplets <= triplets);
            let wrong = differences(&frame, receiver);
            assert!(wrong.is_empty(), "{level:?} tick {tick}: {} sixels differ, first {:?}", wrong.len(), &wrong[..1]);
        }
    }
}

/// The negative control of the round trip: a frame whose row is changed
/// behind its back is caught, so the comparison above can fail.
#[test]
fn a_changed_row_is_caught() {
    let (frame, _) = shown(&animation(0, false), Level::One, 0);
    let mut other = BitmapFrame::BLANK;
    animation(1, false).present(Level::One, 0, &mut other);
    let file = bitmap_support::page_file(&frame);
    let swapped = bitmap_support::page_file(&other);
    assert_ne!(file, swapped);
    assert_ne!(
        bitmap_support::received(&frame, PresentationLevel::Level1),
        bitmap_support::received(&other, PresentationLevel::Level1)
    );
}

/// DEC-7245 "when to reconsider" and TODO-7297 step 4: the cost of a
/// present on a full-page animation at the 60-tick clock, every cell of
/// every row changing every frame, which is the most work a present does.
/// Printed; in an optimised build a present must leave three quarters of a
/// tick to the rest of the step.
#[test]
fn a_full_page_animation_presents_within_a_quarter_of_a_tick() {
    const FRAMES: usize = 120;
    let tick = Duration::from_secs(1) / PRESENTATION_TICKS_PER_SECOND;
    let budget = tick / 4;
    for (name, level, triplets, defined) in [
        ("Level 1", Level::One, 0, false),
        ("Level 2.5", Level::TwoPointFive, ALL, true),
        ("Level 2.5, no triplets left", Level::TwoPointFive, 0, true),
    ] {
        let frames: Vec<Canvas> = (0..FRAMES).map(|tick| animation(tick, defined)).collect();
        let mut frame = BitmapFrame::BLANK;
        let (mut total, mut worst, mut cells, mut lossy, mut rows) = (Duration::ZERO, Duration::ZERO, 0, 0, 0);
        for canvas in &frames {
            let input = canvas.input(level, triplets);
            let start = Instant::now();
            let presented = present(&input, &mut frame).unwrap();
            let taken = start.elapsed();
            total += taken;
            worst = worst.max(taken);
            cells += presented.cells;
            lossy += presented.lossy;
            rows += presented.rows.count_ones() as usize;
        }
        let mean = total / FRAMES as u32;
        println!(
            "{name}: {FRAMES} presents of a full page, mean {mean:?}, worst {worst:?}, of a tick of {tick:?} (budget {budget:?}); \
             a frame changed {} rows and {} cells and lost {} of {BITMAP_CELLS}",
            rows / FRAMES,
            cells / FRAMES,
            lossy / FRAMES
        );
        if !cfg!(debug_assertions) {
            assert!(mean <= budget, "{name}: a present takes {mean:?}, over {budget:?}");
        }
    }
}

/// A canvas of many kinds of row, from `seed`: sparse balls on black,
/// noise of two to eight colours, bands, defined colours and text, so that
/// rows of every cost and many ties between rows of equal cost are met.
fn mixed(seed: u64) -> Canvas {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = move |below: usize| {
        // xorshift64*: a fixed sequence, so the digest below is fixed.
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % below
    };
    let mut canvas = Canvas::new();
    for row in BITMAP_FIRST_ROW..=BITMAP_LAST_ROW {
        let top = (row - BITMAP_FIRST_ROW) * DOWN;
        match next(5) {
            // Balls: a few small blocks of one colour on black.
            0 => {
                for _ in 0..next(6) {
                    let (x, colour) = (next(BITMAP_WIDTH - 4), 1 + next(7) as u8);
                    for dx in 0..4 {
                        for dy in 0..DOWN {
                            canvas.set(x + dx, top + dy, colour);
                        }
                    }
                }
            }
            // Noise of a few colours, defined entries among them.
            1 | 2 => {
                let colours = 2 + next(7);
                for x in 0..BITMAP_WIDTH {
                    for dy in 0..DOWN {
                        let colour = next(colours) as u8;
                        canvas.set(x, top + dy, if colour == 5 && next(2) == 0 { 16 + next(16) as u8 } else { colour });
                    }
                }
            }
            // Bands of colour a few cells wide.
            3 => {
                let width = 1 + next(9);
                let shift = next(8);
                for x in 0..BITMAP_WIDTH {
                    for dy in 0..DOWN {
                        canvas.set(x, top + dy, ((x / width + shift) % 8) as u8);
                    }
                }
            }
            // Black, with text somewhere.
            _ => {}
        }
        if next(3) == 0 {
            let column = next(COLUMNS - 8);
            canvas.write(row, column, &"Score 99"[..=next(8)], next(8) as u8, next(8) as u8);
        }
    }
    canvas
}

/// The Level 1 rule's rows are pinned: the codes of every row of 300 mixed
/// canvases at Levels 1, 1.5 and 2.5, as the encoder of 6 December 2026
/// wrote them, by their FNV-1a digest. A faster search must write the same
/// rows, the same row of several of equal cost included.
#[test]
fn the_level_1_rule_writes_the_rows_it_wrote() {
    const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;
    let mut digest = FNV_OFFSET;
    for seed in 0..300 {
        let canvas = mixed(seed);
        for (level, triplets) in [(Level::One, 0), (Level::OnePointFive, 0), (Level::TwoPointFive, 60)] {
            let (frame, _) = shown(&canvas, level, triplets);
            for row in BITMAP_FIRST_ROW..=BITMAP_LAST_ROW {
                for &code in frame.row(row).unwrap() {
                    digest = (digest ^ u64::from(code)).wrapping_mul(FNV_PRIME);
                }
            }
        }
    }
    assert_eq!(digest, 3_099_197_945_013_946_521, "the rows' digest");
}

/// The Colour Map a present is given is the page's: at Level 2.5 a third
/// colour goes to the nearer of the cell's two as the map defines them.
#[test]
fn the_colour_map_given_decides_which_colour_is_nearer() {
    let mut canvas = Canvas::new();
    canvas.cell(1, 5, [BLACK, BLACK, BLACK, WHITE, WHITE, ORANGE]);
    let mut map = COLOUR_MAP_DEFAULTS;
    // Entry 17 made nearly black.
    map[usize::from(ORANGE)] = 0x111;
    let mut frame = BitmapFrame::BLANK;
    present(&BitmapInput { colour_map: &map, ..canvas.input(Level::TwoPointFive, ALL) }, &mut frame).unwrap();
    assert_eq!(frame.sixel(11, 2), Some(BLACK));
    // And at Level 1 it is the nearest of the eight: black.
    canvas.cell(1, 5, [ORANGE; 6]);
    present(&BitmapInput { colour_map: &map, ..canvas.input(Level::One, 0) }, &mut frame).unwrap();
    assert_eq!(frame.row(1), BitmapFrame::BLANK.row(1));
}
