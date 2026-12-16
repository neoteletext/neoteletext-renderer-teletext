//! The ANIMATE record (REQ-6529, REQ-6615; ANIM-6).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good and indexing into data it built to a known size"
)]

use super::*;
use crate::records::{ChannelRecord, Read, RecordReader};
use neoteletext_rules::animate::OperationKind;
use neoteletext_rules::table::Target;
use std::vec;
use std::vec::Vec;

fn page() -> PageAddress {
    PageAddress::from_mpp(0x150).unwrap()
}

fn on(target: Target, kind: OperationKind) -> Operation {
    Operation { target, kind }
}

/// ANIM-6 (REQ-6529): the body's layout, byte for byte, with every
/// operation; it reaches a receiver's reader with its operations in
/// order.
#[test]
fn an_animate_record_is_its_bytes() {
    let object = Target::object(10);
    let operations = [
        on(Target::control(3), OperationKind::Show),
        on(object, OperationKind::Hide),
        on(object, OperationKind::Look(1)),
        on(object, OperationKind::Move { relative: true, x: -8, y: 0 }),
        on(object, OperationKind::Order { layer: 2, order: -1 }),
        on(object, OperationKind::Frame(3)),
        on(object, OperationKind::Cycle { first: 0, last: 1, period: 30, once: false }),
        on(object, OperationKind::StopCycle),
        on(object, OperationKind::Reset),
    ];
    let mut reader = RecordReader::new();
    let mut seen = Vec::new();
    encode(page(), SubCode::new(0x0002), &operations, 3, 7, &mut |packet| {
        if let Read::Record(ChannelRecord::Animate(record)) = reader.push(&packet) {
            assert_eq!((record.page, record.subcode, record.count), (page(), SubCode::new(0x0002), 9));
            seen = record.operations().collect();
        }
    })
    .unwrap();
    assert_eq!(seen, operations);
    #[rustfmt::skip]
    let body: &[u8] = &[
        0x01, 0x50, 0x3F, 0x7E, 0, 2,
        // move object 10 by (−8, 0); reset control 3.
        15, 2, 0, 10, 1, 0xFF, 0xF8, 0, 0,
        20, 1, 0, 3,
    ];
    let record = read(body).unwrap();
    assert_eq!(record.subcode, SubCode::new(0x3F7E), "the last sub-code a page has");
    assert_eq!(record.body, body, "the body a receiver applies, as a group's command is");
    // DEC-6599: the first form's "whichever sub-page is shown" is refused.
    let mut any = body.to_vec();
    any[3] = 0x7F;
    assert!(read(&any).is_err());
    assert_eq!(
        record.operations().collect::<Vec<_>>(),
        [on(object, OperationKind::Move { relative: true, x: -8, y: 0 }), on(Target::control(3), OperationKind::Reset)]
    );
}

/// ANIM-6, ANIM-16 (REQ-6529): what the reader refuses, and the writer
/// with it.
#[test]
fn anything_else_is_refused() {
    let show = on(Target::object(1), OperationKind::Show);
    assert_eq!(encode(page(), SubCode::new(0), &[], 3, 7, &mut |_| {}), Err(RecordFault::BadValue("animate")));
    // ANIM-6 (DEC-8009, DEC-8346 item 2, REQ-7743 item 4): as many
    // operations as the record frame's body holds, 2,044 of four bytes;
    // a 2,045th passes the body.
    assert!(encode(page(), SubCode::new(0), &[show; 256], 3, 7, &mut |_| {}).is_ok(), "a 256th operation");
    let mut read_back = None;
    let mut reader = RecordReader::new();
    encode(page(), SubCode::new(0), &vec![show; 2_044], 3, 7, &mut |packet| {
        if let Read::Record(ChannelRecord::Animate(record)) = reader.push(&packet) {
            read_back = Some(record.operations().count());
        }
    })
    .unwrap();
    assert_eq!(read_back, Some(2_044));
    assert!(encode(page(), SubCode::new(0), &vec![show; 2_045], 3, 7, &mut |_| {}).is_err(), "a 2,045th operation");
    // DEC-8346 item 1: frame 65,535 is a frame; a cycle's first after its
    // last is refused.
    let last = on(Target::object(1), OperationKind::Frame(u16::MAX));
    assert!(encode(page(), SubCode::new(0), &[last], 3, 7, &mut |_| {}).is_ok(), "frame 65,535");
    let bad = on(Target::object(1), OperationKind::Cycle { first: 2, last: 1, period: 1, once: false });
    assert_eq!(encode(page(), SubCode::new(0), &[bad], 3, 7, &mut |_| {}), Err(RecordFault::BadValue("animate")));
    let good = [0x01, 0x50, 0x00, 0x02, 0, 1, 5, 2, 0, 1];
    assert!(read(&good).is_ok());
    for (at, value, what) in [
        (0, 0x00, "a page that does not exist"),
        (2, 0x40, "a sub-code with a bit a sub-code has not"),
        (5, 0, "no operation"),
        (5, 2, "an operation short"),
        (4, 1, "257 operations, more than the bytes hold"),
        (6, 4, "a code that is no operation's"),
        (7, 0, "the page as a target"),
        (9, 0, "any object"),
    ] {
        let mut body = good;
        body[at] = value;
        assert!(read(&body).is_err(), "{what}");
    }
    assert!(read(&[good.as_slice(), &[0]].concat()).is_err(), "bytes after the last operation");
    assert!(read(&good[..5]).is_err(), "cut short");
    assert_eq!(read(&good[..3]), Err(RecordFault::Length));
}
