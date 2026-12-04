//! Addresses written out, read exactly as the standard library's
//! `FromStr` reads them for `Ipv4Addr`, `Ipv6Addr` and `IpAddr`, but with
//! no panic path. The standard library's IPv6 reader indexes its group
//! arrays and so links `core`'s slice-index panic into an image that must
//! have none (REQ-GEN-019, decision E.61); these readers take only what it
//! takes, and the tests hold them equal to it.
//!
//! The forms are the strict ones:
//! - IPv4: four decimal parts of one to three digits joined by dots, each
//!   at most 255, with no leading zero (no octal, hexadecimal or shortened
//!   form);
//! - IPv6 (RFC 4291 section 2.2): eight groups of one to four hexadecimal
//!   digits joined by colons, one `::` standing for one or more zero
//!   groups, and an optional IPv4 address in the place of the last two
//!   groups; no zone and no brackets.
//!
//! The engine's URL parser reads its hosts with these too, so one strict
//! reading serves the rule and the URLs.

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Octets of an IPv4 address.
pub const IPV4_OCTETS: usize = 4;
/// The most decimal digits of one IPv4 octet (255).
pub const MAX_IPV4_OCTET_DIGITS: usize = 3;
/// 16-bit groups of an IPv6 address (RFC 4291 section 2.2).
pub const IPV6_GROUPS: usize = 8;
/// The most hexadecimal digits of one IPv6 group (RFC 4291 section 2.2).
pub const MAX_IPV6_GROUP_DIGITS: usize = 4;
/// The IPv6 groups an IPv4 address written in an IPv6 one fills (RFC 4291
/// section 2.2 item 3).
pub const IPV4_GROUPS: usize = 2;

const _: () = assert!(IPV4_GROUPS * size_of::<u16>() == IPV4_OCTETS);

/// The radix of an IPv4 part.
const DECIMAL: u8 = 10;
/// The bits one hexadecimal digit gives.
const HEX_DIGIT_BITS: u32 = 4;

/// `text` as an IPv4 or IPv6 address, as `IpAddr`'s `FromStr` reads it.
#[must_use]
pub fn parse_ip(text: &[u8]) -> Option<IpAddr> {
    parse_ipv4(text).map(IpAddr::V4).or_else(|| parse_ipv6(text).map(IpAddr::V6))
}

/// `text` as an IPv4 address in strict dotted decimal, as `Ipv4Addr`'s
/// `FromStr` reads it.
#[must_use]
pub fn parse_ipv4(text: &[u8]) -> Option<Ipv4Addr> {
    let mut octets = [0u8; IPV4_OCTETS];
    let mut count = 0usize;
    for part in text.split(|&byte| byte == b'.') {
        *octets.get_mut(count)? = octet(part)?;
        count = count.saturating_add(1);
    }
    (count == IPV4_OCTETS).then_some(Ipv4Addr::from(octets))
}

/// `text` as an IPv6 address (RFC 4291 section 2.2), as `Ipv6Addr`'s
/// `FromStr` reads it.
#[must_use]
pub fn parse_ipv6(text: &[u8]) -> Option<Ipv6Addr> {
    let mut groups = [0u16; IPV6_GROUPS];
    let Some((head, tail)) = split_at_double_colon(text) else {
        return (read_groups(text, &mut groups, true)? == IPV6_GROUPS).then_some(Ipv6Addr::from(groups));
    };
    // An IPv4 address stands only in the place of the last two groups, so
    // never before `::`.
    let head_count = read_groups(head, &mut groups, false)?;
    let mut tail_groups = [0u16; IPV6_GROUPS];
    let tail_count = read_groups(tail, &mut tail_groups, true)?;
    // `::` stands for at least one zero group.
    if head_count.checked_add(tail_count)? >= IPV6_GROUPS {
        return None;
    }
    let start = IPV6_GROUPS.checked_sub(tail_count)?;
    for (slot, group) in groups.iter_mut().skip(start).zip(tail_groups) {
        *slot = group;
    }
    Some(Ipv6Addr::from(groups))
}

/// A number of decimal digits alone, at least one, any of them leading
/// zeros, that fits a byte: what `u8`'s `FromStr` reads, less its sign.
#[must_use]
pub fn parse_decimal_u8(text: &[u8]) -> Option<u8> {
    if text.is_empty() {
        return None;
    }
    text.iter().try_fold(0u8, |value, &byte| {
        let digit = byte.checked_sub(b'0').filter(|&digit| digit < DECIMAL)?;
        value.checked_mul(DECIMAL)?.checked_add(digit)
    })
}

/// One part of an IPv4 address: one to three digits, no leading zero,
/// at most 255.
fn octet(part: &[u8]) -> Option<u8> {
    let leading_zero = part.len() > 1 && part.first() == Some(&b'0');
    if part.len() > MAX_IPV4_OCTET_DIGITS || leading_zero {
        return None;
    }
    parse_decimal_u8(part)
}

/// One IPv6 group: one to four hexadecimal digits, of either case.
fn group(part: &[u8]) -> Option<u16> {
    if part.is_empty() || part.len() > MAX_IPV6_GROUP_DIGITS {
        return None;
    }
    part.iter().try_fold(0u16, |value, &byte| Some(value.checked_shl(HEX_DIGIT_BITS)? | u16::from(hex_digit(byte)?)))
}

/// The value of one hexadecimal digit, of either case. Not
/// `char::to_digit`, which asserts its radix and so carries a panic path.
const fn hex_digit(byte: u8) -> Option<u8> {
    const LETTER_BASE: u8 = 10;
    match byte {
        b'0'..=b'9' => Some(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(byte.wrapping_sub(b'a').wrapping_add(LETTER_BASE)),
        b'A'..=b'F' => Some(byte.wrapping_sub(b'A').wrapping_add(LETTER_BASE)),
        _ => None,
    }
}

/// The text before and after the first `::`, if there is one.
fn split_at_double_colon(text: &[u8]) -> Option<(&[u8], &[u8])> {
    let at = text.iter().zip(text.iter().skip(1)).position(|pair| pair == (&b':', &b':'))?;
    Some((text.get(..at)?, text.get(at.checked_add(2)?..)?))
}

/// Reads colon-separated groups into `groups` and returns how many it
/// filled; `ipv4_tail` lets the last part be an IPv4 address, which fills
/// two groups. Empty text holds no group.
fn read_groups(text: &[u8], groups: &mut [u16; IPV6_GROUPS], ipv4_tail: bool) -> Option<usize> {
    if text.is_empty() {
        return Some(0);
    }
    let mut count = 0usize;
    let mut parts = text.split(|&byte| byte == b':').peekable();
    while let Some(part) = parts.next() {
        let last = parts.peek().is_none();
        if last && ipv4_tail && part.contains(&b'.') {
            let [a, b, c, d] = parse_ipv4(part)?.octets();
            for value in [u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])] {
                *groups.get_mut(count)? = value;
                count = count.saturating_add(1);
            }
        } else {
            *groups.get_mut(count)? = group(part)?;
            count = count.saturating_add(1);
        }
    }
    Some(count)
}

#[cfg(test)]
mod tests;
