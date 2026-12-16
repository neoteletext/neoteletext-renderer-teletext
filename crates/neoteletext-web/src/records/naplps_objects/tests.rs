//! The `NAPLPS_OBJECTS` record (REQ-6529, ANIM-11).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good, and indexing and arithmetic on data it built to a known size"
)]

use super::*;
use crate::records::{ChannelRecord, Read, RecordReader};
use std::borrow::ToOwned;
use std::string::String;
use std::vec;
use std::vec::Vec;

fn place() -> (PageAddress, SubCode, u16) {
    (PageAddress::from_mpp(0x160).unwrap(), SubCode::new(0x0001), 9)
}

fn macro_object(number: u16, frames: &[u8]) -> NaplpsObject<'_> {
    NaplpsObject {
        number,
        kind: ObjectKind::Macro,
        shown: true,
        detectable: true,
        layer: 2,
        order: -3,
        x: -10,
        y: 300,
        width: 480,
        height: 500,
        origin: (5, -6),
        cover: 0,
        looks: [0x21, 0, 0x7F],
        frames,
    }
}

fn region(number: u16) -> NaplpsObject<'static> {
    NaplpsObject {
        number,
        kind: ObjectKind::Region,
        shown: false,
        detectable: false,
        layer: 1,
        order: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        origin: (0, 0),
        cover: 255,
        looks: [0, 0, 0],
        frames: &[],
    }
}

/// ANIM-11 (REQ-6529): the body's layout, byte for byte, for a macro
/// object and a region.
#[test]
fn a_naplps_objects_record_is_its_bytes() {
    let objects = [macro_object(301, &[0x20, 0x7F]), region(65_535)];
    let mut reader = RecordReader::new();
    let mut seen = 0;
    encode(place(), &objects, 3, 7, &mut |packet| {
        if let Read::Record(ChannelRecord::NaplpsObjects(record)) = reader.push(&packet) {
            assert_eq!((record.page, record.subcode, record.generation, record.count), (place().0, place().1, 9, 2));
            assert_eq!(record.objects().collect::<Vec<_>>(), objects);
            seen += 1;
        }
    })
    .unwrap();
    assert_eq!(seen, 1);
    #[rustfmt::skip]
    let body: &[u8] = &[
        0x01, 0x60, 0x00, 0x01, 0x00, 0x09, 0, 1, 0,
        // Object 301: a macro object, shown and detectable, layer 2,
        // order −3, at dot (−10, 300), 480 by 500 dots, origin (5, −6), two
        // frames, no cover, looks 2/1, none and 7/15, reserved.
        0x01, 0x2D, 1, 3, 2, 0xFD, 0xFF, 0xF6, 0x01, 0x2C, 0x01, 0xE0, 0x01, 0xF4, 0x00, 0x05, 0xFF, 0xFA,
        0, 2, 0, 0x21, 0, 0x7F, 0,
        0x20, 0x7F,
    ];
    assert_eq!(read(body).unwrap().objects().collect::<Vec<_>>(), [objects[0]]);
    assert_eq!(read(&[0x01, 0x60, 0x00, 0x01, 0x00, 0x09, 0, 0, 0]).unwrap().objects().count(), 0);
}

