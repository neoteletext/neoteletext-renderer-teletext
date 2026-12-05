//! synth303's patch and its receiver: the eight bytes of the panel read
//! and written back, every way bytes can be no patch, each controller
//! moving its own byte, the bank, program changes and the default patch
//! where a bank's bytes are none (DEC-7018, TODO-7019).

// Without the feature there is nothing here to test.
#![cfg(feature = "synth303")]
#![allow(
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test"
)]

#[path = "synth303_support.rs"]
mod support;

use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, MeterStage, Outcome, status};
use neoteletext_audio_instruments::synth303::midi::Midi;
use neoteletext_audio_instruments::synth303::patch::{
    CONTROLLERS, DEFAULT_BYTES, MOST_PATCHES, SLIDE_CONTROLLER, bank_patch, byte, controlled, place,
};
use neoteletext_audio_instruments::synth303::{PATCH_BYTES, Patch, PatchFault, Synth303, Waveform};
use support::{CONTROL, NOTE_ON, PLAIN};

/// The bytes of the knobs, in the patch's order: every byte but the
/// waveform's.
const KNOBS: [usize; 7] =
    [byte::TUNING, byte::CUTOFF, byte::RESONANCE, byte::ENV_MOD, byte::DECAY, byte::ACCENT, byte::VOLUME];

/// A channel message on channel 0.
fn message(kind: u8, data1: u8, data2: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(kind, 0, data1, data2))
}

/// A patch whose every byte differs from the default's and from every
/// other byte, so that a byte in the wrong place shows.
fn distinct() -> Patch {
    Patch {
        tuning: 3,
        cutoff: 17,
        resonance: 29,
        env_mod: 41,
        decay: 53,
        accent: 101,
        waveform: Waveform::Square,
        volume: 113,
    }
}

#[test]
fn the_patch_is_the_panels_eight_bytes_in_order() {
    assert_eq!(PATCH_BYTES, 8);
    assert_eq!(distinct().to_bytes(), [3, 17, 29, 41, 53, 101, 1, 113]);
    assert_eq!(
        [
            byte::TUNING,
            byte::CUTOFF,
            byte::RESONANCE,
            byte::ENV_MOD,
            byte::DECAY,
            byte::ACCENT,
            byte::WAVEFORM,
            byte::VOLUME
        ],
        [0, 1, 2, 3, 4, 5, 6, 7]
    );
    assert_eq!(Patch::DEFAULT.to_bytes(), DEFAULT_BYTES);
    assert_eq!(DEFAULT_BYTES, [64, 64, 64, 64, 64, 64, 0, 127]);
    assert_eq!(Patch::default(), Patch::DEFAULT);
}

#[test]
fn every_valid_patch_reads_back_as_its_own_bytes() {
    // Every value of each byte, the others at a distinct patch's, and a
    // walk over many patches at once.
    let base = distinct().to_bytes();
    for place in 0..PATCH_BYTES {
        let most = if place == byte::WAVEFORM { 1 } else { 127 };
        for value in 0..=most {
            let mut bytes = base;
            bytes[place] = value;
            let patch = Patch::from_bytes(&bytes).unwrap_or_else(|fault| panic!("{bytes:?}: {fault:?}"));
            assert_eq!(patch.to_bytes(), bytes);
            assert_eq!(Patch::from_bytes(&patch.to_bytes()), Ok(patch));
        }
    }
    let mut seed = 0x303u32;
    for _ in 0..10_000 {
        let mut bytes = [0u8; PATCH_BYTES];
        for (place, value) in bytes.iter_mut().enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *value = if place == byte::WAVEFORM { (seed >> 31) as u8 } else { (seed >> 25) as u8 };
        }
        assert_eq!(Patch::from_bytes(&bytes).map(|patch| patch.to_bytes()), Ok(bytes));
    }
}

#[test]
fn bytes_of_any_other_length_are_no_patch() {
    for length in [0, 1, 7, 9, 16, 300] {
        let bytes = vec![0u8; length];
        assert_eq!(Patch::from_bytes(&bytes), Err(PatchFault::Length(length)));
    }
}

#[test]
fn a_knob_above_127_is_no_patch_and_the_fault_names_its_byte_and_value() {
    for place in KNOBS {
        for value in [128u8, 200, 255] {
            let mut bytes = DEFAULT_BYTES;
            bytes[place] = value;
            assert_eq!(Patch::from_bytes(&bytes), Err(PatchFault::Knob { byte: place, value }), "{bytes:?}");
        }
    }
    // Two knobs out of range: the first is named.
    let mut bytes = DEFAULT_BYTES;
    bytes[byte::DECAY] = 130;
    bytes[byte::CUTOFF] = 140;
    assert_eq!(Patch::from_bytes(&bytes), Err(PatchFault::Knob { byte: byte::CUTOFF, value: 140 }));
}

