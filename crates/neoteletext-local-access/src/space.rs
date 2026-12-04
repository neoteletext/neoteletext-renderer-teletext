//! The address spaces (the browser's REQ-7479): every IP address is in
//! exactly one of loopback, local or public, by the tables below and
//! nothing else. The tables join neoteletext-common's DEC-7315 item 5
//! with the engine's wider list (REQ-SEC-006, decision E.115), which is
//! kept where it is stricter than the behaviour DEC-7315 follows; an
//! address that embeds an IPv4 address is judged by the address inside
//! (DEC-7467 item 3).

use core::net::{IpAddr, Ipv6Addr};

/// Where an address leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AddressSpace {
    /// The internet.
    Public,
    /// The local network: private, link-local, shared, multicast and
    /// reserved addresses, and a translator to any of them.
    Local,
    /// This computer itself.
    Loopback,
}

impl AddressSpace {
    /// Whether the space is the local network or this computer: what the
    /// rule guards.
    #[must_use]
    pub const fn is_local(self) -> bool {
        !matches!(self, Self::Public)
    }
}

/// The bits of an IPv4 address.
pub(crate) const V4_BITS: u8 = 32;
/// The bits of an IPv6 address.
pub(crate) const V6_BITS: u8 = 128;

/// One block of addresses: its network address as a number of its
/// family's width, its prefix length and its space.
#[derive(Clone, Copy)]
struct Block {
    network: u128,
    prefix: u8,
    space: AddressSpace,
}

/// A block of IPv4 addresses.
const fn v4(octets: [u8; 4], prefix: u8, space: AddressSpace) -> Block {
    Block { network: u32::from_be_bytes(octets) as u128, prefix, space }
}

/// A block of IPv6 addresses.
const fn v6(address: Ipv6Addr, prefix: u8, space: AddressSpace) -> Block {
    Block { network: address.to_bits(), prefix, space }
}

/// The IPv4 blocks that are not public. The first block that holds an
/// address gives its space, so a narrower block comes before the wider
/// one around it.
const V4_BLOCKS: [Block; 12] = [
    // 0.0.0.0/32 is this computer (DEC-7315 item 5); the rest of 0/8 is
    // "this network" (RFC 1122 section 3.2.1.3).
    v4([0, 0, 0, 0], 32, AddressSpace::Loopback),
    // Loopback (RFC 1122 section 3.2.1.3).
    v4([127, 0, 0, 0], 8, AddressSpace::Loopback),
    v4([0, 0, 0, 0], 8, AddressSpace::Local),
    // Private addresses (RFC 1918 section 3).
    v4([10, 0, 0, 0], 8, AddressSpace::Local),
    v4([172, 16, 0, 0], 12, AddressSpace::Local),
    v4([192, 168, 0, 0], 16, AddressSpace::Local),
    // Link-local (RFC 3927).
    v4([169, 254, 0, 0], 16, AddressSpace::Local),
    // Carrier-grade NAT's shared addresses (RFC 6598).
    v4([100, 64, 0, 0], 10, AddressSpace::Local),
    // The engine's wider list (REQ-SEC-006, decision E.115): the IETF
    // protocol assignments (RFC 6890 section 2.2.2), benchmarking
    // (RFC 2544 appendix C.2.2), multicast (RFC 5771) and the reserved
    // block above it (RFC 1112 section 4) with the broadcast address
    // (RFC 919 section 7).
    v4([192, 0, 0, 0], 24, AddressSpace::Local),
    v4([198, 18, 0, 0], 15, AddressSpace::Local),
    v4([224, 0, 0, 0], 4, AddressSpace::Local),
    v4([240, 0, 0, 0], 4, AddressSpace::Local),
];

