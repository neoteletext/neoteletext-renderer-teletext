//! The list's reading and matching (REQ-7472, REQ-7473) and the decision
//! (REQ-7475).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, so it unwraps and indexes what it builds"
)]

use core::net::IpAddr;
use std::string::String;
#[cfg(feature = "messages")]
use std::string::ToString;
use std::vec::Vec;

use crate::list::{MAX_ITEM_TEXT, MAX_ITEMS};
use crate::{Access, AddressSpace, AllowList, Asker, Item, Refusal, decide};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn list(values: &[&str]) -> AllowList {
    AllowList::parse(values.iter().copied()).unwrap()
}

fn refusal(value: &str) -> Refusal {
    AllowList::parse([value]).unwrap_err().refusal
}

/// REQ-7472: each form allows exactly what it names: a range its first
/// and last addresses and nothing just outside either end.
#[test]
fn each_form_allows_exactly_what_it_names() {
    let localhost = list(&["localhost"]);
    for address in ["127.0.0.1", "127.255.255.254", "::1", "0.0.0.0", "::", "::ffff:127.0.0.1"] {
        assert!(localhost.allows(ip(address)), "{address}");
    }
    for address in ["192.168.1.1", "64:ff9b::7f00:1", "2002:7f00:1::1"] {
        assert!(!localhost.allows(ip(address)), "{address}");
    }
    let one = list(&["192.168.1.10"]);
    assert!(one.allows(ip("192.168.1.10")) && one.allows(ip("::ffff:192.168.1.10")));
    assert!(!one.allows(ip("192.168.1.11")) && !one.allows(ip("127.0.0.1")));
    let range = list(&["192.168.1.0/24"]);
    assert!(range.allows(ip("192.168.1.0")) && range.allows(ip("192.168.1.255")));
    assert!(!range.allows(ip("192.168.0.255")) && !range.allows(ip("192.168.2.0")));
    let v6 = list(&["fd00::/64"]);
    assert!(v6.allows(ip("fd00::")) && v6.allows(ip("fd00::ffff:ffff:ffff:ffff")));
    assert!(!v6.allows(ip("fcff:ffff:ffff:ffff:ffff:ffff:ffff:ffff")) && !v6.allows(ip("fd00:0:0:1::")));
    let all = list(&["all"]);
    assert!(all.allows(ip("10.1.2.3")) && all.allows(ip("::1")) && all.allows(ip("64:ff9b::a00:1")));
    assert!(!all.allows(ip("8.8.8.8")), "public addresses are not the list's");
}

/// REQ-7472: uses add up, a repeated item counts once, `all` with others
/// is `all`, 64 items are read and the 65th refused.
#[test]
fn uses_add_up_and_the_list_is_bounded() {
    let both = list(&["localhost", "192.168.1.0/24"]);
    assert_eq!(both.items(), [Item::Localhost, Item::Range(ip("192.168.1.0"), 24)]);
    assert_eq!(list(&["10.0.0.1,10.0.0.1", "10.0.0.1"]).items(), [Item::Address(ip("10.0.0.1"))]);
    assert_eq!(list(&["10.0.0.1,all", "localhost"]).items(), [Item::All]);
    let many: Vec<String> = (0..MAX_ITEMS).map(|n| std::format!("10.0.0.{n}")).collect();
    let joined = many.join(",");
    assert_eq!(list(&[joined.as_str()]).items().len(), MAX_ITEMS);
    let over = joined.clone() + ",10.0.1.0";
    let error = AllowList::parse([over.as_str()]).unwrap_err();
    assert_eq!((error.item, error.refusal), ("10.0.1.0", Refusal::TooMany));
    let summary = list(&["localhost,10.0.0.1,fd00::5,10.0.0.0/8"]).summary();
    assert_eq!((summary.all, summary.localhost, summary.addresses, summary.ranges), (false, true, 2, 1));
}

