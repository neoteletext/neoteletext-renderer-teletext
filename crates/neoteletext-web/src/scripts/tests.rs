//! The rules on a channel's scripts, each in its one function
//! (neoteletext-common's DEC-7264 item 5, DEC-7287 items 9 and 10, and the
//! safe form of DEC-7282).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good and indexing into data it built to a known size"
)]

use std::vec::Vec;

use super::*;
use neoteletext_core::consts::MAX_SCRIPT_NAME;

fn at(text: &str) -> Url {
    Url::parse(text).unwrap()
}

fn name(text: &str) -> ScriptName {
    ScriptName::parse(text.as_bytes()).unwrap()
}

fn page(mpp: u16) -> PageAddress {
    PageAddress::from_mpp(mpp).unwrap()
}

// DEC-7264 item 5: a script's address is the file of its name directly in
// the channel's folder, and is always inside the channel by the engine's
// one rule (REQ-3518).
#[test]
fn a_scripts_address_is_its_file_in_the_channels_folder() {
    let longest = std::format!("{}.js", "a".repeat(64));
    for folder in ["https://h.example/", "https://h.example/news/", "http://h.example:8080/~ann/v1.2/"] {
        let folder = at(folder);
        for text in ["a.js", "channel.js", "tides-2.js", "Boat_9.js", longest.as_str()] {
            let url = script_url(&folder, name(text)).unwrap();
            assert_eq!(url.as_str(), std::format!("{}{text}", folder.as_str()));
            assert!(channel::is_inside(&folder, &url), "{url:?}");
            assert!(may_load(&folder, name(text), &url), "{url:?}");
            assert_eq!(url.query(), None);
            assert_eq!(url.fragment(), None);
        }
    }
}

// A script may be loaded only from that one address: not from another
// host, port, folder, a folder inside the channel (another channel,
// DEC-594), another name, an address with a query, or one whose path is
// encoded to look the same.
#[test]
fn a_script_loads_from_nowhere_else() {
    let folder = at("http://h.example/news/");
    let boat = name("boat.js");
    assert!(may_load(&folder, boat, &at("http://h.example/news/boat.js")));
    // REQ-WEB-021: the same file after an upgrade to https between the
    // default ports keeps the channel.
    assert!(may_load(&folder, boat, &at("https://h.example/news/boat.js")));
    for outside in [
        "http://other.example/news/boat.js",
        "http://h.example:8080/news/boat.js",
        "https://h.example:8443/news/boat.js",
        "http://h.example/boat.js",
        "http://h.example/sport/boat.js",
        "http://h.example/news-2/boat.js",
        "http://h.example/news/sub/boat.js",
        "http://h.example/news/100/boat.js",
        "http://h.example/news/other.js",
        "http://h.example/news/boat.js?v=2",
        "http://h.example/news/boat.js?",
        "http://h.example/news/Boat.js",
        "http://h.example/news/boat.js/",
        "http://h.example/news/boat.js;v=2",
        "http://h.example/news/%62oat.js",
        "http://h.example/news/boat%2Ejs",
        "http://h.example/news/sub%2Fboat.js",
        "http://h.example/news/..%2Fnews%2Fboat.js",
        "http://h.example/news/sub%5Cboat.js",
    ] {
        assert!(!may_load(&folder, boat, &at(outside)), "{outside}");
    }
    // The upgrade is one way: a secure channel's script never comes plain.
    let secure = at("https://h.example/news/");
    assert!(may_load(&secure, boat, &at("https://h.example/news/boat.js")));
    assert!(!may_load(&secure, boat, &at("http://h.example/news/boat.js")));
}

// DEC-7287 item 9: only a JavaScript media type is a script's.
#[test]
fn only_a_javascript_media_type_is_accepted() {
    assert!(media_accepted(MediaType::JavaScript));
    for media in [
        MediaType::Tti,
        MediaType::T42,
        MediaType::TextPlain,
        MediaType::OctetStream,
        MediaType::Json,
        MediaType::FontBdf,
        MediaType::Html,
        MediaType::Other,
    ] {
        assert!(!media_accepted(media), "{media:?}");
    }
    for essence in crate::consts::media::JAVASCRIPT {
        assert_eq!(MediaType::classify(essence), MediaType::JavaScript);
        assert_eq!(MediaType::classify(&essence.to_ascii_uppercase()), MediaType::JavaScript);
        assert_eq!(MediaType::classify(&[essence, &b"; charset=utf-8"[..]].concat()), MediaType::JavaScript);
        assert_eq!(MediaType::classify(&[essence, &b"x"[..]].concat()), MediaType::Other);
    }
    assert_eq!(MediaType::classify(b"text/plain"), MediaType::TextPlain, "the other types are as before");
    assert_eq!(MediaType::classify(b"application/json"), MediaType::Json);
    assert_eq!(MediaType::classify(b"javascript"), MediaType::Other);
}