/// The IPv6 blocks that are not public, other than the translators'
/// prefixes below. The first block that holds an address gives its space.
const V6_BLOCKS: [Block; 9] = [
    // The unspecified address and loopback are this computer (DEC-7315
    // item 5).
    v6(Ipv6Addr::UNSPECIFIED, 128, AddressSpace::Loopback),
    v6(Ipv6Addr::LOCALHOST, 128, AddressSpace::Loopback),
    // The rest of ::/96, the deprecated IPv4-compatible addresses (RFC 4291
    // section 2.5.5.1): local whatever IPv4 address they hold, stricter
    // than unwrapping them (REQ-7479 item 3).
    v6(Ipv6Addr::UNSPECIFIED, 96, AddressSpace::Local),
    // Unique local (RFC 4193), link-local (RFC 4291 section 2.5.6) and the
    // old site-local (RFC 3879, which keeps it reserved).
    v6(Ipv6Addr::new(0xFC00, 0, 0, 0, 0, 0, 0, 0), 7, AddressSpace::Local),
    v6(Ipv6Addr::new(0xFE80, 0, 0, 0, 0, 0, 0, 0), 10, AddressSpace::Local),
    v6(Ipv6Addr::new(0xFEC0, 0, 0, 0, 0, 0, 0, 0), 10, AddressSpace::Local),
    // Multicast (RFC 4291 section 2.7), from the engine's list.
    v6(Ipv6Addr::new(0xFF00, 0, 0, 0, 0, 0, 0, 0), 8, AddressSpace::Local),
    // Documentation (RFC 3849, RFC 9637).
    v6(Ipv6Addr::new(0x2001, 0x0DB8, 0, 0, 0, 0, 0, 0), 32, AddressSpace::Local),
    v6(Ipv6Addr::new(0x3FFF, 0, 0, 0, 0, 0, 0, 0), 20, AddressSpace::Local),
];

/// A prefix of IPv6 addresses that hold an IPv4 address.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Embedding {
    /// IPv4-mapped, `::ffff:0:0/96` (RFC 4291 section 2.5.5.2): the IPv4
    /// address itself, in its own space.
    Mapped,
    /// NAT64's well-known prefix `64:ff9b::/96` (RFC 6052 section 2.1):
    /// the last 32 bits.
    Nat64WellKnown,
    /// NAT64's local-use prefix `64:ff9b:1::/48` (RFC 8215 section 4), in
    /// which an operator's prefix of 48 to 96 bits puts the IPv4 address at
    /// any of RFC 6052 section 2.2's positions.
    Nat64LocalUse,
    /// 6to4, `2002::/16` (RFC 3056 section 2): bits 16 to 47.
    SixToFour,
    /// Teredo, `2001::/32` (RFC 4380 section 4): the server's address in
    /// bits 32 to 63 and the client's, every bit inverted, in bits 96 to
    /// 127.
    Teredo,
}

/// IPv4-mapped addresses (RFC 4291 section 2.5.5.2).
pub const MAPPED: (Ipv6Addr, u8) = (Ipv6Addr::new(0, 0, 0, 0, 0, 0xFFFF, 0, 0), 96);
/// NAT64's well-known prefix (RFC 6052 section 2.1).
pub const NAT64_WELL_KNOWN: (Ipv6Addr, u8) = (Ipv6Addr::new(0x0064, 0xFF9B, 0, 0, 0, 0, 0, 0), 96);
/// NAT64's local-use prefix (RFC 8215 section 4).
pub const NAT64_LOCAL_USE: (Ipv6Addr, u8) = (Ipv6Addr::new(0x0064, 0xFF9B, 0x0001, 0, 0, 0, 0, 0), 48);
/// 6to4's prefix (RFC 3056 section 2).
pub const SIX_TO_FOUR: (Ipv6Addr, u8) = (Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0), 16);
/// Teredo's prefix (RFC 4380 section 4).
pub const TEREDO: (Ipv6Addr, u8) = (Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0), 32);

/// Every prefix that embeds an IPv4 address, with how.
const EMBEDDINGS: [((Ipv6Addr, u8), Embedding); 5] = [
    (MAPPED, Embedding::Mapped),
    (NAT64_WELL_KNOWN, Embedding::Nat64WellKnown),
    (NAT64_LOCAL_USE, Embedding::Nat64LocalUse),
    (SIX_TO_FOUR, Embedding::SixToFour),
    (TEREDO, Embedding::Teredo),
];

/// Where an embedded IPv4 address sits: bits counted from the most
/// significant, as RFC 6052 section 2.2 counts them.
const LAST_32_SHIFT: u32 = 0;
/// 6to4's IPv4 address, bits 16 to 47 (RFC 3056 section 2).
const SIX_TO_FOUR_SHIFT: u32 = 80;
/// Teredo's server, bits 32 to 63 (RFC 4380 section 4).
const TEREDO_SERVER_SHIFT: u32 = 64;
/// The end of the IPv4 address in a 6to4 address, in bits: 16 + 32.
const SIX_TO_FOUR_END: u8 = 48;
/// The end of Teredo's server address, in bits: 32 + 32.
const TEREDO_SERVER_END: u8 = 64;
/// Where Teredo's client address and the /96 readings start, in bits.
const LAST_32_START: u8 = 96;

