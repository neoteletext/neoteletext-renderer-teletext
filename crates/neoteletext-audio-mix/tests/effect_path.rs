//! Tests of the first step of the audio effect path (DEC-7022 item 1 and
//! item 7 step 1, TODO-7019): the taps a pulled voice is handed, which hold
//! each voice's last output samples, and the take mask, by which a pulled
//! voice replaces the direct path of the voices below it.
//!
//! Every test drives the mixer through its public interface with scripted
//! [`Pull`] sources, at 48,000 samples a second unless it says otherwise.
//! The levels expected are derived from the mixer's documented fixed point
//! (1.0 is 2¹⁶, a percentage is `percent × 2¹⁶ / 100`, a level is applied
//! as `value × level >> 16`) and its documented ramp (a change of level
//! moves by `|target − level| / samples` each output sample, at least one,
//! over the fade or 5 ms, whichever is longer), modelled below.

#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "a test reports a failure by panicking, and indexes and counts in data it built to a known size"
)]

use neoteletext_audio_mix::{
    LOCAL_BLOCK_SAMPLES, Mixer, PULLED_LOOKAHEAD_SAMPLES, PULLED_RATE_HZ, Pull, SoundKey, Start, TAKE_MASK_ALL,
    TAP_SAMPLES, Taps, VOICES,
};

/// The output rate of every test but the one at 44,100 Hz: the rate a
/// pulled voice is asked at, where one tap sample lasts as long as one
/// pulled sample.
const RATE: u32 = PULLED_RATE_HZ;
/// The mixer's level of 1.0 (`ramp.rs`: "1.0 is 2¹⁶").
const UNITY: i32 = 1 << 16;
/// The shortest ramp of the mixer (`ramp.rs`, tellyboy's
/// `TB_AUDIO_DECLICK_MS`).
const MIN_RAMP_MS: u32 = 5;
/// Output samples after which every 5 ms ramp of these tests has settled
/// and the resampler's filter stands wholly on a constant sound: 240
/// samples of ramp at 48 kHz and the filter's 16 taps, with room to spare.
const SETTLED: usize = 600;
/// The fade of the crossfade tests: 10 ms, 480 samples at 48 kHz, longer
/// than the shortest ramp so that the ramp is the fade's own.
const FADE_MS: u16 = 10;
/// The level of a stored constant sound in the take tests.
const DRY: i16 = 10_000;

/// A whole percentage as the mixer's level.
fn level(percent: u8) -> i32 {
    i32::from(percent.min(100)) * UNITY / 100
}

/// `value` at `level`, as the mixer applies a level.
fn scale(value: i32, level: i32) -> i32 {
    i32::try_from((i64::from(value) * i64::from(level)) >> 16).unwrap()
}

/// The mixer's ramp as documented, the oracle of the crossfade tests.
#[derive(Clone, Copy, Debug)]
struct RampModel {
    level: i32,
    target: i32,
    step: i32,
}

impl RampModel {
    fn at(level: i32) -> Self {
        Self { level, target: level, step: 0 }
    }

    fn to(&mut self, target: i32, milliseconds: u32) {
        let samples = i32::try_from(milliseconds.max(MIN_RAMP_MS) * RATE / 1000).unwrap().max(1);
        self.target = target;
        self.step = ((target - self.level).abs() / samples).max(1);
    }

    fn advance(&mut self) -> i32 {
        if self.level < self.target {
            self.level = (self.level + self.step).min(self.target);
        } else if self.level > self.target {
            self.level = (self.level - self.step).max(self.target);
        }
        self.level
    }
}

fn start(key: SoundKey, gain: u8) -> Start {
    Start { key, gain, fade_ms: 5, looped: false, duck_percent: 100, after_current: false }
}

/// Defines a stored sound of one value throughout.
fn constant(mixer: &mut Mixer, key: SoundKey, value: i16, samples: usize) {
    mixer.define(key, RATE, samples);
    mixer.samples(key, 0, &vec![value; samples]);
}

/// Defines a stored sound holding `pcm`, at the given rate.
fn stored(mixer: &mut Mixer, key: SoundKey, rate: u32, pcm: &[i16]) {
    mixer.define(key, rate, pcm.len());
    mixer.samples(key, 0, pcm);
}

/// A reproducible noise of about ±10,000, so that every tap sample differs
/// from its neighbours and a misplaced one shows.
fn noise(samples: usize, seed: u32) -> Vec<i16> {
    let mut state = seed.max(1);
    (0..samples)
        .map(|_| {
            // Marsaglia's xorshift32.
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            i16::try_from(i64::from(state % 20_001) - 10_000).unwrap()
        })
        .collect()
}

/// What a scripted pulled sound fills its blocks with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fill {
    /// One value throughout.
    Constant(i16),
    /// The newest taps of a voice, as an effect that only delays would.
    Copy(usize),
    /// A reproducible noise of its own, as a local sound's instrument makes.
    Noise(u32),
}

/// One call the mixer made of a source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Pull { voice: usize, key: SoundKey, length: usize },
    Take { voice: usize, key: SoundKey },
}

/// What one pulled block was handed.
#[derive(Clone, Debug)]
struct Snapshot {
    voice: usize,
    key: SoundKey,
    /// The samples of this sound pulled before this block.
    written: usize,
    /// The value of [`Script::now`] when the block was pulled.
    now: usize,
    reader: usize,
    /// `may_read` of voices 0 to `VOICES + 1`.
    may_read: [bool; VOICES + 2],
    /// Each voice's taps as [`Taps::read`] gives them into a slice of
    /// [`TAP_SAMPLES`]: the oldest first.
    read: [[i16; TAP_SAMPLES]; VOICES],
    /// Each voice's taps as [`Taps::sample`] gives them, by age: the newest
    /// first.
    by_age: [[i16; TAP_SAMPLES]; VOICES],
}

/// One pulled sound a [`Script`] plays.
struct Part {
    key: SoundKey,
    fill: Fill,
    mask: u8,
    /// After this many blocks pulled, the mask becomes the second value.
    change: Option<(usize, u8)>,
    written: usize,
    blocks: usize,
    noise: u32,
}

/// A scripted source of pulled voices that records every call.
struct Script {
    parts: Vec<Part>,
    events: Vec<Event>,
    snapshots: Vec<Snapshot>,
    /// Set by a test between render calls, to know which call a block was
    /// pulled in.
    now: usize,
}

