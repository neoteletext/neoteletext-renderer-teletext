//! An arbitrary sixel bitmap and previous frame through the bitmap
//! converter (the script API's section 5.7 and section 11.4 target 19,
//! `bitmap_present`; DEC-7245): rows, sixels, text cells, the Colour Map,
//! the level and the triplets left are all the input's. A present must give
//! a frame or an error, never a panic; an error must change nothing; and a
//! frame must not depend on the one before it, must keep within the
//! triplets it was given, and must report exactly the rows and cells that
//! differ. Of the frame it also holds that each sixel is drawn in its
//! cell's colours, and that a row given back to the page is cleared alone.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_core::consts::{COLOUR_MAP_ENTRIES, COLUMNS};
use neoteletext_picture::Level;
use neoteletext_picture::bitmap::{
    BITMAP_CELLS, BITMAP_FIRST_ROW, BITMAP_HEIGHT, BITMAP_LAST_ROW, BITMAP_MAX_TRIPLETS, BITMAP_ROW_ADDRESS_TRIPLETS,
    BITMAP_ROWS, BITMAP_SIXELS, BITMAP_WIDTH, BitmapCell, BitmapFrame, BitmapGlyph, BitmapInput, BitmapText, present,
};

/// Bytes at the start that choose the rows, the level, the triplets left
/// and how the rest is read.
const HEADER_BYTES: usize = 6;
/// Bytes after them that give the Colour Map: two an entry.
const MAP_BYTES: usize = 2 * COLOUR_MAP_ENTRIES;
/// The colours a sixel may name, for inputs read as valid ones: 0 to 7 and
/// 16 to 31.
const VALID_COLOURS: u8 = 24;
/// Entries 8 to 15 are no sixel's: the valid colours skip them.
const FIRST_GAP: u8 = 8;
const GAP: u8 = 8;
/// One text cell in this many is reserved, in inputs read as valid ones.
const TEXT_EVERY: u32 = 8;
/// A colour word is twelve bits.
const COLOUR_WORD_MASK: u16 = 0xFFF;
/// Sixels across and down a cell (EN 300 706 clause 15.6.1), from the
/// bitmap's own sizes, since the crate keeps its constants private.
const SIXELS_ACROSS: usize = BITMAP_WIDTH / COLUMNS;
const SIXELS_DOWN: usize = BITMAP_HEIGHT / BITMAP_ROWS;
const _: () = assert!(SIXELS_ACROSS == 2 && SIXELS_DOWN == 3);

/// A bitmap and its text cells.
struct Buffers {
    sixels: [u8; BITMAP_SIXELS],
    text: [BitmapText; BITMAP_CELLS],
}

/// A valid colour from any byte.
fn colour(byte: u8) -> u8 {
    let index = byte % VALID_COLOURS;
    if index < FIRST_GAP { index } else { index + GAP }
}

/// A bitmap that repeats `bytes` over its sixels and its text cells, so a
/// short input still fills a page; `raw` leaves every byte as it is, so
/// that invalid colours and codes arrive too.
fn buffers(bytes: &[u8], raw: bool) -> Buffers {
    let mut out = Buffers { sixels: [0; BITMAP_SIXELS], text: [BitmapText::NONE; BITMAP_CELLS] };
    if bytes.is_empty() {
        return out;
    }
    let at = |index: usize| bytes[index % bytes.len()];
    for (index, sixel) in out.sixels.iter_mut().enumerate() {
        *sixel = if raw { at(index) } else { colour(at(index)) };
    }
    for (index, text) in out.text.iter_mut().enumerate() {
        let (choice, ink, paper) = (at(index * 3 + 1), at(index * 3 + 2), at(index * 3 + 3));
        *text = if raw {
            BitmapText { code: choice, ink, paper }
        } else if choice.trailing_zeros() >= TEXT_EVERY.trailing_zeros() {
            // One cell in eight is text: a code 0x20 to 0x7F.
            BitmapText { code: 0x20 + (choice >> 3) + (ink & 0x40), ink: colour(ink), paper: colour(paper) }
        } else {
            BitmapText::NONE
        };
    }
    out
}

/// What both presents share.
struct Settings<'a> {
    level: Level,
    colour_map: &'a [u16; COLOUR_MAP_ENTRIES],
    triplets: usize,
}

