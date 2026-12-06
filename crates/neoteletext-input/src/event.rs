//! The input stream, receiver to channel (DOC-1781,
//! REQ-INT-101 to REQ-INT-104): raw UTF-8 text, and events that
//! begin with `0xFF`, which never occurs in UTF-8.
//!
//! [`write()`] encodes one item and checks it with the reader, so a sender can
//! never write what a channel refuses; [`read`] decodes one item from bytes
//! that may end early, which [`read_message`] and [`StreamDecoder`] build on.

use crate::wire::WireError;

/// The byte that begins every event.
pub const EVENT: u8 = 0xFF;

/// Core event types (DOC-1931).
pub const KEY: u8 = 0x01;
/// A mouse button or move.
pub const MOUSE: u8 = 0x02;
/// The wheel.
pub const WHEEL: u8 = 0x03;
/// A paste.
pub const PASTE: u8 = 0x04;
/// The receiver has the focus.
pub const FOCUS_IN: u8 = 0x05;
/// The receiver lost the focus.
pub const FOCUS_OUT: u8 = 0x06;
/// The page's size.
pub const RESIZE: u8 = 0x07;
/// An input method's preedit.
pub const COMPOSE: u8 = 0x08;
/// The session's first event.
pub const HELLO: u8 = 0x09;
/// The last core type defined; core types beyond it, to `0x3F`, are refused.
/// Type `0x0A` was PAGE until DEC-1538 (REQ-1556): it is unused.
const LAST_CORE: u8 = HELLO;
/// The core types' range.
const CORE_LAST_TYPE: u8 = 0x3F;
/// Extension types: a length, then a payload a receiver may skip.
pub const FIRST_EXTENSION: u8 = 0x40;
/// The last extension type.
pub const LAST_EXTENSION: u8 = 0x7F;
/// What ends an address's page parameters and so never appears in them
/// (RFC 3986 section 3.5).
const FRAGMENT_MARK: u8 = b'#';
/// Between a query's pairs (DOC-1913).
const PAIR_MARK: u8 = b'&';
/// Between a pair's name and value.
const VALUE_MARK: u8 = b'=';
/// SELECT's type, an extension (DOC-1753, REQ-INT-140): the
/// page and sub-page the connection has selected; a channel that does not know it
/// skips it.
pub const SELECT: u8 = 0x40;
/// Digits of a page in SELECT's text (DOC-1908).
const PAGE_DIGITS: usize = 3;
/// Digits of a sub-code in SELECT's text (DOC-1908).
const SUB_DIGITS: usize = 4;
/// Between a page and its sub-page in SELECT's text.
const SUB_MARK: u8 = b'/';
/// Before the page parameters in SELECT's text.
const QUERY_MARK: u8 = b'?';
/// The longest place in SELECT's text, before any parameters: `302/0002`.
pub(crate) const SELECT_PLACE: usize = PAGE_DIGITS + 1 + SUB_DIGITS;
/// The sub-code that names no particular sub-page (EN 300 706 clause 9.6.1).
const SUBCODE_ANY: u16 = neoteletext_core::limits::SUBCODE_ANY;
/// HOVER's type, an extension (DOC-1940, decision E.129): a
/// channel that does not know it skips it.
pub const HOVER: u8 = 0x43;
/// HOVER's flag bit: the pointer left the control, rather than entered it.
pub const HOVER_LEAVE: u8 = 1;
/// TOUCH's type, an extension (DOC-1939, REQ-INT-124,
/// REQ-RCH-043): a
/// contact after the first, which goes as MOUSE; a channel that does not
/// know it skips it.
pub const TOUCH: u8 = 0x44;
/// RESUME's type, an extension (DOC-1923, REQ-INT-125,
/// REQ-RCH-013): after
/// HELLO in a reconnection's first message, the session to resume; a
/// channel that does not know it skips it and starts a new session.
pub const RESUME: u8 = 0x45;
/// PICK's type, an extension (DEC-6335 item 1): on a page drawn by the
/// ReGIS renderer, the numbered drawing under a pointer, sent after the
/// MOUSE, TOUCH or WHEEL event it belongs to; a channel that does not know
/// it skips it.
pub const PICK: u8 = 0x46;
/// The farthest a PICK's place within its drawing lies from the drawing's
/// origin, either way: sixteen nested drawings, each placed by a 16-bit
/// position, cannot be farther from a pixel of the picture.
pub const MAX_PICK_OFFSET: i32 = 1 << 20;
/// A PICK's position in the picture is below this on each axis: a picture
/// is never wider or taller than a 16-bit coordinate.
pub const MAX_PICK_POSITION: u32 = 1 << 16;