impl Script {
    fn new() -> Self {
        Self { parts: Vec::new(), events: Vec::new(), snapshots: Vec::new(), now: 0 }
    }

    fn with(mut self, key: SoundKey, fill: Fill, mask: u8) -> Self {
        let noise = if let Fill::Noise(seed) = fill { seed.max(1) } else { 1 };
        self.parts.push(Part { key, fill, mask, change: None, written: 0, blocks: 0, noise });
        self
    }

    /// The last part added changes its mask to `mask` after `blocks` blocks.
    fn changing(mut self, blocks: usize, mask: u8) -> Self {
        self.parts.last_mut().unwrap().change = Some((blocks, mask));
        self
    }

    fn snapshots_of(&self, key: SoundKey) -> Vec<&Snapshot> {
        self.snapshots.iter().filter(|snapshot| snapshot.key == key).collect()
    }

    fn pulls_of(&self, key: SoundKey) -> usize {
        self.events.iter().filter(|event| matches!(event, Event::Pull { key: pulled, .. } if *pulled == key)).count()
    }
}

impl Pull for Script {
    fn pull(&mut self, voice: usize, key: SoundKey, taps: &Taps<'_>, block: &mut [i16]) {
        let part = self.parts.iter_mut().find(|part| part.key == key).unwrap_or_else(|| panic!("no part {key:?}"));
        let mut read = [[0_i16; TAP_SAMPLES]; VOICES];
        let mut by_age = [[0_i16; TAP_SAMPLES]; VOICES];
        for tapped in 0..VOICES {
            taps.read(tapped, &mut read[tapped]);
            for (age, place) in by_age[tapped].iter_mut().enumerate() {
                *place = taps.sample(tapped, age);
            }
        }
        self.snapshots.push(Snapshot {
            voice,
            key,
            written: part.written,
            now: self.now,
            reader: taps.reader(),
            may_read: core::array::from_fn(|tapped| taps.may_read(tapped)),
            read,
            by_age,
        });
        self.events.push(Event::Pull { voice, key, length: block.len() });
        match part.fill {
            Fill::Constant(value) => block.fill(value),
            Fill::Copy(tapped) => taps.read(tapped, block),
            Fill::Noise(_) => {
                for place in block.iter_mut() {
                    part.noise ^= part.noise << 13;
                    part.noise ^= part.noise >> 17;
                    part.noise ^= part.noise << 5;
                    *place = i16::try_from(i64::from(part.noise % 16_001) - 8_000).unwrap();
                }
            }
        }
        part.written += block.len();
        part.blocks += 1;
        if let Some((blocks, mask)) = part.change
            && part.blocks == blocks
        {
            part.mask = mask;
        }
    }

    fn take_mask(&mut self, voice: usize, key: SoundKey) -> u8 {
        self.events.push(Event::Take { voice, key });
        self.parts.iter().find(|part| part.key == key).map_or(0, |part| part.mask)
    }
}

fn render(mixer: &mut Mixer, source: &mut dyn Pull, samples: usize) -> Vec<i16> {
    let mut out = vec![0; samples];
    mixer.render_pulling(&mut out, source);
    out
}

fn render_wide(mixer: &mut Mixer, source: &mut dyn Pull, samples: usize) -> Vec<i32> {
    let mut out = vec![0; samples];
    mixer.render_pulling_unclamped(&mut out, source);
    out
}

/// The taps expected when a block is pulled at output sample `at` of a
/// mixer whose only sounding voice gave `history`: the [`TAP_SAMPLES`]
/// samples before `at`, oldest first, silence before the first, each held
/// to 16 bits.
fn window(history: &[i32], at: usize) -> [i16; TAP_SAMPLES] {
    core::array::from_fn(|offset| {
        let back = TAP_SAMPLES - offset;
        at.checked_sub(back)
            .map_or(0, |index| i16::try_from(history[index].clamp(i32::from(i16::MIN), i32::from(i16::MAX))).unwrap())
    })
}

/// The output sample at which a pulled voice that started at the first
/// output sample, at 48 kHz, is pulled the block that follows `written`
/// samples: the first sample whose filter reads past what was pulled
/// (checked by `taps_are_read_oldest_first_and_end_just_before_the_block`).
fn pulled_at(written: usize) -> usize {
    written.saturating_sub(PULLED_LOOKAHEAD_SAMPLES)
}

/// Asserts that a snapshot's two views of the taps agree: `read` is the
/// samples by age, reversed.
fn assert_views_agree(snapshot: &Snapshot) {
    for tapped in 0..VOICES {
        let mut reversed = snapshot.by_age[tapped];
        reversed.reverse();
        assert_eq!(snapshot.read[tapped], reversed, "voice {tapped}: read is oldest first, sample(_, 0) newest");
    }
}

// --- The taps ---

// Verifies DEC-7022 item 1 ("a ring of each voice's post-gain, post-duck
// sample"): a stored constant at gain 50 % is tapped at half its value,
// and at a quarter of that while another voice ducks it to 25 %.
#[test]
fn a_tap_holds_the_voice_after_its_gain_and_its_ducking() {
    let mut mixer = Mixer::new(RATE);
    constant(&mut mixer, (1, 1), DRY, 48_000);
    constant(&mut mixer, (1, 2), 0, 48_000);
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 50));
    mixer.start(3, start((9, 1), 0));
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0);
    render(&mut mixer, &mut source, 2_000);
    let half = i16::try_from(scale(i32::from(DRY), level(50))).unwrap();
    assert_eq!(half, 5_000);
    let last = source.snapshots.last().unwrap();
    assert_eq!(last.read[0], [half; TAP_SAMPLES], "after the gain");
    // Voice 1 plays silence and asks the others to duck to 25 %.
    mixer.start(1, Start { duck_percent: 25, ..start((1, 2), 100) });
    render(&mut mixer, &mut source, 2_000);
    let ducked = i16::try_from(scale(i32::from(half), level(25))).unwrap();
    assert_eq!(ducked, 1_250);
    let last = source.snapshots.last().unwrap();
    assert_eq!(last.read[0], [ducked; TAP_SAMPLES], "after the ducking");
    assert_eq!(last.read[1], [0; TAP_SAMPLES], "the ducking voice plays silence");
}

