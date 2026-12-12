//! A channel's scripts through the agent (neoteletext-common's DEC-7254,
//! DEC-7255, DEC-7264 item 5 and DEC-7287 items 9 and 10; TODO-7290): the
//! scripts its `channel.ttx` names, one asked for by name, and every rule
//! on where a script may come from and what its file must be.

use std::format;
use std::string::String;
use std::vec::Vec;

use neoteletext_core::types::{PageAddress, SubCode};
use neoteletext_web::agent::{Buffers, Config, Input};
use neoteletext_web::consts::{DEFAULT_CHANNEL_FILE_LIMIT, DEFAULT_DESCRIPTOR_LIMIT, DEFAULT_FETCH_INTERVAL_US, media};
use neoteletext_web::scripts::{MAX_SCRIPT_BYTES, MAX_SCRIPT_PAGES, MAX_TABLE_BYTES};

use super::common::{Replay, Reply, header_value, response};
use super::{
    Harness, PUBLIC, PUBLIC_2, Rec, TTI, events, has_event, json_response, not_found, ok, paths, site_harness,
    tti_response,
};
use neoteletext_web::port::ConnectionId;

const SITE: &str = "site.example:80";
const SCRIPT: &[u8] = b"/*! nt {\"api\":1} */\nnt.log('hello');\n";

/// The channel file of these tests: the channel's own script, a page's,
/// and one sub-page's.
const SETTINGS: &[u8] = br#"{"name":"Harbour","scripts":{"channel":"channel.js",
    "pages":{"100":"home.js","110":"boat.js","1A0/0002":"tides-2.js"}}}"#;

fn page(mpp: u16) -> PageAddress {
    PageAddress::from_mpp(mpp).unwrap()
}

fn javascript(body: &[u8]) -> Reply {
    ok("text/javascript", body)
}

/// A harness with the channel of these tests open: its entry file, and no
/// bundle.
#[allow(
    clippy::large_types_passed_by_value,
    reason = "the configuration is moved into the agent the harness builds, as the agent takes it"
)]
fn harbour(config: Config) -> Harness {
    let mut harness = site_harness(config);
    harness.replay().reply(SITE, json_response(SETTINGS));
    harness.replay().reply(SITE, not_found());
    let records = harness.open_channel("http://site.example/news/");
    assert!(has_event(&records, "ServiceReady { name: \"Harbour\""), "{records:?}");
    harness
}

/// Asks for a page or a sub-page and lets the rate limit's interval pass.
fn fetch(harness: &mut Harness, mpp: u16, subcode: Option<u16>) -> Vec<Rec> {
    harness.input(Input::FetchPage { page: page(mpp), subcode: subcode.map(SubCode::new) });
    harness.advance(DEFAULT_FETCH_INTERVAL_US);
    harness.take()
}

/// The scripts given, in order: level, page, sub-code and name, as the
/// event's text begins.
fn scripts_given(records: &[Rec]) -> Vec<String> {
    events(records)
        .into_iter()
        .filter(|event| event.starts_with("Script {"))
        .map(|event| event.split(", bytes:").next().unwrap().to_string())
        .collect()
}

/// The paths asked of the site since the harness was made, after the
/// first `skip`.
fn asked(harness: &mut Harness, skip: usize) -> Vec<String> {
    paths(harness, SITE).into_iter().skip(skip).collect()
}

// DEC-7254, DEC-7287 item 9: the channel's own script comes with the
// channel's first page, and a page's script with its page, each after the
// page's file, from the file of its name in the channel's folder.
#[test]
fn a_channels_scripts_follow_their_pages() {
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"channel"));
    harness.replay().reply(SITE, javascript(b"home"));
    let records = fetch(&mut harness, 0x100, None);
    assert_eq!(
        asked(&mut harness, 0),
        ["/news/channel.ttx", "/news/index.t42", "/news/100.tti", "/news/channel.js", "/news/home.js"]
    );
    // The page's bytes come first, then the two scripts.
    let order: Vec<&str> = records
        .iter()
        .filter_map(|record| match record {
            Rec::Page { .. } => Some("page"),
            Rec::Event(event) if event.starts_with("Script {") => Some("script"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["page", "script", "script"], "{records:?}");
    assert_eq!(
        scripts_given(&records),
        [
            "Script { level: Channel, page: PageAddress { magazine: Magazine(1), page: PageNumber(0) }, subcode: None, name: \"channel.js\"",
            "Script { level: Page, page: PageAddress { magazine: Magazine(1), page: PageNumber(0) }, subcode: None, name: \"home.js\"",
        ]
    );
    assert!(has_event(
        &records,
        &format!(
            "Script {{ level: Channel, page: PageAddress {{ magazine: Magazine(1), page: PageNumber(0) }}, subcode: None, name: \"channel.js\", bytes: {:?}",
            b"channel"
        )
    ));
    // A script is asked for as JavaScript, with no header a page's request lacks.
    let requests = harness.replay().requests_to(SITE);
    assert_eq!(header_value(&requests[3], "Accept").as_deref(), Some("text/javascript"));
    assert_eq!(
        header_value(&requests[2], "Accept").as_deref(),
        Some("text/x-teletext-tti, application/x-teletext-t42, application/json")
    );
    assert_eq!(header_value(&requests[3], "Cookie"), None);
    assert_eq!(header_value(&requests[3], "Referer"), None);

    // The channel's own script came with the first page and comes with no
    // other; a page with a script of its own brings that alone.
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"boat"));
    let records = fetch(&mut harness, 0x110, None);
    assert_eq!(asked(&mut harness, 5), ["/news/110.tti", "/news/boat.js"]);
    assert_eq!(scripts_given(&records).len(), 1, "{records:?}");
    // A page the file names no script for brings none.
    harness.replay().reply(SITE, tti_response(&[]));
    let records = fetch(&mut harness, 0x101, None);
    assert_eq!(asked(&mut harness, 7), ["/news/101.tti"]);
    assert_eq!(scripts_given(&records), Vec::<String>::new());
}