/// The mask of a prefix of `prefix` bits in a family of `width` bits, as
/// a number of that width; `prefix` above the width is the width.
pub(crate) fn mask(prefix: u8, width: u8) -> u128 {
    let all = family(width);
    let host_bits = width.saturating_sub(prefix);
    all.checked_shl(u32::from(host_bits)).map_or(0, |shifted| shifted & all)
}

/// Every bit of a family of `width` bits, as a number.
fn family(width: u8) -> u128 {
    u128::MAX.checked_shr(u32::from(V6_BITS.saturating_sub(width))).unwrap_or(0)
}

/// The first and last addresses of the block of `network` and `prefix`,
/// as numbers of the family's `width`.
pub(crate) fn span(network: u128, prefix: u8, width: u8) -> (u128, u128) {
    let mask = mask(prefix, width);
    let first = network & mask;
    (first, first | (!mask & family(width)))
}

/// Whether the block of `network` and `prefix` holds `address`.
fn holds(network: u128, prefix: u8, width: u8, address: u128) -> bool {
    let mask = mask(prefix, width);
    address & mask == network & mask
}

/// The 32 bits of an IPv6 address that end `shift` bits from its end.
fn bits_at(address: u128, shift: u32) -> u32 {
    address.wrapping_shr(shift) as u32
}

/// The space of an IPv4 address, given as its number.
fn space_of_v4(address: u32) -> AddressSpace {
    first_space(&V4_BLOCKS, V4_BITS, u128::from(address))
}

/// The space of the first of `blocks` that holds `address`; public when
/// none does.
fn first_space(blocks: &[Block], width: u8, address: u128) -> AddressSpace {
    blocks
        .iter()
        .find(|block| holds(block.network, block.prefix, width, address))
        .map_or(AddressSpace::Public, |block| block.space)
}

/// Whether an IPv4 address, given as its number, is not public.
fn non_public_v4(address: u32) -> bool {
    space_of_v4(address).is_local()
}

/// The space of an address under a translator's prefix: local when what
/// it reaches is not public, never loopback, since it reaches a
/// translator and the network behind it, not this computer (REQ-7479 item
/// 4).
const fn translated(non_public: bool) -> AddressSpace {
    if non_public { AddressSpace::Local } else { AddressSpace::Public }
}

/// Whether an address under `64:ff9b:1::/48` reaches a non-public IPv4
/// address by any reading RFC 6052 section 2.2 allows for the operator's
/// prefix of 48, 56, 64 or 96 bits, which the address does not say: the
/// /96 one always, and the shorter ones when they are well formed, with
/// bits 64 to 71 (the "u" octet) and the suffix after the IPv4 address
/// zero, as that section requires. Any one reading being non-public makes
/// the address non-public (decision E.115).
fn nat64_local_use_non_public(address: u128) -> bool {
    let bytes = address.to_be_bytes();
    let [_, _, _, _, _, _, b6, b7, u, b9, b10, b11, b12, b13, b14, b15] = bytes;
    if non_public_v4(u32::from_be_bytes([b12, b13, b14, b15])) {
        return true;
    }
    if u != 0 {
        return false;
    }
    let tail_from_13 = b13 == 0 && b14 == 0 && b15 == 0;
    let prefix_64 = tail_from_13 && non_public_v4(u32::from_be_bytes([b9, b10, b11, b12]));
    let prefix_56 = b12 == 0 && tail_from_13 && non_public_v4(u32::from_be_bytes([b7, b9, b10, b11]));
    let prefix_48 = b11 == 0 && b12 == 0 && tail_from_13 && non_public_v4(u32::from_be_bytes([b6, b7, b9, b10]));
    prefix_64 || prefix_56 || prefix_48
}

/// The space of an IPv6 address under an embedding prefix.
fn space_embedded(embedding: Embedding, address: u128) -> AddressSpace {
    match embedding {
        Embedding::Mapped => space_of_v4(bits_at(address, LAST_32_SHIFT)),
        Embedding::Nat64WellKnown => translated(non_public_v4(bits_at(address, LAST_32_SHIFT))),
        Embedding::Nat64LocalUse => translated(nat64_local_use_non_public(address)),
        Embedding::SixToFour => translated(non_public_v4(bits_at(address, SIX_TO_FOUR_SHIFT))),
        Embedding::Teredo => {
            let server = bits_at(address, TEREDO_SERVER_SHIFT);
            let client = !bits_at(address, LAST_32_SHIFT);
            translated(non_public_v4(server) || non_public_v4(client))
        }
    }
}