// Verifies DEC-7022 item 1 ("handed to Pull::pull beside the block to
// fill"): the taps hold the voice's output samples, oldest first in
// `read`, with `sample(v, 0)` the output sample just before the block's
// pull and `sample(v, 127)` the 128th before it. Rendered one output
// sample a call, so the call a block is pulled in is its output sample.
#[test]
fn taps_are_read_oldest_first_and_end_just_before_the_block() {
    let mut mixer = Mixer::new(RATE);
    stored(&mut mixer, (1, 1), RATE, &noise(4_000, 7));
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    // At gain 0 the pulled voice adds nothing: the output is voice 0's.
    mixer.start(1, start((9, 1), 0));
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0);
    let mut history = Vec::new();
    for now in 0..3_000 {
        source.now = now;
        history.extend(render_wide(&mut mixer, &mut source, 1));
    }
    assert!(source.snapshots.len() > 20, "{} blocks", source.snapshots.len());
    for snapshot in &source.snapshots {
        assert_views_agree(snapshot);
        let expected = window(&history, snapshot.now);
        assert_eq!(snapshot.read[0], expected, "block pulled at output sample {}", snapshot.now);
        if snapshot.now >= TAP_SAMPLES {
            assert_eq!(i32::from(snapshot.by_age[0][0]), history[snapshot.now - 1], "newest");
            assert_eq!(i32::from(snapshot.by_age[0][TAP_SAMPLES - 1]), history[snapshot.now - TAP_SAMPLES], "oldest");
        }
        // The rule the other tests use to place a block in one long call.
        assert_eq!(pulled_at(snapshot.written), snapshot.now, "where a block is pulled");
    }
}

/// Voice 0 plays an impulse at output sample `IMPULSE`; voice 1 is a
/// pulled voice copying voice 0's taps at gain 100 % or, for the dry
/// render, filling silence. Returns the dry render and the effect's own
/// samples (the difference: every sum is exact below full scale).
fn impulse_through_a_copy(call: usize) -> (Vec<i32>, Vec<i32>) {
    const IMPULSE: usize = 1_000;
    const LENGTH: usize = 4_000;
    let mut renders = Vec::new();
    for fill in [Fill::Constant(0), Fill::Copy(0)] {
        let mut mixer = Mixer::new(RATE);
        let mut pcm = vec![0; LENGTH];
        pcm[IMPULSE] = 20_000;
        stored(&mut mixer, (1, 1), RATE, &pcm);
        mixer.pulled((9, 1));
        mixer.start(0, start((1, 1), 100));
        mixer.start(1, start((9, 1), 100));
        let mut source = Script::new().with((9, 1), fill, 0);
        let mut out = Vec::new();
        while out.len() < LENGTH {
            out.extend(render_wide(&mut mixer, &mut source, call));
        }
        renders.push(out);
    }
    let wet = renders[1].iter().zip(&renders[0]).map(|(with, without)| with - without).collect();
    (renders.swap_remove(0), wet)
}

fn peak_at(samples: &[i32]) -> usize {
    samples.iter().enumerate().max_by_key(|&(_, value)| value.abs()).unwrap().0
}

// Verifies DEC-7022 item 1 ("an effect hears its inputs one pulled block
// late, at most 2.67 ms"): an effect that copies its input is heard at
// most one block and the resampler's look-ahead after it, and exactly that
// when the device buffer is long enough to pull whole blocks.
#[test]
fn a_copying_effect_is_heard_at_most_a_block_and_the_look_ahead_late() {
    let bound = LOCAL_BLOCK_SAMPLES + PULLED_LOOKAHEAD_SAMPLES;
    let (dry, wet) = impulse_through_a_copy(4_000);
    assert_eq!(peak_at(&dry), 1_000, "the dry impulse");
    assert_eq!(peak_at(&wet) - peak_at(&dry), bound, "whole blocks: exactly a block and the look-ahead");
    for call in [1, 37, 127, 129, 441] {
        let (dry, wet) = impulse_through_a_copy(call);
        let delay = peak_at(&wet) - peak_at(&dry);
        assert!(wet.iter().any(|&value| value != 0), "device buffer {call}: the effect sounds");
        assert!((1..=bound).contains(&delay), "device buffer {call}: delay {delay}");
    }
}

/// A source on voice 3 that checks, in every block, how the taps answer
/// reads outside what they hold.
struct Probe {
    /// Blocks pulled whose taps of voice 0 were sounding.
    sounding: usize,
}

impl Pull for Probe {
    fn pull(&mut self, voice: usize, _key: SoundKey, taps: &Taps<'_>, block: &mut [i16]) {
        assert_eq!(voice, 3);
        assert_eq!(taps.sample(0, TAP_SAMPLES), 0, "an age the taps do not hold");
        assert_eq!(taps.sample(0, usize::MAX), 0, "the largest age");
        assert_eq!(taps.sample(VOICES, 0), 0, "a voice past the last");
        assert_eq!(taps.sample(usize::MAX, 0), 0, "the largest voice");
        assert!(!taps.may_read(VOICES) && !taps.may_read(usize::MAX));
        let mut whole = [0_i16; TAP_SAMPLES];
        taps.read(0, &mut whole);
        let mut long = [1_i16; TAP_SAMPLES + 72];
        taps.read(0, &mut long);
        assert_eq!(long[..72], [0; 72], "the head of a read longer than the taps is silence");
        assert_eq!(long[72..], whole, "its tail is the taps");
        taps.read(0, &mut []);
        let mut beyond = [1_i16; 10];
        taps.read(usize::MAX, &mut beyond);
        assert_eq!(beyond, [0; 10]);
        taps.read(VOICES, &mut beyond);
        assert_eq!(beyond, [0; 10]);
        if whole.iter().all(|&value| value != 0) {
            self.sounding += 1;
        }
        block.fill(0);
    }
}

// Verifies DEC-7022 item 1 and the crate's rule that a value outside its
// range never panics (REQ-GEN-006): reads beyond the taps are silence.
#[test]
fn reads_beyond_the_taps_are_silence_and_never_panic() {
    let mut mixer = Mixer::new(RATE);
    constant(&mut mixer, (1, 1), DRY, 48_000);
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    mixer.start(3, start((9, 1), 100));
    let mut probe = Probe { sounding: 0 };
    render(&mut mixer, &mut probe, 4_000);
    assert!(probe.sounding > 20, "the checks ran on sounding taps: {}", probe.sounding);
}

