//! The envelope position and the voice count an instrument's meter gives
//! (rdm REQ-6527): for every family, the stages a note passes through and
//! the level at rest.

// Without every family there is nothing here to test.
#![cfg(all(
    feature = "synth6581",
    feature = "synth7",
    feature = "synth106",
    feature = "synthd",
    feature = "synth53",
    feature = "synth8",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808"
))]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

#[path = "families_support.rs"]
mod support;

use neoteletext_audio_devices::midi::{Banks, Instrument, Meter, MeterStage, Outcome};
use neoteletext_audio_devices::{SAMPLE_RATE, synth8, synth6581};
use support::{Family, KINDS, Kind, Sent, field, instrument, note_kinds, note_off, note_on, set_field};

/// The samples rendered between two readings of the meter: a millisecond.
const STEP: usize = SAMPLE_RATE as usize / 1_000;
/// The longest a stage of the tests' envelopes is waited for: ten seconds.
const MOST_STEPS: usize = 10_000;

/// The messages that give `kind` an amplitude envelope with an attack, a
/// decay to a sustain level below the peak and a release, each long enough
/// to be met by a reading a millisecond: the family's own settings.
fn envelope(kind: Kind) -> Vec<Sent> {
    let set = |name: &str, value: i32| set_field(kind, 0, field(kind, name), value);
    let named: &[(&str, i32)] = match kind.family {
        // Operator 1's envelope generator: a first rate that rises, a
        // second and third that fall to a third level below the first, and
        // a fourth that falls to nothing.
        Family::synth7 => &[
            ("op1_eg_rate_1", 60),
            ("op1_eg_rate_2", 50),
            ("op1_eg_rate_3", 50),
            ("op1_eg_rate_4", 50),
            ("op1_eg_level_1", 99),
            ("op1_eg_level_2", 85),
            ("op1_eg_level_3", 70),
            ("op1_eg_level_4", 0),
        ],
        Family::synth106 => &[("attack", 40), ("decay", 40), ("sustain", 64), ("release", 40)],
        Family::synthd => &[
            ("loudness_attack_time", 1_000),
            ("loudness_decay_time", 600),
            ("loudness_sustain_level", 8_000),
            ("decay_switch", 127),
        ],
        Family::synth53 => &[("attack_vca", 40), ("decay_vca", 40), ("sustain_vca", 60), ("release_vca", 40)],
        Family::synth8 => &[("env2_attack", 40), ("env2_decay", 40), ("env2_sustain", 64), ("env2_release", 40)],
        Family::synth80 => &[
            ("channel_1_amplifier_attack", 40),
            ("channel_1_amplifier_decay", 40),
            ("channel_1_amplifier_sustain", 64),
            ("channel_1_amplifier_release", 40),
        ],
        _ => &[],
    };
    named.iter().flat_map(|&(name, value)| set(name, value)).collect()
}

/// Renders `instrument` a millisecond at a time until `until` says so of
/// its meter, or [`MOST_STEPS`] have passed, and answers the stages its
/// part 0 was read in, each once in the order met, with the meter of each
/// first reading.
fn stages(instrument: &mut dyn Instrument, until: impl Fn(Meter) -> bool) -> Vec<Meter> {
    let mut met: Vec<Meter> = Vec::new();
    let mut pcm = [0_i16; STEP];
    for _ in 0..MOST_STEPS {
        let meter = instrument.meter(0);
        if met.last().is_none_or(|last| last.stage != meter.stage) {
            met.push(meter);
        }
        if until(meter) {
            break;
        }
        instrument.render(&mut pcm);
    }
    met
}

/// The stage a held note comes to and stays in: sustain, but for
/// synth303, whose amplifier falls for as long as the key is held and has
/// no sustain level (module `synth303`, "Amplifier"; S303-24), so that its
/// held note stays in decay.
fn held(kind: Kind) -> MeterStage {
    if kind.family == Family::synth303 { MeterStage::Decay } else { MeterStage::Sustain }
}

fn kinds(met: &[Meter]) -> Vec<MeterStage> {
    met.iter().map(|meter| meter.stage).collect()
}

/// A new instrument of `kind`, started with no banks and given `kind`'s
/// envelope.
fn enveloped(kind: Kind, banks: &Banks<'_>) -> Box<dyn Instrument> {
    let mut instrument = instrument(kind);
    instrument.start(banks);
    for sent in envelope(kind) {
        assert_eq!(instrument.midi(&sent.message(), banks), Outcome::Applied, "{}: the family's own", kind.name);
    }
    instrument
}

