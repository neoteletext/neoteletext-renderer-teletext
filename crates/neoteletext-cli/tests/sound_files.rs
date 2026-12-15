//! Tests of `neottx sound pack`, `stream` and `check` (neoteletext-common's
//! DEC-7649 items 1 and 2): what the commands write reads back through the
//! receiver's file carriage as a browser reads it, and the checks refuse
//! what a browser would.
#![cfg(feature = "sound")]

mod common;

use common::{folder, neottx};

use neoteletext_audio::Codec;
use neoteletext_audio::ogg::write_ogg_opus;
use neoteletext_audio::port::{SoundFormat, SoundId, Start, VoiceSink};
use neoteletext_audio::receiver::Receiver;
use neoteletext_audio::record::{Record, parse};
use neoteletext_audio::sound_file::{MAX_SOUND_FILE_BYTES, check_sounds, check_stream};
use neoteletext_audio::store::Entry;
use neoteletext_audio::ttau::{End, records};
use std::path::{Path, PathBuf};
use std::process::Output;

/// A constant-rate packet's length: 16 kbit/s at 20 ms.
const PACKET: u16 = 40;
/// The table of contents of a CELT-only full-band 20 ms mono frame (RFC
/// 6716 section 3.1: configuration 31, code 0).
const CELT_FULL_BAND_20_MS: u8 = 31 << 3;
/// Samples in one 20 ms Opus frame at 48 kHz.
const FRAME: u64 = 960;
/// The serial number of the test's Ogg streams (RFC 3533 section 6).
const SERIAL: u32 = 3;
/// The store the files are read into: four times a sound file's bound.
const ARENA: usize = 4 * MAX_SOUND_FILE_BYTES;
/// A local sound's setup: a program change to program 1 on channel 1, then
/// controller 7 at 100, both at tick 0.
const SETUP: [u8; 7] = [0x00, 0xC0, 0x01, 0x00, 0xB0, 0x07, 100];
/// A bank image's bytes: the store keeps a bank as given, and these tests
/// never play it.
const BANK_IMAGE_BYTES: usize = 4_104;
/// The status of a usage error, and of input refused (`neoteletext_app::exit`).
const USAGE: i32 = 2;
const INPUT: i32 = 3;

/// An Ogg Opus file of `count` packets.
fn ogg(count: usize) -> Vec<u8> {
    let packets: Vec<u8> = (0..count)
        .flat_map(|index| {
            let mut packet = vec![CELT_FULL_BAND_20_MS];
            packet.extend((1..PACKET).map(|byte| u8::try_from((index * 7 + usize::from(byte)) % 251).unwrap()));
            packet
        })
        .collect();
    write_ogg_opus(&packets, PACKET, u64::try_from(count).unwrap() * FRAME, SERIAL)
}

