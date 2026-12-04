//! The user agent's fetching of a channel's scripts (TODO-7327;
//! neoteletext-common's DEC-7254, DEC-7255 and DEC-7264 item 5; DEC-7324
//! items 9 and 10; REQ-TST-040). The agent opens a channel at a fixed
//! folder; the fuzzer's bytes are the channel's `channel.ttx`, so that the
//! table of scripts is arbitrary (or, when the input gives none, a fixed
//! file that names four scripts), the viewer's requests between answers
//! (`Input::FetchPage` and `Input::FetchScript` with a name from the
//! input), and every script request's answer: its status, its `Location`,
//! its `Content-Type` and its body. Of every run the target holds:
//!
//! - the agent never panics;
//! - every request for a script (one the agent asks for as
//!   `text/javascript`) goes to the channel's own host on its own port, or
//!   over `https` to the same host on the default port after the upgrade
//!   of REQ-WEB-021, and its path is the channel's folder followed by a
//!   script name, with no query: nothing outside the folder is asked for;
//! - no `Event::Script` carries more than `MAX_SCRIPT_BYTES`, and each
//!   names a script name;
//! - no script's request raises `Event::RedirectToOtherChannel`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_core::types::{Instant, PageAddress, ScriptName, SubCode};
use neoteletext_web::agent::{Config, Event, Input, Output, Storage, UserAgent};
use neoteletext_web::port::{ConnectionId, NetInput, NetOutput, RandomSource, Security};
use neoteletext_web::scripts::MAX_SCRIPT_BYTES;
use neoteletext_web::url::IpAddress;

/// The channel's folder, its host and the address its host resolves to.
const CHANNEL: &str = "http://site.example/news/";
const FOLDER: &str = "/news/";
const HOST: &str = "site.example";
const PEER: IpAddress = IpAddress::V4([93, 184, 216, 34]);
/// The ports of the two schemes (RFC 9110 sections 4.2.1 and 4.2.2).
const HTTP_PORT: u16 = 80;
const HTTPS_PORT: u16 = 443;
/// The channel file used when the input gives none: a channel script, two
/// pages' and a sub-page's, so that the fuzzer reaches the answers to
/// script requests without first having to write valid JSON.
const DEFAULT_CHANNEL_FILE: &[u8] =
    br#"{"name":"Fuzz","scripts":{"channel":"c.js","pages":{"100":"a.js","101":"b.js","100/0001":"s.js"}}}"#;
/// How far one unit of the input's time byte moves the clock: a quarter
/// of a second, so that a byte or two passes the rate limit between page
/// requests.
const TICK_US: u64 = 250_000;
/// How a script's request is told from a page's: what it is asked for as.
const ACCEPT_SCRIPT: &str = "text/javascript";
/// The most rounds of answers in one run: enough for a channel's file, a
/// bundle, a page and a handful of scripts and redirects.
const ROUNDS: usize = 64;
/// The places of the `Location` header a redirect may give, beside the
/// one taken from the input.
const LOCATIONS: [&str; 12] = [
    "https://site.example/news/a.js",
    "https://site.example/news/b.js?x",
    "http://site.example/news/../a.js",
    "http://site.example/a.js",
    "http://other.example/news/a.js",
    "//other.example/news/a.js",
    "https://site.example:8443/news/a.js",
    "http://site.example/news/sub/a.js",
    "http://site.example/news/%2E%2E/a.js",
    "http://site.example/news/..;/a.js",
    "ws://site.example/news/a.js",
    "a.js",
];
/// The media types an answer may give.
const MEDIA: [&str; 8] = [
    "text/javascript",
    "Application/JavaScript; charset=utf-8",
    "text/javascript1.5",
    "text/plain",
    "application/json",
    "text/html",
    "text/x-teletext-tti",
    "",
];

/// Random bytes that are not random: the fuzzer's input is what varies.
struct Counter(u8);

