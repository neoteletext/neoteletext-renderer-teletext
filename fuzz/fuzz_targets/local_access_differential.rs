//! The one local access rule against the independent checker, on the same
//! generated inputs (the browser's REQ-7492 item 2): the address spaces
//! (REQ-7479), the host names judged before lookup (REQ-7478), the
//! `--allow-local-ips` list, its refusals and its matching (REQ-7472,
//! REQ-7473), and the decision order (REQ-7475). Any disagreement panics
//! with both answers.
//!
//! One disagreement is allowed: for a range inside NAT64's local-use prefix
//! `64:ff9b:1::/48`, the one rule judges by the /96 reading alone, so it may
//! refuse as holding public addresses a range the checker, reading every
//! position exactly, accepts. The rule refusing and the checker accepting is
//! the stricter side and is let pass; the other way round fails.
#![no_main]

use core::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use libfuzzer_sys::fuzz_target;
use neoteletext_local_access::{
    Access, AddressSpace, AllowList, Asker, HostCheck, Item, ListError, NameRefusal, Refusal, decide, judge_host,
    space_of,
};
use neoteletext_local_access_oracle::{
    OracleAccess, OracleAsker, OracleHost, OracleItem, OracleList, OracleListError, OracleRefusal, OracleSpace,
    oracle_allows, oracle_decide, oracle_item, oracle_judge_host, oracle_parse, oracle_space,
};

/// REQ-7492 item 2: a host of up to `MAX_NAME_BYTES` (253) + 1 bytes.
const LONGEST_HOST: usize = 254;
/// More items than `MAX_ITEMS` (64), so that the 65th is reached.
const MOST_LIST_ITEMS: usize = 72;
/// More than `MAX_ITEM_TEXT` (49), so that a long item is reached.
const LONGEST_RAW_ITEM: usize = 56;
/// How many addresses each input checks.
const ADDRESSES: usize = 6;

/// The fuzzer's bytes, read one at a time; zeros once they run out.
struct Bytes<'a> {
    data: &'a [u8],
}

impl Bytes<'_> {
    fn byte(&mut self) -> u8 {
        match self.data.split_first() {
            Some((&first, rest)) => {
                self.data = rest;
                first
            }
            None => 0,
        }
    }

    fn below(&mut self, count: usize) -> usize {
        usize::from(self.byte()) % count
    }

    fn v4(&mut self) -> u32 {
        u32::from_be_bytes(core::array::from_fn(|_| self.byte()))
    }

    fn v6(&mut self) -> u128 {
        u128::from_be_bytes(core::array::from_fn(|_| self.byte()))
    }
}

/// Network addresses and prefix lengths near which the rule has an edge,
/// for the generator's bias only (REQ-7492 item 2). Every block of
/// REQ-7479, and a block on each side of some of them.
const V4_EDGES: [(Ipv4Addr, u8); 14] = [
    (Ipv4Addr::UNSPECIFIED, 8),
    (Ipv4Addr::UNSPECIFIED, 32),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(172, 32, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
    (Ipv4Addr::new(8, 8, 8, 0), 24),
];

/// The IPv6 counterparts of `V4_EDGES`.
const V6_EDGES: [(Ipv6Addr, u8); 15] = [
    (Ipv6Addr::UNSPECIFIED, 96),
    (Ipv6Addr::UNSPECIFIED, 127),
    (Ipv6Addr::new(0, 0, 0, 0, 0, 0xffff, 0, 0), 96),
    (Ipv6Addr::new(0x64, 0xff9b, 0, 0, 0, 0, 0, 0), 96),
    (Ipv6Addr::new(0x64, 0xff9b, 1, 0, 0, 0, 0, 0), 48),
    (Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0), 16),
    (Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x3fff, 0, 0, 0, 0, 0, 0, 0), 20),
    (Ipv6Addr::new(0xfc00, 0, 0, 0, 0, 0, 0, 0), 7),
    (Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 0), 10),
    (Ipv6Addr::new(0xfec0, 0, 0, 0, 0, 0, 0, 0), 10),
    (Ipv6Addr::new(0xff00, 0, 0, 0, 0, 0, 0, 0), 8),
    (Ipv6Addr::new(0x2001, 0x4860, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0, 0, 0, 0, 0, 1, 0, 0), 96),
];

