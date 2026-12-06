//! A reader of Standard MIDI Files, formats 0 and 1.
//!
//! The format is the MIDI Manufacturers Association's "Standard MIDI Files
//! 1.0" (RP-001), cited here as "SMF" with its section's name. A file is
//! a header chunk and track chunks; a track is a list of events, each a
//! delta time and a MIDI message, a system exclusive packet or a meta
//! event.
//!
//! The reader keeps what a renderer needs: every channel message, every
//! whole system exclusive message, and the tempo changes, each with its
//! absolute time in ticks, in the order a player plays them. Every length
//! is checked against the bytes present before it is used; a variable
//! length quantity is held to SMF's four bytes; running status, meta
//! lengths and system exclusive lengths are checked; a tempo of zero is
//! refused. What the reader allocates is bounded by the file's bytes, and
//! the file by [`MOST_FILE_BYTES`].

use core::fmt;

/// The most bytes of a Standard MIDI File this reader takes.
///
/// Source: own choice, a bound on memory. Every event read is kept, at
/// most one for every two bytes of the file, and an event takes 32 bytes
/// here, so a file of this size costs at most about 4.3 GB. The largest
/// files in use (orchestral scores, piano-roll exports) are a few
/// megabytes, so a file past this is not music to play.
pub const MOST_FILE_BYTES: usize = 256 * 1024 * 1024;

/// The bytes of a chunk's length (SMF, "Chunks": "a 32-bit length").
const CHUNK_LENGTH_BYTES: usize = 4;
/// The least length of the header chunk's data: format, tracks and
/// division, two bytes each (SMF, "Header Chunks": "length 6"). A longer
/// header is read and its extra bytes ignored, as SMF asks.
const HEADER_DATA_BYTES: usize = 6;
/// The most bytes of a variable-length quantity (SMF, "Conventions": "the
/// largest number which is allowed is 0FFFFFFF so that the variable-length
/// representations must fit in 32 bits").
const MOST_QUANTITY_BYTES: usize = 4;
/// The bits a byte of a variable-length quantity carries.
const QUANTITY_BITS: u32 = 7;
/// The continuation bit of a byte of a variable-length quantity.
const CONTINUATION: u8 = 0x80;
/// The status bit of a MIDI byte.
const STATUS_BIT: u8 = 0x80;
/// The bits of a status byte that name a channel message's kind.
const KIND_MASK: u8 = 0xF0;
/// A system exclusive packet's status (SMF, "Track Chunks": "F0 <length>
/// <bytes to be transmitted after F0>").
const SYSTEM_EXCLUSIVE: u8 = 0xF0;
/// An escape or continuation packet's status ("F7 <length> <all bytes to
/// be transmitted>").
const ESCAPE: u8 = 0xF7;
/// A meta event's status ("FF <type> <length> <bytes>").
const META: u8 = 0xFF;
/// The end of exclusive byte, which ends a whole system exclusive message.
const END_OF_EXCLUSIVE: u8 = 0xF7;
/// Meta event type of the end of a track (SMF, "Meta-Events": "FF 2F 00").
const META_END_OF_TRACK: u8 = 0x2F;
/// Meta event type of a tempo change ("FF 51 03 tttttt": microseconds a
/// quarter note, in three bytes).
const META_TEMPO: u8 = 0x51;
/// The tempo before any tempo change: 120 beats a minute (SMF, "Meta
/// Events", Set Tempo: "If there are no tempo events, the tempo is assumed
/// to be 120 beats per minute"), 500,000 microseconds a quarter note.
pub const DEFAULT_TEMPO: u32 = 500_000;
/// The bit of the division that says it counts SMPTE frames (SMF, "Header
/// Chunks", division: "If bit 15 of <division> is a one, delta times in a
/// file correspond to subdivisions of a second").
const SMPTE_BIT: u16 = 0x8000;
/// Microseconds in a second.
pub const MICROSECONDS_PER_SECOND: u64 = 1_000_000;

/// The chunk type of the header.
const HEADER_TYPE: &[u8; 4] = b"MThd";
/// The chunk type of a track.
const TRACK_TYPE: &[u8; 4] = b"MTrk";