/// Page 110's file naming a script of its own, `own.js`, for sub-page
/// 0000, where the channel file names `boat.js` for page 110.
const OWN_TTI: &[u8] = b"PN,11000\r\nSC,0000\r\nJS,own.js\r\nOL,1,HELLO\r\n";

/// A T42 page file of page `mpp`: one packet, then a `SCRIPT_REF` record
/// (type 37) naming `name` for its sub-page `subcode`.
fn t42_naming(mpp: u16, subcode: u16, name: &str) -> Vec<u8> {
    use neoteletext_core::types::ScriptName;
    use neoteletext_web::records::script_ref::{ScriptRefRecord, encode};
    let record = ScriptRefRecord {
        page: page(mpp),
        subcode: SubCode::new(subcode),
        name: ScriptName::parse(name.as_bytes()).unwrap(),
    };
    let mut bytes = super::packet();
    encode(record, 3, 1, &mut |packet| bytes.extend_from_slice(&packet.bytes)).unwrap();
    bytes
}

// TODO-7413; script-api.md section 12.6: when a page's file names a script
// of its own, the page file's is used and the channel file's entry for
// that page is not fetched for it. The agent reads the page's file before
// it asks for the channel file's script, by the engine's own readers of a
// TTI `JS` line and a T42 `SCRIPT_REF` record; a page whose file names
// none, and a JavaScript page, which has no file (section 12.3), still
// bring the channel file's, after the page. Seen in the browser on
// 23 November 2026 as `GET 101.tti`, `GET channel.js`, `GET other.js`,
// `GET own.js`, with `other.js` fetched and never run. Fails on 8ea74d86,
// which asked for the channel file's script as the page was asked for.
#[test]
fn a_page_whose_file_names_its_own_script_has_the_channel_files_not_fetched() {
    let tti = |body: &[u8], headers: &[&str]| {
        let mut all = std::vec!["Content-Type: text/x-teletext-tti"];
        all.extend_from_slice(headers);
        Reply::Bytes(response("200 OK", &all, body))
    };

    // A TTI page file with a `JS` line: the channel's own script comes with
    // the first page, as ever, and `boat.js` is never asked for.
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, tti(OWN_TTI, &[]));
    harness.replay().reply(SITE, javascript(b"channel"));
    let records = fetch(&mut harness, 0x110, None);
    assert_eq!(asked(&mut harness, 2), ["/news/110.tti", "/news/channel.js"]);
    assert_eq!(
        scripts_given(&records),
        [
            "Script { level: Channel, page: PageAddress { magazine: Magazine(1), page: PageNumber(16) }, subcode: None, name: \"channel.js\""
        ]
    );
    // Nor with the page's next request.
    harness.replay().reply(SITE, tti(OWN_TTI, &[]));
    let records = fetch(&mut harness, 0x110, None);
    assert_eq!(asked(&mut harness, 4), ["/news/110.tti"]);
    assert_eq!(scripts_given(&records), Vec::<String>::new());
    // The same page's file naming none brings the channel file's, after it.
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"boat"));
    let records = fetch(&mut harness, 0x110, None);
    assert_eq!(asked(&mut harness, 5), ["/news/110.tti", "/news/boat.js"]);
    let order: Vec<&str> = records
        .iter()
        .filter_map(|record| match record {
            Rec::Page { .. } => Some("page"),
            Rec::Event(event) if event.starts_with("Script {") => Some("script"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["page", "script"], "{records:?}");

    // A T42 page file with a `SCRIPT_REF` record for the page: its TTI file
    // missing, its T42 file names `own.js`, and `boat.js` is never asked
    // for.
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, not_found());
    harness.replay().reply(SITE, ok("application/x-teletext-t42", &t42_naming(0x110, 0, "own.js")));
    harness.replay().reply(SITE, javascript(b"channel"));
    let records = fetch(&mut harness, 0x110, None);
    assert!(records.iter().any(|record| matches!(record, Rec::Page { .. })), "{records:?}");
    assert_eq!(asked(&mut harness, 2), ["/news/110.tti", "/news/110.t42", "/news/channel.js"]);
    assert_eq!(scripts_given(&records).len(), 1, "{records:?}");
    // A T42 file whose record names another page's script names none of
    // this page's.
    harness.replay().reply(SITE, ok("application/x-teletext-t42", &t42_naming(0x111, 0, "own.js")));
    harness.replay().reply(SITE, javascript(b"boat"));
    fetch(&mut harness, 0x110, None);
    assert_eq!(asked(&mut harness, 5), ["/news/110.t42", "/news/boat.js"]);

    // A JavaScript page, both of whose files are missing, still has the
    // channel file's script, after its second file was tried.
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, not_found());
    harness.replay().reply(SITE, not_found());
    harness.replay().reply(SITE, javascript(b"channel"));
    harness.replay().reply(SITE, javascript(b"boat"));
    let records = fetch(&mut harness, 0x110, None);
    assert!(has_event(&records, "PageNotInService"), "{records:?}");
    assert_eq!(asked(&mut harness, 2), ["/news/110.tti", "/news/110.t42", "/news/channel.js", "/news/boat.js"]);
    assert_eq!(scripts_given(&records).len(), 2, "{records:?}");

    // Keys are exact (section 12.1): a sub-page asked for is kept from the
    // channel file's script only by a reference for that sub-page.
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, tti(b"PN,1A001\r\nSC,0001\r\nJS,one.js\r\nOL,1,ONE\r\n", &[]));
    harness.replay().reply(SITE, javascript(b"channel"));
    harness.replay().reply(SITE, javascript(b"tides"));
    fetch(&mut harness, 0x1A0, Some(2));
    assert_eq!(asked(&mut harness, 2), ["/news/1A0.tti", "/news/channel.js", "/news/tides-2.js"]);
    harness.replay().reply(SITE, tti(b"PN,1A002\r\nSC,0002\r\nJS,two.js\r\nOL,1,TWO\r\n", &[]));
    fetch(&mut harness, 0x1A0, Some(2));
    assert_eq!(asked(&mut harness, 5), ["/news/1A0.tti"]);

    // A copy held and still fresh, and one the server says is unchanged
    // (304), are what the file read last named: no channel-file script
    // for a page whose file names its own, and the channel file's for one
    // whose file names none.
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, tti(OWN_TTI, &["Cache-Control: max-age=600"]));
    harness.replay().reply(SITE, javascript(b"channel"));
    fetch(&mut harness, 0x110, None);
    let records = fetch(&mut harness, 0x110, None);
    assert!(has_event(&records, "PageCurrent"), "{records:?}");
    assert_eq!(asked(&mut harness, 2), ["/news/110.tti", "/news/channel.js"]);
    harness.replay().reply(SITE, tti(TTI, &["Cache-Control: max-age=600"]));
    harness.replay().reply(SITE, javascript(b"home"));
    harness.replay().reply(SITE, javascript(b"home"));
    fetch(&mut harness, 0x100, None);
    let records = fetch(&mut harness, 0x100, None);
    assert!(has_event(&records, "PageCurrent"), "{records:?}");
    assert_eq!(asked(&mut harness, 4), ["/news/100.tti", "/news/home.js", "/news/home.js"]);

    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, tti(OWN_TTI, &["ETag: \"v1\""]));
    harness.replay().reply(SITE, javascript(b"channel"));
    harness.replay().reply(SITE, Reply::Bytes(response("304 Not Modified", &["ETag: \"v1\""], b"")));
    fetch(&mut harness, 0x110, None);
    let records = fetch(&mut harness, 0x110, None);
    assert!(has_event(&records, "PageCurrent"), "{records:?}");
    assert_eq!(asked(&mut harness, 2), ["/news/110.tti", "/news/channel.js", "/news/110.tti"]);
    assert_eq!(header_value(&harness.replay().requests_to(SITE)[4], "If-None-Match").as_deref(), Some("\"v1\""));
}

