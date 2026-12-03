//! Reaching a host: the connector every connection of this crate and its
//! callers is made through (REQ-7488, the browser's DEC-7470 items 1 and
//! 3), and the engine's own, [`SystemConnector`].
//!
//! A [`Connector`] is given a host, a port and what the connection is
//! for, and gives back a socket already connected, with the address it
//! reached; nothing in this crate resolves a name or opens an outgoing
//! socket any other way. The engine's programs pass a [`SystemConnector`];
//! the browser passes its gateway, and later its broker, which makes the
//! connection outside the asking process and hands the socket over.
//!
//! [`SystemConnector`] holds to the one local access rule
//! (`neoteletext-local-access`, REQ-7487) at every step, as the browser's
//! gateway does: a local, numeric or malformed name is refused before any
//! lookup (DEC-7467 item 3); the system resolver is asked (DEC-7467 item
//! 1); the answer for `localhost` or a name under it is refused whole
//! unless every address of it is a loopback address (finding P09-2 of the
//! security review of 3 December 2026); an answer holding any address the
//! rule refuses is refused whole (REQ-7480); the address the socket reached is checked again; and
//! through a proxy the destination is resolved and checked here and the
//! proxy is asked for the checked address, the name kept for TLS and the
//! `Host` header, while the proxy's own address and port are reached
//! without the list, for the proxy connection only (DEC-637 version 4).

use neoteletext_local_access::{Access, AllowList, HostCheck, NameRefusal, decide, judge_answer, judge_host};
use neoteletext_web::consts::DEFAULT_CONNECT_TIMEOUT_US;
use neoteletext_web::proxy::{Proxy, ProxyKind, TunnelError, tunnel};
use neoteletext_web::url::IpAddress;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

/// Time allowed to connect and to complete the TLS handshake; a write and
/// a read of the proxy's answer are held to it too.
pub const CONNECT_TIMEOUT: Duration = Duration::from_micros(DEFAULT_CONNECT_TIMEOUT_US);

/// The most addresses of one answer tried in turn, each within
/// [`CONNECT_TIMEOUT`]: an answer's IPv6 and IPv4 addresses and a spare of
/// each, so that a host with one family broken is still reached, while a
/// long answer cannot hold a connection open for many limits.
pub const MAX_ATTEMPTS: usize = 4;

/// What a connection is for, which a connector may log and judge by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// A channel's or a service's files: pages, the descriptor, the
    /// contents, a font.
    PageLoad,
    /// The push connection of a service or channel, by WebSocket or
    /// HTTP/3.
    Push,
    /// The zxnet live feed.
    LiveFeed,
    /// The phone keyboard's relay.
    Keyboard,
}

/// Why a connection was refused by the local access rule, before or after
/// connecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocalRefusal {
    /// The name was refused before any lookup, or by its answer
    /// ([`NameRefusal::NotLoopback`]).
    Name(NameRefusal),
    /// An address of the answer, or the address written out, is refused,
    /// with the rule's outcome.
    Address(IpAddr, Access),
    /// The address the socket reached is not the one asked for, or is
    /// refused.
    Reached(SocketAddr),
}

/// Why a socket could not be opened: each names what the user knows the
/// host or the proxy as, which the message repeats.
#[derive(Debug)]
pub enum ReachError {
    /// The local access rule refused it (REQ-SEC-006).
    Refused {
        /// The host.
        host: String,
        /// Why.
        refusal: LocalRefusal,
    },
    /// The name did not resolve: the system's resolver failed.
    Resolve {
        /// The name.
        host: String,
        /// What the resolver said.
        error: std::io::Error,
    },
    /// The name resolved to no address at all.
    NoAddress {
        /// The name.
        host: String,
    },
    /// The connection was refused or did not complete within
    /// [`CONNECT_TIMEOUT`].
    Connect {
        /// What the user knows the target as.
        name: String,
        /// What the system said.
        error: std::io::Error,
    },
    /// The socket's read and write limits could not be set.
    Limits(std::io::Error),
    /// The proxy refused the tunnel to the host, broke its protocol, or
    /// its connection failed.
    Tunnel {
        /// The host the tunnel was to reach.
        host: String,
        /// Why.
        error: TunnelError,
    },
    /// UDP was asked for through a proxy, which carries none: a program
    /// with a proxy asks for no HTTP/3 connection (REQ-6982).
    NoUdpThroughProxy {
        /// The host.
        host: String,
    },
}

