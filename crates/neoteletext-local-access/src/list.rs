//! The list `--allow-local-ips` gives (the browser's DEC-7466 item 2,
//! REQ-7472 and REQ-7473): which loopback and local addresses may be
//! reached at all. It is a gate, not a pass: an address it allows is still
//! judged by DEC-7315's page rules ([`crate::decide()`]).
//!
//! Each item is exactly one of `all`, `localhost`, one IPv4 address in
//! dotted decimal or one IPv6 address written out, or one CIDR range of
//! either family; anything else is refused with its reason, and the caller
//! does not start. Nothing is guessed: `192.168.1.5/24` is refused with a
//! message that names `192.168.1.0/24`.

use core::net::IpAddr;

use crate::space::{AddressSpace, V4_BITS, V6_BITS, block_non_public, mask, space_of, span};

/// The flag that turns local access on, written `--allow-local-ips=LIST`
/// with LIST comma-separated (DEC-7466 item 2).
pub const FLAG: &str = "--allow-local-ips";
/// The item that allows every loopback and local address.
pub const ALL: &str = "all";
/// The item that allows this computer alone: the loopback space.
pub const LOCALHOST: &str = "localhost";
/// The most items one list holds, every use of the flag together: a
/// developer names a few servers, and the list is checked against every
/// connection, so it is bounded as any input is (REQ-7472).
pub const MAX_ITEMS: usize = 64;
/// The longest item read: the longest IPv6 address written out (45
/// characters, an IPv4-mapped one in full) and a slash and three digits.
pub const MAX_ITEM_TEXT: usize = 49;
/// The items' separator within one use of the flag.
pub const SEPARATOR: char = ',';
/// The forms an item may take, which every refusal's message ends with.
pub const FORMS: &str = "each item is `all`, `localhost`, one IP address such as 192.168.1.10 or fd00::5, or a range such as 192.168.1.0/24 or fd00::/64";

/// One item of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    /// Every loopback and local address.
    All,
    /// This computer: the loopback space.
    Localhost,
    /// One address.
    Address(IpAddr),
    /// A range: its network address and prefix length.
    Range(IpAddr, u8),
}

impl Item {
    /// Whether this item allows `address`, already read as its IPv4
    /// address when it is IPv4-mapped.
    fn allows(self, address: IpAddr) -> bool {
        match self {
            Self::All => space_of(address).is_local(),
            Self::Localhost => space_of(address) == AddressSpace::Loopback,
            Self::Address(item) => item == address,
            Self::Range(network, prefix) => in_range(network, prefix, address),
        }
    }
}

/// Whether the range `network`/`prefix` holds `address`, of the same
/// family.
fn in_range(network: IpAddr, prefix: u8, address: IpAddr) -> bool {
    match (network, address) {
        (IpAddr::V4(network), IpAddr::V4(address)) => {
            let mask = mask(prefix, V4_BITS);
            u128::from(network.to_bits()) & mask == u128::from(address.to_bits()) & mask
        }
        (IpAddr::V6(network), IpAddr::V6(address)) => {
            let mask = mask(prefix, V6_BITS);
            network.to_bits() & mask == address.to_bits() & mask
        }
        _ => false,
    }
}

/// Why an item was refused (REQ-7473).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// The item is empty: `--allow-local-ips=`, `a,,b` or a final comma.
    Empty,
    /// The item is longer than [`MAX_ITEM_TEXT`].
    TooLong,
    /// The item is none of the forms: a host name, an address with a port
    /// or in brackets, an address in another form or with a zone.
    NotAnItem,
    /// An IPv4 address written as IPv6 (`::ffff:192.168.1.10`).
    MappedAddress,
    /// A public address: the flag allows only loopback and local ones.
    PublicAddress,
    /// A range whose address is not an IP address.
    RangeAddress,
    /// A range whose prefix length is missing, not digits alone, or above
    /// `width`, its family's.
    PrefixLength {
        /// The family's width: 32 or 128.
        width: u8,
    },
    /// A range of IPv4 addresses written as IPv6.
    MappedRange,
    /// A range whose address is not its network's: this is the one meant,
    /// which is named and never taken in its place.
    NotNetworkAddress {
        /// The network's address.
        network: IpAddr,
        /// The prefix length.
        prefix: u8,
    },
    /// A range that holds a public address.
    PublicRange,
    /// The item would be one more than [`MAX_ITEMS`].
    TooMany,
}

/// An item refused, and why; the caller prints it and does not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ListError<'a> {
    /// The item as given.
    pub item: &'a str,
    /// Why it was refused.
    pub refusal: Refusal,
}

