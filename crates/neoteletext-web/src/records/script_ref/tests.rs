//! The `SCRIPT_REF` record, type 37 (neoteletext-common's DEC-7255;
//! DEC-7287 item 10).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good, indexing into data it built to a known size and `panic!` on outcomes it rules out"
)]

use std::vec::Vec;

use super::*;
use crate::records::{ChannelRecord, Read, RecordReader, TYPE_PAINT, read_record, write_packets};
use neoteletext_audio::record::write;

const PAGE: u16 = 0x1A0;
const SUB: u16 = 0x0002;

/// A body of these fields, in the record's order, the length byte as given.
fn body(page: u16, sub: u16, reserved: u8, length: u8, name: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&page.to_be_bytes());
    bytes.extend_from_slice(&sub.to_be_bytes());
    bytes.extend_from_slice(&[reserved, length]);
    bytes.extend_from_slice(name);
    bytes
}

fn named(name: &str) -> Vec<u8> {
    body(PAGE, SUB, 0, u8::try_from(name.len()).unwrap(), name.as_bytes())
}

fn record(name: &str) -> ScriptRefRecord {
    ScriptRefRecord {
        page: PageAddress::from_mpp(PAGE).unwrap(),
        subcode: SubCode::new(SUB),
        name: ScriptName::parse(name.as_bytes()).unwrap(),
    }
}

// DEC-7287 item 10: the type is 37, and 36 stays unassigned.
#[test]
fn the_type_is_thirty_seven_and_thirty_six_is_no_record() {
    assert_eq!(TYPE_SCRIPT_REF, 37);
    assert_eq!(TYPE_PAINT, 35);
    assert!(neoteletext_audio::record::is_channel_type(TYPE_SCRIPT_REF));
    assert!(!neoteletext_audio::record::is_channel_type(36), "36 is left unassigned");
    // A record of type 36, whatever it holds, is no record of this reader:
    // its packets are not followed at all.
    let mut reader = RecordReader::new();
    let mut read = Vec::new();
    write_packets(36, &named("boat.js"), 3, 7, &mut |packet| {
        read.push(reader.push(&packet) == Read::Nothing);
    })
    .unwrap();
    assert_eq!(read, [true]);
    let mut framed = [0_u8; 128];
    let length = write(36, &named("boat.js"), &mut framed).unwrap();
    assert_eq!(read_record(&framed[..length]), Err(RecordFault::BadValue("record type")));
}

// The layout: page, sub-code, a reserved 0, the name's length and the name.
#[test]
fn the_body_is_the_page_the_sub_code_a_reserved_byte_the_length_and_the_name() {
    let bytes = named("tides-2.js");
    assert_eq!(bytes, [0x01, 0xA0, 0x00, 0x02, 0x00, 10, b't', b'i', b'd', b'e', b's', b'-', b'2', b'.', b'j', b's']);
    assert_eq!(read(&bytes), Ok(record("tides-2.js")));
    assert_eq!((FIXED, MIN_BYTES, MAX_BYTES), (6, 10, 73));
    // The shortest and the longest names.
    assert_eq!(read(&named("a.js")), Ok(record("a.js")));
    let longest = std::format!("{}.js", "a".repeat(64));
    assert_eq!(longest.len(), 67);
    assert_eq!(read(&named(&longest)), Ok(record(&longest)));
}

// Written, a record reads back through a receiver's reader as it was.
#[test]
fn a_record_written_reads_back() {
    let longest = std::format!("{}.js", "Z".repeat(64));
    for name in ["a.js", "boat.js", "tides-2.js", longest.as_str()] {
        let mut reader = RecordReader::new();
        let mut seen = Vec::new();
        let packets = encode(record(name), 3, 7, &mut |packet| {
            if let Read::Record(ChannelRecord::ScriptRef(read)) = reader.push(&packet) {
                seen.push(read);
            }
        })
        .unwrap();
        assert_eq!(seen, [record(name)], "{name}");
        // The longest is 73 bytes of body in a frame that two packets carry.
        assert_eq!(packets, crate::records::fragments(FIXED + name.len()), "{name}");
    }
}

