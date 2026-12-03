//! Constants of the web standards this crate implements, each defined once
//! with the clause it comes from (implementation decision 6). Teletext
//! values come only from `neoteletext_core::consts`.

use neoteletext_core::consts::{
    FLASH_CYCLE_US, FLASH_UNIT_TICKS, FLASH_UNITS, PRESENTATION_TICKS_PER_SECOND, presentation_tick_due_us,
};

// ---------------------------------------------------------------------------
// Time: the caller's clock counts microseconds (REQ-GEN-005).
// ---------------------------------------------------------------------------

/// Microseconds in one second.
pub const MICROSECONDS_PER_SECOND: u64 = 1_000_000;

// ---------------------------------------------------------------------------
// Addresses (REQ-WEB-015, REQ-WEB-016, RFC 3986)
// ---------------------------------------------------------------------------

pub use neoteletext_core::limits::MAX_URL_LENGTH;
/// The longest DNS name accepted (REQ-WEB-016; RFC 1035 section 2.3.4).
pub const MAX_HOST_NAME_LENGTH: usize = 253;
/// The longest DNS label (RFC 1035 section 2.3.4).
pub const MAX_LABEL_LENGTH: usize = 63;
/// Room for a host as written in an address: a DNS name, or the longest
/// IPv6 text form `[ffff:...:255.255.255.255]` in brackets.
pub const MAX_HOST_TEXT_LENGTH: usize = MAX_HOST_NAME_LENGTH + 2;
/// Default port of `http` and `ws` (RFC 9110 section 4.2.1, RFC 6455
/// section 3).
pub const PORT_HTTP: u16 = 80;
/// Default port of `https` and `wss` (RFC 9110 section 4.2.2, RFC 6455
/// section 3).
pub const PORT_HTTPS: u16 = 443;
/// The most decimal digits a port may have (65535).
pub const MAX_PORT_DIGITS: usize = 5;
/// Octets of an IPv4 address.
pub const IPV4_OCTETS: usize = 4;
/// The most decimal digits of one IPv4 octet.
pub const MAX_IPV4_OCTET_DIGITS: usize = 3;
/// 16-bit groups of an IPv6 address (RFC 4291 section 2.2).
pub const IPV6_GROUPS: usize = 8;
/// The most hexadecimal digits of one IPv6 group (RFC 4291 section 2.2).
pub const MAX_IPV6_GROUP_DIGITS: usize = 4;

// ---------------------------------------------------------------------------
// HTTP/1.1 (RFC 9110, RFC 9112) and the profile of REQ-WEB-014
// ---------------------------------------------------------------------------

/// The HTTP version written in requests (RFC 9112 section 2.3).
pub const HTTP_VERSION: &[u8] = b"HTTP/1.1";
/// Line ending (RFC 9112 section 2.1).
pub const CRLF: &[u8] = b"\r\n";
/// The name that starts every HTTP version, case-sensitive (RFC 9112
/// section 2.3: `HTTP-name = %s"HTTP"`, then "/").
pub const HTTP_NAME: &[u8] = b"HTTP/";
/// The major version of the protocol this agent speaks (RFC 9112 section
/// 2.3).
pub const HTTP_MAJOR: u8 = 1;
/// The minor version of an HTTP/1.0 response.
pub const HTTP_MINOR_0: u8 = 0;
/// The minor version of an HTTP/1.1 response.
pub const HTTP_MINOR_1: u8 = 1;
/// Digits of a status code (RFC 9112 section 4: `status-code = 3DIGIT`).
pub const STATUS_CODE_DIGITS: usize = 3;
/// Status 101 Switching Protocols (RFC 9110 section 15.2.2).
pub const STATUS_SWITCHING_PROTOCOLS: u16 = 101;
/// Status 200 OK.
pub const STATUS_OK: u16 = 200;
/// Status 204 No Content: never has a body (RFC 9112 section 6.3 rule 1).
pub const STATUS_NO_CONTENT: u16 = 204;
/// Status 301 Moved Permanently.
pub const STATUS_MOVED_PERMANENTLY: u16 = 301;
/// Status 302 Found.
pub const STATUS_FOUND: u16 = 302;
/// Status 303 See Other.
pub const STATUS_SEE_OTHER: u16 = 303;
/// Status 304 Not Modified: never has a body (RFC 9112 section 6.3 rule 1).
pub const STATUS_NOT_MODIFIED: u16 = 304;
/// Status 307 Temporary Redirect: the method is kept.
pub const STATUS_TEMPORARY_REDIRECT: u16 = 307;
/// Status 308 Permanent Redirect: the method is kept.
pub const STATUS_PERMANENT_REDIRECT: u16 = 308;
/// Status 404 Not Found: "page not in this service" (REQ-WEB-003).
pub const STATUS_NOT_FOUND: u16 = 404;
/// 410 Gone: a site that removed its descriptor has none (RFC 9110 section 15.5.11).
pub const STATUS_GONE: u16 = 410;
/// `Too Many Requests` (RFC 6585 section 4): a limit, which passes.
pub const STATUS_TOO_MANY_REQUESTS: u16 = 429;
/// Statuses from 100 to 199 are informational and carry no body.
pub const STATUS_INFORMATIONAL_FIRST: u16 = 100;
/// The first successful status.
pub const STATUS_SUCCESS_FIRST: u16 = 200;
/// The first redirection status.
pub const STATUS_REDIRECT_FIRST: u16 = 300;
/// The first client error status.
pub const STATUS_CLIENT_ERROR_FIRST: u16 = 400;
/// The first server error status.
pub const STATUS_SERVER_ERROR_FIRST: u16 = 500;
/// One past the last valid status code (RFC 9110 section 15).
pub const STATUS_LIMIT: u16 = 600;
/// At most this many redirects are followed (REQ-WEB-003).
pub const MAX_REDIRECTS: u8 = 5;
/// The most headers one response may carry (REQ-SEC-011).
pub const MAX_RESPONSE_HEADERS: usize = 64;
/// The most hexadecimal digits of a chunk size: chunks are bounded by the
/// body limit, which is far below 16^8 bytes (REQ-SEC-011).
pub const MAX_CHUNK_SIZE_DIGITS: usize = 8;
/// The longest chunk-size line, extensions included (REQ-SEC-011).
pub const MAX_CHUNK_LINE: usize = 256;
/// The most decimal digits of a Content-Length that can fit any limit.
pub const MAX_CONTENT_LENGTH_DIGITS: usize = 10;
/// The longest validator (`ETag` or `Last-Modified`) kept for a page.
pub const MAX_VALIDATOR_LENGTH: usize = 128;

