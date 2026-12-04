//! A connection against peers played on this computer: the reader thread's
//! bound, the waits, the end of a socket, TLS both ways and through its
//! failures, and the connector, through a proxy and without.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good, `expect` naming what it expected, indexing into data it built to a known size, `panic!` on outcomes it rules out and arithmetic on small values it chose, where an overflow would also fail it"
)]

use super::connection::READS_AHEAD;
use super::reach::StandInResolver;
use super::*;
use neoteletext_local_access::{Access, AllowList, NameRefusal};
use neoteletext_web::port::Received;
use neoteletext_web::proxy::{Proxy, ProxyError, ProxyKind, TunnelError};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How long a test gives what should happen at once.
const LIMIT: Duration = Duration::from_secs(5);
/// The size of a read in the tests that do not care.
const READ_BYTES: usize = 64;
/// A wait that must be seen to last.
const SHORT_WAIT: Duration = Duration::from_millis(50);

/// Two ends of a connection on this computer: this side's, and the peer's.
fn socket_pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    #[allow(clippy::disallowed_methods, reason = "a test client of a peer played on this computer")]
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (peer, _) = listener.accept().unwrap();
    (client, peer)
}

fn plain(socket: TcpStream, first: Vec<u8>) -> Connection {
    Connection::start(socket, None, first, READ_BYTES, || {}).unwrap()
}

/// Takes from `connection` until `wanted` bytes have come or it closes.
fn take_all(connection: &mut Connection, wanted: usize) -> Vec<u8> {
    let started = Instant::now();
    let mut seen = Vec::new();
    let mut buffer = [0_u8; READ_BYTES];
    while seen.len() < wanted && started.elapsed() < LIMIT {
        match connection.take(&mut buffer, Some(Instant::now() + LIMIT), write_records).unwrap() {
            Received::Data(count) => seen.extend_from_slice(&buffer[..count]),
            Received::Nothing => {}
            Received::Closed => break,
        }
    }
    seen
}

#[test]
fn the_tunnels_first_bytes_come_before_the_sockets() {
    let (socket, mut peer) = socket_pair();
    let mut connection = plain(socket, b"first".to_vec());
    peer.write_all(b"next").unwrap();
    assert_eq!(take_all(&mut connection, b"firstnext".len()), b"firstnext");
}

#[test]
fn no_moment_looks_without_waiting() {
    let (socket, _peer) = socket_pair();
    let mut connection = plain(socket, Vec::new());
    let started = Instant::now();
    assert_eq!(connection.take(&mut [0_u8; 8], None, write_records).unwrap(), Received::Nothing);
    assert!(started.elapsed() < SHORT_WAIT);
}

#[test]
fn a_wait_lasts_to_its_moment_and_reports_nothing() {
    let (socket, _peer) = socket_pair();
    let mut connection = plain(socket, Vec::new());
    let started = Instant::now();
    assert_eq!(connection.take(&mut [0_u8; 8], Some(started + SHORT_WAIT), write_records).unwrap(), Received::Nothing);
    assert!(started.elapsed() >= SHORT_WAIT);
}

#[test]
fn a_wait_ends_when_bytes_arrive() {
    let (socket, mut peer) = socket_pair();
    let mut connection = plain(socket, Vec::new());
    std::thread::spawn(move || {
        std::thread::sleep(SHORT_WAIT);
        peer.write_all(b"x").unwrap();
        // Until the owner has read: closing here would race its read.
        let _ = peer.read(&mut [0_u8; 1]);
    });
    let started = Instant::now();
    let mut buffer = [0_u8; 8];
    assert_eq!(connection.take(&mut buffer, Some(started + LIMIT), write_records).unwrap(), Received::Data(1));
    assert!(started.elapsed() < LIMIT);
}

#[test]
fn the_end_of_the_socket_closes_the_connection_and_wakes_its_owner() {
    let (socket, peer) = socket_pair();
    let (woke, woken) = std::sync::mpsc::channel();
    let mut connection = Connection::start(socket, None, Vec::new(), READ_BYTES, move || {
        // The owner may be gone by the time a late wake comes.
        let _ = woke.send(());
    })
    .unwrap();
    drop(peer);
    assert_eq!(connection.take(&mut [0_u8; 8], Some(Instant::now() + LIMIT), write_records).unwrap(), Received::Closed);
    // The reader thread releases the channel before it wakes its owner
    // (DEC-630), so an owner already waiting in `take` can see the end a
    // moment before the wake is made: the wake is waited for, not assumed.
    woken.recv_timeout(LIMIT).expect("the end of the socket wakes the owner");
    assert!(woken.try_recv().is_err(), "once");
}

