//! Sound files and stream files (neoteletext-common's DEC-7649 items 1 and
//! 2): written by the publishing encoder, checked by `sound_file`, and read
//! back through `Receiver::push_file`, the carriage a browser reads them by
//! (REQ-AUD-008).
#![cfg(all(feature = "encode", feature = "opus", feature = "synth7"))]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, so it uses indexing into data it built to a known size and `unwrap` on results it expects to be good"
)]

use neoteletext_audio::encode::{Command, EncodeError, Sound, frame, sound_file, stream_file};
use neoteletext_audio::port::{SoundFormat, SoundId, Start, VoiceSink};
use neoteletext_audio::receiver::Receiver;
use neoteletext_audio::record::{DATA_FIXED, Record, TAG_STREAM_BLOCKS, TYPE_OBJECT, parse};
use neoteletext_audio::sound_file::{
    Found, MAX_SOUND_FILE_BYTES, MAX_SOUNDS_PER_FILE, Refusal, Stream, check_sounds, check_stream,
};
use neoteletext_audio::ttau::{End, records};
use neoteletext_audio::{Codec, MAX_BODY, OPUS_FRAME_SAMPLES};
use neoteletext_audio_instruments::synth7;

/// A constant-rate Opus packet: 16 kbit/s at 20 ms.
const PACKET: u16 = 40;
/// The table of contents of a CELT-only full-band 20 ms mono frame (RFC
/// 6716 section 3.1: configuration 31, code 0), so that any bytes after it
/// decode.
const CELT_FULL_BAND_20_MS: u8 = 31 << 3;
/// The store a browser gives a loaded file: four times the file's bound,
/// room for each sound's tables beside its bytes.
const ARENA: usize = 4 * MAX_SOUND_FILE_BYTES;
/// A local sound's setup: a program change to program 1 on channel 1, then
/// controller 7 at 100, both at tick 0.
const SETUP: [u8; 7] = [0x00, 0xC0, 0x01, 0x00, 0xB0, 0x07, 100];

/// `count` Opus packets of [`PACKET`] bytes.
fn opus_packets(count: usize) -> Vec<u8> {
    (0..count)
        .flat_map(|index| {
            let mut packet = vec![CELT_FULL_BAND_20_MS];
            packet.extend((1..PACKET).map(|byte| u8::try_from((index * 7 + usize::from(byte)) % 251).unwrap()));
            packet
        })
        .collect()
}

/// A labelled stored Opus sound of `packets` packets.
fn opus(handle: u8, label: &str, packets: usize) -> Sound {
    let samples = u32::try_from(packets).unwrap() * OPUS_FRAME_SAMPLES;
    let mut sound = Sound::opus(handle, 1, PACKET, &opus_packets(packets), samples).unwrap();
    sound.label = Some(label.as_bytes().to_vec());
    sound
}

/// A labelled synth7 bank: one voice of the default patch, repeated.
fn bank(handle: u8, label: &str) -> Sound {
    let plain = synth7::Patch::DEFAULT.to_packed();
    let data: Vec<u8> = (0..synth7::patch::BANK_VOICES).flat_map(|_| plain).collect();
    let sum = data.iter().fold(0_u8, |sum, &byte| sum.wrapping_add(byte));
    // A synth7 bulk dump of 32 voices (S7: F0 43 00 09 20 00 ... sum F7).
    let mut image = vec![0xF0, 0x43, 0x00, 0x09, 0x20, 0x00];
    image.extend_from_slice(&data);
    image.extend([sum.wrapping_neg() & 0x7F, 0xF7]);
    let mut sound = Sound::bank(handle, 1, Codec::synth7, &image).unwrap();
    sound.label = Some(label.as_bytes().to_vec());
    sound
}

/// A labelled synth7 local sound naming `banks`.
fn local(handle: u8, label: &str, banks: &[u8]) -> Sound {
    let mut sound = Sound::local(handle, 1, Codec::synth7, &SETUP).unwrap();
    sound.banks = banks.to_vec();
    sound.label = Some(label.as_bytes().to_vec());
    sound
}

/// Checks `file` as a sound file, giving what it found.
fn check(file: &[u8]) -> Result<Vec<Found<'_>>, Refusal> {
    let mut arena = vec![0; ARENA];
    let mut found = Vec::new();
    check_sounds(file, &mut arena, &mut |sound| found.push(sound))?;
    Ok(found)
}

/// A file of these records, back to back.
fn file_of(records: &[Vec<u8>]) -> Vec<u8> {
    records.concat()
}