/// `DRAWING_HOVER`'s type, an extension (REQ-6369): on a page drawn by the
/// ReGIS renderer, the pointer entered or left a detectable numbered
/// drawing; a channel that does not know it skips it. It is to such a page
/// what HOVER is to a teletext page's controls.
pub const DRAWING_HOVER: u8 = 0x47;
/// `DRAWING_HOVER`'s flag: the pointer left the drawing; clear, it entered.
pub const DRAWING_HOVER_LEAVE: u8 = 1;

/// `STATE_PROOF`'s type, an extension (DEC-6471, VS-204): the answer to a
/// `STATE_CHALLENGE` with a viewer key, [`crate::state::StateProof`].
pub const STATE_PROOF: u8 = 0x48;
/// `STATE_NONE`'s type, an extension (VS-204): the answer to a
/// `STATE_CHALLENGE` without a key, or a key just forgotten, with its
/// [`crate::state::NoneReason`].
pub const STATE_NONE: u8 = 0x49;
/// `STATE_OFFER`'s type, an extension (VS-204, VS-111): the receiver now
/// holds a key for this channel, made or remembered on another of its
/// tabs, and asks to be challenged.
pub const STATE_OFFER: u8 = 0x4A;

/// `RULE_EVENT`'s type, an extension (RULE-46): a rule's `send` or `echo`,
/// [`crate::rules::RuleEvent`]. Since protocol version 10 it is the only
/// carrier of a viewer's input to a page.
pub const RULE_EVENT: u8 = 0x4B;
/// `PAGE_STATE`'s type, an extension (RULE-47): the answer to a state
/// query, [`crate::rules::PageStateEvent`].
pub const PAGE_STATE: u8 = 0x4C;
/// `RULES_FAULT`'s type, an extension (RULE-48): a fault of a page's rule
/// table, [`crate::rules::RulesFault`].
pub const RULES_FAULT: u8 = 0x4D;

/// KEY's flag bits (DOC-1935).
const ACTION: u8 = 0b11;
const FUNCTIONAL: u8 = 1 << 2;
const HAS_MODS: u8 = 1 << 3;
const HAS_TEXT: u8 = 1 << 4;
const HAS_BASE: u8 = 1 << 5;
/// KEY's L flag (DOC-1935, REQ-207): a release the page lost.
const LOST: u8 = 1 << 6;
const KEY_RESERVED: u8 = 0b1000_0000;
/// The most bytes a stamp takes: a page and a sub-code, two varint bytes each.
pub const STAMP_BYTES: usize = 4;
// Both fit two varint bytes.
const _: () = assert!(
    (crate::LAST_ADDRESSABLE_PAGE as u32) < (crate::wire::ONE_BYTE_MAX + 1) * (crate::wire::ONE_BYTE_MAX + 1)
        && (neoteletext_core::limits::SUBCODE_MASK as u32)
            < (crate::wire::ONE_BYTE_MAX + 1) * (crate::wire::ONE_BYTE_MAX + 1)
);
/// MOUSE's and WHEEL's flag bits (DOC-1938).
const HAS_PIXELS: u8 = 1 << 2;
/// WHEEL's reserved flag bits.
const WHEEL_RESERVED: u8 = 0b1111_0000;
/// MOUSE's device, bits 4 and 5 (REQ-RCH-042): 0 mouse, 1 touch, 2 pen.
const DEVICE_SHIFT: u8 = 4;
const DEVICE_MASK: u8 = 0b11 << DEVICE_SHIFT;
/// MOUSE's reserved flag bits.
const MOUSE_RESERVED: u8 = 0b1100_0000;
/// TOUCH's reserved flag bits: it has no `mods` (REQ-RCH-043).
const TOUCH_RESERVED: u8 = 0b1111_1000;