/// How many of each kind a list allows, for words such as the browser's
/// trusted strip writes (DEC-7466 item 3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Summary {
    /// Everything loopback and local is allowed.
    pub all: bool,
    /// This computer is allowed.
    pub localhost: bool,
    /// The single addresses.
    pub addresses: usize,
    /// The ranges.
    pub ranges: usize,
}

/// The list the flag gave: present only when the flag was given, and never
/// empty. At most [`MAX_ITEMS`] items, held in place, so that it can be
/// copied and checked without allocating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AllowList {
    items: [Item; MAX_ITEMS],
    len: usize,
}

impl AllowList {
    /// Reads every use of the flag, each `value` the text after `=`: their
    /// items add up, a repeated item counts once, and `all` among them
    /// means all.
    ///
    /// # Errors
    /// The first item refused, with why ([`Refusal`]); an empty `values`
    /// is refused as an empty item, since the flag was given with nothing.
    pub fn parse<'a>(values: impl IntoIterator<Item = &'a str>) -> Result<Self, ListError<'a>> {
        let mut list = Self { items: [Item::All; MAX_ITEMS], len: 0 };
        let mut any = false;
        for value in values {
            any = true;
            for text in value.split(SEPARATOR) {
                list.add(text)?;
            }
        }
        if !any {
            return Err(ListError { item: "", refusal: Refusal::Empty });
        }
        if list.items().contains(&Item::All) {
            list.items = [Item::All; MAX_ITEMS];
            list.len = 1;
        }
        Ok(list)
    }

    /// Adds one item's text.
    fn add<'a>(&mut self, text: &'a str) -> Result<(), ListError<'a>> {
        let item = item(text).map_err(|refusal| ListError { item: text, refusal })?;
        if self.items().contains(&item) {
            return Ok(());
        }
        let slot = self.items.get_mut(self.len).ok_or(ListError { item: text, refusal: Refusal::TooMany })?;
        *slot = item;
        self.len = self.len.saturating_add(1);
        Ok(())
    }

    /// The items, as read.
    #[must_use]
    pub fn items(&self) -> &[Item] {
        self.items.get(..self.len).unwrap_or(&[])
    }

    /// Whether the list allows `address`, an IPv4-mapped one read as its
    /// IPv4 address. An address embedded through a translator (NAT64,
    /// 6to4, Teredo) is matched as the IPv6 address it is, so only `all`,
    /// that address or a range holding it allows it, never `localhost`
    /// (REQ-7472). No item allows a public address, which is not the
    /// list's to allow or refuse: [`crate::decide()`] reaches it without
    /// asking.
    #[must_use]
    pub fn allows(&self, address: IpAddr) -> bool {
        let address = address.to_canonical();
        self.items().iter().any(|item| item.allows(address))
    }

    /// How many of each kind the list holds.
    #[must_use]
    pub fn summary(&self) -> Summary {
        let mut summary = Summary::default();
        for item in self.items() {
            match item {
                Item::All => summary.all = true,
                Item::Localhost => summary.localhost = true,
                Item::Address(_) => summary.addresses = summary.addresses.saturating_add(1),
                Item::Range(..) => summary.ranges = summary.ranges.saturating_add(1),
            }
        }
        summary
    }
}

/// One item read from its text, or why it is refused.
fn item(text: &str) -> Result<Item, Refusal> {
    if text.is_empty() {
        return Err(Refusal::Empty);
    }
    if text.len() > MAX_ITEM_TEXT {
        return Err(Refusal::TooLong);
    }
    match text {
        ALL => return Ok(Item::All),
        LOCALHOST => return Ok(Item::Localhost),
        _ => {}
    }
    let Some((address, prefix)) = text.split_once('/') else {
        let address = text.parse::<IpAddr>().map_err(|_| Refusal::NotAnItem)?;
        if address.to_canonical() != address {
            return Err(Refusal::MappedAddress);
        }
        if space_of(address) == AddressSpace::Public {
            return Err(Refusal::PublicAddress);
        }
        return Ok(Item::Address(address));
    };
    let network = address.parse::<IpAddr>().map_err(|_| Refusal::RangeAddress)?;
    let width = if network.is_ipv4() { V4_BITS } else { V6_BITS };
    // Digits alone: `+8` and ` 8` are no prefix length.
    let digits = !prefix.is_empty() && prefix.bytes().all(|byte| byte.is_ascii_digit());
    let prefix =
        prefix.parse::<u8>().ok().filter(|&prefix| digits && prefix <= width).ok_or(Refusal::PrefixLength { width })?;
    if network.to_canonical() != network {
        return Err(Refusal::MappedRange);
    }
    let number = match network {
        IpAddr::V4(v4) => u128::from(v4.to_bits()),
        IpAddr::V6(v6) => v6.to_bits(),
    };
    let (first, _) = span(number, prefix, width);
    if first != number {
        let network = match network {
            IpAddr::V4(_) => IpAddr::V4(core::net::Ipv4Addr::from_bits(u32::try_from(first).unwrap_or_default())),
            IpAddr::V6(_) => IpAddr::V6(core::net::Ipv6Addr::from_bits(first)),
        };
        return Err(Refusal::NotNetworkAddress { network, prefix });
    }
    // A range wholly of loopback and local addresses covers some of them,
    // so the one check refuses both a range that reaches a public address
    // and one that covers nothing local (REQ-7473 item 10).
    if !block_non_public(network, prefix) {
        return Err(Refusal::PublicRange);
    }
    Ok(Item::Range(network, prefix))
}