/// Why a file is not a Standard MIDI File this reader plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SmfError {
    /// The file is longer than [`MOST_FILE_BYTES`].
    TooLong,
    /// The file does not begin with the header chunk `MThd`.
    NotMidi,
    /// The header chunk is shorter than six bytes.
    ShortHeader,
    /// The file is of format 2, independent sequences, which this reader
    /// does not play.
    Format(u16),
    /// The header names no track.
    NoTracks,
    /// The division is zero ticks.
    Division,
    /// A chunk's length runs past the end of the file: the chunk's offset.
    Truncated(usize),
    /// Fewer track chunks than the header names: how many were found.
    MissingTracks(u16),
    /// A variable-length quantity longer than four bytes, at this offset.
    Quantity(usize),
    /// A data byte where a status belongs, with no running status, at this
    /// offset.
    RunningStatus(usize),
    /// A status byte that has no place in a file (system common or real
    /// time), at this offset.
    Status(usize),
    /// An event runs past the end of its track: the event's offset.
    EventTruncated(usize),
    /// A channel message's data byte has its top bit set, at this offset.
    DataByte(usize),
    /// A tempo change whose data is not three bytes, or is zero, at this
    /// offset.
    Tempo(usize),
}

impl fmt::Display for SmfError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TooLong => write!(out, "the file is longer than {MOST_FILE_BYTES} bytes"),
            Self::NotMidi => write!(out, "not a Standard MIDI File: it does not begin with MThd"),
            Self::ShortHeader => write!(out, "the header chunk is shorter than 6 bytes"),
            Self::Format(format) => write!(out, "format {format}: only formats 0 and 1 are played"),
            Self::NoTracks => write!(out, "the header names no track"),
            Self::Division => write!(out, "the division is zero ticks"),
            Self::Truncated(at) => write!(out, "the chunk at byte {at} runs past the end of the file"),
            Self::MissingTracks(found) => write!(out, "only {found} track chunks, fewer than the header names"),
            Self::Quantity(at) => write!(out, "a variable-length quantity longer than 4 bytes at byte {at}"),
            Self::RunningStatus(at) => write!(out, "a data byte with no running status at byte {at}"),
            Self::Status(at) => write!(out, "a status byte that has no place in a file at byte {at}"),
            Self::EventTruncated(at) => write!(out, "the event at byte {at} runs past the end of its track"),
            Self::DataByte(at) => write!(out, "a data byte above 127 at byte {at}"),
            Self::Tempo(at) => write!(out, "a tempo change that is not three bytes, or is zero, at byte {at}"),
        }
    }
}

impl std::error::Error for SmfError {}

/// What one event of a file carries, of what a renderer plays.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A channel message: its status, and its data bytes, the second 0 for
    /// a message of one data byte.
    Channel {
        /// The status byte, kind and channel.
        status: u8,
        /// The first data byte.
        data1: u8,
        /// The second data byte, or 0.
        data2: u8,
    },
    /// A whole system exclusive message: every byte after its `F0`, the
    /// last `F7`. A message carried in several packets (SMF's "Sysex
    /// events", a packet of `F0` then packets of `F7`) is joined.
    SystemExclusive(Vec<u8>),
    /// A tempo change: microseconds a quarter note, 1 to 16,777,215.
    Tempo(u32),
}

/// One event, with its time.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Event {
    /// Ticks from the start of the file.
    pub tick: u64,
    /// What it carries.
    pub kind: Kind,
}

/// How a file counts its ticks (SMF, "Header Chunks", division).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Division {
    /// Ticks a quarter note: the time of a tick follows the tempo.
    PerQuarter(u16),
    /// Ticks a second, fixed: SMPTE frames a second times ticks a frame.
    /// The frame rate is given as a fraction, so that 29.97 is exact.
    PerSecond {
        /// Ticks a second, as the numerator of a fraction.
        numerator: u64,
        /// The fraction's denominator.
        denominator: u64,
    },
}

