//! The checker's own tests, over the requirements' tables (REQ-7492's
//! verification).

use super::*;
use OracleSpace::{Local, Loopback, Public};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn check_spaces(table: &[(&str, OracleSpace)]) {
    for &(text, expected) in table {
        assert_eq!(oracle_space(ip(text)), expected, "{text}");
    }
}

/// REQ-7479 items 1 to 3, IPv4: each block's first and last address and the
/// address on each side of it.
#[test]
fn ipv4_blocks() {
    check_spaces(&[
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
        ("127.255.255.255", Loopback),
        ("128.0.0.0", Public),
        ("169.253.255.255", Public),
        ("169.254.0.0", Local),
        ("169.254.255.255", Local),
        ("169.255.0.0", Public),
        ("172.15.255.255", Public),
        ("172.16.0.0", Local),
        ("172.31.255.255", Local),
        ("172.32.0.0", Public),
        ("172.32.0.1", Public),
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

/// REQ-7479 items 1 to 3, IPv6.
#[test]
fn ipv6_blocks() {
    check_spaces(&[
        ("::", Loopback),
        ("::1", Loopback),
        ("::2", Local),
        ("::ffff:ffff", Local),
        ("::0.0.0.8", Local),
        ("::8.8.8.8", Local),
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
        ("ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("2001:db7:ffff:ffff:ffff:ffff:ffff:ffff", Public),
        ("2001:db8::", Local),
        ("2001:db8:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("2001:db9::", Public),
        ("3ffe:ffff:ffff:ffff:ffff:ffff:ffff:ffff", Public),
        ("3fff::", Local),
        ("3fff:fff:ffff:ffff:ffff:ffff:ffff:ffff", Local),
        ("3fff:1000::", Public),
        ("2001:4860::1", Public),
    ]);
}

/// REQ-7479 item 4: every embedded form with a loopback, a private and a
/// public IPv4 address inside.
#[test]
fn embedded_ipv4() {
    check_spaces(&[
        // IPv4-mapped: the IPv4 address's own space.
        ("::ffff:127.0.0.1", Loopback),
        ("::ffff:0.0.0.0", Loopback),
        ("::ffff:192.168.1.1", Local),
        ("::ffff:8.8.8.8", Public),
        ("::fffe:ffff:ffff", Public),
        ("::1:0:0:0", Public),
        // NAT64 well-known: local, never loopback.
        ("64:ff9b::127.0.0.1", Local),
        ("64:ff9b::10.0.0.1", Local),
        ("64:ff9b::8.8.8.8", Public),
        ("64:ff9b::1:808:808", Public),
        // 6to4: bits 16 to 47.
        ("2002:7f00:1::", Local),
        ("2002:c0a8:101::1", Local),
        ("2002:808:808::", Public),
        ("2002:808:808:ffff:ffff:ffff:ffff:ffff", Public),
        // Teredo: server at bits 32 to 63, client inverted at 96 to 127.
        // Server private, client public (8.8.8.8 inverted is f7f7:f7f7).
        ("2001:0:c0a8:101::f7f7:f7f7", Local),
        // Server public, client private (192.168.1.1 inverted is 3f57:fefe).
        ("2001:0:808:808::3f57:fefe", Local),
        // Server public, client loopback (127.0.0.1 inverted is 80ff:fffe).
        ("2001:0:808:808::80ff:fffe", Local),
        // Both public.
        ("2001:0:808:808::f7f7:f7f7", Public),
        // Client bits not inverted would be 8.8.8.8 public; inverted they
        // are f7f7:f7f7, which is in 240.0.0.0/4 and local.
        ("2001:0:808:808::808:808", Local),
    ]);
}

/// REQ-7479 item 4: NAT64 local-use read at each of RFC 6052's positions.
#[test]
fn nat64_local_use_readings() {
    // Every reading public: bytes 6 to 15 all 8.
    let public = "64:ff9b:1:808:808:808:808:808";
    assert_eq!(oracle_space(ip(public)), Public);
    // The shorter readings count only with the u octet (byte 8) and the
    // suffix after their IPv4 address zero. /64: bytes 9 to 12 give
    // 127.0.0.1 (local, not loopback) while /96 reads 1.0.0.0.
    assert_eq!(oracle_space(ip("64:ff9b:1:0:7f:0:100:0")), Local);
    // The same with the u octet set: no /64 reading, /96 public.
    assert_eq!(oracle_space(ip("64:ff9b:1:0:17f:0:100:0")), Public);
    // The same with a suffix byte set: no /64 reading.
    assert_eq!(oracle_space(ip("64:ff9b:1:0:7f:0:101:0")), Public);
    // /48 and /56 need byte 12 zero too, so /96 reads 0.0.0.0, itself not
    // public: such an address is local by either.
    assert_eq!(oracle_space(ip("64:ff9b:1:a08:8:100::")), Local);
    // /96: bytes 12 to 15 give 192.168.0.1.
    assert_eq!(oracle_space(ip("64:ff9b:1:808:808:808:c0a8:1")), Local);
    // The u octet is stepped over: a private address there alone is public.
    assert_eq!(oracle_space(ip("64:ff9b:1:808:a08:808:808:808")), Public);
    // Outside the /48.
    assert_eq!(oracle_space(ip("64:ff9b:2:a00:ff00:108:808:808")), Public);
}

/// REQ-7478: the requirement's own table.
#[test]
fn names() {
    for host in [
        "localhost",
        "LOCALHOST.",
        "router",
        "printer.local",
        "x.home.arpa",
        "home.arpa",
        "HOME.ARPA.",
        "nas.lan",
        "db.internal",
        "a.localhost",
        "pc.corp",
        "w.intranet",
        "s.private",
        "h.localdomain",
        "Printer.LOCAL",
    ] {
        assert_eq!(oracle_judge_host(host, false), OracleHost::Local, "{host}");
        assert_eq!(oracle_judge_host(host, true), OracleHost::Resolve, "{host}");
    }
    for host in ["127.1", "0x7f.0.0.1", "2130706433", "a.1", "0177.0.0.1", "01.2.3.4", "x.1a"] {
        assert_eq!(oracle_judge_host(host, false), OracleHost::Numeric, "{host}");
        assert_eq!(oracle_judge_host(host, true), OracleHost::Numeric, "{host}");
    }
    for host in ["example.com", "local.example.com", "home.arpa.example", "xlocal", "example.com."] {
        let expected = if host.contains('.') { OracleHost::Resolve } else { OracleHost::Local };
        assert_eq!(oracle_judge_host(host, false), expected, "{host}");
    }
    for host in ["", ".", "..", "a..b", ".a", "a_b.com", "fe80::1%eth0", "[::1", "a b", "é.com", "[1.2.3.4]"] {
        assert_eq!(oracle_judge_host(host, false), OracleHost::NotAName, "{host}");
    }
    assert_eq!(oracle_judge_host("127.0.0.1", false), OracleHost::Address(ip("127.0.0.1")));
    assert_eq!(oracle_judge_host("127.0.0.1.", false), OracleHost::Address(ip("127.0.0.1")));
    assert_eq!(oracle_judge_host("::1", false), OracleHost::Address(ip("::1")));
    assert_eq!(oracle_judge_host("[::1]", false), OracleHost::Address(ip("::1")));
    assert_eq!(oracle_judge_host("[::ffff:1.2.3.4]", false), OracleHost::Address(ip("::ffff:1.2.3.4")));
}

/// REQ-7478 item 2: the lengths.
#[test]
fn name_lengths() {
    let label63 = "a".repeat(63);
    let label64 = "a".repeat(64);
    assert_eq!(oracle_judge_host(&format!("{label63}.com"), false), OracleHost::Resolve);
    assert_eq!(oracle_judge_host(&format!("{label64}.com"), false), OracleHost::NotAName);
    // 63 + 1 + 63 + 1 + 63 + 1 + 61 = 253.
    let name253 = format!("{label63}.{label63}.{label63}.{}", "a".repeat(61));
    assert_eq!(name253.len(), 253);
    assert_eq!(oracle_judge_host(&name253, false), OracleHost::Resolve);
    assert_eq!(oracle_judge_host(&format!("{name253}."), false), OracleHost::Resolve);
    assert_eq!(oracle_judge_host(&format!("{name253}a"), false), OracleHost::NotAName);
}

fn refusal(text: &str) -> OracleRefusal {
    oracle_item(text).unwrap_err()
}

/// REQ-7473: one case per refusal.
#[test]
fn refusals() {
    use OracleRefusal::*;
    assert_eq!(refusal(""), Empty);
    assert_eq!(refusal(&"1".repeat(50)), TooLong);
    assert_eq!(oracle_item("0:0:0:0:0:ffff:255.255.255.255/128"), Err(MappedRange));
    for text in ["router", "nas.lan", "example.com", "ALL", "Localhost", "192.168.1.10:8080", "[fd00::5]", "0x7f.1"] {
        assert_eq!(refusal(text), NotAnItem, "{text}");
    }
    for text in ["2130706433", "127.1", "fe80::1%eth0", " 10.0.0.1", "10.0.0.01"] {
        assert_eq!(refusal(text), NotAnItem, "{text}");
    }
    assert_eq!(refusal("[fd00::5]/64"), RangeAddress);
    assert_eq!(refusal("nas.lan/24"), RangeAddress);
    assert_eq!(refusal("::ffff:192.168.1.10"), MappedAddress);
    assert_eq!(refusal("::ffff:127.0.0.1"), MappedAddress);
    assert_eq!(refusal("::ffff:192.168.1.0/120"), MappedRange);
    assert_eq!(refusal("8.8.8.8"), PublicAddress);
    assert_eq!(refusal("2001:4860::1"), PublicAddress);
    for text in ["10.0.0.0/", "10.0.0.0/+8", "10.0.0.0/ 8", "10.0.0.0/33", "10.0.0.0/8/8", "10.0.0.0/99999999999"] {
        assert_eq!(refusal(text), PrefixLength { width: 32 }, "{text}");
    }
    assert_eq!(refusal("fd00::/129"), PrefixLength { width: 128 });
    assert_eq!(refusal("192.168.1.5/24"), NotNetworkAddress { network: ip("192.168.1.0"), prefix: 24 });
    assert_eq!(refusal("fd00::5/64"), NotNetworkAddress { network: ip("fd00::"), prefix: 64 });
    for text in ["0.0.0.0/0", "192.0.0.0/2", "::/0", "172.0.0.0/11", "::/95", "64:ff9b::/96", "2002::/16", "2001::/32"]
    {
        assert_eq!(refusal(text), PublicRange, "{text}");
    }
    let many: Vec<String> = (0..65).map(|n| format!("10.0.0.{n}")).collect();
    let joined = many.join(",");
    assert_eq!(oracle_parse([joined.as_str()]), Err(OracleListError { item: "10.0.0.64", refusal: TooMany }));
    assert_eq!(oracle_parse(core::iter::empty()), Err(OracleListError { item: "", refusal: Empty }));
    assert_eq!(oracle_parse(["a,,b"]).unwrap_err().item, "a");
    assert_eq!(oracle_parse(["10.0.0.1,"]), Err(OracleListError { item: "", refusal: Empty }));
}

/// REQ-7473 item 10 and REQ-7479: ranges wholly of loopback and local
/// addresses, including ones that span blocks and embedded forms.
#[test]
fn accepted_ranges() {
    for (text, network, prefix) in [
        ("10.0.0.0/8", "10.0.0.0", 8),
        ("192.168.1.0/24", "192.168.1.0", 24),
        ("0.0.0.0/8", "0.0.0.0", 8),
        ("224.0.0.0/3", "224.0.0.0", 3),
        ("127.0.0.1/32", "127.0.0.1", 32),
        ("fd00::/64", "fd00::", 64),
        ("::/96", "::", 96),
        ("fe80::/9", "fe80::", 9),
        ("ff00::/8", "ff00::", 8),
        ("2002:a00::/24", "2002:a00::", 24),
        ("2002:c0a8:101::/48", "2002:c0a8:101::", 48),
        ("64:ff9b::a00:0/104", "64:ff9b::a00:0", 104),
        ("2001:0:a00::/40", "2001:0:a00::", 40),
        ("64:ff9b:1:808:808:808:c0a8:0/112", "64:ff9b:1:808:808:808:c0a8:0", 112),
    ] {
        assert_eq!(oracle_item(text), Ok(OracleItem::Range(ip(network), prefix)), "{text}");
    }
    // A local-use /56 whose /48 reading is 10.0.x: that reading holds only
    // where the u octet and the suffix are zero, so the range holds public
    // addresses (64:ff9b:1:a00:1:0:808:808 reads 8.8.8.8 at /96).
    for text in ["2002:808:808::/47", "fe00::/7", "2001:0:808:808::/64", "64:ff9b:1::/48", "64:ff9b:1:a00::/56"] {
        assert_eq!(refusal(text), OracleRefusal::PublicRange, "{text}");
    }
    // Teredo whose client is fixed private, server free above /96.
    let teredo_client_private = "2001:0:808:808:0:0:3f57:fe00/120";
    assert!(matches!(oracle_item(teredo_client_private), Ok(OracleItem::Range(_, 120))));
}

/// REQ-7472: matching.
#[test]
fn matching() {
    let list = oracle_parse(["localhost"]).unwrap();
    for text in ["127.0.0.1", "127.255.255.254", "::1", "0.0.0.0", "::", "::ffff:127.0.0.1"] {
        assert!(oracle_allows(&list, ip(text)), "{text}");
    }
    for text in ["192.168.1.1", "64:ff9b::7f00:1", "2002:7f00:1::", "::2"] {
        assert!(!oracle_allows(&list, ip(text)), "{text}");
    }
    let list = oracle_parse(["localhost", "192.168.1.0/24,fd00::5"]).unwrap();
    assert_eq!(
        list.items,
        [OracleItem::Localhost, OracleItem::Range(ip("192.168.1.0"), 24), OracleItem::Address(ip("fd00::5"))]
    );
    for text in ["192.168.1.0", "192.168.1.255", "::ffff:192.168.1.7", "fd00::5", "fd00:0::5"] {
        assert!(oracle_allows(&list, ip(text)), "{text}");
    }
    for text in ["192.168.0.255", "192.168.2.0", "fd00::6", "::c0a8:101"] {
        assert!(!oracle_allows(&list, ip(text)), "{text}");
    }
    let list = oracle_parse(["10.0.0.1,localhost,all,10.0.0.1"]).unwrap();
    assert_eq!(list.items, [OracleItem::All]);
    assert!(oracle_allows(&list, ip("64:ff9b::7f00:1")));
    assert!(!oracle_allows(&list, ip("8.8.8.8")));
    let list = oracle_parse(["10.0.0.1,10.0.0.1", "10.0.0.1"]).unwrap();
    assert_eq!(list.items, [OracleItem::Address(ip("10.0.0.1"))]);
    let list = oracle_parse(["64:ff9b::7f00:1"]).unwrap();
    assert!(oracle_allows(&list, ip("64:ff9b::7f00:1")));
    assert!(!oracle_allows(&list, ip("127.0.0.1")));
    let sixty_four: Vec<String> = (0..64).map(|n| format!("10.0.0.{n}")).collect();
    let joined = sixty_four.join(",");
    assert_eq!(oracle_parse([joined.as_str(), "10.0.0.0"]).unwrap().items.len(), 64);
}

/// REQ-7475: every combination of target space, flag and asker.
#[test]
fn decision_table() {
    use OracleAccess::{Allowed, NeedsLocalNetwork, NeedsThisDevice, NoFlag, NotListed, Refused};
    let listing = oracle_parse(["all"]).unwrap();
    let other = oracle_parse(["10.9.9.9"]).unwrap();
    let askers = [
        None,
        Some(OracleAsker { space: Loopback, secure: false }),
        Some(OracleAsker { space: Local, secure: false }),
        Some(OracleAsker { space: Public, secure: true }),
        Some(OracleAsker { space: Public, secure: false }),
    ];
    for (target, loopback) in
        [("127.0.0.1", true), ("::ffff:127.0.0.1", true), ("10.0.0.1", false), ("2002:a00:1::", false)]
    {
        let target = ip(target);
        for asker in askers {
            assert_eq!(oracle_decide(None, asker, target), NoFlag);
            assert_eq!(oracle_decide(Some(&other), asker, target), NotListed);
            let expected = match asker {
                None => Allowed,
                Some(asker) if asker.space != Public => Allowed,
                Some(OracleAsker { secure: false, .. }) => Refused,
                Some(_) if loopback => NeedsThisDevice,
                Some(_) => NeedsLocalNetwork,
            };
            assert_eq!(oracle_decide(Some(&listing), asker, target), expected, "{target} {asker:?}");
        }
    }
    for asker in askers {
        for list in [None, Some(&listing), Some(&other)] {
            assert_eq!(oracle_decide(list, asker, ip("8.8.8.8")), OracleAccess::Public);
            assert_eq!(oracle_decide(list, asker, ip("::ffff:8.8.8.8")), OracleAccess::Public);
        }
    }
}
