#![allow(clippy::unwrap_used, reason = "a test reports a failure by panicking, so it unwraps what it builds")]

use super::*;
use std::borrow::ToOwned;

/// REQ-7478: without the flag every local, numeric and malformed host is
/// refused before any lookup; ordinary names are resolved; written-out
/// addresses are addresses.
#[test]
fn local_and_numeric_names_are_refused_before_any_lookup() {
    use NameRefusal::{Local, NotAName, Numeric};
    for (host, refusal) in [
        ("localhost", Local),
        ("LOCALHOST.", Local),
        ("router", Local),
        ("printer.local", Local),
        ("x.home.arpa", Local),
        ("home.arpa", Local),
        ("nas.lan", Local),
        ("db.internal", Local),
        ("a.localhost", Local),
        ("pc.corp", Local),
        ("w.intranet", Local),
        ("s.private", Local),
        ("h.localdomain", Local),
        ("ROUTER.", Local),
        ("X.Home.Arpa.", Local),
        ("files.corp", Local),
        ("wiki.intranet", Local),
        ("box.private", Local),
        ("app.localhost", Local),
        ("Printer.LOCAL.", Local),
        ("127.1", Numeric),
        ("0x7f.0.0.1", Numeric),
        ("0177.0.0.1", Numeric),
        ("2130706433", Numeric),
        ("a.1", Numeric),
        ("", NotAName),
        (".", NotAName),
        ("a..b", NotAName),
        ("under_score.example", NotAName),
        ("space .example", NotAName),
        ("fe80::1%eth0", NotAName),
        ("[::1", NotAName),
    ] {
        assert_eq!(judge_host(host, None), HostCheck::Refused(refusal), "{host:?}");
    }
    let long_label = "a".repeat(MAX_LABEL_BYTES + 1) + ".example";
    assert_eq!(judge_host(&long_label, None), HostCheck::Refused(NotAName));
    let label = "a".repeat(MAX_LABEL_BYTES);
    let longest = [label.as_str(), label.as_str(), label.as_str(), &"b".repeat(MAX_NAME_BYTES - 3 * 64)].join(".");
    assert_eq!(longest.len(), MAX_NAME_BYTES);
    assert_eq!(judge_host(&longest, None), HostCheck::Resolve);
    assert_eq!(judge_host(&(longest.clone() + "."), None), HostCheck::Resolve, "the final dot is not counted");
    assert_eq!(judge_host(&("c".to_owned() + &longest), None), HostCheck::Refused(NotAName));
    // Kept from the engine's proxy tests (decision E.113, finding F-17):
    // the suffixes as words inside a public name are not local.
    for host in [
        "example.com",
        "local.example.com",
        "localhost.example",
        "a-b.example.",
        "x1.example",
        "news.example",
        "local.example",
        "internal.example",
        "lan.example",
        "home.arpa.example",
        "corp.example.com",
        "arpa.example",
    ] {
        assert_eq!(judge_host(host, None), HostCheck::Resolve, "{host}");
    }
    for (host, address) in [
        ("127.0.0.1", "127.0.0.1"),
        ("8.8.8.8.", "8.8.8.8"),
        ("[::1]", "::1"),
        ("::1", "::1"),
        ("[fd00::5]", "fd00::5"),
    ] {
        assert_eq!(judge_host(host, None), HostCheck::Address(address.parse().unwrap()), "{host}");
    }
}

/// REQ-7478 item 4: with the flag a local name is resolved and its answers
/// judged; numeric and malformed names stay refused.
#[test]
fn with_the_flag_a_local_name_is_resolved() {
    let flag = AllowList::parse(["localhost"]).unwrap();
    assert_eq!(judge_host("printer.local", Some(&flag)), HostCheck::Resolve);
    assert_eq!(judge_host("localhost", Some(&flag)), HostCheck::Resolve);
    assert_eq!(judge_host("127.1", Some(&flag)), HostCheck::Refused(NameRefusal::Numeric));
    assert_eq!(judge_host("a_b", Some(&flag)), HostCheck::Refused(NameRefusal::NotAName));
}