/// A file read: how it counts ticks, every event a renderer plays in the
/// order it plays them, and the tick at which the last track ends.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Smf {
    /// How the file counts ticks.
    pub division: Division,
    /// The events, by tick; events at one tick in the order of their
    /// tracks, and within a track in the order they stand.
    pub events: Vec<Event>,
    /// The tick of the latest event of any track, the end of track
    /// included.
    pub end: u64,
    /// System exclusive packets passed over: escape packets that continue
    /// no message, and messages left unfinished at the end of a track.
    pub passed_over: usize,
}

/// A cursor over bytes that refuses to run past them.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
    /// Where `bytes` starts in the file, for the offsets of errors.
    base: usize,
}

impl<'a> Cursor<'a> {
    /// The offset in the file of the next byte.
    fn offset(&self) -> usize {
        self.base.saturating_add(self.at)
    }

    fn is_empty(&self) -> bool {
        self.at >= self.bytes.len()
    }

    fn byte(&mut self) -> Option<u8> {
        let byte = self.bytes.get(self.at).copied()?;
        self.at = self.at.saturating_add(1);
        Some(byte)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let taken = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }

    /// A variable-length quantity: at most four bytes (SMF,
    /// "Conventions").
    fn quantity(&mut self, truncated: SmfError) -> Result<u32, SmfError> {
        let start = self.offset();
        let mut value: u32 = 0;
        for _ in 0..MOST_QUANTITY_BYTES {
            let byte = self.byte().ok_or(truncated)?;
            value = value << QUANTITY_BITS | u32::from(byte & !CONTINUATION);
            if byte & CONTINUATION == 0 {
                return Ok(value);
            }
        }
        Err(SmfError::Quantity(start))
    }
}

/// The data bytes a channel message of `status` carries (MIDI 1.0
/// Specification, Table I): one for program change and channel pressure,
/// two for the others.
const fn data_bytes(status: u8) -> usize {
    match status & KIND_MASK {
        0xC0 | 0xD0 => 1,
        _ => 2,
    }
}

/// One track's events, read whole.
fn read_track(
    bytes: &[u8],
    base: usize,
    index: usize,
    events: &mut Vec<(u64, usize, Kind)>,
) -> Result<(u64, usize), SmfError> {
    let mut cursor = Cursor { bytes, at: 0, base };
    let mut tick: u64 = 0;
    let mut running: Option<u8> = None;
    // A system exclusive message begun by an F0 packet without its F7.
    let mut open: Option<Vec<u8>> = None;
    let mut passed_over: usize = 0;
    while !cursor.is_empty() {
        let event_at = cursor.offset();
        let truncated = SmfError::EventTruncated(event_at);
        let delta = cursor.quantity(truncated)?;
        tick = tick.saturating_add(u64::from(delta));
        let first = cursor.peek().ok_or(truncated)?;
        match first {
            SYSTEM_EXCLUSIVE | ESCAPE => {
                let _ = cursor.byte();
                // SMF, "Running Status": "Sysex events and meta-events
                // cancel any running status which was in effect."
                running = None;
                let length = usize::try_from(cursor.quantity(truncated)?).map_err(|_| truncated)?;
                let packet = cursor.take(length).ok_or(truncated)?;
                let whole = packet.last() == Some(&END_OF_EXCLUSIVE);
                if first == SYSTEM_EXCLUSIVE {
                    if open.take().is_some() {
                        passed_over = passed_over.saturating_add(1);
                    }
                    if whole {
                        events.push((tick, index, Kind::SystemExclusive(packet.to_vec())));
                    } else {
                        open = Some(packet.to_vec());
                    }
                } else if let Some(mut message) = open.take() {
                    message.extend_from_slice(packet);
                    if whole {
                        events.push((tick, index, Kind::SystemExclusive(message)));
                    } else {
                        open = Some(message);
                    }
                } else {
                    // An escape: bytes to send as they are, such as real
                    // time messages, which no device here takes.
                    passed_over = passed_over.saturating_add(1);
                }
            }
            META => {
                let _ = cursor.byte();
                running = None;
                let kind = cursor.byte().ok_or(truncated)?;
                let length = usize::try_from(cursor.quantity(truncated)?).map_err(|_| truncated)?;
                let data = cursor.take(length).ok_or(truncated)?;
                match kind {
                    META_TEMPO => {
                        let &[high, middle, low] = data else { return Err(SmfError::Tempo(event_at)) };
                        let tempo = u32::from_be_bytes([0, high, middle, low]);
                        if tempo == 0 {
                            return Err(SmfError::Tempo(event_at));
                        }
                        events.push((tick, index, Kind::Tempo(tempo)));
                    }
                    // SMF: "This event is not optional ... it gives the
                    // track an exact ending point": what follows is not of
                    // the track.
                    META_END_OF_TRACK => break,
                    _ => {}
                }
            }
            _ => {
                let status = if first & STATUS_BIT == 0 {
                    running.ok_or(SmfError::RunningStatus(event_at))?
                } else {
                    let _ = cursor.byte();
                    // F1 to FE other than those above are system common
                    // and real time messages, which a file does not carry.
                    if first >= SYSTEM_EXCLUSIVE {
                        return Err(SmfError::Status(event_at));
                    }
                    running = Some(first);
                    first
                };
                let data = cursor.take(data_bytes(status)).ok_or(truncated)?;
                if data.iter().any(|&byte| byte & STATUS_BIT != 0) {
                    return Err(SmfError::DataByte(event_at));
                }
                let (data1, data2) = match *data {
                    [data1, data2] => (data1, data2),
                    [data1] => (data1, 0),
                    _ => return Err(truncated),
                };
                events.push((tick, index, Kind::Channel { status, data1, data2 }));
            }
        }
    }
    if open.is_some() {
        passed_over = passed_over.saturating_add(1);
    }
    Ok((tick, passed_over))
}

