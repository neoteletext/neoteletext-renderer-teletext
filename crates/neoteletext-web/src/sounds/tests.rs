//! The rules on a channel's sound files, each in its one function
//! (neoteletext-common's DEC-7649 items 1 and 5, choice (a)).
#![allow(
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good"
)]

use super::*;

fn at(text: &str) -> Url {
    Url::parse(text).unwrap()
}

fn name(text: &str) -> SoundName {
    SoundName::parse(text.as_bytes()).unwrap()
}

// DEC-7649 item 1: a sound file's address is the file of its name directly
// in the channel's folder, always inside the channel (REQ-3518).
#[test]
fn a_sound_files_address_is_its_file_in_the_channels_folder() {
    let longest = std::format!("{}.ttau", "a".repeat(MAX_SOUND_STEM));
    for folder in ["https://h.example/", "https://h.example/news/", "http://h.example:8080/~ann/v1.2/"] {
        let folder = at(folder);
        for text in ["a.ttau", "sounds.ttau", "0265-05.ttau", longest.as_str()] {
            let url = sound_url(&folder, name(text)).unwrap();
            assert_eq!(url.as_str(), std::format!("{}{text}", folder.as_str()));
            assert!(channel::is_inside(&folder, &url), "{url:?}");
            assert!(may_load(&folder, name(text), &url), "{url:?}");
            assert_eq!((url.query(), url.fragment()), (None, None));
        }
    }
}

// DEC-7649 item 5: names, not addresses; a sound file loads from its one
// file and from nowhere else, as a script does.
#[test]
fn a_sound_file_loads_from_nowhere_else() {
    let folder = at("http://h.example/news/");
    let clip = name("clip.ttau");
    assert!(may_load(&folder, clip, &at("http://h.example/news/clip.ttau")));
    // REQ-WEB-021: the same file after an upgrade to https.
    assert!(may_load(&folder, clip, &at("https://h.example/news/clip.ttau")));
    for outside in [
        "http://other.example/news/clip.ttau",
        "http://h.example:8080/news/clip.ttau",
        "http://h.example/clip.ttau",
        "http://h.example/news/sub/clip.ttau",
        "http://h.example/news/other.ttau",
        "http://h.example/news/clip.js",
        "http://h.example/news/clip.ttau?x",
        "http://h.example/news/clip.ttau#x",
        "http://h.example/news/%63lip.ttau",
        "http://h.example/news/CLIP.ttau",
        "ws://h.example/news/clip.ttau",
        "wss://h.example/news/clip.ttau",
    ] {
        assert!(!may_load(&folder, clip, &at(outside)), "{outside}");
    }
    // A script of the same stem is another file.
    assert!(!crate::scripts::may_load(
        &folder,
        crate::scripts::ScriptName::parse(b"clip.js").unwrap(),
        &at("http://h.example/news/clip.ttau")
    ));
    // No fall from https to http.
    let secure = at("https://h.example/news/");
    assert!(!may_load(&secure, clip, &at("http://h.example/news/clip.ttau")));
}

// DEC-7649 choice (a): the project's own type or a plain octet stream,
// and nothing else.
#[test]
fn only_the_teletext_audio_type_or_an_octet_stream_is_accepted() {
    assert!(media_accepted(MediaType::TeletextAudio));
    assert!(media_accepted(MediaType::OctetStream));
    for media in [
        MediaType::Tti,
        MediaType::T42,
        MediaType::TextPlain,
        MediaType::Json,
        MediaType::FontBdf,
        MediaType::Html,
        MediaType::JavaScript,
        MediaType::Other,
    ] {
        assert!(!media_accepted(media), "{media:?}");
    }
    assert_eq!(MediaType::classify(b"application/x-teletext-audio"), MediaType::TeletextAudio);
    assert_eq!(MediaType::classify(b"Application/X-Teletext-Audio; q=1"), MediaType::TeletextAudio);
    assert_eq!(MediaType::classify(b"application/x-teletext-audiox"), MediaType::Other);
    assert_eq!(MediaType::classify(b"audio/ogg"), MediaType::Other);
}