impl core::fmt::Display for ReachError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Refused { host, refusal } => match refusal {
                LocalRefusal::Name(NameRefusal::Local) => {
                    write!(formatter, "{host}: a local name, refused before any lookup (REQ-SEC-006)")
                }
                LocalRefusal::Name(NameRefusal::Numeric) => {
                    write!(formatter, "{host}: an address in a form that is not dotted decimal")
                }
                LocalRefusal::Name(NameRefusal::NotAName) => write!(formatter, "{host}: not a host name"),
                LocalRefusal::Name(NameRefusal::NotLoopback) => {
                    write!(formatter, "{host}: a name of this computer that resolved to an address elsewhere")
                }
                LocalRefusal::Address(address, _) => {
                    write!(formatter, "{host}: {address} is on this computer or the local network (REQ-SEC-006)")
                }
                LocalRefusal::Reached(address) => {
                    write!(formatter, "{host}: the connection reached {address}, which is refused (REQ-SEC-006)")
                }
            },
            Self::Resolve { host, error } => write!(formatter, "{host}: {error}"),
            Self::NoAddress { host } => write!(formatter, "{host}: no address"),
            Self::Connect { name, error } => write!(formatter, "{name}: {error}"),
            Self::Limits(error) => write!(formatter, "{error}"),
            Self::Tunnel { host, error } => write!(formatter, "the proxy refused the connection to {host}: {error}"),
            Self::NoUdpThroughProxy { host } => write!(formatter, "{host}: no UDP through a proxy"),
        }
    }
}

impl core::error::Error for ReachError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Resolve { error, .. } | Self::Connect { error, .. } | Self::Limits(error) => Some(error),
            Self::Refused { .. } | Self::NoAddress { .. } | Self::NoUdpThroughProxy { .. } => None,
            Self::Tunnel { error, .. } => Some(error),
        }
    }
}

/// A TCP connection a connector opened.
#[derive(Debug)]
pub struct Reached {
    /// The socket, its reads and writes held to [`CONNECT_TIMEOUT`].
    pub socket: TcpStream,
    /// The host's address it reached: through a proxy, the destination's
    /// checked address the proxy was asked for, never the proxy's
    /// (REQ-3695 item 2).
    pub peer: SocketAddr,
    /// The host's first bytes, read with the proxy's answer: they come
    /// before anything read from `socket` next. None without a proxy.
    pub early: Vec<u8>,
}

/// The one way this crate and its callers reach the network (REQ-7488 item
/// 1): a connected socket for a host and port, or why not. It is shaped
/// so that the browser's broker client implements it directly.
pub trait Connector: Send + Sync {
    /// A TCP connection to `host` and `port`, directly or through the
    /// connector's proxy, checked by its rule.
    ///
    /// # Errors
    /// The rule's refusal, or the resolver's, the connection's or the
    /// proxy's failure.
    fn connect_tcp(&self, host: &str, port: u16, purpose: Purpose) -> Result<Reached, ReachError>;

    /// A UDP socket bound to an ephemeral port of this computer and
    /// connected to the checked address of `host` and `port`, which it
    /// gives with the socket.
    ///
    /// # Errors
    /// The rule's refusal, the resolver's failure, the socket's, or
    /// [`ReachError::NoUdpThroughProxy`].
    fn connect_udp(&self, host: &str, port: u16, purpose: Purpose) -> Result<(UdpSocket, SocketAddr), ReachError>;
}

/// One request for this computer or the local network, allowed or
/// refused, or a name refused before lookup or by its answer, as [`SystemConnector`] tells
/// its log (the browser's DEC-7466 item 4). Nothing of the request's body
/// or headers is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalAttempt<'a> {
    /// The host asked for.
    pub host: &'a str,
    /// The port asked for.
    pub port: u16,
    /// What the connection is for.
    pub purpose: Purpose,
    /// The address judged, none for a name refused before lookup or by
    /// its answer.
    pub address: Option<IpAddr>,
    /// Allowed, or why not.
    pub outcome: Result<Access, NameRefusal>,
}

