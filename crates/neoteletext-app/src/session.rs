//! A decoding session: the decoder over a heap-allocated page store, the
//! magazine and service data, and composing grids for display.

use neoteletext_core::acq::{
    Decoder, EnhancementPacket, EnhancementStore, EnhancementSubPage, Event, PageBuild, StoredPage,
};
use neoteletext_core::compose::compose_level_traced;
use neoteletext_core::config::Config;
use neoteletext_core::consts::{
    COLUMNS, ENHANCEMENT_PACKETS_LEVEL_35, HEADER_DISPLAY_BYTES, MAGAZINES, MOT_PACKETS, PAGE_COMPLETION_TIMEOUT_US,
};
use neoteletext_core::fsm::{PageKey, PageState};
use neoteletext_core::level1::{DisplayOptions, Grid, build_grid_traced};
use neoteletext_core::packet::{Packet, PacketMeta};
use neoteletext_core::service::{ServiceInfo, interpret};
use neoteletext_core::trace::TraceSink;
use neoteletext_core::types::{Instant, PageAddress, SubCode};
use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

/// Default number of stored pages and sub-pages.
pub const DEFAULT_PAGES: usize = 4096;

/// Packets kept for enhancement pages (REQ-ACQ-019): the Annex E.8 total
/// for Level 3.5, plus the eight Magazine Organization Tables, which that
/// total leaves out.
const ENHANCEMENT_PACKETS: usize = ENHANCEMENT_PACKETS_LEVEL_35 + MAGAZINES * MOT_PACKETS;

/// Enhancement sub-pages: one for every eight packets, plus the eight
/// tables. Most object sub-pages hold more than eight packets.
const ENHANCEMENT_SUB_PAGES: usize = ENHANCEMENT_PACKETS_LEVEL_35 / 8 + MAGAZINES;

/// One line of the `-vv` trace (REQ-CLI-002): a decoder event, with the
/// state machine transitions (REQ-FSM-010), or a packet as it arrived
/// ([`crate::packet_trace::line`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TraceLine {
    /// An event of the decoder, the walk or the viewer.
    Event(Event),
    /// A packet's line.
    Packet(String),
}

impl std::fmt::Display for TraceLine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Event(event) => write!(formatter, "{event:?}"),
            Self::Packet(line) => formatter.write_str(line),
        }
    }
}

/// A session over one input.
pub struct Session {
    decoder: Decoder<'static>,
    capacity: usize,
    clock: u64,
    /// Packets and events seen, kept for `-vv` tracing.
    pub trace: Vec<TraceLine>,
    tracing: bool,
    /// Which packets to keep for the program as well as decode, and those
    /// kept, oldest first, at most [`MAX_KEPT`].
    keep: Option<fn(&Packet) -> bool>,
    kept: VecDeque<Packet>,
    /// A live channel's index, when its connection sent one (DOC-1955).
    pub channel_index: Vec<crate::pipe::IndexEntry>,
}

impl Drop for Session {
    /// Gives the decoder's storage to the next session of the same
    /// capacity (TODO-7982).
    fn drop(&mut self) {
        self.take_storage().give_back();
    }
}

/// The storage a session's decoder is lent: its page slots, and its
/// enhancement store's directory and pool of packets (REQ-GEN-003).
///
/// The core decoder borrows its storage, and a session that owns its decoder
/// can lend it only storage that lives for the whole process: without unsafe
/// code that is a leaked allocation. So storage is leaked only when no ended
/// session has given back storage of the capacity asked for, and a process
/// holds as much as its most sessions alive at one time, not one store for
/// every session it ever made. Commands that decode a folder file by file,
/// and a live feed that restarts for every new service, made one store each
/// time and never freed it: 500 small page files took 5.4 GB (TODO-7982).
struct Storage {
    slots: &'static mut [StoredPage],
    sub_pages: &'static mut [EnhancementSubPage],
    packets: &'static mut [EnhancementPacket],
}

/// Storage given back by sessions that ended, for the next of the same
/// capacity. Its length is bounded by the most sessions alive at one time.
static SPARE_STORAGE: Mutex<Vec<Storage>> = Mutex::new(Vec::new());

