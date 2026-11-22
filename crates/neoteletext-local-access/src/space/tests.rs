#![allow(clippy::unwrap_used, reason = "a test reports a failure by panicking, so it unwraps the addresses it writes")]

use super::*;
use AddressSpace::{Local, Loopback, Public};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn check(cases: &[(&str, AddressSpace)]) {
    for &(address, space) in cases {
        assert_eq!(space_of(ip(address)), space, "{address}");
    }
}

/// REQ-7479 items 1 to 3: every IPv4 block's first and last address and
/// the addresses on each side of it.
#[test]
fn each_ipv4_block_its_ends_and_neighbours() {
    check(&[
        ("0.0.0.0", Loopback),
        ("0.0.0.1", Local),
        ("0.255.255.255", Local),
        ("1.0.0.0", Public),
        ("9.255.255.255", Public),
        ("10.0.0.0", Local),
        ("10.255.255.255", Local),
        ("11.0.0.0", Public),
        ("100.63.255.255", Public),
        ("100.64.0.0", Local),
        ("100.127.255.255", Local),
        ("100.128.0.0", Public),
        ("126.255.255.255", Public),
        ("127.0.0.0", Loopback),
        ("127.0.0.1", Loopback),
        ("127.255.255.255", Loopback),
        ("128.0.0.0", Public),
        ("169.253.255.255", Public),
        ("169.254.0.0", Local),
        ("169.254.169.254", Local),
        ("169.254.255.255", Local),
        ("169.255.0.0", Public),
        ("172.15.255.255", Public),
        ("172.16.0.0", Local),
        ("172.31.255.255", Local),
        ("172.32.0.0", Public),
        ("191.255.255.255", Public),
        ("192.0.0.0", Local),
        ("192.0.0.255", Local),
        ("192.0.1.0", Public),
        ("192.167.255.255", Public),
        ("192.168.0.0", Local),
        ("192.168.255.255", Local),
        ("192.169.0.0", Public),
        ("198.17.255.255", Public),
        ("198.18.0.0", Local),
        ("198.19.255.255", Local),
        ("198.20.0.0", Public),
        ("223.255.255.255", Public),
        ("224.0.0.0", Local),
        ("239.255.255.255", Local),
        ("240.0.0.0", Local),
        ("255.255.255.255", Local),
        ("8.8.8.8", Public),
    ]);
}