/// Default limit of one page response body (REQ-WEB-008).
pub const DEFAULT_PAGE_LIMIT: usize = 256 * 1024;
/// Default limit of one push message (REQ-WEB-008).
pub const DEFAULT_PUSH_LIMIT: usize = 64 * 1024;
/// Default limit of the service descriptor (REQ-WEB-008).
pub const DEFAULT_DESCRIPTOR_LIMIT: usize = 16 * 1024;
/// Default limit of a channel's entry file, `channel.ttx`, alone
/// (neoteletext-common's DEC-7287 item 9): room for the script of each of
/// [`crate::scripts::MAX_SCRIPT_PAGES`] pages, which the descriptor's
/// limit does not have.
pub const DEFAULT_CHANNEL_FILE_LIMIT: usize = 64 * 1024;
/// Default limit of the headers of one response (REQ-WEB-008).
pub const DEFAULT_HEADER_LIMIT: usize = 16 * 1024;
/// Default room for one outgoing request: its request line and headers.
pub const DEFAULT_REQUEST_LIMIT: usize = 16 * 1024;

/// Header names this client sends or reads (REQ-WEB-014). Compared without
/// regard to letter case (RFC 9110 section 5.1).
pub mod header {
    /// `Host` (RFC 9110 section 7.2).
    pub const HOST: &[u8] = b"Host";
    /// `User-Agent` (RFC 9110 section 10.1.5).
    pub const USER_AGENT: &[u8] = b"User-Agent";
    /// `Accept` (RFC 9110 section 12.5.1).
    pub const ACCEPT: &[u8] = b"Accept";
    /// `Accept-Encoding` (RFC 9110 section 12.5.3).
    pub const ACCEPT_ENCODING: &[u8] = b"Accept-Encoding";
    /// `If-None-Match` (RFC 9110 section 13.1.2).
    pub const IF_NONE_MATCH: &[u8] = b"If-None-Match";
    /// `If-Modified-Since` (RFC 9110 section 13.1.3).
    pub const IF_MODIFIED_SINCE: &[u8] = b"If-Modified-Since";
    /// `Content-Type` (RFC 9110 section 8.3).
    pub const CONTENT_TYPE: &[u8] = b"Content-Type";
    /// `Content-Length` (RFC 9110 section 8.6).
    pub const CONTENT_LENGTH: &[u8] = b"Content-Length";
    /// `Content-Encoding` (RFC 9110 section 8.4).
    pub const CONTENT_ENCODING: &[u8] = b"Content-Encoding";
    /// `Transfer-Encoding` (RFC 9112 section 6.1).
    pub const TRANSFER_ENCODING: &[u8] = b"Transfer-Encoding";
    /// `Connection` (RFC 9110 section 7.6.1).
    pub const CONNECTION: &[u8] = b"Connection";
    /// `Location` (RFC 9110 section 10.2.2).
    pub const LOCATION: &[u8] = b"Location";
    /// `ETag` (RFC 9110 section 8.8.3).
    pub const ETAG: &[u8] = b"ETag";
    /// `Last-Modified` (RFC 9110 section 8.8.2).
    pub const LAST_MODIFIED: &[u8] = b"Last-Modified";
    /// `Cache-Control` (RFC 9111 section 5.2).
    pub const CACHE_CONTROL: &[u8] = b"Cache-Control";
    /// `Link` (RFC 8288 section 3), read for discovery's pointers alone
    /// (REQ-2476).
    pub const LINK: &[u8] = b"Link";
    /// `Alt-Svc` (RFC 7838 section 3), read for an `h3` entry alone
    /// (REQ-6983).
    pub const ALT_SVC: &[u8] = b"Alt-Svc";
    /// `Retry-After` (RFC 9110 section 10.2.3).
    pub const RETRY_AFTER: &[u8] = b"Retry-After";
    /// `Upgrade` (RFC 9110 section 7.8).
    pub const UPGRADE: &[u8] = b"Upgrade";
    /// `Sec-WebSocket-Key` (RFC 6455 section 11.3.1).
    pub const SEC_WEBSOCKET_KEY: &[u8] = b"Sec-WebSocket-Key";
    /// `Sec-WebSocket-Version` (RFC 6455 section 11.3.5).
    pub const SEC_WEBSOCKET_VERSION: &[u8] = b"Sec-WebSocket-Version";
    /// `Sec-WebSocket-Accept` (RFC 6455 section 11.3.3).
    pub const SEC_WEBSOCKET_ACCEPT: &[u8] = b"Sec-WebSocket-Accept";
    /// `Sec-WebSocket-Extensions` (RFC 6455 section 11.3.2).
    pub const SEC_WEBSOCKET_EXTENSIONS: &[u8] = b"Sec-WebSocket-Extensions";
    /// `Sec-WebSocket-Protocol` (RFC 6455 section 11.3.4).
    pub const SEC_WEBSOCKET_PROTOCOL: &[u8] = b"Sec-WebSocket-Protocol";
}