/// ANIM-11, ANIM-16 (REQ-6529): what the reader refuses.
#[test]
fn anything_else_is_refused() {
    let (page, subcode, generation) = place();
    let refused = |object: NaplpsObject<'_>| encode((page, subcode, generation), &[object], 3, 7, &mut |_| {}).is_err();
    let good = macro_object(1, &[0x40]);
    assert!(!refused(good));
    assert!(!refused(region(1)));
    // DEC-7716 item 7: an object as large as the 960 by 540 raster.
    assert_eq!((RASTER_WIDTH, RASTER_HEIGHT), (960, 540));
    assert!(!refused(NaplpsObject { width: RASTER_WIDTH, height: RASTER_HEIGHT, ..good }));
    let most = [0x40; MAX_OBJECT_FRAMES];
    let over = [0x40; MAX_OBJECT_FRAMES + 1];
    assert!(!refused(macro_object(1, &most)));
    for (bad, what) in [
        (NaplpsObject { number: 0, ..good }, "number 0"),
        (NaplpsObject { layer: 0, ..good }, "layer 0"),
        (NaplpsObject { layer: 4, ..good }, "layer 4"),
        (NaplpsObject { width: 0, ..good }, "no width"),
        (NaplpsObject { width: RASTER_WIDTH + 1, ..good }, "wider than the raster"),
        (NaplpsObject { height: 0, ..good }, "no height"),
        (NaplpsObject { height: RASTER_HEIGHT + 1, ..good }, "taller than the raster"),
        (NaplpsObject { cover: 1, ..good }, "a macro object with a cover"),
        (NaplpsObject { looks: [0x1F, 0, 0], ..good }, "a look below 2/0"),
        (NaplpsObject { looks: [0, 0, 0x80], ..good }, "a look above 7/15"),
        (macro_object(1, &[]), "a macro object with no frame"),
        (macro_object(1, &over), "more frames than the record's body holds beside the object"),
        (macro_object(1, &[0x1F]), "a frame that is no macro's code"),
        (NaplpsObject { frames: &[0x40], ..region(1) }, "a region with a frame"),
        (NaplpsObject { origin: (1, 0), ..region(1) }, "a region with an origin"),
    ] {
        assert!(refused(bad), "{what}");
    }
    assert_eq!(
        encode((page, subcode, generation), &[region(4), good, region(4)], 3, 7, &mut |_| {}),
        Err(RecordFault::BadValue("naplps object number repeated"))
    );
    // Reserved bytes and bits, a kind not listed, and the body's length.
    let mut body = Vec::new();
    encode((page, subcode, generation), &[good], 3, 0, &mut |_| {}).unwrap();
    body.extend([0x01, 0x60, 0x00, 0x01, 0x00, 0x09, 0, 1, 0]);
    body.extend([0, 1, 1, 3, 2, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0x40]);
    assert!(read(&body).is_ok());
    for (at, value, what) in [
        (7, 2, "a count past the objects given"),
        (6, 1, "a count of 257 past the objects given"),
        (8, 4, "a reserved flag of the record"),
        (8, MERGE | TITLED, "objects merged with a title"),
        (11, 0, "kind 0"),
        (11, 3, "kind 3"),
        (12, 4, "a reserved flag"),
        (33, 1, "a label longer than the bytes left"),
    ] {
        let mut bad = body.clone();
        bad[at] = value;
        assert!(read(&bad).is_err(), "{what}");
    }
    assert_eq!(read(&body[..body.len() - 1]), Err(RecordFault::Length));
    body.push(0);
    assert_eq!(read(&body), Err(RecordFault::Length));
    assert_eq!(MAX_BYTES, neoteletext_audio::MAX_FRAMED_BODY);
}