// REQ-199 (REQ-INT-009), decisions DEC-630 and DEC-621: an owner woken by the
// socket's end sees the end at once, without waiting, when its wake comes.
// The reader thread used to wake its owner while it still held the channel's
// sender, so an owner quick enough to look in that moment saw nothing, went
// back to sleep, and was never woken again: the qrkeyboard screen slept to
// its limit and never reconnected. Here the wake holds the reader thread
// until the owner has looked, so that moment is certain, not a race.
#[test]
fn an_owner_woken_by_the_end_of_the_socket_sees_it_without_waiting() {
    let (socket, peer) = socket_pair();
    let (woke, woken) = std::sync::mpsc::channel();
    let (looked, look) = std::sync::mpsc::channel::<()>();
    let mut connection = Connection::start(socket, None, Vec::new(), READ_BYTES, move || {
        woke.send(()).unwrap();
        let _ = look.recv();
    })
    .unwrap();
    drop(peer);
    woken.recv_timeout(LIMIT).expect("the end of the socket woke the owner");
    let seen = connection.take(&mut [0_u8; 8], None, write_records).unwrap();
    drop(looked);
    assert_eq!(seen, Received::Closed);
}

/// A peer that sends far more than the owner takes fills the reader
/// thread's channel, and then the operating system's buffer: the thread
/// holds no more than its bound.
#[test]
fn the_reader_thread_stays_within_its_bound() {
    const READS: usize = 64;
    let (socket, mut peer) = socket_pair();
    let wakes = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&wakes);
    let mut connection = Connection::start(socket, None, Vec::new(), READ_BYTES, move || {
        counted.fetch_add(1, Ordering::SeqCst);
    })
    .unwrap();
    peer.write_all(&vec![0_u8; READS * READ_BYTES]).unwrap();
    let started = Instant::now();
    while wakes.load(Ordering::SeqCst) < READS_AHEAD && started.elapsed() < LIMIT {
        std::thread::yield_now();
    }
    std::thread::sleep(SHORT_WAIT);
    assert_eq!(wakes.load(Ordering::SeqCst), READS_AHEAD, "woken for each read taken, and none beyond the bound");
    assert_eq!(take_all(&mut connection, READS * READ_BYTES).len(), READS * READ_BYTES, "and nothing was lost");
}

#[test]
fn shutting_down_ends_the_reader_thread() {
    let (socket, _peer) = socket_pair();
    let mut connection = plain(socket, Vec::new());
    connection.shutdown();
    assert_eq!(connection.take(&mut [0_u8; 8], Some(Instant::now() + LIMIT), write_records).unwrap(), Received::Closed);
}

/// The test's server: a certificate for `localhost` made for this test
/// alone, valid to 2126, and its key.
struct Server {
    config: Arc<rustls::ServerConfig>,
    roots: rustls::RootCertStore,
}

fn server() -> Server {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    let certificate = CertificateDer::from(include_bytes!("testdata/localhost-certificate.der").to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(include_bytes!("testdata/localhost-key.der").to_vec()));
    let mut roots = rustls::RootCertStore::empty();
    roots.add(certificate.clone()).unwrap();
    let config =
        rustls::ServerConfig::builder().with_no_client_auth().with_single_cert(vec![certificate], key).unwrap();
    Server { config: Arc::new(config), roots }
}

/// Plays `script` on the server's side of a completed handshake; this side
/// starts TLS and hands back the connection.
fn tls_with<F>(server: Server, script: F) -> (Connection, std::thread::JoinHandle<()>)
where
    F: FnOnce(&mut rustls::ServerConnection, &mut TcpStream) + Send + 'static,
{
    let (mut socket, mut peer) = socket_pair();
    let config = server.config;
    let played = std::thread::spawn(move || {
        let mut connection = rustls::ServerConnection::new(config).unwrap();
        while connection.is_handshaking() {
            connection.complete_io(&mut peer).unwrap();
        }
        script(&mut connection, &mut peer);
    });
    let tls = Arc::new(client_config(server.roots));
    let started = start_tls(tls, "localhost", &[], &mut socket).unwrap();
    (Connection::start(socket, Some(Box::new(started)), Vec::new(), READ_BYTES, || {}).unwrap(), played)
}