// DEC-7287 item 9, DEC-6599: keys are exact and nothing is inherited. The
// entry "1A0/0002" is the script of that sub-page alone: page 1A0 with no
// sub-code has none, nor has its sub-page 0001; and the entry "110" is not
// the script of 110's sub-pages.
#[test]
fn a_script_is_for_exactly_its_page_and_sub_page() {
    let mut harness = harbour(Config::default());
    assert_eq!(harness.agent.page_script(page(0x1A0), Some(SubCode::new(2))).unwrap().as_str(), "tides-2.js");
    assert_eq!(harness.agent.page_script(page(0x1A0), None), None);
    assert_eq!(harness.agent.page_script(page(0x1A0), Some(SubCode::new(1))), None);
    assert_eq!(harness.agent.page_script(page(0x110), None).unwrap().as_str(), "boat.js");
    assert_eq!(harness.agent.page_script(page(0x110), Some(SubCode::new(0))), None);
    assert_eq!(harness.agent.page_script(page(0x110), Some(SubCode::new(1))), None);
    assert_eq!(harness.agent.channel_script().unwrap().as_str(), "channel.js");

    // Asked for, each follows the same rule. The first request brings the
    // channel's own script too.
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"channel"));
    let records = fetch(&mut harness, 0x1A0, None);
    assert_eq!(asked(&mut harness, 2), ["/news/1A0.tti", "/news/channel.js"]);
    assert_eq!(scripts_given(&records).len(), 1);
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"tides"));
    let records = fetch(&mut harness, 0x1A0, Some(2));
    assert_eq!(asked(&mut harness, 4), ["/news/1A0.tti", "/news/tides-2.js"]);
    assert_eq!(
        scripts_given(&records),
        [
            "Script { level: Page, page: PageAddress { magazine: Magazine(1), page: PageNumber(160) }, subcode: Some(SubCode(2)), name: \"tides-2.js\""
        ]
    );
    harness.replay().reply(SITE, tti_response(&[]));
    let records = fetch(&mut harness, 0x110, Some(1));
    assert_eq!(asked(&mut harness, 6), ["/news/110.tti"]);
    assert_eq!(scripts_given(&records), Vec::<String>::new());
}

// A channel whose file has no `scripts` member asks for exactly what it
// asked for before the member existed.
#[test]
fn a_channel_without_scripts_asks_for_no_script() {
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(br#"{"name":"Plain"}"#));
    harness.replay().reply(SITE, not_found());
    harness.open_channel("http://site.example/news/");
    harness.replay().reply(SITE, tti_response(&[]));
    let records = fetch(&mut harness, 0x100, None);
    assert_eq!(asked(&mut harness, 0), ["/news/channel.ttx", "/news/index.t42", "/news/100.tti"]);
    assert!(!has_event(&records, "Script"), "{records:?}");
    assert_eq!(harness.agent.channel_script(), None);
    assert_eq!(harness.agent.page_script(page(0x100), None), None);
}

// The channel's own script comes with the channel's first page: when the
// bundle brings that page, the script follows the bundle.
#[test]
fn the_channels_script_follows_a_bundle() {
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(SETTINGS));
    harness.replay().reply(SITE, ok("application/x-teletext-t42", &super::packet()));
    harness.replay().reply(SITE, javascript(b"channel"));
    let records = harness.open_channel("http://site.example/news/");
    assert_eq!(asked(&mut harness, 0), ["/news/channel.ttx", "/news/index.t42", "/news/channel.js"]);
    assert_eq!(scripts_given(&records).len(), 1, "{records:?}");
    // It is not fetched again with the first page asked for.
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"home"));
    fetch(&mut harness, 0x100, None);
    assert_eq!(asked(&mut harness, 3), ["/news/100.tti", "/news/home.js"]);
}

