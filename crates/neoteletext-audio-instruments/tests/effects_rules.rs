//! What a page's rules read of an effect (`neoteletext-common/docs/page-rules.md`
//! RULE-28 to RULE-30, appendix A.11 to A.13; `docs/audio/effects.md`;
//! rdm DEC-7769 item 4, TODO-7019 step 8): the effects' readable settings
//! through the watched state, from the setup block and the messages a
//! page's rules send.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

#![cfg(feature = "interface")]

use neoteletext_audio_instruments::effects::interface::{
    REVERB_DEFAULTS, VOCODER_DEFAULTS, bandvocoder_PARAMETERS, echo, hallreverb_PARAMETERS, tapeecho_PARAMETERS,
};
use neoteletext_audio_instruments::midi::{Banks, class, family, status};
use neoteletext_audio_instruments::watch::{Watched, fields};

/// A control change on MIDI channel 1.
const CONTROL_CHANGE: u8 = 0xB0;
/// The common fields, numbers 0 to 6, at the start: the return at the top,
/// no input, no take, the wet sound alone (effects.md section 3).
const COMMON_AT_START: [i32; 7] = [127, 0, 0, 0, 0, 0, 127];

/// Every field of `watched`, in number order.
fn every_field(watched: &Watched) -> Vec<i32> {
    let banks = Banks::none();
    (0..u16::try_from(watched.fields().len()).unwrap())
        .map(|number| watched.read(class::FIELD, 0, number, &banks))
        .collect()
}

/// A setup block of control changes at tick 0 (MIDI-23).
fn setup(controls: &[(u8, u8)]) -> Vec<u8> {
    controls.iter().flat_map(|&(controller, value)| [0, CONTROL_CHANGE, controller, value]).collect()
}

/// The table of each effect is the watched state's, and no variant but 0
/// has one (RULE-28: an effect has no variant).
#[test]
fn each_effect_code_names_its_table_and_no_other_variant() {
    assert_eq!(fields(family::tapeecho, 0), Some(&tapeecho_PARAMETERS[..]));
    assert_eq!(fields(family::hallreverb, 0), Some(&hallreverb_PARAMETERS[..]));
    assert_eq!(fields(family::bandvocoder, 0), Some(&bandvocoder_PARAMETERS[..]));
    for code in [family::tapeecho, family::hallreverb, family::bandvocoder] {
        assert_eq!(fields(code, 1), None, "{code}");
        assert!(Watched::new(code, 1, &Banks::none()).is_none(), "{code}");
    }
    assert_eq!(fields(25, 0), None);
}

/// Every field reads its value at the start before anything is given: the
/// designs' defaults (DEC-7770, DEC-7771, DEC-7772).
#[test]
fn every_field_reads_its_start_before_anything_is_given() {
    let banks = Banks::none();
    let echo_start: Vec<i32> = COMMON_AT_START
        .iter()
        .copied()
        .chain([i32::from(echo::TIME_MS), i32::from(echo::FEEDBACK)])
        .chain(echo::HEAD_LEVELS.map(i32::from))
        .chain(
            [
                echo::WOW_DEPTH,
                echo::WOW_RATE,
                echo::FLUTTER_DEPTH,
                echo::FLUTTER_RATE,
                echo::TONE,
                echo::LOW_CUT,
                echo::SATURATION,
                echo::HISS,
                echo::INERTIA,
            ]
            .map(i32::from),
        )
        .chain(echo::SPRING.map(i32::from))
        .chain([i32::from(echo::TAPE_LENGTH)])
        .collect();
    assert_eq!(every_field(&Watched::new(family::tapeecho, 0, &banks).unwrap()), echo_start);
    // The echo's design, section 6: 500 ms, 40 %, head 4 alone, 4.0 s of tape.
    assert_eq!(&echo_start[7..13], [500, 40, 0, 0, 0, 127]);
    assert_eq!(echo_start[25], 7);

    let reverb_start: Vec<i32> = COMMON_AT_START.iter().copied().chain(REVERB_DEFAULTS.map(i32::from)).collect();
    assert_eq!(every_field(&Watched::new(family::hallreverb, 0, &banks).unwrap()), reverb_start);
    assert_eq!(&reverb_start[7..], [59, 25, 106, 50, 80, 48, 64, 98, 29]);

    // The band count reads as the place of its count, BV-3's 74 being 20
    // bands, the fourth of `8`, `12`, `16`, `20`, `24` and `32`.
    let mut vocoder_start: Vec<i32> = COMMON_AT_START.iter().copied().chain(VOCODER_DEFAULTS.map(i32::from)).collect();
    vocoder_start[9] = 3;
    assert_eq!(every_field(&Watched::new(family::bandvocoder, 0, &banks).unwrap()), vocoder_start);
    assert_eq!(&vocoder_start[7..10], [0, 127, 3]);
}

/// The vocoder's band count reads as the place of the range controller
/// 104's value falls in (BV-3: 0 to 21, 22 to 42, 43 to 63, 64 to 84, 85
/// to 105 and 106 to 127), so a rule reads the count chosen whatever value
/// in its range chose it (appendix A.13).
#[test]
fn the_vocoders_band_count_reads_as_the_place_of_its_range() {
    let banks = Banks::none();
    let mut watched = Watched::new(family::bandvocoder, 0, &banks).unwrap();
    let band_count = 9;
    let mut read = Vec::new();
    for value in [0, 21, 22, 42, 43, 63, 64, 84, 85, 105, 106, 127] {
        watched.channel_message(status::CONTROL_CHANGE, 104, value, &banks);
        read.push(watched.read(class::FIELD, 0, band_count, &banks));
    }
    assert_eq!(read, [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]);
    assert_eq!(bandvocoder_PARAMETERS[usize::from(band_count)].name, "bands");
}