/// Reads from the client until `wanted` bytes have been decrypted.
fn server_reads(connection: &mut rustls::ServerConnection, socket: &mut TcpStream, wanted: usize) -> Vec<u8> {
    let mut asked = vec![0_u8; wanted];
    let mut taken = 0;
    while taken < wanted {
        connection.complete_io(socket).unwrap();
        taken += connection
            .reader()
            .read(&mut asked[taken..])
            .or_else(|error| if error.kind() == ErrorKind::WouldBlock { Ok(0) } else { Err(error) })
            .unwrap();
    }
    asked
}

fn flush(connection: &mut rustls::ServerConnection, socket: &mut TcpStream) {
    while connection.wants_write() {
        connection.complete_io(socket).unwrap();
    }
}

/// More than a record: the pump takes several reads to give it back, and
/// a read of rustls takes less than the reader thread's chunk.
const LONG_ANSWER: usize = 64 * 1024;

#[test]
fn tls_carries_bytes_both_ways_and_a_close_notify_closes() {
    let (mut connection, played) = tls_with(server(), |tls, socket| {
        assert_eq!(server_reads(tls, socket, b"ping".len()), b"ping");
        tls.writer().write_all(&vec![7_u8; LONG_ANSWER]).unwrap();
        tls.send_close_notify();
        flush(tls, socket);
        let _ = socket.read(&mut [0_u8; 1]);
    });
    connection.write_all(b"ping").unwrap();
    assert_eq!(take_all(&mut connection, LONG_ANSWER + 1), vec![7_u8; LONG_ANSWER]);
    assert_eq!(connection.take(&mut [0_u8; 8], Some(Instant::now() + LIMIT), write_records).unwrap(), Received::Closed);
    connection.shutdown();
    played.join().unwrap();
}

/// The owner's way of writing records is the one used: the browser's goes
/// through its writer thread. A key update needs an answer.
#[test]
fn an_answer_tls_needs_goes_the_owners_way() {
    let (mut connection, played) = tls_with(server(), |tls, socket| {
        tls.refresh_traffic_keys().unwrap();
        tls.writer().write_all(b"after").unwrap();
        flush(tls, socket);
        let _ = socket.read(&mut [0_u8; 64]);
    });
    let mut answers = 0;
    let mut seen = Vec::new();
    let mut buffer = [0_u8; READ_BYTES];
    let started = Instant::now();
    while seen.len() < b"after".len() && started.elapsed() < LIMIT {
        let until = Some(Instant::now() + LIMIT);
        let took = connection.take(&mut buffer, until, |tls, socket| {
            answers += 1;
            write_records(tls, socket)
        });
        if let Received::Data(count) = took.unwrap() {
            seen.extend_from_slice(&buffer[..count]);
        }
    }
    assert_eq!(seen, b"after");
    assert!(answers > 0, "the records went through the owner's answer");
    connection.shutdown();
    played.join().unwrap();
}

#[test]
fn bytes_that_are_not_records_fail_tls_and_say_so() {
    let (mut connection, played) = tls_with(server(), |tls, socket| {
        // The ticket a TLS 1.3 server sends first, read before the garbage.
        flush(tls, socket);
        socket.write_all(&[0xFF_u8; READ_BYTES]).unwrap();
        let _ = socket.read(&mut [0_u8; READ_BYTES]);
    });
    let mut buffer = [0_u8; READ_BYTES];
    let until = Instant::now() + LIMIT;
    let failed = loop {
        match connection.take(&mut buffer, Some(until), write_records) {
            Ok(Received::Nothing) if Instant::now() < until => {}
            Ok(other) => panic!("not a failure: {other:?}"),
            Err(error) => break error,
        }
    };
    assert_eq!(failed.kind(), ErrorKind::InvalidData);
    assert!(failed.get_ref().is_some_and(<dyn std::error::Error + Send + Sync>::is::<rustls::Error>), "{failed}");
    connection.shutdown();
    played.join().unwrap();
}

