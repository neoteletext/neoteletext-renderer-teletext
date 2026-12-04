//! The blocking proxy handshake over any `std::io` stream (REQ-WEB-032):
//! the one place this crate waits on a stream, for a port with the
//! standard library.

use super::connect::{read_connect_reply, write_connect};
use super::socks::{
    SOCKS_GREETING, SOCKS_MAX_NAME, SOCKS_MAX_REPLY, read_socks_choice, read_socks_reply, socks_reply_length,
    write_socks_connect,
};
use super::{ProxyError, ProxyKind, parse_proxy};
use crate::http::HeadCollector;

/// A proxy a port keeps: [`ProxyAddress`](super::ProxyAddress) owned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proxy {
    /// HTTP or SOCKS5.
    pub kind: ProxyKind,
    /// Its host.
    pub host: std::string::String,
    /// Its port.
    pub port: u16,
}

impl Proxy {
    /// Reads `http://host:port` or `socks5://host:port` ([`parse_proxy`]).
    ///
    /// # Errors
    /// [`ProxyParseError::NotAProxy`] for any other form.
    pub fn parse(text: &str) -> Result<Self, ProxyParseError> {
        use std::borrow::ToOwned;
        parse_proxy(text)
            .map(|proxy| Self { kind: proxy.kind, host: proxy.host.to_owned(), port: proxy.port })
            .ok_or_else(|| ProxyParseError::NotAProxy(text.to_owned()))
    }

    /// Asks the proxy at the other end of `stream` for a tunnel to the
    /// checked `destination` ([`tunnel`]). The port opens the stream: this crate
    /// reaches no network (REQ-SEC-016). The bytes it returns are the first
    /// of the tunnel's, read with the proxy's answer: they come before
    /// anything read from `stream` next.
    ///
    /// # Errors
    /// [`TunnelError::Proxy`] when the proxy refuses or breaks its
    /// protocol, [`TunnelError::Io`] when the stream fails or times out.
    pub fn open_tunnel<S: std::io::Read + std::io::Write>(
        &self,
        stream: &mut S,
        destination: core::net::SocketAddr,
    ) -> Result<std::vec::Vec<u8>, TunnelError> {
        tunnel(stream, self.kind, destination)
    }
}

/// Why [`Proxy::parse`] refused its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyParseError {
    /// The text is not a proxy's address as [`parse_proxy`] reads one:
    /// `http://host:port` or `socks5://host:port`, with no path and no
    /// user name. Holds the text refused, which the message repeats.
    NotAProxy(std::string::String),
}

impl core::fmt::Display for ProxyParseError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotAProxy(text) => write!(formatter, "{text}: a proxy is http://host:port or socks5://host:port"),
        }
    }
}

// REQ-GEN-011: with the standard library, `core::fmt` is there anyway, so
// these need no feature.
impl core::error::Error for ProxyParseError {}

/// Why a blocking handshake failed.
#[derive(Debug)]
pub enum TunnelError {
    /// The proxy refused or broke its protocol.
    Proxy(ProxyError),
    /// The connection failed or timed out.
    Io(std::io::Error),
}

impl core::fmt::Display for TunnelError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Proxy(error) => write!(formatter, "the proxy refused or broke its protocol: {error:?}"),
            Self::Io(error) => write!(formatter, "the connection to the proxy failed: {error}"),
        }
    }
}

impl core::error::Error for TunnelError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Proxy(_) => None,
            Self::Io(error) => Some(error),
        }
    }
}

/// The longest answer to `CONNECT` read: the engine's default head limit.
const MAX_CONNECT_REPLY: usize = crate::consts::DEFAULT_HEADER_LIMIT;

/// Bytes read from the proxy at a time while its answer to `CONNECT` is
/// awaited: a whole answer of a common proxy in one read.
const CONNECT_READ: usize = 1024;