/// `Accept` for pages and the descriptor: the two page media types and JSON
/// (REQ-WEB-014).
pub const ACCEPT_PAGES: &[u8] = b"text/x-teletext-tti, application/x-teletext-t42, application/json";
/// The only content coding asked for and accepted (REQ-SEC-011).
pub const IDENTITY: &[u8] = b"identity";
/// What discovery asks for (REQ-2476): a web page, whose pointers are read.
pub const ACCEPT_DISCOVERY: &[u8] = media::HTML;
/// What a font fetched from an address is asked for as (REQ-123,
/// DEC-2377): the type hosts give `.bdf` files, or a plain octet stream.
pub const ACCEPT_FONT: &[u8] = b"application/x-font-bdf, application/octet-stream";
/// The `Accept` header of a request for a script (neoteletext-common's
/// DEC-7287 item 9): the JavaScript media type of RFC 9239 section 6.
pub const ACCEPT_SCRIPT: &[u8] = b"text/javascript";
/// What a sound file is asked for as (neoteletext-common's DEC-7649
/// choice (a)): its own type, or the plain octet stream a static host
/// gives an extension it does not know.
pub const ACCEPT_SOUND: &[u8] = b"application/x-teletext-audio, application/octet-stream";
/// The only transfer coding accepted (RFC 9112 section 7.1).
pub const CHUNKED: &[u8] = b"chunked";
/// The `Connection` option that ends a persistent connection (RFC 9112
/// section 9.6).
pub const CONNECTION_CLOSE: &[u8] = b"close";
/// The `Connection` option of a protocol upgrade (RFC 6455 section 4.1).
pub const CONNECTION_UPGRADE: &[u8] = b"Upgrade";
/// The upgrade token for WebSocket (RFC 6455 section 4.1).
pub const UPGRADE_WEBSOCKET: &[u8] = b"websocket";