impl RandomSource for Counter {
    fn fill(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            *byte = self.0;
            self.0 = self.0.wrapping_add(1);
        }
    }
}

/// The fuzzer's bytes, taken from the front as the run needs them.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn byte(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else { return 0 };
        self.0 = rest;
        first
    }

    fn take(&mut self, count: usize) -> &'a [u8] {
        let (head, rest) = self.0.split_at(count.min(self.0.len()));
        self.0 = rest;
        head
    }

    /// A run of bytes whose length is the next byte.
    fn short(&mut self) -> &'a [u8] {
        let count = usize::from(self.byte());
        self.take(count)
    }
}

/// The value of header `name` in a request's head.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// A response with these headers and body.
fn response(status: &str, headers: &[String], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n", body.len()).into_bytes();
    for line in headers {
        out.extend_from_slice(line.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(body);
    out
}

/// What the run knows of the fetch connection.
struct Wire {
    host: String,
    port: u16,
    secure: bool,
    /// The last request written on it was for a script.
    script: bool,
    /// The bytes written since the last request's head ended.
    pending: Vec<u8>,
}

/// Holds the properties of a script's request, given its head.
fn check_script_request(wire: &Wire, head: &str) {
    assert_eq!(wire.host, HOST, "a script's connection is to the channel's own host");
    let host = header(head, "Host").expect("every request names its host");
    assert_eq!(host, HOST, "a script is asked of the channel's own host: {head}");
    match (wire.secure, wire.port) {
        (false, HTTP_PORT) | (true, HTTPS_PORT) => {}
        other => panic!("a script is asked for on the channel's port or after the upgrade: {other:?}"),
    }
    let target = head.split(' ').nth(1).expect("a request line");
    let name = target.strip_prefix(FOLDER).expect("a script is in the channel's folder");
    assert!(ScriptName::parse(name.as_bytes()).is_some(), "the last segment is a script name: {target}");
}

/// The answer to one request, from the input.
fn answer(bytes: &mut Bytes<'_>, head: &str, channel_file: &[u8], script: bool) -> Vec<u8> {
    let target = head.split(' ').nth(1).unwrap_or("");
    if target.ends_with("channel.ttx") {
        return response("200 OK", &["Content-Type: application/json".into()], channel_file);
    }
    if !script {
        // The channel's page files are asked for as TTI first.
        return match target.rsplit('.').next() {
            Some("tti") => {
                response("200 OK", &["Content-Type: text/x-teletext-tti".into()], b"PN,10000\r\nOL,1,HELLO\r\n")
            }
            _ => response("404 Not Found", &["Content-Type: text/html".into()], b""),
        };
    }
    let choice = bytes.byte();
    let media = MEDIA[usize::from(choice >> 5) % MEDIA.len()];
    let mut headers = Vec::new();
    if !media.is_empty() {
        headers.push(format!("Content-Type: {media}"));
    }
    match choice & 0x7 {
        0 | 1 => {
            let location = if choice & 0x10 == 0 {
                String::from_utf8_lossy(bytes.short()).into_owned()
            } else {
                LOCATIONS[usize::from(bytes.byte()) % LOCATIONS.len()].to_string()
            };
            headers.push(format!("Location: {location}"));
            response(if choice & 1 == 0 { "302 Found" } else { "301 Moved Permanently" }, &headers, b"")
        }
        2 => response("404 Not Found", &headers, b""),
        // A body one byte over the bound, rarely: it is a mebibyte to copy.
        3 if choice & 0x18 == 0x18 => response("200 OK", &headers, &vec![b' '; MAX_SCRIPT_BYTES + 1]),
        _ => {
            let body = bytes.short().to_vec();
            response("200 OK", &headers, &body)
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut bytes = Bytes(data);
    let length = usize::from(u16::from_be_bytes([bytes.byte(), bytes.byte()]));
    let channel_file = if length == 0 { DEFAULT_CHANNEL_FILE.to_vec() } else { bytes.take(length).to_vec() };

    let config = Config { tls_available: true, ..Config::default() };
    let mut storage: Box<Storage> = Box::new(Storage::new());
    let mut agent: Box<UserAgent<'_, Counter>> = Box::new(UserAgent::new(config, storage.buffers(), Counter(0)));
    let mut now = Instant(1_000_000_000);
    let mut wire = Wire { host: String::new(), port: 0, secure: false, script: false, pending: Vec::new() };
    let mut inputs: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut first = true;
    for round in 0..ROUNDS {
        let mut outputs: Vec<(u8, Vec<u8>)> = Vec::new();
        let script_now = wire.script;
        let mut sink = |output: Output<'_>| {
            if let Some(net) = output.net() {
                match net {
                    NetOutput::Connect { connection: ConnectionId::Fetch, host, port, security } => {
                        outputs
                            .push((0, format!("{}|{port}|{host}", u8::from(security == Security::Tls)).into_bytes()));
                    }
                    NetOutput::Send(ConnectionId::Fetch, sent) => outputs.push((1, sent.to_vec())),
                    _ => {}
                }
                return;
            }
            match output {
                Output::Event(Event::Script { name, bytes, .. }) => {
                    assert!(bytes.len() <= MAX_SCRIPT_BYTES, "a script over the bound was given");
                    assert!(ScriptName::parse(name.as_bytes()).is_some(), "a script given has a script name");
                }
                Output::Event(Event::RedirectToOtherChannel { .. }) => {
                    assert!(!script_now, "a script's request asked to confirm another channel");
                }
                _ => {}
            }
        };
        if first {
            agent.handle(now, Input::OpenChannel(CHANNEL), &mut sink);
            first = false;
        }
        for (kind, data) in inputs.drain(..) {
            let input = if kind == 0 {
                NetInput::Connected(ConnectionId::Fetch, PEER)
            } else {
                NetInput::Received(ConnectionId::Fetch, &data)
            };
            agent.handle(now, Input::Net(input), &mut sink);
        }
        // The viewer, between answers.
        let viewer = bytes.byte();
        let page = PageAddress::from_mpp(0x100 + u16::from(bytes.byte() & 0x3F)).expect("pages 100 to 13F");
        let subcode = (viewer & 0x40 != 0).then(|| SubCode::new(u16::from(viewer & 0x3)));
        match viewer & 0x3 {
            1 => agent.handle(now, Input::FetchPage { page, subcode }, &mut sink),
            2 => {
                let name = String::from_utf8_lossy(bytes.short()).into_owned();
                agent.handle(now, Input::FetchScript { page, subcode, name: &name }, &mut sink);
            }
            _ => {}
        }
        now = Instant(now.0 + u64::from(bytes.byte()) * TICK_US);
        agent.handle(now, Input::Tick, &mut sink);
        if outputs.is_empty() && bytes.0.is_empty() && round > 0 {
            break;
        }
        for (kind, data) in outputs {
            if kind == 0 {
                let text = String::from_utf8_lossy(&data).into_owned();
                let mut parts = text.splitn(3, '|');
                wire.secure = parts.next() == Some("1");
                wire.port = parts.next().and_then(|port| port.parse().ok()).unwrap_or(0);
                wire.host = parts.next().unwrap_or("").to_string();
                wire.pending.clear();
                inputs.push((0, Vec::new()));
                continue;
            }
            wire.pending.extend_from_slice(&data);
            let Some(end) = wire.pending.windows(4).position(|window| window == b"\r\n\r\n") else { continue };
            let head = String::from_utf8_lossy(&wire.pending[..end]).into_owned();
            wire.pending.clear();
            wire.script = header(&head, "Accept") == Some(ACCEPT_SCRIPT);
            if wire.script {
                check_script_request(&wire, &head);
            }
            inputs.push((1, answer(&mut bytes, &head, &channel_file, wire.script)));
        }
    }
});
