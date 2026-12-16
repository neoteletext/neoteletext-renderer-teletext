//! The SPRITES record (REQ-6529, ANIM-7).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good, and indexing and arithmetic on data it built to a known size"
)]

use super::*;
use crate::records::{ChannelRecord, Read, RecordReader};
use std::vec;
use std::vec::Vec;

fn place() -> (PageAddress, SubCode) {
    (PageAddress::from_mpp(0x150).unwrap(), SubCode::new(0x0001))
}

/// A local active object 5, and an adaptive object 0x1FF of the Global
/// Public Object Page.
const FRAMES: [u8; 4] = [0x0A, 0x05, 0x1D, 0xFF];

/// ANIM-7 (REQ-6529): the body's layout, byte for byte, and the fields of
/// an object reference.
#[test]
fn a_sprites_record_is_its_bytes() {
    let walker = Sprite::new(10, true, true, 2, -1, (-39, 24), (40, 25), &FRAMES);
    let still = Sprite::new(65_535, false, false, 1, 127, (0, -24), (1, 1), &FRAMES[..2]);
    let (page, subcode) = place();
    let mut reader = RecordReader::new();
    let mut seen = 0;
    encode(page, subcode, &[walker, still], 3, 7, &mut |packet| {
        if let Read::Record(ChannelRecord::Sprites(record)) = reader.push(&packet) {
            assert_eq!((record.page, record.subcode, record.count), (page, subcode, 2));
            assert_eq!(record.sprites().collect::<Vec<_>>(), [walker, still]);
            seen += 1;
        }
    })
    .unwrap();
    assert_eq!(seen, 1);
    let references: Vec<ObjectReference> = walker.frames().collect();
    let fields: Vec<(u8, u8, u16)> = references.iter().map(|r| (r.source(), r.kind(), r.number())).collect();
    assert_eq!(fields, [(1, 1, 5), (3, 2, 0x1FF)]);
    assert_eq!(references[0].bits(), 0x0A05);
    #[rustfmt::skip]
    let body: &[u8] = &[
        0x01, 0x50, 0x00, 0x01, 1, 0,
        // Sprite 10: shown and detectable, layer 2, order −1, column −39,
        // row 24, 40 by 25 cells, two frames.
        0, 10, 3, 2, 0xFF, 0xD9, 24, 40, 25, 0, 2, 0x0A, 0x05, 0x1D, 0xFF,
    ];
    assert_eq!(read(body).unwrap().sprites().collect::<Vec<_>>(), [walker]);
    // No sprite takes every sprite away.
    assert_eq!(read(&[0x01, 0x50, 0x00, 0x01, 0, 0]).unwrap().sprites().count(), 0);
}

