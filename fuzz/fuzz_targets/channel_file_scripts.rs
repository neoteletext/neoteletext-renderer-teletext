//! The three ways a script is named (neoteletext-common's DEC-7254 and
//! DEC-7255; DEC-7287 items 9 and 10; REQ-TST-040): the member `scripts`
//! of a channel's `channel.ttx`, a TTI file's `JS` line and a `SCRIPT_REF`
//! record. Each reader is given the same bytes, and of each the target
//! holds:
//!
//! - it never panics;
//! - every name it gives is a script name by the one rule, and the address
//!   made for it is the file of that name directly in the channel's
//!   folder, inside the channel by the engine's one rule (DEC-7264 item 5):
//!   nothing a reader accepts leaves the folder;
//! - a `channel.ttx` gives at most `MAX_SCRIPT_PAGES` entries, no page
//!   twice, the same from both of its readers, all of which fit the
//!   agent's table and are found there by exactly their own page and
//!   sub-code; and a live channel's are ignored;
//! - a TTI sub-page has at most one script;
//! - a `SCRIPT_REF` record is accepted only as its writer writes it: what
//!   was read is written to the same bytes and reads back as it was;
//! - `may_load` passes, of any address, only the script's own file in the
//!   folder over `http` or `https`, at the folder's origin or its upgrade.
//!
//! A sound file's name (neoteletext-common's DEC-7649 item 1) is the same
//! grammar with `.ttau`, held to the same rules: the bytes read as a sound
//! file's name give a name whose address is its file in the folder, and
//! `sounds::may_load` passes only that file.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_core::consts::PACKET_BYTES;
use neoteletext_core::packet::Packet;
use neoteletext_core::types::{PageAddress, ScriptName, SoundName, SubCode};
use neoteletext_formats::item::{Item, Reader};
use neoteletext_formats::tti::TtiReader;
use neoteletext_web::channel::is_inside;
use neoteletext_web::descriptor::{ChannelScripts, Descriptor, page_scripts};
use neoteletext_web::records::script_ref::{FIXED, MAX_BYTES, MIN_BYTES, encode, read};
use neoteletext_web::records::{ChannelRecord, Read, RecordReader, TYPE_SCRIPT_REF, write_packets};
use neoteletext_web::scripts::{MAX_SCRIPT_PAGES, MAX_TABLE_BYTES, may_load, script_url, table_add, table_find};
use neoteletext_web::sounds;
use neoteletext_web::url::{Scheme, Url};

/// A name a reader gave: a script name, whose address is its file in the
/// channel's folder and nowhere else.
fn stays_in_the_folder(folder: &Url, name: ScriptName) {
    let text = name.as_str();
    assert_eq!(ScriptName::parse(text.as_bytes()), Some(name), "a name given is a script name");
    assert!(!text.bytes().any(|byte| matches!(byte, b'/' | b'\\' | b'%' | b'?' | b'#' | b';' | b':')));
    let url = script_url(folder, name).expect("a script name joins a folder");
    assert!(is_inside(folder, &url), "{url:?} is outside {folder:?}");
    assert_eq!(url.path().strip_prefix(folder.path()), Some(text), "the file of that name, directly in the folder");
    assert!(url.query().is_none() && url.fragment().is_none());
    assert!(may_load(folder, name, &url));
}

/// A sound file's name, read from the bytes whole and from the bytes before
/// a line feed: if the grammar takes it, its address is its file in the
/// folder and nowhere else, and it is never also a script's name.
fn sound_names(data: &[u8], folder: &Url) {
    let line = data.split(|&byte| byte == b'\n').next().unwrap_or(&[]);
    for text in [data, line] {
        let Some(name) = SoundName::parse(text) else { continue };
        assert_eq!(name.as_bytes(), text, "a name is kept as written");
        assert!(ScriptName::parse(text).is_none(), "a sound file's name is not a script's");
        assert!(!text.iter().any(|byte| matches!(byte, b'/' | b'\\' | b'%' | b'?' | b'#' | b';' | b':')));
        let url = sounds::sound_url(folder, name).expect("a sound file's name joins a folder");
        assert!(is_inside(folder, &url), "{url:?} is outside {folder:?}");
        assert_eq!(url.path().strip_prefix(folder.path()), Some(name.as_str()), "the file, directly in the folder");
        assert!(url.query().is_none() && url.fragment().is_none());
        assert!(sounds::may_load(folder, name, &url));
    }
}

/// `sounds::may_load` of an arbitrary address, as `may_load_only_its_file`
/// holds a script's: the bytes before the first line feed are a sound
/// file's name and the rest an address.
fn sound_may_load_only_its_file(data: &[u8], folder: &Url) {
    let Some(split) = data.iter().position(|&byte| byte == b'\n') else { return };
    let (name, rest) = data.split_at(split);
    let Some(name) = SoundName::parse(name) else { return };
    let Some(text) = rest.get(1..).and_then(|text| core::str::from_utf8(text).ok()) else { return };
    let Ok(url) = folder.join(text) else { return };
    if !sounds::may_load(folder, name, &url) {
        return;
    }
    let file = sounds::sound_url(folder, name).expect("a sound file's name joins a folder");
    assert!(matches!(url.scheme(), Scheme::Http | Scheme::Https), "{url:?} is not fetched over HTTP");
    assert_eq!(url.host_text(), folder.host_text(), "{url:?} is on another host");
    assert_eq!(url.path(), file.path(), "{url:?} is not the file of {name:?}");
    assert!(url.query().is_none() && url.fragment().is_none(), "{url:?} has a query or a fragment");
}

