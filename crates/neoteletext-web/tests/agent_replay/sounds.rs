//! A channel's sound files through the agent (neoteletext-common's
//! DEC-7649 items 1 and 5, choice (a)): one asked for by name for a
//! script's load, and every rule on where a sound file may come from and
//! what its answer must be.

use std::format;
use std::string::String;
use std::vec::Vec;

use neoteletext_web::agent::{Buffers, Config, Input};
use neoteletext_web::scripts::MAX_TABLE_BYTES;
use neoteletext_web::sounds::MAX_SOUND_FILE_BYTES;

use super::common::{Replay, Reply, header_value, response};
use super::{Harness, PUBLIC, PUBLIC_2, events, has_event, json_response, not_found, ok, paths, site_harness};

const SITE: &str = "site.example:80";
/// Bytes a sound file's answer carries: the agent never reads them.
const FILE: &[u8] = b"\x03\x01\x00\x05any bytes at all";

#[allow(
    clippy::large_types_passed_by_value,
    reason = "the configuration is moved into the agent the harness builds, as the agent takes it"
)]
fn harbour(config: Config) -> Harness {
    let mut harness = site_harness(config);
    harness.replay().reply(SITE, json_response(br#"{"name":"Harbour"}"#));
    harness.replay().reply(SITE, not_found());
    let records = harness.open_channel("http://site.example/news/");
    assert!(has_event(&records, "ServiceReady { name: \"Harbour\""), "{records:?}");
    harness
}

fn asked(harness: &mut Harness, skip: usize) -> Vec<String> {
    paths(harness, SITE).into_iter().skip(skip).collect()
}

/// The sound files given: load and name, as the event's text begins.
fn sounds_given(harness: &mut Harness) -> (Vec<String>, Vec<String>) {
    let records = harness.take();
    let all = events(&records);
    let given = all
        .iter()
        .filter(|event| event.starts_with("Sound {"))
        .map(|event| event.split(", bytes:").next().unwrap().to_string())
        .collect();
    let failed =
        all.iter().filter(|event| event.starts_with("SoundFailed")).map(|event| (*event).to_string()).collect();
    (given, failed)
}

// DEC-7649 item 1 and choice (a): a sound file asked for by name is fetched
// from the file of that name in the channel's folder, asked for as the
// project's type or an octet stream, and given unread when it is served as
// either.
#[test]
fn a_sound_file_by_name_is_fetched_from_the_channels_folder() {
    for media in ["application/x-teletext-audio", "application/octet-stream", "Application/X-Teletext-Audio"] {
        let mut harness = harbour(Config::default());
        harness.replay().reply(SITE, ok(media, FILE));
        harness.input(Input::FetchSound { load: 7, name: "clicks_2.ttau" });
        let (given, failed) = sounds_given(&mut harness);
        assert_eq!(given, ["Sound { load: 7, name: \"clicks_2.ttau\""], "{media}: {failed:?}");
        assert_eq!(asked(&mut harness, 2), ["/news/clicks_2.ttau"]);
        let requests = harness.replay().requests_to(SITE);
        assert_eq!(
            header_value(&requests[2], "Accept").as_deref(),
            Some("application/x-teletext-audio, application/octet-stream")
        );
    }
    let mut harness = harbour(Config::default());
    harness.replay().reply(SITE, ok("application/x-teletext-audio", FILE));
    harness.input(Input::FetchSound { load: 1, name: "a.ttau" });
    let records = harness.take();
    assert!(has_event(&records, &format!("Sound {{ load: 1, name: \"a.ttau\", bytes: {FILE:?} }}")), "{records:?}");
}

// DEC-7649 choice (a): any other type is refused, whatever the bytes are.
#[test]
fn a_sound_file_of_another_media_type_is_refused() {
    for (media, named) in [
        (Some("text/plain"), "TextPlain"),
        (Some("text/html"), "Html"),
        (Some("audio/ogg"), "Other"),
        (Some("application/x-teletext-t42"), "T42"),
        (Some("text/javascript"), "JavaScript"),
        (None, "Other"),
    ] {
        let mut harness = harbour(Config::default());
        let header = media.map(|media| format!("Content-Type: {media}"));
        let headers: Vec<&str> = header.iter().map(String::as_str).collect();
        harness.replay().reply(SITE, Reply::Bytes(response("200 OK", &headers, FILE)));
        harness.input(Input::FetchSound { load: 3, name: "a.ttau" });
        let (given, failed) = sounds_given(&mut harness);
        assert_eq!(given, Vec::<String>::new(), "{media:?}");
        assert_eq!(failed, [format!("SoundFailed {{ load: 3, name: \"a.ttau\", failure: MediaType({named}) }}")]);
    }
}

// DEC-7649 item 5: names, not addresses. Anything but a sound file's name
// asks for nothing.
#[test]
fn a_name_that_is_not_a_sound_files_asks_for_nothing() {
    let mut harness = harbour(Config::default());
    for name in [
        "",
        "a",
        "a.js",
        "../a.ttau",
        "sub/a.ttau",
        "/a.ttau",
        "%2e%2e/a.ttau",
        "a.ttau?v=2",
        "a.ttau#x",
        "http://other.example/a.ttau",
        "//other.example/a.ttau",
        "a.TTAU",
        " a.ttau",
    ] {
        harness.input(Input::FetchSound { load: 9, name });
        let (given, failed) = sounds_given(&mut harness);
        assert_eq!(given, Vec::<String>::new());
        assert_eq!(failed, [format!("SoundFailed {{ load: 9, name: {name:?}, failure: SoundName }}")], "{name}");
    }
    assert_eq!(asked(&mut harness, 2), Vec::<String>::new(), "a bad name asks for nothing");
    assert_eq!(harness.replay().requests_to("other.example:80"), Vec::<Vec<u8>>::new());
}

// DEC-7649 item 5: a sound file's request redirected anywhere but to the
// same file is refused, whatever the configuration says of redirects.
#[test]
fn a_sound_file_redirected_out_of_its_folder_is_refused() {
    for redirects_within_channel in [true, false] {
        for location in [
            "http://other.example/news/a.ttau",
            "http://site.example/a.ttau",
            "http://site.example/news/sub/a.ttau",
            "http://site.example/news/b.ttau",
            "http://site.example/news/a.ttau?x=1",
            "http://site.example:8080/news/a.ttau",
        ] {
            let mut harness = harbour(Config { redirects_within_channel, ..Config::default() });
            let header = format!("Location: {location}");
            harness.replay().reply(SITE, Reply::Bytes(response("302 Found", &[header.as_str()], b"")));
            harness.input(Input::FetchSound { load: 2, name: "a.ttau" });
            let records = harness.take();
            assert!(!has_event(&records, "Sound {"), "{location}: {records:?}");
            assert!(!has_event(&records, "RedirectToOtherChannel"), "{location}: {records:?}");
            assert!(
                has_event(&records, "SoundFailed { load: 2, name: \"a.ttau\", failure: SoundOutsideChannel }"),
                "{location}: {records:?}"
            );
            assert_eq!(asked(&mut harness, 2), ["/news/a.ttau"], "{location}: nothing more is asked for");
            assert_eq!(harness.replay().requests_to("other.example:80"), Vec::<Vec<u8>>::new(), "{location}");
        }
    }
}

/// A harness whose body buffer holds `body` bytes, with the channel open.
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
    harness.replay().reply(SITE, json_response(br#"{"name":"Harbour"}"#));
    harness.replay().reply(SITE, not_found());
    harness.open_channel("http://site.example/news/");
    harness.take();
    harness.replay().chunk = 4096;
    harness
}

// The design of DEC-7649, section 3.4: a sound file is bounded at
// `MAX_SOUND_FILE_BYTES`, whatever room the port's buffer has.
#[test]
fn a_sound_file_is_bounded_at_a_mebibyte() {
    assert_eq!(MAX_SOUND_FILE_BYTES, 1_048_576);
    let mut harness = harbour_with_body(2 * MAX_SOUND_FILE_BYTES);
    harness.replay().reply(SITE, ok("application/octet-stream", &std::vec![0_u8; MAX_SOUND_FILE_BYTES]));
    harness.input(Input::FetchSound { load: 4, name: "big.ttau" });
    let (given, _) = sounds_given(&mut harness);
    assert_eq!(given.len(), 1);
    let mut harness = harbour_with_body(2 * MAX_SOUND_FILE_BYTES);
    harness.replay().reply(SITE, ok("application/octet-stream", &std::vec![0_u8; MAX_SOUND_FILE_BYTES + 1]));
    harness.input(Input::FetchSound { load: 4, name: "big.ttau" });
    let (given, failed) = sounds_given(&mut harness);
    assert_eq!(given, Vec::<String>::new());
    assert_eq!(failed, ["SoundFailed { load: 4, name: \"big.ttau\", failure: Http(BodyTooLarge) }"]);
}

// Loads waiting are bounded: while one is fetched and two wait, a fourth
// is refused, and the three are fetched in turn.
#[test]
fn at_most_two_sound_files_wait() {
    let mut harness = harbour(Config::default());
    for _ in 0..3 {
        harness.replay().reply(SITE, ok("application/octet-stream", FILE));
    }
    // Asked for together, before the fetch connection has answered any:
    // the first is under way at once.
    for (load, name) in [(1, "a.ttau"), (2, "b.ttau"), (3, "c.ttau"), (4, "d.ttau")] {
        harness.handle(Input::FetchSound { load, name });
    }
    harness.settle();
    let (given, failed) = sounds_given(&mut harness);
    assert_eq!(
        given,
        ["Sound { load: 1, name: \"a.ttau\"", "Sound { load: 2, name: \"b.ttau\"", "Sound { load: 3, name: \"c.ttau\""]
    );
    assert_eq!(failed, ["SoundFailed { load: 4, name: \"d.ttau\", failure: QueueFull }"]);
}

// A port with no channel open, or a live one, loads no sound file.
#[test]
fn no_sound_file_without_a_channel_that_runs_scripts() {
    let mut harness = site_harness(Config::default());
    harness.input(Input::FetchSound { load: 5, name: "a.ttau" });
    let (given, failed) = sounds_given(&mut harness);
    assert_eq!(given, Vec::<String>::new());
    assert_eq!(failed, ["SoundFailed { load: 5, name: \"a.ttau\", failure: NoService }"]);
}