/// An address inside, at an end of, or just outside a block of width `width`.
fn near_block(bytes: &mut Bytes, network: u128, prefix: u8, width: u32, random: u128) -> u128 {
    let host_bits = width - u32::from(prefix);
    let host_mask = if host_bits == 0 { 0 } else { u128::MAX >> (128 - host_bits) };
    let first = network;
    let last = network | host_mask;
    match bytes.below(5) {
        0 => first,
        1 => last,
        2 => first.wrapping_sub(1),
        3 => last.wrapping_add(1),
        _ => network | (random & host_mask),
    }
}

/// An IPv4 address, biased towards the blocks' ends.
fn gen_v4(bytes: &mut Bytes) -> u32 {
    if bytes.byte() < 64 {
        return bytes.v4();
    }
    let (network, prefix) = V4_EDGES[bytes.below(V4_EDGES.len())];
    let random = u128::from(bytes.v4());
    let near = near_block(bytes, u128::from(network.to_bits()), prefix, 32, random);
    // Truncation keeps the address within IPv4 at the top end's wrap.
    u32::try_from(near & u128::from(u32::MAX)).unwrap_or(0)
}

/// Put `v4` into `address` at the four byte positions given, inverting it
/// when asked (REQ-7479 item 4's embedded forms).
fn embed(address: u128, v4: u32, positions: [usize; 4], inverted: bool) -> u128 {
    let mut out = address.to_be_bytes();
    let v4 = if inverted { !v4 } else { v4 };
    for (&position, value) in positions.iter().zip(v4.to_be_bytes()) {
        out[position] = value;
    }
    u128::from_be_bytes(out)
}

/// An IPv6 address, biased towards the blocks' ends and every embedded form.
fn gen_v6(bytes: &mut Bytes) -> u128 {
    let choice = bytes.below(8);
    let random = bytes.v6();
    match choice {
        0 => random,
        1 | 2 => {
            let (network, prefix) = V6_EDGES[bytes.below(V6_EDGES.len())];
            near_block(bytes, network.to_bits(), prefix, 128, random)
        }
        3 => (0xffffu128 << 32) | u128::from(gen_v4(bytes)),
        4 => (Ipv6Addr::new(0x64, 0xff9b, 0, 0, 0, 0, 0, 0).to_bits()) | u128::from(gen_v4(bytes)),
        5 => {
            // Local-use NAT64 with an address at one of RFC 6052's positions,
            // the rest random, the "u" octet sometimes zero.
            let base = Ipv6Addr::new(0x64, 0xff9b, 1, 0, 0, 0, 0, 0).to_bits() | (random & (u128::MAX >> 48));
            let positions = [[6, 7, 9, 10], [7, 9, 10, 11], [9, 10, 11, 12], [12, 13, 14, 15]][bytes.below(4)];
            let mut address = embed(base, gen_v4(bytes), positions, false);
            if bytes.byte() < 128 {
                address &= !(0xffu128 << 56);
            }
            address
        }
        6 => {
            let base = Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0).to_bits() | (random & (u128::MAX >> 16));
            embed(base, gen_v4(bytes), [2, 3, 4, 5], false)
        }
        _ => {
            let base = Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0).to_bits() | (random & (u128::MAX >> 32));
            let server = embed(base, gen_v4(bytes), [4, 5, 6, 7], false);
            if bytes.byte() < 128 { embed(server, gen_v4(bytes), [12, 13, 14, 15], true) } else { server }
        }
    }
}

fn gen_address(bytes: &mut Bytes) -> IpAddr {
    if bytes.byte() < 96 {
        IpAddr::V4(Ipv4Addr::from_bits(gen_v4(bytes)))
    } else {
        IpAddr::V6(Ipv6Addr::from_bits(gen_v6(bytes)))
    }
}

/// Up to `count` bytes as text, invalid UTF-8 replaced.
fn raw_text(bytes: &mut Bytes, count: usize) -> String {
    let raw: Vec<u8> = (0..count).map(|_| bytes.byte()).collect();
    String::from_utf8_lossy(&raw).into_owned()
}

/// Cut `text` to at most `limit` bytes, at a character boundary.
fn cut(mut text: String, limit: usize) -> String {
    while text.len() > limit {
        text.pop();
    }
    text
}

