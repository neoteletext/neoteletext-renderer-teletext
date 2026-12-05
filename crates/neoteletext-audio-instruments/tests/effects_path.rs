//! The effect path in the instruments crate (rdm DEC-7769,
//! `neoteletext-common/docs/audio/effects.md`; TODO-7797 items 3 to 9): the
//! common controllers and their laws, the fade of an all sound off, the
//! render from taps through the test-only pass-through kernel, the masks the
//! sound helper's link carries, storage, the idle test, and an effect held
//! as a page's local sound.

// Without the effect path there is nothing here to test.
#![cfg(feature = "effects")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use neoteletext_audio_instruments::effects::common::{FADE_SAMPLES, Taken};
use neoteletext_audio_instruments::effects::family::FAMILIES;
use neoteletext_audio_instruments::effects::passthrough::DELAY_BLOCKS;
use neoteletext_audio_instruments::effects::{
    AnyEffect, CHANNEL_MASK, CHANNELS, Common, Effect, Family, Inputs, Kernel, MOST_EFFECT_BYTES, PULLED_BLOCK_SAMPLES,
    Storage,
};
use neoteletext_audio_instruments::local::Local;
use neoteletext_audio_instruments::midi::common::{VOLUME_ONE_Q28, VOLUME_SLEW_Q28, volume_gain_q28};
use neoteletext_audio_instruments::midi::{Banks, ChannelMessage, Instrument, Message, Meter, Outcome, status};

/// One in Q28.
const ONE: i32 = VOLUME_ONE_Q28;
/// A signal whose product with a Q28 gain is that gain exactly: one in Q28,
/// within the analogue blocks' limit.
const PROBE: i32 = 1 << 28;
/// A controller's top value.
const TOP: u8 = 127;
/// A pulled block, as a length.
const BLOCK: usize = PULLED_BLOCK_SAMPLES;
/// The input level from channel 0 (effects.md section 3).
const LEVEL_0: u8 = 20;
/// The take mask.
const TAKE: u8 = 24;
/// The mix.
const MIX: u8 = 25;
/// The return level.
const RETURN: u8 = 7;
/// All sound off.
const ALL_SOUND_OFF: u8 = 120;
/// Reset all controllers.
const RESET: u8 = 121;
/// Local control, never carried.
const LOCAL_CONTROL: u8 = 122;
/// All notes off.
const ALL_NOTES_OFF: u8 = 123;

/// The mix's dry and wet gains for `value`, Q28, as effects.md section 3
/// words the law: `min(1, 2 (1 − m))` and `min(1, 2 m)`, `m = v ÷ 127`,
/// cut to a whole Q28 unit.
fn mix_law(value: u8) -> (i32, i32) {
    let one = i64::from(ONE);
    let top = i64::from(TOP);
    let share = |part: i64| (2 * part * one / top).min(one) as i32;
    (share(top - i64::from(value)), share(i64::from(value)))
}

/// A control change on MIDI channel 0.
fn control(controller: u8, value: u8) -> Message<'static> {
    Message::Channel(ChannelMessage::new(status::CONTROL_CHANGE, 0, controller, value))
}

/// A setup block (MIDI-23): each control change at tick 0.
fn setup(controls: &[(u8, u8)]) -> Vec<u8> {
    controls.iter().flat_map(|&(controller, value)| [0x00, status::CONTROL_CHANGE, controller, value]).collect()
}

/// A pass-through effect of `blocks` blocks of delay, over storage it owns.
fn pass_through(blocks: u8) -> AnyEffect<Vec<i16>, Vec<i32>> {
    let setup = setup(&[(DELAY_BLOCKS, blocks)]);
    let storage = Family::PassThrough.storage(&setup);
    AnyEffect::new(Family::PassThrough, &setup, vec![0; storage.cells], vec![0; storage.words]).unwrap()
}

/// `effect` given the control changes `controls`, each applied.
fn set(effect: &mut AnyEffect<Vec<i16>, Vec<i32>>, controls: &[(u8, u8)]) {
    for &(controller, value) in controls {
        assert_eq!(effect.midi(&control(controller, value)), Outcome::Applied, "{controller} = {value}");
    }
}

/// A seeded signal of 16-bit samples, never at the extremes, so that no
/// sum or rounding is held at a bound.
fn signal(length: usize, seed: u64) -> Vec<i16> {
    let mut state = seed | 1;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 48) as i16) / 2
        })
        .collect()
}

/// The taps of channel 0 alone.
fn on_channel_0(tap: &[i16]) -> [&[i16]; CHANNELS] {
    [tap, &[], &[], &[]]
}