/// Asks the proxy at the other end of `stream` for a tunnel to the checked
/// `destination`, written as its address (`CONNECT 203.0.113.7:443`, SOCKS5
/// address types 1 and 4) and never as a name, so that the proxy resolves
/// nothing (DEC-637 version 4 item 2, REQ-521): the caller's connector
/// resolved the name and judged the address. Blocks within the stream's
/// own timeouts. On success the
/// stream reaches the host, and the bytes returned are the first of the
/// host's, read in the same reads as the proxy's answer (REQ-WEB-032):
/// the caller hands them on before anything it reads from `stream`. A
/// SOCKS5 answer is read to its exact length, so it returns none.
///
/// # Errors
/// The proxy's refusal or broken answer, or the stream's failure.
pub fn tunnel<S: std::io::Read + std::io::Write>(
    stream: &mut S,
    kind: ProxyKind,
    destination: core::net::SocketAddr,
) -> Result<std::vec::Vec<u8>, TunnelError> {
    use std::string::ToString;
    let host = destination.ip().to_string();
    let (host, port) = (host.as_str(), destination.port());
    let mut request = [0_u8; 4 + 1 + SOCKS_MAX_NAME + 2 + 32];
    match kind {
        ProxyKind::Http => {
            let length = write_connect(host, port, &mut request).map_err(TunnelError::Proxy)?;
            stream.write_all(request.get(..length).unwrap_or(&[])).map_err(TunnelError::Io)?;
            stream.flush().map_err(TunnelError::Io)?;
            let mut collector = HeadCollector::default();
            let mut head = std::vec![0_u8; MAX_CONNECT_REPLY];
            let mut chunk = [0_u8; CONNECT_READ];
            loop {
                let count = match stream.read(&mut chunk) {
                    Ok(0) => return Err(TunnelError::Io(std::io::ErrorKind::UnexpectedEof.into())),
                    Ok(count) => count,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(TunnelError::Io(error)),
                };
                let input = chunk.get(..count).unwrap_or(&[]);
                // The head reader bounds the answer to `MAX_CONNECT_REPLY`.
                if let Some(used) = read_connect_reply(&mut collector, &mut head, input).map_err(TunnelError::Proxy)? {
                    return Ok(input.get(used..).unwrap_or(&[]).to_vec());
                }
            }
        }
        ProxyKind::Socks5 => {
            stream.write_all(&SOCKS_GREETING).map_err(TunnelError::Io)?;
            stream.flush().map_err(TunnelError::Io)?;
            let mut choice = [0_u8; 2];
            stream.read_exact(&mut choice).map_err(TunnelError::Io)?;
            read_socks_choice(choice).map_err(TunnelError::Proxy)?;
            let length = write_socks_connect(host, port, &mut request).map_err(TunnelError::Proxy)?;
            stream.write_all(request.get(..length).unwrap_or(&[])).map_err(TunnelError::Io)?;
            stream.flush().map_err(TunnelError::Io)?;
            let mut reply = [0_u8; SOCKS_MAX_REPLY];
            let (start, rest) = reply.split_at_mut(5);
            stream.read_exact(start).map_err(TunnelError::Io)?;
            let start_bytes: [u8; 5] = start.try_into().map_err(|_| TunnelError::Proxy(ProxyError::Malformed))?;
            let total = socks_reply_length(start_bytes).map_err(TunnelError::Proxy)?;
            let rest = rest.get_mut(..total.saturating_sub(5)).ok_or(TunnelError::Proxy(ProxyError::Malformed))?;
            stream.read_exact(rest).map_err(TunnelError::Io)?;
            read_socks_reply(reply.get(..total).unwrap_or(&[])).map_err(TunnelError::Proxy)?;
            Ok(std::vec::Vec::new())
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good and indexing into data it built to a known size"
)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// A public destination, as a connector checked it.
    const PUBLIC_443: core::net::SocketAddr =
        core::net::SocketAddr::new(core::net::IpAddr::V4(core::net::Ipv4Addr::new(93, 184, 216, 34)), 443);
    const PUBLIC_80: core::net::SocketAddr =
        core::net::SocketAddr::new(core::net::IpAddr::V4(core::net::Ipv4Addr::new(93, 184, 216, 34)), 80);

    /// A stream whose reads give the answer in the pieces it was cut into,
    /// one piece a read, as a socket gives what has arrived.
    struct Arrivals {
        pieces: std::collections::VecDeque<Vec<u8>>,
        reads: usize,
        sent: Vec<u8>,
    }

    impl Arrivals {
        fn new(pieces: &[&[u8]]) -> Self {
            Self { pieces: pieces.iter().map(|piece| piece.to_vec()).collect(), reads: 0, sent: Vec::new() }
        }
    }

    impl std::io::Read for Arrivals {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.reads = self.reads.saturating_add(1);
            let Some(mut piece) = self.pieces.pop_front() else { return Ok(0) };
            let count = piece.len().min(buffer.len());
            buffer[..count].copy_from_slice(&piece[..count]);
            if count < piece.len() {
                self.pieces.push_front(piece.split_off(count));
            }
            Ok(count)
        }
    }

    impl std::io::Write for Arrivals {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.sent.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The proxy's answer and the host's first bytes arrive in one read:
    /// they are handed back, not lost, and the answer takes one read, not
    /// one a byte.
    #[test]
    fn the_tunnels_first_bytes_read_with_the_answer_are_handed_back() {
        let mut http = Arrivals::new(&[b"HTTP/1.1 200 Connection established\r\nVia: p\r\n\r\n\x16\x03\x01HOST"]);
        let early = tunnel(&mut http, ProxyKind::Http, PUBLIC_443).unwrap();
        assert!(http.sent.starts_with(b"CONNECT 93.184.216.34:443 "), "the checked address, never a name");
        assert_eq!(early, b"\x16\x03\x01HOST", "the host's bytes are the caller's");
        assert_eq!(http.reads, 1, "the answer is read whole, not a byte at a time");

        let mut split = Arrivals::new(&[b"HTTP/1.1 200 OK\r", b"\n\r\n", b"LATER"]);
        assert_eq!(tunnel(&mut split, ProxyKind::Http, PUBLIC_443).unwrap(), b"");
        assert_eq!(split.pieces.front().map(Vec::as_slice), Some(&b"LATER"[..]), "nothing past the answer was read");

        let mut socks = Arrivals::new(&[&[5, 0], &[5, 0, 0, 1, 10, 0, 0, 1, 0, 80, b'H']]);
        assert_eq!(tunnel(&mut socks, ProxyKind::Socks5, PUBLIC_80).unwrap(), b"");
        assert_eq!(&socks.sent[..3], &SOCKS_GREETING);
        assert_eq!(&socks.sent[3..13], &[5, 1, 0, 1, 93, 184, 216, 34, 0, 80], "address type 1, never a name");
        let mut socks6 = Arrivals::new(&[&[5, 0], &[5, 0, 0, 1, 10, 0, 0, 1, 0, 80]]);
        let v6: core::net::SocketAddr = "[2606:4700::1111]:443".parse().unwrap();
        assert_eq!(tunnel(&mut socks6, ProxyKind::Socks5, v6).unwrap(), b"");
        assert_eq!(&socks6.sent[3..7], &[5, 1, 0, 4], "address type 4");
        let mut http6 = Arrivals::new(&[b"HTTP/1.1 200 OK\r\n\r\n"]);
        tunnel(&mut http6, ProxyKind::Http, v6).unwrap();
        assert!(http6.sent.starts_with(b"CONNECT [2606:4700::1111]:443 "));

        let mut refused = Arrivals::new(&[b"HTTP/1.1 502 Bad Gateway\r\n\r\n"]);
        assert!(matches!(
            tunnel(&mut refused, ProxyKind::Http, PUBLIC_80),
            Err(TunnelError::Proxy(ProxyError::Refused(502)))
        ));
        let mut closed = Arrivals::new(&[b"HTTP/1.1 200 OK\r\n"]);
        assert!(matches!(tunnel(&mut closed, ProxyKind::Http, PUBLIC_80), Err(TunnelError::Io(_))));
        let mut silent = Arrivals::new(&[]);
        assert!(matches!(tunnel(&mut silent, ProxyKind::Socks5, PUBLIC_80), Err(TunnelError::Io(_))));
        let endless: Vec<u8> = [b"HTTP/1.1 200 OK\r\nX: ".as_slice(), &[b'a'; MAX_CONNECT_REPLY]].concat();
        let mut long = Arrivals::new(&[&endless]);
        assert!(
            matches!(tunnel(&mut long, ProxyKind::Http, PUBLIC_80), Err(TunnelError::Proxy(ProxyError::Malformed))),
            "an answer longer than the head limit"
        );
    }
}