/// Reads a Standard MIDI File of format 0 or 1.
///
/// # Errors
/// An [`SmfError`] saying what breaks the format and where.
pub fn read(file: &[u8]) -> Result<Smf, SmfError> {
    if file.len() > MOST_FILE_BYTES {
        return Err(SmfError::TooLong);
    }
    let mut cursor = Cursor { bytes: file, at: 0, base: 0 };
    let chunk_type = cursor.take(HEADER_TYPE.len()).ok_or(SmfError::NotMidi)?;
    if chunk_type != HEADER_TYPE {
        return Err(SmfError::NotMidi);
    }
    let length = read_length(&mut cursor).ok_or(SmfError::ShortHeader)?;
    if length < HEADER_DATA_BYTES {
        return Err(SmfError::ShortHeader);
    }
    let header = cursor.take(length).ok_or(SmfError::Truncated(0))?;
    let &[format_high, format_low, tracks_high, tracks_low, division_high, division_low, ..] = header else {
        return Err(SmfError::ShortHeader);
    };
    let format = u16::from_be_bytes([format_high, format_low]);
    if format > 1 {
        return Err(SmfError::Format(format));
    }
    let tracks = u16::from_be_bytes([tracks_high, tracks_low]);
    if tracks == 0 {
        return Err(SmfError::NoTracks);
    }
    let division = division_of(u16::from_be_bytes([division_high, division_low]))?;

    let mut events: Vec<(u64, usize, Kind)> = Vec::new();
    let mut end: u64 = 0;
    let mut passed_over: usize = 0;
    let mut found: u16 = 0;
    while found < tracks && !cursor.is_empty() {
        let chunk_at = cursor.offset();
        let chunk_type = cursor.take(HEADER_TYPE.len()).ok_or(SmfError::Truncated(chunk_at))?;
        let length = read_length(&mut cursor).ok_or(SmfError::Truncated(chunk_at))?;
        let data_at = cursor.offset();
        let data = cursor.take(length).ok_or(SmfError::Truncated(chunk_at))?;
        // SMF, "Chunks": "Programs should expect alien chunks and treat
        // them as if they weren't there."
        if chunk_type != TRACK_TYPE {
            continue;
        }
        let (track_end, track_passed_over) = read_track(data, data_at, usize::from(found), &mut events)?;
        end = end.max(track_end);
        passed_over = passed_over.saturating_add(track_passed_over);
        found = found.saturating_add(1);
    }
    if found < tracks {
        return Err(SmfError::MissingTracks(found));
    }
    // Stable: events at one tick keep their tracks' order, and within a
    // track their own.
    events.sort_by_key(|&(tick, track, _)| (tick, track));
    let events = events.into_iter().map(|(tick, _, kind)| Event { tick, kind }).collect();
    Ok(Smf { division, events, end, passed_over })
}

