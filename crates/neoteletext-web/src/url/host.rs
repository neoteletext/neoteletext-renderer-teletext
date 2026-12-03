//! The host grammar of the strict address parser (REQ-WEB-016): DNS names
//! of ASCII labels, IPv4 in strict dotted decimal, and IPv6 as RFC 4291
//! section 2.2 writes it, with the forms other parsers read as numbers
//! refused.

use super::{IpAddress, UrlError};
use neoteletext_local_access::literal::{self, IPV4_GROUPS};

use crate::bytes::{Overflow, Writer};
use crate::consts::{IPV4_OCTETS, IPV6_GROUPS, MAX_HOST_NAME_LENGTH, MAX_LABEL_LENGTH};

/// `text` as an IP address when it is one, as a host is written without
/// brackets: strict dotted decimal, or RFC 4291's text form.
#[must_use]
pub fn ip_literal(text: &str) -> Option<IpAddress> {
    if text.contains(':') {
        parse_ipv6(text.as_bytes()).ok().map(IpAddress::V6)
    } else {
        parse_ipv4(text.as_bytes()).ok().map(IpAddress::V4)
    }
}

/// Parses an IPv4 address in strict dotted decimal: four parts of one to
/// three digits, no leading zeros, each at most 255. The local access
/// rule's reader, so that a URL's host and the rule read an address alike.
pub(super) fn parse_ipv4(text: &[u8]) -> Result<[u8; IPV4_OCTETS], UrlError> {
    literal::parse_ipv4(text).map(|address| address.octets()).ok_or(UrlError::Ipv4)
}

/// Parses an IPv6 address (RFC 4291 section 2.2): eight groups of one to
/// four hexadecimal digits, one `::` standing for one or more zero groups,
/// and an optional dotted IPv4 tail. Zone identifiers are rejected. The
/// local access rule's reader, as for IPv4.
pub(super) fn parse_ipv6(text: &[u8]) -> Result<[u16; IPV6_GROUPS], UrlError> {
    literal::parse_ipv6(text).map(|address| address.segments()).ok_or(UrlError::Ipv6)
}

/// True for a label that a URL parser elsewhere would read as a number:
/// all decimal digits, or `0x` followed by hexadecimal digits.
fn is_numeric_label(label: &[u8]) -> bool {
    if !label.is_empty() && label.iter().all(u8::is_ascii_digit) {
        return true;
    }
    match label {
        [b'0', b'x' | b'X', rest @ ..] => rest.iter().all(u8::is_ascii_hexdigit),
        _ => false,
    }
}

/// Classifies and checks a host that is not in brackets.
pub(super) fn check_host(host: &[u8]) -> Result<Option<IpAddress>, UrlError> {
    if host.is_empty() {
        return Err(UrlError::Host);
    }
    let last_label = host.rsplit(|&b| b == b'.').next().unwrap_or(&[]);
    // A host ending in a numeric label is an IPv4 address to other
    // parsers (the WHATWG URL Standard's "ends in a number"), so it must be
    // strict dotted decimal here or be rejected: this closes the octal,
    // hexadecimal and shortened forms.
    if is_numeric_label(last_label) {
        return parse_ipv4(host).map(|octets| Some(IpAddress::V4(octets)));
    }
    if host.len() > MAX_HOST_NAME_LENGTH {
        return Err(UrlError::Host);
    }
    for label in host.split(|&b| b == b'.') {
        let valid = !label.is_empty()
            && label.len() <= MAX_LABEL_LENGTH
            && label.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'-')
            && label.first() != Some(&b'-')
            && label.last() != Some(&b'-');
        if !valid {
            return Err(UrlError::Host);
        }
    }
    Ok(None)
}

/// The groups of an IPv4-mapped address's prefix, `::ffff:0:0/96` (RFC
/// 4291 section 2.5.5.2): five zero groups, then `ffff`.
const IPV4_MAPPED_PREFIX: [u16; IPV6_GROUPS - IPV4_GROUPS] = [0, 0, 0, 0, 0, 0xFFFF];
/// The bits of one hexadecimal digit, and of one IPv6 group.
const NIBBLE_BITS: u32 = 4;
const NIBBLE_MASK: u16 = 0xF;
const GROUP_NIBBLES: u32 = u16::BITS / NIBBLE_BITS;

/// Writes `groups` in RFC 5952's text form (section 4): lower-case digits
/// without leading zeros, the longest run of two or more zero groups (the
/// first, when runs tie) as `::`, and an IPv4-mapped address in its mixed
/// form `::ffff:a.b.c.d` (section 5). One address then has one spelling,
/// so hosts compare as text (decision E.114 item 9, finding F-96).
pub(super) fn write_ipv6(groups: &[u16; IPV6_GROUPS], writer: &mut Writer<'_>) -> Result<(), Overflow> {
    if groups.starts_with(&IPV4_MAPPED_PREFIX) {
        writer.put(b"::ffff:")?;
        let [high, low] = groups
            .get(IPV4_MAPPED_PREFIX.len()..)
            .map_or([0, 0], |tail| [tail.first().copied().unwrap_or(0), tail.get(1).copied().unwrap_or(0)]);
        let [a, b] = high.to_be_bytes();
        let [c, d] = low.to_be_bytes();
        for (index, octet) in [a, b, c, d].into_iter().enumerate() {
            if index > 0 {
                writer.byte(b'.')?;
            }
            writer.decimal(u64::from(octet))?;
        }
        return Ok(());
    }
    // The longest run of zero groups, if it is two or more long.
    let (mut best_start, mut best_len, mut run_start, mut run_len) = (0usize, 0usize, 0usize, 0usize);
    for (index, &group) in groups.iter().enumerate() {
        if group == 0 {
            if run_len == 0 {
                run_start = index;
            }
            run_len = run_len.saturating_add(1);
            if run_len > best_len {
                (best_start, best_len) = (run_start, run_len);
            }
        } else {
            run_len = 0;
        }
    }
    let compressed = (best_len >= IPV4_GROUPS).then_some(best_start..best_start.saturating_add(best_len));
    let mut index = 0usize;
    while let Some(&group) = groups.get(index) {
        if let Some(run) = compressed.as_ref().filter(|run| run.start == index) {
            writer.put(b"::")?;
            index = run.end;
            continue;
        }
        if index > 0 && compressed.as_ref().is_none_or(|run| run.end != index) {
            writer.byte(b':')?;
        }
        write_group(group, writer)?;
        index = index.saturating_add(1);
    }
    Ok(())
}

/// One group in lower-case hexadecimal without leading zeros.
fn write_group(group: u16, writer: &mut Writer<'_>) -> Result<(), Overflow> {
    let mut started = false;
    for nibble in (0..GROUP_NIBBLES).rev() {
        let digit = u8::try_from((group >> nibble.saturating_mul(NIBBLE_BITS)) & NIBBLE_MASK).unwrap_or(0);
        started |= digit != 0 || nibble == 0;
        if started {
            writer.byte(neoteletext_core::types::hex_digit(digit).to_ascii_lowercase())?;
        }
    }
    Ok(())
}
