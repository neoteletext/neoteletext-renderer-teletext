//! The channel's records on its push connection beside its pages
//! (DOC-1951): the index (type 6), LOG
//! (type 7), LINKS (type 9), SUBPAGES (type 10),
//! REDIRECT (type 11), DENIED (type 12), and viewer state's
//! `STATE_CHALLENGE`, `STATE_END` and `STATE_KEEP_OFFER` (types 18 to 20),
//! and those of the page rule table and animation (neoteletext-common's
//! page-rules.md and animation.md): RULES (type 21), `RULES_QUERY` (22),
//! ANIMATE (23), SPRITES (24), SHEET (26), FRAME
//! (27), the six commands `LOCAL_MIDI`, VARIABLE, TIMER, REPORT, RUN and
//! SEQUENCE (28 to 33), PAINT (35; DEC-7031), `SCRIPT_REF` (37;
//! neoteletext-common's DEC-7287 item 10), and the pictures of the 960 by
//! 540 screens, NAPLPS (38), `NAPLPS_OBJECTS` (39) and REGIS (40; DEC-7716
//! item 8, DEC-7792 item 8), in the audio profile's
//! record frame
//! (REQ-AUD-003) on data channel 12, packet 4/31, cut into as many
//! fragments as a record needs (DOC-1952).
//!
//! Each record's encoder writes its packets through a callback, so it
//! allocates nothing, and checks what it writes with its reader, so a
//! server can never send what a receiver refuses. [`RecordReader`]
//! reassembles a push stream's fragments and reads the records it carries.
//!
//! The picture types of the screens before 960 by 540, REGIS (14), NAPLPS
//! (17) and `NAPLPS_OBJECTS` (25), are retired and refused: a reader gives
//! one as [`Read::Retired`], whose [`RetiredPicture::message`] names the
//! `neottx` command that converts it (DEC-7716 item 8, DEC-7792 item 8).

/// The most bytes of a record's body (REQ-AUD-003): the audio profile's
/// record frame holds no more.
pub use neoteletext_audio::MAX_FRAMED_BODY;
use neoteletext_audio::MAX_FRAMED_RECORD;
/// The bytes of a record one packet 4/31 carries, so that a reader of a
/// file of records can bound it by the records it may hold (PAR-8).
pub use neoteletext_audio::idl::FRAGMENT_DATA;
use neoteletext_audio::idl::{MAX_FRAGMENTS, Reassembler, fragment, packet};
use neoteletext_audio::record::{RecordError, record_length, split, write};
use neoteletext_core::consts::PACKET_BYTES;
use neoteletext_core::packet::Packet;

pub mod animate;
pub mod commands;
pub mod denied;
pub mod drawing_links;
pub mod frame;
pub mod index;
pub mod links;
pub mod log;
pub mod naplps_objects;
pub mod paint;
pub mod redirect;
pub mod regis;
pub mod regis_cursor;
pub mod rules;
pub mod script_ref;
pub mod sheet;
pub mod sprites;
pub mod state;
pub mod subpages;

pub use commands::{TYPE_LOCAL_MIDI, TYPE_REPORT, TYPE_RUN, TYPE_SEQUENCE, TYPE_TIMER, TYPE_VARIABLE, body_check};
pub use neoteletext_audio::record::{
    RETIRED_TYPE_NAPLPS, RETIRED_TYPE_NAPLPS_OBJECTS, RETIRED_TYPE_REGIS, TYPE_ANIMATE, TYPE_DENIED,
    TYPE_DRAWING_LINKS, TYPE_FRAME, TYPE_INDEX, TYPE_LINKS, TYPE_LOG, TYPE_NAPLPS, TYPE_NAPLPS_OBJECTS, TYPE_PAINT,
    TYPE_REDIRECT, TYPE_REGIS, TYPE_REGIS_CURSOR, TYPE_RULES, TYPE_RULES_QUERY, TYPE_SCRIPT_REF, TYPE_SHEET,
    TYPE_SPRITES, TYPE_SUBPAGES,
};