// Anything else is refused whole and names no script.
#[test]
fn a_record_that_breaks_its_layout_is_refused() {
    let length = RecordFault::Length;
    let bad = RecordFault::BadValue;
    let cases: [(Vec<u8>, RecordFault, &str); 20] = [
        (Vec::new(), length, "empty"),
        (named("boat.js")[..5].to_vec(), length, "cut in its fixed fields"),
        (named("boat.js")[..6].to_vec(), length, "no name"),
        (named("boat.js")[..12].to_vec(), length, "a name cut short"),
        ([named("boat.js"), std::vec![0]].concat(), length, "a byte after the name"),
        ([named("boat.js"), b".js".to_vec()].concat(), length, "bytes after the name that would also be a name"),
        (body(0x0FF, SUB, 0, 7, b"boat.js"), bad("page"), "a page below 100"),
        (body(0x900, SUB, 0, 7, b"boat.js"), bad("page"), "a page above 8FF"),
        (body(PAGE, 0x3F7F, 0, 7, b"boat.js"), bad("sub-code"), "sub-code 3F7F names no sub-page"),
        (body(PAGE, 0x0080, 0, 7, b"boat.js"), bad("sub-code"), "a bit no sub-code has"),
        (body(PAGE, SUB, 1, 7, b"boat.js"), bad("script reference reserved byte"), "the reserved byte"),
        (body(PAGE, SUB, 0xFF, 7, b"boat.js"), bad("script reference reserved byte"), "the reserved byte"),
        (body(PAGE, SUB, 0, 3, b".js"), bad("script reference name length"), "a length below 4"),
        (body(PAGE, SUB, 0, 0, b""), bad("script reference name length"), "a length of 0"),
        (
            body(PAGE, SUB, 0, 68, std::format!("{}.js", "a".repeat(65)).as_bytes()),
            bad("script reference name length"),
            "a length above 67",
        ),
        (body(PAGE, SUB, 0, 7, b"boat.JS"), bad("script reference name"), "an extension in capitals"),
        (body(PAGE, SUB, 0, 7, b"../a.js"), bad("script reference name"), "a name that would leave the folder"),
        (body(PAGE, SUB, 0, 7, b"a/b0.js"), bad("script reference name"), "a name with a folder"),
        (body(PAGE, SUB, 0, 7, b"a%2F.js"), bad("script reference name"), "an encoded slash"),
        (body(PAGE, SUB, 0, 7, b"a\0b0.js"), bad("script reference name"), "a control character"),
    ];
    for (bytes, fault, what) in cases {
        assert_eq!(read(&bytes), Err(fault), "{what}");
    }
    // A receiver's reader counts a refused record's packets invalid and
    // gives nothing.
    let mut reader = RecordReader::new();
    let mut results = Vec::new();
    write_packets(TYPE_SCRIPT_REF, &body(PAGE, SUB, 0, 7, b"../a.js"), 3, 7, &mut |packet| {
        results.push(reader.push(&packet) == Read::Invalid(1));
    })
    .unwrap();
    assert_eq!(results, [true]);
}

// The writer refuses what the reader would.
#[test]
fn the_writer_refuses_what_the_reader_would() {
    let any = ScriptRefRecord { subcode: SubCode::new(0x3F7F), ..record("boat.js") };
    let mut written = 0;
    assert_eq!(encode(any, 3, 7, &mut |_| written += 1), Err(RecordFault::BadValue("sub-code")));
    assert_eq!(written, 0);
}

// A reader that does not know type 37 skips the record: the audio profile's
// receiver, which shares the carriage, leaves it alone and counts it
// neither heard nor refused.
#[test]
fn the_audio_receiver_leaves_the_record_alone() {
    assert!(neoteletext_audio::record::is_channel_type(TYPE_SCRIPT_REF));
    assert!(!neoteletext_audio::record::is_input_type(TYPE_SCRIPT_REF));
}

