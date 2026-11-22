//! What the bitmap's tests share: a canvas to draw a bitmap on, and the
//! receiver that draws a frame, the core's decoder, composer and renderer
//! as `neottx render` uses them, at the presentation level asked for.

use neoteletext_core::acq::{Decoder, EnhancementPacket, EnhancementStore, EnhancementSubPage, StoredPage};
use neoteletext_core::compose::compose_level;
use neoteletext_core::config::{Config, PresentationLevel};
use neoteletext_core::consts::{
    COLOUR_MAP_DEFAULTS, COLOUR_PRIMARY_BITS, COLUMNS, ESC, MODE_SET_ACTIVE_POSITION, MODE_TERMINATION, PACKET_BYTES,
    PACKET_ENHANCEMENT, PRIMARY_4_TO_8, ROW_ADDRESS_BASE, ROW_ADDRESS_LAST, SPACE, TERMINATION_LOCAL_DATA_END,
    TRIPLET_ADDRESS_BITS, TRIPLET_MODE_BITS, TRIPLETS_PER_PACKET, TTI_ESCAPE_OFFSET,
};
use neoteletext_core::glyphs::GlyphSet;
use neoteletext_core::level1::{DisplayOptions, Grid, build_grid};
use neoteletext_core::packet::{Packet, PacketMeta};
use neoteletext_core::render::{FlashPhase, RenderOptions};
use neoteletext_core::types::{Instant, PageAddress, SubCode};
use neoteletext_formats::consts::{TTI_PACKED_CHARACTER_BASE, TTI_PS_TRANSMIT};
use neoteletext_image::palette::Rgba;
use neoteletext_image::raster::{Scale, raster};
use neoteletext_picture::bitmap::{
    BITMAP_CELLS, BITMAP_FIRST_ROW, BITMAP_HEIGHT, BITMAP_LAST_ROW, BITMAP_SIXELS, BITMAP_WIDTH, BitmapFrame,
    BitmapInput, BitmapText, Presented, present,
};
use neoteletext_picture::{Level, PAGE_NUMBER, Page};

use crate::common::sixel_middles;

/// Sixels across and down a cell.
pub const ACROSS: usize = 2;
pub const DOWN: usize = 3;

/// A bitmap to draw on: black, with no text.
pub struct Canvas {
    pub sixels: [u8; BITMAP_SIXELS],
    pub text: [BitmapText; BITMAP_CELLS],
}

impl Canvas {
    pub fn new() -> Self {
        Self { sixels: [0; BITMAP_SIXELS], text: [BitmapText::NONE; BITMAP_CELLS] }
    }

    pub fn set(&mut self, x: usize, y: usize, colour: u8) {
        self.sixels[y * BITMAP_WIDTH + x] = colour;
    }

    /// The six sixels of the cell at display row `row`, left to right and
    /// top to bottom.
    pub fn cell(&mut self, row: usize, column: usize, colours: [u8; 6]) {
        for (k, colour) in colours.into_iter().enumerate() {
            self.set(column * ACROSS + k % ACROSS, (row - BITMAP_FIRST_ROW) * DOWN + k / ACROSS, colour);
        }
    }

    /// The cell with `ink` where `pattern` has a bit and `paper` elsewhere.
    pub fn mosaic(&mut self, row: usize, column: usize, pattern: u8, ink: u8, paper: u8) {
        self.cell(row, column, core::array::from_fn(|k| if pattern >> k & 1 == 1 { ink } else { paper }));
    }

    pub fn write(&mut self, row: usize, column: usize, text: &str, ink: u8, paper: u8) {
        for (offset, code) in text.bytes().enumerate() {
            self.text[(row - BITMAP_FIRST_ROW) * COLUMNS + column + offset] = BitmapText { code, ink, paper };
        }
    }

    /// The whole bitmap presented with the default Colour Map.
    pub fn present(&self, level: Level, triplets: usize, frame: &mut BitmapFrame) -> Presented {
        present(&self.input(level, triplets), frame).unwrap()
    }

    pub fn input(&self, level: Level, triplets: usize) -> BitmapInput<'_> {
        BitmapInput {
            sixels: &self.sixels,
            text: &self.text,
            first_row: BITMAP_FIRST_ROW,
            last_row: BITMAP_LAST_ROW,
            level,
            colour_map: &COLOUR_MAP_DEFAULTS,
            triplets,
        }
    }
}

