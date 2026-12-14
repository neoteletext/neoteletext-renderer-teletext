//! The teletext renderer's cost on real pages, as the browser pays it
//! (REQ-TST-050, REQ-RND-019, REQ-RND-032): each page is composed again at
//! every frame it needs (each change of a flash phase it uses, and each
//! second for the header clock), its change tracker says which rows to
//! draw, and only those rows are drawn over the last frame. The whole
//! screen's cost in each colour mode is measured beside it.
//!
//! Every frame drawn is checked against a whole redraw and folded into one
//! checksum for each page, so that a change meant to be faster can be shown
//! to change no pixel: run it before and after and compare the checksums.
//!
//! The pages are the authored Level 2.5 and 3.5 stream, the test card, and
//! the TTI files in the directory `NEOTELETEXT_RENDER_PAGES` names (pages of
//! the channels, which this repository does not hold). Run with
//! `cargo test -p neoteletext-formats --release --features std,tti --test render_cost -- --ignored --nocapture`.
#![cfg(feature = "std")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good, indexing into data it built to a known size and arithmetic on small values it chose; counts are made floating point only to print rates"
)]

use neoteletext_core::acq::{Decoder, EnhancementPacket, EnhancementStore, EnhancementSubPage, StoredPage};
use neoteletext_core::compose::compose_level;
use neoteletext_core::config::{Config, PresentationLevel};
use neoteletext_core::consts::{
    CLOCK_BYTES, ENHANCEMENT_PACKETS_LEVEL_35, MAGAZINES, MOT_PACKETS, PAGE_WIDTH, PRESENTATION_TICKS_PER_SECOND, ROWS,
};
use neoteletext_core::glyphs::GlyphSet;
use neoteletext_core::level1::{DisplayOptions, Grid, build_grid};
use neoteletext_core::packet::{Packet, PacketMeta};
use neoteletext_core::render::{
    ALL_ROWS, ChangeTracker, FlashPhase, FlashRates, IndexBuffer, IndexFormat, RenderOptions, next_flash_tick,
    palette_mode_allowed, render_screen,
};
use neoteletext_core::types::{Instant, PageAddress, SubCode};
use neoteletext_formats::author::streams;
use neoteletext_formats::encode::encode_page;
use neoteletext_formats::item::{Item, Reader};
use neoteletext_formats::tti::TtiReader;
use std::path::PathBuf;
use std::time::Instant as Clock;

/// One line period between packets, as the command-line program uses.
const LINE_US: u64 = 64;
/// Seconds of presentation each page is shown for: enough for every flash
/// rate's cycle and several clock changes.
const SECONDS: u32 = 4;
/// The tick at which reveal is turned on, half way, so that concealed
/// cells are drawn both ways.
const REVEAL_AT: u32 = SECONDS * PRESENTATION_TICKS_PER_SECOND / 2;
/// Timed runs of each measurement; the median is reported.
const RUNS: usize = 9;
/// Runs of each page's frames for a profiler: enough for some thousands of
/// samples of the frames alone.
const PROFILE_RUNS: usize = 400;
/// Whole screens drawn in each timed run.
const SCREENS: u32 = 200;
/// Slots of the page store: every page of a channel's files.
const STORE_PAGES: usize = 512;
/// The directory of channel pages to add to the workloads.
const PAGES_VARIABLE: &str = "NEOTELETEXT_RENDER_PAGES";

fn fnv(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3))
}

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;

/// A named stream of packets and the display pages in it.
struct Workload {
    name: String,
    packets: Vec<Packet>,
    pages: Vec<PageAddress>,
}

/// The packets and page addresses of a TTI file.
fn tti_workload(name: String, bytes: &[u8]) -> Workload {
    let mut packets = Vec::new();
    let mut pages = Vec::new();
    let mut reader = TtiReader::new();
    let mut take = |item: Item<'_>| {
        if let Item::Page(page) = item {
            if !pages.contains(&page.address) {
                pages.push(page.address);
            }
            encode_page(page, &mut |packet| packets.push(packet));
        }
    };
    reader.feed(bytes, &mut take);
    reader.finish(&mut take);
    Workload { name, packets, pages }
}

fn workloads() -> Vec<Workload> {
    let stream = streams::stream().unwrap();
    let mut all = vec![Workload {
        name: "authored Level 2.5 and 3.5 stream".to_owned(),
        packets: stream.packets(),
        pages: streams::display_pages().unwrap(),
    }];
    // Compiled in, so that the binary runs on a test machine without the
    // repository.
    all.push(tti_workload("test card".to_owned(), include_bytes!("../../../tests/pages/testcard.tti")));
    let directory = std::env::var_os(PAGES_VARIABLE)
        .map(PathBuf::from)
        .expect("NEOTELETEXT_RENDER_PAGES names the directory of the channels' TTI pages the measurement replays");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&directory).unwrap().map(|entry| entry.unwrap().path()).collect();
    files.sort();
    for file in files.into_iter().filter(|file| file.extension().is_some_and(|extension| extension == "tti")) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        all.push(tti_workload(name, &std::fs::read(&file).unwrap()));
    }
    all
}