/// The records of `sounds`, each OBJECT then its DATA records.
fn records_of(sounds: &[Sound]) -> Vec<Vec<u8>> {
    sounds
        .iter()
        .flat_map(|sound| core::iter::once(sound.object_record().unwrap()).chain(sound.data_records()))
        .collect()
}

#[derive(Default)]
struct Silent;

impl VoiceSink for Silent {
    fn define(&mut self, _: SoundId, _: SoundFormat) {}
    fn samples(&mut self, _: SoundId, _: u32, _: &[i16]) {}
    fn forget(&mut self, _: SoundId) {}
    fn stream(&mut self, _: u8, _: SoundId, _: u32) {}
    fn stream_samples(&mut self, _: u8, _: SoundId, _: &[i16]) {}
    fn end_stream(&mut self, _: u8, _: SoundId) {}
    fn start(&mut self, _: u8, _: Start) {}
    fn stop(&mut self, _: u8, _: u16) {}
    fn gain(&mut self, _: u8, _: u8, _: u16) {}
    fn plays_local(&self) -> bool {
        true
    }
}

// DEC-7649 item 1: a packed sound file is what the receiver reads whole,
// each sound complete under its handle, and the check finds every sound
// with its label, in order.
#[test]
fn a_sound_file_round_trips_through_the_receiver() {
    let sounds = [bank(1, "piano"), local(2, "keys", &[1]), opus(3, "click", 3), opus(4, "chime", 60)];
    let file = sound_file(&sounds).unwrap();
    let found = check(&file).unwrap();
    let labels: Vec<&[u8]> = found.iter().map(|sound| sound.label).collect();
    assert_eq!(labels, [&b"piano"[..], b"keys", b"click", b"chime"]);
    assert_eq!(found[3].codec, Codec::Opus);
    assert_eq!(found[3].samples, 60 * OPUS_FRAME_SAMPLES);
    assert_eq!(found[3].bytes, 60 * usize::from(PACKET));
    assert!(found[1].local);
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 1>::new(&mut arena);
    assert_eq!(receiver.push_file(&file, &mut Silent), End::Complete);
    for sound in &sounds {
        assert!(
            receiver.store().entry(sound.handle).is_some_and(neoteletext_audio::store::Entry::complete),
            "{:?}",
            sound.label
        );
    }
    assert_eq!(receiver.statistics().records_refused, 0);
}

// DEC-7830 gaps N1 and N6 (TODO-7831): a sound file's check reports each
// sound's codec, variant and whether it is local, which name its kind
// (script-api.md section 3.5.3); for the synth6581 family the variant is
// its chip, 0 synth6581 and 1 synth8580, from the OBJECT's tag 3
// (S6581-39), whose clock bit is no variant. A synth6581-family local
// sound is held, played by register writes.
#[cfg(feature = "synth6581")]
#[test]
fn a_sound_files_sounds_report_their_codec_variant_and_locality() {
    use neoteletext_audio::record::{synth6581_CHIP_8580, synth6581_CLOCK_NTSC};
    let chip = |handle: u8, label: &str, chip: Option<u8>| {
        let mut sound = Sound::local(handle, 1, Codec::synth6581, &[]).unwrap();
        sound.chip = chip;
        sound.label = Some(label.as_bytes().to_vec());
        sound
    };
    let sounds = [
        chip(1, "synth6581", None),
        chip(2, "synth6581 ntsc", Some(synth6581_CLOCK_NTSC)),
        chip(3, "eighty-five eighty", Some(synth6581_CHIP_8580 | synth6581_CLOCK_NTSC)),
        opus(4, "click", 3),
    ];
    let file = sound_file(&sounds).unwrap();
    let found = check(&file).unwrap();
    let kinds: Vec<(Codec, u8, bool)> = found.iter().map(|sound| (sound.codec, sound.variant, sound.local)).collect();
    assert_eq!(
        kinds,
        [
            (Codec::synth6581, 0, true),
            (Codec::synth6581, 0, true),
            (Codec::synth6581, 1, true),
            (Codec::Opus, 0, false)
        ]
    );
}

