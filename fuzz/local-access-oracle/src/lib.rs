//! The independent checker of the local access rule: a second,
//! deliberately simple implementation of the rule that
//! `neoteletext-local-access` implements, used only by the differential
//! fuzz target `local_access_differential` and by its own tests (the
//! browser's REQ-7492 items 1 and 2).
//!
//! It is test-only and must never be linked by a program (REQ-7492 item
//! 3): a program that depended on it would have two rules, and the point of
//! this one is to disagree with the real one when either is wrong.
//!
//! It was written from the requirements' text alone, not from the one
//! rule's code, and shares no code, table or constant with it:
//! - REQ-7479: the three address spaces, by literal first and last
//!   addresses, with every embedded IPv4 address read at its own byte
//!   positions ([`oracle_space`]);
//! - REQ-7478: host names judged before any lookup ([`oracle_judge_host`]);
//! - REQ-7472 and REQ-7473: the `--allow-local-ips` list, its refusals and
//!   its matching ([`oracle_parse`], [`oracle_allows`]);
//! - REQ-7475: the decision order ([`oracle_decide`]).
//!
//! It is written for obviousness, not speed, and uses the standard
//! library freely, since it never runs in a program.
// The independent checker reads the fuzzer's untrusted input, so it keeps
// the engine's rule for such crates (DEVELOPMENT.md section 6); its tests
// may index and panic.
#![cfg_attr(
    not(test),
    deny(
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::vec::Vec;

/// The three address spaces of REQ-7479.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OracleSpace {
    /// Anything not loopback or local.
    Public,
    /// The local network, or a translator in front of it.
    Local,
    /// This computer.
    Loopback,
}

/// An IPv4 address from its four bytes, as it is written.
const fn four(a: u8, b: u8, c: u8, d: u8) -> u32 {
    u32::from_be_bytes([a, b, c, d])
}

/// An IPv6 address from its eight groups, as it is written.
const fn six(groups: [u16; 8]) -> u128 {
    let [g0, g1, g2, g3, g4, g5, g6, g7] = groups;
    Ipv6Addr::new(g0, g1, g2, g3, g4, g5, g6, g7).to_bits()
}

/// One block of addresses, its first and last address written out.
struct Block4 {
    first: u32,
    last: u32,
    space: OracleSpace,
}

/// REQ-7479 items 1 to 3, IPv4. Everything not here is public.
const BLOCKS4: [Block4; 11] = [
    // Item 1: 127.0.0.0/8.
    Block4 { first: four(127, 0, 0, 0), last: four(127, 255, 255, 255), space: OracleSpace::Loopback },
    // Item 1: 0.0.0.0/32.
    Block4 { first: four(0, 0, 0, 0), last: four(0, 0, 0, 0), space: OracleSpace::Loopback },
    // Item 2: the rest of 0.0.0.0/8 (RFC 1122 section 3.2.1.3).
    Block4 { first: four(0, 0, 0, 1), last: four(0, 255, 255, 255), space: OracleSpace::Local },
    // Item 2: 10.0.0.0/8 (RFC 1918).
    Block4 { first: four(10, 0, 0, 0), last: four(10, 255, 255, 255), space: OracleSpace::Local },
    // Item 2: 100.64.0.0/10 (RFC 6598).
    Block4 { first: four(100, 64, 0, 0), last: four(100, 127, 255, 255), space: OracleSpace::Local },
    // Item 2: 169.254.0.0/16 (RFC 3927).
    Block4 { first: four(169, 254, 0, 0), last: four(169, 254, 255, 255), space: OracleSpace::Local },
    // Item 2: 172.16.0.0/12 (RFC 1918).
    Block4 { first: four(172, 16, 0, 0), last: four(172, 31, 255, 255), space: OracleSpace::Local },
    // Item 3: 192.0.0.0/24 (RFC 6890 section 2.2.2).
    Block4 { first: four(192, 0, 0, 0), last: four(192, 0, 0, 255), space: OracleSpace::Local },
    // Item 2: 192.168.0.0/16 (RFC 1918).
    Block4 { first: four(192, 168, 0, 0), last: four(192, 168, 255, 255), space: OracleSpace::Local },
    // Item 3: 198.18.0.0/15 (RFC 2544 appendix C.2.2).
    Block4 { first: four(198, 18, 0, 0), last: four(198, 19, 255, 255), space: OracleSpace::Local },
    // Item 3: multicast 224.0.0.0/4 and everything above it, broadcast included.
    Block4 { first: four(224, 0, 0, 0), last: four(255, 255, 255, 255), space: OracleSpace::Local },
];

