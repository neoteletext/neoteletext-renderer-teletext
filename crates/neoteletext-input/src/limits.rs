//! The input system's limits and its one page check (DOC-1781 and DOC-1782):
//! every bound a message, a record or a session is held to.

use crate::{control, wire};

/// The protocol version HELLO and WELCOME carry (DOC-1921), and the
/// number in the push connection's subprotocol, which the wire vectors'
/// test asserts agrees with it. Version 10 is version 8 with the page rule
/// table in its second form: record types 21 to 33, the events
/// `RULE_EVENT`, `PAGE_STATE` and `RULES_FAULT`, the OBJECT record's tag 9,
/// the Cue Point event in a block, and the rule that a viewer's input
/// travels only inside a `RULE_EVENT`; version 9, the first form's, was
/// never deployed and is not kept (DEC-6522, DEC-6587, RULE-49). Version 11
/// is version 10 with capability bit 26,
/// [`MAGAZINE_SOUND_CAP`](crate::caps::MAGAZINE_SOUND_CAP), and what it
/// gates (REQ-6927 items 1 and 2), and with painting as a show: the PAINT
/// record and the rule table's trigger 22, `painted`, which a receiver of
/// version 10 would refuse a whole table for, so a channel sends neither
/// on a connection of version 10 (DEC-7031, DEC-7074 items 1 and 2).
/// Version 12 is version 11 with frame numbers and counts of the
/// animation records in two bytes (DEC-8346): the `frame` and `cycle`
/// operations' frames, in the ANIMATE record and the rule table's commands
/// and bindings; the ANIMATE record's count; the SPRITES record's frame
/// count; the `NAPLPS_OBJECTS` record's count and frame count, and its
/// flag bit 0 MERGE in place of ONE; and an object's frame in `PAGE_STATE`.
/// Nothing else differs. It is the only version spoken: those records'
/// bytes changed in place, so versions 10 and 11 are not kept (the owner's
/// rule for formats in development; RULE-49), and [`OLDEST_VERSION`] is
/// the same. Every other version is refused both ways.
pub const VERSION: u32 = 12;
/// The oldest protocol version spoken (REQ-6927 item 2, DEC-6953 item 1):
/// a receiver still connects to a channel of this version, and a channel
/// still takes a receiver of it. Version 12 alone since DEC-8346.
pub const OLDEST_VERSION: u32 = 12;
const _: () = assert!(OLDEST_VERSION <= VERSION);

/// Whether `version` is a protocol version this crate speaks:
/// [`OLDEST_VERSION`] to [`VERSION`].
#[must_use]
pub const fn speaks(version: u32) -> bool {
    version >= OLDEST_VERSION && version <= VERSION
}
/// The most bytes in one binary message (DOC-1918, REQ-INT-101): room
/// for a SELECT with the longest page parameters (DEC-1715).
pub const MAX_MESSAGE: usize = 8192;
/// The most bytes of a SELECT's page parameters (DOC-1753, DEC-1715): no
/// address has more, so every address the map accepts can be selected.
pub const MAX_PAGE_PARAMETERS: usize = neoteletext_core::limits::MAX_URL_LENGTH;
/// The most bytes of a PASTE's text (DOC-1941, REQ-INT-103).
pub const MAX_PASTE: usize = 4000;
/// The most bytes of a COMPOSE preedit (DOC-1941).
pub const MAX_COMPOSE: usize = 256;
/// The most bytes of a KEY's text (DOC-1935).
pub const MAX_KEY_TEXT: usize = 32;
/// The most bytes of HELLO's user agent string (DOC-1932).
pub const MAX_AGENT: usize = 64;
/// Cells across a page (DOC-1942): always 40 (DEC-1636, REQ-1643).
pub const MAX_COLUMNS: u32 = neoteletext_core::consts::COLUMNS as u32;
/// Rows of a page: header, 23 rows and the Fastext row (DOC-1942).
pub const MAX_ROWS: u32 = 25;
/// The most input units a second (DOC-1943, REQ-INT-109): qrkeyboard's
/// relay limit.
pub const MAX_PER_SECOND: u32 = 120;
/// How long a receiver waits for WELCOME (DOC-1921).
pub const WELCOME_TIMEOUT_MS: u32 = 10_000;
/// The most contacts on the page at once (DOC-1939, REQ-RCH-043): ten
/// fingers. The first is MOUSE's, the others TOUCH's.
pub const MAX_CONTACTS: usize = 10;
/// The highest TOUCH `id`: contact 0 is MOUSE's.
pub const MAX_TOUCH_ID: u8 = (MAX_CONTACTS - 1) as u8;
/// The pointer's moves a second (REQ-RCH-031): at most one in each period
/// of 1000/60 ms, the display's refresh (the owner's decision of 28 October
/// 2026). The period is not a whole number of microseconds, so the pacer
/// counts it exactly ([`crate::pace`]).
pub const MOVES_PER_SECOND: u64 = 60;
/// The bytes of a session's token (DOC-1923, REQ-RCH-013): 128 bits from
/// the channel's cryptographic generator, which no one can guess within
/// the session's hold.
pub const TOKEN_BYTES: usize = 16;
/// How long a channel that set RESUME holds a session whose connection was
/// lost, at least (DOC-1923): longer than the push connection's first
/// five retries, 1, 2, 4, 8 and 16 s (the engine's `PUSH_RETRY_FIRST_US`,
/// doubling), so a reconnection after a short break resumes.
pub const RESUME_HOLD_MS: u32 = 32_000;
/// The bytes of unacknowledged messages a resumable receiver keeps to send
/// again (DOC-1923): four pastes and more. It is not four of
/// [`MAX_MESSAGE`], because only SELECT reaches that, and it is never kept.
pub const RESEND_BYTES: usize = 2 * MAX_MESSAGE;

// A TOUCH id fits its byte, and every id from 1 is a contact.
const _: () = assert!(MAX_CONTACTS > 1 && MAX_CONTACTS <= 1 + u8::MAX as usize);
// A PASTE, its event byte, type, stamp and length, fits a message.
const _: () = assert!(MAX_PASTE + 2 + crate::event::STAMP_BYTES + wire::MAX_VARINT <= MAX_MESSAGE);
// A SELECT, its event byte, type and length, its place and the longest
// parameters, fits a message.
const _: () = assert!(MAX_PAGE_PARAMETERS + 2 + wire::MAX_VARINT + crate::event::SELECT_PLACE < MAX_MESSAGE);
// Section 7.2: a control message is at most 26 bytes, so its record, with
// the frame's 8, is the 34 bytes of one fragment.
const _: () = assert!(control::MAX_BODY == 26);

/// The highest page number a record may name: magazine 8 (written 0 on
/// air), page FF. Pages with hexadecimal digits are addressable though no
/// viewer types them (EN 300 706 clause 7.1.2), so a channel may use them.
pub const LAST_ADDRESSABLE_PAGE: u16 = neoteletext_core::limits::LAST_PAGE_ADDRESS;

/// Whether `page` is a page number in the form records carry: magazine 1
/// to 8 then two hexadecimal page digits.
#[must_use]
pub const fn is_page(page: u16) -> bool {
    page >= neoteletext_core::consts::FIRST_PAGE && page <= LAST_ADDRESSABLE_PAGE
}