// Verifies DEC-7022 item 1 ("an effect hears only audio channels numbered
// below its own, so no loop can form"): on voice N, exactly the voices
// below N may be read, and its own and every higher voice read as silence
// though they are loud.
#[test]
fn a_pulled_voice_reads_exactly_the_voices_below_its_own() {
    // Each voice's constant, distinct so that a misplaced ring shows.
    let values: [i16; VOICES] = [1_000, 2_000, 3_000, 4_000];
    for reader in 0..VOICES {
        let mut mixer = Mixer::new(RATE);
        mixer.pulled((9, 1));
        for (voice, &value) in values.iter().enumerate() {
            if voice == reader {
                mixer.start(voice, start((9, 1), 100));
            } else {
                let key = (1, u16::try_from(voice).unwrap());
                constant(&mut mixer, key, value, 48_000);
                mixer.start(voice, start(key, 100));
            }
        }
        let mut source = Script::new().with((9, 1), Fill::Constant(values[reader]), 0);
        render(&mut mixer, &mut source, 2_000);
        let last = source.snapshots.last().unwrap();
        assert_eq!((last.voice, last.reader), (reader, reader), "reader() is the voice pulled");
        let may: [bool; VOICES + 2] = core::array::from_fn(|voice| voice < reader);
        assert_eq!(last.may_read, may, "reader {reader}");
        for (voice, &value) in values.iter().enumerate() {
            let expected = if voice < reader { value } else { 0 };
            assert_eq!(last.read[voice], [expected; TAP_SAMPLES], "reader {reader}, voice {voice}");
            assert_eq!(last.by_age[voice], [expected; TAP_SAMPLES], "reader {reader}, voice {voice}");
        }
    }
}

// Verifies DEC-7022 item 1 ("held to 16 bits"): a voice's sample beyond
// the 16-bit range, the resampler's overshoot on a full-scale step, is
// tapped at full scale and not wrapped to the other sign.
#[test]
fn an_over_range_voice_sample_is_held_at_full_scale_and_not_wrapped() {
    let mut pcm = vec![0; 1_000];
    pcm.extend(vec![i16::MAX; 3_000]);
    let mut mixer = Mixer::new(RATE);
    stored(&mut mixer, (1, 1), RATE, &pcm);
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    mixer.start(1, start((9, 1), 0));
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0);
    let history = render_wide(&mut mixer, &mut source, 4_000);
    let over: Vec<usize> = (0..history.len()).filter(|&index| history[index] > i32::from(i16::MAX)).collect();
    assert!(!over.is_empty(), "the filter overshoots the step");
    let mut seen = 0;
    for snapshot in &source.snapshots {
        let at = pulled_at(snapshot.written);
        assert_eq!(snapshot.read[0], window(&history, at), "block at output sample {at}");
        for &index in over.iter().filter(|&&index| index < at && index + TAP_SAMPLES >= at) {
            assert_eq!(snapshot.read[0][index + TAP_SAMPLES - at], i16::MAX, "sample {index}: {}", history[index]);
            seen += 1;
        }
    }
    assert!(seen > 0, "an over-range sample was in the taps");
}

// Verifies DEC-7022 item 1: the taps are silence until 128 samples have
// been mixed, and stay right across many turns of the ring and render
// calls that end anywhere in a block.
#[test]
fn taps_start_silent_and_stay_right_across_wraps_and_render_calls() {
    let mut mixer = Mixer::new(RATE);
    stored(&mut mixer, (1, 1), RATE, &noise(30_000, 11));
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    mixer.start(1, start((9, 1), 0));
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0);
    let mut history: Vec<i32> = Vec::new();
    for call in [1, 127, 129, 441].into_iter().cycle() {
        if history.len() >= 25_000 {
            break;
        }
        history.extend(render(&mut mixer, &mut source, call).into_iter().map(i32::from));
    }
    let turns = history.len() / TAP_SAMPLES;
    assert!(turns > 190, "{turns} turns of the ring");
    assert_eq!(source.snapshots[0].read, [[0; TAP_SAMPLES]; VOICES], "silence before anything is mixed");
    for snapshot in &source.snapshots {
        assert_views_agree(snapshot);
        let at = pulled_at(snapshot.written);
        assert_eq!(snapshot.read[0], window(&history, at), "block at output sample {at}");
        if at < TAP_SAMPLES {
            assert!(snapshot.read[0][..TAP_SAMPLES - at].iter().all(|&value| value == 0), "silence before the start");
        }
    }
}

// Verifies the documentation of `Mixer::clear` (DEC-7022 item 1): a pulled
// voice started after a clear hears nothing of what played before it.
#[test]
fn a_clear_empties_the_taps() {
    let mut mixer = Mixer::new(RATE);
    constant(&mut mixer, (1, 1), DRY, 48_000);
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    mixer.start(1, start((9, 1), 100));
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0);
    render(&mut mixer, &mut source, 2_000);
    assert_eq!(source.snapshots.last().unwrap().read[0], [DRY; TAP_SAMPLES], "voice 0 was in the taps");
    let before = source.snapshots.len();
    mixer.clear();
    mixer.pulled((9, 1));
    mixer.start(1, start((9, 1), 100));
    render(&mut mixer, &mut source, 300);
    assert!(source.snapshots.len() > before, "pulled after the clear");
    assert_eq!(source.snapshots[before].read, [[0; TAP_SAMPLES]; VOICES], "the first block after the clear");
}

// Verifies DEC-7022 item 1 (the tap is before the take, the master volume
// and the mute): a voice taken whole is still tapped at its full level,
// and neither the master volume nor the mute changes a tap.
#[test]
fn taps_are_before_the_take_the_master_and_the_mute() {
    let mut mixer = Mixer::new(RATE);
    constant(&mut mixer, (1, 1), 5_000, 96_000);
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    mixer.start(1, start((9, 1), 100));
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0b0001);
    let out = render(&mut mixer, &mut source, 2_000);
    assert_eq!(out[SETTLED..], vec![0; 2_000 - SETTLED], "voice 0 is taken whole");
    assert_eq!(source.snapshots.last().unwrap().read[0], [5_000; TAP_SAMPLES], "and tapped at its full level");
    mixer.set_master(30, false);
    render(&mut mixer, &mut source, 2_000);
    assert_eq!(source.snapshots.last().unwrap().read[0], [5_000; TAP_SAMPLES], "at a master volume of 30 %");
    // Mute, and take nothing, so that only the mute could silence voice 0.
    source.parts[0].mask = 0;
    mixer.set_master(100, true);
    let out = render(&mut mixer, &mut source, 2_000);
    assert_eq!(out[SETTLED..], vec![0; 2_000 - SETTLED], "muted");
    assert_eq!(source.snapshots.last().unwrap().read[0], [5_000; TAP_SAMPLES], "muted, the taps are unchanged");
}