// Verifies REQ-6527: for each family that plays notes, after a
// note on the stage passes attack, decay and sustain in order, and release
// after the note off; the level is 0 when idle, and the voices are counted.
#[test]
fn a_note_passes_attack_decay_sustain_and_release_in_every_family() {
    let banks = Banks::none();
    for kind in note_kinds() {
        let mut played = enveloped(kind, &banks);
        assert_eq!(played.meter(0), Meter::IDLE, "{}: at rest before any note", kind.name);
        assert_eq!(played.midi(&note_on(0, 60, 100).message(), &banks), Outcome::Applied);
        let held_stage = held(kind);
        let held = stages(played.as_mut(), |meter| meter.stage == held_stage);
        let sustain = if held_stage == MeterStage::Sustain {
            assert_eq!(
                kinds(&held),
                [MeterStage::Attack, MeterStage::Decay, MeterStage::Sustain],
                "{}: {held:?}",
                kind.name
            );
            let (decay, sustain) = (held[1].level, held[2].level);
            assert!(decay > sustain && sustain > 0, "{}: the decay falls from {decay} to {sustain}", kind.name);
            sustain
        } else {
            // A held synth303 note: attack, then a decay that falls while
            // the key is held and never reaches 0 in a second.
            assert_eq!(kinds(&held), [MeterStage::Attack, MeterStage::Decay], "{}: {held:?}", kind.name);
            let mut pcm = [0_i16; STEP];
            for _ in 0..1_000 {
                played.render(&mut pcm);
            }
            let later = played.meter(0);
            assert_eq!(later.stage, MeterStage::Decay, "{}: still held", kind.name);
            assert!(held[1].level > later.level && later.level > 0, "{}: {held:?} then {later:?}", kind.name);
            later.level
        };
        assert!(held.iter().all(|meter| meter.voices == 1), "{}: one voice sounds", kind.name);
        played.midi(&note_off(0, 60).message(), &banks);
        let let_go = stages(played.as_mut(), |meter| meter.stage == MeterStage::Idle);
        assert_eq!(kinds(&let_go), [MeterStage::Release, MeterStage::Idle], "{}: {let_go:?}", kind.name);
        assert!(let_go[0].level <= sustain, "{}: the release falls from the sustain", kind.name);
        let idle = let_go[1];
        assert_eq!((idle.level, idle.stage), (0, MeterStage::Idle), "{}: the level is 0 when idle", kind.name);
        // Every voice is at rest once the sound has died away.
        stages(played.as_mut(), |meter| meter.voices == 0);
        assert_eq!(played.meter(0), Meter::IDLE, "{}", kind.name);
    }
}

// Verifies REQ-6527: the newest voice that is not idle is the one
// read, and the count is of every voice not idle.
#[test]
fn the_newest_sounding_voice_is_read_and_every_voice_counted() {
    let banks = Banks::none();
    for kind in note_kinds() {
        // synthd and synth303 are one voice.
        let most = if matches!(kind.family, Family::synthd | Family::synth303) { 1 } else { 2 };
        let mut played = enveloped(kind, &banks);
        played.midi(&note_on(0, 60, 100).message(), &banks);
        let held_stage = held(kind);
        stages(played.as_mut(), |meter| meter.stage == held_stage);
        played.midi(&note_on(0, 67, 100).message(), &banks);
        let mut pcm = [0_i16; STEP];
        played.render(&mut pcm);
        let meter = played.meter(0);
        assert_eq!(meter.voices, most, "{}", kind.name);
        if most == 2 {
            assert_eq!(meter.stage, MeterStage::Attack, "{}: the newer note's envelope, not the held one's", kind.name);
        }
        // Released, every note dies away.
        played.midi(&note_off(0, 60).message(), &banks);
        played.midi(&note_off(0, 67).message(), &banks);
        stages(played.as_mut(), |meter| meter.voices == 0 && meter.stage == MeterStage::Idle);
        assert_eq!(played.meter(0), Meter::IDLE, "{}", kind.name);
    }
}

// Verifies REQ-6527: synth7's parts are metered apart, and
// synth8's part 0 is its upper patch and part 1 its lower.
#[test]
fn parts_are_metered_apart() {
    let banks = Banks::none();
    let mut synth7 = instrument(KINDS[2]);
    synth7.start(&banks);
    synth7.midi(&note_on(5, 60, 100).message(), &banks);
    assert_ne!(synth7.meter(5).stage, MeterStage::Idle);
    assert_eq!((synth7.meter(4).stage, synth7.meter(4).voices), (MeterStage::Idle, 1));
    // synth8 split at key 60: a key below plays the lower patch, part 1.
    let mut synth = synth8::synth8::new();
    synth.set_key_mode(synth8::KeyMode::Split);
    synth.set_split(60);
    let mut split = synth8::midi::Midi::new(synth);
    split.start(&banks);
    split.midi(&note_on(0, 40, 100).message(), &banks);
    let mut pcm = [0_i16; STEP];
    split.render(&mut pcm);
    assert_eq!(split.meter(0).stage, MeterStage::Idle, "the upper half is at rest");
    assert_ne!(split.meter(1).stage, MeterStage::Idle, "the lower half sounds");
    assert_eq!((split.meter(0).voices, split.meter(2)), (1, Meter { voices: 1, ..Meter::IDLE }));
    split.midi(&note_on(0, 72, 100).message(), &banks);
    split.render(&mut pcm);
    assert_ne!(split.meter(0).stage, MeterStage::Idle);
    assert_eq!(split.meter(0).voices, 2);
}