/// The bytes that cannot begin text: UTF-8 never uses them (RFC 3629).
const NEVER_UTF8: [u8; 2] = [0xC0, 0xC1];
const NEVER_UTF8_FROM: u8 = 0xF5;

/// Modifier bits of `mods` (DOC-1935), as the Kitty keyboard protocol.
pub const SHIFT: u8 = 1;
/// Alt, which macOS calls Option.
pub const ALT: u8 = 2;
/// Control.
pub const CONTROL: u8 = 4;
/// Super: Command, or the Windows key.
pub const SUPER: u8 = 8;
/// Hyper.
pub const HYPER: u8 = 16;
/// Meta.
pub const META: u8 = 32;
/// Caps Lock on.
pub const CAPS_LOCK: u8 = 64;
/// Num Lock on.
pub const NUM_LOCK: u8 = 128;

/// A key's action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Pressed.
    Press,
    /// Repeating while held.
    Repeat,
    /// Released.
    Release,
}

/// Which key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyCode {
    /// A character key: the active layout's character without Shift.
    Character(char),
    /// A functional code ([`crate::keys`]).
    Functional(u32),
}

/// The stamp (DOC-1934, REQ-1555): the page and sub-code on
/// screen when an input event happened, what the viewer was looking at.
/// Made by [`Stamp::new`], which refuses what a channel would refuse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stamp {
    /// The page, `0x100` to `0x8FF`.
    pub page: u16,
    /// The sub-code (EN 300 706 clause 9.3.1.2): never `0x3F7F`, since a
    /// page on screen is always a particular sub-page.
    pub sub: u16,
}

impl Stamp {
    /// A stamp, or `None` when a field is outside its range.
    #[must_use]
    pub const fn new(page: u16, sub: u16) -> Option<Self> {
        let sub_ok = sub & !neoteletext_core::limits::SUBCODE_MASK == 0 && sub != neoteletext_core::limits::SUBCODE_ANY;
        if crate::is_page(page) && sub_ok { Some(Self { page, sub }) } else { None }
    }
}

/// A KEY event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key<'a> {
    /// The page on screen.
    pub on: Stamp,
    /// Press, repeat or release.
    pub action: Action,
    /// Which key.
    pub key: KeyCode,
    /// The modifier bits held.
    pub mods: u8,
    /// The text the press produced, if any.
    pub text: Option<&'a str>,
    /// The United States layout's character for the same physical key,
    /// when it differs from `key`.
    pub base: Option<char>,
    /// A release the page lost: the key did not come up (REQ-207).
    pub lost: bool,
}

/// A pointer's action, MOUSE's and TOUCH's alike.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseAction {
    /// A button pressed; a contact down.
    Press,
    /// A button released; a contact up.
    Release,
    /// The pointer or the contact moved.
    Move,
    /// Gone (action 3, REQ-INT-123; REQ-RCH-034, REQ-RCH-046): the pointer left the page
    /// or keys stopped going to its channel, or the system or the receiver
    /// cancelled a contact. What it held is released without a click: a
    /// channel must not act on it as on a release.
    Gone,
}