fn channel_file(data: &[u8], folder: &Url) {
    let Ok(base) = folder.join("channel.ttx") else { return };
    let mut entries: Vec<(PageAddress, Option<SubCode>, ScriptName)> = Vec::new();
    let read = page_scripts(data, &mut |page, subcode, name| entries.push((page, subcode, name)));
    let Ok(descriptor) = Descriptor::parse_channel(data, &base) else { return };
    // What the strict reader accepted, the reader of the entries reads too.
    let named = read.expect("an accepted file's entries are read");
    assert_eq!(named.pages, entries.len());
    assert!(entries.len() <= MAX_SCRIPT_PAGES);
    if descriptor.push().is_some() {
        assert_eq!(descriptor.scripts(), ChannelScripts::NONE, "a live channel runs no script");
        assert_eq!(descriptor.scripts_ignored(), !named.is_empty());
    } else {
        assert_eq!(descriptor.scripts(), named);
        assert!(!descriptor.scripts_ignored());
    }
    if let Some(name) = named.channel {
        stays_in_the_folder(folder, name);
    }
    let mut table = vec![0_u8; MAX_TABLE_BYTES];
    let mut used = 0;
    for &(page, subcode, name) in &entries {
        stays_in_the_folder(folder, name);
        assert!(subcode.is_none_or(|subcode| !subcode.is_any()));
        used = table_add(&mut table, used, page, subcode, name).expect("every table a file gives fits");
    }
    let table = &table[..used];
    for &(page, subcode, name) in &entries {
        // No page twice, so the first entry found is the only one.
        assert_eq!(table_find(table, page, subcode), Some(name));
        let same = entries.iter().filter(|entry| (entry.0, entry.1) == (page, subcode)).count();
        assert_eq!(same, 1, "a page is named once");
    }
}

fn tti(data: &[u8], folder: &Url) {
    let mut reader = TtiReader::new();
    let mut out = |item: Item<'_>| {
        if let Item::Page(page) = item
            && let Some(name) = page.script
        {
            stays_in_the_folder(folder, name);
        }
    };
    reader.feed(data, &mut out);
    reader.finish(&mut out);
}

fn script_ref(data: &[u8], folder: &Url) {
    // The bytes as a file's packets: whatever record the reader gives.
    let mut reader = RecordReader::new();
    for &bytes in data.as_chunks::<PACKET_BYTES>().0 {
        if let Read::Record(ChannelRecord::ScriptRef(record)) = reader.push(&Packet { bytes }) {
            stays_in_the_folder(folder, record.name);
        }
    }
    // The bytes as one record's body.
    let Ok(record) = read(data) else { return };
    assert!((MIN_BYTES..=MAX_BYTES).contains(&data.len()));
    assert_eq!(data.len(), FIXED + record.name.as_bytes().len());
    assert!(!record.subcode.is_any());
    stays_in_the_folder(folder, record.name);
    let mut written: Vec<Packet> = Vec::new();
    encode(record, 0, 0, &mut |packet| written.push(packet)).expect("what was read is written");
    let mut same: Vec<Packet> = Vec::new();
    write_packets(TYPE_SCRIPT_REF, data, 0, 0, &mut |packet| same.push(packet)).expect("the body fits a record");
    assert!(written == same, "what was read is written to the same bytes");
    let mut reader = RecordReader::new();
    let mut back = false;
    for packet in &written {
        if let Read::Record(ChannelRecord::ScriptRef(again)) = reader.push(packet) {
            back = again == record;
        }
    }
    assert!(back, "what was written reads back as it was read");
}

/// `may_load` of an arbitrary address (TODO-7342, engine commit 88c64cc6):
/// the bytes before the first line feed are a script's name and the rest
/// an address, absolute or relative to the folder. What the rule passes is
/// the file of that name in the folder, over `http` or `https`, with no
/// query or fragment, at the folder's own origin or, for a plain `http`
/// folder on the default port, the same host over `https` on its default
/// port (REQ-WEB-021); nothing else.
fn may_load_only_its_file(data: &[u8], folder: &Url) {
    let Some(split) = data.iter().position(|&byte| byte == b'\n') else { return };
    let (name, rest) = data.split_at(split);
    let Some(name) = ScriptName::parse(name) else { return };
    let Some(text) = rest.get(1..).and_then(|text| core::str::from_utf8(text).ok()) else { return };
    let Ok(url) = folder.join(text) else { return };
    if !may_load(folder, name, &url) {
        return;
    }
    let file = script_url(folder, name).expect("a script name joins a folder");
    assert!(matches!(url.scheme(), Scheme::Http | Scheme::Https), "{url:?} is not fetched over HTTP");
    assert_eq!(url.host_text(), folder.host_text(), "{url:?} is on another host");
    assert_eq!(url.path(), file.path(), "{url:?} is not the file of {name:?}");
    assert!(url.query().is_none() && url.fragment().is_none(), "{url:?} has a query or a fragment");
    let same_origin = url.scheme() == folder.scheme() && url.port() == folder.port();
    let upgraded = folder.scheme() == Scheme::Http
        && url.scheme() == Scheme::Https
        && folder.port() == Scheme::Http.default_port()
        && url.port() == Scheme::Https.default_port();
    assert!(same_origin || upgraded, "{url:?} is at another origin than {folder:?}");
}

fuzz_target!(|data: &[u8]| {
    let Ok(folder) = Url::parse("https://example.org/harbour/") else { return };
    channel_file(data, &folder);
    tti(data, &folder);
    script_ref(data, &folder);
    may_load_only_its_file(data, &folder);
    sound_names(data, &folder);
    sound_may_load_only_its_file(data, &folder);
    // A plain folder, where the upgrade to https is the one other origin.
    let Ok(plain) = Url::parse("http://example.org/harbour/") else { return };
    may_load_only_its_file(data, &plain);
    sound_may_load_only_its_file(data, &plain);
});
