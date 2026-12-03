//! A host before any lookup (the browser's REQ-7478, DEC-7467 item 3):
//! an address written out, judged as that address and never given to the
//! resolver; a name to give the system resolver; or a name refused before
//! any lookup is made, so that a page never causes multicast DNS, LLMNR or
//! `NetBIOS` traffic on the local network. The same for a direct connection
//! and for one through a proxy (DEC-637 version 4 item 1).

use core::net::IpAddr;

use crate::list::AllowList;
use crate::literal::{parse_ip, parse_ipv6};

/// The name of this computer (RFC 6761 section 6.3).
pub const LOCALHOST_NAME: &str = "localhost";

/// The suffix of every name under this computer's own (RFC 6761 section
/// 6.3: `localhost` and every name under it are this computer's).
pub const LOCALHOST_SUFFIX: &str = ".localhost";

/// Name suffixes that name this computer or a local network, compared
/// without regard to case: DEC-7467's list joined with those the engine
/// refused through a proxy (decision E.113, REQ-3696), the wider list
/// being the more secure option (DEC-7465):
/// - `.localhost`: this computer (RFC 6761 section 6.3);
/// - `.local`: multicast DNS on the local link (RFC 6762 section 3);
/// - `.internal`: reserved for private use (ICANN, 2024);
/// - `.home.arpa`: residential networks (RFC 8375);
/// - `.lan`, `.corp`, `.intranet`, `.private`: in common private use,
///   never delegated (RFC 6762 appendix G);
/// - `.localdomain`: the local domain many systems give themselves.
pub const LOCAL_NAME_SUFFIXES: [&str; 9] =
    [LOCALHOST_SUFFIX, ".local", ".internal", ".home.arpa", ".lan", ".corp", ".intranet", ".private", ".localdomain"];

/// The longest name, without its final dot (RFC 1035 section 2.3.4).
pub const MAX_NAME_BYTES: usize = 253;
/// The longest label (RFC 1035 section 2.3.4).
pub const MAX_LABEL_BYTES: usize = 63;

/// Why a host was refused before any lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NameRefusal {
    /// Not a DNS name: a byte other than an ASCII letter, digit, hyphen or
    /// dot, an empty label, a label longer than [`MAX_LABEL_BYTES`] or a
    /// name longer than [`MAX_NAME_BYTES`].
    NotAName,
    /// A name the system's numeric parser would read as an address with
    /// no lookup (`inet_aton`'s `127.1`, `0x7f.0.0.1`, `2130706433`): its
    /// last label begins with a digit.
    Numeric,
    /// A local name ([`is_local_name`]), refused without `--allow-local-ips`.
    Local,
    /// `localhost` or a name under it whose answer holds an address that
    /// is not this computer's ([`judge_answer`]): refused after the
    /// lookup, whole, whatever the list allows (the security review of 3
    /// December 2026, finding P09-2).
    NotLoopback,
}

/// What a host is, before any lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostCheck {
    /// An address written out: judge it by the rule; it is never given to
    /// the resolver.
    Address(IpAddr),
    /// A name the system resolver may be asked for; every address it
    /// gives is then judged by the rule.
    Resolve,
    /// Refused before any lookup.
    Refused(NameRefusal),
}

/// What `host` is before any lookup (REQ-7478), with one final dot
/// removed and letter case ignored:
/// 1. an IPv4 address in dotted decimal, or an IPv6 address with or
///    without brackets, is that address;
/// 2. a host that is not a DNS name is refused;
/// 3. a name whose last label begins with a digit is refused as numeric;
/// 4. a local name is refused unless the flag was given (`flag` is
///    `Some`), and is then resolved like any other, its answer judged by
///    [`judge_answer`] as well as by the rule;
/// 5. anything else is resolved.
#[must_use]
pub fn judge_host(host: &str, flag: Option<&AllowList>) -> HostCheck {
    let host = host.strip_suffix('.').unwrap_or(host);
    if let Some(address) = literal(host) {
        return HostCheck::Address(address);
    }
    if !is_dns_name(host) {
        return HostCheck::Refused(NameRefusal::NotAName);
    }
    // The last label's first byte, found without `str::rsplit`, whose
    // reverse search carries a panic path (REQ-GEN-019).
    let last_label = host.bytes().rposition(|byte| byte == b'.').map_or(0, |dot| dot.saturating_add(1));
    if host.as_bytes().get(last_label).is_some_and(u8::is_ascii_digit) {
        return HostCheck::Refused(NameRefusal::Numeric);
    }
    if flag.is_none() && is_local_name(host) {
        return HostCheck::Refused(NameRefusal::Local);
    }
    HostCheck::Resolve
}