/// What a test kernel was asked, so a test sees which messages reach it.
#[derive(Clone, Debug, Default)]
struct Spy {
    controls: Vec<(u8, u8)>,
    notes: Vec<ChannelMessage>,
    resets: usize,
    notes_off: usize,
    clears: usize,
    reads: u8,
}

impl Kernel for Spy {
    type Cells = [i16; 0];
    type Words = [i32; 0];
    type Setup = ();

    fn setup(_setup: &mut (), _controller: u8, _value: u8) {}

    fn storage(_setup: &()) -> Storage {
        Storage::NONE
    }

    fn new(_setup: &(), _cells: [i16; 0], _words: [i32; 0]) -> Option<Self> {
        Some(Self { reads: CHANNEL_MASK, ..Self::default() })
    }

    fn control(&mut self, controller: u8, value: u8) -> Outcome {
        self.controls.push((controller, value));
        Outcome::Applied
    }

    fn note(&mut self, message: ChannelMessage) -> Outcome {
        self.notes.push(message);
        Outcome::Applied
    }

    fn process(&mut self, inputs: &Inputs<'_>, out: &mut [i32]) {
        for (sample, place) in out.iter_mut().enumerate() {
            *place = inputs.sum(sample);
        }
    }

    fn reads(&self) -> u8 {
        self.reads
    }

    fn is_idle(&self) -> bool {
        true
    }

    fn tail(&self) -> Option<u32> {
        Some(0)
    }

    fn clear(&mut self) {
        self.clears += 1;
    }

    fn reset_controllers(&mut self) {
        self.resets += 1;
    }

    fn notes_off(&mut self) {
        self.notes_off += 1;
    }
}