// DEC-7649 item 1: each rule of a sound file refuses a file that breaks it.
#[test]
fn a_sound_file_that_breaks_a_rule_is_refused() {
    let good = records_of(&[bank(1, "piano"), opus(3, "click", 3)]);
    let play = Command {
        channel: 0,
        sequence: 1,
        operation: 1,
        handle: 3,
        generation: 1,
        gain: 80,
        fade_ms: 0,
        flags: 0,
        duck: 0,
        page: None,
        music: None,
    }
    .record();
    let mut with_play = good.clone();
    with_play.push(play);
    assert_eq!(check(&file_of(&with_play)), Err(Refusal::NotSound(good.len())), "a file plays nothing");

    let mut live = Sound::live(5, 1, Codec::Opus, neoteletext_audio::OPUS_RATE, PACKET).unwrap();
    live.label = Some(b"live".to_vec());
    assert_eq!(check(&live.object_record().unwrap()), Err(Refusal::WrongKind(0)), "no live sound");

    let mut unlabelled = opus(3, "click", 3);
    unlabelled.label = None;
    assert_eq!(check(&sound_file(&[unlabelled]).unwrap()), Err(Refusal::NoLabel(0)));

    let twice = sound_file(&[opus(3, "click", 3), opus(4, "click", 3)]).unwrap();
    assert_eq!(check(&twice), Err(Refusal::LabelTwice(2)));
    let handle_twice = sound_file(&[opus(3, "click", 3), opus(3, "chime", 3)]).unwrap();
    assert_eq!(check(&handle_twice), Err(Refusal::HandleTwice(2)));

    // The bank after the sound that names it, and a bank not in the file.
    let late_bank = sound_file(&[local(2, "keys", &[1]), bank(1, "piano")]).unwrap();
    assert_eq!(check(&late_bank), Err(Refusal::BankMissing(0)));

    // A sound's blocks out of order, and a sound left incomplete.
    let long = opus(4, "chime", 60);
    let mut swapped = records_of(core::slice::from_ref(&long));
    swapped.swap(1, 2);
    assert_eq!(check(&file_of(&swapped)), Err(Refusal::OutOfPlace(1)));
    let mut cut = records_of(core::slice::from_ref(&long));
    cut.pop();
    assert_eq!(check(&file_of(&cut)), Err(Refusal::Incomplete(4)));
    let mut data_first = records_of(core::slice::from_ref(&long));
    data_first.swap(0, 1);
    assert_eq!(check(&file_of(&data_first)), Err(Refusal::OutOfPlace(0)));

    // A damaged record, a file cut inside a record, and no sound.
    let mut damaged = file_of(&good);
    damaged[6] ^= 0xFF;
    assert_eq!(check(&damaged), Err(Refusal::Damaged(0)));
    let whole = file_of(&good);
    assert_eq!(check(&whole[..whole.len() - 1]), Err(Refusal::Truncated));
    assert_eq!(check(&[]), Err(Refusal::Empty));

    // Too many sounds, and too many bytes.
    let many: Vec<Sound> =
        (0..=MAX_SOUNDS_PER_FILE).map(|index| opus(u8::try_from(index).unwrap(), &format!("s{index}"), 1)).collect();
    assert_eq!(check(&sound_file(&many).unwrap()), Err(Refusal::TooManySounds));
    assert_eq!(check(&vec![0; MAX_SOUND_FILE_BYTES + 1]), Err(Refusal::TooLarge));

    // A store too small to hold the file's sounds.
    let mut arena = vec![0; 64];
    assert_eq!(check_sounds(&whole, &mut arena, &mut |_| {}), Err(Refusal::Unplayable));
}

/// A stream file of `packets` packets.
fn stream(packets: usize) -> Vec<u8> {
    stream_file(7, 1, b"Episode 1", PACKET, &opus_packets(packets)).unwrap()
}

// DEC-7649 item 2: a stream file is a live Opus OBJECT carrying its length
// in tag 10, then DATA records of the same length but the last, each where
// arithmetic says, numbered from block 0 modulo 2^16.
#[test]
fn a_stream_file_is_seekable_by_arithmetic() {
    let packets = 1_000;
    let file = stream(packets);
    let stream = check_stream(&file).unwrap();
    assert_eq!(stream.label, b"Episode 1");
    assert_eq!(stream.packet_bytes, PACKET);
    assert_eq!(stream.blocks, 1_000);
    // DEC-7649's design, section 2.2: K = floor((1,016 - 5) / B), 25 at 40 bytes.
    assert_eq!(stream.per_record(), u32::try_from((MAX_BODY - DATA_FIXED) / usize::from(PACKET)).unwrap());
    assert_eq!(stream.per_record(), 25);
    assert_eq!(stream.records(), 40);
    let all: Vec<&[u8]> = records(&file).collect();
    assert_eq!(all.len(), 41);
    let expected = opus_packets(packets);
    let mut offset = 0;
    for (index, record) in all.iter().enumerate() {
        if index > 0 {
            let number = u32::try_from(index - 1).unwrap();
            assert_eq!(stream.record_offset(number), offset);
            let held = stream.data(number, record).unwrap();
            let first = usize::try_from(number * stream.per_record()).unwrap() * usize::from(PACKET);
            assert_eq!(held, &expected[first..first + held.len()]);
        }
        offset += record.len();
    }
    assert_eq!(stream.record_of(999), 39);
    assert_eq!(stream.record_of(25), 1);
    // The receiver reads the OBJECT as a live sound's, its tag with it.
    let Ok(Record::Object(object)) = parse(all[0]) else { panic!("an OBJECT") };
    assert_eq!((object.samples, object.blocks, object.stream_blocks), (0, 0, Some(1_000)));
}