/// ANIM-11, ANIM-16 (DEC-7745, TODO-7749 step 9, DEC-8009, DEC-8346 item
/// 4): a record holds as many objects as its bytes allow, with no count of
/// its own: 327 regions are taken, a 328th passes the body, and objects
/// whose bytes pass the record frame's largest body are refused; a macro
/// object takes as many frames as the body holds.
#[test]
fn the_objects_are_bounded_by_the_records_bytes() {
    let (page, subcode, generation) = place();
    assert_eq!((MOST_IN_A_RECORD, MAX_OBJECT_FRAMES), (327, 8_150));
    let all: Vec<NaplpsObject<'_>> = (1..=328).map(region).collect();
    assert!(encode((page, subcode, generation), &all[..256], 3, 7, &mut |_| {}).is_ok(), "a 256th object");
    let mut read_back = None;
    let mut reader = RecordReader::new();
    encode((page, subcode, generation), &all[..327], 3, 7, &mut |packet| {
        if let Read::Record(ChannelRecord::NaplpsObjects(record)) = reader.push(&packet) {
            read_back = Some(record.objects().count());
        }
    })
    .unwrap();
    assert_eq!(read_back, Some(327), "327 objects, as many regions as the body holds");
    assert_eq!(encode((page, subcode, generation), &all, 3, 7, &mut |_| {}), Err(RecordFault::Length), "a 328th");
    // Objects of the longest labels pass the frame's body long before the
    // count: each takes 25 + 255 bytes and one frame, so 29 fit.
    let label = "x".repeat(MAX_LABEL_BYTES);
    let frames = [0x40];
    let long: Vec<LabelledObject<'_>> =
        (1..=30).map(|number| labelled(macro_object(number, &frames), &label)).collect();
    let mut body = vec![0_u8; MAX_BYTES];
    let fits = (MAX_BYTES - 9) / (25 + 1 + MAX_LABEL_BYTES);
    assert_eq!(fits, 29);
    let whole = |objects: &[LabelledObject<'_>], body: &mut [u8]| {
        write_contents(place(), &Contents::Whole { objects, title: None }, body)
    };
    assert!(whole(&long[..fits], &mut body).is_ok());
    assert_eq!(whole(&long[..=fits], &mut body), Err(RecordFault::Length), "past the frame's body");
    // A body longer than the frame's is refused before anything is read.
    let mut longer = body.clone();
    longer.push(0);
    assert_eq!(read(&longer), Err(RecordFault::Length));
    // 8,150 frames of a macro object, and a frame count of 8,150 read back.
    let frames = [0x40; MAX_OBJECT_FRAMES];
    let length = write_body(place(), &[macro_object(1, &frames)], &mut body).unwrap();
    let record = read(&body[..length]).unwrap();
    assert_eq!(record.objects().next().unwrap().frames.len(), MAX_OBJECT_FRAMES);
}

/// ANIM-11, RULE-119 (REQ-6529, REQ-6612): the body alone, as a group of
/// a rule table holds it, is the bytes the reader reads, byte for byte,
/// and the group's body check accepts it for its page and sub-code; a
/// buffer one byte short is refused.
#[test]
fn a_naplps_objects_body_is_written_alone() {
    let objects = [macro_object(301, &[0x20, 0x7F])];
    let mut body = [0_u8; MAX_BYTES];
    let length = write_body(place(), &objects, &mut body).unwrap();
    #[rustfmt::skip]
    let expected: &[u8] = &[
        0x01, 0x60, 0x00, 0x01, 0x00, 0x09, 0, 1, 0,
        0x01, 0x2D, 1, 3, 2, 0xFD, 0xFF, 0xF6, 0x01, 0x2C, 0x01, 0xE0, 0x01, 0xF4, 0x00, 0x05, 0xFF, 0xFA,
        0, 2, 0, 0x21, 0, 0x7F, 0,
        0x20, 0x7F,
    ];
    assert_eq!(&body[..length], expected);
    assert_eq!(read(&body[..length]).unwrap().objects().collect::<Vec<_>>(), objects);
    let facts = crate::records::body_check(TYPE_NAPLPS_OBJECTS, &body[..length]).unwrap();
    assert_eq!((facts.page, facts.sub), (Some(0x160), Some(0x0001)));
    let mut short = [0_u8; 35];
    assert_eq!(write_body(place(), &objects, &mut short), Err(RecordFault::Length));
}

fn labelled<'a>(object: NaplpsObject<'a>, label: &'a str) -> LabelledObject<'a> {
    LabelledObject { object, label }
}