#[test]
fn a_waveform_byte_other_than_0_or_1_is_no_patch() {
    for value in [2u8, 64, 127, 128, 255] {
        let mut bytes = DEFAULT_BYTES;
        bytes[byte::WAVEFORM] = value;
        assert_eq!(Patch::from_bytes(&bytes), Err(PatchFault::Waveform(value)));
    }
    // A waveform of 128 is the waveform's fault, not a knob's.
    let mut bytes = DEFAULT_BYTES;
    bytes[byte::WAVEFORM] = 128;
    assert_eq!(Patch::from_bytes(&bytes), Err(PatchFault::Waveform(128)));
}

#[test]
fn a_patch_made_with_knobs_above_127_writes_them_as_127() {
    let patch = Patch {
        tuning: 200,
        cutoff: 128,
        resonance: 255,
        env_mod: 130,
        decay: 140,
        accent: 150,
        volume: 160,
        ..distinct()
    };
    assert_eq!(patch.to_bytes(), [127, 127, 127, 127, 127, 127, 1, 127]);
    // The instrument plays it as those bytes read.
    let mut synth303 = Synth303::new();
    synth303.set_patch(&patch);
    assert_eq!(synth303.patch().to_bytes(), [127, 127, 127, 127, 127, 127, 1, 127]);
}

#[test]
fn each_panel_controller_moves_its_own_byte_and_no_other() {
    assert_eq!(CONTROLLERS, [18, 74, 71, 16, 75, 17, 19, 80]);
    for (place, &number) in CONTROLLERS.iter().enumerate() {
        assert_eq!(place_of(number), Some(place));
        let mut synth303 = Synth303::new();
        synth303.set_patch(&distinct());
        let value = if place == byte::WAVEFORM { 0 } else { 77 };
        synth303.event(CONTROL, number, value);
        let mut expected = distinct().to_bytes();
        expected[place] = value;
        assert_eq!(synth303.patch().to_bytes(), expected, "controller {number}");
        assert_eq!(synth303.ignored_events(), 0);
    }
}

/// Where a controller lies in the patch.
fn place_of(number: u8) -> Option<usize> {
    place(number)
}

#[test]
fn the_waveform_controller_is_a_switch_on_from_64() {
    let number = CONTROLLERS[byte::WAVEFORM];
    for (value, waveform) in
        [(0, Waveform::Sawtooth), (63, Waveform::Sawtooth), (64, Waveform::Square), (127, Waveform::Square)]
    {
        let mut synth303 = Synth303::new();
        synth303.event(CONTROL, number, value);
        assert_eq!(synth303.patch().waveform, waveform, "value {value}");
    }
    assert_eq!(controlled(byte::WAVEFORM, 64), 1);
    assert_eq!(controlled(byte::WAVEFORM, 63), 0);
    assert_eq!(controlled(byte::CUTOFF, 99), 99);
    // A value above 127 is held to 127 by the law, as a knob's.
    assert_eq!(controlled(byte::CUTOFF, 200), 127);
}

#[test]
fn controllers_that_move_no_control_are_counted_as_ignored() {
    for number in (0..=119u8).filter(|&number| place(number).is_none()) {
        if [7, 64, SLIDE_CONTROLLER].contains(&number) {
            continue;
        }
        let mut synth303 = Synth303::new();
        synth303.event(CONTROL, number, 100);
        assert_eq!(synth303.ignored_events(), 1, "controller {number}");
        assert_eq!(*synth303.patch(), Patch::DEFAULT, "controller {number}");
    }
}

#[test]
fn a_bank_gives_its_patch_at_each_program_back_to_back() {
    let patches: Vec<Patch> =
        (0..MOST_PATCHES).map(|index| Patch { cutoff: index as u8, accent: 127 - index as u8, ..distinct() }).collect();
    let image: Vec<u8> = patches.iter().flat_map(Patch::to_bytes).collect();
    let images = [image.as_slice()];
    let banks = Banks::new(&images);
    for (program, patch) in patches.iter().enumerate() {
        assert_eq!(bank_patch(&banks, program as u8), (*patch, Outcome::Applied));
    }
}

#[test]
fn a_program_the_bank_lacks_is_passed_over_and_one_whose_bytes_are_no_patch_gives_the_default() {
    let mut image = distinct().to_bytes().to_vec();
    let mut broken = distinct().to_bytes();
    broken[byte::WAVEFORM] = 9;
    image.extend(broken);
    // A short third patch: the bank holds no whole patch there.
    image.extend([1, 2, 3]);
    let images = [image.as_slice()];
    let banks = Banks::new(&images);
    assert_eq!(bank_patch(&banks, 0), (distinct(), Outcome::Applied));
    assert_eq!(bank_patch(&banks, 1), (Patch::DEFAULT, Outcome::PatchRefused));
    assert_eq!(bank_patch(&banks, 2), (Patch::DEFAULT, Outcome::PassedOver));
    assert_eq!(bank_patch(&Banks::none(), 0), (Patch::DEFAULT, Outcome::PassedOver));
}