impl Storage {
    /// Spare storage of `capacity` page slots, or new storage when there is
    /// none. Either is emptied by the decoder it is lent to.
    fn take(capacity: usize) -> Self {
        let mut spare = SPARE_STORAGE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(index) = spare.iter().position(|storage| storage.slots.len() == capacity) {
            return spare.swap_remove(index);
        }
        drop(spare);
        Self {
            slots: Box::leak(vec![StoredPage::EMPTY; capacity].into_boxed_slice()),
            sub_pages: Box::leak(vec![EnhancementSubPage::EMPTY; ENHANCEMENT_SUB_PAGES].into_boxed_slice()),
            packets: Box::leak(vec![EnhancementPacket::EMPTY; ENHANCEMENT_PACKETS].into_boxed_slice()),
        }
    }

    /// Keeps this storage for the next session of its capacity. The empty
    /// storage a decoder is left with when its own is taken is not kept:
    /// every session's store has at least one slot.
    fn give_back(self) {
        if self.slots.is_empty() {
            return;
        }
        SPARE_STORAGE.lock().unwrap_or_else(PoisonError::into_inner).push(self);
    }
}

/// The most packets kept between two takes: a channel's records for its
/// input are a few a key, and a program takes them on every pass.
pub const MAX_KEPT: usize = 256;

/// Microseconds between packets when the input has no time stamps: one
/// television line, 64 microseconds, so the page timeout never fires
/// between packets of a file read at full speed.
const LINE_PERIOD_US: u64 = 64;

impl Session {
    /// A session storing up to `capacity` pages.
    #[must_use]
    pub fn new(config: Config, capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self::over(Storage::take(capacity), config, capacity)
    }

    /// A session whose decoder is lent `storage`, which the decoder empties.
    fn over(storage: Storage, config: Config, capacity: usize) -> Self {
        let Storage { slots, sub_pages, packets } = storage;
        let enhancement = EnhancementStore::new(sub_pages, packets);
        let tracing = config.trace;
        Self {
            decoder: Decoder::with_enhancement_store(slots, enhancement, config),
            capacity,
            clock: 0,
            trace: Vec::new(),
            tracing,
            keep: None,
            kept: VecDeque::new(),
            channel_index: Vec::new(),
        }
    }

    /// Keeps every packet `wanted` is true of for [`Session::take_kept`],
    /// as well as decoding it: the channel's records for its input.
    pub fn keep(&mut self, wanted: fn(&Packet) -> bool) {
        self.keep = Some(wanted);
    }

    /// Starts again for a new service, whose page numbers are its own. What
    /// [`Session::keep`] asked for still holds: the new service's input
    /// records come to the same program.
    pub fn restart(&mut self) {
        let keep = self.keep;
        let config = *self.decoder.config();
        // The new decoder is lent the old one's storage, so a feed that
        // restarts again and again holds one store, not one a restart.
        *self = Self::over(self.take_storage(), config, self.capacity);
        self.keep = keep;
    }

    /// The decoder's storage, given back; the decoder is left with none.
    fn take_storage(&mut self) -> Storage {
        let config = *self.decoder.config();
        let (slots, enhancement) = std::mem::replace(&mut self.decoder, Decoder::new(&mut [], config)).into_storage();
        let (sub_pages, packets) = enhancement.into_parts();
        Storage { slots, sub_pages, packets }
    }

    /// The packets kept since the last take, oldest first.
    pub fn take_kept(&mut self) -> VecDeque<Packet> {
        std::mem::take(&mut self.kept)
    }

    fn maybe_keep(&mut self, packet: &Packet) {
        if self.keep.is_some_and(|wanted| wanted(packet)) {
            if self.kept.len() == MAX_KEPT {
                self.kept.pop_front();
            }
            self.kept.push_back(*packet);
        }
    }