// DEC-7287 item 9: a script's file is accepted only with a JavaScript media
// type, each of the MIME Sniffing standard's, whatever its letters' case
// and parameters; any other type is refused, and the content never decides.
#[test]
fn a_script_must_be_served_as_javascript() {
    let expected = [
        "application/ecmascript",
        "application/javascript",
        "application/x-ecmascript",
        "application/x-javascript",
        "text/ecmascript",
        "text/javascript",
        "text/javascript1.0",
        "text/javascript1.1",
        "text/javascript1.2",
        "text/javascript1.3",
        "text/javascript1.4",
        "text/javascript1.5",
        "text/jscript",
        "text/livescript",
        "text/x-ecmascript",
        "text/x-javascript",
    ];
    let listed: Vec<&str> = media::JAVASCRIPT.iter().map(|name| core::str::from_utf8(name).unwrap()).collect();
    assert_eq!(listed, expected);
    let accepted = expected.iter().map(|name| (*name).to_string()).chain([
        "Text/JavaScript".to_string(),
        "text/javascript; charset=utf-8".to_string(),
        "application/javascript;charset=UTF-8".to_string(),
    ]);
    for media in accepted {
        let mut harness = harbour(Config::default());
        harness.replay().reply(SITE, ok(&media, SCRIPT));
        harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "a.js" });
        let records = harness.take();
        assert_eq!(scripts_given(&records).len(), 1, "{media}: {records:?}");
    }
    for (media, named) in [
        (Some("text/plain"), "TextPlain"),
        (Some("application/octet-stream"), "OctetStream"),
        (Some("application/json"), "Json"),
        (Some("text/html"), "Html"),
        (Some("text/x-teletext-tti"), "Tti"),
        (Some("text/javascript2"), "Other"),
        (Some("text/javascript1.6"), "Other"),
        (Some("application/x-javascript-source"), "Other"),
        (Some("module"), "Other"),
        (None, "Other"),
    ] {
        let mut harness = harbour(Config::default());
        let header = media.map(|media| format!("Content-Type: {media}"));
        let headers: Vec<&str> = header.iter().map(String::as_str).collect();
        // The content is a script whatever the type says: it is not looked at.
        harness.replay().reply(SITE, Reply::Bytes(response("200 OK", &headers, SCRIPT)));
        harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "a.js" });
        let records = harness.take();
        assert!(!has_event(&records, "Script {"), "{media:?}: {records:?}");
        let failed = format!(
            "ScriptFailed {{ level: Page, page: PageAddress {{ magazine: Magazine(1), page: PageNumber(0) }}, subcode: None, name: \"a.js\", failure: MediaType({named}) }}"
        );
        assert!(has_event(&records, &failed), "{media:?}: {records:?}");
    }
}

/// A harness whose body buffer holds `body` bytes, with the channel of
/// these tests open.
fn harbour_with_body(body: usize) -> Harness {
    let leak = |length: usize| -> &'static mut [u8] { Box::leak(std::vec![0_u8; length].into_boxed_slice()) };
    let buffers = Buffers {
        fetch_head: leak(16 * 1024),
        fetch_request: leak(16 * 1024),
        body: leak(body),
        push_head: leak(16 * 1024),
        push_request: leak(16 * 1024),
        push_message: leak(64 * 1024),
        scripts: leak(MAX_TABLE_BYTES),
    };
    let replay = Replay::new(&[("site.example", PUBLIC), ("other.example", PUBLIC_2)]);
    let mut harness = Harness::with_buffers(Config::default(), replay, buffers);
    harness.replay().reply(SITE, json_response(SETTINGS));
    harness.replay().reply(SITE, not_found());
    harness.open_channel("http://site.example/news/");
    harness.take();
    // A long body in pieces of the size the harness reads, so that it
    // settles within the harness's count of steps.
    harness.replay().chunk = 4096;
    harness
}

// TODO-7290 step 5: a script is bounded at 1,048,576 bytes. One of exactly
// that length is given whole; one byte more is refused, whatever room the
// port's buffer has.
#[test]
fn a_script_is_bounded_at_a_mebibyte() {
    assert_eq!(MAX_SCRIPT_BYTES, 1_048_576);
    let mut harness = harbour_with_body(2 * MAX_SCRIPT_BYTES);
    let largest = std::vec![b' '; MAX_SCRIPT_BYTES];
    harness.replay().reply(SITE, javascript(&largest));
    harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "big.js" });
    let records = harness.take();
    assert_eq!(scripts_given(&records).len(), 1);
    let given = events(&records).into_iter().find(|event| event.starts_with("Script {")).unwrap();
    assert_eq!(given.matches("32").count(), MAX_SCRIPT_BYTES, "every byte of the largest script is given");

    let mut harness = harbour_with_body(2 * MAX_SCRIPT_BYTES);
    let over = std::vec![b' '; MAX_SCRIPT_BYTES + 1];
    harness.replay().reply(SITE, javascript(&over));
    harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "big.js" });
    let records = harness.take();
    assert!(!has_event(&records, "Script {"), "a script over the bound is not given");
    assert!(
        has_event(
            &records,
            "ScriptFailed { level: Page, page: PageAddress { magazine: Magazine(1), page: PageNumber(0) }, subcode: None, name: \"big.js\", failure: Http(BodyTooLarge) }"
        ),
        "{:?}",
        events(&records)
    );
    // A port's smaller buffer bounds it further, as it bounds a page.
    let mut harness = harbour_with_body(64 * 1024);
    harness.replay().reply(SITE, javascript(&std::vec![b' '; 64 * 1024 + 1]));
    harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "big.js" });
    assert!(has_event(&harness.take(), "ScriptFailed"), "a script over the buffer is not given");
}

// DEC-7255, DEC-7264 item 5: a script asked for by the name a page file
// gave is fetched from the file of that name directly in the channel's
// folder; a name that is anything but a script name asks for nothing.
#[test]
fn a_script_by_name_comes_only_from_the_channels_folder() {
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, javascript(SCRIPT));
    harness.input(Input::FetchScript { page: page(0x2A0), subcode: Some(SubCode::new(3)), name: "boat_9-b.js" });
    let records = harness.take();
    assert_eq!(asked(&mut harness, 2), ["/news/boat_9-b.js"]);
    assert_eq!(
        scripts_given(&records),
        [
            "Script { level: Page, page: PageAddress { magazine: Magazine(2), page: PageNumber(160) }, subcode: Some(SubCode(3)), name: \"boat_9-b.js\""
        ]
    );
    for name in [
        "",
        "boat",
        "../boat.js",
        "sub/boat.js",
        "/boat.js",
        "/etc/passwd",
        "..%2Fboat.js",
        "%2e%2e/boat.js",
        "boat.js?v=2",
        "boat.js#x",
        "boat.js;v=2",
        "x;y.js",
        "http://other.example/boat.js",
        "https://other.example/boat.js",
        "//other.example/boat.js",
        "\\\\other.example\\boat.js",
        "boat.JS",
        " boat.js",
    ] {
        harness.input(Input::FetchScript { page: page(0x100), subcode: None, name });
        let records = harness.take();
        let failed = format!("subcode: None, name: {name:?}, failure: ScriptName }}");
        assert!(
            events(&records).iter().any(|event| event.starts_with("ScriptFailed") && event.ends_with(&failed)),
            "{name}: {records:?}"
        );
    }
    assert_eq!(asked(&mut harness, 3), Vec::<String>::new(), "a bad name asks for nothing");
    assert_eq!(harness.replay().requests_to("other.example:80"), Vec::<Vec<u8>>::new());
}

