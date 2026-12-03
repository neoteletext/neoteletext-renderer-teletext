#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, and counts and indexes what it builds"
)]

use super::*;
use std::string::String;
use std::vec::Vec;

/// Holds every reader equal to the standard library's on `text`.
fn same_as_std(text: &str) {
    let bytes = text.as_bytes();
    assert_eq!(parse_ipv4(bytes), text.parse::<Ipv4Addr>().ok(), "IPv4 {text:?}");
    assert_eq!(parse_ipv6(bytes), text.parse::<Ipv6Addr>().ok(), "IPv6 {text:?}");
    assert_eq!(parse_ip(bytes), text.parse::<IpAddr>().ok(), "IP {text:?}");
}

/// Addresses the crate's other tests use, and the edges of the forms the
/// standard library takes.
const ACCEPTED: [&str; 33] = [
    "127.0.0.1",
    "8.8.8.8",
    "1.2.3.4",
    "0.0.0.0",
    "255.255.255.255",
    "10.0.0.1",
    "192.168.1.10",
    "93.184.215.14",
    "127.255.255.254",
    "::1",
    "::",
    "fd00::5",
    "fd00::",
    "fd00::ffff:ffff:ffff:ffff",
    "fcff:ffff:ffff:ffff:ffff:ffff:ffff:ffff",
    "fd00:0:0:1::",
    "2001:4860::1",
    "64:ff9b::7f00:1",
    "64:ff9b::a00:1",
    "2002:7f00:1::1",
    "::ffff:127.0.0.1",
    "::ffff:192.168.1.10",
    "::ffff:93.184.215.14",
    "::1.2.3.4",
    "1:2:3:4:5:6:7:8",
    "1:2:3:4:5:6:1.2.3.4",
    "1:2:3:4:5::1.2.3.4",
    "1:2:3:4:5:6:7::",
    "::2:3:4:5:6:7:8",
    "1::8",
    "0000:0000:0000:0000:0000:0000:0000:0001",
    "FD00::ABCD",
    "fE80::0aBc",
];

/// Texts the crate's other tests use that are no address, and the edges
/// of the strict forms: leading zeros, 256, missing and extra groups,
/// misplaced `::`, an embedded IPv4 address out of place, a zone,
/// brackets and the empty string.
const REFUSED: [&str; 62] = [
    "",
    ".",
    ":",
    ":::",
    "127.1",
    "127.0.1",
    "1.2.3.4.5",
    "1.2.3.4.",
    ".1.2.3.4",
    "1..2.3",
    "256.0.0.1",
    "1.2.3.256",
    "1.2.3.999",
    "1.2.3.1000",
    "01.2.3.4",
    "1.2.3.04",
    "00.0.0.0",
    "0177.0.0.1",
    "0x7f.0.0.1",
    "0x7f.1",
    "2130706433",
    "+1.2.3.4",
    "1.2.3.+4",
    " 10.0.0.1",
    "10.0.0.1 ",
    "1:2:3:4:5:6:7",
    "1:2:3:4:5:6:7:8:9",
    "1:2:3:4:5:6:7:8::",
    "::1:2:3:4:5:6:7:8",
    "1:2:3:4::5:6:7:8",
    "1::2::3",
    "::1::",
    "1:::2",
    ":1:2:3:4:5:6:7",
    "1:2:3:4:5:6:7:",
    "12345::",
    "g::",
    "1:2:3:4:5:6:7:1.2.3.4",
    "1:2:3:4:5:6::1.2.3.4",
    "1.2.3.4::",
    "1.2.3.4::1",
    "1:2:1.2.3.4",
    "::1.2.3.4:5",
    "::1.2.3",
    "::01.2.3.4",
    "::256.2.3.4",
    "::ffff:1.2.3.4.5",
    "[::1]",
    "[::1",
    "::1]",
    "[127.0.0.1]",
    "fe80::1%eth0",
    "fe80::1%1",
    "fe80::1%",
    "::ffff:192.168.1.10/120",
    "192.168.1.10:8080",
    "[fd00::5]:80",
    "router",
    "localhost",
    "a.1",
    "\u{663}.0.0.1",
    "::\u{663}",
];