// ANIM-1: the rule table's ticks and the core's are one clock's. The rule
// table's crate has no dependency (page-rules.md RULE-56) and the core
// none either (REQ-GEN-017), so each states the figure, and here, where
// both are linked, they are held equal.
const _: () =
    assert!(neoteletext_rules::limits::TICKS_PER_SECOND == neoteletext_core::consts::PRESENTATION_TICKS_PER_SECOND);

// The rule table's crate has no dependency (page-rules.md RULE-56), so it
// states the page and sub-code bounds itself; here both are linked, and
// they are the core's.
const _: () = assert!(
    neoteletext_rules::limits::SUBCODE_MASK == neoteletext_core::limits::SUBCODE_MASK
        && neoteletext_rules::limits::LAST_SUBCODE == neoteletext_core::limits::LAST_SUBPAGE_CODE
        && neoteletext_rules::limits::LAST_PAGE == neoteletext_core::limits::LAST_PAGE_ADDRESS
        && neoteletext_rules::limits::FIRST_PAGE == neoteletext_core::limits::FIRST_PAGE_ADDRESS
);

/// Why a record was refused: it is discarded whole, and its packets are
/// counted as invalid (REQ-1462, DOC-1952).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecordFault {
    /// The frame failed: its length, CRC-32 or version.
    Frame(RecordError),
    /// A field outside its range, and which.
    BadValue(&'static str),
    /// Bytes after the last field, or a field cut short.
    Length,
    /// A picture record of a type retired with the screens before 960 by
    /// 540 (DEC-7716 item 8, DEC-7792 item 8).
    Retired(RetiredPicture),
}

/// A picture record's type retired with the screens before 960 by 540: a
/// stream states no screen, so its bytes under the new screen's type would
/// draw wrong without an error (DEC-7716 item 8, DEC-7792 item 8). Every
/// reader refuses one, and says which command converts it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RetiredPicture {
    /// Type 14: ReGIS drawn on the VT340's 800 by 480 screen.
    Regis,
    /// Type 17: NAPLPS drawn on the 480 by 460 display area of the
    /// teletext raster.
    Naplps,
    /// Type 25: NAPLPS objects on the 480 by 500 teletext raster.
    NaplpsObjects,
}

impl RetiredPicture {
    /// The retired picture type `kind` is, if it is one.
    #[must_use]
    pub const fn of(kind: u8) -> Option<Self> {
        match kind {
            RETIRED_TYPE_REGIS => Some(Self::Regis),
            RETIRED_TYPE_NAPLPS => Some(Self::Naplps),
            RETIRED_TYPE_NAPLPS_OBJECTS => Some(Self::NaplpsObjects),
            _ => None,
        }
    }

    /// The record type.
    #[must_use]
    pub const fn kind(self) -> u8 {
        match self {
            Self::Regis => RETIRED_TYPE_REGIS,
            Self::Naplps => RETIRED_TYPE_NAPLPS,
            Self::NaplpsObjects => RETIRED_TYPE_NAPLPS_OBJECTS,
        }
    }

    /// Why it is refused and what converts it, in a sentence for a
    /// channel's author or a receiver's console.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Regis => {
                "a REGIS record of type 14, ReGIS for the 800 by 480 screen, which is retired: \
                 convert the picture to the 960 by 540 screen with `neottx regis-convert`"
            }
            Self::Naplps => {
                "a NAPLPS record of type 17, NAPLPS for the 480 by 460 display area, which is retired: \
                 convert the picture to the 960 by 540 raster with `neottx naplps-convert`"
            }
            Self::NaplpsObjects => {
                "a NAPLPS_OBJECTS record of type 25, objects on the 480 by 500 raster, which is retired: \
                 give the objects again on the 960 by 540 raster, and convert the picture with \
                 `neottx naplps-convert`"
            }
        }
    }
}