/// An effect of the spy kernel.
fn spied() -> Effect<Spy> {
    Effect::new(Spy::new(&(), [], []).unwrap())
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 3): at start
// every input level is 0, the take mask 0 (a send), the mix 127 (dry gain 0,
// wet gain one) and the return level 127 (gain one), each gain standing
// where its setting is.
#[test]
fn the_common_settings_at_start() {
    let common = Common::new();
    assert_eq!((0..CHANNELS).map(|channel| common.level(channel)).collect::<Vec<_>>(), [0; CHANNELS]);
    assert_eq!((common.take(), common.mix(), common.return_level()), (0, TOP, TOP));
    assert_eq!(common.hearing(), 0);
    assert!(common.settled());
    // The gains, read through the products: a probe of one in Q28 comes
    // out as the gains' product.
    let mut dry = Common::new();
    assert_eq!(dry.output(PROBE, 0), 0, "the dry gain at mix 127");
    let mut wet = Common::new();
    assert_eq!(wet.output(0, PROBE), ONE, "the wet gain at mix 127 and the return level at 127");
    let mut level = Common::new();
    assert_eq!((0..CHANNELS).map(|channel| level.input(channel, PROBE)).collect::<Vec<_>>(), [0; CHANNELS]);
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 3; MIDI-82): the
// input levels 20 to 23 and the return level 7 follow the square law, and
// set before the first sample is rendered (the setup block) they stand at
// once.
#[test]
fn levels_follow_the_square_law_and_stand_at_once_before_the_first_sample() {
    for value in [0, 1, 32, 64, 100, TOP] {
        for channel in 0..CHANNELS {
            let mut common = Common::new();
            assert_eq!(common.control(LEVEL_0 + channel as u8, value), Taken::Applied);
            assert_eq!(common.level(channel), value);
            assert_eq!(common.input(channel, PROBE), volume_gain_q28(value), "channel {channel} at {value}");
            // The other channels are untouched.
            for other in (0..CHANNELS).filter(|&other| other != channel) {
                assert_eq!(common.input(other, PROBE), 0);
            }
        }
        let mut common = Common::new();
        assert_eq!(common.control(RETURN, value), Taken::Applied);
        assert_eq!(common.return_level(), value);
        assert_eq!(common.output(0, PROBE), volume_gain_q28(value), "return level {value}");
    }
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 3; MIDI-82,
// MIDI-83): once a sample has been rendered, a level slews toward its new
// gain by at most VOLUME_SLEW_Q28 a sample and arrives exactly.
#[test]
fn levels_slew_once_a_sample_has_been_rendered() {
    for (from, to) in [(0, TOP), (TOP, 0), (TOP, 64), (10, 90)] {
        let mut common = Common::new();
        common.control(LEVEL_0 + 2, from);
        common.control(RETURN, from);
        let _ = common.input(2, PROBE);
        let _ = common.output(0, PROBE);
        common.control(LEVEL_0 + 2, to);
        common.control(RETURN, to);
        assert!(!common.settled());
        let wanted = volume_gain_q28(to);
        let mut last = volume_gain_q28(from);
        let mut samples = 0;
        while last != wanted {
            let gain = common.input(2, PROBE);
            assert!((gain - last).abs() <= VOLUME_SLEW_Q28, "{from} to {to}: {last} then {gain}");
            last = gain;
            samples += 1;
            assert!(samples <= 256, "{from} to {to}: more than 256 samples");
        }
        // The return level slews in the same steps, read through output.
        let mut last_return = volume_gain_q28(from);
        for _ in 0..256 {
            let gain = common.output(0, PROBE);
            assert!((gain - last_return).abs() <= VOLUME_SLEW_Q28);
            last_return = gain;
        }
        assert_eq!(last_return, wanted);
        assert!(common.settled());
    }
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 3): controller 24
// keeps its value's low four bits, one for each channel: 31 is mask 15.
#[test]
fn the_take_mask_keeps_the_low_four_bits() {
    for (value, mask) in [(0, 0), (1, 1), (5, 5), (15, 15), (16, 0), (31, 15), (TOP, 15), (0b10_0110, 0b0110)] {
        let mut common = Common::new();
        assert_eq!(common.control(TAKE, value), Taken::Applied);
        assert_eq!(common.take(), mask, "{value}");
    }
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 3): controller 25's
// law, dry `min(1, 2 (1 − m))` and wet `min(1, 2 m)` with `m = v ÷ 127`, at
// 0, 63, 64, 65 and 127; at 64 the dry gain is 126/127, not exactly one, as
// the law gives.
#[test]
fn the_mix_law_at_its_points() {
    let expected = [
        (0, (ONE, 0)),
        (63, (ONE, (2 * 63 * i64::from(ONE) / 127) as i32)),
        (64, ((2 * 63 * i64::from(ONE) / 127) as i32, ONE)),
        (65, ((2 * 62 * i64::from(ONE) / 127) as i32, ONE)),
        (TOP, (0, ONE)),
    ];
    for (value, (dry, wet)) in expected {
        assert_eq!(mix_law(value), (dry, wet), "the law as written, at {value}");
        let mut common = Common::new();
        assert_eq!(common.control(MIX, value), Taken::Applied);
        assert_eq!(common.mix(), value);
        let mut probe = common;
        assert_eq!(probe.output(PROBE, 0), dry, "dry at {value}");
        assert_eq!(common.output(0, PROBE), wet, "wet at {value}");
    }
    // At 64 the dry gain is 126/127 of one.
    assert_eq!(mix_law(64).0, (126 * i64::from(ONE) / 127) as i32);
    assert!(mix_law(64).0 < ONE);
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 3; MIDI-8,
// MIDI-9): a value above 127 and controller 122 (local control, never
// carried) are passed over and change nothing; 121 changes no common
// setting.
#[test]
fn values_above_127_local_control_and_reset_change_no_setting() {
    let mut common = Common::new();
    for (controller, value) in [(LEVEL_0, 90), (LEVEL_0 + 3, 20), (TAKE, 6), (MIX, 40), (RETURN, 70)] {
        common.control(controller, value);
    }
    let before = common;
    for controller in [RETURN, LEVEL_0, LEVEL_0 + 3, TAKE, MIX, ALL_SOUND_OFF, 102] {
        assert_eq!(common.control(controller, 128), Taken::PassedOver, "{controller} at 128");
        assert_eq!(common.control(controller, 255), Taken::PassedOver, "{controller} at 255");
    }
    for value in [0, 64, TOP] {
        assert_eq!(common.control(LOCAL_CONTROL, value), Taken::PassedOver);
    }
    assert_eq!(common, before);
    assert_eq!(common.control(RESET, 0), Taken::ResetAllControllers);
    assert_eq!(common, before, "reset all controllers resets no setting of an effect (MIDI-9, RP-015)");
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 3): through an
// effect, 121 reaches the kernel's reset, 123 and the mode messages 124 to
// 127 its notes_off, every controller the path does not keep its control,
// and notes and bend its note; program changes and data above 127 are
// passed over and reach nothing.
#[test]
fn which_messages_reach_the_kernel() {
    let mut effect = spied();
    assert_eq!(effect.midi(&control(RESET, 0)), Outcome::Applied);
    for controller in [ALL_NOTES_OFF, 124, 125, 126, 127] {
        assert_eq!(effect.midi(&control(controller, 0)), Outcome::Applied);
    }
    let theirs: Vec<u8> = (0..=TOP).filter(|controller| !matches!(controller, 7 | 20..=25 | 120..=127)).collect();
    for &controller in &theirs {
        assert_eq!(effect.midi(&control(controller, 9)), Outcome::Applied);
    }
    let on = ChannelMessage::new(status::NOTE_ON, 3, 60, 100);
    let bend = ChannelMessage::new(status::PITCH_BEND, 0, 0, 64);
    let off = ChannelMessage::new(status::NOTE_OFF, 0, 60, 0);
    for message in [on, bend, off] {
        assert_eq!(effect.midi(&Message::Channel(message)), Outcome::Applied);
    }
    assert_eq!(
        effect.midi(&Message::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, 0, 3, 0))),
        Outcome::PassedOver
    );
    assert_eq!(effect.midi(&Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, 128, 1))), Outcome::PassedOver);
    assert_eq!(effect.midi(&Message::SystemExclusive(&[0x7D, 0x01])), Outcome::PassedOver);
    // The path's own controllers reach no kernel.
    for controller in [RETURN, 20, 21, 22, 23, TAKE, MIX] {
        effect.midi(&control(controller, 1));
    }
    let kernel = effect.kernel();
    assert_eq!((kernel.resets, kernel.notes_off), (1, 5));
    assert_eq!(kernel.controls, theirs.iter().map(|&controller| (controller, 9)).collect::<Vec<_>>());
    assert_eq!(kernel.notes, [on, bend, off]);
    // All sound off is the path's: the kernel's memory is cleared at the
    // foot of the fade, not when the message comes.
    effect.midi(&control(ALL_SOUND_OFF, 0));
    assert_eq!(effect.kernel().clears, 0);
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 4): after an all
// sound off the output falls to zero within FADE_SAMPLES (240) samples,
// no step larger than one step of the fade; the kernel's memory is emptied
// at the foot; and the output rises back over 240 samples.
#[test]
fn all_sound_off_fades_out_empties_and_fades_back_in() {
    assert_eq!(FADE_SAMPLES, 240);
    // A steady input through no delay, heard and returned at one.
    let level = 16_000_i16;
    let mut effect = pass_through(0);
    set(&mut effect, &[(LEVEL_0, TOP)]);
    let steady = vec![level; BLOCK];
    let mut out = vec![0_i16; BLOCK];
    effect.render(&on_channel_0(&steady), &mut out);
    assert!(out.iter().all(|&sample| sample == level));
    set(&mut effect, &[(ALL_SOUND_OFF, 0)]);
    let mut heard = Vec::new();
    for _ in 0..6 {
        effect.render(&on_channel_0(&steady), &mut out);
        heard.extend_from_slice(&out);
    }
    // One fade step, in samples of this level, and a unit of rounding.
    let step = i32::from(level) / FADE_SAMPLES as i32 + 2;
    let foot = heard.iter().position(|&sample| sample == 0).unwrap();
    assert!(foot < FADE_SAMPLES as usize, "zero after {foot} samples");
    let mut last = i32::from(level);
    for &sample in &heard[..=foot] {
        assert!(last - i32::from(sample) <= step && i32::from(sample) <= last, "{last} to {sample}");
        last = i32::from(sample);
    }
    // It stays at zero to the end of the block in which it reached the foot,
    // and then rises back, step by step, to the level within 240 samples.
    let rising = heard.iter().skip(foot).position(|&sample| sample != 0).unwrap() + foot;
    assert_eq!(rising % BLOCK, 0, "the fade turns back at a block's start, where the memory was emptied");
    let full = heard.iter().skip(rising).position(|&sample| sample == level).unwrap();
    assert!((FADE_SAMPLES as usize - 2..=FADE_SAMPLES as usize).contains(&full), "back in {full} samples");
    let mut last = 0;
    for &sample in &heard[rising..rising + full] {
        assert!(i32::from(sample) - last <= step && i32::from(sample) >= last);
        last = i32::from(sample);
    }
    assert!(heard[rising + full..].iter().all(|&sample| sample == level));
}