/// The device a MOUSE comes from (MOUSE's `flags` bits 4 and 5,
/// REQ-RCH-042): sent only when both sides set
/// [`TOUCH_CAP`](crate::caps::TOUCH_CAP), and otherwise always
/// [`Device::Mouse`], so touch looks like the mouse.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Device {
    /// A mouse or a trackpad.
    #[default]
    Mouse,
    /// A finger: the first contact down (REQ-RCH-041).
    Touch,
    /// A pen (REQ-RCH-050): touching is button 0, the barrel button 2.
    Pen,
}

/// Where on the page a pointer event happened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Point {
    /// The cell's column, 0 to [`MAX_COLUMNS`](crate::MAX_COLUMNS) − 1.
    pub column: u32,
    /// The cell's row, 0 to [`MAX_ROWS`](crate::MAX_ROWS) − 1.
    pub row: u32,
    /// The dot of the page image, when the receiver knows it.
    pub pixels: Option<(u32, u32)>,
    /// The modifier bits held.
    pub mods: u8,
}

/// A MOUSE event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mouse {
    /// The page on screen.
    pub on: Stamp,
    /// Press, release, move or gone.
    pub action: MouseAction,
    /// On a press or release the button (0 left, 1 middle, 2 right, 3 back,
    /// 4 forward); on a move or gone the bit mask of buttons held.
    pub button: u8,
    /// Where: on gone, the last position sent.
    pub at: Point,
    /// What it comes from.
    pub device: Device,
}

/// A TOUCH event (REQ-RCH-043): a contact after the first, which goes as
/// MOUSE.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Touch {
    /// The page on screen.
    pub on: Stamp,
    /// Down, up, move or gone, as MOUSE's press, release, move and gone.
    pub action: MouseAction,
    /// The contact's number, 1 to [`MAX_TOUCH_ID`](crate::MAX_TOUCH_ID),
    /// the same from its beginning to its end.
    pub id: u8,
    /// The cell's column, 0 to [`MAX_COLUMNS`](crate::MAX_COLUMNS) − 1.
    pub column: u32,
    /// The cell's row, 0 to [`MAX_ROWS`](crate::MAX_ROWS) − 1.
    pub row: u32,
    /// The dot of the page image, when the receiver knows it.
    pub pixels: Option<(u32, u32)>,
}

/// The session a reconnection asks to resume (RESUME, DOC-1923,
/// REQ-RCH-013).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Resume {
    /// The token the channel's last WELCOME gave.
    pub token: [u8; crate::TOKEN_BYTES],
    /// The last acknowledgement the receiver took, modulo 2¹⁶.
    pub acked: u16,
}

/// A SELECT event (DOC-1753, REQ-INT-140): the connection's
/// selection, the page and sub-page its one view shows (neoteletext-
/// common's DEC-1527: a connection per tab, so no view number). Made by
/// [`Select::new`], which refuses what a channel would refuse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Select {
    /// The page, `0x100` to `0x8FF`, or 0 when the tab shows no page of
    /// the channel.
    pub page: u16,
    /// The sub-code selected (EN 300 706 clause 9.3.1.2), or `0x3F7F`, no
    /// particular sub-code (clause 9.6.1), which shows the page's first
    /// sub-page in ascending order (DEC-1526); always `0x3F7F` with page 0.
    pub sub: u16,
}

impl Select {
    /// A selection, or `None` when a field is outside its range: a page
    /// neither 0 nor `0x100` to `0x8FF`, a sub-code with a bit outside the
    /// thirteen a sub-code has, or page 0 with a sub-code other than
    /// `0x3F7F`.
    #[must_use]
    pub const fn new(page: u16, sub: u16) -> Option<Self> {
        let page_ok = page == 0 || crate::is_page(page);
        let sub_ok = sub & !neoteletext_core::limits::SUBCODE_MASK == 0
            && (page != 0 || sub == neoteletext_core::limits::SUBCODE_ANY);
        if page_ok && sub_ok { Some(Self { page, sub }) } else { None }
    }
}