// DEC-7264 item 5, DEC-7282 item 2: a script's request that is redirected
// anywhere but to the same file of the channel's folder is refused,
// whatever the configuration says of redirects, and never asks the viewer
// to confirm another channel.
#[test]
fn a_script_redirected_out_of_its_folder_is_refused() {
    for redirects_within_channel in [true, false] {
        for location in [
            "http://other.example/news/boat.js",
            "http://other.example/evil.js",
            "http://site.example/boat.js",
            "http://site.example/sport/boat.js",
            "http://site.example/news/sub/boat.js",
            "http://site.example/news/other.js",
            "http://site.example/news/boat.js?x=1",
            "http://site.example/news/%2E%2E/boat.js",
            "http://site.example/news/..%2Fnews/boat.js",
            "https://site.example:8443/news/boat.js",
            "http://site.example:8080/news/boat.js",
        ] {
            let mut harness = harbour(Config { redirects_within_channel, ..Config::default() });
            let header = format!("Location: {location}");
            harness.replay().reply(SITE, Reply::Bytes(response("302 Found", &[header.as_str()], b"")));
            harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "boat.js" });
            let records = harness.take();
            assert!(!has_event(&records, "Script {"), "{location}: {records:?}");
            assert!(!has_event(&records, "RedirectToOtherChannel"), "{location}: {records:?}");
            let refused = events(&records).iter().any(|event| {
                event.starts_with("ScriptFailed")
                    && (event.ends_with("failure: ScriptOutsideChannel }")
                        || event.ends_with("failure: BadRedirect }")
                        || event.contains("failure: Address("))
            });
            assert!(refused, "{location}: {records:?}");
            assert_eq!(asked(&mut harness, 2), ["/news/boat.js"], "{location}: nothing more is asked for");
            assert!(harness.replay().requests_to("other.example:80").is_empty(), "{location}");
        }
    }
}

// REQ-WEB-021: an upgrade from http to https on the same host, between the
// default ports, to the same file keeps the channel, for a script as for a
// page.
#[test]
fn a_script_follows_an_upgrade_to_https_of_the_same_file() {
    let mut harness = harbour(Config { tls_available: true, ..Config::default() });
    harness
        .replay()
        .reply(SITE, Reply::Bytes(response("301 Moved", &["Location: https://site.example/news/boat.js"], b"")));
    harness.replay().reply("site.example:443", javascript(SCRIPT));
    harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "boat.js" });
    let records = harness.take();
    assert_eq!(scripts_given(&records).len(), 1, "{records:?}");
    assert_eq!(paths(&mut harness, "site.example:443"), ["/news/boat.js"]);
}

// A script that is missing, or that fails, is said, and its page is as it
// is with no script: the page's bytes came first and are untouched.
#[test]
fn a_missing_script_is_reported_and_the_page_is_given() {
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, not_found());
    harness.replay().reply(SITE, Reply::Bytes(response("500 Oops", &[], b"")));
    let records = fetch(&mut harness, 0x100, None);
    assert!(records.iter().any(|record| matches!(record, Rec::Page { bytes, .. } if bytes == TTI)), "{records:?}");
    let failures: Vec<&str> = events(&records).into_iter().filter(|event| event.starts_with("ScriptFailed")).collect();
    assert_eq!(failures.len(), 2, "{records:?}");
    assert!(
        failures[0].contains("level: Channel") && failures[0].ends_with("name: \"channel.js\", failure: Status(404) }"),
        "{failures:?}"
    );
    assert!(
        failures[1].contains("level: Page") && failures[1].ends_with("name: \"home.js\", failure: Status(500) }"),
        "{failures:?}"
    );
}

// DEC-7282 item 10: a live channel, whose file has the member `push`, runs
// no script: its `scripts` member is ignored, which is said, and a script
// asked for by name is refused.
#[test]
#[cfg(feature = "push")]
fn a_live_channel_runs_no_script() {
    let mut harness = site_harness(Config::default());
    harness
        .replay()
        .reply(SITE, json_response(br#"{"push":{},"scripts":{"channel":"channel.js","pages":{"100":"home.js"}}}"#));
    harness.replay().reply(SITE, Reply::WebSocket(Vec::new()));
    let records = harness.open_channel("http://site.example/live/");
    assert!(has_event(&records, "ScriptsIgnored(LiveChannel)"), "{records:?}");
    assert_eq!(harness.agent.channel_script(), None);
    assert_eq!(harness.agent.page_script(page(0x100), None), None);
    harness.input(Input::FetchPage { page: page(0x100), subcode: None });
    harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "home.js" });
    harness.advance(10 * super::SECOND);
    let records = harness.take();
    assert!(
        has_event(
            &records,
            "ScriptFailed { level: Page, page: PageAddress { magazine: Magazine(1), page: PageNumber(0) }, subcode: None, name: \"home.js\", failure: NoService }"
        ),
        "{records:?}"
    );
    assert_eq!(asked(&mut harness, 0), ["/live/channel.ttx", "/live/push"]);
    // A live channel with no `scripts` member says nothing of scripts.
    let (_, records) = super::live_channel(Vec::new());
    assert!(!has_event(&records, "ScriptsIgnored"), "{records:?}");
}