/// Where [`SystemConnector`] tells of each local attempt.
pub type LocalLog = Arc<dyn Fn(&LocalAttempt<'_>) + Send + Sync>;

/// A resolver a test puts in the system's place: the addresses it gives
/// a name and port, or its failure.
#[cfg(test)]
pub(crate) type StandInResolver = Arc<dyn Fn(&str, u16) -> std::io::Result<Vec<SocketAddr>> + Send + Sync>;

/// A proxy as configured: its kind, its name, and the one address and
/// port it was resolved to when configured, which alone are allowed, and
/// only for the proxy connection (DEC-637 version 4 item 3).
#[derive(Clone, Debug, PartialEq, Eq)]
struct ConfiguredProxy {
    kind: ProxyKind,
    name: String,
    address: SocketAddr,
}

/// The engine's own connector (REQ-7488 item 2): the system resolver, the
/// one local access rule and the list `--allow-local` gave, a proxy if one
/// is configured, and a log of every local attempt.
#[derive(Clone)]
pub struct SystemConnector {
    local: Option<AllowList>,
    proxy: Option<ConfiguredProxy>,
    log: Option<LocalLog>,
    /// In a test, the resolver asked in the system's place. No build but
    /// a test's has it: the system resolver is the only one a program is
    /// given (DEC-7467 item 1).
    #[cfg(test)]
    resolver: Option<StandInResolver>,
}

impl core::fmt::Debug for SystemConnector {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut debug = formatter.debug_struct("SystemConnector");
        debug.field("local", &self.local).field("proxy", &self.proxy).field("log", &self.log.is_some());
        #[cfg(test)]
        debug.field("resolver", &self.resolver.is_some());
        debug.finish()
    }
}

impl SystemConnector {
    /// A connector holding to `local` (none without the flag) and making
    /// every connection through `proxy` if one is given, whose name is
    /// resolved now, once: the address it gives is the one allowed.
    ///
    /// # Errors
    /// The proxy's name does not resolve, or resolves to no address.
    pub fn new(local: Option<&AllowList>, proxy: Option<&Proxy>) -> Result<Self, ReachError> {
        let proxy = proxy
            .map(|proxy| {
                let address = resolve(&proxy.host, proxy.port)?
                    .next()
                    .ok_or_else(|| ReachError::NoAddress { host: proxy.host.clone() })?;
                Ok::<_, ReachError>(ConfiguredProxy { kind: proxy.kind, name: proxy.host.clone(), address })
            })
            .transpose()?;
        Ok(Self {
            local: local.copied(),
            proxy,
            log: None,
            #[cfg(test)]
            resolver: None,
        })
    }