impl From<RecordError> for RecordFault {
    fn from(error: RecordError) -> Self {
        Self::Frame(error)
    }
}

/// Whether `packet` is one of the carriage the channel's records come on:
/// a fragment on the audio profile's data channel (DOC-1951), of whatever
/// record. A program that is handed a stream's packets one by one keeps
/// these for its [`RecordReader`].
#[must_use]
pub fn is_record_packet(packet: &Packet) -> bool {
    fragment(packet).is_some()
}

/// The fragments a record of `body` bytes takes (DOC-1952).
#[must_use]
pub const fn fragments(body: usize) -> usize {
    record_length(body).div_ceil(FRAGMENT_DATA)
}

/// The most bytes of packets 4/31 that one sub-page's picture takes in a
/// static channel's file when its stream is `stream_bytes` long (PAR-8):
/// the stream cut into REGIS or NAPLPS records of [`regis::MAX_DATA`]
/// bytes each, one `NAPLPS_OBJECTS` record, the drawing links in at most
/// [`drawing_links::MAX_PARTS`] records and one `REGIS_CURSOR`, each record
/// at its largest. A reader of such a file bounds it by its teletext
/// packets' bound plus this, so that it reads every picture a writer may
/// write and nothing larger.
#[must_use]
pub const fn picture_records_bytes(stream_bytes: usize) -> usize {
    // A stream's record is full but for its last: MAX_DATA bytes of the
    // stream and its fixed fields fill the frame's largest body.
    let stream = stream_bytes.div_ceil(regis::MAX_DATA).saturating_mul(fragments(MAX_FRAMED_BODY));
    let objects = fragments(naplps_objects::MAX_BYTES);
    let links = drawing_links::MAX_PARTS.saturating_mul(fragments(MAX_FRAMED_BODY));
    let cursor = fragments(regis_cursor::BYTES);
    stream.saturating_add(objects).saturating_add(links).saturating_add(cursor).saturating_mul(PACKET_BYTES)
}

/// Writes a record of type `kind` around `body` as packets 4/31 of audio
/// service `service`, record id `record_id`, each given to `out` in order,
/// fragment 0 first. Returns the packets written, or `None` when the body
/// is over the frame's largest.
pub fn write_packets(kind: u8, body: &[u8], service: u8, record_id: u8, out: &mut dyn FnMut(Packet)) -> Option<usize> {
    let mut record = [0_u8; MAX_FRAMED_RECORD];
    let length = write(kind, body, &mut record)?;
    let bytes = record.get(..length)?;
    let count = bytes.len().div_ceil(FRAGMENT_DATA);
    for (index, chunk) in bytes.chunks(FRAGMENT_DATA).enumerate() {
        let index = u8::try_from(index).ok()?;
        let last = usize::from(index).saturating_add(1) == count;
        out(packet(service, record_id, index, last, chunk));
    }
    Some(count)
}

/// Reads a big-endian `u16` at the front of `bytes`, and what follows it.
pub(crate) fn take_u16(bytes: &[u8]) -> Result<(u16, &[u8]), RecordFault> {
    let (head, rest) = bytes.split_at_checked(2).ok_or(RecordFault::Length)?;
    let head: [u8; 2] = head.try_into().map_err(|_| RecordFault::Length)?;
    Ok((u16::from_be_bytes(head), rest))
}