/// The own carrier's waveform reads as the place of the range controller
/// 112's value falls in (BV-3: 0 to 63 sawtooth, 64 to 127 pulse), so a
/// rule reads the waveform chosen whatever value chose it (appendix A.13;
/// TODO-8006).
#[test]
fn the_vocoders_waveform_reads_as_the_place_of_its_range() {
    let banks = Banks::none();
    let mut watched = Watched::new(family::bandvocoder, 0, &banks).unwrap();
    let waveform = 17;
    let mut read = Vec::new();
    for value in [0, 63, 64, 127, 1] {
        watched.channel_message(status::CONTROL_CHANGE, 112, value, &banks);
        read.push(watched.read(class::FIELD, 0, waveform, &banks));
    }
    assert_eq!(read, [0, 0, 1, 1, 0]);
    assert_eq!(bandvocoder_PARAMETERS[usize::from(waveform)].name, "waveform");
}

/// The setup block and a rule's control changes set the fields; the take
/// mask keeps its low four bits; reset all controllers and all sound off
/// change no setting (effects.md section 3; MIDI-9, RP-015); a value
/// above 127 is no message a rule sends and changes nothing; every part
/// reads the same.
#[test]
fn the_setup_and_a_rules_control_changes_set_the_fields() {
    let banks = Banks::none();
    let mut watched = Watched::new(family::hallreverb, 0, &banks).unwrap();
    watched.take_block(&setup(&[(7, 100), (21, 90), (24, 31), (25, 64), (102, 127), (104, 0)]), &banks);
    let read = |watched: &Watched, number: u16, part: u8| watched.read(class::FIELD, part, number, &banks);
    assert_eq!(read(&watched, 0, 0), 100);
    assert_eq!(read(&watched, 2, 0), 90);
    assert_eq!(read(&watched, 5, 0), 15, "the take mask's low four bits");
    assert_eq!(read(&watched, 6, 0), 64);
    assert_eq!(read(&watched, 7, 0), 127, "decay 127 is freeze");
    assert_eq!(read(&watched, 9, 0), 0, "the size is read as given, though fixed in effect");
    watched.channel_message(status::CONTROL_CHANGE, 103, 0, &banks);
    assert_eq!(read(&watched, 8, 15), 0, "a rule's change, read on part 16");
    let before = every_field(&watched);
    for controller in [120, 121, 123] {
        watched.channel_message(status::CONTROL_CHANGE, controller, 0, &banks);
    }
    watched.channel_message(status::CONTROL_CHANGE, 102, 128, &banks);
    assert_eq!(every_field(&watched), before);
    assert_eq!(watched.read(class::FIELD, 0, 16, &banks), 0, "past the table");
}

/// The echo's time is its 14-bit pair: the coarse controller sets the high
/// seven bits and clears the low, the fine the low seven (MIDI-75); its
/// tape length is the setup's alone, held to 16.5 s (the echo's design,
/// section 6, controller 119).
#[test]
fn the_echos_time_is_its_pair_and_its_tape_length_the_setups() {
    let banks = Banks::none();
    let mut watched = Watched::new(family::tapeecho, 0, &banks).unwrap();
    watched.take_block(&setup(&[(27, 7), (59, 104), (119, 99)]), &banks);
    let time = 7;
    let tape = 25;
    assert_eq!(watched.read(class::FIELD, 0, time, &banks), 7 * 128 + 104);
    assert_eq!(watched.read(class::FIELD, 0, tape, &banks), 32, "held to the longest tape");
    watched.channel_message(status::CONTROL_CHANGE, 27, 3, &banks);
    assert_eq!(watched.read(class::FIELD, 0, time, &banks), 3 * 128, "the coarse clears the fine");
    watched.channel_message(status::CONTROL_CHANGE, 59, 116, &banks);
    assert_eq!(watched.read(class::FIELD, 0, time, &banks), 500);
    watched.channel_message(status::CONTROL_CHANGE, 119, 0, &banks);
    assert_eq!(watched.read(class::FIELD, 0, tape, &banks), 32, "the tape is fixed after the setup");
}

/// The vocoder's own carrier is played by notes on its channel, which a
/// rule reads as any family's performance (RULE-28 classes 1 to 3).
#[test]
fn the_vocoders_carrier_notes_are_read_as_a_performance() {
    let banks = Banks::none();
    let mut watched = Watched::new(family::bandvocoder, 0, &banks).unwrap();
    watched.channel_message(status::NOTE_ON, 60, 100, &banks);
    watched.channel_message(status::NOTE_ON, 64, 90, &banks);
    assert_eq!(watched.read(class::NOTES, 0, 0, &banks), 2);
    assert_eq!(watched.read(class::NOTE, 0, 64, &banks), 1);
    assert_eq!(watched.read(class::VELOCITY, 0, 60, &banks), 100);
    assert_eq!(watched.read(class::FIELD, 0, 7, &banks), 0, "the modulator, still channel 0");
}