// Verifies `Mixer::render` and `Taps::silent` (DEC-7022 item 1): the
// render without a source gives a pulled voice silence and takes nothing,
// and the silent taps let no voice be read.
#[test]
fn the_render_without_a_source_and_the_silent_taps_hold_silence() {
    let mut with_pulled = Mixer::new(RATE);
    let mut alone = Mixer::new(RATE);
    for mixer in [&mut with_pulled, &mut alone] {
        stored(mixer, (1, 1), RATE, &noise(8_000, 3));
        mixer.start(0, start((1, 1), 100));
    }
    with_pulled.pulled((9, 1));
    with_pulled.start(1, start((9, 1), 100));
    let mut out = vec![0; 5_000];
    with_pulled.render(&mut out);
    let mut expected = vec![0; 5_000];
    alone.render(&mut expected);
    assert_eq!(out, expected, "the pulled voice adds nothing and takes nothing");
    let silent = Taps::silent();
    assert_eq!(silent.reader(), 0);
    let mut read = [1_i16; TAP_SAMPLES + 5];
    for voice in [0, 1, 2, 3, VOICES, usize::MAX] {
        assert!(!silent.may_read(voice), "voice {voice}");
        for age in [0, 1, TAP_SAMPLES - 1, TAP_SAMPLES, usize::MAX] {
            assert_eq!(silent.sample(voice, age), 0, "voice {voice}, age {age}");
        }
        silent.read(voice, &mut read);
        assert_eq!(read, [0; TAP_SAMPLES + 5], "voice {voice}");
    }
}

// Verifies DEC-7022 item 1 ("echo into reverb is echo on channel 2, reverb
// on channel 3"): a silent or absent voice taps as silence, a pulled voice
// on 3 reads the pulled voice on 2, and the one on 2 cannot read 3.
#[test]
fn a_pulled_voice_reads_a_lower_pulled_voice_and_not_a_higher_one() {
    let mut mixer = Mixer::new(RATE);
    constant(&mut mixer, (1, 1), 0, 48_000);
    mixer.pulled((9, 2));
    mixer.pulled((9, 3));
    // Voice 0 is absent; voice 1 plays silence.
    mixer.start(1, start((1, 1), 100));
    mixer.start(2, start((9, 2), 100));
    mixer.start(3, start((9, 3), 100));
    let mut source = Script::new().with((9, 2), Fill::Constant(7_000), 0).with((9, 3), Fill::Constant(9_000), 0);
    render(&mut mixer, &mut source, 2_000);
    let on_two = source.snapshots_of((9, 2));
    let on_three = source.snapshots_of((9, 3));
    let (two, three) = (on_two.last().unwrap(), on_three.last().unwrap());
    assert_eq!(three.read, [[0; TAP_SAMPLES], [0; TAP_SAMPLES], [7_000; TAP_SAMPLES], [0; TAP_SAMPLES]]);
    assert_eq!(two.read, [[0; TAP_SAMPLES]; VOICES], "voice 3 is loud but above voice 2");
}

// Verifies DEC-7022 item 1 ("the taps are at the mixer's output rate"): at
// 44,100 Hz, where a pulled voice is still asked at 48,000, the taps hold
// the last 128 output samples. Rendered one output sample a call, so the
// call a block is pulled in is its output sample.
#[test]
fn at_44100_hz_the_taps_are_at_the_output_rate() {
    const OUTPUT: u32 = 44_100;
    let mut mixer = Mixer::new(OUTPUT);
    stored(&mut mixer, (1, 1), RATE, &noise(8_000, 5));
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    mixer.start(1, start((9, 1), 0));
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0);
    let mut history = Vec::new();
    for now in 0..6_000 {
        source.now = now;
        history.extend(render_wide(&mut mixer, &mut source, 1));
    }
    assert!(source.snapshots.len() > 40, "{} blocks", source.snapshots.len());
    for snapshot in &source.snapshots {
        assert_eq!(snapshot.read[0], window(&history, snapshot.now), "block at output sample {}", snapshot.now);
    }
    // And at 48,000 the pulled sound was asked: more samples than were output.
    let pulled = source.parts[0].written;
    assert!(pulled > 6_000 * 48 / 45, "{pulled} pulled for 6,000 output");
}

// --- The take mask ---

/// The output of one voice's actions alone in a mixer, or with the others
/// (`voices` names which of three voices play): voice 0 a stored tone,
/// voice 1 a stored noise with a gain change and a stop, voice 2 a pulled
/// local sound that takes nothing. No voice ducks, so each voice's samples
/// do not depend on the others'.
fn local_sound_scenario(voices: [bool; 3]) -> Vec<i32> {
    let mut mixer = Mixer::new(RATE);
    let tone: Vec<i16> = (0..20_000).map(|n| [0, 7_071, 10_000, 7_071, 0, -7_071, -10_000, -7_071][n % 8]).collect();
    stored(&mut mixer, (1, 1), 11_025, &tone);
    stored(&mut mixer, (1, 2), RATE, &noise(20_000, 9));
    mixer.pulled((9, 1));
    let mut source = Script::new().with((9, 1), Fill::Noise(21), 0);
    let mut out = Vec::new();
    if voices[0] {
        mixer.start(0, start((1, 1), 70));
    }
    if voices[2] {
        mixer.start(2, Start { fade_ms: 20, ..start((9, 1), 90) });
    }
    out.extend(render_wide(&mut mixer, &mut source, 1_000));
    if voices[1] {
        mixer.start(1, start((1, 2), 40));
    }
    out.extend(render_wide(&mut mixer, &mut source, 441));
    if voices[1] {
        mixer.gain(1, 100, 30);
    }
    out.extend(render_wide(&mut mixer, &mut source, 3_000));
    if voices[1] {
        mixer.stop(1, 50);
    }
    if voices[2] {
        mixer.stop(2, 15);
    }
    for _ in 0..30 {
        out.extend(render_wide(&mut mixer, &mut source, 127));
    }
    out
}