/// Labels near the rule's names, for the generator's bias only.
const LABELS: [&str; 22] = [
    "localhost",
    "LocalHost",
    "local",
    "home",
    "arpa",
    "lan",
    "corp",
    "intranet",
    "private",
    "localdomain",
    "internal",
    "example",
    "com",
    "x",
    "a1",
    "1",
    "0x7f",
    "127",
    "a-b",
    "-",
    "_",
    "",
];

/// A host text of up to `LONGEST_HOST` bytes.
fn gen_host(bytes: &mut Bytes) -> String {
    let text = match bytes.below(5) {
        0 => {
            let count = bytes.below(LONGEST_HOST + 1);
            raw_text(bytes, count)
        }
        1 | 2 => {
            let count = 1 + bytes.below(4);
            let labels: Vec<&str> = (0..count).map(|_| LABELS[bytes.below(LABELS.len())]).collect();
            labels.join(".")
        }
        3 => {
            let address = gen_address(bytes);
            match (address, bytes.below(3)) {
                (IpAddr::V6(v6), 0) => format!("[{v6}]"),
                (_, 1) => format!("{address}:80"),
                _ => address.to_string(),
            }
        }
        _ => {
            // Labels near 63 bytes, names near 253.
            let count = 1 + bytes.below(5);
            let labels: Vec<String> = (0..count).map(|_| "a".repeat(58 + bytes.below(8))).collect();
            labels.join(".")
        }
    };
    let text = if bytes.byte() < 64 { format!("{text}.") } else { text };
    cut(text, LONGEST_HOST)
}

/// One list item's text.
fn gen_item(bytes: &mut Bytes) -> String {
    match bytes.below(9) {
        0 => "all".to_owned(),
        1 => "localhost".to_owned(),
        2 => String::new(),
        3 | 4 => gen_address(bytes).to_string(),
        5..=7 => {
            let address = gen_address(bytes);
            let width: u8 = if address.is_ipv4() { 32 } else { 128 };
            let prefix = u8::try_from(bytes.below(usize::from(width) + 3)).unwrap_or(0);
            // Mostly the network address of the prefix, sometimes not.
            let network = if bytes.byte() < 200 && prefix <= width {
                let keep = u32::from(prefix);
                match address {
                    IpAddr::V4(v4) => {
                        let mask = u32::MAX.checked_shl(32 - keep).unwrap_or(0);
                        IpAddr::V4(Ipv4Addr::from_bits(v4.to_bits() & mask))
                    }
                    IpAddr::V6(v6) => {
                        let mask = u128::MAX.checked_shl(128 - keep).unwrap_or(0);
                        IpAddr::V6(Ipv6Addr::from_bits(v6.to_bits() & mask))
                    }
                }
            } else {
                address
            };
            format!("{network}/{prefix}")
        }
        _ => {
            let count = bytes.below(LONGEST_RAW_ITEM + 1);
            raw_text(bytes, count)
        }
    }
}

/// The texts of `--allow-local-ips`, each one use of the flag.
fn gen_values(bytes: &mut Bytes) -> Vec<String> {
    if bytes.byte() < 16 {
        // Many distinct items, to reach `MAX_ITEMS`.
        let count = 60 + bytes.below(10);
        let items: Vec<String> = (0..count).map(|n| format!("10.0.{}.{}", n / 256, n % 256)).collect();
        return Vec::from([items.join(",")]);
    }
    let uses = bytes.below(4);
    let mut left = MOST_LIST_ITEMS;
    (0..uses)
        .map(|_| {
            let count = (1 + bytes.below(24)).min(left.max(1));
            left = left.saturating_sub(count);
            let items: Vec<String> = (0..count).map(|_| gen_item(bytes)).collect();
            items.join(",")
        })
        .collect()
}

fn gen_asker(bytes: &mut Bytes) -> Option<(AddressSpace, OracleSpace, bool)> {
    let choice = bytes.below(4);
    let secure = bytes.byte() < 128;
    match choice {
        0 => None,
        1 => Some((AddressSpace::Public, OracleSpace::Public, secure)),
        2 => Some((AddressSpace::Local, OracleSpace::Local, secure)),
        _ => Some((AddressSpace::Loopback, OracleSpace::Loopback, secure)),
    }
}

fn from_space(space: AddressSpace) -> OracleSpace {
    match space {
        AddressSpace::Public => OracleSpace::Public,
        AddressSpace::Local => OracleSpace::Local,
        AddressSpace::Loopback => OracleSpace::Loopback,
    }
}