// DEC-7282 item 10: no script on a push connection.
#[test]
fn a_live_channel_and_a_push_connection_run_no_script() {
    assert!(channel_may_run_scripts(false));
    assert!(!channel_may_run_scripts(true));
    assert!(!page_bytes_may_name_a_script(Source::Push));
    assert!(page_bytes_may_name_a_script(Source::FrontDoor));
    assert!(page_bytes_may_name_a_script(Source::Page { page: page(0x100), subcode: None }));
}

// DEC-7287 item 10: the page file's own reference is used.
#[test]
fn the_page_files_script_is_chosen_over_the_channel_files() {
    let (in_page, in_channel) = (name("page.js"), name("channel-file.js"));
    assert_eq!(chosen(Some(in_page), Some(in_channel)), Some(in_page));
    assert_eq!(chosen(Some(in_page), None), Some(in_page));
    assert_eq!(chosen(None, Some(in_channel)), Some(in_channel));
    assert_eq!(chosen(None, None), None);
}

// DEC-7287 item 9, DEC-6599: the table's keys are exact.
#[test]
fn a_table_finds_exactly_the_page_and_sub_page_written() {
    let mut table = [0_u8; 256];
    let mut used = 0;
    for (mpp, subcode, text) in
        [(0x101, None, "101.js"), (0x1A0, Some(2), "tides-2.js"), (0x1A0, Some(0), "zero.js"), (0x8FF, None, "last.js")]
    {
        used = table_add(&mut table, used, page(mpp), subcode.map(SubCode::new), name(text)).unwrap();
    }
    let table = &table[..used];
    let find = |mpp, subcode: Option<u16>| {
        table_find(table, page(mpp), subcode.map(SubCode::new)).map(|name| std::string::String::from(name.as_str()))
    };
    assert_eq!(find(0x101, None).as_deref(), Some("101.js"));
    assert_eq!(find(0x101, Some(0)), None, "a page's entry is not its sub-page 0000's");
    assert_eq!(find(0x101, Some(1)), None, "nothing is inherited by a sub-page");
    assert_eq!(find(0x1A0, Some(2)).as_deref(), Some("tides-2.js"));
    assert_eq!(find(0x1A0, Some(0)).as_deref(), Some("zero.js"));
    assert_eq!(find(0x1A0, None), None, "a sub-page's entry is not its page's");
    assert_eq!(find(0x1A0, Some(1)), None);
    assert_eq!(find(0x8FF, None).as_deref(), Some("last.js"));
    assert_eq!(find(0x100, None), None);
    assert_eq!(table_find(&[], page(0x101), None), None);
}

// A table has room for exactly what it was given, and is unchanged by an
// entry that does not fit.
#[test]
fn a_table_is_bounded_by_its_buffer() {
    assert_eq!(MAX_TABLE_ENTRY, 5 + MAX_SCRIPT_NAME);
    assert_eq!(MAX_TABLE_BYTES, MAX_SCRIPT_PAGES * MAX_TABLE_ENTRY);
    let longest = name(&std::format!("{}.js", "a".repeat(64)));
    let mut table = std::vec![0_u8; MAX_TABLE_BYTES];
    let mut used = 0;
    let pages: Vec<PageAddress> =
        (0x100..=0x8FF_u16).filter_map(PageAddress::from_mpp).take(MAX_SCRIPT_PAGES).collect();
    assert_eq!(pages.len(), MAX_SCRIPT_PAGES);
    for &page in &pages {
        used = table_add(&mut table, used, page, None, longest).unwrap();
    }
    assert_eq!(used, MAX_TABLE_BYTES, "the largest table fills the buffer exactly");
    assert_eq!(table_add(&mut table, used, page(0x8FF), None, name("a.js")), Err(Overflow));
    assert_eq!(table_find(&table, pages[0], None), Some(longest));
    assert_eq!(table_find(&table, pages[MAX_SCRIPT_PAGES - 1], None), Some(longest));
    let mut small = [0_u8; 8];
    assert_eq!(table_add(&mut small, 0, page(0x100), None, name("a.js")), Err(Overflow));
    assert_eq!(small, [0; 8]);
    assert_eq!(table_add(&mut small, usize::MAX, page(0x100), None, name("a.js")), Err(Overflow));
}