// Verifies DEC-7022 item 1 ("a voice nothing takes is summed exactly as
// before"): with every take mask empty, the mix of three voices, one of
// them a pulled local sound, is bit for bit the sum of each voice rendered
// alone. (The comparison with the code before the take mask, at
// livedevelopment 79ba0bee, is a separate run outside the crate, reported
// with TODO-7019.)
#[test]
fn with_every_take_mask_empty_the_mix_is_the_sum_of_the_voices_bit_for_bit() {
    let together = local_sound_scenario([true; 3]);
    let alone: Vec<Vec<i32>> = (0..3).map(|voice| local_sound_scenario(core::array::from_fn(|n| n == voice))).collect();
    assert!(alone.iter().all(|samples| samples.iter().any(|&value| value != 0)), "every voice sounds");
    let sum: Vec<i32> = (0..together.len()).map(|index| alone.iter().map(|samples| samples[index]).sum()).collect();
    assert_eq!(together, sum);
}

/// A mixer with a stored constant of [`DRY`] on voice 0, settled, and a
/// pulled sound `(9, 1)` made, not started.
fn dry_voice_settled(source: &mut Script) -> Mixer {
    let mut mixer = Mixer::new(RATE);
    constant(&mut mixer, (1, 1), DRY, 480_000);
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    let out = render(&mut mixer, source, 1_000);
    assert_eq!(out[SETTLED..], vec![DRY; 1_000 - SETTLED], "the dry voice alone");
    mixer
}

// Verifies DEC-7022 item 1 (the insert): a taker at gain 100 % removes
// the taken voice's direct path exactly, once its ramp settles, and its
// own samples remain.
#[test]
fn a_full_take_removes_the_direct_path_and_leaves_the_wet() {
    let mut source = Script::new().with((9, 1), Fill::Constant(3_000), 0b0001);
    let mut mixer = dry_voice_settled(&mut source);
    mixer.start(1, start((9, 1), 100));
    let out = render(&mut mixer, &mut source, 2_000);
    assert_eq!(out[SETTLED..], vec![3_000; 2_000 - SETTLED], "only the wet");
}

// Verifies DEC-7022 item 1 ("crossfaded by the effect voice's own gain
// ramp"): while the taker fades in, the dry level is 1.0 less the
// taker's gain, sample by sample; on its stop it returns over the same
// ramp, and is exactly whole once the taker has ended.
#[test]
fn the_take_crossfades_on_the_takers_own_gain_ramp() {
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0b0001);
    let mut mixer = dry_voice_settled(&mut source);
    mixer.start(1, Start { fade_ms: FADE_MS, ..start((9, 1), 100) });
    let mut gain = RampModel::at(0);
    gain.to(UNITY, u32::from(FADE_MS));
    let out = render_wide(&mut mixer, &mut source, 1_000);
    for (index, &value) in out.iter().enumerate() {
        assert_eq!(value, scale(i32::from(DRY), UNITY - gain.advance()), "fading in, sample {index}");
    }
    assert_eq!(out[999], 0, "taken whole");
    mixer.stop(1, FADE_MS);
    gain.to(0, u32::from(FADE_MS));
    let out = render_wide(&mut mixer, &mut source, 1_000);
    for (index, &value) in out.iter().enumerate() {
        assert_eq!(value, scale(i32::from(DRY), UNITY - gain.advance()), "fading out, sample {index}");
    }
    assert!(out[200] > 0 && out[200] < i32::from(DRY), "the return is a ramp: {}", out[200]);
    assert_eq!(out[999], i32::from(DRY), "whole once the taker has ended");
    assert!(mixer.active(), "voice 0 plays on");
}

// Verifies DEC-7022 item 1: a taker held at 60 % leaves 40 % of the dry
// path, and a change of the taker's gain moves the dry level along the
// gain's ramp.
#[test]
fn a_partial_take_leaves_the_rest_of_the_direct_path_and_follows_the_gain() {
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0b0001);
    let mut mixer = dry_voice_settled(&mut source);
    mixer.start(1, start((9, 1), 60));
    let out = render_wide(&mut mixer, &mut source, 1_000);
    assert_eq!(scale(i32::from(DRY), UNITY - level(60)), 4_000);
    assert_eq!(out[SETTLED..], vec![4_000; 1_000 - SETTLED], "40 % dry");
    mixer.gain(1, 20, FADE_MS);
    let mut gain = RampModel::at(level(60));
    gain.to(level(20), u32::from(FADE_MS));
    let out = render_wide(&mut mixer, &mut source, 1_000);
    for (index, &value) in out.iter().enumerate() {
        assert_eq!(value, scale(i32::from(DRY), UNITY - gain.advance()), "sample {index}");
    }
    assert_eq!(out[999], 8_000, "80 % dry");
}

/// Voices 0 to 3 play stored constants of 1,000 to 4,000, but the taker,
/// a pulled voice of silence at gain 100 % with take mask `mask`.
fn four_voices_with_a_taker(taker: usize, mask: u8) -> Vec<i32> {
    let mut mixer = Mixer::new(RATE);
    mixer.pulled((9, 1));
    for voice in 0..VOICES {
        if voice == taker {
            mixer.start(voice, start((9, 1), 100));
        } else {
            let key = (1, u16::try_from(voice).unwrap());
            constant(&mut mixer, key, i16::try_from(1_000 * (voice + 1)).unwrap(), 48_000);
            mixer.start(voice, start(key, 100));
        }
    }
    let mut source = Script::new().with((9, 1), Fill::Constant(0), mask);
    render_wide(&mut mixer, &mut source, 2_000)
}