/// Media types (REQ-WEB-003, REQ-WEB-002, REQ-WEB-005).
pub mod media {
    /// A TTI page file, defined by this project.
    pub const TTI: &[u8] = b"text/x-teletext-tti";
    /// A T42 packet stream, defined by this project.
    pub const T42: &[u8] = b"application/x-teletext-t42";
    /// Accepted for interoperability; the format is detected by the caller.
    pub const TEXT_PLAIN: &[u8] = b"text/plain";
    /// Accepted for interoperability; the format is detected by the caller.
    pub const OCTET_STREAM: &[u8] = b"application/octet-stream";
    /// The type common server configurations give `.bdf` files, accepted
    /// for fonts only (REQ-FNT-003).
    pub const FONT_BDF: &[u8] = b"application/x-font-bdf";
    /// The service descriptor (RFC 8259 section 11).
    pub const JSON: &[u8] = b"application/json";
    /// A sound file, the audio profile's `.ttau` carriage (REQ-AUD-008),
    /// defined by this project (neoteletext-common's DEC-7649 choice (a)).
    pub const TELETEXT_AUDIO: &[u8] = b"application/x-teletext-audio";
    /// What a host answers a missing file with, often with status 200
    /// (REQ-WEB-027).
    pub const HTML: &[u8] = b"text/html";
    /// A channel's folder, as a pointer of discovery names it
    /// (DEC-2475): no file is served with it.
    pub const CHANNEL: &[u8] = b"application/vnd.neoteletext+json";
    /// The JavaScript media types: every essence the WHATWG MIME Sniffing
    /// standard, under "MIME type groups", lists as a JavaScript
    /// MIME type essence match, and no other. A script's file is accepted
    /// only with one of them (neoteletext-common's DEC-7287 item 9).
    pub const JAVASCRIPT: [&[u8]; 16] = [
        b"application/ecmascript",
        b"application/javascript",
        b"application/x-ecmascript",
        b"application/x-javascript",
        b"text/ecmascript",
        b"text/javascript",
        b"text/javascript1.0",
        b"text/javascript1.1",
        b"text/javascript1.2",
        b"text/javascript1.3",
        b"text/javascript1.4",
        b"text/javascript1.5",
        b"text/jscript",
        b"text/livescript",
        b"text/x-ecmascript",
        b"text/x-javascript",
    ];
}

/// Cache-Control directives honoured (RFC 9111 section 5.2.2).
pub mod cache {
    /// `max-age`.
    pub const MAX_AGE: &[u8] = b"max-age";
    /// `no-cache`.
    pub const NO_CACHE: &[u8] = b"no-cache";
    /// `no-store`.
    pub const NO_STORE: &[u8] = b"no-store";
}

// ---------------------------------------------------------------------------
// WebSocket (RFC 6455)
// ---------------------------------------------------------------------------

/// The GUID appended to the key to form the accept value (RFC 6455
/// section 1.3).
pub const WEBSOCKET_GUID: &[u8] = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
/// The protocol version sent (RFC 6455 section 4.1 item 9).
pub const WEBSOCKET_VERSION: &[u8] = b"13";
/// Bytes of the random nonce behind `Sec-WebSocket-Key` (RFC 6455 section
/// 4.1 item 7).
pub const WEBSOCKET_KEY_BYTES: usize = 16;
/// Characters of the base64 form of the key.
pub const WEBSOCKET_KEY_TEXT: usize = 24;
/// Characters of the base64 form of the accept value (a SHA-1 digest).
pub const WEBSOCKET_ACCEPT_TEXT: usize = 28;
/// The FIN bit (RFC 6455 section 5.2).
pub const WS_FIN: u8 = 0x80;
/// The three reserved bits, which must be zero without extensions.
pub const WS_RSV_MASK: u8 = 0x70;
/// The opcode bits.
pub const WS_OPCODE_MASK: u8 = 0x0F;
/// The MASK bit of the second byte.
pub const WS_MASK_BIT: u8 = 0x80;
/// The payload length bits of the second byte.
pub const WS_LENGTH_MASK: u8 = 0x7F;
/// Payload length value meaning "a 16-bit length follows".
pub const WS_LENGTH_16: u8 = 126;
/// Payload length value meaning "a 64-bit length follows".
pub const WS_LENGTH_64: u8 = 127;
/// The largest payload expressible in the 7-bit length field.
pub const WS_LENGTH_7_MAX: usize = 125;
/// The largest control frame payload (RFC 6455 section 5.5).
pub const WS_CONTROL_MAX: usize = 125;
/// Bytes of the masking key (RFC 6455 section 5.3).
pub const WS_MASK_BYTES: usize = 4;
/// The longest frame header: 2 bytes, an 8-byte length and a mask.
pub const WS_MAX_HEADER: usize = 14;
/// Opcode: continuation frame (RFC 6455 section 5.2).
pub const OPCODE_CONTINUATION: u8 = 0x0;
/// Opcode: text frame.
pub const OPCODE_TEXT: u8 = 0x1;
/// Opcode: binary frame.
pub const OPCODE_BINARY: u8 = 0x2;
/// Opcode: connection close.
pub const OPCODE_CLOSE: u8 = 0x8;
/// Opcode: ping.
pub const OPCODE_PING: u8 = 0x9;
/// Opcode: pong.
pub const OPCODE_PONG: u8 = 0xA;
/// Opcodes from this value up are control frames (RFC 6455 section 5.5).
pub const OPCODE_CONTROL_FIRST: u8 = 0x8;
/// Close status: normal closure (RFC 6455 section 7.4.1).
pub const CLOSE_NORMAL: u16 = 1000;
/// Close status: protocol error.
pub const CLOSE_PROTOCOL_ERROR: u16 = 1002;
/// Close status: data inconsistent with the message type.
pub const CLOSE_INVALID_DATA: u16 = 1007;
/// Close status: message too big.
pub const CLOSE_TOO_BIG: u16 = 1009;
/// Close statuses that RFC 6455 section 7.4.1 reserves for use outside
/// frames: no status received (1005), closed without a close frame (1006)
/// and the TLS handshake failed (1015).
pub const CLOSE_RESERVED: [u16; 3] = [1005, 1006, 1015];
/// Bytes of a close status code.
pub const CLOSE_CODE_BYTES: usize = 2;
/// The WebSocket text message that subscribes to pages (REQ-WEB-005).
pub const SUBSCRIBE: &[u8] = b"subscribe";
/// The subscription to the whole service (REQ-WEB-005).
pub const SUBSCRIBE_ALL: &[u8] = b"all";