// DEC-7649 item 2: the last record may be short, and a stream longer than
// 65,536 blocks numbers them modulo 2^16, as a live sound's are.
#[test]
fn a_stream_files_last_record_is_short_and_its_numbers_wrap() {
    let file = stream(26);
    let stream = check_stream(&file).unwrap();
    assert_eq!((stream.records(), stream.blocks_in(0), stream.blocks_in(1), stream.blocks_in(2)), (2, 25, 1, 0));
    let long = Stream { blocks: 70_000, ..stream };
    assert_eq!(long.blocks_in(2_799), 25);
    assert_eq!(long.blocks_in(2_800), 0);
    // Record 2,622 holds blocks 65,550 onwards: numbered 14.
    let packets = opus_packets(25);
    let sound = {
        let mut sound = Sound::live(7, 1, Codec::Opus, neoteletext_audio::OPUS_RATE, PACKET).unwrap();
        sound.label = Some(b"Episode 1".to_vec());
        sound
    };
    let record = sound.packet_records(14, &packets).unwrap().remove(0);
    assert_eq!(long.data(2_622, &record), Ok(&packets[..]));
    assert_eq!(long.data(2_621, &record), Err(Refusal::OutOfPlace(2_622)));
}

// DEC-7649 item 2: each rule of a stream file refuses a file that breaks
// it.
#[test]
fn a_stream_file_that_breaks_a_rule_is_refused() {
    let file = stream(60);
    let all: Vec<Vec<u8>> = records(&file).map(<[u8]>::to_vec).collect();
    // Short of its length, a record more, a record out of place.
    assert_eq!(check_stream(&file_of(&all[..2])), Err(Refusal::Short));
    let mut extra = all.clone();
    extra.push(all[1].clone());
    assert_eq!(check_stream(&file_of(&extra)), Err(Refusal::Extra(4)));
    let mut swapped = all.clone();
    swapped.swap(1, 2);
    assert_eq!(check_stream(&file_of(&swapped)), Err(Refusal::OutOfPlace(1)));
    // A sound file is no stream file, nor is a file without a label.
    let sounds = sound_file(&[opus(3, "click", 3)]).unwrap();
    assert_eq!(check_stream(&sounds), Err(Refusal::WrongKind(0)));
    assert_eq!(check_stream(&[]), Err(Refusal::Empty));
    let unlabelled = stream_file(7, 1, b"", PACKET, &opus_packets(2)).unwrap();
    assert_eq!(check_stream(&unlabelled), Err(Refusal::NoLabel(0)));
    // A stream of no packets is not written.
    assert_eq!(stream_file(7, 1, b"x", PACKET, &[]), Err(EncodeError::Stream));
}

// DEC-7649 item 2: tag 10 is read on a live Opus OBJECT alone, 4 bytes and
// not 0; on any other OBJECT it is skipped as an unknown tag is.
#[test]
fn tag_10_is_a_live_opus_sounds_alone() {
    let live = Sound::live(7, 1, Codec::Opus, neoteletext_audio::OPUS_RATE, PACKET).unwrap();
    let with = |object: &[u8], value: &[u8]| {
        let mut body = object[4..object.len() - 4].to_vec();
        body.extend([TAG_STREAM_BLOCKS, u8::try_from(value.len()).unwrap()]);
        body.extend_from_slice(value);
        frame(TYPE_OBJECT, &body)
    };
    let live_object = live.object_record().unwrap();
    let read = |record: &[u8]| match parse(record) {
        Ok(Record::Object(object)) => Ok(object.stream_blocks),
        Ok(_) => panic!("an OBJECT"),
        Err(error) => Err(error),
    };
    assert_eq!(read(&with(&live_object, &5_u32.to_be_bytes())), Ok(Some(5)));
    assert!(read(&with(&live_object, &0_u32.to_be_bytes())).is_err(), "never 0");
    assert!(read(&with(&live_object, &[0, 5])).is_err(), "4 bytes");
    let stored = opus(3, "click", 3).object_record().unwrap();
    assert_eq!(read(&with(&stored, &[0, 5])), Ok(None), "skipped on a stored sound");
    // The writer puts it on a live Opus sound alone.
    let mut wrong = opus(3, "click", 3);
    wrong.stream_blocks = Some(3);
    assert_eq!(wrong.object_record(), Err(EncodeError::Stream));
}