// Verifies DEC-7769, effects.md section 3 (TODO-7797 item 4): the memory is
// emptied at the fade's foot: a pass-through of four blocks of delay holding
// a sound when all sound off comes gives nothing of it afterwards, though
// without the clear its line would still hold 512 samples of it.
#[test]
fn all_sound_off_empties_the_kernels_memory() {
    let mut effect = pass_through(4);
    set(&mut effect, &[(LEVEL_0, TOP)]);
    let tone = signal(1_000, 7);
    let mut out = vec![0_i16; tone.len()];
    effect.render(&on_channel_0(&tone), &mut out);
    assert_eq!(&out[4 * BLOCK..], &tone[..1_000 - 4 * BLOCK], "the delay holds the tone");
    set(&mut effect, &[(ALL_SOUND_OFF, 0)]);
    let mut after = vec![0_i16; 4_000];
    effect.render(&on_channel_0(&[]), &mut after);
    let foot = 2 * BLOCK;
    assert!(after[..foot].iter().any(|&sample| sample != 0), "the fade is heard");
    assert!(after[foot..].iter().all(|&sample| sample == 0), "nothing of the line after its foot");
    assert!(effect.is_idle());
    // The same effect without the all sound off goes on giving the line.
    let mut kept = pass_through(4);
    set(&mut kept, &[(LEVEL_0, TOP)]);
    kept.render(&on_channel_0(&tone), &mut out);
    kept.render(&on_channel_0(&[]), &mut after);
    assert_eq!(&after[..4 * BLOCK], &tone[1_000 - 4 * BLOCK..]);
}

