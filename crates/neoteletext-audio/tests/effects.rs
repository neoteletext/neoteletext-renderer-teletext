//! The effects in the audio profile (rdm DEC-7769,
//! `neoteletext-common/docs/audio/effects.md` section 4; TODO-7797 items 10
//! to 12; `graphicequaliser.md` GEQ-1, DEC-8301 item 2): codecs 22
//! `tapeecho`, 23 `hallreverb`, 24 `bandvocoder` and 25 `graphicequaliser`, the
//! OBJECT rule that makes an effect always a local sound, the receiver's
//! start of one as a page's local sound, and the encoder that writes it.
//! What a build without the effects does is tested in the crate's own
//! record tests, which that build runs.
#![cfg(all(
    feature = "encode",
    feature = "tapeecho",
    feature = "hallreverb",
    feature = "bandvocoder",
    feature = "graphicequaliser",
    feature = "synth303"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio::encode::{Command, EncodeError, Sound, frame};
use neoteletext_audio::port::{LocalStart, SoundFormat, SoundId, Start, VoiceSink};
use neoteletext_audio::receiver::Receiver;
use neoteletext_audio::record::{
    LOCAL_SOUND, Record, RecordError, TAG_BANKS, TAG_LOCAL, TAG_TOTAL_BYTES, TYPE_OBJECT, parse,
};
use neoteletext_audio::{Codec, INSTRUMENT_BLOCK_SAMPLES, INSTRUMENT_RATE, local_charge, rate_code};

/// The four effects, by code and name (effects.md section 4 item 1;
/// graphicequaliser.md GEQ-1).
const EFFECTS: [(Codec, u8); 4] =
    [(Codec::tapeecho, 22), (Codec::hallreverb, 23), (Codec::bandvocoder, 24), (Codec::graphicequaliser, 25)];
/// An effect's setup block (MIDI-23): input level 127 from channel 0
/// (controller 20), take mask 1 (24), at tick 0.
const SETUP: [u8; 8] = [0x00, 0xB0, 20, 127, 0x00, 0xB0, 24, 1];
/// The page the local sounds belong to.
const PAGE: u16 = 0x101;
/// The handle of the instruments' bank.
const BANK: u8 = 9;
/// The rates the profile names (REQ-AUD-002), one of which an effect may
/// take.
const RATES: [u32; 8] = [8_000, 11_025, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000];

