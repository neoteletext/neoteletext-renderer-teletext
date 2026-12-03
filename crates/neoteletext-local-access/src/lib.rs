//! The one local access rule: whether a connection may reach this
//! computer or the local network, decided once here for the engine's own
//! programs and for the browser (the browser's DEC-7470 item 2, REQ-7487).
//!
//! - [`space`]: the address space of an address, loopback, local or
//!   public, by one table of ranges, with every embedded IPv4 address
//!   unwrapped (DEC-7467 item 3, neoteletext-common's DEC-7315 item 5, the
//!   engine's REQ-SEC-006 and decision E.115).
//! - [`name`]: what a host is before any lookup: an address written out, a
//!   name to give the system resolver, or a name refused before lookup
//!   because it is local, numeric or not a name (DEC-7467 item 3); and,
//!   after a lookup, whether the answer for `localhost` or a name under it
//!   holds loopback addresses alone (finding P09-2 of the security review
//!   of 3 December 2026).
//! - [`literal`]: an address written out, read strictly and exactly as
//!   the standard library reads it, but with no panic path (REQ-GEN-019).
//! - [`list`]: the list `--allow-local-ips` gives (`all`, `localhost`,
//!   single addresses and CIDR ranges), read with every refusal of
//!   DEC-7466 item 2, and whether it allows an address.
//! - [`mod@decide`]: the decision in DEC-7466's order: a public address is
//!   reached; otherwise without the flag nothing is; otherwise what the
//!   list does not name is refused; otherwise DEC-7315's page rules judge
//!   it. It returns the outcome, which the callers log (DEC-7466 item 4).
//!
//! The crate is `no_std`, allocates nothing and has no dependency. The
//! addresses are `core::net`'s, which are the standard library's own, so
//! a caller passes what its sockets give. The messages of a refused list
//! item need `core::fmt` and are behind the feature `messages`
//! (REQ-GEN-016).
//!
//! What is not here: resolving, connecting and logging, which are the
//! callers' (the engine's connector in `neoteletext-transport`, the
//! browser's gateway and broker), and the proxy's own address, which is
//! allowed by being configured and only for proxy connections (DEC-637
//! version 4 item 3), a check of equality the connector makes.
#![no_std]
// REQ-SEC-015: only the C interface crate may contain unsafe code.
#![forbid(unsafe_code)]
// REQ-SEC-003: everything here reads untrusted input.
#![deny(
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

#[cfg(test)]
extern crate std;

pub mod decide;
pub mod list;
pub mod literal;
pub mod name;
pub mod space;

pub use decide::{Access, Asker, decide};
pub use list::{AllowList, Item, ListError, Refusal};
pub use name::{HostCheck, NameRefusal, is_localhost_name, judge_answer, judge_host};
pub use space::{AddressSpace, space_of};

#[cfg(test)]
mod tests;