// ---------------------------------------------------------------------------
// Push
// ---------------------------------------------------------------------------

/// How often a port reports the push connection's invalid packets, when
/// there are any (neoteletext-common's REQ-1462): their cumulative count,
/// at most once in this many seconds, since the agent has no clock of its
/// own beyond what the port gives it ([`crate::agent::Event::InvalidPackets`]).
/// The owner's instruction of 30 October 2026: "accumulate for N seconds
/// (say 20) before logging at the client console".
pub const INVALID_PACKET_REPORT_SECONDS: u64 = 20;
/// The WebSocket subprotocol of a channel's push connection (DOC-1917,
/// DEC-1759 lesson 14): `neottx.` and the input protocol's
/// version, `neoteletext_input::VERSION`. The wire vectors' test asserts
/// that the two agree, and the server imports this one.
pub const PUSH_SUBPROTOCOL: &str = "neottx.11";
/// The subprotocol of the oldest version still spoken,
/// `neoteletext_input::OLDEST_VERSION` (REQ-6927 item 2, DEC-6953 item 1).
pub const PUSH_SUBPROTOCOL_OLDEST: &str = "neottx.10";
/// What a receiver offers in `Sec-WebSocket-Protocol` (DEC-6953 item 1):
/// every subprotocol it speaks, the newest first. A channel answers with
/// the newest of them it speaks, and the name it answers with is the
/// connection's version ([`push_version`]).
pub const PUSH_SUBPROTOCOLS: &str = "neottx.11, neottx.10";
// A response's subprotocol is kept in room for one name.
const _: () = assert!(PUSH_SUBPROTOCOL_OLDEST.len() == PUSH_SUBPROTOCOL.len());

/// The protocol version a push subprotocol's name says (DEC-6953 item 1):
/// `neoteletext_input::VERSION` for [`PUSH_SUBPROTOCOL`],
/// `neoteletext_input::OLDEST_VERSION` for [`PUSH_SUBPROTOCOL_OLDEST`], and
/// `None` for any other name, which is another server's or a version not
/// spoken.
#[must_use]
pub fn push_version(name: &[u8]) -> Option<u32> {
    if name == PUSH_SUBPROTOCOL.as_bytes() {
        Some(neoteletext_input::VERSION)
    } else if name == PUSH_SUBPROTOCOL_OLDEST.as_bytes() {
        Some(neoteletext_input::OLDEST_VERSION)
    } else {
        None
    }
}