// Verifies DEC-7769, effects.md section 2 (TODO-7797 item 5): with input
// level 127 on channel 0, take mask 1 and mix 127, the pass-through's output
// is channel 0's tap samples exactly, delayed by its DELAY_BLOCKS × 128
// samples; a channel at level 0 is not heard.
#[test]
fn the_pass_through_gives_its_input_exactly_after_its_delay() {
    for blocks in [0_u8, 1, 3, 7] {
        let delay = usize::from(blocks) * BLOCK;
        let mut effect = pass_through(blocks);
        set(&mut effect, &[(LEVEL_0, TOP), (TAKE, 1), (MIX, TOP)]);
        let input = signal(5_000, u64::from(blocks) + 11);
        let other = signal(5_000, 99);
        let mut out = vec![0_i16; input.len()];
        // Channels 1 and 3 sound at level 0: not heard.
        effect.render(&[&input, &other, &[], &other], &mut out);
        assert!(out[..delay].iter().all(|&sample| sample == 0), "{blocks} blocks: silence before the delay");
        assert_eq!(&out[delay..], &input[..input.len() - delay], "{blocks} blocks");
    }
}

// Verifies DEC-7769, effects.md section 2 item 2 (TODO-7797 item 5): taps
// are aligned at their end with the samples rendered, so a tap shorter than
// the render is silence at its start, and one longer is read at its end.
#[test]
fn taps_are_aligned_at_their_end() {
    let input = signal(300, 5);
    // Shorter: 300 samples of tap for 500 rendered.
    let mut effect = pass_through(0);
    set(&mut effect, &[(LEVEL_0, TOP)]);
    let mut out = vec![0_i16; 500];
    effect.render(&on_channel_0(&input), &mut out);
    assert!(out[..200].iter().all(|&sample| sample == 0));
    assert_eq!(&out[200..], &input[..]);
    // Longer: 300 samples of tap for 100 rendered gives the last 100.
    let mut effect = pass_through(0);
    set(&mut effect, &[(LEVEL_0, TOP)]);
    let mut out = vec![0_i16; 100];
    effect.render(&on_channel_0(&input), &mut out);
    assert_eq!(&out[..], &input[200..]);
}

// Verifies DEC-7769, effects.md section 2 item 3 (TODO-7797 item 5): at mix
// 0 the output is the dry path, the taken channels' inputs, exactly and
// undelayed; a channel heard but not taken adds nothing to it.
#[test]
fn at_mix_0_the_output_is_the_taken_input() {
    let taken = signal(2_000, 21);
    let heard = signal(2_000, 22);
    let mut effect = pass_through(2);
    set(&mut effect, &[(LEVEL_0, TOP), (LEVEL_0 + 1, TOP), (TAKE, 1), (MIX, 0)]);
    let mut out = vec![0_i16; taken.len()];
    effect.render(&[&taken, &heard, &[], &[]], &mut out);
    assert_eq!(out, taken);
}