fn from_host(check: HostCheck) -> OracleHost {
    match check {
        HostCheck::Address(address) => OracleHost::Address(address),
        HostCheck::Resolve => OracleHost::Resolve,
        HostCheck::Refused(NameRefusal::NotAName) => OracleHost::NotAName,
        HostCheck::Refused(NameRefusal::Numeric) => OracleHost::Numeric,
        HostCheck::Refused(NameRefusal::Local) => OracleHost::Local,
        HostCheck::Refused(NameRefusal::NotLoopback) => panic!("judge_host refused a host by an answer it never saw"),
    }
}

fn from_item(item: &Item) -> OracleItem {
    match *item {
        Item::All => OracleItem::All,
        Item::Localhost => OracleItem::Localhost,
        Item::Address(address) => OracleItem::Address(address),
        Item::Range(network, prefix) => OracleItem::Range(network, prefix),
    }
}

fn from_refusal(refusal: Refusal) -> OracleRefusal {
    match refusal {
        Refusal::Empty => OracleRefusal::Empty,
        Refusal::TooLong => OracleRefusal::TooLong,
        Refusal::NotAnItem => OracleRefusal::NotAnItem,
        Refusal::MappedAddress => OracleRefusal::MappedAddress,
        Refusal::PublicAddress => OracleRefusal::PublicAddress,
        Refusal::RangeAddress => OracleRefusal::RangeAddress,
        Refusal::PrefixLength { width } => OracleRefusal::PrefixLength { width },
        Refusal::MappedRange => OracleRefusal::MappedRange,
        Refusal::NotNetworkAddress { network, prefix } => OracleRefusal::NotNetworkAddress { network, prefix },
        Refusal::PublicRange => OracleRefusal::PublicRange,
        Refusal::TooMany => OracleRefusal::TooMany,
    }
}

fn from_error<'a>(error: &ListError<'a>) -> OracleListError<'a> {
    OracleListError { item: error.item, refusal: from_refusal(error.refusal) }
}

fn from_access(access: Access) -> OracleAccess {
    match access {
        Access::Public => OracleAccess::Public,
        Access::Allowed => OracleAccess::Allowed,
        Access::NoFlag => OracleAccess::NoFlag,
        Access::NotListed => OracleAccess::NotListed,
        Access::NeedsLocalNetwork => OracleAccess::NeedsLocalNetwork,
        Access::NeedsThisDevice => OracleAccess::NeedsThisDevice,
        Access::Refused => OracleAccess::Refused,
    }
}

/// The addresses at the edges of a list item: an address and its
/// IPv4-mapped form; a range's first and last addresses and the ones just
/// outside them.
fn near_item(item: OracleItem) -> Vec<IpAddr> {
    match item {
        OracleItem::All | OracleItem::Localhost => Vec::new(),
        OracleItem::Address(IpAddr::V4(v4)) => Vec::from([IpAddr::V4(v4), IpAddr::V6(v4.to_ipv6_mapped())]),
        OracleItem::Address(address) => Vec::from([address]),
        OracleItem::Range(IpAddr::V4(network), prefix) => {
            let first = network.to_bits();
            let last = first | u32::MAX.checked_shr(u32::from(prefix)).unwrap_or(0);
            [first.wrapping_sub(1), first, last, last.wrapping_add(1)]
                .into_iter()
                .map(|bits| IpAddr::V4(Ipv4Addr::from_bits(bits)))
                .collect()
        }
        OracleItem::Range(IpAddr::V6(network), prefix) => {
            let first = network.to_bits();
            let last = first | u128::MAX.checked_shr(u32::from(prefix)).unwrap_or(0);
            [first.wrapping_sub(1), first, last, last.wrapping_add(1)]
                .into_iter()
                .map(|bits| IpAddr::V6(Ipv6Addr::from_bits(bits)))
                .collect()
        }
    }
}

/// Whether `text` is a range whose network lies in NAT64's local-use
/// prefix `64:ff9b:1::/48`, at a prefix of 48 bits or more.
fn in_nat64_local_use(text: &str) -> bool {
    let Some((address, prefix)) = text.split_once('/') else { return false };
    let (Ok(address), Ok(prefix)) = (address.parse::<Ipv6Addr>(), prefix.parse::<u8>()) else { return false };
    let segments = address.segments();
    prefix >= 48 && segments[0] == 0x64 && segments[1] == 0xff9b && segments[2] == 1
}