// Verifies DEC-7022 item 1 ("a level for its own or a higher channel is
// passed over") and the documentation of `Pull::take_mask`: the bits of
// the taker's own and higher voices, and bits 4 to 7, take nothing, and a
// taker on voice 0 takes nothing.
#[test]
fn take_bits_for_the_takers_own_and_higher_voices_and_beyond_take_nothing() {
    assert_eq!(TAKE_MASK_ALL, 0b1111);
    let none = four_voices_with_a_taker(1, 0);
    let voice_0 = four_voices_with_a_taker(1, 0b0001);
    assert_ne!(voice_0, none, "voice 0 can be taken from voice 1");
    for mask in [0b1110, 0b0010, 0b1100, 0xF0, 0xFE] {
        assert_eq!(four_voices_with_a_taker(1, mask), none, "taker 1, mask {mask:#010b}");
    }
    assert_eq!(four_voices_with_a_taker(1, 0xFF), voice_0, "taker 1: only bit 0 of 0xFF counts");
    assert_eq!(four_voices_with_a_taker(0, 0xFF), four_voices_with_a_taker(0, 0), "a taker on voice 0");
    let below_three = four_voices_with_a_taker(3, 0b0111);
    assert_ne!(below_three, four_voices_with_a_taker(3, 0));
    assert_eq!(four_voices_with_a_taker(3, 0xFF), below_three, "taker 3: bits 3 to 7 take nothing");
    // Taken whole, the three lower voices leave nothing.
    assert_eq!(below_three[SETTLED..], vec![0; 2_000 - SETTLED]);
}

// Verifies DEC-7022 item 1 ("with several takers the strongest wins"): two
// takers of one voice leave what the stronger leaves, not the product of
// the two remainders.
#[test]
fn of_two_takers_of_one_voice_the_stronger_sets_the_dry_level() {
    for (gain_two, gain_three) in [(50, 70), (70, 50)] {
        let mut source = Script::new().with((9, 2), Fill::Constant(0), 0b0001).with((9, 3), Fill::Constant(0), 0b0001);
        let mut mixer = dry_voice_settled(&mut source);
        mixer.pulled((9, 2));
        mixer.pulled((9, 3));
        mixer.start(2, start((9, 2), gain_two));
        mixer.start(3, start((9, 3), gain_three));
        let out = render_wide(&mut mixer, &mut source, 1_000);
        let expected = scale(i32::from(DRY), UNITY - level(70));
        assert_eq!(expected, 3_000);
        assert_eq!(out[SETTLED..], vec![expected; 1_000 - SETTLED], "gains {gain_two} and {gain_three}");
    }
}

// Verifies the documentation of `Pull::take_mask` ("asked after each block
// it pulls, so a mask a message changed while the block was rendered holds
// from that block"): it is asked once for every block, after the block,
// and a change holds from the output sample the block was pulled at.
#[test]
fn a_mask_is_asked_once_after_each_block_and_holds_from_that_block() {
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0).changing(4, 0b0001);
    let mut mixer = Mixer::new(RATE);
    constant(&mut mixer, (1, 1), DRY, 48_000);
    mixer.pulled((9, 1));
    mixer.start(0, start((1, 1), 100));
    mixer.start(1, start((9, 1), 100));
    let out = render_wide(&mut mixer, &mut source, 2_000);
    assert!(source.events.len() > 10);
    for pair in source.events.chunks(2) {
        let [Event::Pull { voice, key, .. }, Event::Take { voice: asked, key: of }] = pair else {
            panic!("a pull then its mask: {pair:?}");
        };
        assert_eq!((voice, key), (asked, of));
    }
    let changed = pulled_at(source.snapshots[3].written);
    assert!(changed > 300, "after the ramps settled: {changed}");
    assert_eq!(out[300..changed], vec![i32::from(DRY); changed - 300], "before the fourth block");
    assert_eq!(out[changed..], vec![0; 2_000 - changed], "from the fourth block's output sample");
}

/// Plays sound `(9, 1)` on voice 1 at full gain, settled, then replaces it
/// with `(9, 2)`, fading over [`FADE_MS`]. Returns what follows the
/// replacement and the source.
fn replace_a_taker(old_mask: u8, new_mask: u8) -> (Vec<i32>, Script) {
    let mut source = Script::new().with((9, 1), Fill::Constant(0), old_mask).with((9, 2), Fill::Constant(0), new_mask);
    let mut mixer = dry_voice_settled(&mut source);
    mixer.pulled((9, 2));
    mixer.start(1, start((9, 1), 100));
    render_wide(&mut mixer, &mut source, 1_000);
    let before = source.pulls_of((9, 1));
    mixer.start(1, Start { fade_ms: FADE_MS, ..start((9, 2), 100) });
    let out = render_wide(&mut mixer, &mut source, 1_000);
    assert!(source.pulls_of((9, 1)) > before, "the outgoing sound is still pulled while it fades");
    (out, source)
}

// Verifies DEC-7022 item 1 ("an outgoing replaced taker keeps taking while
// it fades"): the outgoing sound's mask holds as it fades, the new sound's
// mask applies to the new one, and with both the stronger wins.
#[test]
fn a_replaced_taker_keeps_taking_while_it_fades_and_the_new_mask_is_the_new_sounds() {
    let mut outgoing = RampModel::at(UNITY);
    outgoing.to(0, u32::from(FADE_MS));
    let mut incoming = RampModel::at(0);
    incoming.to(UNITY, u32::from(FADE_MS));
    let (old_takes, _) = replace_a_taker(0b0001, 0);
    let (new_takes, _) = replace_a_taker(0, 0b0001);
    let (both_take, _) = replace_a_taker(0b0001, 0b0001);
    for index in 0..1_000 {
        let (old, new) = (outgoing.advance(), incoming.advance());
        assert_eq!(old_takes[index], scale(i32::from(DRY), UNITY - old), "the outgoing takes, sample {index}");
        assert_eq!(new_takes[index], scale(i32::from(DRY), UNITY - new), "the incoming takes, sample {index}");
        assert_eq!(both_take[index], scale(i32::from(DRY), UNITY - old.max(new)), "both take, sample {index}");
    }
    assert_eq!((old_takes[999], new_takes[999], both_take[999]), (i32::from(DRY), 0, 0));
}