// Verifies DEC-7769, effects.md section 9 (TODO-7797 item 5): renders of 1,
// 127, 128, 129 and 1,000 samples give the same samples as one render of the
// whole length, each given its own part of the taps: the cut into pulled
// blocks is invisible, slews and fades included.
#[test]
fn the_cut_into_renders_is_invisible() {
    let input = signal(20_000, 31);
    let make = || {
        let mut effect = pass_through(3);
        set(&mut effect, &[(LEVEL_0, 100), (TAKE, 1), (MIX, 64)]);
        effect
    };
    // Settings that move part of the way, so slews and a fade are cut too.
    let changes = [(2_000, (MIX, 20)), (5_000, (RETURN, 50)), (9_000, (ALL_SOUND_OFF, 0)), (14_000, (LEVEL_0, 0))];
    let render = |cuts: &[usize]| {
        let mut effect = make();
        let mut out = Vec::new();
        let mut start = 0;
        let mut next_change = 0;
        let mut cut = 0;
        while start < input.len() {
            let length = cuts[cut % cuts.len()].min(input.len() - start);
            cut += 1;
            while next_change < changes.len() && changes[next_change].0 <= start {
                let (controller, value) = changes[next_change].1;
                effect.midi(&control(controller, value));
                next_change += 1;
            }
            let mut block = vec![0_i16; length];
            effect.render(&on_channel_0(&input[start..start + length]), &mut block);
            out.extend_from_slice(&block);
            start += length;
        }
        out
    };
    // The changes fall on multiples of 1,000, where every cutting below
    // also has a render's start.
    let whole = render(&[1_000]);
    assert!(whole.iter().any(|&sample| sample != 0));
    for cuts in [&[1][..], &[127], &[128], &[129], &[1, 127, 128, 129, 615]] {
        // Each cutting is aligned to the changes by a render of the rest
        // of each thousand.
        let mut aligned = Vec::new();
        let mut total = 0;
        while total < input.len() {
            let mut thousand = 0;
            let mut index = 0;
            while thousand < 1_000 {
                let length = cuts[index % cuts.len()].min(1_000 - thousand);
                aligned.push(length);
                thousand += length;
                index += 1;
            }
            total += 1_000;
        }
        let got = render(&aligned);
        let first = got.iter().zip(&whole).position(|(a, b)| a != b);
        let last = got.iter().zip(&whole).rposition(|(a, b)| a != b);
        assert!(first.is_none(), "{cuts:?}: differ from {first:?} to {last:?}");
    }
}

// Verifies DEC-7769, effects.md section 7 item 2 (TODO-7797 item 6):
// `reads` names the channels whose input level is set or whose gain is
// still slewing down to nothing, and only those the kernel reads; `take` is
// controller 24's low four bits.
#[test]
fn reads_and_take() {
    let mut effect = spied();
    assert_eq!((effect.reads(), effect.take()), (0, 0));
    for (controller, value) in [(LEVEL_0, 64), (LEVEL_0 + 2, 10)] {
        effect.midi(&control(controller, value));
    }
    assert_eq!(effect.reads(), 0b0101);
    // Once sounding, a level set to 0 is still read until its gain is 0.
    let tap = vec![1_000_i16; BLOCK];
    let mut out = vec![0_i16; 1];
    effect.render(&[&tap, &[], &tap, &[]], &mut out);
    effect.midi(&control(LEVEL_0, 0));
    assert_eq!(effect.common().level(0), 0);
    assert_eq!(effect.reads(), 0b0101, "channel 0's gain is still slewing down");
    let mut out = vec![0_i16; 256];
    effect.render(&[&tap, &[], &tap, &[]], &mut out);
    assert_eq!(effect.reads(), 0b0100, "and once it is nothing, no longer read");
    // The kernel's own reads narrow it.
    let mut narrow = Effect::new(Spy { reads: 0b0010, ..Spy::new(&(), [], []).unwrap() });
    for channel in 0..CHANNELS as u8 {
        narrow.midi(&control(LEVEL_0 + channel, TOP));
    }
    assert_eq!(narrow.reads(), 0b0010);
    for (value, mask) in [(31, 15), (6, 6), (16, 0)] {
        effect.midi(&control(TAKE, value));
        assert_eq!(effect.take(), mask);
    }
}

// Verifies DEC-7769, effects.md section 10 (TODO-7797 item 7): the
// pass-through's storage is no cells and a word a sample of its delay: 0,
// 128 and 16,256 words for 0, 1 and 127 blocks; a delay set after the setup
// changes nothing.
#[test]
fn the_pass_throughs_storage() {
    for (blocks, words) in [(0, 0), (1, 128), (127, 16_256)] {
        assert_eq!(Family::PassThrough.storage(&setup(&[(DELAY_BLOCKS, blocks)])), Storage { cells: 0, words });
    }
    // An empty or unreadable setup leaves the default, no delay.
    assert_eq!(Family::PassThrough.storage(&[]), Storage::NONE);
    assert_eq!(Family::PassThrough.storage(&[0xFF, 0xFF]), Storage::NONE);
    // A later delay is passed over.
    let mut effect = pass_through(1);
    assert_eq!(effect.midi(&control(DELAY_BLOCKS, 2)), Outcome::PassedOver);
    assert_eq!(effect.midi(&control(DELAY_BLOCKS, 1)), Outcome::Applied);
}