    /// The number of page slots.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// The decoder.
    #[must_use]
    pub fn decoder(&self) -> &Decoder<'static> {
        &self.decoder
    }

    /// The decoder, mutably.
    pub fn decoder_mut(&mut self) -> &mut Decoder<'static> {
        &mut self.decoder
    }

    /// Packets whose address could be read, from every magazine.
    #[must_use]
    pub fn packets_received(&self) -> u64 {
        self.decoder.statistics().per_magazine.iter().map(|&packets| u64::from(packets)).sum()
    }

    /// Feeds one packet. Time advances by the packet's own time stamp when
    /// it has one, otherwise by one line period.
    pub fn push(&mut self, packet: &Packet, meta: &PacketMeta) {
        self.maybe_keep(packet);
        self.clock = match meta.timestamp_us {
            Some(stamp) if stamp >= self.clock => stamp,
            _ => self.clock.saturating_add(LINE_PERIOD_US),
        };
        self.trace_packet(packet);
        self.decoder.push(packet, meta, Instant(self.clock), &mut Self::trace_sink(self.tracing, &mut self.trace));
    }

    /// Keeps a packet's line for the trace, when tracing is on (REQ-CLI-002).
    fn trace_packet(&mut self, packet: &Packet) {
        if self.tracing {
            self.trace.push(TraceLine::Packet(crate::packet_trace::line(packet)));
        }
    }

    /// Feeds one packet received now, on the session's real clock (live
    /// sources).
    pub fn push_at(&mut self, packet: &Packet, meta: &PacketMeta, now: Instant) {
        self.maybe_keep(packet);
        self.clock = self.clock.max(now.0);
        self.trace_packet(packet);
        self.decoder.push(packet, meta, Instant(self.clock), &mut Self::trace_sink(self.tracing, &mut self.trace));
    }

    /// Lets time pass: completes pages whose packets stopped (decision
    /// E.19).
    pub fn tick(&mut self, now: Instant) {
        self.clock = self.clock.max(now.0);
        self.decoder.tick(Instant(self.clock), &mut Self::trace_sink(self.tracing, &mut self.trace));
    }

    /// Ends the input: completes every page still being received.
    pub fn finish(&mut self) {
        self.clock = self.clock.saturating_add(PAGE_COMPLETION_TIMEOUT_US.saturating_mul(2));
        self.decoder.tick(Instant(self.clock), &mut Self::trace_sink(self.tracing, &mut self.trace));
    }

    /// Every stored page, sorted by address and sub-code.
    #[must_use]
    pub fn pages(&self) -> Vec<&StoredPage> {
        let mut pages: Vec<&StoredPage> =
            self.decoder.store().pages().iter().filter(|page| page.state != PageState::Empty).collect();
        pages.sort_by_key(|page| (page.key.address, page.key.subcode));
        pages
    }

    /// The interpreted 8/30 service data, if any was received.
    #[must_use]
    pub fn service(&self) -> Option<ServiceInfo> {
        self.decoder.service().map(interpret)
    }

    /// The stored page for a request (decision E.20).
    #[must_use]
    pub fn page(&self, address: PageAddress, subcode: SubCode) -> Option<&StoredPage> {
        self.decoder.store().get(address, subcode)
    }

    /// The grid of a page as `neottx show`, `text` and `render` present it:
    /// row 0 with the status area showing the page number (decision E.10),
    /// Level 1 then the pass of the presentation level (REQ-PRF-006).
    /// `None` when the page is not stored. At Levels 2.5 and 3.5 the faults
    /// met are added to the decoder's statistics (REQ-L25-051), and at every
    /// level a designation that fell back is counted (REQ-72). With
    /// tracing on, the transitions of the level's walk are printed
    /// (REQ-FSM-010).
    pub fn grid(&mut self, key: PageKey, row24: Option<[u8; COLUMNS]>) -> Option<Grid> {
        let store = self.decoder.store();
        let page = store.find(key).and_then(|index| store.slot(index))?;
        let mut grid = Grid::EMPTY;
        let address = page.key.address;
        let mut status = [b' '; 7];
        status[0] = b'P';
        status[1..4].copy_from_slice(&address.ascii());
        let options = DisplayOptions { status, row24, ..DisplayOptions::default() };
        let magazine = self.decoder.magazine_data(address.magazine);
        let config = self.decoder.config();
        let lookup = self.decoder.enhancement_lookup();
        let mut entries = Vec::new();
        let mut keep = |entry| entries.push(TraceLine::Event(Event::Trace(entry)));
        let mut trace = TraceSink { time: Instant(self.clock), entries: &mut keep };
        build_grid_traced(&mut grid, Some(page), &magazine, config, &options, &mut trace);
        let build = PageBuild::of(page, config.level);
        let report = compose_level_traced(&mut grid, page, &magazine, &lookup, config, &options, &mut trace);
        if let Some(report) = report {
            self.decoder.record_enhancement(report.build, &report.faults);
        }
        self.decoder.record_designation(build, grid.designation_fallback);
        self.trace.extend(entries);
        self.print_trace();
        Some(grid)
    }

    /// Prints the packets and events kept for tracing, as `-vv` asks
    /// (REQ-CLI-002), and forgets them.
    pub fn print_trace(&mut self) {
        for line in self.trace.drain(..) {
            eprintln!("neottx: {line}");
        }
    }

    /// The rolling header text, for viewers searching for a page.
    #[must_use]
    pub fn rolling_header(&self) -> [u8; HEADER_DISPLAY_BYTES] {
        let mut out = [b' '; HEADER_DISPLAY_BYTES];
        let rolling = self.decoder.rolling_header();
        let clock = self.decoder.clock();
        // The rolling part and the clock fill the header's display bytes.
        for (byte, &shown) in out.iter_mut().zip(rolling.iter().chain(clock)) {
            *byte = shown;
        }
        out
    }

    /// The decoder's event sink: each event kept for tracing when tracing is
    /// on (`-vv`, REQ-FSM-010), dropped otherwise. It takes the two fields
    /// rather than the session, so that the decoder may be borrowed beside it.
    fn trace_sink(tracing: bool, trace: &mut Vec<TraceLine>) -> impl FnMut(Event) + '_ {
        move |event| {
            if tracing {
                trace.push(TraceLine::Event(event));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test reports a failure by panicking")]

    use super::*;
    use neoteletext_core::ecc::with_odd_parity;
    use neoteletext_core::packet::encode;
    use neoteletext_core::types::{ControlBits, Magazine, PageNumber};

    /// Where a session's page slots are, to tell one store from another.
    fn slots_at(session: &Session) -> *const StoredPage {
        session.decoder().store().pages().as_ptr()
    }

    // Each test asks for a capacity no other test of this crate uses, so
    // that tests running alongside cannot take its spare storage first.

    /// TODO-7982: a session that ends gives its storage to the next one of
    /// its capacity, so a command that decodes file after file holds one
    /// store, not one a file. On the old code every session leaked a new
    /// store, which can never be at the same address as one still held.
    #[test]
    fn an_ended_sessions_storage_is_lent_to_the_next() {
        const CAPACITY: usize = 3;
        let first = Session::new(Config::default(), CAPACITY);
        let at = slots_at(&first);
        drop(first);
        let second = Session::new(Config::default(), CAPACITY);
        assert_eq!(slots_at(&second), at);
        assert_eq!(second.decoder().store().pages().len(), CAPACITY);
    }

    /// TODO-7982: a restart, for every new service of a live feed, lends the
    /// new decoder the old one's storage, emptied.
    #[test]
    fn a_restart_keeps_its_storage_and_empties_it() {
        const CAPACITY: usize = 5;
        let mut session = Session::new(Config::default(), CAPACITY);
        let header = encode::header(
            Magazine::new(1).unwrap(),
            PageNumber(0x23),
            SubCode::new(0),
            ControlBits(0),
            &[with_odd_parity(b' '); HEADER_DISPLAY_BYTES],
        )
        .unwrap();
        session.push(&header, &PacketMeta::default());
        session.finish();
        assert_eq!(session.pages().len(), 1);
        let at = slots_at(&session);
        session.restart();
        assert_eq!(slots_at(&session), at);
        assert_eq!(session.capacity(), CAPACITY);
        let stored: Vec<PageKey> = session.pages().iter().map(|page| page.key).collect();
        assert_eq!(stored, []);
    }
}