/// The subprotocol a channel answers a request with, whose
/// `Sec-WebSocket-Protocol` value is `offered` (DEC-6953 item 1): the
/// newest it speaks of those offered, or `None` when none is.
#[must_use]
pub fn push_subprotocol_for(offered: &[u8]) -> Option<&'static str> {
    [PUSH_SUBPROTOCOL, PUSH_SUBPROTOCOL_OLDEST].into_iter().find(|name| crate::ws::offers_subprotocol(offered, name))
}
/// The first of the close codes that say stop (DOC-1919,
/// DEC-1759 lesson 10): the fault will be there on the next attempt, so a
/// receiver does not try again. A code of this range nobody has defined yet
/// means stop too, so a new one needs no change in a receiver.
pub const CLOSE_STOP_FIRST: u16 = 4000;
/// The last of the close codes that say stop.
pub const CLOSE_STOP_LAST: u16 = 4099;
/// Stop: the receiver broke the WebSocket or the input protocol (DOC-1919).
pub const CLOSE_BROKE_PROTOCOL: u16 = CLOSE_STOP_FIRST;
/// Stop: HELLO named an input protocol the channel does not speak
/// (DOC-1919).
pub const CLOSE_WRONG_VERSION: u16 = 4001;
/// The first of the close codes that say try again.
pub const CLOSE_RETRY_FIRST: u16 = 4100;
/// The last of the close codes that say try again.
pub const CLOSE_RETRY_LAST: u16 = 4199;
/// Try again: the server is restarting (REQ-1036).
pub const CLOSE_RESTARTING: u16 = CLOSE_RETRY_FIRST;
// The two ranges, and the codes in them, are the ones DOC-1919 names.
const _: () = assert!(CLOSE_WRONG_VERSION <= CLOSE_STOP_LAST && CLOSE_STOP_LAST < CLOSE_RETRY_FIRST);
/// Whether a close code says stop (DOC-1919). Every other
/// close, a code of the retry range, any other code or none at all, is
/// tried again.
#[must_use]
pub const fn close_says_stop(code: u16) -> bool {
    code >= CLOSE_STOP_FIRST && code <= CLOSE_STOP_LAST
}
/// The first reconnection delay's ceiling (REQ-WEB-005). The delay itself is
/// drawn at random from the upper half of the ceiling
/// ([`crate::agent`]): a server that restarts is not met by all its
/// viewers in the same instant, and a delay is never close to nothing.
pub const PUSH_RETRY_FIRST_US: u64 = MICROSECONDS_PER_SECOND;
/// The highest reconnection delay's ceiling (REQ-WEB-005).
pub const PUSH_RETRY_MAX_US: u64 = 60 * MICROSECONDS_PER_SECOND;
/// REQ-WEB-005's heartbeat: a push WebSocket silent this long is pinged.
/// 25 seconds is below the idle timeout of about 30 seconds common on NATs
/// and mobile networks, the interval qrkeyboard's relay keeps alive at.
pub const PUSH_PING_AFTER_US: u64 = 25 * MICROSECONDS_PER_SECOND;
/// A ping not answered within this long means the connection is dead.
pub const PUSH_PONG_WITHIN_US: u64 = 10 * MICROSECONDS_PER_SECOND;
/// The longest input message a receiver sends on the push WebSocket:
/// `neoteletext_input::MAX_MESSAGE` (DOC-1918,
/// REQ-INT-101). The command-line program asserts that the two agree.
pub const INPUT_MESSAGE_MAX: usize = 8192;
/// The contacts whose moves the push connection holds, one slot each
/// (REQ-RCH-035, REQ-RCH-045): `neoteletext_input::MAX_CONTACTS`, the
/// mouse's and nine fingers'. The command-line program asserts that the two
/// agree.
pub const PUSH_MOVE_SLOTS: usize = 10;
/// The longest move a slot holds: at least `neoteletext_input::event::
/// MAX_MOVE_BYTES`, as the command-line program asserts; a longer message
/// given as a move is dropped.
pub const PUSH_MOVE_MAX: usize = 32;
/// A move is written only while the push socket's unsent bytes are under
/// this (REQ-RCH-035); otherwise it waits in its contact's slot, the latest
/// replacing it. A move is under 100 bytes as it leaves, framed by
/// WebSocket, TLS and TCP, and ten contacts' moves of one period about 200,
/// so 1 KiB unsent means the path is not taking the moves as they come;
/// it is still a few periods' worth, so positions never queue for longer.
pub const PUSH_UNSENT_BOUND: usize = 1024;
/// The round trip is measured by a ping at most this often, while keys go
/// to the channel (REQ-RCH-016).
pub const ROUND_TRIP_EVERY_US: u64 = MICROSECONDS_PER_SECOND;

// ---------------------------------------------------------------------------
// Encodings
// ---------------------------------------------------------------------------

/// The base64 alphabet (RFC 4648 section 4, Table 1).
pub const BASE64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// The base64 pad character (RFC 4648 section 4).
pub const BASE64_PAD: u8 = b'=';
/// Bytes per base64 group.
pub const BASE64_GROUP_BYTES: usize = 3;
/// Characters per base64 group.
pub const BASE64_GROUP_CHARS: usize = 4;
/// Bits per base64 character.
pub const BASE64_BITS: u32 = 6;
/// The digest length of SHA-1 (RFC 3174 section 1).
pub const SHA1_DIGEST_BYTES: usize = 20;
/// The block length of SHA-1 (RFC 3174 section 4).
pub const SHA1_BLOCK_BYTES: usize = 64;

/// Bytes of a SHA-256 digest (FIPS 180-4 section 1), which names a font of
/// a library (REQ-FNT-004).
pub const SHA256_DIGEST_BYTES: usize = 32;
/// Bytes of a SHA-256 message block (FIPS 180-4 section 5.2.1).
pub const SHA256_BLOCK_BYTES: usize = 64;
/// Hexadecimal digits that write a SHA-256 digest (REQ-FNT-004).
pub const SHA256_HEX_DIGITS: usize = 2 * SHA256_DIGEST_BYTES;
/// The deepest JSON nesting the reader accepts (RFC 8259 section 9 allows
/// a limit).
pub const MAX_JSON_DEPTH: usize = 16;

// ---------------------------------------------------------------------------
// Alt-Svc (REQ-6983)
// ---------------------------------------------------------------------------