/// What the sink was given of local sounds.
#[derive(Default)]
struct Recorder {
    /// The local starts: channel, the start with no setup, the setup.
    locals: Vec<(u8, LocalStart<'static>, Vec<u8>)>,
    /// The banks of local sounds given.
    local_banks: Vec<(u8, SoundId, u8)>,
    /// The channels stopped, in order.
    stops: Vec<u8>,
    /// Streams begun.
    streams: usize,
}

impl VoiceSink for Recorder {
    fn define(&mut self, _: SoundId, _: SoundFormat) {}
    fn samples(&mut self, _: SoundId, _: u32, _: &[i16]) {}
    fn forget(&mut self, _: SoundId) {}
    fn stream(&mut self, _: u8, _: SoundId, _: u32) {
        self.streams += 1;
    }
    fn stream_samples(&mut self, _: u8, _: SoundId, _: &[i16]) {}
    fn end_stream(&mut self, _: u8, _: SoundId) {}
    fn start(&mut self, _: u8, _: Start) {}
    fn stop(&mut self, channel: u8, _: u16) {
        self.stops.push(channel);
    }
    fn gain(&mut self, _: u8, _: u8, _: u16) {}
    fn plays_local(&self) -> bool {
        true
    }
    fn local_bank(&mut self, channel: u8, sound: SoundId, index: u8, _image: &[u8]) {
        self.local_banks.push((channel, sound, index));
    }
    fn local(&mut self, channel: u8, start: LocalStart<'_>) {
        self.locals.push((channel, LocalStart { setup: &[], ..start }, start.setup.to_vec()));
    }
}

/// An effect's OBJECT, written by hand: handle 5, generation 1, id 5,
/// `codec`, rate code `rate`, the setup's length as the block bytes,
/// `blocks` blocks of the instruments' samples, then `tags`.
fn object(codec: u8, rate: u8, blocks: u16, tags: &[&[u8]]) -> Vec<u8> {
    let mut body = vec![5, 0, 1, 0, 0, 0, 5, codec, rate];
    body.extend_from_slice(&(SETUP.len() as u16).to_be_bytes());
    body.extend_from_slice(&(u32::from(blocks) * INSTRUMENT_BLOCK_SAMPLES).to_be_bytes());
    body.extend_from_slice(&blocks.to_be_bytes());
    for tag in tags {
        body.extend_from_slice(tag);
    }
    frame(TYPE_OBJECT, &body)
}

/// The tag of the total bytes a sound of one setup block holds.
fn total_tag() -> Vec<u8> {
    total_tag_of(1)
}

/// The tag of the total bytes a sound of `blocks` setup blocks holds.
fn total_tag_of(blocks: u32) -> Vec<u8> {
    let mut tag = vec![TAG_TOTAL_BYTES, 4];
    tag.extend_from_slice(&(SETUP.len() as u32 * blocks).to_be_bytes());
    tag
}

/// The local tag.
const LOCAL_TAG: [u8; 3] = [TAG_LOCAL, 1, LOCAL_SOUND];
/// The rate code of the instruments' rate, 48,000 Hz.
fn instrument_rate() -> u8 {
    rate_code(INSTRUMENT_RATE).unwrap()
}

/// A play of `sound` on `channel` belonging to `page`, with `flags`.
fn play(channel: u8, sequence: u16, sound: &Sound, page: Option<u16>, flags: u8) -> Vec<u8> {
    Command {
        channel,
        sequence,
        operation: 1,
        handle: sound.handle,
        generation: sound.generation,
        gain: 80,
        fade_ms: 5,
        flags,
        duck: 0,
        page,
        music: None,
    }
    .record()
}

fn push(receiver: &mut Receiver<'_, 8, 2>, sound: &Sound, sink: &mut Recorder) {
    receiver.push_record(&sound.object_record().unwrap(), sink);
    for record in sound.data_records() {
        receiver.push_record(&record, sink);
    }
}

/// An effect's local sound with handle `handle`.
fn effect(handle: u8, codec: Codec) -> Sound {
    Sound::local(handle, 1, codec, &SETUP).unwrap()
}

/// A synth303 local sound with handle `handle`, naming the bank [`BANK`].
fn instrument(handle: u8) -> Sound {
    let mut sound = Sound::local(handle, 1, Codec::synth303, &[0x00, 0xB0, 7, 100]).unwrap();
    sound.banks = vec![BANK];
    sound
}

/// A receiver with the page open and synth303's bank stored.
fn receiver_with_bank<'a>(arena: &'a mut [u8], sink: &mut Recorder) -> Receiver<'a, 8, 2> {
    let mut receiver: Receiver<'_, 8, 2> = Receiver::new(arena);
    receiver.open_page(Some(PAGE), sink);
    // synth303's patch is 8 bytes (S303-14); a bank of one.
    push(&mut receiver, &Sound::bank(BANK, 1, Codec::synth303, &[64, 40, 96, 72, 56, 96, 0, 127]).unwrap(), sink);
    receiver
}

// Verifies DEC-7769, effects.md section 4 item 1 (TODO-7797 item 10): codes
// 22, 23, 24 and 25 are the four effects (graphicequaliser.md GEQ-1), each
// code round trips, and each is
// an effect whose block is an event list, with no banks, one variant and
// only the instruments' rate, 48,000 Hz.
#[test]
fn the_effect_codecs() {
    for (codec, code) in EFFECTS {
        assert_eq!(Codec::from_code(code), Some(codec));
        assert_eq!(codec.code(), code);
        assert!(codec.is_effect() && codec.is_event(), "{codec:?}");
        assert!(!codec.has_banks() && !codec.is_bank() && !Codec::is_family_code(code), "{codec:?}");
        assert_eq!(codec.variants(), 1);
        assert_eq!(RATES.iter().filter(|&&hz| codec.allows_rate(hz)).collect::<Vec<_>>(), [&48_000]);
    }
    // No other codec is an effect.
    for code in (0..=u8::MAX).filter(|code| !(22..=25).contains(code)) {
        assert!(Codec::from_code(code).is_none_or(|codec| !codec.is_effect()), "{code}");
    }
    assert_eq!(Codec::from_code(26), None, "26 is reserved");
}

// Verifies DEC-7769, effects.md section 4 item 2 (TODO-7797 item 10): an
// effect's OBJECT with the local tag, one block and rate code 7 parses as a
// local sound; the hand-made OBJECT is the encoder's, byte for byte.
#[test]
fn an_effects_object_is_a_local_sound() {
    for (codec, code) in EFFECTS {
        let bytes = object(code, instrument_rate(), 1, &[&total_tag(), &LOCAL_TAG]);
        assert_eq!(bytes, effect(5, codec).object_record().unwrap(), "{codec:?}");
        let Ok(Record::Object(read)) = parse(&bytes) else { panic!("{codec:?} not read") };
        assert_eq!((read.codec, read.local, read.blocks, read.bank_count), (Some(codec), true, 1, 0));
        assert_eq!(read.rate_hz, 48_000);
    }
}