/// The header clock at a tick: the seconds since the start, so that it
/// changes once a second as a broadcast header's does.
fn clock_at(tick: u32) -> [u8; CLOCK_BYTES] {
    let seconds = tick / PRESENTATION_TICKS_PER_SECOND;
    let mut clock = *b"12:00:00";
    clock[6] = b'0' + u8::try_from(seconds / 10 % 10).unwrap();
    clock[7] = b'0' + u8::try_from(seconds % 10).unwrap();
    clock
}

/// The ticks at which the browser draws a page: the start, each change of
/// a flash phase the page uses, each second (the clock) and the change of
/// reveal.
fn next_frame(tick: u32, config: &Config, rates: FlashRates) -> u32 {
    let second = (tick / PRESENTATION_TICKS_PER_SECOND + 1) * PRESENTATION_TICKS_PER_SECOND;
    let flash = next_flash_tick(tick, config, rates).unwrap_or(u32::MAX);
    let reveal = if tick < REVEAL_AT { REVEAL_AT } else { u32::MAX };
    second.min(flash).min(reveal)
}

/// What one page's frames cost and drew.
struct Frames {
    count: u32,
    rows: u32,
    checksum: u64,
}

/// Shows a page for [`SECONDS`] as the browser does. With `check`, every
/// frame is compared with a whole redraw and folded into the checksum.
fn show(decoder: &Decoder<'_>, address: PageAddress, config: &Config, glyphs: &GlyphSet, check: bool) -> Frames {
    let page = decoder.store().get(address, SubCode::ANY).unwrap();
    let magazine = decoder.magazine_data(address.magazine);
    let lookup = decoder.enhancement_lookup();
    let height = ROWS * RenderOptions::from_config(config, false).row_height();
    let mut kept = vec![0u8; PAGE_WIDTH * height];
    let mut whole = vec![0u8; PAGE_WIDTH * height];
    let mut tracker = ChangeTracker::new();
    let mut grid = Grid::EMPTY;
    let mut tick = 0;
    let mut result = Frames { count: 0, rows: 0, checksum: FNV_OFFSET };
    let end = SECONDS * PRESENTATION_TICKS_PER_SECOND;
    while tick < end {
        let options = DisplayOptions { clock: Some(clock_at(tick)), ..DisplayOptions::default() };
        grid.clear();
        build_grid(&mut grid, Some(page), &magazine, config, &options);
        let _ = compose_level(&mut grid, page, &magazine, &lookup, config, &options);
        let render = RenderOptions::for_level(config, tick >= REVEAL_AT, FlashPhase::at_tick(tick, config))
            .with_underline(false);
        let rows = tracker.changed_rows(&grid, render);
        let mut buffer = IndexBuffer { format: IndexFormat::Bits8, data: &mut kept, stride: PAGE_WIDTH };
        render_screen(&grid, rows, glyphs, render, &mut buffer).unwrap();
        result.count += 1;
        result.rows += rows.count_ones();
        if check {
            let mut buffer = IndexBuffer { format: IndexFormat::Bits8, data: &mut whole, stride: PAGE_WIDTH };
            render_screen(&grid, ALL_ROWS, glyphs, render, &mut buffer).unwrap();
            assert!(kept == whole, "page {address:?} at tick {tick}: the rows the tracker drew are not the whole page");
            result.checksum = fnv(result.checksum, &whole);
        }
        tick = next_frame(tick, config, FlashRates::of(&grid));
    }
    result
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// The configurations measured: the palette mode of Level 1.5, where a
/// page allows it, and the resolved mode of Level 3.5, in the 12-by-20 cell.
fn configs() -> [(&'static str, Config); 2] {
    [
        ("level 1.5", Config { level: PresentationLevel::Level15, rounding: true, ..Config::default() }),
        ("level 3.5", Config { level: PresentationLevel::Level35, rounding: true, ..Config::default() }),
    ]
}

#[test]
#[ignore = "measurement in release mode; needs NEOTELETEXT_RENDER_PAGES naming a directory of channel pages"]
fn render_cost_on_real_pages() {
    measure(true, RUNS);
}

/// The frames alone, many times over, for a profiler: the whole screens
/// would otherwise take nearly all its samples.
#[test]
#[ignore = "for profiling in release mode; needs NEOTELETEXT_RENDER_PAGES naming a directory of channel pages"]
fn frames_for_a_profiler() {
    measure(false, PROFILE_RUNS);
}

/// Shows every page of every workload as the browser does, `runs` times,
/// and with `whole_screens` also times whole screens.
fn measure(whole_screens: bool, runs: usize) {
    let glyphs = GlyphSet::noto_teletext();
    let mut totals = [(0.0f64, 0.0f64, 0u32, 0u32); 2];
    let mut overall = FNV_OFFSET;
    for workload in workloads() {
        for (index, (level_name, config)) in configs().into_iter().enumerate() {
            let mut stored = vec![StoredPage::EMPTY; STORE_PAGES];
            let mut sub_pages = vec![EnhancementSubPage::EMPTY; STORE_PAGES];
            let mut pool = vec![EnhancementPacket::EMPTY; ENHANCEMENT_PACKETS_LEVEL_35 + MAGAZINES * MOT_PACKETS];
            let mut decoder =
                Decoder::with_enhancement_store(&mut stored, EnhancementStore::new(&mut sub_pages, &mut pool), config);
            let mut now = 0;
            for packet in &workload.packets {
                now += LINE_US;
                decoder.push(packet, &PacketMeta::default(), Instant(now), &mut |_| {});
            }
            decoder.tick(Instant(now + 1_000_000), &mut |_| {});
            let mut sequence = Vec::new();
            let mut screens = Vec::new();
            let mut frames = 0;
            let mut rows = 0;
            let mut checksum = FNV_OFFSET;
            for &address in &workload.pages {
                if decoder.store().get(address, SubCode::ANY).is_none() {
                    continue;
                }
                let mut grid = Grid::EMPTY;
                let page = decoder.store().get(address, SubCode::ANY).unwrap();
                let magazine = decoder.magazine_data(address.magazine);
                build_grid(&mut grid, Some(page), &magazine, &config, &DisplayOptions::default());
                let _ = compose_level(
                    &mut grid,
                    page,
                    &magazine,
                    &decoder.enhancement_lookup(),
                    &config,
                    &DisplayOptions::default(),
                );
                if !config.level.is_enhanced() && !palette_mode_allowed(&grid) {
                    continue;
                }
                let checked = show(&decoder, address, &config, &glyphs, true);
                checksum = fnv(checksum, &checked.checksum.to_le_bytes());
                frames += checked.count;
                rows += checked.rows;
                let mut times = Vec::with_capacity(runs);
                for _ in 0..runs {
                    let start = Clock::now();
                    let _ = std::hint::black_box(show(&decoder, address, &config, &glyphs, false));
                    times.push(start.elapsed().as_secs_f64() * 1e6 / f64::from(checked.count));
                }
                sequence.push(median(times));
                if !whole_screens {
                    continue;
                }
                let render = RenderOptions::for_level(&config, false, FlashPhase::at_unit(0)).with_underline(false);
                let mut pixels = vec![0u8; PAGE_WIDTH * ROWS * render.row_height()];
                let mut times = Vec::with_capacity(RUNS);
                for _ in 0..RUNS {
                    let start = Clock::now();
                    for _ in 0..SCREENS {
                        let mut buffer =
                            IndexBuffer { format: IndexFormat::Bits8, data: &mut pixels, stride: PAGE_WIDTH };
                        render_screen(std::hint::black_box(&grid), ALL_ROWS, &glyphs, render, &mut buffer).unwrap();
                    }
                    times.push(start.elapsed().as_secs_f64() * 1e6 / f64::from(SCREENS));
                }
                screens.push(median(times));
            }
            if sequence.is_empty() {
                continue;
            }
            let frame_us = sequence.iter().sum::<f64>() / sequence.len() as f64;
            let screen_us = screens.iter().sum::<f64>() / screens.len().max(1) as f64;
            totals[index].0 += frame_us * sequence.len() as f64;
            totals[index].1 += screen_us * screens.len() as f64;
            totals[index].2 += u32::try_from(sequence.len()).unwrap();
            totals[index].3 += frames;
            overall = fnv(overall, &checksum.to_le_bytes());
            println!(
                "{} ({level_name}, {} pages): {frame_us:.1} µs a frame over {frames} frames drawing {rows} rows; whole screen {screen_us:.1} µs; frames {checksum:016x}",
                workload.name,
                sequence.len()
            );
        }
    }
    for (index, (level_name, _)) in configs().into_iter().enumerate() {
        let (frame, screen, pages, frames) = totals[index];
        println!(
            "all pages ({level_name}, {pages} pages, {frames} frames): mean {:.1} µs a frame; mean whole screen {:.1} µs",
            frame / f64::from(pages),
            screen / f64::from(pages)
        );
    }
    println!("every frame: {overall:016x}");
}