/// A channel file that names a script for each of `count` pages, from 100
/// upward, each name of the longest form.
fn many_pages(count: usize) -> Vec<u8> {
    let mut text = String::from(r#"{"name":"Many","scripts":{"pages":{"#);
    for index in 0..count {
        if index != 0 {
            text.push(',');
        }
        let page = 0x100 + index;
        let name = format!("{}{page:03X}.js", "a".repeat(61));
        text.push_str(&["\"", &format!("{page:03X}"), "\":\"", &name, "\""].concat());
    }
    text.push_str("}}}");
    text.into_bytes()
}

// DEC-7287 item 9: a channel's entry file is bounded at 64 KiB, for the 800
// scripts it may name; a service's descriptor keeps its 16 KiB.
#[test]
fn a_channel_file_may_be_sixty_four_kibibytes() {
    assert_eq!((DEFAULT_CHANNEL_FILE_LIMIT, DEFAULT_DESCRIPTOR_LIMIT), (64 * 1024, 16 * 1024));
    assert_eq!(MAX_SCRIPT_PAGES, 800);
    let settings = many_pages(MAX_SCRIPT_PAGES);
    assert!(
        settings.len() > DEFAULT_DESCRIPTOR_LIMIT && settings.len() <= DEFAULT_CHANNEL_FILE_LIMIT,
        "{}",
        settings.len()
    );
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(&settings));
    harness.replay().reply(SITE, not_found());
    let records = harness.open_channel("http://site.example/news/");
    assert!(has_event(&records, "ServiceReady { name: \"Many\""), "{:?}", events(&records));
    assert!(!has_event(&records, "ScriptsIgnored"), "the default buffer holds the largest table");
    // The first and the last of the 800 are both kept.
    assert_eq!(harness.agent.page_script(page(0x100), None).unwrap().as_str(), format!("{}100.js", "a".repeat(61)));
    assert_eq!(harness.agent.page_script(page(0x41F), None).unwrap().as_str(), format!("{}41F.js", "a".repeat(61)));
    assert_eq!(harness.agent.page_script(page(0x420), None), None);

    // One page more is refused whole.
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(&many_pages(MAX_SCRIPT_PAGES + 1)));
    let records = harness.open_channel("http://site.example/news/");
    assert!(has_event(&records, "DescriptorRejected(TooMany(ScriptsPages))"), "{:?}", events(&records));

    // A file over the bound is abandoned.
    let mut padded = many_pages(1);
    padded.extend(std::iter::repeat_n(b' ', DEFAULT_CHANNEL_FILE_LIMIT + 1 - padded.len()));
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(&padded));
    let records = harness.open_channel("http://site.example/news/");
    assert!(has_event(&records, "DescriptorFailed(Http(BodyTooLarge))"), "{:?}", events(&records));
    // At the bound exactly it is read.
    padded.pop();
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(&padded));
    harness.replay().reply(SITE, not_found());
    let records = harness.open_channel("http://site.example/news/");
    assert!(has_event(&records, "ServiceReady { name: \"Many\""), "{:?}", events(&records));

    // A service's descriptor over 16 KiB is abandoned as before.
    let mut descriptor = super::descriptor("");
    descriptor.extend(std::iter::repeat_n(b' ', DEFAULT_DESCRIPTOR_LIMIT + 1 - descriptor.len()));
    let mut replay = Replay::new(&[("tt.example", PUBLIC)]);
    replay.reply("tt.example:80", json_response(&descriptor));
    let mut harness = Harness::new(Config::default(), replay);
    let records = harness.open("http://tt.example/service.json");
    assert!(has_event(&records, "DescriptorFailed(Http(BodyTooLarge))"), "{:?}", events(&records));
}

// A table that does not fit the port's buffer is not kept in part: no
// script of the channel file is used, which is said, and the channel
// opens and shows its pages as with no script.
#[test]
fn a_table_that_does_not_fit_is_not_kept_in_part() {
    let leak = |length: usize| -> &'static mut [u8] { Box::leak(std::vec![0_u8; length].into_boxed_slice()) };
    for room in [0, 10, 30] {
        let buffers = Buffers {
            fetch_head: leak(16 * 1024),
            fetch_request: leak(16 * 1024),
            body: leak(64 * 1024),
            push_head: leak(16 * 1024),
            push_request: leak(16 * 1024),
            push_message: leak(64 * 1024),
            scripts: leak(room),
        };
        let replay = Replay::new(&[("site.example", PUBLIC)]);
        let mut harness = Harness::with_buffers(Config::default(), replay, buffers);
        harness.replay().reply(SITE, json_response(SETTINGS));
        harness.replay().reply(SITE, not_found());
        let records = harness.open_channel("http://site.example/news/");
        assert!(has_event(&records, "ServiceReady { name: \"Harbour\""), "{room}: {records:?}");
        assert!(has_event(&records, "ScriptsIgnored(NoRoom)"), "{room}: {records:?}");
        assert_eq!(harness.agent.page_script(page(0x100), None), None, "{room}");
        harness.replay().reply(SITE, tti_response(&[]));
        let records = fetch(&mut harness, 0x100, None);
        assert_eq!(asked(&mut harness, 2), ["/news/100.tti"], "{room}");
        assert!(records.iter().any(|record| matches!(record, Rec::Page { .. })), "{room}");
    }
}

