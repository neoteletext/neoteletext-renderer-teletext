//! Local access for the agent and the zxnet live feed (REQ-SEC-006,
//! REQ-7487): the one rule of `neoteletext-local-access`, asked before a
//! connection is made and again of the address it reached. The agent and
//! the feed connect for a channel's own files, which no page asks for, so
//! DEC-7315's page rules do not apply and only the flag and its list
//! decide (the browser's REQ-7475 item 4).
//!
//! The same holds through a proxy (DEC-637 version 4): the caller's
//! connector resolves the destination here, checks it, asks the proxy for
//! the checked address and reports that address as the one reached, so
//! the agent's own check of it is a second layer, never a check of the
//! proxy.

use neoteletext_local_access::{AllowList, HostCheck, decide, judge_host};

use crate::url::IpAddress;

/// Whether a connection to `host` is refused before anything is sent:
/// an address written out that the rule refuses, or a name refused before
/// any lookup (a local name without the flag, a numeric name, or no name
/// at all; DEC-7467 item 3). `local` is the list `--allow-local-ips` gave,
/// none without it.
#[must_use]
pub fn refused_before_connecting(host: &str, local: Option<&AllowList>) -> bool {
    match judge_host(host, local) {
        HostCheck::Address(address) => !decide(local, None, address).is_reached(),
        HostCheck::Resolve => false,
        HostCheck::Refused(_) => true,
    }
}

/// Whether the address a connection reached is refused (REQ-4965,
/// DEC-7467 item 3): checked on every connection, so a name that answered
/// with a public address and then a local one gains nothing.
#[must_use]
pub fn reached_refused(peer: IpAddress, local: Option<&AllowList>) -> bool {
    !decide(local, None, peer.into()).is_reached()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DEC-7467 item 3 for page loads: a local name is refused before any
    /// lookup without the flag and given to the resolver with it; an
    /// address written out is judged by the list.
    #[test]
    fn names_and_addresses_before_connecting() {
        let localhost = AllowList::parse(["localhost"]).ok();
        for host in ["printer.local", "router", "localhost", "127.1", "10.0.0.1", "[::1]", "nas.lan."] {
            assert!(refused_before_connecting(host, None), "{host}");
        }
        assert!(!refused_before_connecting("news.example", None));
        assert!(!refused_before_connecting("93.184.216.34", None));
        assert!(!refused_before_connecting("printer.local", localhost.as_ref()));
        assert!(!refused_before_connecting("127.0.0.1", localhost.as_ref()));
        assert!(refused_before_connecting("10.0.0.1", localhost.as_ref()));
        assert!(refused_before_connecting("127.1", localhost.as_ref()), "numeric with the flag too");
        assert!(reached_refused(IpAddress::V4([192, 168, 1, 1]), localhost.as_ref()));
        assert!(!reached_refused(IpAddress::V4([127, 0, 0, 1]), localhost.as_ref()));
        assert!(!reached_refused(IpAddress::V4([8, 8, 8, 8]), None));
    }
}