/// One block of IPv6 addresses with no IPv4 address inside.
struct Block6 {
    first: u128,
    last: u128,
    space: OracleSpace,
}

/// REQ-7479 items 1 to 3, IPv6, the blocks judged as a whole.
const BLOCKS6: [Block6; 9] = [
    // Item 1: ::/128.
    Block6 { first: six([0, 0, 0, 0, 0, 0, 0, 0]), last: six([0, 0, 0, 0, 0, 0, 0, 0]), space: OracleSpace::Loopback },
    // Item 1: ::1/128.
    Block6 { first: six([0, 0, 0, 0, 0, 0, 0, 1]), last: six([0, 0, 0, 0, 0, 0, 0, 1]), space: OracleSpace::Loopback },
    // Item 3: the IPv4-compatible addresses, ::/96 but :: and ::1 (RFC 4291 section 2.5.5.1).
    Block6 {
        first: six([0, 0, 0, 0, 0, 0, 0, 2]),
        last: six([0, 0, 0, 0, 0, 0, 0xffff, 0xffff]),
        space: OracleSpace::Local,
    },
    // Item 2: fc00::/7 (RFC 4193).
    Block6 {
        first: six([0xfc00, 0, 0, 0, 0, 0, 0, 0]),
        last: six([0xfdff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        space: OracleSpace::Local,
    },
    // Item 2: fe80::/10 (RFC 4291 section 2.5.6).
    Block6 {
        first: six([0xfe80, 0, 0, 0, 0, 0, 0, 0]),
        last: six([0xfebf, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        space: OracleSpace::Local,
    },
    // Item 2: fec0::/10 (RFC 3879).
    Block6 {
        first: six([0xfec0, 0, 0, 0, 0, 0, 0, 0]),
        last: six([0xfeff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        space: OracleSpace::Local,
    },
    // Item 2: 2001:db8::/32 (RFC 3849).
    Block6 {
        first: six([0x2001, 0x0db8, 0, 0, 0, 0, 0, 0]),
        last: six([0x2001, 0x0db8, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        space: OracleSpace::Local,
    },
    // Item 2: 3fff::/20 (RFC 9637).
    Block6 {
        first: six([0x3fff, 0, 0, 0, 0, 0, 0, 0]),
        last: six([0x3fff, 0x0fff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        space: OracleSpace::Local,
    },
    // Item 3: multicast ff00::/8 (RFC 4291 section 2.7).
    Block6 {
        first: six([0xff00, 0, 0, 0, 0, 0, 0, 0]),
        last: six([0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        space: OracleSpace::Local,
    },
];

/// Where an IPv4 address sits inside an IPv6 address: the indices, 0 the
/// most significant, of its four bytes, and whether its bits are inverted.
#[derive(Clone, Copy)]
struct Reading {
    bytes: [usize; 4],
    inverted: bool,
    /// Bytes that must all be zero for this reading to be one at all: for
    /// NAT64 local-use's shorter readings the "u" octet, byte 8, and the
    /// suffix after the IPv4 address (RFC 6052 section 2.2, and REQ-7479
    /// item 4's "as the engine's `nat64_local_use_blocked` does today").
    zero: &'static [usize],
}

/// The last 32 bits, bytes 12 to 15.
const LAST_32_BITS: Reading = Reading { bytes: [12, 13, 14, 15], inverted: false, zero: &[] };

/// REQ-7479 item 4: each IPv6 block that holds an IPv4 address.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Embedding {
    /// `::ffff:0:0/96` (RFC 4291 section 2.5.5.2): the address is the IPv4
    /// address, in its own space.
    Mapped,
    /// A translator's prefix: local when any reading is not public.
    Translator,
}

/// One IPv6 block holding an IPv4 address.
struct Embedded {
    first: u128,
    last: u128,
    embedding: Embedding,
    readings: &'static [Reading],
}

/// REQ-7479 item 4.
const EMBEDDED: [Embedded; 5] = [
    // IPv4-mapped, ::ffff:0:0/96: the last 32 bits.
    Embedded {
        first: six([0, 0, 0, 0, 0, 0xffff, 0, 0]),
        last: six([0, 0, 0, 0, 0, 0xffff, 0xffff, 0xffff]),
        embedding: Embedding::Mapped,
        readings: &[LAST_32_BITS],
    },
    // NAT64's well-known prefix 64:ff9b::/96 (RFC 6052 section 2.1): the last 32 bits.
    Embedded {
        first: six([0x64, 0xff9b, 0, 0, 0, 0, 0, 0]),
        last: six([0x64, 0xff9b, 0, 0, 0, 0, 0xffff, 0xffff]),
        embedding: Embedding::Translator,
        readings: &[LAST_32_BITS],
    },
    // NAT64's local-use prefix 64:ff9b:1::/48 (RFC 8215 section 4), read at
    // every position RFC 6052 section 2.2's table gives for prefixes of 48,
    // 56, 64 and 96 bits. Byte 8 (bits 64 to 71) is the "u" octet: the
    // shorter readings step over it, and are readings only when it and the
    // suffix after their IPv4 address are zero.
    Embedded {
        first: six([0x64, 0xff9b, 1, 0, 0, 0, 0, 0]),
        last: six([0x64, 0xff9b, 1, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        embedding: Embedding::Translator,
        readings: &[
            // /48: bits 48 to 63, then bits 72 to 87.
            Reading { bytes: [6, 7, 9, 10], inverted: false, zero: &[8, 11, 12, 13, 14, 15] },
            // /56: bits 56 to 63, then bits 72 to 95.
            Reading { bytes: [7, 9, 10, 11], inverted: false, zero: &[8, 12, 13, 14, 15] },
            // /64: bits 72 to 103.
            Reading { bytes: [9, 10, 11, 12], inverted: false, zero: &[8, 13, 14, 15] },
            // /96: bits 96 to 127.
            LAST_32_BITS,
        ],
    },
    // 6to4, 2002::/16 (RFC 3056 section 2): bits 16 to 47.
    Embedded {
        first: six([0x2002, 0, 0, 0, 0, 0, 0, 0]),
        last: six([0x2002, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        embedding: Embedding::Translator,
        readings: &[Reading { bytes: [2, 3, 4, 5], inverted: false, zero: &[] }],
    },
    // Teredo, 2001::/32 (RFC 4380 section 4): the server at bits 32 to 63,
    // the client at bits 96 to 127 with every bit inverted.
    Embedded {
        first: six([0x2001, 0, 0, 0, 0, 0, 0, 0]),
        last: six([0x2001, 0, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff]),
        embedding: Embedding::Translator,
        readings: &[
            Reading { bytes: [4, 5, 6, 7], inverted: false, zero: &[] },
            Reading { bytes: [12, 13, 14, 15], inverted: true, zero: &[] },
        ],
    },
];

/// The IPv4 address `reading` finds in `address`.
fn read(address: u128, reading: Reading) -> u32 {
    let bytes = address.to_be_bytes();
    let mut v4 = [0u8; 4];
    for (out, &index) in v4.iter_mut().zip(reading.bytes.iter()) {
        *out = bytes.get(index).copied().unwrap_or(0);
    }
    let value = u32::from_be_bytes(v4);
    if reading.inverted { !value } else { value }
}

/// REQ-7479, IPv4.
fn space4(address: u32) -> OracleSpace {
    BLOCKS4
        .iter()
        .find(|block| block.first <= address && address <= block.last)
        .map_or(OracleSpace::Public, |block| block.space)
}

/// Whether `reading` is a reading of `address`: every byte it needs zero
/// is.
fn applies(address: u128, reading: Reading) -> bool {
    let bytes = address.to_be_bytes();
    reading.zero.iter().all(|&index| bytes.get(index) == Some(&0))
}

/// REQ-7479, IPv6.
fn space6(address: u128) -> OracleSpace {
    if let Some(block) = BLOCKS6.iter().find(|block| block.first <= address && address <= block.last) {
        return block.space;
    }
    if let Some(block) = EMBEDDED.iter().find(|block| block.first <= address && address <= block.last) {
        return match block.embedding {
            Embedding::Mapped => space4(read(address, LAST_32_BITS)),
            // Item 4: a translator reaches a network, never this computer.
            Embedding::Translator => {
                if block.readings.iter().any(|&reading| {
                    applies(address, reading) && space4(read(address, reading)) != OracleSpace::Public
                }) {
                    OracleSpace::Local
                } else {
                    OracleSpace::Public
                }
            }
        };
    }
    OracleSpace::Public
}

/// The address space of `address` (REQ-7479).
#[must_use]
pub fn oracle_space(address: IpAddr) -> OracleSpace {
    match address {
        IpAddr::V4(v4) => space4(v4.to_bits()),
        IpAddr::V6(v6) => space6(v6.to_bits()),
    }
}

/// Whether `address` is IPv4-mapped, `::ffff:0:0` to `::ffff:255.255.255.255`.
fn is_mapped(address: Ipv6Addr) -> bool {
    let bits = address.to_bits();
    six([0, 0, 0, 0, 0, 0xffff, 0, 0]) <= bits && bits <= six([0, 0, 0, 0, 0, 0xffff, 0xffff, 0xffff])
}

/// The address as connected: an IPv4-mapped address is its IPv4 address
/// (REQ-7472).
#[must_use]
pub fn oracle_canonical(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) if is_mapped(v6) => IpAddr::V4(Ipv4Addr::from_bits(read(v6.to_bits(), LAST_32_BITS))),
        other => other,
    }
}

/// What a host is before any lookup (REQ-7478).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OracleHost {
    /// An address written out, judged as that address.
    Address(IpAddr),
    /// A name for the system resolver.
    Resolve,
    /// Not a DNS name.
    NotAName,
    /// A name the system resolver would read as an address.
    Numeric,
    /// A local name, refused without the flag.
    Local,
}

/// REQ-7478 item 4: the names, besides every single-label name, that are
/// local whatever comes before them.
const LOCAL_ENDINGS: [&str; 9] =
    [".localhost", ".local", ".internal", ".home.arpa", ".lan", ".corp", ".intranet", ".private", ".localdomain"];

/// REQ-7478 item 4: names local in themselves. `home.arpa` is its own
/// ending without the dot, and has two labels, so is listed.
const LOCAL_WHOLE: [&str; 2] = ["localhost", "home.arpa"];

/// REQ-7478 item 2: RFC 1035 section 2.3.4.
const LONGEST_NAME: usize = 253;
/// REQ-7478 item 2: RFC 1035 section 2.3.4.
const LONGEST_LABEL: usize = 63;

/// Whether `host` is a DNS name by REQ-7478 item 2.
fn is_dns_name(host: &str) -> bool {
    if host.is_empty() || host.len() > LONGEST_NAME {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= LONGEST_LABEL
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Whether `host`, a DNS name, ends in `ending`, ignoring letter case.
fn ends_with_ignoring_case(host: &str, ending: &str) -> bool {
    host.len()
        .checked_sub(ending.len())
        .and_then(|start| host.get(start..))
        .is_some_and(|tail| tail.eq_ignore_ascii_case(ending))
}

/// Whether `host`, a DNS name, is a local name by REQ-7478 item 4.
fn is_local_name(host: &str) -> bool {
    !host.contains('.')
        || LOCAL_WHOLE.iter().any(|whole| host.eq_ignore_ascii_case(whole))
        || LOCAL_ENDINGS.iter().any(|ending| ends_with_ignoring_case(host, ending))
}

/// Judge `host` before any lookup (REQ-7478), `flag_given` saying whether
/// the browser was started with `--allow-local-ips`.
#[must_use]
pub fn oracle_judge_host(host: &str, flag_given: bool) -> OracleHost {
    let host = host.strip_suffix('.').unwrap_or(host);
    if let Ok(v4) = host.parse::<Ipv4Addr>() {
        return OracleHost::Address(IpAddr::V4(v4));
    }
    if let Ok(v6) = host.parse::<Ipv6Addr>() {
        return OracleHost::Address(IpAddr::V6(v6));
    }
    if let Some(inside) = host.strip_prefix('[').and_then(|rest| rest.strip_suffix(']'))
        && let Ok(v6) = inside.parse::<Ipv6Addr>()
    {
        return OracleHost::Address(IpAddr::V6(v6));
    }
    if !is_dns_name(host) {
        return OracleHost::NotAName;
    }
    let last_label = host.rsplit('.').next().unwrap_or(host);
    if last_label.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
        return OracleHost::Numeric;
    }
    if is_local_name(host) && !flag_given {
        return OracleHost::Local;
    }
    OracleHost::Resolve
}

/// One item of `--allow-local-ips` (REQ-7472).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OracleItem {
    /// `all`.
    All,
    /// `localhost`.
    Localhost,
    /// One address.
    Address(IpAddr),
    /// A range: its network address and prefix length.
    Range(IpAddr, u8),
}

/// Why an item is refused (REQ-7473).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OracleRefusal {
    /// Item 1.
    Empty,
    /// Item 2.
    TooLong,
    /// Items 3 to 5, without a slash: not `all`, `localhost` or an address.
    NotAnItem,
    /// Item 6, an address.
    MappedAddress,
    /// Item 7.
    PublicAddress,
    /// Items 3 to 5, with a slash: what comes before it is not an address.
    RangeAddress,
    /// Item 8, with the family's width.
    PrefixLength {
        /// 32 or 128.
        width: u8,
    },
    /// Item 6, a range.
    MappedRange,
    /// Item 9, naming the network address meant.
    NotNetworkAddress {
        /// The network address of the prefix.
        network: IpAddr,
        /// The prefix length given.
        prefix: u8,
    },
    /// Item 10.
    PublicRange,
    /// Item 11.
    TooMany,
}

/// A refused list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OracleListError<'a> {
    /// The refused item's text.
    pub item: &'a str,
    /// Why.
    pub refusal: OracleRefusal,
}

/// A list read from every use of `--allow-local-ips`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OracleList {
    /// The distinct items in the order first given, or `all` alone.
    pub items: Vec<OracleItem>,
}

/// REQ-7472: `MAX_ITEM_TEXT`, the longest IPv6 address written out (45),
/// a slash and three digits.
const LONGEST_ITEM: usize = 45 + 1 + 3;
/// REQ-7472: `MAX_ITEMS`.
const MOST_ITEMS: usize = 64;

/// The mask of an IPv4 prefix of `prefix` bits, `prefix` at most 32.
fn mask4(prefix: u8) -> u32 {
    32u32.checked_sub(u32::from(prefix)).and_then(|shift| u32::MAX.checked_shl(shift)).unwrap_or(0)
}

/// The mask of an IPv6 prefix of `prefix` bits, `prefix` at most 128.
fn mask6(prefix: u8) -> u128 {
    128u32.checked_sub(u32::from(prefix)).and_then(|shift| u128::MAX.checked_shl(shift)).unwrap_or(0)
}

/// Whether every IPv4 address from `first` to `last` is loopback or local,
/// walking the blocks from `first` upwards.
fn all_non_public4(first: u32, last: u32) -> bool {
    let mut at = first;
    loop {
        let Some(block) = BLOCKS4.iter().find(|block| block.first <= at && at <= block.last) else {
            return false;
        };
        if block.last >= last {
            return true;
        }
        match block.last.checked_add(1) {
            Some(next) => at = next,
            None => return true,
        }
    }
}

/// Whether every address of the IPv4 range `network`/`prefix` is loopback
/// or local.
fn range_non_public4(network: u32, prefix: u8) -> bool {
    let first = network & mask4(prefix);
    all_non_public4(first, first | !mask4(prefix))
}

/// How many of `reading`'s 32 bits a range of prefix `prefix` fixes: the
/// bits of each source byte that lie before the prefix's end.
fn fixed_bits(reading: Reading, prefix: u8) -> u8 {
    let mut fixed = 0u8;
    for &index in &reading.bytes {
        let byte_start = u8::try_from(index).unwrap_or(u8::MAX).saturating_mul(8);
        fixed = fixed.saturating_add(prefix.saturating_sub(byte_start).min(8));
    }
    fixed
}

/// Whether every address of `network`/`prefix` gives a loopback or local
/// IPv4 address at `reading`: the reading sees a range whose fixed bits
/// are the ones the IPv6 prefix fixes, which come first since a reading's
/// source bytes run in order.
fn reading_non_public(network: u128, prefix: u8, reading: Reading) -> bool {
    range_non_public4(read(network, reading), fixed_bits(reading, prefix))
}

/// The most free bits for which a local-use NAT64 range is checked address
/// by address, 256 addresses, where no single reading decides it.
const MOST_ENUMERATED_BITS: u8 = 8;

/// Whether every address of `network`/`prefix`, which lies wholly inside
/// `block`, is loopback or local.
fn embedded_range_non_public(block: &Embedded, network: u128, prefix: u8) -> bool {
    match block.embedding {
        // A mapped address is its IPv4 address.
        Embedding::Mapped => reading_non_public(network, prefix, LAST_32_BITS),
        // Any one reading wholly non-public makes every address non-public.
        // For one or two independent readings (NAT64's well-known prefix,
        // 6to4, Teredo's server and client) that is also the only way: a
        // public address in each reading combines into a public address.
        // For local-use NAT64, whose readings share bytes, it is not, and
        // only a small range is checked exactly; a larger one is refused,
        // the stricter answer (REQ-7492's allowed asymmetry is the other
        // way round, so this stays within it).
        Embedding::Translator => {
            // A reading with conditions holds only for the addresses that
            // meet them, so only one without decides a range alone.
            if block.readings.iter().any(|&reading| reading.zero.is_empty() && reading_non_public(network, prefix, reading)) {
                return true;
            }
            let free = 128u8.saturating_sub(prefix);
            if block.readings.len() > 2 && free <= MOST_ENUMERATED_BITS {
                let count = 1u128.checked_shl(u32::from(free)).unwrap_or(0);
                return (0..count).all(|host| space6(network | host) != OracleSpace::Public);
            }
            false
        }
    }
}

/// Whether every address of the IPv6 range `network`/`prefix` is loopback
/// or local, walking the blocks from its first address upwards.
fn range_non_public6(network: u128, prefix: u8) -> bool {
    let first = network & mask6(prefix);
    let last = first | !mask6(prefix);
    let mut at = first;
    loop {
        if let Some(block) = BLOCKS6.iter().find(|block| block.first <= at && at <= block.last) {
            if block.last >= last {
                return true;
            }
            match block.last.checked_add(1) {
                Some(next) => at = next,
                None => return true,
            }
        } else if let Some(block) = EMBEDDED.iter().find(|block| block.first <= at && at <= block.last) {
            // Both are prefixes, so the range either lies inside the block
            // or holds all of it, and every such block holds a public address.
            return first >= block.first && last <= block.last && embedded_range_non_public(block, first, prefix);
        } else {
            return false;
        }
    }
}

/// Read one item (REQ-7472 and REQ-7473), in REQ-7473's order.
///
/// # Errors
///
/// The refusal of REQ-7473 that applies first.
pub fn oracle_item(text: &str) -> Result<OracleItem, OracleRefusal> {
    if text.is_empty() {
        return Err(OracleRefusal::Empty);
    }
    if text.len() > LONGEST_ITEM {
        return Err(OracleRefusal::TooLong);
    }
    if text == "all" {
        return Ok(OracleItem::All);
    }
    if text == "localhost" {
        return Ok(OracleItem::Localhost);
    }
    let Some((address_text, prefix_text)) = text.split_once('/') else {
        let address: IpAddr = text.parse().map_err(|_| OracleRefusal::NotAnItem)?;
        if let IpAddr::V6(v6) = address
            && is_mapped(v6)
        {
            return Err(OracleRefusal::MappedAddress);
        }
        if oracle_space(address) == OracleSpace::Public {
            return Err(OracleRefusal::PublicAddress);
        }
        return Ok(OracleItem::Address(address));
    };
    let address: IpAddr = address_text.parse().map_err(|_| OracleRefusal::RangeAddress)?;
    let width: u8 = if address.is_ipv4() { 32 } else { 128 };
    let bad_prefix = OracleRefusal::PrefixLength { width };
    if prefix_text.is_empty() || !prefix_text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad_prefix);
    }
    let prefix: u8 = prefix_text.parse().map_err(|_| bad_prefix)?;
    if prefix > width {
        return Err(bad_prefix);
    }
    match address {
        IpAddr::V4(v4) => {
            let network = v4.to_bits() & mask4(prefix);
            if network != v4.to_bits() {
                return Err(OracleRefusal::NotNetworkAddress {
                    network: IpAddr::V4(Ipv4Addr::from_bits(network)),
                    prefix,
                });
            }
            if !range_non_public4(network, prefix) {
                return Err(OracleRefusal::PublicRange);
            }
        }
        IpAddr::V6(v6) => {
            if is_mapped(v6) {
                return Err(OracleRefusal::MappedRange);
            }
            let network = v6.to_bits() & mask6(prefix);
            if network != v6.to_bits() {
                return Err(OracleRefusal::NotNetworkAddress {
                    network: IpAddr::V6(Ipv6Addr::from_bits(network)),
                    prefix,
                });
            }
            if !range_non_public6(network, prefix) {
                return Err(OracleRefusal::PublicRange);
            }
        }
    }
    Ok(OracleItem::Range(address, prefix))
}

/// Read every use of `--allow-local-ips`, each the text after `=`
/// (REQ-7472 and REQ-7473).
///
/// # Errors
///
/// The first item refused, in the order given; no use at all is an empty
/// item.
pub fn oracle_parse<'a, I: IntoIterator<Item = &'a str>>(values: I) -> Result<OracleList, OracleListError<'a>> {
    let mut items: Vec<OracleItem> = Vec::new();
    let mut any_value = false;
    for value in values {
        any_value = true;
        for text in value.split(',') {
            let item = oracle_item(text).map_err(|refusal| OracleListError { item: text, refusal })?;
            if items.contains(&item) {
                continue;
            }
            if items.len() >= MOST_ITEMS {
                return Err(OracleListError { item: text, refusal: OracleRefusal::TooMany });
            }
            items.push(item);
        }
    }
    if !any_value {
        return Err(OracleListError { item: "", refusal: OracleRefusal::Empty });
    }
    if items.contains(&OracleItem::All) {
        items = Vec::from([OracleItem::All]);
    }
    Ok(OracleList { items })
}

/// Whether `list` allows `target` (REQ-7472): `all` every loopback and
/// local address, `localhost` every loopback address, an address itself,
/// a range every address in it; an IPv4-mapped target read as its IPv4
/// address.
#[must_use]
pub fn oracle_allows(list: &OracleList, target: IpAddr) -> bool {
    let target = oracle_canonical(target);
    list.items.iter().any(|item| match *item {
        OracleItem::All => oracle_space(target) != OracleSpace::Public,
        // A translator's address is local, never loopback (REQ-7479 item 4),
        // so `localhost` never reaches one.
        OracleItem::Localhost => oracle_space(target) == OracleSpace::Loopback,
        OracleItem::Address(address) => address == target,
        OracleItem::Range(network, prefix) => match (network, target) {
            (IpAddr::V4(network), IpAddr::V4(target)) => target.to_bits() & mask4(prefix) == network.to_bits(),
            (IpAddr::V6(network), IpAddr::V6(target)) => target.to_bits() & mask6(prefix) == network.to_bits(),
            _ => false,
        },
    })
}

/// The page that asks for a connection (REQ-7475 item 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OracleAsker {
    /// The page's own address space.
    pub space: OracleSpace,
    /// Whether the page is a secure context.
    pub secure: bool,
}

/// The decision (REQ-7475).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OracleAccess {
    /// Item 1: a public address.
    Public,
    /// Items 4 and 5: allowed.
    Allowed,
    /// Item 2.
    NoFlag,
    /// Item 3.
    NotListed,
    /// Item 5: a public secure page asking for a local address.
    NeedsLocalNetwork,
    /// Item 5: a public secure page asking for a loopback address.
    NeedsThisDevice,
    /// Item 5: a public page that is not a secure context.
    Refused,
}

/// Decide a connection to `target` (REQ-7475), in its order.
#[must_use]
pub fn oracle_decide(list: Option<&OracleList>, asker: Option<OracleAsker>, target: IpAddr) -> OracleAccess {
    let target = oracle_canonical(target);
    let space = oracle_space(target);
    if space == OracleSpace::Public {
        return OracleAccess::Public;
    }
    let Some(list) = list else {
        return OracleAccess::NoFlag;
    };
    if !oracle_allows(list, target) {
        return OracleAccess::NotListed;
    }
    let Some(asker) = asker else {
        return OracleAccess::Allowed;
    };
    if asker.space != OracleSpace::Public {
        return OracleAccess::Allowed;
    }
    if !asker.secure {
        return OracleAccess::Refused;
    }
    if space == OracleSpace::Loopback { OracleAccess::NeedsThisDevice } else { OracleAccess::NeedsLocalNetwork }
}

#[cfg(test)]
mod tests;