/// TODO-6657 (DEC-6638 items 3 and 6, REQ-6643, REQ-6644): each object's
/// label follows its frame bytes, its length in byte 24, and the
/// picture's title follows the last object when the flag TITLED is set;
/// both read back, through the packets too, and a record without them
/// reads as before, with no label and no title.
#[test]
fn labels_and_a_title_are_their_bytes() {
    let objects = [labelled(macro_object(301, &[0x20]), "Play"), labelled(region(7), "")];
    let contents = Contents::Whole { objects: &objects, title: Some("Écran") };
    let mut body = [0_u8; MAX_BYTES];
    let length = write_contents(place(), &contents, &mut body).unwrap();
    #[rustfmt::skip]
    let expected: &[u8] = &[
        0x01, 0x60, 0x00, 0x01, 0x00, 0x09, 0, 2, TITLED,
        0x01, 0x2D, 1, 3, 2, 0xFD, 0xFF, 0xF6, 0x01, 0x2C, 0x01, 0xE0, 0x01, 0xF4, 0x00, 0x05, 0xFF, 0xFA,
        0, 1, 0, 0x21, 0, 0x7F, 4,
        0x20, b'P', b'l', b'a', b'y',
        0x00, 0x07, 2, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 0,
        6, 0xC3, 0x89, b'c', b'r', b'a', b'n',
    ];
    assert_eq!(&body[..length], expected);
    let record = read(expected).unwrap();
    assert_eq!((record.scope, record.title, record.count), (Scope::Whole, Some("Écran"), 2));
    assert_eq!(record.labelled_objects().collect::<Vec<_>>(), objects);
    assert_eq!(record.objects().collect::<Vec<_>>(), [objects[0].object, objects[1].object]);
    let mut reader = RecordReader::new();
    let mut seen = None;
    encode_contents(place(), &contents, 3, 7, &mut |packet| {
        if let Read::Record(ChannelRecord::NaplpsObjects(record)) = reader.push(&packet) {
            seen = Some((
                record.title.map(str::to_owned),
                record.labelled_objects().map(|o| o.label.to_owned()).collect::<Vec<_>>(),
            ));
        }
    })
    .unwrap();
    assert_eq!(seen, Some((Some("Écran".to_owned()), vec!["Play".to_owned(), String::new()])));
    // The writer without labels writes what it wrote before.
    let plain = read(&[0x01, 0x60, 0x00, 0x01, 0x00, 0x09, 0, 0, 0]).unwrap();
    assert_eq!((plain.scope, plain.title), (Scope::Whole, None));
}

/// TODO-6657 (REQ-6643, REQ-6644; DEC-7745, TODO-7749 step 9): a label or
/// a title of 256 bytes, more than its one-byte length says, bytes that are
/// not UTF-8, a control character and an empty title are each refused, and
/// the whole record with them; 255 bytes is taken.
#[test]
fn a_label_or_a_title_out_of_bounds_is_refused() {
    let most = "x".repeat(MAX_LABEL_BYTES);
    let over = "x".repeat(MAX_LABEL_BYTES + 1);
    let mut body = [0_u8; MAX_BYTES];
    let object = macro_object(1, &[0x40]);
    let whole = |objects: &[LabelledObject<'_>], title, body: &mut [u8]| {
        write_contents(place(), &Contents::Whole { objects, title }, body)
    };
    assert_eq!(most.len(), 255);
    assert!(whole(&[labelled(object, &most)], Some(&most), &mut body).is_ok(), "a 255-byte label and title");
    assert!(whole(&[labelled(object, &"x".repeat(65))], None, &mut body).is_ok(), "a 65-byte label");
    assert!(whole(&[labelled(object, &over)], None, &mut body).is_err(), "a 256-byte label");
    assert!(whole(&[], Some(&over), &mut body).is_err(), "a 256-byte title");
    assert!(whole(&[labelled(object, "a\nb")], None, &mut body).is_err(), "a control character in a label");
    assert!(whole(&[], Some("a\u{7}"), &mut body).is_err(), "a control character in a title");
    assert!(whole(&[], Some(""), &mut body).is_err(), "an empty title");
    // Bytes that are not UTF-8, and a control character, as a channel
    // could send them.
    let length = whole(&[labelled(object, "ab")], Some("cd"), &mut body).unwrap();
    let good = body[..length].to_vec();
    assert!(read(&good).is_ok());
    let label_at = good.len() - 3 - 2;
    for (at, value, what) in [
        (label_at, 0xFF, "a label not UTF-8"),
        (label_at, 0x1B, "an escape in a label"),
        (good.len() - 1, 0x80, "a title not UTF-8"),
        (good.len() - 1, 0x7F, "a delete in a title"),
        (good.len() - 3, 0, "a title of no bytes"),
    ] {
        let mut bad = good.clone();
        bad[at] = value;
        assert!(read(&bad).is_err(), "{what}");
    }
    let mut over_label = good.clone();
    over_label[9 + 24] = 255;
    assert!(read(&over_label).is_err(), "a label length past the bytes left");
}