#[test]
fn a_certificate_refused_fails_the_handshake() {
    let (mut socket, mut peer) = socket_pair();
    let config = server().config;
    let played = std::thread::spawn(move || {
        let mut connection = rustls::ServerConnection::new(config).unwrap();
        while connection.is_handshaking() {
            if connection.complete_io(&mut peer).is_err() {
                break;
            }
        }
    });
    let tls = Arc::new(client_config(mozilla_roots()));
    let failure = start_tls(tls, "localhost", &[], &mut socket).expect_err("Mozilla's roots do not hold the test's");
    let TlsFailure::Handshake(error) = failure else { panic!("{failure}") };
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>());
    assert!(matches!(inner, Some(rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer))));
    played.join().unwrap();
}

#[test]
fn a_host_no_certificate_can_name_is_refused_before_any_byte() {
    let (mut socket, mut peer) = socket_pair();
    let tls = Arc::new(client_config(mozilla_roots()));
    assert!(matches!(start_tls(tls, "not a name", &[], &mut socket), Err(TlsFailure::Name(_))));
    peer.set_nonblocking(true).unwrap();
    assert_eq!(peer.read(&mut [0_u8; 1]).unwrap_err().kind(), ErrorKind::WouldBlock);
}

#[test]
fn bytes_from_the_tunnel_are_read_as_the_servers() {
    let (mut socket, _peer) = socket_pair();
    let tls = Arc::new(client_config(mozilla_roots()));
    let failure = start_tls(tls, "localhost", &[0xFF; READ_BYTES], &mut socket).expect_err("not TLS");
    assert!(matches!(failure, TlsFailure::Records(_)), "{failure}");
}

/// REQ-WEB-035, REQ-RCH-014: sessions kept to resume, no early data.
#[test]
fn the_configuration_resumes_and_sends_no_early_data() {
    let config = client_config(mozilla_roots());
    assert!(!config.enable_early_data, "no 0-RTT: an input message could be replayed");
    assert!(format!("{:?}", config.resumption).contains("MemoryCache"), "{:?}", config.resumption);
}

/// REQ-WEB-032: a proxy on this computer, which the user chose, answers
/// with the host's first bytes in the same write.
fn played_proxy(answer: &'static [u8]) -> (Proxy, std::thread::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut heard = Vec::new();
        let mut byte = [0_u8; 1];
        while !heard.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            heard.push(byte[0]);
        }
        stream.write_all(answer).unwrap();
        heard
    });
    (Proxy { kind: ProxyKind::Http, host: "127.0.0.1".into(), port }, handle)
}

/// A public address written out, which needs no resolver.
const PUBLIC: &str = "93.184.216.34";

fn list(text: &str) -> AllowList {
    AllowList::parse([text]).unwrap()
}

/// DEC-637 version 4 items 2 and 3, REQ-521, REQ-3695: through a proxy on
/// this computer, with no list, the proxy is asked for the checked
/// address, the host's first bytes come with the socket, and the address
/// reached is the destination's, not the proxy's.
#[test]
fn a_tunnel_asks_for_the_checked_address_and_gives_the_hosts_first_bytes() {
    let (proxy, played) = played_proxy(b"HTTP/1.1 200 Connection established\r\n\r\nHOST");
    let connector = SystemConnector::new(None, Some(&proxy)).unwrap();
    assert_eq!(connector.proxy_address(), Some(SocketAddr::from(([127, 0, 0, 1], proxy.port))));
    let reached = connector.connect_tcp(PUBLIC, 443, Purpose::PageLoad).unwrap();
    assert_eq!(reached.early, b"HOST");
    assert_eq!(reached.peer, SocketAddr::from(([93, 184, 216, 34], 443)), "the destination, not the proxy");
    assert_eq!(reached.socket.read_timeout().unwrap(), Some(CONNECT_TIMEOUT));
    assert_eq!(reached.socket.write_timeout().unwrap(), Some(CONNECT_TIMEOUT));
    assert!(played.join().unwrap().starts_with(b"CONNECT 93.184.216.34:443 HTTP/1.1\r\n"));
}