    /// The same connector, asking `resolver` in the system resolver's
    /// place for every destination's name: for a test of what the
    /// connector does with an answer the system would not give.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_resolver(mut self, resolver: StandInResolver) -> Self {
        self.resolver = Some(resolver);
        self
    }

    /// The resolver's answer for `host` and `port`: the system's, or in a
    /// test the stand-in's when one was given.
    #[cfg_attr(
        not(test),
        allow(
            clippy::unused_self,
            reason = "the connector's stand-in resolver, which only a test build holds, is read here"
        )
    )]
    fn resolved(&self, host: &str, port: u16) -> Result<Vec<SocketAddr>, ReachError> {
        #[cfg(test)]
        if let Some(resolver) = &self.resolver {
            return resolver(host, port).map_err(|error| ReachError::Resolve { host: host.to_owned(), error });
        }
        resolve(host, port).map(Iterator::collect)
    }

    /// The same connector, telling `log` of every local attempt.
    #[must_use]
    pub fn with_log(mut self, log: LocalLog) -> Self {
        self.log = Some(log);
        self
    }

    /// The proxy's address as resolved, the one address allowed as the
    /// proxy.
    #[must_use]
    pub fn proxy_address(&self) -> Option<SocketAddr> {
        self.proxy.as_ref().map(|proxy| proxy.address)
    }

    fn tell(&self, attempt: &LocalAttempt<'_>) {
        if let Some(log) = &self.log {
            log(attempt);
        }
    }

    /// The addresses `host` and `port` may be connected to, in the
    /// resolver's order: the address written out, or every address the
    /// name resolves to, each allowed by the rule; refused whole when any
    /// is not (REQ-7480), and when the name is this computer's and any is
    /// not a loopback address (finding P09-2).
    fn checked(&self, host: &str, port: u16, purpose: Purpose) -> Result<Vec<SocketAddr>, ReachError> {
        let refused = |refusal| ReachError::Refused { host: host.to_owned(), refusal };
        let candidates: Vec<SocketAddr> = match judge_host(host, self.local.as_ref()) {
            HostCheck::Refused(why) => {
                self.tell(&LocalAttempt { host, port, purpose, address: None, outcome: Err(why) });
                return Err(refused(LocalRefusal::Name(why)));
            }
            HostCheck::Address(address) => vec![SocketAddr::new(address, port)],
            HostCheck::Resolve => {
                let answer = self.resolved(host, port)?;
                // `localhost` and the names under it are taken for this
                // computer by their name, so an answer that leads
                // elsewhere is refused whole, before any address of it is
                // judged or connected to.
                if let Err(why) = judge_answer(host, answer.iter().map(SocketAddr::ip)) {
                    self.tell(&LocalAttempt { host, port, purpose, address: None, outcome: Err(why) });
                    return Err(refused(LocalRefusal::Name(why)));
                }
                answer
            }
        };
        if candidates.is_empty() {
            return Err(ReachError::NoAddress { host: host.to_owned() });
        }
        let mut first_refusal = None;
        for candidate in &candidates {
            let access = decide(self.local.as_ref(), None, candidate.ip());
            if access.is_local_request() {
                self.tell(&LocalAttempt { host, port, purpose, address: Some(candidate.ip()), outcome: Ok(access) });
            }
            if !access.is_reached() && first_refusal.is_none() {
                first_refusal = Some(LocalRefusal::Address(candidate.ip(), access));
            }
        }
        if let Some(refusal) = first_refusal {
            return Err(refused(refusal));
        }
        Ok(candidates)
    }

    /// Whether `reached` is what was asked for and is allowed (REQ-7480).
    fn check_reached(&self, host: &str, asked: SocketAddr, reached: SocketAddr) -> Result<(), ReachError> {
        let same = reached.ip().to_canonical() == asked.ip().to_canonical() && reached.port() == asked.port();
        if same && decide(self.local.as_ref(), None, reached.ip()).is_reached() {
            Ok(())
        } else {
            Err(ReachError::Refused { host: host.to_owned(), refusal: LocalRefusal::Reached(reached) })
        }
    }
}

impl Connector for SystemConnector {
    fn connect_tcp(&self, host: &str, port: u16, purpose: Purpose) -> Result<Reached, ReachError> {
        let candidates = self.checked(host, port, purpose)?;
        if let Some(proxy) = &self.proxy {
            // The first checked address is the one asked of the proxy;
            // the proxy's own address is reached without the list, as the
            // proxy only (DEC-637 version 4 items 2 and 3).
            let destination = *candidates.first().ok_or_else(|| ReachError::NoAddress { host: host.to_owned() })?;
            let mut socket = connect_within_limit(&proxy.address, &proxy.name)?;
            let reached =
                socket.peer_addr().map_err(|error| ReachError::Connect { name: proxy.name.clone(), error })?;
            if reached != proxy.address {
                return Err(ReachError::Refused { host: proxy.name.clone(), refusal: LocalRefusal::Reached(reached) });
            }
            let early = through_proxy(&mut socket, proxy.kind, destination)
                .map_err(|error| ReachError::Tunnel { host: host.to_owned(), error })?;
            return Ok(Reached { socket, peer: destination, early });
        }
        let mut last = None;
        for candidate in candidates.iter().take(MAX_ATTEMPTS) {
            match connect_within_limit(candidate, host) {
                Ok(socket) => {
                    let reached =
                        socket.peer_addr().map_err(|error| ReachError::Connect { name: host.to_owned(), error })?;
                    self.check_reached(host, *candidate, reached)?;
                    return Ok(Reached { socket, peer: reached, early: Vec::new() });
                }
                Err(error) => last = Some(error),
            }
        }
        Err(last.unwrap_or_else(|| ReachError::NoAddress { host: host.to_owned() }))
    }