#[cfg(feature = "messages")]
pub use messages::Why;

/// REQ-GEN-016: the messages need `core::fmt`, behind `messages`.
#[cfg(feature = "messages")]
mod messages {
    use super::{
        ALL, AllowList, FLAG, FORMS, Item, LOCALHOST, ListError, MAX_ITEM_TEXT, MAX_ITEMS, Refusal, SEPARATOR,
    };
    use core::fmt::{self, Display, Formatter};

    /// The message without the flag's name before it, for a program
    /// whose own option carries the list ([`ListError::why`]).
    pub struct Why<'e, 'a>(&'e ListError<'a>);

    impl<'a> ListError<'a> {
        /// The item quoted, why it was refused and the forms allowed,
        /// without the flag's name: the message is the flag's name, a colon
        /// and this.
        #[must_use]
        pub const fn why(&self) -> Why<'_, 'a> {
            Why(self)
        }
    }

    impl Display for Why<'_, '_> {
        fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
            let text = self.0.item;
            let quoted =
                |formatter: &mut Formatter<'_>, why: &dyn Display| write!(formatter, "`{text}` {why}; {FORMS}");
            match self.0.refusal {
                Refusal::Empty => write!(formatter, "an empty item; {FORMS}"),
                Refusal::TooLong => {
                    write!(formatter, "`")?;
                    for character in text.chars().take(MAX_ITEM_TEXT) {
                        write!(formatter, "{character}")?;
                    }
                    write!(formatter, "…` is too long to be an item; {FORMS}")
                }
                Refusal::TooMany => write!(formatter, "more than {MAX_ITEMS} items"),
                Refusal::NotAnItem => quoted(formatter, &"is not an item"),
                Refusal::MappedAddress => quoted(formatter, &"is an IPv4 address written as IPv6: write it as IPv4"),
                Refusal::PublicAddress => {
                    quoted(formatter, &"is a public address: the flag allows only loopback and local addresses")
                }
                Refusal::RangeAddress => quoted(formatter, &"is not a range: its address is not an IP address"),
                Refusal::PrefixLength { width } => {
                    quoted(formatter, &format_args!("has no prefix length of 0 to {width}"))
                }
                Refusal::MappedRange => {
                    quoted(formatter, &"is a range of IPv4 addresses written as IPv6: write it as IPv4")
                }
                Refusal::NotNetworkAddress { network, prefix } => quoted(
                    formatter,
                    &format_args!("does not start at its network's address: write {network}/{prefix}"),
                ),
                Refusal::PublicRange => {
                    quoted(formatter, &"includes public addresses: the flag allows only loopback and local addresses")
                }
            }
        }
    }

    impl Display for ListError<'_> {
        /// The message REQ-7473 asks for: the flag, the item quoted, why,
        /// and the forms allowed.
        fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
            write!(formatter, "{FLAG}: {}", self.why())
        }
    }

    impl core::error::Error for ListError<'_> {}

    impl Display for Item {
        /// The item as the flag writes it, which [`AllowList::parse`]
        /// reads back as this item.
        fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
            match self {
                Self::All => formatter.write_str(ALL),
                Self::Localhost => formatter.write_str(LOCALHOST),
                Self::Address(address) => write!(formatter, "{address}"),
                Self::Range(network, prefix) => write!(formatter, "{network}/{prefix}"),
            }
        }
    }

    impl Display for AllowList {
        /// The flag with its list, `--allow-local-ips=LIST`, which a program
        /// starts a helper with and [`AllowList::parse`] reads back, after
        /// the `=`, as this list.
        fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
            write!(formatter, "{FLAG}=")?;
            for (place, item) in self.items().iter().enumerate() {
                if place > 0 {
                    write!(formatter, "{SEPARATOR}")?;
                }
                write!(formatter, "{item}")?;
            }
            Ok(())
        }
    }
}