/// Every address text in [`ACCEPTED`] and [`REFUSED`], each read as the
/// standard library reads it (REQ-GEN-019: the readers replace the
/// standard library's, which carry a panic path, and must take exactly
/// what it takes).
#[test]
fn the_readers_take_what_the_standard_library_takes() {
    for text in ACCEPTED {
        assert!(text.parse::<IpAddr>().is_ok(), "{text:?} is an address to the standard library");
        same_as_std(text);
    }
    for text in REFUSED {
        assert!(text.parse::<IpAddr>().is_err(), "{text:?} is no address to the standard library");
        same_as_std(text);
    }
}

/// Every IPv4 part of up to four characters from digits, a sign and a
/// space, in the first and the last place: leading zeros, 256 and above,
/// and too many digits, each as the standard library reads it.
#[test]
fn every_short_ipv4_part_as_the_standard_library_reads_it() {
    let alphabet = b"0123456789+ ";
    let mut parts = std::vec![String::new()];
    let mut previous = std::vec![String::new()];
    for _ in 0..4 {
        let mut next = Vec::new();
        for stem in &previous {
            for &byte in alphabet {
                let mut part = stem.clone();
                part.push(char::from(byte));
                next.push(part);
            }
        }
        parts.extend(next.iter().cloned());
        previous = next;
    }
    for part in &parts {
        same_as_std(&std::format!("{part}.1.2.3"));
        same_as_std(&std::format!("1.2.3.{part}"));
        same_as_std(&std::format!("::ffff:1.2.3.{part}"));
        let expected = if part.starts_with('+') { None } else { part.parse::<u8>().ok() };
        assert_eq!(parse_decimal_u8(part.as_bytes()), expected, "{part:?}: u8's reading less its sign");
    }
}

/// Every text of up to seven characters over an alphabet that makes the
/// IPv6 forms and their mistakes (groups, `::`, an IPv4 tail, a zone,
/// brackets, a digit that is no hexadecimal), each as the standard library
/// reads it.
#[test]
fn every_short_text_as_the_standard_library_reads_it() {
    let alphabet = b"01f:.%[";
    let mut previous = std::vec![String::new()];
    same_as_std("");
    for _ in 0..7 {
        let mut next = Vec::new();
        for stem in &previous {
            for &byte in alphabet {
                let mut text = stem.clone();
                text.push(char::from(byte));
                same_as_std(&text);
                next.push(text);
            }
        }
        previous = next;
    }
}

/// Random addresses in every spelling the standard library writes, and
/// random mutations of them, each read as the standard library reads it.
#[test]
fn random_addresses_and_their_mutations_as_the_standard_library_reads_them() {
    // xorshift64: reproducible, no dependency.
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let noise = b"0123456789abcdefABCDEFg:.%[]/ ";
    for _ in 0..50_000 {
        let v6 = Ipv6Addr::from(u128::from(next()) << 64 | u128::from(next()));
        // Zero groups often, so that `::` and the mapped form are written.
        let sparse = Ipv6Addr::from(u128::from(next()) & u128::from(next()) & u128::from(next()));
        let mapped = Ipv4Addr::from(u32::try_from(next() >> 32).unwrap()).to_ipv6_mapped();
        let v4 = Ipv4Addr::from(u32::try_from(next() >> 32).unwrap());
        for text in [
            std::format!("{v6}"),
            std::format!("{sparse}"),
            std::format!("{mapped}"),
            std::format!("{v4}"),
            std::format!("::{v4}"),
        ] {
            same_as_std(&text);
            let mut bytes = text.into_bytes();
            let position = usize::try_from(next()).unwrap() % (bytes.len() + 1);
            let replacement = noise[usize::try_from(next()).unwrap() % noise.len()];
            match next() % 3 {
                0 => bytes.insert(position, replacement),
                1 if position < bytes.len() => bytes[position] = replacement,
                _ if position < bytes.len() => {
                    bytes.remove(position);
                }
                _ => bytes.push(replacement),
            }
            same_as_std(core::str::from_utf8(&bytes).unwrap());
        }
    }
}