#[test]
fn a_program_change_sets_the_panel_from_the_bank_and_a_faulty_patch_gives_the_default() {
    let mut image = distinct().to_bytes().to_vec();
    let mut broken = distinct().to_bytes();
    broken[byte::RESONANCE] = 128;
    image.extend(broken);
    let images = [image.as_slice()];
    let banks = Banks::new(&images);
    let mut midi = Midi::new(Synth303::new());
    // The receiver starts the instrument at program 0.
    assert_eq!(midi.start(&banks), Outcome::Applied);
    assert_eq!(*midi.synth303().patch(), distinct());
    assert_eq!(midi.midi(&message(status::PROGRAM_CHANGE, 1, 0), &banks), Outcome::PatchRefused);
    assert_eq!(*midi.synth303().patch(), Patch::DEFAULT);
    assert_eq!(midi.midi(&message(status::PROGRAM_CHANGE, 0, 0), &banks), Outcome::Applied);
    assert_eq!(*midi.synth303().patch(), distinct());
    // A program the bank lacks leaves the default and is passed over.
    assert_eq!(midi.midi(&message(status::PROGRAM_CHANGE, 40, 0), &banks), Outcome::PassedOver);
    assert_eq!(*midi.synth303().patch(), Patch::DEFAULT);
    // Every channel is the one panel.
    let on_nine = Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, 9, 0, 0));
    assert_eq!(midi.midi(&on_nine, &banks), Outcome::Applied);
    assert_eq!(*midi.synth303().patch(), distinct());
}

#[test]
fn starting_with_a_faulty_program_0_gives_the_default_and_says_so() {
    let mut broken = DEFAULT_BYTES;
    broken[byte::CUTOFF] = 255;
    let images = [broken.as_slice()];
    let mut midi = Midi::new(Synth303::new());
    assert_eq!(midi.start(&Banks::new(&images)), Outcome::PatchRefused);
    assert_eq!(*midi.synth303().patch(), Patch::DEFAULT);
    // No bank at all is no fault.
    let mut midi = Midi::new(Synth303::new());
    assert_eq!(midi.start(&Banks::none()), Outcome::Applied);
}

#[test]
fn the_receivers_controllers_move_the_panel_and_system_exclusive_is_passed_over() {
    let banks = Banks::none();
    let mut midi = Midi::new(Synth303::new());
    for (place, &number) in CONTROLLERS.iter().enumerate() {
        let value = if place == byte::WAVEFORM { 127 } else { 5 + place as u8 };
        assert_eq!(midi.midi(&message(status::CONTROL_CHANGE, number, value), &banks), Outcome::Applied);
    }
    assert_eq!(midi.synth303().patch().to_bytes(), [5, 6, 7, 8, 9, 10, 1, 12]);
    assert_eq!(midi.midi(&message(status::CONTROL_CHANGE, 3, 9), &banks), Outcome::PassedOver);
    assert_eq!(midi.midi(&Message::SystemExclusive(&[0x7d, 1, 2]), &banks), Outcome::PassedOver);
    assert_eq!(midi.midi(&message(status::CHANNEL_PRESSURE, 100, 0), &banks), Outcome::PassedOver);
}

#[test]
fn the_meter_follows_the_one_voice() {
    let banks = Banks::none();
    let mut midi = Midi::new(Synth303::new());
    assert_eq!(midi.meter(0).stage, MeterStage::Idle);
    assert_eq!(midi.meter(0).voices, 0);
    midi.midi(&message(NOTE_ON, 45, PLAIN), &banks);
    let mut out = vec![0i16; 480];
    midi.render(&mut out);
    let meter = midi.meter(0);
    assert_eq!(meter.voices, 1);
    assert_ne!(meter.stage, MeterStage::Idle);
    // Every part reads the one panel.
    assert_eq!(midi.meter(7), meter);
    midi.midi(&message(status::NOTE_OFF, 45, 0), &banks);
    midi.render(&mut out);
    assert_eq!(midi.meter(0).stage, MeterStage::Release);
    // The note ends 16 ms after the key; a tenth of a second later the
    // voice is idle.
    let mut long = vec![0i16; 4_800];
    midi.render(&mut long);
    assert_eq!(midi.meter(0), neoteletext_audio_instruments::midi::Meter::IDLE);
}