// A table whose bytes are not a table's gives nothing, and never a name
// that is not a script name.
#[test]
fn a_damaged_table_gives_nothing() {
    let mut table = [0_u8; 32];
    let used = table_add(&mut table, 0, page(0x101), None, name("boat.js")).unwrap();
    assert_eq!(table_find(&table[..used - 1], page(0x101), None), None, "cut short");
    let mut bad = table;
    bad[5] = b'/';
    assert_eq!(table_find(&bad[..used], page(0x101), None), None, "a name that is not one");
    let mut long = table;
    long[4] = 200;
    assert_eq!(table_find(&long[..used], page(0x101), None), None, "a length past the end");
}

// Independent review of work package C1 (TODO-7290), finding S-02 of the
// request/response security analysis: every way a redirect's address may
// try to name a script outside the channel's own folder. The address is
// parsed by the agent's own parser first, as a redirect's is; what the
// parser refuses never reaches `may_load`. Each row is the address and
// whether it may be loaded as the script `boat.js` of the plain `http`
// channel at `http://h.example/news/`.
#[test]
fn may_load_holds_against_every_spelling_of_another_file() {
    let folder = at("http://h.example/news/");
    let boat = name("boat.js");
    let cases: [(&str, bool); 34] = [
        // The parser removes dot segments and lowers the scheme and host,
        // so these name the same file, and the request goes to that file.
        ("http://h.example/news/./boat.js", true),
        ("http://h.example/news/x/../boat.js", true),
        ("http://H.EXAMPLE/news/boat.js", true),
        ("HTTP://h.example/news/boat.js", true),
        ("http://h.example:80/news/boat.js", true),
        ("https://h.example:443/news/boat.js", true),
        // Encoded dots, slashes and backslashes, at one level and at two.
        ("http://h.example/news/%2e/boat.js", false),
        ("http://h.example/news/%2E%2E/boat.js", false),
        ("http://h.example/news/%2e%2e%2fboat.js", false),
        ("http://h.example/news/%252E%252E/boat.js", false),
        ("http://h.example/news/%252Fboat.js", false),
        ("http://h.example/news/%5c..%5cboat.js", false),
        ("http://h.example/news/boat%2ejs", false),
        ("http://h.example/news/%62oat.js", false),
        // NUL, path parameters, trailing dots and spaces.
        ("http://h.example/news/boat.js%00", false),
        ("http://h.example/news/boat.js%00.js", false),
        ("http://h.example/news;x/boat.js", false),
        ("http://h.example/news/..;/news/boat.js", false),
        ("http://h.example/news/boat.js;", false),
        ("http://h.example/news/boat.js.", false),
        ("http://h.example/news/boat.js%20", false),
        // Case of the path, doubled slashes, another address of the host.
        ("http://h.example/NEWS/boat.js", false),
        ("http://h.example/news/BOAT.js", false),
        ("http://h.example/news//boat.js", false),
        ("http://h.example//news/boat.js", false),
        ("http://93.184.216.34/news/boat.js", false),
        // Query and fragment.
        ("http://h.example/news/boat.js?", false),
        ("http://h.example/news/boat.js?x=boat.js", false),
        ("http://h.example/news/boat.js#x", false),
        // The upgrade to https used to change the file, folder or host.
        ("https://h.example/news/other.js", false),
        ("https://h.example/news/boat.js?x", false),
        ("https://h.example/news/sub/boat.js", false),
        ("https://h.example/boat.js", false),
        ("https://other.example/news/boat.js", false),
    ];
    for (text, expected) in cases {
        assert_eq!(may_load(&folder, boat, &at(text)), expected, "{text}");
    }
    // What the parser refuses outright: a host with a trailing dot, user
    // information, a backslash anywhere.
    for text in [
        "http://h.example./news/boat.js",
        "http://user@h.example/news/boat.js",
        "http://h.example/news\\boat.js",
        "http://h.example\\news\\boat.js",
    ] {
        assert!(Url::parse(text).is_err(), "{text}");
    }
}