// Verifies DEC-7769, effects.md section 10 (TODO-7797 item 7): every family
// of the build is made over storage of exactly the size its setup asks,
// through AnyEffect::new and Local::effect, and refused with a cell or a
// word one too many or one too few.
#[test]
fn storage_of_any_other_size_is_refused() {
    let setups: Vec<Vec<u8>> = vec![Vec::new(), setup(&[(DELAY_BLOCKS, 3)])];
    for &family in FAMILIES {
        for setup in &setups {
            let Storage { cells, words } = family.storage(setup);
            let bytes = family.storage(setup).bytes().unwrap();
            assert!(bytes <= MOST_EFFECT_BYTES, "{family:?}: {bytes} bytes");
            let made = |cells: usize, words: usize| {
                AnyEffect::new(family, setup, vec![0_i16; cells], vec![0_i32; words]).is_some()
            };
            let local = |cells: usize, words: usize| {
                Local::effect(family, setup, vec![0_i16; cells], vec![0_i32; words]).is_some()
            };
            assert!(made(cells, words) && local(cells, words), "{family:?}: the right size");
            for (cells, words) in [(cells + 1, words), (cells, words + 1)] {
                assert!(!made(cells, words) && !local(cells, words), "{family:?}: one too many");
            }
            if cells > 0 {
                assert!(!made(cells - 1, words) && !local(cells - 1, words), "{family:?}: a cell too few");
            }
            if words > 0 {
                assert!(!made(cells, words - 1) && !local(cells, words - 1), "{family:?}: a word too few");
            }
            assert_eq!(AnyEffect::new(family, setup, vec![0_i16; cells], vec![0_i32; words]).unwrap().family(), family);
        }
    }
}

// Verifies DEC-7769, effects.md section 10 (TODO-7797 item 7; REQ-7743 item
// 2): a storage's bytes are counted without wrapping, `None` past a usize;
// MOST_EFFECT_BYTES is 32 MiB.
#[test]
fn storage_bytes_never_wrap_and_the_bound_is_32_mebibytes() {
    assert_eq!(MOST_EFFECT_BYTES, 32 * 1024 * 1024);
    assert_eq!(Storage { cells: 3, words: 5 }.bytes(), Some(3 * 2 + 5 * 4));
    assert_eq!(Storage::NONE.bytes(), Some(0));
    assert_eq!(Storage { cells: usize::MAX, words: 0 }.bytes(), None);
    assert_eq!(Storage { cells: 0, words: usize::MAX / 4 + 1 }.bytes(), None);
    assert_eq!(Storage { cells: usize::MAX / 2, words: usize::MAX / 4 }.bytes(), None, "each fits, the sum does not");
    assert_eq!(Storage { cells: usize::MAX / 2, words: 0 }.bytes(), Some(usize::MAX - 1));
}

// Verifies DEC-7769, effects.md sections 8 item 2 and 9 (TODO-7797 item 8):
// after silent taps for the pass-through's tail, its output is exactly zero;
// while a gain still slews the effect is not idle and renders its zeros by
// the full path; once settled it is idle and renders the same zeros by the
// fast path.
#[test]
fn the_idle_test() {
    let mut effect = pass_through(5);
    set(&mut effect, &[(LEVEL_0, TOP), (TAKE, 1), (MIX, 64)]);
    let input = signal(3_000, 41);
    let mut out = vec![0_i16; input.len()];
    effect.render(&on_channel_0(&input), &mut out);
    assert!(!effect.is_idle());
    let tail = effect.tail().unwrap() as usize;
    assert_eq!(tail, 5 * BLOCK);
    let mut quiet = vec![1_i16; tail];
    effect.render(&on_channel_0(&[]), &mut quiet);
    assert!(quiet.iter().any(|&sample| sample != 0), "the line's sound comes out over the tail");
    let mut after = vec![1_i16; 5_000];
    effect.render(&on_channel_0(&[]), &mut after);
    assert!(after.iter().all(|&sample| sample == 0), "exact silence after the tail");
    assert!(effect.is_idle());
    // A return level moving keeps it out of idle while it slews: its
    // samples are the full path's, and zero.
    set(&mut effect, &[(RETURN, 30)]);
    assert!(!effect.is_idle());
    let mut slewing = vec![1_i16; 100];
    effect.render(&on_channel_0(&[0; 100]), &mut slewing);
    assert!(!effect.is_idle());
    assert_eq!(slewing, vec![0; 100], "the full path's zeros");
    let mut settled = vec![1_i16; 1_000];
    effect.render(&on_channel_0(&[0; 1_000]), &mut settled);
    assert!(effect.is_idle());
    let mut fast = vec![1_i16; 1_000];
    effect.render(&on_channel_0(&[0; 1_000]), &mut fast);
    assert_eq!(fast, vec![0; 1_000], "the fast path's zeros");
    // A sound wakes it.
    effect.render(&on_channel_0(&input[..10]), &mut out[..10]);
    assert!(!effect.is_idle());
}