/// DEC-637 version 4 item 3: the proxy's own address asked for as a
/// destination is judged as any other, and a local destination or a local
/// name is refused before the proxy hears anything.
#[test]
fn through_a_proxy_local_destinations_are_refused_before_the_proxy_is_asked() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let proxy = Proxy { kind: ProxyKind::Http, host: "127.0.0.1".into(), port };
    let connector = SystemConnector::new(None, Some(&proxy)).unwrap();
    for (host, refusal) in [
        ("127.0.0.1", LocalRefusal::Address(IpAddr::from([127, 0, 0, 1]), Access::NoFlag)),
        ("10.0.0.1", LocalRefusal::Address(IpAddr::from([10, 0, 0, 1]), Access::NoFlag)),
        ("printer.local", LocalRefusal::Name(NameRefusal::Local)),
    ] {
        let error = connector.connect_tcp(host, port, Purpose::PageLoad).unwrap_err();
        assert!(matches!(&error, ReachError::Refused { refusal: found, .. } if *found == refusal), "{host}: {error:?}");
    }
    assert!(listener.accept().is_err(), "nothing reached the proxy");
    let error = connector.connect_udp(PUBLIC, 443, Purpose::Push).unwrap_err();
    assert!(matches!(error, ReachError::NoUdpThroughProxy { .. }), "{error:?}");
}

#[test]
fn a_refusing_proxy_is_said_for_the_user() {
    let (proxy, played) = played_proxy(b"HTTP/1.1 403 Forbidden\r\n\r\n");
    let connector = SystemConnector::new(None, Some(&proxy)).unwrap();
    let refused = connector.connect_tcp(PUBLIC, 443, Purpose::PageLoad).unwrap_err();
    // REQ-155: the error is an enumeration, and its message is the user's.
    assert!(
        matches!(&refused, ReachError::Tunnel { host, error: TunnelError::Proxy(ProxyError::Refused(403)) } if host == PUBLIC),
        "{refused:?}"
    );
    let message = refused.to_string();
    assert!(message.starts_with("the proxy refused the connection to 93.184.216.34: "), "{message}");
    played.join().unwrap();
}

/// DEC-7466, DEC-7467 item 3, REQ-7488 item 2: without the list nothing
/// local is reached and a local name never reaches the resolver; with it
/// what it names is, and the log hears of every local attempt.
#[test]
fn the_system_connector_holds_to_the_rule_and_logs_local_attempts() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = {
        let heard = Arc::clone(&heard);
        Arc::new(move |attempt: &LocalAttempt<'_>| heard.lock().unwrap().push((attempt.address, attempt.outcome)))
    };
    let without = SystemConnector::new(None, None).unwrap().with_log(log.clone());
    for host in ["127.0.0.1", "localhost", "router", "127.1"] {
        assert!(
            matches!(without.connect_tcp(host, port, Purpose::PageLoad), Err(ReachError::Refused { .. })),
            "{host}"
        );
    }
    assert!(matches!(without.connect_udp("127.0.0.1", port, Purpose::Push), Err(ReachError::Refused { .. })));
    let with = SystemConnector::new(Some(&list("127.0.0.0/8")), None).unwrap().with_log(log);
    let reached = with.connect_tcp("127.0.0.1", port, Purpose::PageLoad).unwrap();
    assert_eq!(reached.peer, SocketAddr::from(([127, 0, 0, 1], port)));
    assert_eq!(reached.early, b"", "no proxy, so none of the host's bytes came early");
    let (socket, peer) = with.connect_udp("127.0.0.1", port, Purpose::Push).unwrap();
    assert_eq!((socket.peer_addr().unwrap(), peer), (peer, SocketAddr::from(([127, 0, 0, 1], port))));
    assert!(matches!(with.connect_tcp("10.0.0.1", port, Purpose::PageLoad), Err(ReachError::Refused { .. })));
    let loopback = Some(IpAddr::from([127, 0, 0, 1]));
    assert_eq!(
        *heard.lock().unwrap(),
        [
            (loopback, Ok(Access::NoFlag)),
            (None, Err(NameRefusal::Local)),
            (None, Err(NameRefusal::Local)),
            (None, Err(NameRefusal::Numeric)),
            (loopback, Ok(Access::NoFlag)),
            (loopback, Ok(Access::Allowed)),
            (loopback, Ok(Access::Allowed)),
            (Some(IpAddr::from([10, 0, 0, 1])), Ok(Access::NotListed)),
        ]
    );
}

