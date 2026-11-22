//! A client's connection over the operating system's sockets, for the
//! programs that hold their own network port: `neottx`'s fetcher, the
//! qrkeyboard client and the browser's fetcher.
//!
//! - [`Connection`]: an open connection's reader thread, which blocks on
//!   the socket and wakes its owner when bytes arrive; the bytes it read,
//!   taken plain or through TLS; and the blocking writes;
//! - [`client_config`], [`mozilla_roots`] and [`start_tls`]: Transport
//!   Layer Security as every connection has it;
//! - [`Connector`]: the one way to the network, which every caller passes
//!   (REQ-7488), and [`SystemConnector`], the engine's own, which holds to
//!   the one local access rule, resolves through the system resolver,
//!   checks the address reached and asks a proxy for the checked address
//!   (DEC-637 version 4); [`through_proxy`] for a connector that opens the
//!   proxy's socket itself;
//! - [`quic`]: an HTTP/3 connection over QUIC, shared by its owners, on
//!   which each opens a WebSocket as a stream (REQ-6985). Never through a
//!   proxy: a program with one configured asks for no QUIC connection.
//!
//! Which addresses a program may reach is the connector's: the engine's
//! holds to the one rule with the list its program gives, and the browser
//! passes its gateway. Not here is the browser's opening of a connection, which runs under one
//! deadline on a thread that closing can shut, nor its writer thread, which
//! keeps a socket the network does not drain from holding up its loop
//! (DEC-1906 says why those stay in the fetcher).
//!
//! Everything a peer sends is untrusted: what a connection holds in memory
//! is bounded by the reads it may be ahead, and nothing here panics on
//! input.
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

mod connection;
pub mod quic;
mod reach;
mod tls;

pub use connection::{Connection, SOCKET_READ, write_records};
pub use reach::{
    CONNECT_TIMEOUT, Connector, LocalAttempt, LocalLog, LocalRefusal, MAX_ATTEMPTS, Purpose, ReachError, Reached,
    SystemConnector, through_proxy, web_address,
};
pub use tls::{TlsFailure, client_config, mozilla_roots, start_tls};

#[cfg(test)]
mod tests;
