//! The receiver's part in sound for JavaScript pages (neoteletext-common's
//! DEC-7649 items 2 and 5): handles reserved for the port's own sounds,
//! refused on every other carriage; and a live sound ended exactly at its
//! last block.
#![cfg(all(feature = "encode", feature = "opus"))]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, so it uses indexing into data it built to a known size and `unwrap` on results it expects to be good"
)]

use neoteletext_audio::encode::{Command, Sound, packets};
use neoteletext_audio::port::{SoundFormat, SoundId, Start, VoiceSink};
use neoteletext_audio::receiver::Receiver;
use neoteletext_audio::record::{Control, Record, parse};
use neoteletext_audio::store::Entry;
use neoteletext_audio::{Codec, LIVE_STALL_MS, OPUS_RATE};

/// The handles a browser reserves for a script's sounds and its stream
/// (the design of DEC-7649, section 3.4: 192 to 254 for loads, 255 for the
/// stream).
const RESERVED: core::ops::RangeInclusive<u8> = 192..=255;
/// A loaded sound's handle.
const LOADED: u8 = 200;
/// The stream's handle.
const STREAM: u8 = 255;
/// A sender's handle.
const SENDERS: u8 = 10;
/// A constant-rate Opus packet: 16 kbit/s at 20 ms.
const PACKET: u16 = 40;
/// The table of contents of a CELT-only full-band 20 ms mono frame, one a
/// packet (RFC 6716 section 3.1: configuration 31, code 0), so that any
/// bytes after it decode.
const CELT_FULL_BAND_20_MS: u8 = 31 << 3;
/// The store's bytes.
const ARENA: usize = 64 * 1024;
/// The audio channel a script's stream plays on.
const STREAM_CHANNEL: u8 = 3;

/// What the sink was asked to do, in order.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Call {
    Define(SoundId),
    Forget(SoundId),
    Stream(u8, SoundId),
    StreamSamples(u8, SoundId, usize),
    EndStream(u8, SoundId),
    Start(u8, SoundId),
    Stop(u8),
    Concealed(SoundId, u16),
}

#[derive(Default)]
struct Recorder {
    calls: Vec<Call>,
}

impl Recorder {
    fn take(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }
}

impl VoiceSink for Recorder {
    fn define(&mut self, sound: SoundId, _: SoundFormat) {
        self.calls.push(Call::Define(sound));
    }
    fn samples(&mut self, _: SoundId, _: u32, _: &[i16]) {}
    fn forget(&mut self, sound: SoundId) {
        self.calls.push(Call::Forget(sound));
    }
    fn stream(&mut self, channel: u8, sound: SoundId, _: u32) {
        self.calls.push(Call::Stream(channel, sound));
    }
    fn stream_samples(&mut self, channel: u8, sound: SoundId, pcm: &[i16]) {
        self.calls.push(Call::StreamSamples(channel, sound, pcm.len()));
    }
    fn end_stream(&mut self, channel: u8, sound: SoundId) {
        self.calls.push(Call::EndStream(channel, sound));
    }
    fn start(&mut self, channel: u8, start: Start) {
        self.calls.push(Call::Start(channel, start.sound));
    }
    fn stop(&mut self, channel: u8, _: u16) {
        self.calls.push(Call::Stop(channel));
    }
    fn gain(&mut self, _: u8, _: u8, _: u16) {}
    fn concealed(&mut self, sound: SoundId, block: u16, _: u32) {
        self.calls.push(Call::Concealed(sound, block));
    }
}

/// `count` Opus packets made from a seed: a CELT frame decodes whatever
/// its bytes.
fn opus_packets(count: usize, seed: u32) -> Vec<u8> {
    let mut state = seed | 1;
    let mut out = Vec::new();
    for _ in 0..count {
        out.push(CELT_FULL_BAND_20_MS);
        out.extend((1..PACKET).map(|_| {
            // xorshift32 (Marsaglia 2003).
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state.to_le_bytes()[0]
        }));
    }
    out
}

/// A stored Opus sound of four packets.
fn stored(handle: u8) -> Sound {
    Sound::opus(handle, 1, PACKET, &opus_packets(4, u32::from(handle)), 4 * neoteletext_audio::OPUS_FRAME_SAMPLES)
        .unwrap()
}