// A service opened by its descriptor has no channel folder and no script:
// one asked for by name is refused without a request.
#[test]
fn a_service_opened_by_its_descriptor_has_no_script() {
    let mut harness = super::plain_service();
    let before = harness.replay().requests.len();
    harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "a.js" });
    let records = harness.take();
    assert!(
        has_event(
            &records,
            "ScriptFailed { level: Page, page: PageAddress { magazine: Magazine(1), page: PageNumber(0) }, subcode: None, name: \"a.js\", failure: NoService }"
        ),
        "{records:?}"
    );
    assert_eq!(harness.replay().requests.len(), before);
    // And `scripts` in a service's descriptor is an unknown member, as before.
    let mut replay = Replay::new(&[("tt.example", PUBLIC)]);
    replay.reply("tt.example:80", json_response(&super::descriptor(r#","scripts":{"channel":"a.js"}"#)));
    let mut harness = Harness::new(Config::default(), replay);
    let records = harness.open("http://tt.example/service.json");
    assert!(has_event(&records, "DescriptorRejected(Unknown)"), "{records:?}");
}

// Opening another channel forgets the last one's scripts.
#[test]
fn another_channel_has_none_of_the_last_ones_scripts() {
    let mut harness = harbour(Config::default());
    assert!(harness.agent.page_script(page(0x100), None).is_some());
    harness.replay().reply(SITE, json_response(br#"{"name":"Sport"}"#));
    harness.replay().reply(SITE, not_found());
    harness.open_channel("http://site.example/sport/");
    assert_eq!(harness.agent.page_script(page(0x100), None), None);
    assert_eq!(harness.agent.channel_script(), None);
    harness.replay().reply(SITE, tti_response(&[]));
    fetch(&mut harness, 0x100, None);
    assert_eq!(asked(&mut harness, 4), ["/sport/100.tti"]);
}

// ---------------------------------------------------------------------
// Independent review of work package C1 (TODO-7290)
// ---------------------------------------------------------------------

/// The `ScriptFailed` events among `records`, each by its name and failure.
fn failures(records: &[Rec]) -> Vec<String> {
    events(records)
        .into_iter()
        .filter(|event| event.starts_with("ScriptFailed"))
        .map(|event| {
            let name = event.split("name: ").nth(1).unwrap().split(',').next().unwrap();
            let failure = event.split("failure: ").nth(1).unwrap().trim_end_matches(" }");
            format!("{name} {failure}")
        })
        .collect()
}

// DEC-7324 item 9a: a page's script is fetched every time its page is
// asked for, the second time too, and given again whole.
#[test]
fn a_pages_script_comes_with_every_request_for_its_page() {
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"boat"));
    harness.replay().reply(SITE, javascript(b"channel"));
    fetch(&mut harness, 0x110, None);
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"boat"));
    let records = fetch(&mut harness, 0x110, None);
    assert_eq!(
        asked(&mut harness, 2),
        ["/news/110.tti", "/news/channel.js", "/news/boat.js", "/news/110.tti", "/news/boat.js"]
    );
    assert_eq!(
        scripts_given(&records),
        [
            "Script { level: Page, page: PageAddress { magazine: Magazine(1), page: PageNumber(16) }, subcode: None, name: \"boat.js\""
        ]
    );
}

// DEC-7324 item 9e: one script on the wire and four waiting; a fifth
// waiting fails with `QueueFull`, and the same script asked for twice
// while it waits is asked for once.
#[test]
fn a_fifth_waiting_script_fails_and_a_repeat_waits_once() {
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, Reply::Silent);
    for name in ["q1.js", "q2.js", "q3.js", "q4.js", "q5.js", "q6.js", "q3.js", "q5.js"] {
        harness.input(Input::FetchScript { page: page(0x100), subcode: None, name });
    }
    let records = harness.take();
    assert_eq!(failures(&records), ["\"q6.js\" QueueFull"]);
    assert_eq!(asked(&mut harness, 2), ["/news/q1.js"]);
}

// REQ-6880, DEC-7324 item 11: an agent in snapshot mode fetches no script
// of a channel whose file names them, with its page or by name.
#[test]
fn a_snapshot_fetches_no_script() {
    let target = neoteletext_web::agent::SnapshotTarget { page: page(0x100), sub: SubCode::ANY };
    let mut harness = site_harness(Config { snapshot: Some(target), ..Config::default() });
    harness.replay().reply(SITE, json_response(SETTINGS));
    harness.replay().reply(SITE, tti_response(&[]));
    let mut records = harness.open_channel("http://site.example/news/");
    harness.advance(DEFAULT_FETCH_INTERVAL_US);
    records.extend(harness.take());
    assert!(has_event(&records, "SnapshotEnded(Answered)"), "{records:?}");
    assert_eq!(asked(&mut harness, 0), ["/news/channel.ttx", "/news/100.tti"]);
    assert_eq!(harness.agent.page_script(page(0x100), None), None, "no table is kept");
    assert!(!records.iter().any(|record| matches!(record, Rec::Event(event) if event.starts_with("Script"))));
}