/// REQ-7479 items 1 to 3: every IPv6 block's ends and neighbours.
#[test]
fn each_ipv6_block_its_ends_and_neighbours() {
    check(&[
        ("::", Loopback),
        ("::1", Loopback),
        ("::2", Local),
        ("::ffff:ffff", Local),
        ("::1:0:0", Public),
        ("fbff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Public),
        ("fc00::", Local),
        ("fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("fe00::", Public),
        ("fe7f:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Public),
        ("fe80::", Local),
        ("febf:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("fec0::", Local),
        ("feff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("ff00::", Local),
        ("ff02::1", Local),
        ("ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("2001:db7:ffff:ffff:ffff:ffff:ffff:ffff", Public),
        ("2001:db8::", Local),
        ("2001:db8:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("2001:db9::", Public),
        ("3ffe:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Public),
        ("3fff::", Local),
        ("3fff:fff:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("3fff:1000::", Public),
        ("2606:4700::1111", Public),
    ]);
}

/// REQ-7479 item 4: each embedded form with a loopback, a private and a
/// public IPv4 address inside; mapped keeps the IPv4 space, a translator
/// is local, never loopback.
#[test]
fn every_embedded_form_is_judged_by_the_address_inside() {
    check(&[
        ("::ffff:127.0.0.1", Loopback),
        ("::ffff:192.168.1.1", Local),
        ("::ffff:8.8.8.8", Public),
        ("64:ff9b::127.0.0.1", Local),
        ("64:ff9b::10.0.0.1", Local),
        ("64:ff9b::8.8.8.8", Public),
        // 6to4 of 127.0.0.1, 192.168.1.1 and 8.8.8.8.
        ("2002:7f00:1::1", Local),
        ("2002:c0a8:101::1", Local),
        ("2002:808:808::1", Public),
        // Teredo: server 8.8.8.8 (0808:0808), client 192.168.1.1 inverted
        // (3f57:fefe); and the reverse; and both public (client 8.8.8.8
        // inverted is f7f7:f7f7); and the client loopback.
        ("2001:0:808:808::3f57:fefe", Local),
        ("2001:0:c0a8:101::f7f7:f7f7", Local),
        ("2001:0:808:808::f7f7:f7f7", Public),
        ("2001:0:808:808::80ff:fffe", Local),
    ]);
}

/// REQ-7479 item 4: every NAT64 local-use reading (RFC 6052 section 2.2),
/// as the engine judged them (decision E.115).
#[test]
fn every_nat64_local_use_reading() {
    check(&[
        // /96: 10.0.0.1 last.
        ("64:ff9b:1::a00:1", Local),
        // /64: 10.0.0.8 in bytes 9 to 12, the u octet zero, while the /96
        // reading is the public 8.0.0.0.
        ("64:ff9b:1:0:a:0:800:0", Local),
        // The same with the u octet set: no /64 reading, so public.
        ("64:ff9b:1:0:10a:0:800:0", Public),
        // The /56 and /48 readings need byte 12 zero, which makes the /96
        // reading 0.0.0.0, itself not public.
        ("64:ff9b:1:a:1:200::", Local),
        // A public /96 reading whose suffix fills the shorter readings.
        ("64:ff9b:1:a00:101:0:808:808", Public),
        ("64:ff9b:1::808:808", Public),
    ]);
}

/// REQ-7473 item 10: a range wholly of loopback and local addresses, and
/// one that holds a public address, through each embedding too.
#[test]
fn a_block_is_non_public_only_when_every_address_in_it_is() {
    for (network, prefix, expected) in [
        ("192.168.1.0", 24, true),
        ("10.0.0.0", 8, true),
        ("0.0.0.0", 8, true),
        ("127.0.0.0", 8, true),
        ("224.0.0.0", 3, true),
        ("172.16.0.0", 11, false),
        ("0.0.0.0", 0, false),
        ("192.0.0.0", 2, false),
        ("8.8.8.0", 24, false),
        ("fd00::", 64, true),
        ("fc00::", 7, true),
        ("fe80::", 9, true),
        ("::", 96, true),
        ("::", 80, false),
        ("::", 0, false),
        ("2000::", 3, false),
        ("2002:c0a8::", 32, true),
        ("2002:c0a8::", 31, false),
        ("2002::", 16, false),
        ("64:ff9b::a00:0", 104, true),
        ("64:ff9b::", 96, false),
        ("2001:0:c0a8::", 48, true),
        ("2001:0:808:808::3f57:fe00", 120, true),
        ("2001:0:808:808::", 64, false),
        ("2001::", 32, false),
        ("64:ff9b:1::a00:0", 104, true),
        ("64:ff9b:1::", 48, false),
    ] {
        assert_eq!(block_non_public(ip(network), prefix), expected, "{network}/{prefix}");
    }
}

/// Finding F-46, decision E.115, kept from the engine's own rule: the
/// ranges the security review found open, and private IPv4 addresses
/// written inside IPv4-compatible, NAT64 and 6to4 addresses; a NAT64
/// local-use address with a "u" octet is read as /96 alone (RFC 6052
/// section 2.2).
#[test]
fn the_ranges_of_the_security_review_stay_local() {
    for address in [
        "192.0.0.1",
        "192.0.0.170",
        "198.18.0.1",
        "198.19.255.255",
        "::10.0.0.1",
        "::8.8.8.8",
        "fec0::1",
        "feff::1",
        "64:ff9b::7f00:1",
        "64:ff9b::c0a8:101",
        "64:ff9b:1::a00:1",
        "64:ff9b:1:a00:1::",
        "2002:c0a8:101::1",
        "2002:7f00:1::1",
    ] {
        assert!(space_of(ip(address)).is_local(), "{address}");
    }
    for address in [
        "192.0.1.1",
        "198.17.255.255",
        "198.20.0.1",
        "64:ff9b::808:808",
        "64:ff9b:1::808:808",
        "2002:808:808::1",
        "fe00::1",
        "2001:db9::1",
        "64:ff9b:1:a00:101::808:808",
    ] {
        assert_eq!(space_of(ip(address)), Public, "{address}");
    }
}