/// The frame as a page file: its rows, and its triplets in X/26 packets,
/// each row's after a Set Active Position triplet (EN 300 706 Table 28).
pub fn page_file(frame: &BitmapFrame) -> String {
    let triplet = |address: u32, mode: u32, data: u32| {
        address | mode << TRIPLET_ADDRESS_BITS | data << (TRIPLET_ADDRESS_BITS + TRIPLET_MODE_BITS)
    };
    let mut lines = vec![
        "DE,Bitmap".to_string(),
        format!("PN,{PAGE_NUMBER:03X}00"),
        "SC,0000".to_string(),
        format!("PS,{TTI_PS_TRANSMIT:04X}"),
    ];
    let mut values = Vec::new();
    let mut row = 0;
    for item in frame.triplets() {
        if item.row != row {
            row = item.row;
            values.push(triplet(u32::from(ROW_ADDRESS_BASE + row), u32::from(MODE_SET_ACTIVE_POSITION), 0));
        }
        values.push(triplet(u32::from(item.column), u32::from(item.mode), u32::from(item.data)));
    }
    if !values.is_empty() {
        let end =
            triplet(u32::from(ROW_ADDRESS_LAST), u32::from(MODE_TERMINATION), u32::from(TERMINATION_LOCAL_DATA_END));
        values.push(end);
        while values.len() % TRIPLETS_PER_PACKET != 0 {
            values.push(end);
        }
        for (designation, chunk) in values.chunks(TRIPLETS_PER_PACKET).enumerate() {
            let mut text = String::from(char::from(TTI_PACKED_CHARACTER_BASE | designation as u8));
            for value in chunk {
                for shift in [0, 6, 12] {
                    text.push(char::from(TTI_PACKED_CHARACTER_BASE | (value >> shift & 0x3F) as u8));
                }
            }
            lines.push(format!("OL,{PACKET_ENHANCEMENT},{text}"));
        }
    }
    for row in BITMAP_FIRST_ROW..=BITMAP_LAST_ROW {
        let mut text = format!("OL,{row},");
        for &code in frame.row(row).unwrap() {
            if code < SPACE {
                text.push(char::from(ESC));
                text.push(char::from(code | TTI_ESCAPE_OFFSET));
            } else {
                text.push(char::from(code));
            }
        }
        lines.push(text);
    }
    lines.join("\n") + "\n"
}

/// The colour of Colour Map entry `entry` as the default map draws it.
pub fn default_colour(entry: u8) -> [u8; 3] {
    let word = COLOUR_MAP_DEFAULTS[usize::from(entry)];
    [2, 1, 0].map(|place| (word >> (place * COLOUR_PRIMARY_BITS) & 0xF) as u8 * PRIMARY_4_TO_8)
}

/// The colour at the middle of each sixel of the bitmap, row by row, as a
/// receiver at `level` draws the frame.
pub fn received(frame: &BitmapFrame, level: PresentationLevel) -> Vec<[u8; 3]> {
    let page = Page {
        tti: page_file(frame),
        summary: String::new(),
        mean_squared_error: 0,
        picture: Vec::new(),
        drawn: Vec::new(),
    };
    let bytes = page.t42().unwrap();
    let config = Config { level, ..Config::default() };
    let mut slots = vec![StoredPage::EMPTY; 4];
    let mut sub_pages = vec![EnhancementSubPage::EMPTY; 4];
    let mut enhancement_packets = vec![EnhancementPacket::EMPTY; 64];
    let store = EnhancementStore::new(&mut sub_pages, &mut enhancement_packets);
    let mut decoder = Decoder::with_enhancement_store(&mut slots, store, config);
    let (packets, rest) = bytes.as_chunks::<PACKET_BYTES>();
    assert_eq!(rest, [] as [u8; 0], "whole packets");
    for (index, &bytes) in packets.iter().enumerate() {
        decoder.push(&Packet { bytes }, &PacketMeta::default(), Instant(index as u64 * 64), &mut |_| {});
    }
    decoder.tick(Instant(1_000_000_000), &mut |_| {});
    let address = PageAddress::from_mpp(PAGE_NUMBER).unwrap();
    let stored = decoder.store().get(address, SubCode::ANY).expect("page 100 is stored");
    let magazine = decoder.magazine_data(address.magazine);
    let options = DisplayOptions::default();
    let mut grid = Box::new(Grid::EMPTY);
    build_grid(&mut grid, Some(stored), &magazine, decoder.config(), &options);
    let _ = compose_level(&mut grid, stored, &magazine, &decoder.enhancement_lookup(), decoder.config(), &options);
    let render = RenderOptions::for_level(decoder.config(), false, FlashPhase::STEADY);
    let raster = raster(
        &grid,
        render,
        true,
        &GlyphSet::noto_teletext(),
        Scale { x: 1, y: 1, aspect: false },
        Rgba::opaque(0, 0, 0),
    );
    let colours: Vec<[u8; 3]> = raster
        .indices
        .iter()
        .map(|&index| {
            let colour = raster.palette[usize::from(index)];
            [colour.r, colour.g, colour.b]
        })
        .collect();
    // The page's 75 lines of sixels less row 0's three and row 24's.
    let all = sixel_middles(raster.width, &colours);
    all[BITMAP_FIRST_ROW * DOWN * BITMAP_WIDTH..][..BITMAP_WIDTH * BITMAP_HEIGHT].to_vec()
}

/// The sixels the receiver draws in another colour than the frame says, as
/// (x, y). A cell that shows a character has no sixels: each of its six
/// middles must be its foreground or its background.
pub fn differences(frame: &BitmapFrame, level: PresentationLevel) -> Vec<(usize, usize)> {
    let seen = received(frame, level);
    let mut wrong = Vec::new();
    for y in 0..BITMAP_HEIGHT {
        for x in 0..BITMAP_WIDTH {
            let cell = frame.cell(y / DOWN + BITMAP_FIRST_ROW, x / ACROSS).unwrap();
            let allowed = match frame.sixel(x, y) {
                Some(colour) => vec![default_colour(colour)],
                None => vec![default_colour(cell.foreground), default_colour(cell.background)],
            };
            if !allowed.contains(&seen[y * BITMAP_WIDTH + x]) {
                wrong.push((x, y));
            }
        }
    }
    wrong
}