/// The longest `Alt-Svc` value read (REQ-6983). A server that names
/// HTTP/3 sends a few tens of bytes (`h3=":443"; ma=86400`), and one that
/// lists every draft version a few hundred; 512 holds those, and a longer
/// value names nothing.
pub const MAX_ALT_SVC_BYTES: usize = 512;
/// The most entries of an `Alt-Svc` value looked at (REQ-6983): servers
/// list `h3` first, then at most a handful of older versions.
pub const MAX_ALT_SVC_ENTRIES: usize = 8;
/// How long an alternative service is fresh when its entry has no `ma`:
/// 24 hours (RFC 7838 section 3.1).
pub const ALT_SVC_DEFAULT_MAX_AGE_SECONDS: u32 = 24 * 60 * 60;

// ---------------------------------------------------------------------------
// Service descriptor (REQ-WEB-002)
// ---------------------------------------------------------------------------

/// The most other services a descriptor may list.
pub const MAX_LINKED_SERVICES: usize = 16;
/// The longest service name or display name kept.
pub const MAX_SERVICE_NAME: usize = 64;
/// The longest short name of a linked service (Appendix E.1).
pub const MAX_SHORT_NAME: usize = 32;
/// The highest character set region (decision E.4): a 4-bit group.
pub const MAX_REGION: u8 = 15;

// ---------------------------------------------------------------------------
// The zxnet live feed (REQ-INP-022)
// ---------------------------------------------------------------------------

/// Keepalive interval (REQ-INP-022).
pub const ZXNET_KEEPALIVE_US: u64 = 5 * MICROSECONDS_PER_SECOND;
/// Reconnection delay (REQ-INP-022).
pub const ZXNET_RECONNECT_US: u64 = 10 * MICROSECONDS_PER_SECOND;
/// Failed attempts before giving up (REQ-INP-022).
pub const ZXNET_MAX_ATTEMPTS: u8 = 5;
/// Silence that counts as a dropped connection (REQ-INP-022).
pub const ZXNET_INACTIVITY_US: u64 = 5 * MICROSECONDS_PER_SECOND;
/// The protocol version understood (REQ-INP-022).
pub const ZXNET_API_VERSION: u8 = 1;
/// The slot of the displayed page (REQ-INP-022).
pub const ZXNET_DISPLAY_SLOT: u8 = 0;
/// The page walk's default hold timeout: twice the longest page repeat
/// seen in the 1 October 2026 probe (about 6 seconds on `ch4`), so a page
/// is held through at least one full cycle (research/answers-teletext-
/// sources.md section 2.1).
pub const ZXNET_WALK_TIMEOUT_US: u64 = 12 * MICROSECONDS_PER_SECOND;
/// After a walked page's last row arrives, the walk waits this long for
/// more rows before moving on, so a page is never left mid-transmission.
pub const ZXNET_WALK_SETTLE_US: u64 = MICROSECONDS_PER_SECOND;
/// The most pages the walk remembers from `pageExists` (8 magazines of
/// 256 page numbers).
pub const ZXNET_MAX_PAGES: usize = neoteletext_core::limits::PAGE_NUMBERS;

// ---------------------------------------------------------------------------
// Rendering, for ports that draw what the agent fetches
// ---------------------------------------------------------------------------

/// The shortest interval between two legitimately different renderings of
/// one page: one tick of the presentation clock, a sixtieth of a second
/// (neoteletext-common animation.md ANIM-1). Everything a receiver shows is
/// timed on that clock, so a flash phase, a cycling object's frame, a
/// rule's animation and the end of an atomic frame each change a picture
/// on a tick, and no two changes are closer. A port may hold a page's
/// frames to one in each such interval, keeping the newest, without losing
/// any change a viewer could see (NeoTeletext's security review, finding
/// F-11). Before the clock it was one unit of the Level 2.5 and 3.5 flash
/// cycle, a twelfth of a second, which is five of these. Rounded down, so
/// never longer than a tick.
pub const MIN_FRAME_INTERVAL_US: u64 = presentation_tick_due_us(1);
// Sixty intervals fit in one second: the interval is not longer than a tick.
const _: () = assert!(MIN_FRAME_INTERVAL_US * (PRESENTATION_TICKS_PER_SECOND as u64) <= FLASH_CYCLE_US);
// And a flash unit, the least interval before the clock, is whole ticks.
const _: () = assert!(FLASH_UNIT_TICKS as u64 * MIN_FRAME_INTERVAL_US <= FLASH_CYCLE_US / FLASH_UNITS as u64);

// ---------------------------------------------------------------------------
// Atomic frames and sprite sheets (neoteletext-common animation.md ANIM-2,
// ANIM-16, ANIM-17)
// ---------------------------------------------------------------------------

/// The most bytes a receiver holds for one open frame (ANIM-2): at the
/// limit the frame ends, and what it held is applied at once.
pub const MAX_FRAME_BYTES: usize = 262_144;
/// The most ticks of one sixtieth of a second a frame stays open with no
/// end (ANIM-2): two seconds.
pub const MAX_FRAME_TICKS: u32 = 120;
/// The most pages with a frame open at once in a decoder (ANIM-2): a
/// fifth begin is treated as having no frame.
pub const MAX_OPEN_FRAMES: usize = 4;
/// The most bytes of a page's sprite sheet of one kind (ANIM-17).
pub const MAX_SHEET_BYTES: usize = 65_536;