// Verifies REQ-6527: the synth6581 family takes the voice as the
// part, and reads its envelope generator's 8-bit counter as it stands.
#[test]
fn the_synth6581_familys_voices_are_its_parts() {
    let banks = Banks::none();
    let kind = KINDS[0];
    let mut chip = synth6581::midi::Midi::new(synth6581::Variant::synth6581, synth6581::ChipClock::Pal);
    chip.start(&banks);
    assert_eq!([chip.meter(0), chip.meter(1), chip.meter(2), chip.meter(3)], [Meter::IDLE; 4]);
    let write = |chip: &mut synth6581::midi::Midi, name: &str, value: i32| {
        for sent in set_field(kind, 0, field(kind, name), value) {
            assert_eq!(chip.midi(&sent.message(), &banks), Outcome::Applied);
        }
    };
    // Voice 2: attack 5, decay 5, sustain 8, release 5; then its gate with
    // the triangle (data sheet, registers 4 to 6).
    write(&mut chip, "voice2_attack_decay", 0x55);
    write(&mut chip, "voice2_sustain_release", 0x85);
    write(&mut chip, "voice2_control", 0x11);
    let mut pcm = [0_i16; STEP];
    let mut met: Vec<Meter> = Vec::new();
    for _ in 0..MOST_STEPS {
        let meter = chip.meter(1);
        if met.last().is_none_or(|last| last.stage != meter.stage) {
            met.push(meter);
        }
        if meter.stage == MeterStage::Sustain {
            break;
        }
        chip.render(&mut pcm);
    }
    assert_eq!(kinds(&met), [MeterStage::Attack, MeterStage::Decay, MeterStage::Sustain], "{met:?}");
    // Sustain 8 of 15 is the counter at 8 x 17.
    assert_eq!((met[2].level, met[2].voices), (0x88, 1));
    assert_eq!((chip.meter(0).stage, chip.meter(2).stage), (MeterStage::Idle, MeterStage::Idle));
    write(&mut chip, "voice2_control", 0x10);
    let mut after: Vec<MeterStage> = Vec::new();
    for _ in 0..MOST_STEPS {
        let meter = chip.meter(1);
        if after.last() != Some(&meter.stage) {
            after.push(meter.stage);
        }
        if meter.stage == MeterStage::Idle {
            break;
        }
        chip.render(&mut pcm);
    }
    assert_eq!(after, [MeterStage::Release, MeterStage::Idle]);
    assert_eq!(chip.meter(1), Meter::IDLE);
}

// Verifies that a note sounds in the first samples rendered after it, and
// that rendering in other lengths gives the same samples, in every family
// that plays notes.
#[test]
fn a_note_sounds_at_once_and_renders_alike_in_pieces() {
    /// A short piece of samples.
    const PIECE: usize = 128;
    let banks = Banks::none();
    for kind in note_kinds() {
        let mut played = instrument(kind);
        played.start(&banks);
        let mut piece = [0_i16; PIECE];
        played.render(&mut piece);
        assert!(piece.iter().all(|&sample| sample == 0), "{}: silent before any note", kind.name);
        assert_eq!(played.midi(&note_on(0, 60, 100).message(), &banks), Outcome::Applied, "{}", kind.name);
        // The attack of the family's default patch is heard in the piece
        // after the message: no buffer is held ahead.
        played.render(&mut piece);
        assert!(piece.iter().any(|&sample| sample != 0), "{}: the note sounds in the first piece after it", kind.name);
        assert_eq!(played.meter(0).voices, 1);
        let mut whole = instrument(kind);
        let mut cut = instrument(kind);
        for instrument in [&mut whole, &mut cut] {
            instrument.start(&banks);
            instrument.midi(&note_on(0, 64, 90).message(), &banks);
        }
        let (mut one, mut pieces) = ([0_i16; 4 * PIECE], [0_i16; 4 * PIECE]);
        whole.render(&mut one);
        for piece in pieces.chunks_mut(PIECE) {
            cut.render(piece);
        }
        assert_eq!(one, pieces, "{}", kind.name);
    }
}