fn id(sound: &Sound) -> SoundId {
    SoundId { handle: sound.handle, generation: sound.generation }
}

/// A play of `sound` on `channel` for the whole service, by a sender.
fn play(channel: u8, sequence: u16, sound: &Sound) -> Vec<u8> {
    Command {
        channel,
        sequence,
        operation: 1,
        handle: sound.handle,
        generation: sound.generation,
        gain: 80,
        fade_ms: 0,
        flags: 0,
        duck: 0,
        page: None,
        music: None,
    }
    .record()
}

/// The same play as a port gives it, by a rule's command.
fn command(channel: u8, sound: &Sound) -> Control {
    let record = play(channel, 0, sound);
    let Ok(Record::Control(control)) = parse(&record) else { panic!("a play is a CONTROL record") };
    control
}

/// The OBJECT and DATA records of `sound`, and a play of it.
fn records(sound: &Sound) -> Vec<Vec<u8>> {
    let mut records = vec![sound.object_record().unwrap()];
    records.extend(sound.data_records());
    records.push(play(0, 1, sound));
    records
}

/// How a test carries a sender's records: each record, the records as a
/// file, as broadcast packets, or as one push message.
type Carry = fn(&mut Receiver<'_, 8, 2>, &[Vec<u8>], &[u8], &[u8], &mut Recorder);

// DEC-7649 item 5: once a port has reserved the script's handles, a
// sender's records that define, fill or play one are refused and counted
// on every carriage: a record, a file, broadcast packets and a push
// message. Without the reserve the same records are read and played, as
// every receiver before the reserve read them.
#[test]
fn reserved_handles_are_refused_on_every_other_carriage() {
    let sound = stored(LOADED);
    let records = records(&sound);
    let file: Vec<u8> = records.concat();
    let (broadcast, _) = packets(0, 0, &records);
    let message: Vec<u8> = broadcast.iter().flat_map(|packet| packet.bytes).collect();

    // Unreserved, the sound is stored and plays.
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    receiver.push_file(&file, &mut sink);
    assert!(receiver.store().entry(LOADED).is_some_and(Entry::complete));
    assert!(sink.take().contains(&Call::Start(0, id(&sound))));
    assert_eq!(receiver.statistics().reserved_refused, 0);

    let carriages: [(&str, Carry); 4] = [
        ("record", |receiver, records, _, _, sink| {
            for record in records {
                receiver.push_record(record, sink);
            }
        }),
        ("file", |receiver, _, file, _, sink| {
            receiver.push_file(file, sink);
        }),
        ("packets", |receiver, _, _, message, sink| {
            for bytes in message.as_chunks::<42>().0 {
                receiver.push_packet(&neoteletext_core::packet::Packet { bytes: *bytes }, sink);
            }
        }),
        ("message", |receiver, _, _, message, sink| {
            receiver.push_message(message, sink).unwrap();
        }),
    ];
    for (name, carry) in carriages {
        let mut arena = vec![0; ARENA];
        let mut receiver = Receiver::<8, 2>::new(&mut arena);
        let mut sink = Recorder::default();
        receiver.reserve(Some(RESERVED), &mut sink);
        carry(&mut receiver, &records, &file, &message, &mut sink);
        assert!(receiver.store().entry(LOADED).is_none(), "{name}: nothing is stored under a reserved handle");
        assert_eq!(sink.take(), [], "{name}: nothing is played");
        // The OBJECT, each DATA record and the play.
        assert_eq!(receiver.statistics().reserved_refused, u32::try_from(records.len()).unwrap(), "{name}");
    }
}

// DEC-7649 item 5: a sender's sound may not name a reserved bank, nor play
// a reserved handle the port filled.
#[test]
fn a_sender_cannot_name_a_reserved_bank_or_play_a_reserved_sound() {
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    receiver.reserve(Some(RESERVED), &mut sink);
    let mut local = Sound::local(SENDERS, 1, Codec::Synth7, &[]).unwrap();
    local.banks = vec![LOADED];
    receiver.push_record(&local.object_record().unwrap(), &mut sink);
    assert!(receiver.store().entry(SENDERS).is_none());
    let sound = stored(LOADED);
    for record in &records(&sound)[..2] {
        receiver.push_reserved_record(record, &mut sink);
    }
    assert!(receiver.store().entry(LOADED).is_some_and(Entry::complete));
    receiver.push_record(&play(1, 1, &sound), &mut sink);
    assert_eq!(sink.take(), []);
    assert_eq!(receiver.statistics().reserved_refused, 2);
    // The port plays it by a rule's command.
    receiver.rule_command(&command(1, &sound), &mut sink);
    assert!(sink.take().contains(&Call::Start(1, id(&sound))));
}

// DEC-7649 item 5: the port's own carriage carries only OBJECT and DATA
// records of reserved handles.
#[test]
fn the_ports_own_records_reach_only_reserved_handles() {
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    // Nothing is reserved yet: the port's own carriage reaches nothing.
    let sound = stored(LOADED);
    receiver.push_reserved_record(&sound.object_record().unwrap(), &mut sink);
    assert!(receiver.store().entry(LOADED).is_none());
    receiver.reserve(Some(RESERVED), &mut sink);
    let senders = stored(SENDERS);
    for record in records(&senders) {
        receiver.push_reserved_record(&record, &mut sink);
    }
    assert!(receiver.store().entry(SENDERS).is_none(), "a handle outside the reserve");
    let mut records = records(&sound);
    let control = records.pop().unwrap();
    receiver.push_reserved_record(&control, &mut sink);
    for record in &records {
        receiver.push_reserved_record(record, &mut sink);
    }
    assert!(receiver.store().entry(LOADED).is_some_and(Entry::complete));
    assert_eq!(sink.take(), [], "a CONTROL record is no record of the port's carriage");
    // The first OBJECT, the sender's three records and the CONTROL.
    assert_eq!(receiver.statistics().reserved_refused, 5);
}

// DEC-7649 item 5: a reserved handle only ever holds what the port put
// there. What a sender had already put under one is forgotten when the
// handles are reserved, and a channel playing it stops.
#[test]
fn reserving_forgets_what_a_sender_put_there() {
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    let sound = stored(LOADED);
    for record in records(&sound) {
        receiver.push_record(&record, &mut sink);
    }
    assert!(sink.take().contains(&Call::Start(0, id(&sound))));
    receiver.reserve(Some(RESERVED), &mut sink);
    assert_eq!(sink.take(), [Call::Stop(0), Call::Forget(id(&sound))]);
    assert!(receiver.store().entry(LOADED).is_none());
    assert_eq!(receiver.reserved(), Some(RESERVED));
    receiver.reserve(None, &mut sink);
    assert_eq!(receiver.reserved(), None);
}

// DEC-7649 item 5: a sender's sound never evicts one of the port's own,
// which the port alone loads and releases.
#[test]
fn a_senders_sound_never_evicts_the_ports_own() {
    // Room for one sound of four packets and its bitmap, not two.
    let mut arena = vec![0; 200];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    receiver.reserve(Some(RESERVED), &mut sink);
    for record in &records(&stored(LOADED))[..2] {
        receiver.push_reserved_record(record, &mut sink);
    }
    receiver.push_record(&stored(SENDERS).object_record().unwrap(), &mut sink);
    assert!(receiver.store().entry(LOADED).is_some(), "the port's sound stays");
    assert!(receiver.store().entry(SENDERS).is_none());
    assert_eq!(receiver.statistics().resource_limits, 1);
}

/// A port's stream: a live Opus sound on the stream's handle, played on
/// the stream's channel, made of seeded packets.
struct Streamed {
    sound: Sound,
    packets: Vec<u8>,
}

impl Streamed {
    fn start(receiver: &mut Receiver<'_, 8, 2>, sink: &mut Recorder) -> Self {
        let sound = Sound::live(STREAM, 1, Codec::Opus, OPUS_RATE, PACKET).unwrap();
        receiver.reserve(Some(RESERVED), sink);
        receiver.push_reserved_record(&sound.object_record().unwrap(), sink);
        receiver.rule_command(&command(STREAM_CHANNEL, &sound), sink);
        Self { sound, packets: opus_packets(16, 9) }
    }

    fn push(&self, receiver: &mut Receiver<'_, 8, 2>, blocks: core::ops::Range<u16>, sink: &mut Recorder) {
        let bytes = usize::from(PACKET);
        for block in blocks {
            let packet = &self.packets[usize::from(block) * bytes..usize::from(block + 1) * bytes];
            for record in self.sound.packet_records(block, packet).unwrap() {
                receiver.push_reserved_record(&record, sink);
            }
        }
    }
}

/// How many blocks of `sound` a call list gives the stream's channel.
fn streamed(calls: &[Call], sound: SoundId) -> usize {
    calls.iter().filter(|call| matches!(call, Call::StreamSamples(STREAM_CHANNEL, held, _) if *held == sound)).count()
}

// DEC-7649 item 2: a live sound told its last block plays every block to
// it and none after, then ends its stream at the sink, once; the channel
// is free, nothing stops it two seconds later as a stalled sound, and the
// receiver needs no tick for it.
#[test]
fn a_live_sound_ends_at_its_last_block() {
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    receiver.tick(1_000, &mut sink);
    let stream = Streamed::start(&mut receiver, &mut sink);
    let sound = id(&stream.sound);
    stream.push(&mut receiver, 0..6, &mut sink);
    let calls = sink.take();
    assert_eq!(calls[..2], [Call::Stream(STREAM_CHANNEL, sound), Call::StreamSamples(STREAM_CHANNEL, sound, 960)]);
    assert!(calls.contains(&Call::Start(STREAM_CHANNEL, sound)));
    // Told the end before the last blocks have come: nothing ends yet.
    assert!(receiver.end_live(sound, 9, &mut sink));
    assert_eq!(sink.take(), []);
    stream.push(&mut receiver, 6..10, &mut sink);
    let calls = sink.take();
    assert_eq!(streamed(&calls, sound), 4);
    assert_eq!(calls.last(), Some(&Call::EndStream(STREAM_CHANNEL, sound)), "{calls:?}");
    assert_eq!(calls.iter().filter(|call| matches!(call, Call::EndStream(..))).count(), 1);
    // A block after the last is never played.
    stream.push(&mut receiver, 10..12, &mut sink);
    assert_eq!(sink.take(), []);
    // Nothing stalls: no stop and no fade two seconds on.
    assert_eq!(receiver.next_tick_ms(), None);
    receiver.tick(1_000 + 2 * LIVE_STALL_MS, &mut sink);
    assert_eq!(sink.take(), []);
    // It plays no more: a port plays it again as a new generation.
    receiver.rule_command(&command(STREAM_CHANNEL, &stream.sound), &mut sink);
    assert_eq!(sink.take(), []);
}

// DEC-7649 item 2: a block before the last still missing when the last
// has come is concealed at once, since nothing more is coming, and the
// stream ends after it.
#[test]
fn a_block_missing_before_the_end_is_concealed_at_once() {
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 2>::new(&mut arena);
    let mut sink = Recorder::default();
    let stream = Streamed::start(&mut receiver, &mut sink);
    let sound = id(&stream.sound);
    stream.push(&mut receiver, 0..8, &mut sink);
    // Block 8 is lost; 9, the last, waits for it, as it is fewer than three
    // behind.
    stream.push(&mut receiver, 9..10, &mut sink);
    assert_eq!(streamed(&sink.take(), sound), 8);
    assert!(receiver.end_live(sound, 9, &mut sink));
    let calls = sink.take();
    assert_eq!(
        calls,
        [
            Call::Concealed(sound, 8),
            Call::StreamSamples(STREAM_CHANNEL, sound, 960),
            Call::StreamSamples(STREAM_CHANNEL, sound, 960),
            Call::EndStream(STREAM_CHANNEL, sound),
        ]
    );
    assert_eq!(receiver.statistics().concealed, 1);
    // A sound the receiver does not hold as live is not ended.
    assert!(!receiver.end_live(SoundId { handle: STREAM, generation: 2 }, 0, &mut sink));
}