// Independent review of work package C1 (TODO-7290): each range at its
// limits and one past. Pages 100 and 8FF and sub-codes 0000 and 3F7E are
// read; 0FF, 900, 3F7F and FFFF are not; a length byte one past the bytes
// given, or one short, is refused as a length.
#[test]
fn each_field_is_read_at_its_limits_and_refused_one_past() {
    for (page, sub) in [(0x100, 0x0000), (0x100, 0x3F7E), (0x8FF, 0x0000), (0x8FF, 0x3F7E), (0x1FF, 0x0001)] {
        let read = read(&body(page, sub, 0, 7, b"boat.js")).unwrap();
        assert_eq!((read.page.mpp(), read.subcode.value()), (page, sub), "{page:03X}/{sub:04X}");
    }
    for (page, sub, fault) in [
        (0x0FF, 0x0000, RecordFault::BadValue("page")),
        (0x900, 0x0000, RecordFault::BadValue("page")),
        (0x000, 0x0000, RecordFault::BadValue("page")),
        (0xFFFF, 0x0000, RecordFault::BadValue("page")),
        (0x100, 0x3F7F, RecordFault::BadValue("sub-code")),
        (0x100, 0xFFFF, RecordFault::BadValue("sub-code")),
        (0x100, 0x4000, RecordFault::BadValue("sub-code")),
    ] {
        assert_eq!(read(&body(page, sub, 0, 7, b"boat.js")), Err(fault), "{page:03X}/{sub:04X}");
    }
    let longest = std::format!("{}.js", "a".repeat(64));
    assert!(read(&body(PAGE, SUB, 0, 67, longest.as_bytes())).is_ok());
    assert_eq!(read(&body(PAGE, SUB, 0, 67, &longest.as_bytes()[..66])), Err(RecordFault::Length), "one short");
    assert_eq!(read(&body(PAGE, SUB, 0, 4, b"a.js")).map(|r| r.name), Ok(ScriptName::parse(b"a.js").unwrap()));
    assert_eq!(read(&body(PAGE, SUB, 0, 5, b"a.js")), Err(RecordFault::Length), "a length one past the name");
    assert_eq!(read(&body(PAGE, SUB, 0, 4, b"ab.js")), Err(RecordFault::Length), "a name one past its length");
    assert_eq!(read(&body(PAGE, SUB, 0, 255, b"a.js")), Err(RecordFault::BadValue("script reference name length")));
    // Every length byte but 4 to 67 is refused for its value, before the
    // bytes after it are looked at.
    for length in (0..=u8::MAX).filter(|length| !(4..=67).contains(length)) {
        assert_eq!(
            read(&body(PAGE, SUB, 0, length, b"boat.js")),
            Err(RecordFault::BadValue("script reference name length")),
            "{length}"
        );
    }
}

// DEC-7287 item 10: "a later one for the same page replaces the earlier" is
// the receiver's to do. The record reader gives both records, in the order
// they came, each whole, so that a receiver can keep the later; and a
// record for another sub-page of the same page is a record of its own.
#[test]
fn two_records_for_one_sub_page_are_given_in_their_order() {
    let mut reader = RecordReader::new();
    let mut seen = Vec::new();
    let other_sub = ScriptRefRecord { subcode: SubCode::new(3), ..record("third.js") };
    for (id, script) in [(1, record("first.js")), (2, other_sub), (3, record("second.js"))] {
        encode(script, 3, id, &mut |packet| {
            if let Read::Record(ChannelRecord::ScriptRef(read)) = reader.push(&packet) {
                seen.push(read);
            }
        })
        .unwrap();
    }
    assert_eq!(seen, [record("first.js"), other_sub, record("second.js")]);
    // What a receiver keeps, taking the later of two for one sub-page.
    let mut kept: Vec<ScriptRefRecord> = Vec::new();
    for script in seen {
        kept.retain(|held| (held.page, held.subcode) != (script.page, script.subcode));
        kept.push(script);
    }
    assert_eq!(kept, [other_sub, record("second.js")]);
}
