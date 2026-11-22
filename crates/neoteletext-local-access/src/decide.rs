//! The one decision (the browser's REQ-7475, DEC-7466 items 1, 2 and 5),
//! made for every address a name resolved to and again for the address a
//! connection reached, in this order and no other:
//! 1. a public address is reached;
//! 2. without `--allow-local-ips`, nothing else is (DEC-7466 item 1);
//! 3. an address the flag's list does not allow is refused;
//! 4. with no page asking (a program's own fetch of a channel's or a
//!    page's files, which like a top-level navigation is not gated by the
//!    page rules), what the list allows is reached;
//! 5. otherwise neoteletext-common's DEC-7315 item 6 judges it by the
//!    asking page's own space: a loopback or local page reaches it; a
//!    public page that is a secure context needs the viewer's permission,
//!    one for this computer and one for the local network; a public page
//!    that is not is refused without being asked about.
//!
//! The flag is a gate, not an override: an address the list allows is not
//! made public by it. The same rule holds for a direct connection and one
//! through a proxy (DEC-637 version 4 item 1), and for TCP and the UDP of
//! HTTP/3.

use core::net::IpAddr;

use crate::list::AllowList;
use crate::space::{AddressSpace, space_of};

/// The page asking for an address: the space of the address its page came
/// from (public for a page file opened from disk, DEC-7315 version 3 item
/// 4), and whether it is a secure context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Asker {
    /// The address space the page was loaded from.
    pub space: AddressSpace,
    /// Whether the page is a secure context: served over `https`, from
    /// this computer, or a page file opened from disk.
    pub secure: bool,
}

/// What a request to an address is given: the outcome the callers log
/// (DEC-7466 item 4) and act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Access {
    /// A public address: reached, and not a local access request.
    Public,
    /// A loopback or local address that may be reached.
    Allowed,
    /// The flag was not given: nothing local is reached.
    NoFlag,
    /// The flag's list does not allow the address.
    NotListed,
    /// A local-network address asked for by a public secure page: it needs
    /// the viewer's permission for devices on the local network, refused
    /// until a caller can ask (DEC-7315 item 7).
    NeedsLocalNetwork,
    /// A loopback address asked for by a public secure page: it needs the
    /// viewer's permission for this computer's own services, a permission
    /// of its own, refused likewise.
    NeedsThisDevice,
    /// Refused without asking: a public page that is not a secure context.
    Refused,
}

impl Access {
    /// Whether the connection may be made.
    #[must_use]
    pub const fn is_reached(self) -> bool {
        matches!(self, Self::Public | Self::Allowed)
    }

    /// Whether the address was loopback or local, so that the request is
    /// one the callers log, allowed or refused.
    #[must_use]
    pub const fn is_local_request(self) -> bool {
        !matches!(self, Self::Public)
    }
}

/// The decision for `target`, asked for by `asker` or, with none, by the
/// program's own fetch, when the flag gave `flag` (none without it).
#[must_use]
pub fn decide(flag: Option<&AllowList>, asker: Option<Asker>, target: IpAddr) -> Access {
    let target = target.to_canonical();
    let space = space_of(target);
    if space == AddressSpace::Public {
        return Access::Public;
    }
    let Some(flag) = flag else { return Access::NoFlag };
    if !flag.allows(target) {
        return Access::NotListed;
    }
    let Some(asker) = asker else { return Access::Allowed };
    if asker.space != AddressSpace::Public {
        return Access::Allowed;
    }
    match (space, asker.secure) {
        (_, false) => Access::Refused,
        (AddressSpace::Loopback, true) => Access::NeedsThisDevice,
        (AddressSpace::Local | AddressSpace::Public, true) => Access::NeedsLocalNetwork,
    }
}
