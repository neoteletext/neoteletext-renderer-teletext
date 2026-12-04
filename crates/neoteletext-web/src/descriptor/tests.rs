#![allow(
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good"
)]
//! The tests of the service descriptor and a channel's settings.

use super::*;
use neoteletext_core::types::SubCode;

/// A channel's entry file's address.
fn settings_address(scheme: &str) -> Url {
    Url::parse(&std::format!("{scheme}://example.org/ceefax/{}", crate::channel::SETTINGS_FILE)).unwrap()
}

const VALID: &str = r#"{
        "name": "Example Teletext",
        "initial_page": "100",
        "page_template": "/ttx/pages/{mpp}/{sub}?m={m}&p={pp}",
        "push": { "address": "wss://example.org/ttx/push" },
        "region": 2,
        "services": [
            { "name": "weather", "display_name": "Weather é", "descriptor": "https://weather.example/ttx.json" },
            { "name": "news-2", "display_name": "News", "descriptor": "/other/ttx.json" }
        ]
    }"#;

fn base() -> Url {
    Url::parse("https://example.org/ttx/service.json").unwrap()
}

#[test]
fn valid_descriptor() {
    let descriptor = Descriptor::parse(VALID.as_bytes(), &base()).unwrap();
    assert_eq!(descriptor.name.as_str(), "Example Teletext");
    assert_eq!(descriptor.initial_page.mpp(), 0x100);
    assert_eq!(descriptor.region, Some(2));
    let page = PageAddress::from_mpp(0x8A5).unwrap();
    assert_eq!(
        descriptor.page_url(page, Some(SubCode::new(0x12))).unwrap().as_str(),
        "https://example.org/ttx/pages/8A5/0012?m=8&p=A5"
    );
    assert_eq!(descriptor.page_url(page, None).unwrap().as_str(), "https://example.org/ttx/pages/8A5/0000?m=8&p=A5");
    assert_eq!(descriptor.push().unwrap().as_str(), "wss://example.org/ttx/push");
    let weather = descriptor.service("weather").unwrap();
    assert_eq!(weather.display_name.as_str(), "Weather \u{e9}");
    assert_eq!(descriptor.service_address(weather), "https://weather.example/ttx.json");
    let news = descriptor.service("news-2").unwrap();
    assert_eq!(descriptor.service_address(news), "https://example.org/other/ttx.json");
    assert!(descriptor.service("sport").is_none());
}

#[test]
fn minimal_descriptor() {
    let json = br#"{"name":"S","initial_page":"1A0","page_template":"http://s.example/{mpp}"}"#;
    let base = Url::parse("http://s.example/d.json").unwrap();
    let descriptor = Descriptor::parse(json, &base).unwrap();
    assert!(descriptor.push().is_none());
    assert_eq!(descriptor.region, None);
}