/// ANIM-7, ANIM-16 (REQ-6529): the reader refuses a repeated number, a
/// reserved bit, a source of 0, each field beyond its bound, and a 33rd
/// sprite.
#[test]
fn anything_else_is_refused() {
    let good = [0x01, 0x50, 0x00, 0x01, 1, 0, 0, 10, 3, 2, 0xFF, 0xD9, 24, 40, 25, 0, 1, 0x0A, 0x05];
    assert!(read(&good).is_ok());
    for (at, value, what) in [
        (5, 1, "the reserved byte"),
        (7, 0, "number 0"),
        (8, 4, "a reserved flag"),
        (9, 0, "layer 0, which is the page"),
        (9, 4, "layer 4"),
        (11, 40, "column 40"),
        (11, 0xD8, "column −40"),
        (12, 25, "row 25"),
        (12, 0xE7, "row −25"),
        (13, 0, "no width"),
        (13, 41, "41 cells wide"),
        (14, 0, "no height"),
        (14, 26, "26 cells tall"),
        (16, 0, "no frame"),
        (16, 2, "two frames, one given"),
        (15, 1, "257 frames, one given"),
        (17, 0x2A, "a reserved bit of the reference"),
        (17, 0x02, "source 0"),
        (17, 0x08, "type 0"),
    ] {
        let mut body = good;
        body[at] = value;
        assert!(read(&body).is_err(), "{what}");
    }
    assert_eq!(read(&[good.as_slice(), &[0]].concat()), Err(RecordFault::Length), "bytes after the last sprite");
    assert_eq!(read(&good[..good.len() - 1]), Err(RecordFault::Length));
    let (page, subcode) = place();
    let sprite = |number| Sprite::new(number, true, false, 1, 0, (0, 0), (1, 1), &FRAMES[..2]);
    assert_eq!(
        encode(page, subcode, &[sprite(4), sprite(4)], 3, 7, &mut |_| {}),
        Err(RecordFault::BadValue("sprite number repeated"))
    );
    // ANIM-7 (DEC-8009 item 3): 127 sprites, EN 300 706 Annex A.8's
    // invocations of one object type; a 128th is refused.
    let all: Vec<Sprite<'_>> = (1..=128).map(sprite).collect();
    assert!(encode(page, subcode, &all[..33], 3, 7, &mut |_| {}).is_ok(), "a 33rd sprite");
    assert!(encode(page, subcode, &all[..127], 3, 7, &mut |_| {}).is_ok(), "127 sprites");
    assert!(encode(page, subcode, &all, 3, 7, &mut |_| {}).is_err(), "a 128th sprite");
    let mut count = good;
    count[4] = 128;
    assert_eq!(read(&count), Err(RecordFault::BadValue("sprite count")));
    assert_eq!(MAX_BYTES, neoteletext_audio::MAX_FRAMED_BODY);
}

/// The frames of every sprite of `counts`, numbered from 1, in one body
/// of the record.
fn body_of(counts: &[usize]) -> Vec<u8> {
    let mut body = vec![0x01, 0x50, 0x00, 0x01, u8::try_from(counts.len()).unwrap(), 0];
    for (index, count) in counts.iter().enumerate() {
        body.extend_from_slice(&(u16::try_from(index).unwrap() + 1).to_be_bytes());
        body.extend_from_slice(&[1, 2, 0, 0, 0, 1, 1]);
        body.extend_from_slice(&u16::try_from(*count).unwrap().to_be_bytes());
        body.extend(std::iter::repeat_n([0x0A, 0x05], *count).flatten());
    }
    body
}

/// ANIM-7 (DEC-8017, DEC-8346 item 3): a sprite has as many frames as the
/// receiver's frame pool holds; the sprites of a record carry together as
/// many frames as its bytes hold, 4,083 for one sprite, which is that
/// pool; one frame more is refused.
#[test]
fn the_frames_are_bounded_by_the_records_bytes() {
    let (page, subcode) = place();
    let frames = [0x0A, 0x05].repeat(255);
    let full = Sprite::new(1, true, false, 3, 0, (0, 0), (1, 1), &frames);
    let mut read_back = None;
    let mut reader = RecordReader::new();
    encode(page, subcode, &[full], 3, 7, &mut |packet| {
        if let Read::Record(ChannelRecord::Sprites(record)) = reader.push(&packet) {
            read_back = record.sprites().next().map(|sprite| sprite.frames().count());
        }
    })
    .unwrap();
    assert_eq!(read_back, Some(255), "255 frames");
    // Fifteen sprites of 255 frames and one of 176 fill the bytes: 4,001
    // frames; one frame more is refused.
    let mut counts = vec![255; 15];
    counts.push(176);
    let most = body_of(&counts);
    assert_eq!(most.len(), MAX_BYTES);
    let record = read(&most).unwrap();
    let carried: usize = record.sprites().map(|sprite| sprite.frames().count()).sum();
    assert_eq!(carried, 4_001);
    *counts.last_mut().unwrap() = 177;
    assert_eq!(read(&body_of(&counts)), Err(RecordFault::Length), "one frame over the bytes");
    // One sprite carries the most, the receiver's frame pool,
    // `neoteletext_core::limits::MAX_POOLED_FRAMES`.
    let most = body_of(&[4_083]);
    assert_eq!(most.len(), MAX_BYTES - 1);
    assert_eq!(read(&most).unwrap().sprites().next().unwrap().frames().count(), MAX_OBJECT_FRAMES);
    assert_eq!(MAX_OBJECT_FRAMES, neoteletext_core::limits::MAX_POOLED_FRAMES);
    assert_eq!(read(&body_of(&[4_084])), Err(RecordFault::Length), "one frame over");
}