// DEC-7324 item 9b: sub-code 3F7F names no particular sub-page, so the
// page asked for with it has the script of the page with no sub-code, and
// the event says no sub-code.
#[test]
fn sub_code_3f7f_asks_for_the_pages_own_script() {
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(br#"{"scripts":{"pages":{"1A0":"whole.js","1A0/3F7E":"last.js"}}}"#));
    harness.replay().reply(SITE, not_found());
    harness.open_channel("http://site.example/news/");
    harness.replay().reply(SITE, tti_response(&[]));
    harness.replay().reply(SITE, javascript(b"whole"));
    let records = fetch(&mut harness, 0x1A0, Some(SubCode::ANY.value()));
    assert_eq!(asked(&mut harness, 2), ["/news/1A0.tti", "/news/whole.js"]);
    assert_eq!(
        scripts_given(&records),
        [
            "Script { level: Page, page: PageAddress { magazine: Magazine(1), page: PageNumber(160) }, subcode: None, name: \"whole.js\""
        ]
    );
}

// DEC-7324 item 10, finding S-02: each redirect of a script's request is
// refused for its exact reason, whatever the configuration says of
// redirects; nothing after the refusal is asked for, no other host is
// asked, and the viewer is never asked to confirm another channel. The
// same-file forms after dot segments are followed.
#[test]
fn each_redirect_of_a_script_is_refused_for_its_reason() {
    let outside = "ScriptOutsideChannel";
    let cases: [(&str, &str); 22] = [
        ("//other.example/news/boat.js", outside),
        ("http://other.example/news/boat.js", outside),
        ("http://site.example/boat.js", outside),
        ("../boat.js", outside),
        ("../sport/boat.js", outside),
        ("other.js", outside),
        ("sub/boat.js", outside),
        ("http://site.example/news/boat.js?x=1", outside),
        ("boat.js?", outside),
        // The fragment is not part of the address asked for, so this is the
        // same address again.
        ("http://site.example/news/boat.js#x", "BadRedirect"),
        ("http://site.example/news/%2E%2E/boat.js", outside),
        ("http://site.example/news/%252E%252E%252Fboat.js", outside),
        ("http://site.example/news/..%2Fnews/boat.js", outside),
        ("http://site.example/news/..;/news/boat.js", outside),
        ("http://site.example/news/boat.js%00", outside),
        ("http://site.example/news/boat.js.", outside),
        ("https://site.example/news/other.js", outside),
        ("https://site.example:8443/news/boat.js", outside),
        ("http://site.example:8080/news/boat.js", outside),
        ("ws://site.example/news/boat.js", "Address(Scheme)"),
        ("http://site.example/news\\boat.js", "Address(Backslash)"),
        ("http://site.example/news/boat.js", "BadRedirect"),
    ];
    for redirects_within_channel in [true, false] {
        for (location, reason) in cases {
            let mut harness = harbour(Config { redirects_within_channel, tls_available: true, ..Config::default() });
            let header = format!("Location: {location}");
            harness.replay().reply(SITE, Reply::Bytes(response("302 Found", &[header.as_str()], b"")));
            harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "boat.js" });
            let records = harness.take();
            assert_eq!(failures(&records), [format!("\"boat.js\" {reason}")], "{location}: {records:?}");
            assert!(!has_event(&records, "RedirectToOtherChannel"), "{location}");
            assert_eq!(asked(&mut harness, 2), ["/news/boat.js"], "{location}");
            assert!(harness.replay().requests_to("other.example:80").is_empty(), "{location}");
            assert!(harness.replay().requests_to("site.example:443").is_empty(), "{location}");
            assert!(harness.replay().requests_to("site.example:8443").is_empty(), "{location}");
            assert!(harness.replay().requests_to("site.example:8080").is_empty(), "{location}");
        }
    }
    // Dot segments that come back to the same file are the same file.
    for location in ["./boat.js", "sub/../boat.js", "/news/x/../boat.js"] {
        let mut harness = harbour(Config::default());
        let header = format!("Location: {location}");
        harness.replay().reply(SITE, Reply::Bytes(response("302 Found", &[header.as_str()], b"")));
        harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "boat.js" });
        let records = harness.take();
        assert_eq!(failures(&records), ["\"boat.js\" BadRedirect"], "{location}: the same address again");
    }
}

// REQ-WEB-021 with DEC-7324 item 10: after the upgrade to https of the same
// file, a second redirect is held to the same rule: out of the folder is
// refused, and back to plain http is a downgrade.
#[test]
fn a_redirect_after_the_upgrade_is_held_to_the_same_rule() {
    for (second, reason) in [
        ("https://site.example/news/other.js", "ScriptOutsideChannel"),
        ("https://other.example/news/boat.js", "ScriptOutsideChannel"),
        ("https://site.example/sport/boat.js", "ScriptOutsideChannel"),
        ("http://site.example/news/boat.js", "Downgrade"),
    ] {
        let mut harness = harbour(Config { tls_available: true, ..Config::default() });
        harness
            .replay()
            .reply(SITE, Reply::Bytes(response("301 Moved", &["Location: https://site.example/news/boat.js"], b"")));
        let header = format!("Location: {second}");
        harness.replay().reply("site.example:443", Reply::Bytes(response("302 Found", &[header.as_str()], b"")));
        harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "boat.js" });
        let records = harness.take();
        assert_eq!(failures(&records), [format!("\"boat.js\" {reason}")], "{second}: {records:?}");
        assert_eq!(paths(&mut harness, "site.example:443"), ["/news/boat.js"], "{second}");
        assert!(harness.replay().requests_to("other.example:443").is_empty(), "{second}");
    }
}

// DEC-7282 item 10 by its third route: a live channel's push connection
// that carries a SCRIPT_REF record makes the agent ask for no script, and
// the record's packets are passed on as push bytes, to a decoder that
// must ignore them (`page_bytes_may_name_a_script`).
#[test]
#[cfg(feature = "push")]
fn a_script_reference_on_a_push_connection_fetches_nothing() {
    use neoteletext_core::types::ScriptName;
    use neoteletext_web::records::script_ref::{ScriptRefRecord, encode};
    let record =
        ScriptRefRecord { page: page(0x100), subcode: SubCode::new(0), name: ScriptName::parse(b"pushed.js").unwrap() };
    let mut message = Vec::new();
    encode(record, 3, 1, &mut |packet| message.extend_from_slice(&packet.bytes)).unwrap();
    let mut harness = site_harness(Config::default());
    harness.replay().reply(SITE, json_response(br#"{"push":{}}"#));
    harness.replay().reply(SITE, Reply::WebSocket(super::common::server_frame(0x2, &message)));
    let mut records = harness.open_channel("http://site.example/live/");
    harness.advance(10 * super::SECOND);
    records.extend(harness.take());
    assert_eq!(asked(&mut harness, 0), ["/live/channel.ttx", "/live/push"]);
    assert!(!records.iter().any(|record| matches!(record, Rec::Event(event) if event.starts_with("Script"))));
    let pushed: Vec<&Rec> = records
        .iter()
        .filter(|record| matches!(record, Rec::Page { source: neoteletext_web::agent::Source::Push, .. }))
        .collect();
    assert!(!pushed.is_empty(), "the record's packets reach the port as push bytes: {records:?}");
}

// A script whose answer arrives after another channel was asked for is not
// given as the new channel's: the answer's address is held to the open
// channel's folder again (`complete_script`).
#[test]
fn a_script_answered_after_the_channel_changes_is_not_given() {
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, Reply::Silent);
    harness.input(Input::FetchScript { page: page(0x100), subcode: None, name: "old.js" });
    harness.input(Input::OpenChannel("http://site.example/sport/"));
    harness.replay().inject(ConnectionId::Fetch, &response("200 OK", &["Content-Type: text/javascript"], b"old"));
    harness.settle();
    let records = harness.take();
    assert!(!has_event(&records, "Script {"), "{records:?}");
}