/// True when `parameters` may go in a SELECT for `select` (DOC-1753):
/// within the bound, printable ASCII with no `#`, `name=value` pairs
/// joined by `&` as the URL map reads them (DOC-1913), and
/// none with page 0. The same text then goes in a REDIRECT record, whose
/// place the map reads.
#[must_use]
pub fn is_page_parameters(select: Select, parameters: &str) -> bool {
    let pairs = parameters.as_bytes().split(|&byte| byte == PAIR_MARK);
    parameters.len() <= crate::MAX_PAGE_PARAMETERS
        && (select.page != 0 || parameters.is_empty())
        && parameters.bytes().all(|byte| byte.is_ascii_graphic() && byte != FRAGMENT_MARK)
        && (parameters.is_empty()
            || pairs.into_iter().all(|pair| pair.iter().position(|&byte| byte == VALUE_MARK).is_some_and(|at| at > 0)))
}

/// A WHEEL event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wheel {
    /// The page on screen.
    pub on: Stamp,
    /// Across, in 1/120ths of a line, positive right.
    pub dx: i32,
    /// Down, in 1/120ths of a line, positive down.
    pub dy: i32,
    /// Where.
    pub at: Point,
}

/// An event: the core events of DOC-1931 (REQ-INT-103), or an
/// extension.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event<'a> {
    /// A key.
    Key(Key<'a>),
    /// A mouse button or move.
    Mouse(Mouse),
    /// The wheel.
    Wheel(Wheel),
    /// A paste; data, never keystrokes.
    Paste {
        /// The page on screen.
        on: Stamp,
        /// The text, at most [`MAX_PASTE`](crate::MAX_PASTE) bytes.
        text: &'a str,
    },
    /// The receiver has the focus.
    FocusIn,
    /// The receiver lost the focus: the channel releases what is held.
    FocusOut,
    /// The page's text area in cells and its image in pixels (0 unknown).
    Resize {
        /// Columns.
        columns: u32,
        /// Rows.
        rows: u32,
        /// Pixels across.
        width: u32,
        /// Pixels down.
        height: u32,
    },
    /// An input method's preedit; empty ends composition.
    Compose {
        /// The page on screen.
        on: Stamp,
        /// A code-point offset into the text.
        cursor: u32,
        /// The preedit, at most [`MAX_COMPOSE`](crate::MAX_COMPOSE) bytes.
        text: &'a str,
    },
    /// The session's first event.
    Hello {
        /// The protocol's version.
        version: u32,
        /// The receiver's capabilities.
        caps: u32,
        /// The user agent string, present with the AGENT capability.
        agent: Option<&'a str>,
    },
    /// The pointer entered or left a control of the open page (DOC-1940):
    /// the control's first cell, its top left.
    Hover {
        /// The page on screen.
        on: Stamp,
        /// It left the control, rather than entered it.
        leave: bool,
        /// The control's first column.
        column: u32,
        /// The control's top row.
        row: u32,
    },
    /// The numbered drawing under a pointer, on a page the ReGIS renderer
    /// draws (DEC-6335 item 1).
    Pick(Pick),
    /// The pointer entered or left a detectable numbered drawing of a page
    /// the ReGIS renderer draws (REQ-6369).
    DrawingHover {
        /// The page on screen.
        on: Stamp,
        /// It left; false when it entered.
        leave: bool,
        /// The numbered drawing, 1 to 65,535.
        drawing: u16,
        /// How many commits the renderer had applied to the picture on
        /// screen; it wraps to 0.
        commits: u32,
    },
    /// A contact after the first (REQ-RCH-043).
    Touch(Touch),
    /// The session a reconnection asks to resume, after HELLO
    /// (REQ-RCH-013).
    Resume(Resume),
    /// A viewer key's proof, answering a `STATE_CHALLENGE` (VS-204).
    StateProof(crate::state::StateProof<'a>),
    /// No proof, and why (VS-204).
    StateNone(crate::state::NoneReason),
    /// A key is now held for this channel: challenge me (VS-204, VS-111).
    StateOffer,
    /// A rule's `send` or `echo` (RULE-46): the one carrier of a viewer's
    /// input to a page since protocol version 10.
    RuleEvent(crate::rules::RuleEvent<'a>),
    /// A page's local state, in answer to a state query (RULE-47).
    PageState(crate::rules::PageStateEvent<'a>),
    /// A fault of a page's rule table (RULE-48).
    RulesFault(crate::rules::RulesFault),
    /// The page and sub-page the connection has selected (REQ-INT-140),
    /// and the address's page parameters as written, without their `?`, or
    /// nothing (REQ-1693 item 6).
    Select(Select, &'a str),
    /// An extension, skipped by a receiver that does not know it.
    Extension {
        /// `0x40` to `0x7F`.
        kind: u8,
        /// Its payload.
        payload: &'a [u8],
    },
}

/// What lay under a pointer on a page the ReGIS or the NAPLPS renderer
/// draws (DEC-6335 item 1; for NAPLPS, `drawing` is the object and the
/// places are raster dots, RAS-5): the receiver looks it up in the picture
/// it is showing, so the channel need not know where it drew what, nor
/// which of its pictures the viewer was looking at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pick {
    /// The page on screen.
    pub on: Stamp,
    /// The numbered drawing picked, 1 to 65,535, or 0 for none.
    pub drawing: u16,
    /// The place within that drawing, from its origin, each at most
    /// [`MAX_PICK_OFFSET`] either way; (0, 0) when no drawing is picked.
    pub x: i32,
    /// See `x`.
    pub y: i32,
    /// The place in the picture, in its pixels from the top left, each
    /// below [`MAX_PICK_POSITION`]: a pixel of a ReGIS picture's 960 by
    /// 540 screen (DEC-7789), or a dot of a NAPLPS picture's 960 by 540
    /// raster, the same dots the page's objects are given in (RAS-5,
    /// DEC-7716 items 1 and 11).
    pub picture_x: u32,
    /// See `picture_x`.
    pub picture_y: u32,
    /// How many commits the renderer had applied to the picture on screen;
    /// it wraps to 0.
    pub commits: u32,
}

/// One item of the stream.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item<'a> {
    /// A run of text: whole characters, no control characters.
    Text(&'a str),
    /// An event.
    Event(Event<'a>),
}

/// Why bytes were refused (REQ-INT-102): a protocol error, which closes the
/// connection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InputError {
    /// A primitive was malformed.
    Wire(WireError),
    /// A byte that cannot begin text or an event.
    Byte(u8),
    /// A reserved type, or a core type not defined.
    Type(u8),
    /// A reserved flag bit set.
    Flags,
    /// A control character in text.
    Control,
    /// A field outside its range, and which.
    BadValue(&'static str),
    /// A message that ends inside an item, or is over [`MAX_MESSAGE`](crate::MAX_MESSAGE).
    Message,
    /// A viewer's input at the top level of the stream (RULE-46): since
    /// protocol version 10 it travels only inside a `RULE_EVENT`.
    Bare,
}

impl From<WireError> for InputError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

/// Whether a character may appear in text: no C0 or C1 control (section
/// 5.3).
#[must_use]
pub fn printable(character: char) -> bool {
    !character.is_control()
}

fn check_text(text: &str) -> Result<(), InputError> {
    if text.chars().all(printable) { Ok(()) } else { Err(InputError::Control) }
}

/// Whether `item` is a viewer's input to a page (RULE-46): KEY, MOUSE,
/// WHEEL, PASTE, COMPOSE, TOUCH, `FOCUS_IN`, `FOCUS_OUT`, HOVER, PICK,
/// `DRAWING_HOVER` or raw text. Since protocol version 10 such an item
/// appears only inside a `RULE_EVENT`: a server treats one at the top
/// level of the stream as a protocol fault ([`read_message`] and
/// [`StreamDecoder`] refuse it with [`InputError::Bare`]), and a receiver
/// never writes one there ([`crate::session::SessionOf::send`] refuses
/// it the same way). HELLO, RESIZE, SELECT, RESUME and viewer state's messages are the
/// session, and stay at the top level.
#[must_use]
pub const fn is_page_input(item: &Item<'_>) -> bool {
    match item {
        Item::Text(_) => true,
        Item::Event(event) => matches!(
            event,
            Event::Key(_)
                | Event::Mouse(_)
                | Event::Wheel(_)
                | Event::Paste { .. }
                | Event::Compose { .. }
                | Event::Touch(_)
                | Event::FocusIn
                | Event::FocusOut
                | Event::Hover { .. }
                | Event::Pick(_)
                | Event::DrawingHover { .. }
        ),
    }
}

/// How much of the input count an item is (DOC-1943): a
/// character of text counts one, and every event counts one, but those
/// that are never acknowledged (REQ-RCH-012, REQ-RCH-054): a move and gone,
/// MOUSE's and TOUCH's, HOVER, PICK, `DRAWING_HOVER`, COMPOSE, RESUME and SELECT
/// count none, and nor do viewer state's messages, which are no input
/// (VS-204). A `RULE_EVENT` counts one, whatever it carries (RULE-46); a
/// `PAGE_STATE` and a `RULES_FAULT` are no input and count none.
#[must_use]
pub fn units(item: &Item<'_>) -> u32 {
    match item {
        Item::Text(text) => u32::try_from(text.chars().count()).unwrap_or(u32::MAX),
        Item::Event(event) => u32::from(!uncounted(event)),
    }
}

/// Whether `event` counts nothing in the input count (REQ-RCH-012).
fn uncounted(event: &Event<'_>) -> bool {
    let unacknowledged = |action| matches!(action, MouseAction::Move | MouseAction::Gone);
    match event {
        Event::Mouse(mouse) => unacknowledged(mouse.action),
        Event::Touch(touch) => unacknowledged(touch.action),
        Event::Hover { .. }
        | Event::Pick(_)
        | Event::DrawingHover { .. }
        | Event::Compose { .. }
        | Event::Resume(_)
        | Event::Select(..)
        | Event::StateProof(_)
        | Event::StateNone(_)
        | Event::StateOffer
        | Event::PageState(_)
        | Event::RulesFault(_) => true,
        _ => false,
    }
}

/// The capabilities `event` may be sent under (DOC-1922): both
/// sides must set every bit, so a channel that did not agree them refuses
/// the event, and a receiver never sends it.
#[must_use]
pub fn needs(event: &Event<'_>) -> u32 {
    match event {
        Event::Touch(_) => crate::caps::TOUCH_CAP,
        Event::Mouse(mouse) if mouse.device != Device::Mouse => crate::caps::TOUCH_CAP,
        Event::Resume(_) => crate::caps::RESUME_CAP,
        Event::Select(..) => crate::caps::SELECT_CAP,
        _ => 0,
    }
}

/// A pointer's move, MOUSE's or TOUCH's, and the contact it is of: 0 for
/// MOUSE, a TOUCH's `id` otherwise (REQ-RCH-045).
#[must_use]
pub fn move_contact(event: &Event<'_>) -> Option<usize> {
    match event {
        Event::Mouse(mouse) if mouse.action == MouseAction::Move => Some(0),
        Event::Touch(touch) if touch.action == MouseAction::Move => Some(usize::from(touch.id)),
        _ => None,
    }
}

mod decode;
mod encode;

pub use decode::{MAX_STREAM_ITEM, StreamDecoder, read, read_items, read_message};
pub use encode::{MAX_MOVE_BYTES, write};

#[cfg(test)]
mod tests;