// Verifies DEC-7769, effects.md section 4 item 2 (TODO-7797 item 10): an
// effect's OBJECT without the local tag, with a banks tag, with two blocks or
// at another rate is refused, and the receiver counts it among records
// refused and stores nothing.
#[test]
fn an_effects_object_that_is_no_local_sound_is_refused_and_counted() {
    for (codec, code) in EFFECTS {
        let rate = instrument_rate();
        let other_rates = RATES.iter().filter(|&&hz| hz != 48_000).map(|&hz| rate_code(hz).unwrap());
        let mut refused = vec![
            ("effect", object(code, rate, 1, &[&total_tag()])),
            ("effect banks", object(code, rate, 1, &[&[TAG_BANKS, 1, BANK], &total_tag(), &LOCAL_TAG])),
            ("local", object(code, rate, 2, &[&total_tag_of(2), &LOCAL_TAG])),
        ];
        refused.extend(other_rates.map(|other| ("sample rate", object(code, other, 1, &[&total_tag(), &LOCAL_TAG]))));
        // Each is refused for its own reason: no local tag, banks, two
        // blocks, another rate.
        for (what, bytes) in refused {
            assert_eq!(parse(&bytes), Err(RecordError::BadValue(what)), "{codec:?}");
            let mut arena = vec![0_u8; 64 * 1024];
            let mut receiver: Receiver<'_, 8, 2> = Receiver::new(&mut arena);
            let mut sink = Recorder::default();
            receiver.push_record(&bytes, &mut sink);
            assert_eq!(receiver.statistics().records_refused, 1, "{codec:?} {what}");
            assert!(receiver.store().entry(5).is_none(), "{codec:?} {what}");
        }
    }
}

// Verifies DEC-7769, effects.md section 4 items 2 and 3 (TODO-7797 item 11;
// RULE-60): a play of an effect's local sound gives the sink a local start
// with the effect's code, variant 0, option 0 and the setup, and no bank;
// nothing is streamed; it ends when its page closes and starts again when
// it opens.
#[test]
fn a_play_of_an_effect_starts_it_as_a_local_sound() {
    for (codec, code) in EFFECTS {
        let mut arena = vec![0_u8; 64 * 1024];
        let mut receiver: Receiver<'_, 8, 2> = Receiver::new(&mut arena);
        let mut sink = Recorder::default();
        receiver.open_page(Some(PAGE), &mut sink);
        let sound = effect(4, codec);
        push(&mut receiver, &sound, &mut sink);
        receiver.push_record(&play(1, 1, &sound, Some(PAGE), 0), &mut sink);
        let id = SoundId { handle: 4, generation: 1 };
        let start = LocalStart {
            sound: id,
            family: code,
            variant: 0,
            option: 0,
            split: 0,
            gain: 80,
            fade_ms: 5,
            duck_percent: 100,
            setup: &[],
        };
        assert_eq!(sink.locals, vec![(1, start, SETUP.to_vec())], "{codec:?}");
        assert!(sink.local_banks.is_empty() && sink.streams == 0, "{codec:?}");
        assert_eq!(receiver.local_sound(1), Some(id));
        // It ends with its page, and is armed for its return.
        receiver.open_page(Some(PAGE + 1), &mut sink);
        assert_eq!((sink.stops.clone(), receiver.local_sound(1)), (vec![1], None), "{codec:?}");
        receiver.open_page(Some(PAGE), &mut sink);
        assert_eq!((sink.locals.len(), receiver.local_sound(1)), (2, Some(id)), "{codec:?}");
        assert_eq!(receiver.statistics().local_refused, 0);
    }
}