/// TODO-6657 (DEC-6638 item 3, REQ-6645), DEC-8346 item 4: a record with
/// the flag MERGE merges its objects into the set: it holds one or more,
/// never a title, and reads back as [`Scope::Merge`].
#[test]
fn objects_are_merged_into_the_set() {
    let object = labelled(macro_object(301, &[0x20]), "Stop");
    let mut body = [0_u8; MAX_BYTES];
    let length = write_contents(place(), &Contents::Merge(&[object]), &mut body).unwrap();
    assert_eq!(body[6..9], [0, 1, MERGE]);
    let record = read(&body[..length]).unwrap();
    assert_eq!((record.scope, record.title, record.count), (Scope::Merge, None, 1));
    assert_eq!(record.labelled_objects().collect::<Vec<_>>(), [object]);
    let facts = crate::records::body_check(TYPE_NAPLPS_OBJECTS, &body[..length]).unwrap();
    assert_eq!((facts.page, facts.sub), (Some(0x160), Some(0x0001)), "a group may hold it");
    let mut none = body[..length].to_vec();
    none[7] = 0;
    none.truncate(9);
    assert!(read(&none).is_err(), "MERGE with no object");
    let two = [labelled(region(1), ""), labelled(region(2), "")];
    let length = write_contents(place(), &Contents::Merge(&two), &mut body).unwrap();
    let record = read(&body[..length]).unwrap();
    assert_eq!((record.scope, record.count), (Scope::Merge, 2), "two objects merged");
    assert_eq!(record.labelled_objects().collect::<Vec<_>>(), two);
}

/// DEC-8346 item 4: a set of any size is one whole record, with the title,
/// and merging records after it, each as full as its bytes allow, in the
/// set's order.
#[test]
fn a_set_larger_than_a_record_is_cut_into_records() {
    let regions: Vec<LabelledObject<'_>> = (1..=700).map(|number| labelled(region(number), "")).collect();
    let records: Vec<Contents<'_>> = records_of(&regions, Some("Map")).collect();
    let mut given = 0;
    let mut body = [0_u8; MAX_BYTES];
    for (index, contents) in records.iter().enumerate() {
        let length = write_contents(place(), contents, &mut body).unwrap();
        let record = read(&body[..length]).unwrap();
        assert_eq!(record.scope == Scope::Whole, index == 0, "record {index}");
        assert_eq!(record.title, if index == 0 { Some("Map") } else { None });
        let count = usize::from(record.count);
        assert!(record.labelled_objects().eq(regions[given..given + count].iter().copied()), "record {index}");
        given += count;
    }
    // 326 regions beside the title's 4 bytes, then 327, then the 47 left.
    let counts: Vec<usize> = records
        .iter()
        .map(|contents| match contents {
            Contents::Whole { objects, .. } | Contents::Merge(objects) => objects.len(),
        })
        .collect();
    assert_eq!(counts, [326, 327, 47]);
    assert_eq!(given, regions.len());
    // No objects: one whole record, empty.
    assert_eq!(records_of(&[], None).count(), 1);
}