// ---------------------------------------------------------------------------
// Painting as a show (DEC-7031 item 1; REQ-7024, REQ-7025)
// ---------------------------------------------------------------------------

/// The slowest line speed a PAINT record states, in bits a second
/// (DEC-7031 item 1): the 300 bits a second of the earliest videotex
/// modems.
pub const MIN_LINE_SPEED: u32 = 300;
/// The fastest line speed a PAINT record states, in bits a second
/// (DEC-7031 item 1): the fastest of the standard serial speeds.
pub const MAX_LINE_SPEED: u32 = 115_200;
/// The bits one byte takes on an asynchronous serial line (REQ-7024): the
/// start bit, eight data bits and the stop bit.
pub const LINE_BITS_PER_BYTE: u32 = 10;
/// The ticks of the presentation clock in which a line of a given speed
/// delivers as many bytes as its speed is bits a second (DEC-7031 item 1):
/// a receiver paces a stream at `speed` bytes each `LINE_PACE_TICKS` ticks.
pub const LINE_PACE_TICKS: u32 = LINE_BITS_PER_BYTE * PRESENTATION_TICKS_PER_SECOND;
/// The greatest default paint rate a PAINT record states (DEC-7031 item
/// 1): the greatest rate of a ReGIS numbered drawing's own `T` (DEC-6382
/// item 1), in the same unit.
pub const MAX_DEFAULT_PAINT_RATE: u16 = 32_767;

/// The bytes a line of `speed` bits a second has delivered when it has run
/// for `run_ticks` ticks of the presentation clock (REQ-7024), rounded
/// down: what a receiver has fed its renderer of a paced stream by then.
/// It stops at the greatest value rather than wrap.
#[must_use]
pub const fn line_bytes(run_ticks: u64, speed: u32) -> u64 {
    // The pace's ticks are a product of two constants that are not 0.
    match run_ticks.saturating_mul(speed as u64).checked_div(LINE_PACE_TICKS as u64) {
        Some(bytes) => bytes,
        None => 0,
    }
}

// ---------------------------------------------------------------------------
// The user agent's defaults (REQ-WEB-004, REQ-SEC-011, REQ-SEC-020)
// ---------------------------------------------------------------------------

/// Default shortest interval between page fetches: five per second, so
/// next-page and pre-fetching cannot flood a server (REQ-WEB-004).
pub const DEFAULT_FETCH_INTERVAL_US: u64 = MICROSECONDS_PER_SECOND / 5;
/// Default time limit for a connection to open (REQ-SEC-011).
pub const DEFAULT_CONNECT_TIMEOUT_US: u64 = 10 * MICROSECONDS_PER_SECOND;
/// Default time limit for a whole request and response (REQ-SEC-011).
pub const DEFAULT_RESPONSE_TIMEOUT_US: u64 = 30 * MICROSECONDS_PER_SECOND;
/// The longest `Retry-After` honoured: a server cannot silence the client
/// for longer than this.
pub const MAX_RETRY_AFTER_US: u64 = 600 * MICROSECONDS_PER_SECOND;
/// The whole of one snapshot, from the open to its end (REQ-6880 item 5,
/// neoteletext-common `docs/tab-thumbnails.md` section 4): the connect
/// and response limits, the server's longest wait on its program's
/// snapshot answer (`SNAPSHOT_ANSWER_MS`, 2,000 ms) and then on the page's
/// description (`DESCRIPTION_WAIT_MS`, 2,000 ms), with room for a slow link,
/// and above the server's own 10-second life of a snapshot connection
/// (`SNAPSHOT_CONNECTION_MS`), so that the server's answer, a DENIED 503
/// included, arrives before the agent gives up.
pub const SNAPSHOT_TIME_LIMIT_US: u64 = 15 * MICROSECONDS_PER_SECOND;
/// The server's life of a snapshot connection, `SNAPSHOT_CONNECTION_MS`
/// (REQ-6882), which the snapshot's time limit must exceed.
const SERVER_SNAPSHOT_CONNECTION_US: u64 = 10 * MICROSECONDS_PER_SECOND;
const _: () = assert!(SNAPSHOT_TIME_LIMIT_US > SERVER_SNAPSHOT_CONNECTION_US);
/// Page requests waiting for the fetch connection.
pub const PAGE_QUEUE: usize = 16;
/// Pages whose validators and freshness are remembered (REQ-WEB-004).
pub const CACHE_ENTRIES: usize = 32;
/// Hosts remembered as reached over HTTPS this session (REQ-SEC-007).
pub const SECURE_HOSTS: usize = 32;
/// Pages a push subscription may name (REQ-WEB-005).
pub const MAX_SUBSCRIBED_PAGES: usize = 32;