// Verifies DEC-7769, effects.md section 10 (TODO-7797 item 11; RULE-60)
// with DEC-7888 item 2 (gap M6): on a port that measures its thread no
// local sound is refused for its number: two instruments and two effects
// start. On a port with no clock an effect is charged as an instrument is,
// and a start past the port's capacity is refused.
#[test]
fn local_sounds_are_bounded_by_their_charges() {
    // Two instruments, then two effects.
    let mut arena = vec![0_u8; 128 * 1024];
    let mut sink = Recorder::default();
    let mut receiver = receiver_with_bank(&mut arena, &mut sink);
    let (first, second, third) = (instrument(1), instrument(2), instrument(3));
    let echo = effect(4, Codec::tapeecho);
    let reverb = effect(5, Codec::hallreverb);
    for sound in [&first, &second, &third, &echo, &reverb] {
        push(&mut receiver, sound, &mut sink);
    }
    receiver.push_record(&play(0, 1, &first, Some(PAGE), 0), &mut sink);
    receiver.push_record(&play(1, 1, &second, Some(PAGE), 0), &mut sink);
    receiver.push_record(&play(2, 1, &echo, Some(PAGE), 0), &mut sink);
    receiver.push_record(&play(3, 1, &reverb, Some(PAGE), 0), &mut sink);
    let channels: Vec<(u8, u8)> = sink.locals.iter().map(|(channel, start, _)| (*channel, start.family)).collect();
    assert_eq!(channels, [(0, 20), (1, 20), (2, 22), (3, 23)]);
    assert_eq!(receiver.statistics().local_refused, 0);

    // A clockless port with room for an echo and two instruments: an effect
    // first, then two instruments, then a third refused.
    let mut arena = vec![0_u8; 128 * 1024];
    let mut sink = Recorder::default();
    let mut receiver = receiver_with_bank(&mut arena, &mut sink);
    let charge = |codec| local_charge(codec).unwrap();
    receiver.set_local_capacity(Some(charge(Codec::tapeecho) + 2 * charge(Codec::synth303)));
    for sound in [&first, &second, &third, &echo] {
        push(&mut receiver, sound, &mut sink);
    }
    receiver.push_record(&play(3, 1, &echo, Some(PAGE), 0), &mut sink);
    receiver.push_record(&play(0, 1, &first, Some(PAGE), 0), &mut sink);
    receiver.push_record(&play(1, 1, &second, Some(PAGE), 0), &mut sink);
    assert_eq!(receiver.statistics().local_refused, 0, "within the capacity");
    receiver.push_record(&play(2, 1, &third, Some(PAGE), 0), &mut sink);
    assert_eq!(receiver.statistics().local_refused, 1, "past the capacity");
    assert_eq!(receiver.local_sound(2), None);
    assert_eq!(sink.locals.len(), 3);
}

// Verifies DEC-7769, effects.md section 4 item 3 (TODO-7797 item 11;
// RULE-60): the refusals of a local sound apply to an effect: a play with no
// page, a looped play and one after the current sound are refused and
// counted.
#[test]
fn an_effect_is_refused_as_any_local_sound() {
    for (codec, _) in EFFECTS {
        let mut arena = vec![0_u8; 64 * 1024];
        let mut receiver: Receiver<'_, 8, 2> = Receiver::new(&mut arena);
        let mut sink = Recorder::default();
        receiver.open_page(Some(PAGE), &mut sink);
        let sound = effect(4, codec);
        push(&mut receiver, &sound, &mut sink);
        // No page; looped (flag 2); after the current sound (flag 4).
        receiver.push_record(&play(1, 1, &sound, None, 0), &mut sink);
        receiver.push_record(&play(1, 2, &sound, Some(PAGE), 2), &mut sink);
        receiver.push_record(&play(1, 3, &sound, Some(PAGE), 4), &mut sink);
        assert!(sink.locals.is_empty(), "{codec:?}");
        assert_eq!(receiver.statistics().local_refused, 3, "{codec:?}");
    }
}

// Verifies DEC-7769, effects.md section 4 item 2 (TODO-7797 item 12): the
// encoder writes an effect's local sound with no banks, which the reader
// takes back; it refuses an effect that is not a local sound
// (EncodeError::Encoder) and an effect that names banks
// (EncodeError::Banks).
#[test]
fn the_encoder_writes_an_effect_only_as_a_local_sound_without_banks() {
    for (codec, _) in EFFECTS {
        let sound = effect(6, codec);
        assert!(sound.local && sound.banks.is_empty());
        let bytes = sound.object_record().unwrap();
        let Ok(Record::Object(read)) = parse(&bytes) else { panic!("{codec:?}") };
        assert_eq!((read.codec, read.local, read.bank_count, read.blocks), (Some(codec), true, 0, 1));
        assert_eq!(read.handle, 6);
        // Not local: refused.
        let stored = Sound::events(6, 1, codec, &[&SETUP[..]]).unwrap();
        assert!(!stored.local);
        assert_eq!(stored.object_record(), Err(EncodeError::Encoder), "{codec:?}");
        // With banks: refused.
        let mut banked = effect(6, codec);
        banked.banks = vec![BANK];
        assert_eq!(banked.object_record(), Err(EncodeError::Banks), "{codec:?}");
    }
}