/// REQ-7473: one case for each refusal.
#[test]
fn every_refusal() {
    assert_eq!(AllowList::parse(core::iter::empty()).unwrap_err().refusal, Refusal::Empty);
    for value in ["", "10.0.0.1,,10.0.0.2", "10.0.0.1,"] {
        assert_eq!(AllowList::parse([value]).unwrap_err().refusal, Refusal::Empty, "{value:?}");
    }
    assert_eq!(refusal(&"1".repeat(MAX_ITEM_TEXT + 1)), Refusal::TooLong);
    for value in [
        "router",
        "nas.lan",
        "example.com",
        "LOCALHOST",
        "192.168.1.10:8080",
        "[fd00::5]:80",
        "[fd00::5]",
        "0x7f.1",
        "2130706433",
        "127.1",
        "fe80::1%eth0",
        " 10.0.0.1",
    ] {
        assert_eq!(refusal(value), Refusal::NotAnItem, "{value}");
    }
    assert_eq!(refusal("::ffff:192.168.1.10"), Refusal::MappedAddress);
    assert_eq!(refusal("::ffff:192.168.1.0/120"), Refusal::MappedRange);
    for value in ["8.8.8.8", "2001:4860::1"] {
        assert_eq!(refusal(value), Refusal::PublicAddress, "{value}");
    }
    assert_eq!(refusal("router/24"), Refusal::RangeAddress);
    for (value, width) in [
        ("10.0.0.0/", 32),
        ("10.0.0.0/+8", 32),
        ("10.0.0.0/ 8", 32),
        ("10.0.0.0/33", 32),
        ("fd00::/129", 128),
        ("10.0.0.0/999", 32),
    ] {
        assert_eq!(refusal(value), Refusal::PrefixLength { width }, "{value}");
    }
    assert_eq!(refusal("192.168.1.5/24"), Refusal::NotNetworkAddress { network: ip("192.168.1.0"), prefix: 24 });
    for value in ["0.0.0.0/0", "192.0.0.0/2", "::/0", "172.0.0.0/11"] {
        assert_eq!(refusal(value), Refusal::PublicRange, "{value}");
    }
}

/// REQ-7473: the exact messages, the corrected network named.
#[cfg(feature = "messages")]
#[test]
fn the_messages_name_the_item_and_the_forms() {
    use crate::list::FORMS;
    let message = |value: &str| AllowList::parse([value]).unwrap_err().to_string();
    assert_eq!(
        message("192.168.1.5/24"),
        std::format!(
            "--allow-local-ips: `192.168.1.5/24` does not start at its network's address: write 192.168.1.0/24; {FORMS}"
        )
    );
    assert_eq!(message("router"), std::format!("--allow-local-ips: `router` is not an item; {FORMS}"));
    assert_eq!(message(""), std::format!("--allow-local-ips: an empty item; {FORMS}"));
    assert_eq!(
        message("8.8.8.8"),
        std::format!(
            "--allow-local-ips: `8.8.8.8` is a public address: the flag allows only loopback and local addresses; {FORMS}"
        )
    );
    let long = "1".repeat(MAX_ITEM_TEXT + 5);
    assert_eq!(
        message(&long),
        std::format!("--allow-local-ips: `{}…` is too long to be an item; {FORMS}", "1".repeat(MAX_ITEM_TEXT))
    );
    assert_eq!(list(&["localhost,10.0.0.1,fd00::/64"]).to_string(), "--allow-local-ips=localhost,10.0.0.1,fd00::/64");
}

/// REQ-7475: every combination of target space, flag absent, listing the
/// target or not, and asker none, loopback, local, public https, public
/// http and file page (public, secure).
#[test]
fn the_decision_in_its_order() {
    use Access::{Allowed, NeedsLocalNetwork, NeedsThisDevice, NoFlag, NotListed, Public, Refused};
    let (loopback, local, public) = (ip("127.0.0.1"), ip("192.168.1.10"), ip("8.8.8.8"));
    let listing = list(&["127.0.0.1,192.168.1.10"]);
    let other = list(&["10.0.0.0/8"]);
    let asker = |space, secure| Some(Asker { space, secure });
    let askers = [
        ("none", None),
        ("loopback page", asker(AddressSpace::Loopback, true)),
        ("local page", asker(AddressSpace::Local, false)),
        ("public https page", asker(AddressSpace::Public, true)),
        ("public http page", asker(AddressSpace::Public, false)),
        ("file page", asker(AddressSpace::Public, true)),
    ];
    for (name, who) in askers {
        assert_eq!(decide(None, who, public), Public, "{name}");
        assert_eq!(decide(Some(&listing), who, public), Public, "{name}");
        for target in [loopback, local] {
            assert_eq!(decide(None, who, target), NoFlag, "{name} {target}");
            assert_eq!(decide(Some(&other), who, target), NotListed, "{name} {target}");
        }
        let listed = |target| decide(Some(&listing), who, target);
        let expected = match who {
            Some(Asker { space: AddressSpace::Public, secure: true }) => (NeedsThisDevice, NeedsLocalNetwork),
            Some(Asker { space: AddressSpace::Public, secure: false }) => (Refused, Refused),
            None | Some(_) => (Allowed, Allowed),
        };
        assert_eq!((listed(loopback), listed(local)), expected, "{name}");
    }
    assert!(Public.is_reached() && Allowed.is_reached() && !NoFlag.is_reached());
    assert!(!Public.is_local_request() && NoFlag.is_local_request());
    // A translator to this computer is local, so `localhost` does not let
    // it through.
    assert_eq!(decide(Some(&list(&["localhost"])), None, ip("64:ff9b::7f00:1")), NotListed);
    assert_eq!(decide(Some(&list(&["localhost"])), None, ip("::ffff:127.0.0.1")), Allowed);
}