/// Reads a page and a sub-code, `0x0000` to `0x3F7E`, at the front of
/// `bytes`, and what follows them: how the records of a sub-page begin.
pub(crate) fn take_place(
    bytes: &[u8],
) -> Result<(neoteletext_core::types::PageAddress, neoteletext_core::types::SubCode, &[u8]), RecordFault> {
    use neoteletext_core::limits::{LAST_SUBPAGE_CODE, SUBCODE_MASK};
    let (page, rest) = take_u16(bytes)?;
    let page = neoteletext_core::types::PageAddress::from_mpp(page).ok_or(RecordFault::BadValue("page"))?;
    let (subcode, rest) = take_u16(rest)?;
    if subcode > LAST_SUBPAGE_CODE || subcode & !SUBCODE_MASK != 0 {
        return Err(RecordFault::BadValue("sub-code"));
    }
    Ok((page, neoteletext_core::types::SubCode::new(subcode), rest))
}

/// One record the reader accepted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChannelRecord<'a> {
    /// A part of the channel's index (DOC-1955).
    Index(index::IndexRecord<'a>),
    /// A log line for the channel's author (DOC-1956).
    Log(log::LogRecord<'a>),
    /// A sub-page's Link Extension links (DOC-1958).
    Links(links::LinksRecord<'a>),
    /// A part of a page's list of sub-pages (DOC-1959).
    SubPages(subpages::SubPagesRecord<'a>),
    /// A channel's redirect (DOC-1960).
    Redirect(redirect::RedirectRecord<'a>),
    /// A selection refused, or a program not answering (DOC-1961).
    Denied(denied::DeniedRecord<'a>),
    /// Bytes of a sub-page's ReGIS on the 960 by 540 screen (DEC-6335,
    /// DEC-7792 item 8).
    Regis(regis::RegisRecord<'a>),
    /// Bytes of a sub-page's NAPLPS on the 960 by 540 raster (REQ-6408
    /// item 2, DEC-7716 item 8), in the REGIS record's form: page,
    /// sub-code, generation, offset and data.
    Naplps(regis::RegisRecord<'a>),
    /// The numbered drawings of a sub-page's ReGIS picture that are links
    /// (REQ-6370).
    DrawingLinks(drawing_links::DrawingLinksRecord<'a>),
    /// The numbered drawing that is a ReGIS sub-page's cursor (REQ-6371).
    RegisCursor(regis_cursor::RegisCursorRecord),
    /// A challenge for the viewer's key (VS-204, VS-205).
    StateChallenge(state::StateChallenge),
    /// Delete the viewer's key with this identifier (VS-204).
    StateEnd(state::StateEnd),
    /// The channel suggests that the viewer have it remember them (VS-208).
    StateKeepOffer,
    /// A page's rule table (page-rules.md RULE-41), not yet decoded.
    Rules(rules::RulesRecord<'a>),
    /// A query of a page's rule state (RULE-47).
    RulesQuery(rules::RulesQueryRecord),
    /// Animation operations for a sub-page (animation.md ANIM-6).
    Animate(animate::AnimateRecord<'a>),
    /// A sub-page's teletext sprites (ANIM-7).
    Sprites(sprites::SpritesRecord<'a>),
    /// A sub-page's NAPLPS objects (ANIM-11).
    NaplpsObjects(naplps_objects::NaplpsObjectsRecord<'a>),
    /// Bytes of a page's sprite sheet (ANIM-17).
    Sheet(sheet::SheetRecord<'a>),
    /// The begin or the end of an atomic frame (ANIM-2).
    Frame(frame::FrameRecord),
    /// One MIDI message to a local sound (page-rules.md RULE-21).
    LocalMidi(commands::CommandRecord<'a>),
    /// A change of one of a page's variables (RULE-99).
    Variable(commands::CommandRecord<'a>),
    /// A start or a stop of one of a page's timers (RULE-100).
    Timer(commands::CommandRecord<'a>),
    /// A report asked of a page (RULE-22).
    Report(commands::CommandRecord<'a>),
    /// A run of a group of a page's rule table (RULE-102).
    Run(commands::CommandRecord<'a>),
    /// A start or a stop of a sequence (RULE-103).
    Sequence(commands::CommandRecord<'a>),
    /// How one generation of a page's ReGIS or NAPLPS stream is painted
    /// (DEC-7031 item 1).
    Paint(paint::PaintRecord),
    /// The file name of a sub-page's script (DEC-7287 item 10).
    ScriptRef(script_ref::ScriptRefRecord),
}

/// What one packet gave the reader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Read<'a> {
    /// Nothing yet: a fragment of a record still incomplete, or a packet
    /// that is not one of these records.
    Nothing,
    /// A whole record, checked.
    Record(ChannelRecord<'a>),
    /// A damaged fragment, or a whole record refused: this many packets
    /// are invalid.
    Invalid(usize),
    /// A whole record of a retired picture type, its frame and CRC-32
    /// checked, refused as [`Read::Invalid`] is but saying what it was, so
    /// that a receiver can say what converts it (DEC-7716 item 8, DEC-7792
    /// item 8). `body` is the record's body, for a converter.
    Retired {
        /// Which retired type.
        picture: RetiredPicture,
        /// The record's body, unread.
        body: &'a [u8],
        /// The packets it took, all invalid.
        packets: usize,
    },
}

/// Reassembles the index, LOG, LINKS, SUBPAGES, REDIRECT, DENIED and viewer-state records from a push stream's
/// packets (DOC-1952). A record is followed from its fragment 0, which
/// names its type, so the audio profile's records and the one-fragment
/// cursor and control records, which other readers take, are never copied
/// here.
pub struct RecordReader {
    reassembler: Reassembler<1, { MAX_FRAGMENTS * FRAGMENT_DATA }>,
    /// The service and record id of the record being reassembled.
    following: Option<(u8, u8)>,
}

impl Default for RecordReader {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordReader {
    /// A reader with nothing in flight.
    #[must_use]
    pub const fn new() -> Self {
        Self { reassembler: Reassembler::new(), following: None }
    }

    /// Forgets the record in flight, as a new connection does.
    pub fn clear(&mut self) {
        self.reassembler.clear();
        self.following = None;
    }

    /// Reads one packet of the stream.
    pub fn push(&mut self, packet: &Packet) -> Read<'_> {
        self.push_counted(packet).0
    }

    /// Reads one packet of the stream, and gives with a whole record the
    /// packets it took, so that a receiver that refuses a sending across
    /// its records can count each of them invalid (REQ-1462). The count is
    /// 0 for anything but [`Read::Record`].
    pub fn push_counted(&mut self, packet: &Packet) -> (Read<'_>, usize) {
        let Some(result) = fragment(packet) else { return (Read::Nothing, 0) };
        let Ok(fragment) = result else { return (Read::Invalid(1), 0) };
        if fragment.index == 0 {
            let kind = fragment.data.get(1).copied().unwrap_or(0);
            if !matches!(
                kind,
                TYPE_INDEX
                    | TYPE_LOG
                    | TYPE_LINKS
                    | TYPE_SUBPAGES
                    | TYPE_REDIRECT
                    | TYPE_DENIED
                    | TYPE_REGIS
                    | TYPE_DRAWING_LINKS
                    | TYPE_REGIS_CURSOR
                    | TYPE_NAPLPS
                    | state::TYPE_STATE_CHALLENGE
                    | state::TYPE_STATE_END
                    | state::TYPE_STATE_KEEP_OFFER
                    | TYPE_RULES
                    ..=TYPE_SEQUENCE | TYPE_PAINT | TYPE_SCRIPT_REF
                    | TYPE_NAPLPS_OBJECTS
                    // The retired picture types are followed to be refused by
                    // name; 25, NAPLPS_OBJECTS's, lies in the range above.
                    | RETIRED_TYPE_REGIS | RETIRED_TYPE_NAPLPS
            ) {
                return (Read::Nothing, 0);
            }
            self.reassembler.clear();
            self.following = Some((fragment.service, fragment.record));
        } else if self.following != Some((fragment.service, fragment.record)) {
            return (Read::Nothing, 0);
        }
        let Some((_, bytes)) = self.reassembler.push(&fragment) else { return (Read::Nothing, 0) };
        self.following = None;
        let packets = bytes.len().div_ceil(FRAGMENT_DATA);
        match read_record(bytes) {
            Ok(record) => (Read::Record(record), packets),
            Err(RecordFault::Retired(picture)) => {
                let body = split(bytes).map_or(&[][..], |(_, body)| body);
                (Read::Retired { picture, body, packets }, 0)
            }
            Err(_) => (Read::Invalid(packets), 0),
        }
    }
}

/// Reads one whole record of the types this reader follows, frame and CRC included.
///
/// # Errors
/// The frame's failures, another record type, or any field of the
/// record's layout.
pub fn read_record(bytes: &[u8]) -> Result<ChannelRecord<'_>, RecordFault> {
    let (kind, body) = split(bytes)?;
    match kind {
        TYPE_INDEX => index::read(body).map(ChannelRecord::Index),
        TYPE_LOG => log::read(body).map(ChannelRecord::Log),
        TYPE_LINKS => links::read(body).map(ChannelRecord::Links),
        TYPE_SUBPAGES => subpages::read(body).map(ChannelRecord::SubPages),
        TYPE_REDIRECT => redirect::read(body).map(ChannelRecord::Redirect),
        TYPE_DENIED => denied::read(body).map(ChannelRecord::Denied),
        TYPE_REGIS => regis::read(body).map(ChannelRecord::Regis),
        TYPE_DRAWING_LINKS => drawing_links::read(body).map(ChannelRecord::DrawingLinks),
        TYPE_REGIS_CURSOR => regis_cursor::read(body).map(ChannelRecord::RegisCursor),
        // The body is the REGIS record's: a stream of a sub-page's bytes.
        TYPE_NAPLPS => regis::read(body).map(ChannelRecord::Naplps),
        state::TYPE_STATE_CHALLENGE => state::read_challenge(body).map(ChannelRecord::StateChallenge),
        state::TYPE_STATE_END => state::read_end(body).map(ChannelRecord::StateEnd),
        state::TYPE_STATE_KEEP_OFFER => state::read_keep_offer(body).map(|()| ChannelRecord::StateKeepOffer),
        TYPE_RULES => rules::read(body).map(ChannelRecord::Rules),
        TYPE_RULES_QUERY => rules::read_query(body).map(ChannelRecord::RulesQuery),
        TYPE_ANIMATE => animate::read(body).map(ChannelRecord::Animate),
        TYPE_SPRITES => sprites::read(body).map(ChannelRecord::Sprites),
        TYPE_NAPLPS_OBJECTS => naplps_objects::read(body).map(ChannelRecord::NaplpsObjects),
        TYPE_SHEET => sheet::read(body).map(ChannelRecord::Sheet),
        TYPE_FRAME => frame::read(body).map(ChannelRecord::Frame),
        TYPE_LOCAL_MIDI => commands::read(kind, body).map(ChannelRecord::LocalMidi),
        TYPE_VARIABLE => commands::read(kind, body).map(ChannelRecord::Variable),
        TYPE_TIMER => commands::read(kind, body).map(ChannelRecord::Timer),
        TYPE_REPORT => commands::read(kind, body).map(ChannelRecord::Report),
        TYPE_RUN => commands::read(kind, body).map(ChannelRecord::Run),
        TYPE_SEQUENCE => commands::read(kind, body).map(ChannelRecord::Sequence),
        TYPE_PAINT => paint::read(body).map(ChannelRecord::Paint),
        TYPE_SCRIPT_REF => script_ref::read(body).map(ChannelRecord::ScriptRef),
        _ => Err(RetiredPicture::of(kind).map_or(RecordFault::BadValue("record type"), RecordFault::Retired)),
    }
}

#[cfg(test)]
mod tests;