/// The space of an IPv6 address.
fn space_of_v6(address: u128) -> AddressSpace {
    for ((network, prefix), embedding) in EMBEDDINGS {
        if holds(network.to_bits(), prefix, V6_BITS, address) {
            return space_embedded(embedding, address);
        }
    }
    first_space(&V6_BLOCKS, V6_BITS, address)
}

/// The address space of `address` (REQ-7479): an IPv4 address by the IPv4
/// table, an IPv4-mapped IPv6 address as its IPv4 address, an address
/// under a translator's prefix by the IPv4 address inside, and any other
/// IPv6 address by the IPv6 table. Everything no table names is public.
#[must_use]
pub fn space_of(address: IpAddr) -> AddressSpace {
    match address {
        IpAddr::V4(v4) => space_of_v4(v4.to_bits()),
        IpAddr::V6(v6) => space_of_v6(v6.to_bits()),
    }
}

/// Whether every address from `first` to `last` lies in the union of
/// `blocks`, of the family `width`: the blocks are taken in any order, and
/// a pass that extends the covered start by none of them ends the search.
fn covered(first: u128, last: u128, blocks: &[Block], width: u8) -> bool {
    let mut start = first;
    for _ in 0..=blocks.len() {
        let mut moved = false;
        for block in blocks {
            let (block_first, block_last) = span(block.network, block.prefix, width);
            if block_first <= start && start <= block_last {
                if block_last >= last {
                    return true;
                }
                // `block_last` < `last`, so one more fits.
                start = block_last.saturating_add(1);
                moved = true;
            }
        }
        if !moved {
            return false;
        }
    }
    false
}

/// Whether every IPv4 address of the block `network`/`prefix` is not
/// public.
fn v4_block_non_public(network: u32, prefix: u8) -> bool {
    let (first, last) = span(u128::from(network), prefix, V4_BITS);
    covered(first, last, &V4_BLOCKS, V4_BITS)
}

/// Whether every address of the IPv6 block `network`/`prefix`, which lies
/// within `embedding`'s prefix, is not public.
fn embedded_block_non_public(embedding: Embedding, network: u128, prefix: u8) -> bool {
    match embedding {
        Embedding::Mapped | Embedding::Nat64WellKnown => {
            v4_block_non_public(bits_at(network, LAST_32_SHIFT), prefix.saturating_sub(LAST_32_START))
        }
        // Only the /96 reading is followed for a block: one whose /96
        // reading holds a public address is taken as holding one, which can
        // refuse a block every shorter reading would make local, never
        // allow a public one (DEC-7465).
        Embedding::Nat64LocalUse => {
            prefix >= LAST_32_START
                && v4_block_non_public(bits_at(network, LAST_32_SHIFT), prefix.saturating_sub(LAST_32_START))
        }
        Embedding::SixToFour => {
            let inside = prefix.min(SIX_TO_FOUR_END).saturating_sub(SIX_TO_FOUR.1);
            v4_block_non_public(bits_at(network, SIX_TO_FOUR_SHIFT), inside)
        }
        // The server's and the client's bits vary apart, so every address
        // is non-public exactly when every server is, or every client is.
        Embedding::Teredo => {
            let server = prefix.min(TEREDO_SERVER_END).saturating_sub(TEREDO.1);
            let client = prefix.saturating_sub(LAST_32_START);
            let client_network = !bits_at(network, LAST_32_SHIFT) & (mask(client, V4_BITS) as u32);
            v4_block_non_public(bits_at(network, TEREDO_SERVER_SHIFT), server)
                || v4_block_non_public(client_network, client)
        }
    }
}

/// Whether every address of the block `network`/`prefix` is loopback or
/// local, the check that a range given to `--allow-local-ips` names
/// nothing public (REQ-7473 item 10). A block that holds a translator's
/// whole prefix holds public addresses through it; one within a
/// translator's prefix is judged by the addresses it embeds; any other by
/// the IPv6 table.
pub(crate) fn block_non_public(network: IpAddr, prefix: u8) -> bool {
    match network {
        IpAddr::V4(v4) => v4_block_non_public(v4.to_bits(), prefix),
        IpAddr::V6(v6) => {
            let network = v6.to_bits();
            for ((translator, length), embedding) in EMBEDDINGS {
                let translator = translator.to_bits();
                if prefix >= length && holds(translator, length, V6_BITS, network) {
                    return embedded_block_non_public(embedding, network, prefix);
                }
                if prefix < length && holds(network, prefix, V6_BITS, translator) {
                    return false;
                }
            }
            let (first, last) = span(network, prefix, V6_BITS);
            covered(first, last, &V6_BLOCKS, V6_BITS)
        }
    }
}

#[cfg(test)]
mod tests;