// Verifies DEC-7769, effects.md section 13 step 1 and RULE-60 (TODO-7797
// item 9): an effect held as a local sound: `Local::start_with` applies its
// setup block; `Instrument::render` of it is its render from silent taps;
// `release_all` empties its memory behind the fade; its meter is idle; and
// it takes and reads by its settings.
#[test]
fn an_effect_as_a_local_sound() {
    let block = setup(&[(DELAY_BLOCKS, 2), (LEVEL_0, TOP), (TAKE, 1), (MIX, TOP)]);
    let storage = Family::PassThrough.storage(&block);
    assert_eq!(storage, Storage { cells: 0, words: 256 });
    let make = || {
        let mut local =
            Local::effect(Family::PassThrough, &block, vec![0_i16; storage.cells], vec![0_i32; storage.words]).unwrap();
        let played = local.start_with(&Banks::none(), &block);
        assert_eq!(played.patches_refused, 0);
        local
    };
    let mut local = make();
    assert_eq!((local.reads(), local.take()), (0b0001, 1), "the setup was applied");
    assert!(local.as_effect().is_some_and(|effect| effect.family() == Family::PassThrough));
    assert_eq!(local.meter(0), Meter::IDLE);
    let input = signal(1_000, 51);
    let mut out = vec![0_i16; input.len()];
    local.render_effect(&on_channel_0(&input), &mut out);
    assert_eq!(&out[256..], &input[..1_000 - 256]);
    // Instrument::render is the render from silent taps.
    let mut twin = make();
    twin.render_effect(&on_channel_0(&input), &mut out);
    let mut from_render = vec![0_i16; 600];
    Instrument::render(&mut local, &mut from_render);
    let mut from_silence = vec![0_i16; 600];
    twin.render_effect(&[&[]; CHANNELS], &mut from_silence);
    assert_eq!(from_render, from_silence);
    assert_eq!(&from_render[..256], &input[1_000 - 256..], "the line's last sound, then silence");
    assert!(from_render[256..].iter().all(|&sample| sample == 0));
    // release_all empties the memory behind the fade: the line holding
    // sound gives nothing after the fade's foot.
    let mut released = make();
    released.render_effect(&on_channel_0(&input), &mut out);
    released.release_all();
    let mut after = vec![0_i16; 1_000];
    released.render_effect(&[&[]; CHANNELS], &mut after);
    assert!(after[..2 * BLOCK].iter().any(|&sample| sample != 0));
    assert!(after[2 * BLOCK..].iter().all(|&sample| sample == 0));
    assert!(released.as_effect().unwrap().is_idle());
    assert_eq!(released.meter(5), Meter::IDLE);
}

// Verifies DEC-7769, effects.md section 4 (TODO-7797 item 9): the effects'
// codes are made by Local::effect, never by Local::new, which makes the
// instruments as before; an instrument held in storage-generic Local reads
// no tap and takes no channel, and renders as itself whatever taps it is
// given.
#[test]
fn an_instrument_is_no_effect() {
    for code in [22, 23, 24] {
        assert!(Local::new(code, 0, 0, 0).is_none(), "code {code} is made by Local::effect, not Local::new");
    }
    #[cfg(feature = "synth7")]
    {
        let code = neoteletext_audio_instruments::midi::family::SYNTH7;
        let mut held = Local::<Vec<i16>, Vec<i32>>::instrument(code, 0, 0, 0).unwrap();
        let mut plain = Local::new(code, 0, 0, 0).unwrap();
        assert_eq!((held.reads(), held.take()), (0, 0));
        assert!(held.as_effect().is_none());
        let on = Message::Channel(ChannelMessage::new(status::NOTE_ON, 0, 60, 100));
        let banks = Banks::none();
        held.midi(&on, &banks);
        plain.midi(&on, &banks);
        let loud = vec![9_000_i16; 1_000];
        let (mut from_taps, mut alone) = (vec![0_i16; 1_000], vec![0_i16; 1_000]);
        held.render_effect(&[&loud, &loud, &loud, &loud], &mut from_taps);
        Instrument::render(&mut plain, &mut alone);
        assert_eq!(from_taps, alone);
        assert!(alone.iter().any(|&sample| sample != 0));
    }
}