/// Runs neottx with `arguments`, paths among them as given.
fn run(arguments: &[&str]) -> Output {
    neottx(arguments)
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A folder holding two Opus files, a bank image and a setup.
fn inputs(name: &str) -> (PathBuf, [PathBuf; 4]) {
    let folder = folder(name);
    let files =
        [folder.join("click.opus"), folder.join("chime.opus"), folder.join("piano.bank"), folder.join("keys.mid")];
    std::fs::write(&files[0], ogg(3)).unwrap();
    std::fs::write(&files[1], ogg(60)).unwrap();
    std::fs::write(&files[2], vec![0x42; BANK_IMAGE_BYTES]).unwrap();
    std::fs::write(&files[3], SETUP).unwrap();
    (folder, files)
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

// DEC-7649 item 1: `sound pack` writes a sound file of banks, local
// sounds and Opus sounds that the receiver reads whole, and `sound check`
// lists each sound.
#[test]
fn a_packed_sound_file_reads_back_whole() {
    let (folder, [click, chime, bank, setup]) = inputs("sound-pack");
    let output = folder.join("sounds.ttau");
    let bank_argument = format!("piano=synth7,{}", text(&bank));
    let local_argument = format!("keys=synth7,piano,{}", text(&setup));
    let click_argument = format!("click={}", text(&click));
    let chime_argument = format!("chime={}", text(&chime));
    let packed = run(&[
        "sound",
        "pack",
        text(&output),
        "--opus",
        &click_argument,
        "--opus",
        &chime_argument,
        "--bank",
        &bank_argument,
        "--local",
        &local_argument,
    ]);
    assert!(packed.status.success(), "{}", stderr(&packed));
    let file = std::fs::read(&output).unwrap();
    let mut arena = vec![0; ARENA];
    let mut labels = Vec::new();
    check_sounds(&file, &mut arena, &mut |found| labels.push(String::from_utf8_lossy(found.label).into_owned()))
        .unwrap();
    assert_eq!(labels, ["piano", "keys", "click", "chime"], "banks first, then local sounds, then Opus");
    let mut receiver = Receiver::<8, 1>::new(&mut arena);
    assert_eq!(receiver.push_file(&file, &mut Silent), End::Complete);
    assert_eq!(receiver.store().entries().filter(|entry| entry.complete()).count(), 4);
    assert!(receiver.store().entry(2).is_some_and(|entry| entry.banks() == [1]), "keys names piano");

    let checked = run(&["sound", "check", text(&output)]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let listing = String::from_utf8_lossy(&checked.stdout);
    assert!(listing.contains("chime: opus, 1.20 s, 2400 bytes"), "{listing}");
    assert!(listing.contains("keys: synth7, local"), "{listing}");
    assert!(listing.contains("a sound file of 4 sounds"), "{listing}");
}

// DEC-7649 item 1, DEC-7682 item 1: a local sound of a family's second or third
// variant, synth60 of synth106's and synth52 of synth53's, is packed with
// tag 5 naming it, on its family's bank, and `sound check` names it.
#[test]
fn a_local_sound_plays_the_variant_it_is_named_for() {
    let (folder, [_, _, bank, setup]) = inputs("sound-pack-variants");
    let output = folder.join("sounds.ttau");
    let arguments = [
        format!("strings=synth106,{}", text(&bank)),
        format!("brass=synth53,{}", text(&bank)),
        format!("pad=synth60,strings,{}", text(&setup)),
        format!("horn=synth52,brass,{}", text(&setup)),
        format!("lead=synth53,brass,{}", text(&setup)),
    ];
    let packed = run(&[
        "sound",
        "pack",
        text(&output),
        "--bank",
        &arguments[0],
        "--bank",
        &arguments[1],
        "--local",
        &arguments[2],
        "--local",
        &arguments[3],
        "--local",
        &arguments[4],
    ]);
    assert!(packed.status.success(), "{}", stderr(&packed));
    let file = std::fs::read(&output).unwrap();
    let mut arena = vec![0; ARENA];
    let mut found = Vec::new();
    check_sounds(&file, &mut arena, &mut |sound| {
        found.push((String::from_utf8_lossy(sound.label).into_owned(), sound.codec, sound.variant));
    })
    .unwrap();
    let expected = [
        ("strings", Codec::Bank, 0),
        ("brass", Codec::Bank, 0),
        ("pad", Codec::synth106, neoteletext_audio::record::VARIANT_synth60),
        ("horn", Codec::synth53, neoteletext_audio::record::VARIANT_synth52),
        ("lead", Codec::synth53, 0),
    ];
    let expected: Vec<(String, Codec, u8)> =
        expected.iter().map(|&(label, codec, variant)| (label.to_owned(), codec, variant)).collect();
    assert_eq!(found, expected);
    let checked = run(&["sound", "check", text(&output)]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let listing = String::from_utf8_lossy(&checked.stdout);
    for line in ["pad: synth60, local", "horn: synth52, local", "lead: synth53, local"] {
        assert!(listing.contains(line), "{line}: {listing}");
    }
}

// DEC-7154 item 1 (TODO-7155): `sound pack` writes a bank for synth303,
// family code 20, from the image its interface builds, and a local sound of
// codec 20 naming it, and the receiver reads both as synth303's.
#[test]
fn a_synth303_bank_and_local_sound_pack_and_read_back() {
    use neoteletext_audio_instruments::synth303::interface::{MOST_BANK_IMAGE_BYTES, build_bank};
    use neoteletext_audio_instruments::synth303::{Patch, Waveform};

    let (folder, [_, _, bank, setup]) = inputs("sound-pack-synth303");
    let square = Patch { waveform: Waveform::Square, cutoff: 20, ..Patch::DEFAULT };
    let mut image = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(&[Patch::DEFAULT, square], &mut image).unwrap();
    std::fs::write(&bank, &image[..length]).unwrap();
    let output = folder.join("sounds.ttau");
    let bank_argument = format!("bass=synth303,{}", text(&bank));
    let local_argument = format!("line=synth303,bass,{}", text(&setup));
    let packed = run(&["sound", "pack", text(&output), "--bank", &bank_argument, "--local", &local_argument]);
    assert!(packed.status.success(), "{}", stderr(&packed));

    let file = std::fs::read(&output).unwrap();
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 1>::new(&mut arena);
    assert_eq!(receiver.push_file(&file, &mut Silent), End::Complete);
    let codecs: Vec<(u8, Codec, bool, Vec<u8>)> = receiver
        .store()
        .entries()
        .map(|entry| (entry.sound.handle, entry.codec, entry.local, entry.banks().to_vec()))
        .collect();
    assert_eq!(codecs, [(1, Codec::Bank, false, vec![]), (2, Codec::synth303, true, vec![1])]);

    let checked = run(&["sound", "check", text(&output)]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let listing = String::from_utf8_lossy(&checked.stdout);
    assert!(listing.contains("line: synth303, local"), "{listing}");
}

// TODO-7785: `sound pack` writes a bank for synth808, family code 21, from
// the image its interface builds, and a local sound of codec 21 naming it,
// and the receiver reads both as synth808's.
// synth808.md S808-18.
#[test]
fn a_synth808_bank_and_local_sound_pack_and_read_back() {
    use neoteletext_audio::Codec;
    use neoteletext_audio_instruments::synth808::Patch;
    use neoteletext_audio_instruments::synth808::interface::{MOST_BANK_IMAGE_BYTES, build_bank};
    use neoteletext_audio_instruments::synth808::patch::byte;

    let (folder, [_, _, bank, setup]) = inputs("sound-pack-synth808");
    let long_cymbal = Patch::DEFAULT.with(byte::CY_DECAY, 127);
    let mut image = [0; MOST_BANK_IMAGE_BYTES];
    let length = build_bank(&[Patch::DEFAULT, long_cymbal], &mut image).unwrap();
    std::fs::write(&bank, &image[..length]).unwrap();
    let output = folder.join("sounds.ttau");
    let bank_argument = format!("kit=synth808,{}", text(&bank));
    let local_argument = format!("drums=synth808,kit,{}", text(&setup));
    let packed = run(&["sound", "pack", text(&output), "--bank", &bank_argument, "--local", &local_argument]);
    assert!(packed.status.success(), "{}", stderr(&packed));

    let file = std::fs::read(&output).unwrap();
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 1>::new(&mut arena);
    assert_eq!(receiver.push_file(&file, &mut Silent), End::Complete);
    let codecs: Vec<(u8, Codec, bool, Vec<u8>)> = receiver
        .store()
        .entries()
        .map(|entry| (entry.sound.handle, entry.codec, entry.local, entry.banks().to_vec()))
        .collect();
    assert_eq!(codecs, [(1, Codec::Bank, false, vec![]), (2, Codec::synth808, true, vec![1])]);

    let checked = run(&["sound", "check", text(&output)]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let listing = String::from_utf8_lossy(&checked.stdout);
    assert!(listing.contains("drums: synth808, local"), "{listing}");
}

// DEC-7682 item 2: `sound pack --events` writes a stored event sound from
// a JSON event list in the server protocol's forms, on its family's bank,
// that the receiver holds whole; and refuses an event it does not read,
// naming it.
#[test]
fn an_event_list_is_packed_as_a_stored_event_sound() {
    let (folder, [_, _, bank, _]) = inputs("sound-pack-events");
    let tune = folder.join("tune.json");
    std::fs::write(
        &tune,
        r#"{"length": {"tail_us": 100000}, "music": {"form": "events", "events": [
            {"event": "program_change", "time_us": 0, "channel": 1, "program": 1},
            {"event": "note_on", "time_us": 0, "channel": 1, "key": 60, "velocity": 100},
            {"event": "note_off", "time_us": 500000, "channel": 1, "key": 60, "velocity": 0}
        ]}}"#,
    )
    .unwrap();
    let output = folder.join("sounds.ttau");
    let bank_argument = format!("piano=synth7,{}", text(&bank));
    let events_argument = format!("tune=synth7,piano,{}", text(&tune));
    let packed = run(&["sound", "pack", text(&output), "--bank", &bank_argument, "--events", &events_argument]);
    assert!(packed.status.success(), "{}", stderr(&packed));
    let file = std::fs::read(&output).unwrap();
    let mut arena = vec![0; ARENA];
    let mut found = Vec::new();
    check_sounds(&file, &mut arena, &mut |sound| {
        found.push((String::from_utf8_lossy(sound.label).into_owned(), sound.codec, sound.blocks, sound.local));
    })
    .unwrap();
    // The bank's image is cut into pieces of BANK_PIECE_BYTES; the last
    // event at 500 ms rings 100 ms more: 30 blocks of 20 ms.
    let pieces = u16::try_from(BANK_IMAGE_BYTES.div_ceil(neoteletext_audio::BANK_PIECE_BYTES)).unwrap();
    assert_eq!(
        found,
        [("piano".to_owned(), Codec::Bank, pieces, false), ("tune".to_owned(), Codec::synth7, 30, false)]
    );
    let checked = run(&["sound", "check", text(&output)]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let listing = String::from_utf8_lossy(&checked.stdout);
    assert!(listing.contains("tune: synth7, 30 blocks"), "{listing}");

    std::fs::write(
        &tune,
        r#"{"length": {"length_us": 20000}, "music": {"form": "events", "events": [
            {"event": "system_exclusive", "time_us": 0, "bytes": "8H8="}]}}"#,
    )
    .unwrap();
    let refused = run(&["sound", "pack", text(&output), "--bank", &bank_argument, "--events", &events_argument]);
    assert_eq!(refused.status.code(), Some(INPUT), "{}", stderr(&refused));
    assert!(stderr(&refused).contains("tune: music.events[0]: a system_exclusive event"), "{}", stderr(&refused));
}

// DEC-7649 item 2: `sound stream` writes a stream file whose OBJECT carries
// its length, and whose records the receiver reads as a live sound's.
#[test]
fn a_stream_file_reads_back_as_a_live_sound() {
    let (folder, [_, chime, _, _]) = inputs("sound-stream");
    let output = folder.join("episode.ttau");
    let streamed = run(&["sound", "stream", text(&output), "--label", "Episode 1", text(&chime)]);
    assert!(streamed.status.success(), "{}", stderr(&streamed));
    let file = std::fs::read(&output).unwrap();
    let stream = check_stream(&file).unwrap();
    assert_eq!(
        (stream.label, stream.blocks, stream.packet_bytes, stream.records()),
        (&b"Episode 1"[..], 60, PACKET, 3)
    );
    let first = records(&file).next().unwrap();
    let Ok(Record::Object(object)) = parse(first) else { panic!("an OBJECT first") };
    assert_eq!((object.samples, object.stream_blocks), (0, Some(60)));
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 1>::new(&mut arena);
    assert_eq!(receiver.push_file(&file, &mut Silent), End::Complete);
    let entry = receiver.store().entry(1).copied();
    assert!(entry.is_some_and(|entry: Entry| entry.live), "a live sound");
    assert_eq!(receiver.statistics().records_refused, 0);

    let checked = run(&["sound", "check", text(&output)]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let listing = String::from_utf8_lossy(&checked.stdout);
    assert!(
        listing.contains("a stream file: Episode 1: opus stream, 1.20 s, 60 blocks of 40 bytes in 3 records of 25"),
        "{listing}"
    );
}

// DEC-7649 items 1 and 2: what a browser would refuse, the commands refuse,
// with the input status and the reason; the T42 usage of `sound` is kept.
#[test]
fn the_commands_refuse_what_a_browser_would() {
    let (folder, [click, chime, bank, setup]) = inputs("sound-refused");
    let output = folder.join("sounds.ttau");
    let nothing = run(&["sound", "pack", text(&output)]);
    assert_eq!(nothing.status.code(), Some(USAGE));

    let click_argument = format!("click={}", text(&click));
    let again = format!("click={}", text(&chime));
    let twice = run(&["sound", "pack", text(&output), "--opus", &click_argument, "--opus", &again]);
    assert_eq!(twice.status.code(), Some(INPUT));
    assert!(stderr(&twice).contains("repeats an earlier sound's label"), "{}", stderr(&twice));

    let no_bank = format!("keys=synth7,piano,{}", text(&setup));
    let missing = run(&["sound", "pack", text(&output), "--local", &no_bank]);
    assert_eq!(missing.status.code(), Some(INPUT));
    assert!(stderr(&missing).contains("no bank is labelled \"piano\""), "{}", stderr(&missing));

    let unknown = format!("piano=synth9,{}", text(&bank));
    let family = run(&["sound", "pack", text(&output), "--bank", &unknown]);
    assert_eq!(family.status.code(), Some(USAGE));

    // A damaged file, and a stream file cut short.
    let damaged = folder.join("damaged.ttau");
    let packed = run(&["sound", "pack", text(&damaged), "--opus", &click_argument]);
    assert!(packed.status.success(), "{}", stderr(&packed));
    let mut bytes = std::fs::read(&damaged).unwrap();
    bytes[6] ^= 0xFF;
    std::fs::write(&damaged, &bytes).unwrap();
    let checked = run(&["sound", "check", text(&damaged)]);
    assert_eq!(checked.status.code(), Some(INPUT));
    assert!(stderr(&checked).contains("record 0 is damaged"), "{}", stderr(&checked));
    let stream = folder.join("stream.ttau");
    assert!(run(&["sound", "stream", text(&stream), "--label", "x", text(&chime)]).status.success());
    let bytes = std::fs::read(&stream).unwrap();
    let kept: usize = records(&bytes).take(2).map(<[u8]>::len).sum();
    std::fs::write(&stream, &bytes[..kept]).unwrap();
    let short = run(&["sound", "check", text(&stream)]);
    assert_eq!(short.status.code(), Some(INPUT));
    assert!(stderr(&short).contains("fewer blocks than the stream's length"), "{}", stderr(&short));
}

/// A setup block of control changes at tick 0 (MIDI-23: a delta of 0,
/// then a control change on channel 1).
fn effect_setup(controls: &[(u8, u8)]) -> Vec<u8> {
    /// A control change on MIDI channel 1.
    const CONTROL_CHANGE: u8 = 0xB0;
    controls.iter().flat_map(|&(controller, value)| [0, CONTROL_CHANGE, controller, value]).collect()
}

// DEC-7769 item 4 and TODO-7019 step 8: `sound pack --local` writes an
// effect of each family as a local sound that names no bank
// (`LABEL=EFFECT,FILE`), which the receiver reads as codec 22, 23, 24 or
// 25 (graphicequaliser.md GEQ-1, DEC-8301 item 2), local; `sound check` names each; an effect given a bank, a bank of an
// effect and an effect as an event sound are refused (effects.md section
// 4 items 1 and 2).
#[test]
fn an_effect_of_each_family_packs_as_a_local_sound_with_no_bank() {
    use neoteletext_audio::Codec;

    let folder = folder("sound-pack-effects");
    // The echo's time at 250 ms (27 and 59), input level 127 from channel
    // 0, take mask 1; the reverb's decay; the vocoder's 32 bands; the
    // equaliser's 1 kHz band 3 dB up.
    let setups = [
        ("echo", "tapeecho", effect_setup(&[(20, 127), (24, 1), (27, 1), (59, 122)])),
        ("hall", "hallreverb", effect_setup(&[(20, 127), (102, 80)])),
        ("voice", "bandvocoder", effect_setup(&[(20, 127), (24, 3), (104, 127)])),
        ("tone", "graphicequaliser", effect_setup(&[(20, 127), (24, 1), (107, 67)])),
    ];
    let mut arguments = vec!["sound".to_owned(), "pack".to_owned(), text(&folder.join("effects.ttau")).to_owned()];
    for (label, family, setup) in &setups {
        let file = folder.join(format!("{label}.mid"));
        std::fs::write(&file, setup).unwrap();
        arguments.push("--local".to_owned());
        arguments.push(format!("{label}={family},{}", text(&file)));
    }
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let packed = run(&arguments);
    assert!(packed.status.success(), "{}", stderr(&packed));

    let output = folder.join("effects.ttau");
    let file = std::fs::read(&output).unwrap();
    let mut arena = vec![0; ARENA];
    let mut receiver = Receiver::<8, 1>::new(&mut arena);
    assert_eq!(receiver.push_file(&file, &mut Silent), End::Complete);
    let codecs: Vec<(u8, Codec, bool, Vec<u8>)> = receiver
        .store()
        .entries()
        .map(|entry| (entry.sound.handle, entry.codec, entry.local, entry.banks().to_vec()))
        .collect();
    assert_eq!(
        codecs,
        [
            (1, Codec::tapeecho, true, vec![]),
            (2, Codec::hallreverb, true, vec![]),
            (3, Codec::bandvocoder, true, vec![]),
            (4, Codec::graphicequaliser, true, vec![])
        ]
    );

    let checked = run(&["sound", "check", text(&output)]);
    assert!(checked.status.success(), "{}", stderr(&checked));
    let listing = String::from_utf8_lossy(&checked.stdout);
    for line in [
        "echo: tapeecho, local",
        "hall: hallreverb, local",
        "voice: bandvocoder, local",
        "tone: graphicequaliser, local",
    ] {
        assert!(listing.contains(line), "{line}: {listing}");
    }

    let setup = folder.join("echo.mid");
    let refused = [
        (
            vec!["--bank".to_owned(), format!("tape=tapeecho,{}", text(&setup))],
            "tapeecho is an effect, which has no bank",
        ),
        (vec!["--local".to_owned(), format!("echo=tapeecho,kit,{}", text(&setup))], "kit,"),
        (
            vec!["--events".to_owned(), format!("echo=tapeecho,{}", text(&setup))],
            "an effect is a local sound only, never an event sound",
        ),
    ];
    let refused_output = folder.join("refused.ttau");
    for (given, why) in refused {
        let mut arguments = vec!["sound", "pack", text(&refused_output)];
        arguments.extend(given.iter().map(String::as_str));
        let output = run(&arguments);
        assert!(!output.status.success(), "{given:?}");
        assert!(stderr(&output).contains(why), "{given:?}: {}", stderr(&output));
    }
}