#[test]
fn malformed_descriptors() {
    let plain = Url::parse("http://s.example/d.json").unwrap();
    let cases: [(&str, DescriptorError); 19] = [
        ("[]", DescriptorError::Invalid(Member::Document)),
        (r#"{"initial_page":"100","page_template":"/{mpp}"}"#, DescriptorError::Missing(Member::Name)),
        (r#"{"name":"S","page_template":"/{mpp}"}"#, DescriptorError::Missing(Member::InitialPage)),
        (r#"{"name":"S","initial_page":"100"}"#, DescriptorError::Missing(Member::PageTemplate)),
        (
            r#"{"name":"S","name":"T","initial_page":"100","page_template":"/{mpp}"}"#,
            DescriptorError::Duplicate(Member::Name),
        ),
        (r#"{"name":"S","initial_page":"100","page_template":"/{mpp}","x":1}"#, DescriptorError::Unknown),
        (
            r#"{"name":"S","initial_page":"900","page_template":"/{mpp}"}"#,
            DescriptorError::Invalid(Member::InitialPage),
        ),
        (r#"{"name":"S","initial_page":100,"page_template":"/{mpp}"}"#, DescriptorError::Invalid(Member::InitialPage)),
        (r#"{"name":"","initial_page":"100","page_template":"/{mpp}"}"#, DescriptorError::Invalid(Member::Name)),
        (r#"{"name":"S","initial_page":"100","page_template":"/{page}"}"#, DescriptorError::Placeholder),
        (r#"{"name":"S","initial_page":"100","page_template":"/{mpp"}"#, DescriptorError::Placeholder),
        (r#"{"name":"S","initial_page":"100","page_template":"/mpp}"}"#, DescriptorError::Placeholder),
        (r#"{"name":"S","initial_page":"100","page_template":"http://1.2.3.{pp}/x"}"#, DescriptorError::Placeholder),
        (r#"{"name":"S","initial_page":"100","page_template":"//p{m}.example/x"}"#, DescriptorError::Placeholder),
        (
            r#"{"name":"S","initial_page":"100","page_template":"ftp://s.example/{mpp}"}"#,
            DescriptorError::Address(Member::PageTemplate, UrlError::Scheme),
        ),
        (
            r#"{"name":"S","initial_page":"100","page_template":"/{mpp}","region":16}"#,
            DescriptorError::Invalid(Member::Region),
        ),
        (
            r#"{"name":"S","initial_page":"100","page_template":"/{mpp}","push":{"address":"/p"}}"#,
            DescriptorError::Invalid(Member::PushAddress),
        ),
        (
            r#"{"name":"S","initial_page":"100","page_template":"/{mpp}","services":[{"name":"a b","display_name":"A","descriptor":"/a"}]}"#,
            DescriptorError::Invalid(Member::ServiceName),
        ),
        (
            r#"{"name":"S","initial_page":"100","page_template":"/{mpp}","services":[{"name":"a","descriptor":"/a"}]}"#,
            DescriptorError::Missing(Member::ServiceDisplayName),
        ),
    ];
    for (json, error) in cases {
        assert_eq!(Descriptor::parse(json.as_bytes(), &plain).map(|d| d.initial_page), Err(error), "{json}");
    }
    assert!(matches!(Descriptor::parse(b"{\"name\":", &plain), Err(DescriptorError::Json(_))));
}

/// RULE-49 (REQ-6528): `push.input` and `push.wheel` are withdrawn. A
/// descriptor that still has them reads, whatever they hold, and they
/// mean nothing: a page's rule table is the only thing that asks for
/// input.
#[test]
fn the_withdrawn_input_and_wheel_members_mean_nothing() {
    let plain = Url::parse("http://s.example/service.json").unwrap();
    let with =
        |push: &str| std::format!(r#"{{"name":"S","initial_page":"100","page_template":"/{{mpp}}","push":{push}}}"#);
    let parse = |push: &str| Descriptor::parse(with(push).as_bytes(), &plain).map(|d| d.push_takes_messages());
    for push in [
        r#"{"address":"ws://s.example/p"}"#,
        r#"{"address":"ws://s.example/p","input":true,"wheel":true}"#,
        r#"{"address":"ws://s.example/p","input":false}"#,
        r#"{"address":"ws://s.example/p","wheel":true}"#,
        r#"{"address":"ws://s.example/p","input":"yes","wheel":[1,{"a":null}],"input":true}"#,
    ] {
        assert_eq!(parse(push), Ok(true), "{push}");
    }
    assert_eq!(parse(r#"{"address":"ws://s.example/p","other":true}"#), Err(DescriptorError::Unknown));
    assert!(matches!(parse(r#"{"address":"ws://s.example/p","input":"#), Err(DescriptorError::Json(_))));
}

/// Finding F-90 (DOC-1865): the input session's messages go back only to
/// a push WebSocket on the descriptor's own origin. A service's
/// descriptor could send them to any origin; a channel's push was already
/// held to its own. A push on another origin is still read.
#[test]
fn messages_go_only_to_the_descriptors_own_origin() {
    let plain = Url::parse("http://s.example/service.json").unwrap();
    let with =
        |push: &str| std::format!(r#"{{"name":"S","initial_page":"100","page_template":"/{{mpp}}","push":{push}}}"#);
    let parse = |push: &str| Descriptor::parse(with(push).as_bytes(), &plain).map(|d| d.push_takes_messages());
    assert_eq!(parse(r#"{"address":"ws://s.example/p"}"#), Ok(true));
    assert_eq!(parse(r#"{"address":"ws://keys.example/p","input":true}"#), Ok(false));
    assert_eq!(parse(r#"{"address":"ws://s.example:8080/p"}"#), Ok(false), "another port is another origin");
}

/// REQ-420 (REQ-SEC-007): a descriptor fetched over HTTPS that names a
/// plain `http://` or `ws://` address is rejected.
#[test]
fn https_descriptor_cannot_name_plain_addresses() {
    let cases: [(&str, Member); 3] = [
        (r#"{"name":"S","initial_page":"100","page_template":"http://example.org/{mpp}"}"#, Member::PageTemplate),
        (
            r#"{"name":"S","initial_page":"100","page_template":"/{mpp}","push":{"address":"ws://example.org/p"}}"#,
            Member::PushAddress,
        ),
        (
            r#"{"name":"S","initial_page":"100","page_template":"/{mpp}","services":[{"name":"a","display_name":"A","descriptor":"http://a.example/"}]}"#,
            Member::ServiceDescriptor,
        ),
    ];
    for (json, member) in cases {
        assert_eq!(
            Descriptor::parse(json.as_bytes(), &base()).map(|d| d.initial_page),
            Err(DescriptorError::Downgrade(member)),
            "{json}"
        );
    }
}

/// the web-native concept section 5 item 4: aliases lead a page
/// number to a named service's page or to an address.
#[test]
fn aliases() {
    let json = r#"{"name":"A","initial_page":"100","page_template":"/{mpp}.t42",
            "aliases":{"300":"weather:300","400":"https://sport.example/400.t42"}}"#;
    let descriptor = Descriptor::parse(json.as_bytes(), &base()).unwrap();
    let target = |mpp| descriptor.alias(PageAddress::from_mpp(mpp).unwrap()).map(|a| descriptor.alias_target(a));
    assert_eq!(target(0x300), Some("weather:300"));
    assert_eq!(target(0x400), Some("https://sport.example/400.t42"));
    assert_eq!(target(0x500), None);
}

#[test]
fn refresh_interval() {
    let head = r#"{"name":"A","initial_page":"100","page_template":"/{mpp}.t42","refresh":"#;
    let parse = |value: &str| Descriptor::parse(std::format!("{head}{value}}}").as_bytes(), &base());
    assert_eq!(parse("60").unwrap().refresh_seconds, Some(60));
    for bad in ["1", "100000", "\"60\"", "-5", "6.5"] {
        assert_eq!(parse(bad).map(|_| ()), Err(DescriptorError::Invalid(Member::Refresh)), "{bad}");
    }
}

#[test]
fn bad_aliases_reject_the_descriptor() {
    let head = r#"{"name":"A","initial_page":"100","page_template":"/{mpp}.t42","aliases":"#;
    for (aliases, error) in [
        (r#"{"30":"w:300"}"#, DescriptorError::Invalid(Member::Aliases)),
        (r#"{"300":"w:3000"}"#, DescriptorError::Invalid(Member::Aliases)),
        (r#"{"300":"w w:300"}"#, DescriptorError::Invalid(Member::Aliases)),
        (r#"{"300":"http://plain.example/300.t42"}"#, DescriptorError::Downgrade(Member::Aliases)),
        (r#"{"300":"wss://x.example/300.t42"}"#, DescriptorError::Invalid(Member::Aliases)),
        (r#"{"300":"w:300","300":"w:301"}"#, DescriptorError::Duplicate(Member::Aliases)),
        (r#"["300"]"#, DescriptorError::Invalid(Member::Aliases)),
        // Without `://` a target is `name:mpp`; a path alone is neither.
        (r#"{"300":"/local/300.t42"}"#, DescriptorError::Invalid(Member::Aliases)),
    ] {
        let json = std::format!("{head}{aliases}}}");
        assert_eq!(Descriptor::parse(json.as_bytes(), &base()).map(|_| ()), Err(error), "{aliases}");
    }
    let many: std::vec::Vec<std::string::String> =
        (0..=MAX_ALIASES).map(|n| std::format!(r#""{:03X}":"w:100""#, 0x100 + n)).collect();
    let json = std::format!("{head}{{{}}}}}", many.join(","));
    assert_eq!(Descriptor::parse(json.as_bytes(), &base()).map(|_| ()), Err(DescriptorError::TooMany(Member::Aliases)));
}

/// Decision E.111: `font`, which named a channel's font, is withdrawn,
/// and refused as every unknown member is (REQ-WEB-024).
/// REQ-1894: a withdrawn member refuses the file.
#[test]
fn a_channel_font_is_an_unknown_member() {
    let base = settings_address("https");
    let sha = "5ee6246b7f9bd197f47ce0741ea799a55ac08af775869a08c085803e02a3f14d";
    let json = std::format!(r#"{{"font":{{"address":"teletext.bdf","sha256":"{sha}"}}}}"#);
    assert_eq!(Descriptor::parse_channel(json.as_bytes(), &base).err(), Some(DescriptorError::Unknown));
}

/// DEC-1738 left the WebSocket as a channel's only live connection, so
/// `push.method` could only ever repeat that and is withdrawn (TODO-1739). It
/// is refused as every unknown member is (REQ-WEB-024), whatever its value and
/// wherever it stands in the object.
/// REQ-1894: a withdrawn member refuses the file.
#[test]
fn a_push_method_is_an_unknown_member() {
    let channel = settings_address("https");
    let service = Url::parse("http://s.example/service.json").unwrap();
    for push in [
        r#""method":"websocket""#,
        r#""method":"websocket","input":true"#,
        r#""input":true,"method":"websocket""#,
        r#""method":"sse""#,
    ] {
        let settings = std::format!(r#"{{"push":{{{push}}}}}"#);
        assert_eq!(
            Descriptor::parse_channel(settings.as_bytes(), &channel).err(),
            Some(DescriptorError::Unknown),
            "{settings}"
        );
    }
    let descriptor = br#"{"name":"S","initial_page":"100","page_template":"/{mpp}","push":{"address":"ws://s.example/p","method":"websocket"}}"#;
    assert_eq!(Descriptor::parse(descriptor, &service).err(), Some(DescriptorError::Unknown));
}

/// A channel is live when its `channel.ttx` has a `push` object, and the
/// object names nothing about the connection: its address is fixed and it is
/// a WebSocket (TODO-1739).
/// REQ-1895: a channel is live only when `channel.ttx` has `push`, and its address is fixed.
#[test]
fn a_push_object_makes_a_channel_live() {
    let base = settings_address("https");
    let old = Descriptor::parse_channel(br#"{"push":{"input":true}}"#, &base).unwrap();
    assert_eq!(old.push().unwrap().as_str(), "wss://example.org/ceefax/push");
    let live = Descriptor::parse_channel(br#"{"push":{}}"#, &base).unwrap();
    assert_eq!(live.push().unwrap().as_str(), "wss://example.org/ceefax/push");
    // RULE-49: the withdrawn `input` changes nothing; a channel's push is
    // on its own origin, so its session's messages go.
    assert!(old.push_takes_messages() && live.push_takes_messages());
    let still = Descriptor::parse_channel(b"{}", &base).unwrap();
    assert!(still.push().is_none() && !still.push_takes_messages());
}

/// REQ-WEB-024: every member optional, no template, linked channels by
/// folder, push on the channel's own origin.
/// REQ-1884: a `channel.ttx` with `page_template` is refused. REQ-1894: each member read, strictly.
#[test]
fn channel_settings() {
    let base = settings_address("https");
    let empty = Descriptor::parse_channel(b"{}", &base).unwrap();
    assert!(empty.is_channel());
    assert_eq!(empty.initial_page.mpp(), 0x100);
    assert_eq!(empty.name.as_str(), "example.org/ceefax");
    assert_eq!(
        Descriptor::parse_channel(br#"{"page_template":"/{mpp}.t42"}"#, &base).err(),
        Some(DescriptorError::NotForChannels(Member::PageTemplate))
    );
    // REQ-1693 item 2: the push address is fixed, and no member can name
    // another.
    assert_eq!(
        Descriptor::parse_channel(br#"{"push":{"address":"wss://example.org/ceefax/push"}}"#, &base).err(),
        Some(DescriptorError::Unknown)
    );
    let push = |json: &[u8], base: &Url| {
        let descriptor = Descriptor::parse_channel(json, base).unwrap();
        std::string::String::from(descriptor.push().unwrap().as_str())
    };
    let websocket = br#"{"push":{}}"#;
    let plain = settings_address("http");
    assert_eq!(push(websocket, &base), "wss://example.org/ceefax/push");
    assert_eq!(push(websocket, &plain), "ws://example.org/ceefax/push");
    let both = br#"{"services":[{"name":"w","display_name":"W","channel":"https://w.example/","descriptor":"https://w.example/d.json"}]}"#;
    assert!(Descriptor::parse_channel(both, &base).is_err());
    let file = br#"{"services":[{"name":"w","display_name":"W","channel":"https://w.example/100.tti"}]}"#;
    assert_eq!(Descriptor::parse_channel(file, &base).err(), Some(DescriptorError::Invalid(Member::ServiceChannel)));
    assert_eq!(Descriptor::parse_channel(br#"{"colour":"red"}"#, &base).err(), Some(DescriptorError::Unknown));
    // A service's descriptor may not name a channel this way.
    let named = br#"{"name":"S","initial_page":"100","page_template":"/{mpp}","services":[{"name":"w","display_name":"W","channel":"https://w.example/"}]}"#;
    assert_eq!(Descriptor::parse(named, &base).err(), Some(DescriptorError::Unknown));
}

/// REQ-513, REQ-1894, DOC-1865: a channel's `initial_page` is three decimal
/// digits, the magazine 1 to 8 first, and anything else is an invalid
/// member that refuses the file. It was read as hexadecimal, so `"1A0"`
/// opened a channel.
#[test]
fn a_channels_initial_page_is_three_decimal_digits() {
    let base = settings_address("https");
    let initial = |page: &str| {
        let json = std::format!(r#"{{"initial_page":"{page}"}}"#);
        Descriptor::parse_channel(json.as_bytes(), &base).map(|descriptor| descriptor.initial_page.mpp())
    };
    assert_eq!(initial("100"), Ok(0x100));
    assert_eq!(initial("899"), Ok(0x899));
    let invalid = Err(DescriptorError::Invalid(Member::InitialPage));
    for page in ["1A0", "1a0", "8FF", "10A", "099", "900", "10", "1000", "+10", " 10"] {
        assert_eq!(initial(page), invalid, "{page}");
    }
}

/// The entries of a channel file's `scripts.pages`, as text.
fn page_entries(json: &str) -> Result<(ChannelScripts, std::vec::Vec<std::string::String>), DescriptorError> {
    let mut entries = std::vec::Vec::new();
    let scripts = page_scripts(json.as_bytes(), &mut |page, subcode, name| {
        let sub = subcode.map_or(std::string::String::new(), |subcode| std::format!("/{:04X}", subcode.value()));
        entries.push(std::format!("{}{sub}={}", core::str::from_utf8(&page.ascii()).unwrap(), name.as_str()));
    })?;
    Ok((scripts, entries))
}

/// neoteletext-common's DEC-7254, DEC-7287 item 9: a channel's file names
/// its own script and the script of each page or sub-page that has one.
#[test]
fn a_channel_file_names_its_scripts() {
    let json = r#"{
        "name": "Harbour",
        "initial_page": "100",
        "scripts": {
            "channel": "channel.js",
            "pages": { "101": "101.js", "110": "boat.js", "1A0/0002": "tides-2.js" }
        }
    }"#;
    let settings = Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).unwrap();
    assert_eq!(settings.name.as_str(), "Harbour");
    let scripts = settings.scripts();
    assert_eq!(scripts.channel.map(|name| std::string::String::from(name.as_str())).as_deref(), Some("channel.js"));
    assert_eq!(scripts.pages, 3);
    assert!(!settings.scripts_ignored());
    let (read, entries) = page_entries(json).unwrap();
    assert_eq!(read, scripts);
    assert_eq!(entries, ["101=101.js", "110=boat.js", "1A0/0002=tides-2.js"]);
    // Each member is optional, and so is the whole.
    for (json, channel, pages) in [
        (r#"{"scripts":{}}"#, false, 0),
        (r#"{"scripts":{"channel":"c.js"}}"#, true, 0),
        (r#"{"scripts":{"pages":{}}}"#, false, 0),
        (r#"{"scripts":{"pages":{"8FF":"a.js","100/3F7E":"b.js","100/0000":"c.js"}}}"#, false, 3),
        (r#"{"scripts":{"pages":{"100":"a.js"},"channel":"c.js"}}"#, true, 1),
    ] {
        let settings = Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).unwrap();
        assert_eq!((settings.scripts().channel.is_some(), settings.scripts().pages), (channel, pages), "{json}");
        assert_eq!(page_entries(json).unwrap().0, settings.scripts(), "{json}");
    }
}

/// A channel file with no `scripts` member reads exactly as before, and
/// names no script.
#[test]
fn a_channel_file_without_scripts_has_none() {
    for json in ["{}", r#"{"name":"Test","initial_page":"100","region":2}"#] {
        let settings = Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).unwrap();
        assert_eq!(settings.scripts(), ChannelScripts::NONE, "{json}");
        assert!(settings.scripts().is_empty());
        assert!(!settings.scripts_ignored());
        assert_eq!(page_entries(json), Ok((ChannelScripts::NONE, std::vec::Vec::new())));
    }
    assert_eq!(
        Descriptor::channel_defaults(&Url::parse("https://example.org/a/").unwrap()).scripts(),
        ChannelScripts::NONE
    );
}

/// DEC-7287 item 9: anything in `scripts` that breaks its form refuses the
/// whole file, as everywhere in it.
#[test]
fn a_scripts_member_that_breaks_its_form_refuses_the_file() {
    let invalid = DescriptorError::Invalid;
    let cases = [
        (r#"{"scripts":[]}"#, invalid(Member::Scripts)),
        (r#"{"scripts":"channel.js"}"#, invalid(Member::Scripts)),
        (r#"{"scripts":null}"#, invalid(Member::Scripts)),
        (r#"{"scripts":{},"scripts":{}}"#, DescriptorError::Duplicate(Member::Scripts)),
        (r#"{"scripts":{"other":1}}"#, DescriptorError::Unknown),
        (r#"{"scripts":{"page":{}}}"#, DescriptorError::Unknown),
        (r#"{"scripts":{"Channel":"a.js"}}"#, DescriptorError::Unknown),
        (r#"{"scripts":{"channel":"a.js","channel":"b.js"}}"#, DescriptorError::Duplicate(Member::ScriptsChannel)),
        (r#"{"scripts":{"pages":{},"pages":{}}}"#, DescriptorError::Duplicate(Member::ScriptsPages)),
        (r#"{"scripts":{"channel":1}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":["a.js"]}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":""}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":".js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a.JS"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a.mjs"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"../a.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"sub/a.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"/a.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"https://other.example/a.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"//other.example/a.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a.js?v=1"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a.js#f"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a%2Fb.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a;b.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":" a.js"}}"#, invalid(Member::ScriptsChannel)),
        // A name written with an escape is refused, even one that would
        // decode to a script name.
        (r#"{"scripts":{"channel":"\u0061.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"a\u002ejs"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"channel":"..\/a.js"}}"#, invalid(Member::ScriptsChannel)),
        (r#"{"scripts":{"pages":[]}}"#, invalid(Member::ScriptsPages)),
        (r#"{"scripts":{"pages":"100"}}"#, invalid(Member::ScriptsPages)),
        (r#"{"scripts":{"pages":{"100":1}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"100":{"script":"a.js"}}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"100":"../a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"100":"https://other.example/a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"100":"a"}}}"#, invalid(Member::ScriptsPage)),
        // Keys are spelled as the channel's file names are.
        (r#"{"scripts":{"pages":{"":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"10":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1000":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"000":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"900":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1a0":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0/2":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0/00002":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0/000a":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0/3F7F":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0/0080":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0/":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0/0002/":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1A0:0002":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{" 100":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"*":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        (r#"{"scripts":{"pages":{"1\u00300":"a.js"}}}"#, invalid(Member::ScriptsPage)),
        // A page named twice, wherever the two stand.
        (r#"{"scripts":{"pages":{"100":"a.js","100":"a.js"}}}"#, DescriptorError::Duplicate(Member::ScriptsPage)),
        (
            r#"{"scripts":{"pages":{"100":"a.js","101":"b.js","1A0/0002":"c.js","101":"d.js"}}}"#,
            DescriptorError::Duplicate(Member::ScriptsPage),
        ),
        (
            r#"{"scripts":{"pages":{"1A0/0002":"a.js","1A0":"b.js","1A0/0002":"c.js"}}}"#,
            DescriptorError::Duplicate(Member::ScriptsPage),
        ),
    ];
    for (json, error) in cases {
        assert_eq!(Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).err(), Some(error), "{json}");
        // The reader of the entries refuses the same file for the same reason.
        assert_eq!(page_entries(json).err(), Some(error), "{json}");
    }
    // A page and its sub-pages are different keys, and so are two sub-pages.
    let json = r#"{"scripts":{"pages":{"1A0":"a.js","1A0/0000":"b.js","1A0/0001":"c.js"}}}"#;
    assert_eq!(Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).unwrap().scripts().pages, 3);
}

/// DEC-7287 item 9: at most 800 entries, the contents file's page bound.
#[test]
fn a_channel_file_names_at_most_eight_hundred_page_scripts() {
    use crate::scripts::MAX_SCRIPT_PAGES;
    assert_eq!(MAX_SCRIPT_PAGES, 800);
    let file = |count: usize| {
        let mut json = std::string::String::from(r#"{"scripts":{"pages":{"#);
        for index in 0..count {
            let (page, sub) = (0x100 + index / 4, index % 4);
            let entry = std::format!("\"{page:03X}/{sub:04X}\":\"p{index}.js\"");
            json.push_str(if index == 0 { "" } else { "," });
            json.push_str(&entry);
        }
        json.push_str("}}}");
        json
    };
    let most = file(MAX_SCRIPT_PAGES);
    assert_eq!(Descriptor::parse_channel(most.as_bytes(), &settings_address("https")).unwrap().scripts().pages, 800);
    let (scripts, entries) = page_entries(&most).unwrap();
    assert_eq!((scripts.pages, entries.len()), (800, 800));
    assert_eq!(entries.first().map(std::string::String::as_str), Some("100/0000=p0.js"));
    assert_eq!(entries.last().map(std::string::String::as_str), Some("1C7/0003=p799.js"));
    let over = file(MAX_SCRIPT_PAGES + 1);
    assert_eq!(
        Descriptor::parse_channel(over.as_bytes(), &settings_address("https")).err(),
        Some(DescriptorError::TooMany(Member::ScriptsPages))
    );
}

/// `scripts` is a member of a channel's file alone: in a service's
/// descriptor it is unknown, as it was before it existed.
#[test]
fn a_services_descriptor_names_no_script() {
    let json = VALID.replacen('{', r#"{"scripts":{"channel":"a.js"},"#, 1);
    assert_eq!(Descriptor::parse(json.as_bytes(), &base()).err(), Some(DescriptorError::Unknown));
    assert_eq!(Descriptor::parse(VALID.as_bytes(), &base()).unwrap().scripts(), ChannelScripts::NONE);
}

/// DEC-7282 item 10: a live channel runs no script. Its `scripts` member
/// is read by the same strict rules and then ignored, wherever `push`
/// stands in the file.
#[test]
fn a_live_channels_scripts_are_ignored() {
    for json in [
        r#"{"push":{},"scripts":{"channel":"c.js","pages":{"100":"a.js"}}}"#,
        r#"{"scripts":{"channel":"c.js","pages":{"100":"a.js"}},"push":{}}"#,
        r#"{"scripts":{"pages":{"100":"a.js"}},"push":{}}"#,
    ] {
        let settings = Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).unwrap();
        assert_eq!(settings.scripts(), ChannelScripts::NONE, "{json}");
        assert!(settings.scripts_ignored(), "{json}");
    }
    let plain = Descriptor::parse_channel(br#"{"push":{}}"#, &settings_address("https")).unwrap();
    assert!(!plain.scripts_ignored(), "a live channel that names no script ignores none");
    let empty = Descriptor::parse_channel(br#"{"push":{},"scripts":{}}"#, &settings_address("https")).unwrap();
    assert!(!empty.scripts_ignored());
    // A bad `scripts` member refuses a live channel's file as any other's.
    assert_eq!(
        Descriptor::parse_channel(br#"{"push":{},"scripts":{"channel":"../a.js"}}"#, &settings_address("https")).err(),
        Some(DescriptorError::Invalid(Member::ScriptsChannel))
    );
}

/// Independent review of work package C1 (TODO-7290): the largest
/// `scripts` member the rules allow, 800 sub-page keys each naming a
/// script of the longest name, written without spaces, fits within the
/// channel file's 64 KiB bound with room left for the other members; and
/// the reader takes every entry of it.
#[test]
fn the_largest_scripts_member_fits_the_channel_files_bound() {
    use crate::consts::DEFAULT_CHANNEL_FILE_LIMIT;
    use crate::scripts::MAX_SCRIPT_PAGES;
    use neoteletext_core::consts::MAX_SCRIPT_STEM;
    let mut json = std::string::String::from(r#"{"name":"Largest","initial_page":"100","scripts":{"channel":""#);
    json.push_str(&"c".repeat(MAX_SCRIPT_STEM));
    json.push_str(r#".js","pages":{"#);
    for index in 0..MAX_SCRIPT_PAGES {
        let (page, sub) = (0x100 + index / 8, 0x3F70 + index % 8);
        if index != 0 {
            json.push(',');
        }
        let entry = std::format!("\"{page:03X}/{sub:04X}\":\"{index:0>MAX_SCRIPT_STEM$}.js\"");
        json.push_str(&entry);
    }
    json.push_str("}}}");
    assert!(json.len() <= DEFAULT_CHANNEL_FILE_LIMIT, "{} bytes", json.len());
    let settings = Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).unwrap();
    assert_eq!(settings.scripts().pages, MAX_SCRIPT_PAGES);
    let (_, entries) = page_entries(&json).unwrap();
    assert_eq!(entries.len(), MAX_SCRIPT_PAGES);
    assert_eq!(entries.first(), Some(&std::format!("100/3F70={:0>64}.js", 0)));
    assert_eq!(entries.last(), Some(&std::format!("163/3F77={:0>64}.js", MAX_SCRIPT_PAGES - 1)));
}

/// Keys that look like a page's spelling but are not it are refused:
/// written with an escape, in fullwidth digits, with a sign, a space or a
/// second mark; and a sub-page key spelled with an escaped mark.
#[test]
fn a_scripts_key_that_only_looks_like_a_page_is_refused() {
    let bs = char::from(0x5C_u8);
    let escaped = [std::format!("10{bs}u0030"), std::format!("100{bs}/0002"), std::format!("{bs}u0031A0")];
    for key in escaped.iter().map(std::string::String::as_str).chain([
        "\u{ff11}\u{ff10}\u{ff10}",
        "\u{ff11}A0",
        "+100",
        "100 ",
        "100//0002",
        "100/0002/0003",
        "100/+002",
        "100/ 002",
        "100/0x02",
        "100.tti",
        "100/0002.t42",
        "0x100",
    ]) {
        let json = std::format!(r#"{{"scripts":{{"pages":{{"{key}":"a.js"}}}}}}"#);
        assert_eq!(
            Descriptor::parse_channel(json.as_bytes(), &settings_address("https")).err(),
            Some(DescriptorError::Invalid(Member::ScriptsPage)),
            "{key:?}"
        );
    }
    // A member's name, unlike a key of `scripts.pages` or a script's name,
    // is compared after its escapes are decoded, as RFC 8259 section 8.3
    // compares strings and as every other member of the file is read: an
    // escaped `channel` is the member `channel`, and a second one is the
    // same member named twice.
    let escaped_channel = std::format!(r#"{{"scripts":{{"chann{bs}u0065l":"a.js"}}}}"#);
    let settings = Descriptor::parse_channel(escaped_channel.as_bytes(), &settings_address("https")).unwrap();
    assert_eq!(
        settings.scripts().channel.map(|name| std::string::String::from(name.as_str())).as_deref(),
        Some("a.js")
    );
    let twice = std::format!(r#"{{"scripts":{{"channel":"a.js","chann{bs}u0065l":"b.js"}}}}"#);
    assert_eq!(
        Descriptor::parse_channel(twice.as_bytes(), &settings_address("https")).err(),
        Some(DescriptorError::Duplicate(Member::ScriptsChannel))
    );
    assert_eq!(
        Descriptor::parse_channel(br#"{"Scripts":{}}"#, &settings_address("https")).err(),
        Some(DescriptorError::Unknown)
    );
}