/// Whether the answer `addresses` the resolver gave for `host` may stand,
/// by the name alone: the answer for `localhost` or a name under it, with
/// one final dot removed and letter case ignored, must hold loopback
/// addresses only (127.0.0.0/8 or `::1`, an IPv4 address embedded in IPv6
/// unwrapped), or it is refused whole. Any other name's answer stands
/// here and is judged by the rule alone. An empty answer stands: the
/// caller already fails a name with no address.
///
/// Why (finding P09-2): a caller that takes such a name for this computer
/// by its name, as the browser does when it gives a channel at
/// `x.localhost` the loopback address space and counts it a secure
/// context, is right only if the name never leads anywhere else. RFC 6761
/// section 6.3 lets an application answer these names with loopback
/// addresses alone; a resolver that answers one with another address is
/// not believed. Every caller that looks a name up after
/// [`judge_host`] said [`HostCheck::Resolve`] asks this of the answer
/// before any address of it is used.
///
/// # Errors
/// [`NameRefusal::NotLoopback`] when the name is this computer's and an
/// address of its answer is not.
pub fn judge_answer(host: &str, addresses: impl IntoIterator<Item = IpAddr>) -> Result<(), NameRefusal> {
    if is_localhost_name(host) && !addresses.into_iter().all(|address| address.to_canonical().is_loopback()) {
        return Err(NameRefusal::NotLoopback);
    }
    Ok(())
}

/// Whether `name`, with one final dot removed and letter case ignored, is
/// this computer's own: `localhost` or a name under it (RFC 6761 section
/// 6.3).
#[must_use]
pub fn is_localhost_name(name: &str) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    name.eq_ignore_ascii_case(LOCALHOST_NAME) || ends_with_ignoring_case(name, LOCALHOST_SUFFIX)
}

/// Whether `name` ends with `suffix`, letter case ignored.
fn ends_with_ignoring_case(name: &str, suffix: &str) -> bool {
    name.len()
        .checked_sub(suffix.len())
        .and_then(|start| name.get(start..))
        .is_some_and(|end| end.eq_ignore_ascii_case(suffix))
}

/// The address `host` writes out, if it is one: dotted-decimal IPv4 (the
/// strict reading, which takes no other form), or IPv6 with or without
/// brackets and with no zone.
fn literal(host: &str) -> Option<IpAddr> {
    if let Some(inner) = host.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
        return parse_ipv6(inner.as_bytes()).map(IpAddr::V6);
    }
    parse_ip(host.as_bytes())
}

/// Whether `name` is a DNS name: labels of 1 to [`MAX_LABEL_BYTES`] ASCII
/// letters, digits and hyphens, joined by dots, at most [`MAX_NAME_BYTES`]
/// in all.
fn is_dns_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_BYTES
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= MAX_LABEL_BYTES
                && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

/// Whether `name`, without its final dot, is a local name: `localhost`, a
/// name of one label, which a local resolver completes with its own domain
/// or asks the local link for, or a name under one of
/// [`LOCAL_NAME_SUFFIXES`] or that suffix's own name (`home.arpa`, the
/// one of two labels, is reserved itself, RFC 8375 section 7).
#[must_use]
pub fn is_local_name(name: &str) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    let ends_with = |suffix: &str| {
        ends_with_ignoring_case(name, suffix)
            || suffix.strip_prefix('.').is_some_and(|bare| name.eq_ignore_ascii_case(bare))
    };
    name.eq_ignore_ascii_case(LOCALHOST_NAME)
        || !name.contains('.')
        || LOCAL_NAME_SUFFIXES.iter().any(|suffix| ends_with(suffix))
}

#[cfg(test)]
mod tests;