/// A chunk's length, four bytes, most significant first.
fn read_length(cursor: &mut Cursor<'_>) -> Option<usize> {
    let bytes = cursor.take(CHUNK_LENGTH_BYTES)?;
    let &[a, b, c, d] = bytes else { return None };
    usize::try_from(u32::from_be_bytes([a, b, c, d])).ok()
}

/// The division's meaning (SMF, "Header Chunks").
fn division_of(division: u16) -> Result<Division, SmfError> {
    if division & SMPTE_BIT == 0 {
        if division == 0 {
            return Err(SmfError::Division);
        }
        return Ok(Division::PerQuarter(division));
    }
    let [frames, ticks_per_frame] = division.to_be_bytes();
    // The upper byte is the frame rate negated, in two's complement: -24,
    // -25, -29 (30 drop frame, 29.97) or -30.
    let frames = frames.wrapping_neg();
    let (numerator, denominator) = match frames {
        24 | 25 | 30 => (u64::from(frames), 1),
        // SMF: "-29 corresponds to 30 drop frame": 30000 / 1001 frames a
        // second.
        29 => (30_000, 1_001),
        _ => return Err(SmfError::Division),
    };
    if ticks_per_frame == 0 {
        return Err(SmfError::Division);
    }
    Ok(Division::PerSecond { numerator: numerator.saturating_mul(u64::from(ticks_per_frame)), denominator })
}

/// Turns ticks into samples at a rate, following the tempo changes in
/// order: each event's sample is computed from the exact time of its tick,
/// rounded to the nearest sample, so no rounding passes from one event to
/// the next.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    division: Division,
    rate: u64,
    /// The tick of the last tempo change, and the time it falls at, in
    /// units of one microsecond divided by ticks a quarter.
    tempo_tick: u64,
    tempo_time: u128,
    tempo: u32,
}

impl Clock {
    /// A clock for `division` at `rate` samples a second, at the default
    /// tempo.
    #[must_use]
    pub fn new(division: Division, rate: u32) -> Self {
        Self { division, rate: u64::from(rate), tempo_tick: 0, tempo_time: 0, tempo: DEFAULT_TEMPO }
    }

    /// The time of `tick` in microseconds times ticks a quarter, for a
    /// file counted in quarters; `tick` is at or after the last tempo
    /// change.
    fn scaled_time(&self, tick: u64) -> u128 {
        let since = u128::from(tick.saturating_sub(self.tempo_tick));
        self.tempo_time.saturating_add(since.saturating_mul(u128::from(self.tempo)))
    }

    /// A tempo change at `tick`, at or after the last.
    pub fn set_tempo(&mut self, tick: u64, tempo: u32) {
        self.tempo_time = self.scaled_time(tick);
        self.tempo_tick = tick;
        self.tempo = tempo;
    }

    /// The sample of `tick`, at or after the last tempo change: the
    /// nearest, a half rounded up.
    #[must_use]
    pub fn sample(&self, tick: u64) -> u64 {
        let rate = u128::from(self.rate);
        let (numerator, denominator) = match self.division {
            Division::PerQuarter(per_quarter) => (
                self.scaled_time(tick).saturating_mul(rate),
                u128::from(MICROSECONDS_PER_SECOND).saturating_mul(u128::from(per_quarter)),
            ),
            Division::PerSecond { numerator, denominator } => {
                (u128::from(tick).saturating_mul(u128::from(denominator)).saturating_mul(rate), u128::from(numerator))
            }
        };
        let rounded = numerator.saturating_add(denominator / 2).checked_div(denominator).unwrap_or(0);
        u64::try_from(rounded).unwrap_or(u64::MAX)
    }
}