/// RAS-4 (DEC-7716 items 1 and 7, REQ-6529): an object's rectangle is in
/// dots of a NAPLPS page's 960 by 540 raster, so 960 by 540 is read and
/// 961 or 541 refused.
#[test]
fn an_object_is_at_most_the_raster() {
    assert_eq!((RASTER_WIDTH, RASTER_HEIGHT), (960, 540));
    let (page, subcode, generation) = place();
    let written = |object: NaplpsObject<'_>| encode((page, subcode, generation), &[object], 3, 7, &mut |_| {});
    let whole = NaplpsObject { width: RASTER_WIDTH, height: RASTER_HEIGHT, ..region(1) };
    assert!(written(whole).is_ok());
    assert!(written(NaplpsObject { width: RASTER_WIDTH + 1, ..whole }).is_err());
    assert!(written(NaplpsObject { height: RASTER_HEIGHT + 1, ..whole }).is_err());
}

/// The body of one `NAPLPS_OBJECTS` record as DEC-8346 item 4 lays it out
/// (a two-byte count, a two-byte frame count): `flags`, then `objects`
/// regions numbered from 1, then one macro object of `frames` frames when
/// `frames` is not 0.
fn objects_body(flags: u8, regions: u16, frames: u16) -> Vec<u8> {
    let count = regions + u16::from(frames != 0);
    let mut body = vec![0x01, 0x60, 0x00, 0x01, 0x00, 0x09];
    body.extend_from_slice(&count.to_be_bytes());
    body.push(flags);
    let fixed = |body: &mut Vec<u8>, number: u16, kind: u8, frames: u16| {
        body.extend_from_slice(&number.to_be_bytes());
        body.extend_from_slice(&[kind, 1, 1, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0]);
        body.extend_from_slice(&frames.to_be_bytes());
        body.extend_from_slice(&[0, 0, 0, 0, 0]);
    };
    for number in 1..=regions {
        fixed(&mut body, number, 2, 0);
    }
    if frames != 0 {
        fixed(&mut body, regions + 1, 1, frames);
        body.extend((0..frames).map(|frame| FIRST_MACRO + (frame % 96) as u8));
    }
    body
}

/// DEC-8346 item 4 (REQ-6529): a record carries more than 255 objects, and
/// a macro object more than 255 frames; a record of the flag bit 0 merges
/// several objects into the set.
#[test]
fn more_than_255_objects_and_frames_are_carried() {
    let body = objects_body(0, 300, 0);
    let record = read(&body).unwrap();
    assert_eq!(usize::from(record.count), 300);
    let numbers: Vec<u16> = record.objects().map(|object| object.number).collect();
    assert_eq!(numbers, (1..=300).collect::<Vec<u16>>());
    let body = objects_body(0, 0, 300);
    let object = read(&body).unwrap().objects().next().unwrap();
    assert_eq!(object.frames.len(), 300);
    assert_eq!((object.frames[255], object.frames[299]), (FIRST_MACRO + 63, FIRST_MACRO + 11));
    // The most one record holds: 327 regions; a macro object of 8,150 frames.
    assert_eq!(usize::from(read(&objects_body(0, 327, 0)).unwrap().count), 327);
    assert_eq!(read(&objects_body(0, 0, 8_150)).unwrap().objects().next().unwrap().frames.len(), 8_150);
    assert_eq!(read(&objects_body(0, 0, 8_151)), Err(RecordFault::Length));
    let merged = objects_body(1, 2, 0);
    let record = read(&merged).unwrap();
    assert_ne!(record.scope, Scope::Whole);
    assert_eq!(record.objects().map(|object| object.number).collect::<Vec<_>>(), [1, 2]);
}