impl<'a> Settings<'a> {
    fn input(&self, buffers: &'a Buffers, first_row: usize, last_row: usize) -> BitmapInput<'a> {
        BitmapInput {
            sixels: &buffers.sixels,
            text: &buffers.text,
            first_row,
            last_row,
            level: self.level,
            colour_map: self.colour_map,
            triplets: self.triplets,
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((header, rest)) = data.split_at_checked(HEADER_BYTES) else { return };
    let Some((map_bytes, rest)) = rest.split_at_checked(MAP_BYTES) else { return };
    let mut colour_map = [0u16; COLOUR_MAP_ENTRIES];
    for (entry, pair) in colour_map.iter_mut().zip(map_bytes.as_chunks::<2>().0) {
        *entry = u16::from_le_bytes(*pair) & COLOUR_WORD_MASK;
    }
    let level =
        [Level::One, Level::OnePointFive, Level::TwoPointFive, Level::ThreePointFive][usize::from(header[0] & 3)];
    let raw = header[0] & 4 != 0;
    // Mostly rows within the page; with bit 3, whatever the bytes say.
    let (first_row, last_row) = if header[0] & 8 != 0 {
        (usize::from(header[1]), usize::from(header[2]))
    } else {
        let first = BITMAP_FIRST_ROW + usize::from(header[1]) % BITMAP_LAST_ROW;
        (first, first + usize::from(header[2]) % (BITMAP_LAST_ROW - first + 1))
    };
    let triplets = usize::from(u16::from_le_bytes([header[3], header[4]])) % (2 * BITMAP_MAX_TRIPLETS);
    let (before, after) = rest.split_at(rest.len() / 2);
    let (before, after) = (buffers(before, raw), buffers(after, raw));
    let settings = Settings { level, colour_map: &colour_map, triplets };
    let input = |buffers, first_row, last_row| settings.input(buffers, first_row, last_row);

    // The previous frame: the first bitmap over the whole page, when it is
    // valid; a blank page when it is not.
    let mut previous = BitmapFrame::BLANK;
    if present(&input(&before, BITMAP_FIRST_ROW, BITMAP_LAST_ROW), &mut previous).is_err() {
        assert_eq!(previous, BitmapFrame::BLANK, "a refused present changed the frame");
    }
    let mut frame = previous.clone();
    let Ok(presented) = present(&input(&after, first_row, last_row), &mut frame) else {
        assert_eq!(frame, previous, "a refused present changed the frame");
        return;
    };
    assert!(
        (BITMAP_FIRST_ROW..=BITMAP_LAST_ROW).contains(&first_row)
            && first_row <= last_row
            && last_row <= BITMAP_LAST_ROW
    );

    // The frame does not depend on the one before: the same bitmap on a
    // blank page gives the same rows, cells and triplets.
    let mut fresh = BitmapFrame::BLANK;
    let alone = present(&input(&after, first_row, last_row), &mut fresh).expect("the same input is valid again");
    assert_eq!((presented.lossy, presented.triplets), (alone.lossy, alone.triplets));
    assert_eq!(frame.triplets(), fresh.triplets());

    let (mut rows, mut cells) = (0u32, 0usize);
    for row in BITMAP_FIRST_ROW..=BITMAP_LAST_ROW {
        let owned = (first_row..=last_row).contains(&row);
        if owned {
            assert_eq!(frame.row(row), fresh.row(row));
        } else {
            assert_eq!(frame.row(row), previous.row(row), "a row not owned was written");
        }
        if frame.row(row) != previous.row(row) {
            rows |= 1 << row;
        }
        for column in 0..COLUMNS {
            if owned {
                assert_eq!(frame.cell(row, column), fresh.cell(row, column));
            }
            cells += usize::from(frame.cell(row, column) != previous.cell(row, column));
        }
        // Seven-bit codes only.
        assert!(frame.row(row).is_some_and(|codes| codes.iter().all(|&code| code < 0x80)));
    }
    assert_eq!((presented.rows, presented.cells), (rows, cells));
    assert_eq!(presented.enhancement, frame.triplets() != previous.triplets());
    assert!(presented.lossy <= (last_row - first_row + 1) * COLUMNS);

    // The triplets: within what was given, in row and column order, of the
    // rows owned, and none unless the level has them.
    assert!(presented.triplets <= triplets.min(BITMAP_MAX_TRIPLETS));
    let mut charged = 0;
    let mut last: Option<(u8, u8)> = None;
    for triplet in frame.triplets() {
        assert!((first_row..=last_row).contains(&usize::from(triplet.row)) && usize::from(triplet.column) < COLUMNS);
        assert!(last.is_none_or(|last| last <= (triplet.row, triplet.column)));
        charged += 1 + usize::from(last.is_none_or(|last| last.0 != triplet.row)) * BITMAP_ROW_ADDRESS_TRIPLETS;
        last = Some((triplet.row, triplet.column));
    }
    assert_eq!(presented.triplets, charged);
    assert!(level.is_enhanced() || charged == 0);

    // A sixel is drawn in its cell's colours, where the cell is a mosaic;
    // a character's cell has none.
    for y in 0..BITMAP_HEIGHT {
        for x in 0..BITMAP_WIDTH {
            let cell =
                frame.cell(BITMAP_FIRST_ROW + y / SIXELS_DOWN, x / SIXELS_ACROSS).expect("every sixel has a cell");
            let index = (y % SIXELS_DOWN) * SIXELS_ACROSS + x % SIXELS_ACROSS;
            assert_eq!(frame.sixel(x, y), cell.sixel(index));
            match cell.glyph {
                BitmapGlyph::Mosaic(_) => assert!(frame.sixel(x, y).is_some()),
                BitmapGlyph::Character(_) => assert!(frame.sixel(x, y).is_none()),
            }
        }
    }
    assert_eq!(frame.sixel(BITMAP_WIDTH, 0), None);
    assert_eq!(frame.sixel(0, BITMAP_HEIGHT), None);

    // A row given back to the page (`reset_row`, the byte after the
    // header's triplets) is spaces with no triplets; every other row and
    // triplet is kept, in order.
    let reset = usize::from(header[5]) % (BITMAP_LAST_ROW + 2);
    let mut cleared = frame.clone();
    cleared.reset_row(reset);
    for row in BITMAP_FIRST_ROW..=BITMAP_LAST_ROW {
        if row == reset {
            assert_eq!(cleared.row(row), BitmapFrame::BLANK.row(row));
            assert!((0..COLUMNS).all(|column| cleared.cell(row, column) == Some(BitmapCell::BLANK)));
        } else {
            assert_eq!(cleared.row(row), frame.row(row));
        }
    }
    let kept: Vec<_> = frame.triplets().iter().filter(|triplet| usize::from(triplet.row) != reset).copied().collect();
    assert_eq!(cleared.triplets(), kept.as_slice());
});