/// The position of `item`, a slice of one of `values`, in the order read.
fn position(values: &[String], item: &str) -> Option<(usize, usize)> {
    let at = item.as_ptr().addr();
    values.iter().enumerate().find_map(|(index, value)| {
        let start = value.as_ptr().addr();
        (start <= at && at <= start + value.len()).then(|| (index, at - start))
    })
}

/// REQ-7492's one allowed disagreement: the rule refuses a local-use NAT64
/// range as public that the checker accepts, and the checker refuses
/// nothing before it.
fn allowed_asymmetry(values: &[String], rule: &ListError, oracle: &Result<OracleList, OracleListError>) -> bool {
    if !matches!(rule.refusal, Refusal::PublicRange)
        || !in_nat64_local_use(rule.item)
        || oracle_item(rule.item).is_err()
    {
        return false;
    }
    match oracle {
        Ok(_) => true,
        Err(error) => match (position(values, rule.item), position(values, error.item)) {
            (Some(refused), Some(oracle_refused)) => oracle_refused >= refused,
            _ => false,
        },
    }
}

fuzz_target!(|data: &[u8]| {
    let mut bytes = Bytes { data };
    let addresses: Vec<IpAddr> = (0..ADDRESSES).map(|_| gen_address(&mut bytes)).collect();
    let host = gen_host(&mut bytes);
    let values = gen_values(&mut bytes);
    let asker = gen_asker(&mut bytes);

    // REQ-7479.
    for &address in &addresses {
        assert_eq!(from_space(space_of(address)), oracle_space(address), "space of {address}");
    }

    // REQ-7472 and REQ-7473.
    let rule_list = AllowList::parse(values.iter().map(String::as_str));
    let oracle_list = oracle_parse(values.iter().map(String::as_str));
    let lists = match (&rule_list, &oracle_list) {
        (Ok(rule), Ok(oracle)) => {
            let rule_items: Vec<OracleItem> = rule.items().iter().map(from_item).collect();
            assert_eq!(rule_items, oracle.items, "items of {values:?}");
            Some((rule, oracle))
        }
        (Err(rule), oracle) if allowed_asymmetry(&values, rule, oracle) => None,
        (Err(rule), Err(oracle)) => {
            assert_eq!(from_error(rule), *oracle, "refusal of {values:?}");
            None
        }
        (rule, oracle) => {
            let rule =
                rule.as_ref().map(|list| list.items().iter().map(from_item).collect::<Vec<_>>()).map_err(from_error);
            panic!("{values:?}: the rule read {rule:?}, the checker {oracle:?}");
        }
    };

    // REQ-7478, without the flag and with it.
    assert_eq!(from_host(judge_host(&host, None)), oracle_judge_host(&host, false), "host {host:?} without the flag");
    let fallback = AllowList::parse(["localhost"]);
    let flag = lists.map(|(rule, _)| rule).or(fallback.as_ref().ok());
    if let Some(flag) = flag {
        assert_eq!(
            from_host(judge_host(&host, Some(flag))),
            oracle_judge_host(&host, true),
            "host {host:?} with the flag"
        );
    }

    // REQ-7475, and REQ-7472's matching, on the generated addresses and on
    // each listed address and range's ends and neighbours.
    let mut targets = addresses;
    if let Some((_, oracle)) = lists {
        for item in &oracle.items {
            targets.extend(near_item(*item));
        }
    }
    let rule_asker = asker.map(|(space, _, secure)| Asker { space, secure });
    let oracle_asker = asker.map(|(_, space, secure)| OracleAsker { space, secure });
    for &address in &targets {
        assert_eq!(
            from_access(decide(None, rule_asker, address)),
            oracle_decide(None, oracle_asker, address),
            "decision on {address} without the flag, asker {oracle_asker:?}"
        );
        if let Some((rule, oracle)) = lists {
            assert_eq!(rule.allows(address), oracle_allows(oracle, address), "{values:?} allowing {address}");
            assert_eq!(
                from_access(decide(Some(rule), rule_asker, address)),
                oracle_decide(Some(oracle), oracle_asker, address),
                "decision on {address} with {values:?}, asker {oracle_asker:?}"
            );
        }
    }
});