// Verifies DEC-7022 item 1: a taker forgotten ends its take from the next
// sample, and a clear leaves nothing of a take behind.
#[test]
fn a_forget_or_a_clear_ends_the_take_at_once() {
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0b0001);
    let mut mixer = dry_voice_settled(&mut source);
    mixer.start(1, start((9, 1), 100));
    let out = render(&mut mixer, &mut source, 1_000);
    assert_eq!(out[SETTLED..], vec![0; 1_000 - SETTLED], "taken");
    mixer.forget((9, 1));
    let pulls = source.pulls_of((9, 1));
    let out = render(&mut mixer, &mut source, 500);
    assert_eq!(out, vec![DRY; 500], "whole from the first sample after the forget");
    assert_eq!(source.pulls_of((9, 1)), pulls, "a forgotten sound is not pulled");
    // Taken again, then cleared: what plays after is what a new mixer plays.
    mixer.pulled((9, 1));
    mixer.start(1, start((9, 1), 100));
    render(&mut mixer, &mut source, 1_000);
    let mut fresh = Mixer::new(RATE);
    for mixer in [&mut mixer, &mut fresh] {
        mixer.clear();
        constant(mixer, (1, 1), DRY, 48_000);
        mixer.pulled((9, 1));
        mixer.start(0, start((1, 1), 100));
    }
    assert_eq!(render(&mut mixer, &mut source, 1_000), render(&mut fresh, &mut source, 1_000));
}

// Verifies DEC-7022 item 1 ("a taker whose key was redefined as a stored
// sound takes nothing"): redefined while it plays, the voice plays on as a
// stored sound and the taken voice is whole from the next sample.
#[test]
fn a_taker_redefined_as_a_stored_sound_takes_nothing() {
    let mut source = Script::new().with((9, 1), Fill::Constant(0), 0b0001);
    let mut mixer = dry_voice_settled(&mut source);
    mixer.start(1, start((9, 1), 100));
    let out = render(&mut mixer, &mut source, 1_000);
    assert_eq!(out[SETTLED..], vec![0; 1_000 - SETTLED], "taken");
    mixer.define_with((9, 1), RATE, vec![0; 200_000]);
    let pulls = source.pulls_of((9, 1));
    let out = render(&mut mixer, &mut source, 500);
    assert!(mixer.position(1).is_some(), "voice 1 still plays, as a stored sound");
    assert_eq!(out, vec![DRY; 500], "whole from the first sample after the redefinition");
    assert_eq!(source.pulls_of((9, 1)), pulls, "nothing is pulled for it");
}

// Verifies DEC-7022 item 1 ("the taken voice still plays, is metered at
// its pre-take level"): a voice taken whole is metered as if nothing took
// it, and a taker's ducking still lowers the voices it takes.
#[test]
fn a_taken_voice_is_metered_before_the_take_and_the_takers_ducking_applies() {
    let peak_with = |taker: Option<Start>| {
        let mut source = Script::new().with((9, 1), Fill::Constant(0), 0b0001);
        let mut mixer = dry_voice_settled(&mut source);
        mixer.set_metered(0, true);
        if let Some(taker) = taker {
            mixer.start(1, taker);
        }
        render(&mut mixer, &mut source, 1_000);
        mixer.take_peak(0);
        let out = render_wide(&mut mixer, &mut source, 1_000);
        (mixer.take_peak(0), out)
    };
    let (alone, _) = peak_with(None);
    let (taken, out) = peak_with(Some(start((9, 1), 100)));
    assert_eq!(alone, 10_000);
    assert_eq!(taken, alone, "metered at its pre-take level");
    assert_eq!(out, vec![0; 1_000], "while taken whole");
    let (ducked, out) = peak_with(Some(Start { duck_percent: 25, ..start((9, 1), 60) }));
    let ducked_value = scale(scale(i32::from(DRY), UNITY), level(25));
    assert_eq!(ducked_value, 2_500);
    assert_eq!(u32::from(ducked), 2_500, "the taker's ducking is in the meter");
    assert_eq!(out, vec![scale(ducked_value, UNITY - level(60)); 1_000], "ducked, then 40 % of it");
    assert_eq!(out[0], 1_000);
}

// Verifies DEC-7022 item 1 and DEC-6950: the unclamped render takes as the
// clamped one does, and hands over the sum beyond the 16-bit range.
#[test]
fn the_unclamped_render_applies_the_take_as_the_clamped_one_does() {
    let crossfade = |wide: bool| -> Vec<i32> {
        let mut source = Script::new().with((9, 1), Fill::Constant(2_000), 0b0001);
        let mut mixer = dry_voice_settled(&mut source);
        mixer.start(1, Start { fade_ms: FADE_MS, ..start((9, 1), 70) });
        let mut out = Vec::new();
        for call in [700, 129, 1] {
            if wide {
                out.extend(render_wide(&mut mixer, &mut source, call));
            } else {
                out.extend(render(&mut mixer, &mut source, call).into_iter().map(i32::from));
            }
        }
        out
    };
    let wide = crossfade(true);
    assert_eq!(wide, crossfade(false));
    assert_eq!(*wide.last().unwrap(), scale(i32::from(DRY), UNITY - level(70)) + scale(2_000, level(70)));
    // Two loud voices and a taker of one at half its gain.
    let loud = |wide: bool| -> i32 {
        let mut mixer = Mixer::new(RATE);
        constant(&mut mixer, (1, 1), 30_000, 48_000);
        constant(&mut mixer, (1, 2), 30_000, 48_000);
        mixer.pulled((9, 1));
        mixer.start(0, start((1, 1), 100));
        mixer.start(2, start((1, 2), 100));
        mixer.start(1, start((9, 1), 50));
        let mut source = Script::new().with((9, 1), Fill::Constant(0), 0b0001);
        if wide {
            *render_wide(&mut mixer, &mut source, 1_000).last().unwrap()
        } else {
            i32::from(*render(&mut mixer, &mut source, 1_000).last().unwrap())
        }
    };
    assert_eq!(loud(true), scale(30_000, UNITY - level(50)) + 30_000);
    assert_eq!(loud(true), 45_000);
    assert_eq!(loud(false), i32::from(i16::MAX));
}

// Verifies the crate's documentation ("The taps are 1,024 bytes inside
// the Mixer, allocated with it"): the mixer's own size holds four rings of
// 128 16-bit samples, so the taps need no allocation of their own. It is
// not a test that rendering never allocates (see TODO-7019's report).
#[test]
fn the_taps_are_held_inside_the_mixer() {
    let rings = VOICES * TAP_SAMPLES * size_of::<i16>();
    assert_eq!(rings, 1_024);
    assert!(size_of::<Mixer>() >= rings, "{} bytes", size_of::<Mixer>());
}