    fn connect_udp(&self, host: &str, port: u16, purpose: Purpose) -> Result<(UdpSocket, SocketAddr), ReachError> {
        if self.proxy.is_some() {
            return Err(ReachError::NoUdpThroughProxy { host: host.to_owned() });
        }
        let candidates = self.checked(host, port, purpose)?;
        let peer = *candidates.first().ok_or_else(|| ReachError::NoAddress { host: host.to_owned() })?;
        let socket = bound_udp(peer).map_err(|error| ReachError::Connect { name: host.to_owned(), error })?;
        // The kernel then passes on datagrams from this peer alone.
        #[allow(
            clippy::disallowed_methods,
            reason = "the system connector is the engine's one place that opens an outgoing socket (REQ-7488 item 3)"
        )]
        let connected = socket.connect(peer);
        connected.map_err(|error| ReachError::Connect { name: host.to_owned(), error })?;
        let reached = socket.peer_addr().map_err(|error| ReachError::Connect { name: host.to_owned(), error })?;
        self.check_reached(host, peer, reached)?;
        Ok((socket, reached))
    }
}

/// Asks the proxy at the other end of `socket` for a tunnel to the checked
/// `destination`, written as its address (`CONNECT 203.0.113.7:443`, SOCKS5
/// address types 1 and 4), never a name, so that the proxy resolves
/// nothing (DEC-637 version 4 item 2, REQ-521). For a connector, such as
/// the browser's broker client, that opens the proxy's socket itself. The
/// bytes returned are the host's first, read with the proxy's answer.
///
/// # Errors
/// The proxy's refusal or broken answer, or the socket's failure.
pub fn through_proxy(socket: &mut TcpStream, kind: ProxyKind, destination: SocketAddr) -> Result<Vec<u8>, TunnelError> {
    tunnel(socket, kind, destination)
}

/// The system resolver's answer for `host` and `port` (DEC-7467 item 1).
fn resolve(host: &str, port: u16) -> Result<std::vec::IntoIter<SocketAddr>, ReachError> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the system connector is the engine's one place that asks the resolver (REQ-7488 item 3)"
    )]
    let answer = (host, port).to_socket_addrs();
    answer.map_err(|error| ReachError::Resolve { host: host.to_owned(), error })
}

/// A UDP socket bound to an ephemeral port of this computer, of
/// `peer`'s family.
fn bound_udp(peer: SocketAddr) -> std::io::Result<UdpSocket> {
    let local: SocketAddr = match peer {
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    #[allow(
        clippy::disallowed_methods,
        reason = "the system connector is the engine's one place that opens an outgoing socket (REQ-7488 item 3)"
    )]
    let socket = UdpSocket::bind(local);
    socket
}

/// A socket to `target`, whose reads and writes are held to
/// [`CONNECT_TIMEOUT`]. `name` is what the user knows the target as.
fn connect_within_limit(target: &SocketAddr, name: &str) -> Result<TcpStream, ReachError> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the system connector is the engine's one place that opens an outgoing socket (REQ-7488 item 3)"
    )]
    let socket = TcpStream::connect_timeout(target, CONNECT_TIMEOUT);
    let socket = socket.map_err(|error| ReachError::Connect { name: name.to_owned(), error })?;
    socket.set_read_timeout(Some(CONNECT_TIMEOUT)).map_err(ReachError::Limits)?;
    socket.set_write_timeout(Some(CONNECT_TIMEOUT)).map_err(ReachError::Limits)?;
    Ok(socket)
}

/// The address the operating system gave, as the engine writes one.
#[must_use]
pub fn web_address(address: IpAddr) -> IpAddress {
    IpAddress::from(address)
}