// The same, for the forms a `Location` header may take relative to the
// script's own address, which the agent resolves with `Url::join`.
#[test]
fn may_load_holds_against_every_relative_location() {
    let folder = at("http://h.example/news/");
    let boat = name("boat.js");
    let from = at("http://h.example/news/boat.js");
    let cases: [(&str, Option<bool>); 13] = [
        ("//other.example/boat.js", Some(false)),
        ("//other.example/news/boat.js", Some(false)),
        ("other.js", Some(false)),
        ("../boat.js", Some(false)),
        ("../sport/boat.js", Some(false)),
        ("sub/boat.js", Some(false)),
        ("%2e%2e/boat.js", Some(false)),
        ("boat.js?x", Some(false)),
        ("./boat.js", Some(true)),
        ("sub/../boat.js", Some(true)),
        ("\\\\other.example\\boat.js", None),
        ("/\\other.example/boat.js", None),
        ("https:other.js", None),
    ];
    for (location, expected) in cases {
        let joined = from.join(location);
        assert_eq!(joined.as_ref().ok().map(|url| may_load(&folder, boat, url)), expected, "{location}");
    }
}

// A script is a file fetched by HTTP: a WebSocket address is never one,
// though `is_inside` counts `ws` as `http` for a channel's push connection.
// `may_load` is the one rule the browser's fetcher is to call too
// (TODO-7331 item 6), so it must refuse the scheme itself. The agent's own
// redirect reader refuses a WebSocket `Location` before `may_load` is asked,
// so the agent is not affected; the rule is.
#[test]
#[ignore = "fault TODO-7342: scripts::may_load accepts a ws or wss address of the script's own file"]
fn may_load_refuses_a_websocket_address() {
    let boat = name("boat.js");
    for (folder, url) in [
        ("http://h.example/news/", "ws://h.example/news/boat.js"),
        ("http://h.example/news/", "wss://h.example/news/boat.js"),
        ("https://h.example/news/", "wss://h.example/news/boat.js"),
    ] {
        assert!(!may_load(&at(folder), boat, &at(url)), "{folder} {url}");
    }
}

// The media type check against the WHATWG MIME Sniffing standard
// (Living Standard, last updated 19 October 2026; SHA-256
// 39dade0e50e7c8c72f0a35feb721eca88aec3ec9c1633618727ee577f1c0ff5c of
// the copy fetched on 22 November 2026), section 4.6 "MIME type groups":
// a JavaScript MIME type is one whose essence is one of exactly sixteen
// strings, and a "JavaScript MIME type essence match" is an ASCII
// case-insensitive match. Section 4.4 "parsing a MIME type" removes
// leading and trailing HTTP whitespace and ends the essence at `;`.
#[test]
fn the_javascript_media_types_are_the_standards_sixteen() {
    let standard: [&[u8]; 16] = [
        b"application/ecmascript",
        b"application/javascript",
        b"application/x-ecmascript",
        b"application/x-javascript",
        b"text/ecmascript",
        b"text/javascript",
        b"text/javascript1.0",
        b"text/javascript1.1",
        b"text/javascript1.2",
        b"text/javascript1.3",
        b"text/javascript1.4",
        b"text/javascript1.5",
        b"text/jscript",
        b"text/livescript",
        b"text/x-ecmascript",
        b"text/x-javascript",
    ];
    assert_eq!(crate::consts::media::JAVASCRIPT, standard);
    for value in [
        &b" text/javascript"[..],
        b"text/javascript ",
        b"\ttext/javascript\t",
        b"text/javascript ; charset=utf-8",
        b"text/javascript;",
        b"text/javascript;charset=\"a;b\"",
        b"TEXT/JAVASCRIPT1.5",
        b"Application/ECMAScript",
    ] {
        assert_eq!(MediaType::classify(value), MediaType::JavaScript, "{:?}", core::str::from_utf8(value));
    }
    for value in [
        &b""[..],
        b";",
        b"text/javascript, text/html",
        b"text/javascript text/html",
        b"text /javascript",
        b"text/ javascript",
        b"text/javascript\0",
        b"\"text/javascript\"",
        b"text/javascript1",
        b"text/javascript1.6",
        b"text/javascript2.0",
        b"application/javascript+xml",
        b"application/x-javascript-config",
        b"application/json",
        b"text/*",
        b"*/*",
        b"application/wasm",
        b"text/jsx",
        b"text/typescript",
        b"module",
    ] {
        assert_ne!(MediaType::classify(value), MediaType::JavaScript, "{:?}", core::str::from_utf8(value));
    }
}