/// ANIM-7, RULE-119 (REQ-6529, REQ-6612): the body alone, as a group of a
/// rule table holds it, is the bytes the reader reads, byte for byte, and
/// the group's body check accepts it for its page and sub-code; a buffer
/// one byte short is refused.
#[test]
fn a_sprites_body_is_written_alone() {
    let walker = Sprite::new(10, true, true, 2, -1, (-39, 24), (40, 25), &FRAMES);
    let (page, subcode) = place();
    let mut body = [0_u8; MAX_BYTES];
    let length = write_body(page, subcode, &[walker], &mut body).unwrap();
    #[rustfmt::skip]
    let expected: &[u8] = &[
        0x01, 0x50, 0x00, 0x01, 1, 0,
        0, 10, 3, 2, 0xFF, 0xD9, 24, 40, 25, 0, 2, 0x0A, 0x05, 0x1D, 0xFF,
    ];
    assert_eq!(&body[..length], expected);
    assert_eq!(read(&body[..length]).unwrap().sprites().collect::<Vec<_>>(), [walker]);
    let facts = crate::records::body_check(TYPE_SPRITES, &body[..length]).unwrap();
    assert_eq!((facts.page, facts.sub), (Some(0x150), Some(0x0001)));
    let mut short = [0_u8; 20];
    assert_eq!(write_body(page, subcode, &[walker], &mut short), Err(RecordFault::Length));
    // What the reader refuses, the writer refuses too.
    let unplaced = Sprite::new(0, true, true, 2, -1, (0, 0), (1, 1), &FRAMES);
    assert!(write_body(page, subcode, &[unplaced], &mut body).is_err());
}

/// The body of one SPRITES record of one sprite of `frames` frames, as
/// DEC-8346 item 3 lays it out: the sprite's frame count in two bytes;
/// frame `n` is local passive object `n` modulo 512.
fn one_sprite_of(frames: u16) -> Vec<u8> {
    let mut body = vec![0x01, 0x50, 0x00, 0x01, 1, 0, 0, 10, 1, 1, 0, 0, 0, 1, 1];
    body.extend_from_slice(&frames.to_be_bytes());
    for frame in 0..frames {
        body.extend_from_slice(&((1_u16 << 11) | (3 << 9) | (frame % 512)).to_be_bytes());
    }
    body
}

/// DEC-8346 item 3 (REQ-6529): a sprite carries more than 255 frames, up
/// to the whole frame pool one record holds, 4,083; one more passes the
/// record's bytes.
#[test]
fn a_sprite_carries_more_than_255_frames() {
    let body = one_sprite_of(300);
    let record = read(&body).unwrap();
    let sprite = record.sprites().next().unwrap();
    assert_eq!(sprite.frame_count(), 300);
    let frames: Vec<u16> = sprite.frames().map(ObjectReference::number).collect();
    assert_eq!(frames.len(), 300);
    assert_eq!((frames[255], frames[299]), (255, 299));
    let most = one_sprite_of(4_083);
    assert_eq!(most.len(), MAX_BYTES - 1);
    assert_eq!(read(&most).unwrap().sprites().next().unwrap().frame_count(), 4_083);
    assert_eq!(read(&one_sprite_of(4_084)), Err(RecordFault::Length));
}