#[test]
fn a_connect_failure_names_what_the_user_knows() {
    // A port just given up, which nothing listens on.
    let target = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let connector = SystemConnector::new(Some(&list("localhost")), None).unwrap();
    let failure = connector.connect_tcp("127.0.0.1", target.port(), Purpose::PageLoad).unwrap_err();
    // REQ-155: the error is an enumeration, and its message is the user's.
    assert!(matches!(&failure, ReachError::Connect { name, .. } if name == "127.0.0.1"), "{failure:?}");
    let message = failure.to_string();
    assert!(message.starts_with("127.0.0.1: "), "{message}");
}

#[test]
fn addresses_are_written_as_the_engine_writes_them() {
    use neoteletext_web::url::IpAddress;
    assert_eq!(web_address([127, 0, 0, 1].into()), IpAddress::V4([127, 0, 0, 1]));
    assert_eq!(web_address(std::net::Ipv6Addr::LOCALHOST.into()), IpAddress::V6([0, 0, 0, 0, 0, 0, 0, 1]));
    assert!(web_address([127, 0, 0, 1].into()).is_blocked());
}

/// Finding P09-2 of the security review of 3 December 2026 (TODO-7587),
/// with the stand-in resolver TODO-7520 step 1 asked for: with local
/// access allowed, the answer for a name under `.localhost` that holds an
/// address elsewhere is refused whole, a loopback address beside it or
/// not, nothing is connected to, and the log hears why; an answer of
/// loopback addresses alone is reached, and another name's answer is
/// judged by the rule alone. Before the fix the public address was
/// accepted as any public address is and connected to.
#[test]
fn a_localhost_name_answered_with_an_address_elsewhere_is_refused() {
    /// An address on the internet (TEST-NET-3, RFC 5737), which nothing
    /// is to be connected to.
    const ELSEWHERE: [u8; 4] = [203, 0, 113, 14];
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    let resolver: StandInResolver = {
        let asked = Arc::clone(&asked);
        Arc::new(move |host: &str, port: u16| {
            asked.lock().unwrap().push(host.to_owned());
            Ok(match host {
                "evil.localhost" => vec![SocketAddr::from((ELSEWHERE, port))],
                "mixed.localhost." => {
                    vec![SocketAddr::from(([127, 0, 0, 1], port)), SocketAddr::from((ELSEWHERE, port))]
                }
                _ => vec![SocketAddr::from(([127, 0, 0, 1], port))],
            })
        })
    };
    let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = {
        let heard = Arc::clone(&heard);
        Arc::new(move |attempt: &LocalAttempt<'_>| heard.lock().unwrap().push((attempt.address, attempt.outcome)))
    };
    let connector = SystemConnector::new(Some(&list("all")), None).unwrap().with_resolver(resolver).with_log(log);
    for host in ["evil.localhost", "mixed.localhost."] {
        let error = connector.connect_tcp(host, port, Purpose::PageLoad).unwrap_err();
        assert!(
            matches!(&error, ReachError::Refused { refusal: LocalRefusal::Name(NameRefusal::NotLoopback), .. }),
            "{host}: {error:?}"
        );
        assert_eq!(error.to_string(), format!("{host}: a name of this computer that resolved to an address elsewhere"));
    }
    assert!(matches!(
        connector.connect_udp("evil.localhost", port, Purpose::Push),
        Err(ReachError::Refused { refusal: LocalRefusal::Name(NameRefusal::NotLoopback), .. })
    ));
    let reached = connector.connect_tcp("good.localhost", port, Purpose::PageLoad).unwrap();
    assert_eq!(reached.peer, SocketAddr::from(([127, 0, 0, 1], port)));
    let loopback = Some(IpAddr::from([127, 0, 0, 1]));
    assert_eq!(
        *heard.lock().unwrap(),
        [
            (None, Err(NameRefusal::NotLoopback)),
            (None, Err(NameRefusal::NotLoopback)),
            (None, Err(NameRefusal::NotLoopback)),
            (loopback, Ok(Access::Allowed)),
        ]
    );
    assert_eq!(*asked.lock().unwrap(), ["evil.localhost", "mixed.localhost.", "evil.localhost", "good.localhost"]);
}
