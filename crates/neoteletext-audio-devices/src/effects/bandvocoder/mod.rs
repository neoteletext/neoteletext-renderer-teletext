//! `bandvocoder`, this project's channel vocoder: an effect on the effect
//! path (DEC-7772, DEC-7769). Its specification is
//! `~/devel/synthesizer-reference/vocoder/design.md`; "section n" below is a
//! section of it.
//!
//! The modulator, another audio channel's sound (normally speech), is split
//! into bands; each band's level is followed and opens the same band of
//! the carrier, which is either a lower channel's sound or the vocoder's own
//! eight-voice carrier, played by notes on its channel (section 2):
//!
//! - **Bands** (section 4): 8, 12, 16, 20, 24 or 32, centred from 100 Hz to
//!   8 kHz on a logarithmic scale, each a fourth-order Butterworth
//!   band-pass of two state-variable sections ([`tables`]).
//! - **Followers** (section 5): full-wave rectifier, a one-pole with its
//!   own attack and release for each band, and a second one-pole that
//!   smooths the ripple; a gate below which a level counts as zero.
//! - **Unvoiced sounds** (section 6): a continuous measure from the high
//!   bands' levels against the low bands', which scales white noise added
//!   to the carrier (sibilance) and the modulator's own top, above 5 kHz,
//!   added to the output (air).
//! - **Formant shift** (section 3 stage 5), the **level law** with its
//!   sensitivity, held to +6 dB (stage 9), the bands **summed with every
//!   second one inverted** (stage 10), and **freeze** (stage 12).
//! - **The own carrier** (section 7, [`carrier`]).
//! - **Silence** (section 10): a silent modulator gives exact zero within
//!   twenty release times, and silent inputs with no note sounding leave
//!   the kernel idle.
//!
//! # Whose work this is
//!
//! Newly written from the design and the documents it cites. Mutable
//! Instruments Warps (MIT) was read by the design for method only; nothing
//! of its code is translated here.
//!
//! # Memory
//!
//! None of the caller's: every state is inline, sized for 32 bands and
//! eight voices (about 11 KiB, most of it the oscillators' edge residuals).

mod bank;
pub mod carrier;
pub mod tables;

use bank::{BandPass, Follower, Keeps, banded, held, kept, rectified, select_mask, sensitised};
use carrier::Carrier;
use tables::{
    ATTACK_MICROSECONDS, FOLLOWER, FOLLOWER_LOWEST_OCTAVE, FOLLOWER_STEPS_SHIFT, GATE_Q28, LAYOUTS, RECTIFIER_GAIN,
    RELEASE_MICROSECONDS, SENSITIVITY_Q24,
};

use super::common::{FADE_SAMPLES, FAMILY_FIRST};
use super::{CHANNELS, FULL_SCALE, Inputs, Kernel, PULLED_BLOCK_SAMPLES, Storage};
use crate::SAMPLE_RATE;
use crate::analog::envelope::time_constant;
use crate::analog::filter::{ONE_Q28, StateVariable};
use crate::analog::fixed::{amplify_toward_zero, limit, ratio, scale};
use crate::analog::octave::square_root;
use crate::analog::oscillator::Noise;
use crate::analog::volume::{VolumeGain, wanted};
use crate::analog::{LIMIT, frequency};
use crate::midi::{ChannelMessage, DATA_MAX, Meter, Outcome, controller, status};

/// The coefficients of one two-pole section of a band: a state-variable
/// filter's band-pass output (Zavalishin, equation 4.14).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Section {
    /// The prewarped integrator gain g = tan(π f / rate), Q31.
    pub gain: i32,
    /// The feedback of the first integrator, 2R + g (2R = 1 / Q), Q30.
    pub feedback: i32,
    /// The loop's solution 1 / (1 + 2R g + g²), Q31.
    pub solution: i32,
}

/// The follower's calibration at one ratio of the release to the attack
/// ([`tables::FOLLOWER`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Calibration {
    /// The share of the attack asked that the first stage's time constant
    /// takes, Q30.
    pub attack: u32,
    /// The gain that brings a sine's settled level to its mean, Q28.
    pub level: u32,
}

/// One band of a layout ([`tables`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    /// The two sections, below and above the centre.
    pub sections: [Section; 2],
    /// The gain between the sections, Q31, that makes the pair's gain one
    /// at the centre.
    pub between: i32,
    /// The centre's period, in microseconds: the unit of the followers'
    /// times (section 5).
    pub period_microseconds: u32,
}

/// The bands of one count ([`tables::LAYOUTS`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout {
    /// The bands, lowest first.
    pub bands: &'static [Band],
    /// The bands centred at 1.1 kHz and below, which are the first ones:
    /// the unvoiced measure's low bands (section 6).
    pub low_bands: usize,
    /// The first band centred at 3 kHz or above: it and those above are the
    /// unvoiced measure's high bands.
    pub high_first: usize,
    /// Bands in an octave, Q16: the formant shift's unit (section 8,
    /// controller 107).
    pub bands_per_octave: i32,
    /// Samples in which the synthesis bank's slowest section rings down by
    /// twenty time constants, past a level's last unit.
    pub ring_samples: u32,
}

/// The most bands of any layout.
pub const MOST_BANDS: usize = 32;
// Every layout fits.
#[allow(clippy::indexing_slicing, reason = "a check made by the compiler, within the loop's bound")]
const _: () = {
    let mut index = 0;
    while index < LAYOUTS.len() {
        assert!(LAYOUTS[index].bands.len() <= MOST_BANDS);
        assert!(LAYOUTS[index].high_first < LAYOUTS[index].bands.len());
        index += 1;
    }
};

/// A level's bound, Q28: two, +6 dB (section 3 stage 9: "the level held to
/// 2.0"). It is `analog::LIMIT`, so a level is also a gain the toward-zero
/// product takes.
pub const LEVEL_LIMIT: i32 = 2 * ONE_Q28;
const _: () = assert!(LEVEL_LIMIT == LIMIT);

/// Controller 102: the modulator's audio channel, 0 to 3; 4 and above,
/// none (section 8).
pub const MODULATOR: u8 = FAMILY_FIRST;
/// Controller 103: the carrier, an audio channel 0 to 3 other than the
/// modulator's; 4 and above, the own carrier.
pub const CARRIER: u8 = FAMILY_FIRST + 1;
/// Controller 104: the band count.
pub const BANDS: u8 = FAMILY_FIRST + 2;
/// Controller 105: the release, 5 ms × 2^(v ÷ 14); 127 freezes.
pub const RELEASE: u8 = FAMILY_FIRST + 3;
/// Controller 106: the attack, 0 auto, otherwise 1 ms × 100^(v ÷ 127).
pub const ATTACK: u8 = FAMILY_FIRST + 4;
/// Controller 107: the formant shift, (v − 64) ÷ 64 octave.
pub const FORMANT_SHIFT: u8 = FAMILY_FIRST + 5;
/// Controller 108: the sensitivity, 2^((v − 32) ÷ 16).
pub const SENSITIVITY: u8 = FAMILY_FIRST + 6;
/// Controller 109: the sibilance noise, MIDI-82's square law.
pub const SIBILANCE: u8 = FAMILY_FIRST + 7;
/// Controller 110: the air, the modulator's top, MIDI-82's square law.
pub const AIR: u8 = FAMILY_FIRST + 8;
/// Controller 111: the gate, 0 off, otherwise −96 + v ÷ 2 dBFS.
pub const GATE: u8 = FAMILY_FIRST + 9;
/// Controller 112: the own carrier's waveform, 0 to 63 sawtooth, 64 to 127
/// pulse.
pub const WAVEFORM: u8 = FAMILY_FIRST + 10;
/// Controller 113: the own carrier's ensemble detune, 30 × v ÷ 127 cents.
pub const DETUNE: u8 = FAMILY_FIRST + 11;
/// Controller 114: the own carrier's noise, MIDI-82's square law.
pub const CARRIER_NOISE: u8 = FAMILY_FIRST + 12;

/// Each controller's value at the start (section 8).
pub mod defaults {
    /// The modulator: channel 0.
    pub const MODULATOR: u8 = 0;
    /// The carrier: the own carrier.
    pub const CARRIER: u8 = 127;
    /// 20 bands.
    pub const BANDS: u8 = 74;
    /// 29.7 ms.
    pub const RELEASE: u8 = 36;
    /// Auto.
    pub const ATTACK: u8 = 0;
    /// No shift.
    pub const FORMANT_SHIFT: u8 = 64;
    /// +12 dB.
    pub const SENSITIVITY: u8 = 64;
    /// Sibilance.
    pub const SIBILANCE: u8 = 64;
    /// Air.
    pub const AIR: u8 = 32;
    /// −84 dBFS.
    pub const GATE: u8 = 24;
    /// The sawtooth.
    pub const WAVEFORM: u8 = 0;
    /// 5.9 cents.
    pub const DETUNE: u8 = 25;
    /// No noise.
    pub const CARRIER_NOISE: u8 = 0;
}

/// The first value of each of controller 104's ranges, in the order of
/// [`LAYOUTS`] (section 8: "0 to 21: 8; 22 to 42: 12; 43 to 63: 16; 64 to
/// 84: 20; 85 to 105: 24; 106 to 127: 32"), which the settings' table
/// sends each band count as (`effects::interface::BAND_RANGES_FROM`,
/// asserted equal).
pub const BAND_RANGES_FROM: [u8; 6] = [0, 22, 43, 64, 85, 106];
const _: () = assert!(BAND_RANGES_FROM.len() == LAYOUTS.len());

/// Controller 105's value that freezes the levels (section 8).
const FREEZE: u8 = DATA_MAX;
const _: () = assert!(RELEASE_MICROSECONDS.len() == FREEZE as usize);
/// Controller 106's value that sets the attack by each band's centre.
const AUTO_ATTACK: u8 = 0;
/// Controller 112's first value that chooses the pulse (section 8), which
/// the settings' table sends the pulse as
/// (`effects::interface::WAVEFORM_RANGES_FROM`, asserted equal).
pub const PULSE_FROM: u8 = 64;
/// The formant shift's centre value, no shift; a shift of 64 values is an
/// octave.
const FORMANT_CENTRE: u8 = 64;
/// The bits of the shift's divisor, its centre.
const FORMANT_SHIFT_BITS: u32 = FORMANT_CENTRE.trailing_zeros();
const _: () = assert!(FORMANT_CENTRE.is_power_of_two());
/// The sustain pedal is down from this value (MIDI 1.0, controller 64).
const PEDAL_DOWN_FROM: u8 = 64;

/// The automatic attack, in cycles of the band's centre, and its floor in
/// microseconds (section 5: "2 cycles of the centre and at least 1 ms").
const AUTO_ATTACK_CYCLES: u32 = 2;
const AUTO_ATTACK_FLOOR_MICROSECONDS: u32 = 1_000;
/// The shortest release, in cycles of the band's centre (section 5: "at
/// least 8 cycles").
const RELEASE_FLOOR_CYCLES: u32 = 8;
/// The second stage's time constant is this share of the shorter of the
/// attack and the release, and each first stage is shorter by it, so that
/// the two stages together rise to 63 % in the attack time and fall to
/// 37 % in the release time within 6 % (section 11 item 3 asks 15 %), and
/// in the usual case, the attack the shorter, the second stage's time is
/// half the first stage's attack, as section 5 says.
///
/// Source: own choice. The two-pole step response of time constants 2τ
/// and τ reaches 63 % at 3.19τ, 6 % past the 3τ asked; falling from 2τ
/// and τ it reaches 37 % at 3.17τ, 5.5 % past.
const SMOOTH_SHARE: u32 = 3;
/// Time constants after which a decay has passed a level's last unit:
/// e⁻²⁰ is below 2⁻²⁸ (section 10, "20 release times").
const TIME_CONSTANTS_TO_ZERO: u64 = 20;
/// Microseconds in a second.
const MICROSECONDS: u64 = 1_000_000;
/// The most samples by which the idle test empties the levels after the
/// modulator's last sound has stayed in them [`TIME_CONSTANTS_TO_ZERO`]
/// release times: it counts the quiet from the end of the block the
/// modulator last sounded in, which may be a block's samples less one after
/// its last sound, and runs at the end of a block, which may end a block's
/// samples less one after the count passes. Until then a level near zero
/// may still sound where the gate is off.
const IDLE_TEST_LATENESS: u32 = 2 * PULLED_BLOCK_SAMPLES as u32;

/// Samples between updates of the unvoiced measure and of the smoothed
/// controls (section 6: "every 16 samples").
const CONTROL_INTERVAL: u32 = 16;
/// The interval as a shift, for spreading a change over it.
const CONTROL_SHIFT: u32 = CONTROL_INTERVAL.trailing_zeros();
const _: () = assert!(CONTROL_INTERVAL.is_power_of_two());
/// The rate of those updates, hertz.
const CONTROL_RATE: u32 = SAMPLE_RATE / CONTROL_INTERVAL;
/// The unvoiced measure's rise and fall, microseconds (section 6: "5 ms
/// rising and 20 ms falling").
const UNVOICED_RISE_MICROSECONDS: u32 = 5_000;
const UNVOICED_FALL_MICROSECONDS: u32 = 20_000;
/// What the measure keeps of its distance at each update, rising and
/// falling, Q31.
const UNVOICED_RISE_KEEP: i32 = i32::MAX - time_constant(UNVOICED_RISE_MICROSECONDS, CONTROL_RATE);
const UNVOICED_FALL_KEEP: i32 = i32::MAX - time_constant(UNVOICED_FALL_MICROSECONDS, CONTROL_RATE);
/// The high bands' share at which a sound starts to count as unvoiced, and
/// the span over which it becomes wholly so, Q28 (section 6: "`u_raw` = (q −
/// 0.4) ÷ 0.2 held to 0 and 1").
const UNVOICED_FROM: i32 = ONE_Q28 / 5 * 2;
const UNVOICED_SPAN: i32 = ONE_Q28 / 5;
/// The shift from a Q32 share to Q28.
const Q32_TO_Q28: u32 = 4;
/// The share by which the smoothed controls (sensitivity, formant shift)
/// move toward their setting at each update, as a shift: a sixteenth of
/// the way, a time constant of 256 samples, 5.3 ms, the slew of MIDI-82.
///
/// Source: own choice, matching the path's slew (MIDI-83).
const SMOOTH_SHIFT: u32 = 4;

/// The air path's high-pass corner, millihertz (section 3 stage 11: "a
/// two-pole high-pass at 5 kHz").
const AIR_CORNER_MILLIHERTZ: u32 = 5_000_000;
/// Its frequency step.
const AIR_STEP: u32 = frequency(AIR_CORNER_MILLIHERTZ, SAMPLE_RATE);
/// Its damping, 2R = √2 in Q28: Butterworth's, flat to the corner.
const AIR_DAMPING: i32 = square_root(2 << (2 * ONE_Q28.trailing_zeros())) as i32;

/// The sibilance noise's seed.
///
/// Source: own choice, a word with no pattern.
const SIBILANCE_SEED: u32 = 0x6C07_8965;
/// The shift from a noise sample, within ±`analog::LEVEL`, to the effect's
/// full scale.
const NOISE_SHIFT: u32 = crate::analog::LEVEL.trailing_zeros() - FULL_SCALE.trailing_zeros();

/// The kernel's own fade, across a change of the band count (section 8:
/// "a change of the band count crossfades through silence over 5 ms"):
/// the path's fade, the same 5 ms.
const FADE_STEP: i32 = ONE_Q28.cast_unsigned().div_ceil(FADE_SAMPLES).cast_signed();

/// The layout of controller 104's value `value`.
fn layout_of(value: u8) -> usize {
    BAND_RANGES_FROM.iter().rposition(|&from| value >= from).unwrap_or(0)
}

/// Bits of a Q30 and a Q28 fraction.
const Q30_BITS: u32 = 30;
const Q28_BITS: u32 = 28;
/// Bits of fraction of the ratio a calibration is looked up by.
const RATIO_BITS: u32 = 16;

/// The follower's calibration for a first stage whose release is
/// `release` and whose attack asked is `attack`, both in microseconds:
/// [`FOLLOWER`] at their ratio, between its entries in a straight line, and
/// at its ends beyond them.
fn calibration(release: u32, attack: u32) -> Calibration {
    /// The bits of the ratio's mantissa below its top that choose a step.
    const STEP_MASK: u64 = (1 << FOLLOWER_STEPS_SHIFT) - 1;
    /// The bits below those that place it between two steps.
    const PLACE_BITS: u32 = 16;
    const PLACE_MASK: u64 = (1 << PLACE_BITS) - 1;
    /// The shifts that bring a step and a place, below a mantissa's top
    /// bit at bit 63, to the bottom of the word.
    const STEP_SHIFT: u32 = u64::BITS - 1 - FOLLOWER_STEPS_SHIFT;
    const PLACE_SHIFT: u32 = STEP_SHIFT - PLACE_BITS;
    /// The top bit of a ratio of one, and of the lowest octave's start.
    const LOWEST_TOP: i64 = RATIO_BITS as i64 + FOLLOWER_LOWEST_OCTAVE as i64;
    let first = FOLLOWER.first().copied().unwrap_or(Calibration { attack: 0, level: 0 });
    let last = FOLLOWER.last().copied().unwrap_or(first);
    let ratio = (u64::from(release) << RATIO_BITS).checked_div(u64::from(attack)).unwrap_or(u64::MAX);
    let Some(top) = ratio.checked_ilog2() else { return first };
    let Ok(octave) = usize::try_from(i64::from(top).saturating_sub(LOWEST_TOP)) else { return first };
    // The mantissa with its top bit at the word's top.
    let mantissa = ratio << ratio.leading_zeros();
    let step = (mantissa >> STEP_SHIFT) & STEP_MASK;
    let place = i64::try_from((mantissa >> PLACE_SHIFT) & PLACE_MASK).unwrap_or(0);
    let index = octave.checked_shl(FOLLOWER_STEPS_SHIFT).unwrap_or(usize::MAX) | usize::try_from(step).unwrap_or(0);
    let (Some(&lower), Some(&upper)) = (FOLLOWER.get(index), FOLLOWER.get(index.saturating_add(1))) else {
        return last;
    };
    let between = |low: u32, high: u32| {
        let moved = (i64::from(high).wrapping_sub(i64::from(low))).wrapping_mul(place) >> PLACE_BITS;
        u32::try_from(i64::from(low).wrapping_add(moved)).unwrap_or(low)
    };
    Calibration { attack: between(lower.attack, upper.attack), level: between(lower.level, upper.level) }
}

/// What a one-pole keeps of its distance in a sample, Q31, for a time
/// constant in microseconds.
const fn keep(microseconds: u32) -> i32 {
    i32::MAX.wrapping_sub(time_constant(microseconds, SAMPLE_RATE))
}

/// Where a synthesis band takes its level from under a formant shift: the
/// analysis band below the shifted position and the share, Q31, of the one
/// above it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Source {
    lower: i32,
    lower_weight: i32,
    upper_weight: i32,
}

/// Where the kernel's own fade stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fade {
    Steady,
    Out,
    In,
}

/// The channel vocoder over its caller's storage, of which it needs none.
#[derive(Clone, Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "four separate facts: frozen, the two halves of the idle test, and whether it has sounded"
)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub struct bandvocoder<C, W> {
    /// Held as a kernel holds its storage; always empty.
    cells: C,
    words: W,
    /// The layout in use, an index of [`LAYOUTS`], and the one a change of
    /// controller 104 waits to bring in at the foot of the fade.
    layout: usize,
    pending: Option<usize>,
    analysis: [BandPass; MOST_BANDS],
    synthesis: [BandPass; MOST_BANDS],
    followers: [Follower; MOST_BANDS],
    keeps: [Keeps; MOST_BANDS],
    /// Each analysis band's level as the last sample left it, gated, Q28.
    levels: [i32; MOST_BANDS],
    sources: [Source; MOST_BANDS],
    modulator: Option<usize>,
    carrier_channel: Option<usize>,
    release: u8,
    attack: u8,
    frozen: bool,
    gate: i32,
    /// The formant shift's controller value, and the shift in bands, Q16,
    /// as it stands and as asked.
    formant: u8,
    shift: i32,
    shift_wanted: i32,
    /// The sensitivity, Q24, as it stands and as asked.
    sensitivity: i32,
    sensitivity_wanted: i32,
    sibilance_wanted: i32,
    sibilance: VolumeGain,
    air_wanted: i32,
    air: VolumeGain,
    /// The unvoiced measure at the last update, Q28; the value of this
    /// sample; and its step a sample toward the next update's.
    unvoiced: i32,
    unvoiced_now: i32,
    unvoiced_step: i32,
    /// Samples to the next update.
    until_update: u32,
    noise: Noise,
    air_filter: StateVariable,
    carrier: Carrier,
    fade: Fade,
    fade_gain: i32,
    /// Samples since the modulator, and since the carrier, last sounded,
    /// and how long the modulator's sound stays in the levels.
    modulator_quiet: u32,
    carrier_quiet: u32,
    modulator_longest: u32,
    /// Whether the analysis bank, the followers, the measure and the air
    /// filter are wholly zero; whether the synthesis bank is.
    levels_clear: bool,
    synthesis_clear: bool,
    /// Whether a sample has been processed: before it, a change stands at
    /// once.
    sounding: bool,
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> bandvocoder<C, W> {
    /// The layout in use.
    fn bands(&self) -> usize {
        LAYOUTS.get(self.layout).map_or(0, |layout| layout.bands.len())
    }

    /// The number of bands in use.
    #[must_use]
    pub fn band_count(&self) -> usize {
        self.bands()
    }

    /// Each band's level, gated, Q28 (one is a full-scale sine at the
    /// band's centre), lowest band first.
    #[must_use]
    pub fn levels(&self) -> &[i32] {
        self.levels.get(..self.bands()).unwrap_or_default()
    }

    /// The unvoiced measure, Q28, as of the last update.
    #[must_use]
    pub const fn unvoiced(&self) -> i32 {
        self.unvoiced
    }

    /// The own carrier.
    #[must_use]
    pub const fn carrier(&self) -> &Carrier {
        &self.carrier
    }

    /// One sample of `input` through band `band` of the analysis bank
    /// (`synthesis` false) or of the synthesis bank (true), as the kernel
    /// runs it; zero past the bands in use.
    ///
    /// For the tests of design section 11 items 1 and 2 alone: a band's
    /// output is heard in no other way apart from the other bands, so its
    /// response cannot be measured through [`Kernel::process`]. It moves
    /// the band's state, so a test calls it only on a vocoder it does not
    /// also process.
    #[doc(hidden)]
    pub fn band_sample(&mut self, synthesis: bool, band: usize, input: i32) -> i32 {
        if band >= self.bands() {
            return 0;
        }
        let filters = if synthesis { &mut self.synthesis } else { &mut self.analysis };
        filters.get_mut(band).map_or(0, |filter| {
            let middle = filter.first(held(input));
            filter.second(middle)
        })
    }

    /// One sample of a band's output `band_output` through band `band`'s
    /// rectifier and two-stage follower, at the follower times the
    /// controls set: the level before the gate, Q28; zero past the bands in
    /// use.
    ///
    /// For the tests of design section 11 item 3 and the follower's
    /// calibration alone: through [`Kernel::process`] the follower is
    /// heard only behind its band's filter, whose own rise adds to the
    /// follower's. It moves the follower's state, so a test calls it only
    /// on a vocoder it does not also process.
    #[doc(hidden)]
    pub fn follower_sample(&mut self, band: usize, band_output: i32) -> i32 {
        if band >= self.bands() {
            return 0;
        }
        match (self.followers.get_mut(band), self.keeps.get(band)) {
            (Some(follower), Some(keeps)) => follower.tick(rectified(band_output, keeps.rectifier), keeps),
            _ => 0,
        }
    }

    /// Brings layout `layout` in: every band set and emptied.
    fn set_layout(&mut self, layout: usize) {
        let Some(chosen) = LAYOUTS.get(layout) else { return };
        self.layout = layout;
        for ((band, analysis), synthesis) in chosen.bands.iter().zip(&mut self.analysis).zip(&mut self.synthesis) {
            analysis.set(band);
            synthesis.set(band);
        }
        self.empty_levels();
        self.empty_synthesis();
        self.set_followers();
        // A shift is counted in bands, whose number in an octave the layout
        // sets; with the bands empty it stands at once.
        self.shift_wanted = self.shift_of(self.formant);
        self.set_shift_now();
    }

    /// The analysis bank, the followers, the measure and the air filter
    /// emptied.
    fn empty_levels(&mut self) {
        for band in &mut self.analysis {
            band.reset();
        }
        self.followers = [Follower::default(); MOST_BANDS];
        self.levels = [0; MOST_BANDS];
        self.unvoiced = 0;
        self.unvoiced_now = 0;
        self.unvoiced_step = 0;
        self.air_filter.reset();
        self.levels_clear = true;
    }

    /// The synthesis bank emptied.
    fn empty_synthesis(&mut self) {
        for band in &mut self.synthesis {
            band.reset();
        }
        self.synthesis_clear = true;
    }

    /// Each band's follower times, from the attack, the release and the
    /// band's centre (section 5), and the time the levels hold a sound.
    fn set_followers(&mut self) {
        let Some(layout) = LAYOUTS.get(self.layout) else { return };
        let release = RELEASE_MICROSECONDS.get(usize::from(self.release)).copied().unwrap_or(0);
        let attack = ATTACK_MICROSECONDS.get(usize::from(self.attack)).copied().unwrap_or(0);
        let mut longest = 0_u32;
        for (band, keeps) in layout.bands.iter().zip(&mut self.keeps) {
            let period = band.period_microseconds;
            let attack = if self.attack == AUTO_ATTACK {
                period.saturating_mul(AUTO_ATTACK_CYCLES).max(AUTO_ATTACK_FLOOR_MICROSECONDS)
            } else {
                attack
            };
            let release = release.max(period.saturating_mul(RELEASE_FLOOR_CYCLES));
            let smooth = attack.min(release) / SMOOTH_SHARE;
            let (attack, release) = (attack.saturating_sub(smooth), release.saturating_sub(smooth));
            let calibration = calibration(release, attack);
            let attack =
                u32::try_from(u64::from(attack).saturating_mul(u64::from(calibration.attack)) >> Q30_BITS).unwrap_or(0);
            let rectifier = u64::from(RECTIFIER_GAIN).saturating_mul(u64::from(calibration.level)) >> Q28_BITS;
            *keeps = Keeps {
                rectifier: u32::try_from(rectifier).unwrap_or(u32::MAX),
                attack: keep(attack),
                release: keep(release),
                smooth: keep(smooth),
            };
            longest = longest.max(release);
        }
        let samples = u64::from(longest).saturating_mul(u64::from(SAMPLE_RATE)).saturating_mul(TIME_CONSTANTS_TO_ZERO)
            / MICROSECONDS;
        self.modulator_longest = u32::try_from(samples).unwrap_or(u32::MAX);
    }

    /// Where each synthesis band takes its level under the shift as it
    /// stands.
    fn set_sources(&mut self) {
        /// A band's unit in the shift's Q16.
        const BAND_BITS: u32 = 16;
        const FRACTION_MASK: i32 = (1 << BAND_BITS) - 1;
        /// The shift from the Q16 fraction to Q31.
        const WEIGHT_SHIFT: u32 = 31 - BAND_BITS;
        for (index, source) in (0_i32..).zip(&mut self.sources) {
            let position = (index << BAND_BITS).saturating_sub(self.shift);
            let upper_weight = (position & FRACTION_MASK) << WEIGHT_SHIFT;
            *source = Source {
                lower: position >> BAND_BITS,
                lower_weight: i32::MAX.wrapping_sub(upper_weight),
                upper_weight,
            };
        }
    }

    /// The formant shift controller's value, as bands to shift by, Q16.
    fn shift_of(&self, value: u8) -> i32 {
        let per_octave = LAYOUTS.get(self.layout).map_or(0, |layout| layout.bands_per_octave);
        i32::from(value).wrapping_sub(i32::from(FORMANT_CENTRE)).saturating_mul(per_octave) >> FORMANT_SHIFT_BITS
    }

    /// The analysis band `index`'s level, or zero outside the bands.
    fn level_at(levels: &[i32], index: i32) -> i32 {
        usize::try_from(index).ok().and_then(|index| levels.get(index)).copied().unwrap_or(0)
    }

    /// The update every [`CONTROL_INTERVAL`] samples: the unvoiced measure
    /// (section 6), and the sensitivity and formant shift a step nearer
    /// their settings.
    fn update(&mut self) {
        self.unvoiced_now = self.unvoiced;
        if !self.frozen {
            let raw = self.unvoiced_raw();
            let keep = if raw > self.unvoiced { UNVOICED_RISE_KEEP } else { UNVOICED_FALL_KEEP };
            self.unvoiced = raw.wrapping_add(kept(self.unvoiced.wrapping_sub(raw), keep));
        }
        self.unvoiced_step = self.unvoiced.wrapping_sub(self.unvoiced_now) >> CONTROL_SHIFT;
        self.sensitivity = smoothed(self.sensitivity, self.sensitivity_wanted);
        let shift = smoothed(self.shift, self.shift_wanted);
        if shift != self.shift {
            self.shift = shift;
            self.set_sources();
        }
    }

    /// The unvoiced measure of the levels as they stand, before smoothing:
    /// q = H ÷ (H + L), then (q − 0.4) ÷ 0.2 held to 0 and 1, and 0 below
    /// the gate (section 6).
    fn unvoiced_raw(&self) -> i32 {
        let Some(layout) = LAYOUTS.get(self.layout) else { return 0 };
        let levels = self.levels();
        let sum = |levels: &[i32]| levels.iter().map(|&level| u64::from(level.unsigned_abs())).sum::<u64>();
        let low = sum(levels.get(..layout.low_bands).unwrap_or_default());
        let high = sum(levels.get(layout.high_first..).unwrap_or_default());
        let total = low.saturating_add(high);
        if total == 0 || total < u64::from(self.gate.unsigned_abs()) {
            return 0;
        }
        // Both brought within a word, keeping their ratio.
        let shift = u64::BITS.saturating_sub(total.leading_zeros()).saturating_sub(u32::BITS);
        let narrow = |value: u64| u32::try_from(value >> shift).unwrap_or(u32::MAX);
        let share = (ratio(narrow(high), narrow(total)) >> Q32_TO_Q28).cast_signed();
        let past = share.saturating_sub(UNVOICED_FROM).clamp(0, UNVOICED_SPAN);
        (ratio(past.cast_unsigned(), UNVOICED_SPAN.cast_unsigned()) >> Q32_TO_Q28).cast_signed()
    }

    /// The kernel's own fade's gain for the next sample.
    fn next_fade(&mut self) -> i32 {
        match self.fade {
            Fade::Steady => {}
            Fade::Out => {
                self.fade_gain = self.fade_gain.saturating_sub(FADE_STEP).max(0);
                if self.fade_gain == 0 {
                    if let Some(layout) = self.pending.take() {
                        self.set_layout(layout);
                    }
                    self.fade = Fade::In;
                }
            }
            Fade::In => {
                self.fade_gain = self.fade_gain.saturating_add(FADE_STEP).min(ONE_Q28);
                if self.fade_gain == ONE_Q28 {
                    self.fade = Fade::Steady;
                }
            }
        }
        self.fade_gain
    }

    /// A change of the band count: at once before the kernel sounds or
    /// while it is idle, otherwise behind the fade.
    fn change_layout(&mut self, layout: usize) {
        if layout == self.layout && self.pending.is_none() {
            return;
        }
        if !self.sounding || self.is_idle() {
            self.pending = None;
            self.set_layout(layout);
        } else {
            self.pending = Some(layout);
            if self.fade == Fade::Steady {
                self.fade = Fade::Out;
            }
        }
    }

    /// The shift set where its controller asks, at once.
    fn set_shift_now(&mut self) {
        self.shift = self.shift_wanted;
        self.set_sources();
    }
}

/// `now` a sixteenth of the way to `wanted`, and there once the step is
/// less than a unit.
fn smoothed(now: i32, wanted: i32) -> i32 {
    let step = wanted.saturating_sub(now) >> SMOOTH_SHIFT;
    if step == 0 { wanted } else { now.saturating_add(step) }
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Kernel for bandvocoder<C, W> {
    type Cells = C;
    type Words = W;
    type Setup = ();

    fn setup(_setup: &mut (), _controller: u8, _value: u8) {}

    fn storage(_setup: &()) -> Storage {
        Storage::NONE
    }

    fn new(_setup: &(), mut cells: C, mut words: W) -> Option<Self> {
        if !cells.as_mut().is_empty() || !words.as_mut().is_empty() {
            return None;
        }
        let mut vocoder = Self {
            cells,
            words,
            layout: layout_of(defaults::BANDS),
            pending: None,
            analysis: core::array::from_fn(|_| BandPass::default()),
            synthesis: core::array::from_fn(|_| BandPass::default()),
            followers: [Follower::default(); MOST_BANDS],
            keeps: [Keeps::default(); MOST_BANDS],
            levels: [0; MOST_BANDS],
            sources: [Source::default(); MOST_BANDS],
            modulator: None,
            carrier_channel: None,
            release: defaults::RELEASE,
            attack: defaults::ATTACK,
            frozen: false,
            gate: 0,
            formant: defaults::FORMANT_SHIFT,
            shift: 0,
            shift_wanted: 0,
            sensitivity: 0,
            sensitivity_wanted: 0,
            sibilance_wanted: 0,
            sibilance: VolumeGain::at(0),
            air_wanted: 0,
            air: VolumeGain::at(0),
            unvoiced: 0,
            unvoiced_now: 0,
            unvoiced_step: 0,
            until_update: CONTROL_INTERVAL,
            noise: Noise::new(SIBILANCE_SEED),
            air_filter: StateVariable::new(),
            carrier: Carrier::new(),
            fade: Fade::Steady,
            fade_gain: ONE_Q28,
            modulator_quiet: u32::MAX,
            carrier_quiet: u32::MAX,
            modulator_longest: 0,
            levels_clear: true,
            synthesis_clear: true,
            sounding: false,
        };
        vocoder.air_filter.set(AIR_STEP, AIR_DAMPING);
        for (controller, value) in [
            (MODULATOR, defaults::MODULATOR),
            (CARRIER, defaults::CARRIER),
            (RELEASE, defaults::RELEASE),
            (ATTACK, defaults::ATTACK),
            (FORMANT_SHIFT, defaults::FORMANT_SHIFT),
            (SENSITIVITY, defaults::SENSITIVITY),
            (SIBILANCE, defaults::SIBILANCE),
            (AIR, defaults::AIR),
            (GATE, defaults::GATE),
            (WAVEFORM, defaults::WAVEFORM),
            (DETUNE, defaults::DETUNE),
            (CARRIER_NOISE, defaults::CARRIER_NOISE),
        ] {
            let _ = vocoder.control(controller, value);
        }
        vocoder.set_layout(vocoder.layout);
        Some(vocoder)
    }

    fn control(&mut self, controller: u8, value: u8) -> Outcome {
        if value > DATA_MAX {
            return Outcome::PassedOver;
        }
        let channel = (usize::from(value) < CHANNELS).then_some(usize::from(value));
        let sounding = self.sounding;
        match controller {
            MODULATOR => self.modulator = channel,
            CARRIER => self.carrier_channel = channel,
            BANDS => self.change_layout(layout_of(value)),
            RELEASE if value == FREEZE => self.frozen = true,
            RELEASE => {
                self.release = value;
                if self.frozen {
                    // The levels held now fall from where they stand, by
                    // the release, before the silent modulator empties them.
                    self.frozen = false;
                    self.modulator_quiet = 0;
                    self.levels_clear = false;
                }
                self.set_followers();
            }
            ATTACK => {
                self.attack = value;
                self.set_followers();
            }
            FORMANT_SHIFT => {
                self.formant = value;
                self.shift_wanted = self.shift_of(value);
                if !sounding {
                    self.set_shift_now();
                }
            }
            SENSITIVITY => {
                self.sensitivity_wanted = SENSITIVITY_Q24.get(usize::from(value)).copied().unwrap_or(0);
                if !sounding {
                    self.sensitivity = self.sensitivity_wanted;
                }
            }
            SIBILANCE => {
                self.sibilance_wanted = wanted(value);
                if !sounding {
                    self.sibilance = VolumeGain::at(self.sibilance_wanted);
                }
            }
            AIR => {
                self.air_wanted = wanted(value);
                if !sounding {
                    self.air = VolumeGain::at(self.air_wanted);
                }
            }
            GATE => self.gate = GATE_Q28.get(usize::from(value)).copied().unwrap_or(0),
            WAVEFORM => self.carrier.set_pulse(value >= PULSE_FROM),
            DETUNE => self.carrier.set_detune(value),
            CARRIER_NOISE => self.carrier.set_noise(value, sounding),
            controller::SUSTAIN => self.carrier.sustain(value >= PEDAL_DOWN_FROM),
            _ => return Outcome::PassedOver,
        }
        Outcome::Applied
    }

    fn note(&mut self, message: ChannelMessage) -> Outcome {
        let kind = message.kind();
        if kind == status::PITCH_BEND {
            self.carrier.bend(message.bend());
            return Outcome::Applied;
        }
        // With a channel as carrier, notes are passed over (section 2).
        if self.carrier_channel().is_some() {
            return Outcome::PassedOver;
        }
        match kind {
            status::NOTE_ON if message.data2 > 0 => self.carrier.key_down(message.data1),
            status::NOTE_ON | status::NOTE_OFF => self.carrier.key_up(message.data1),
            _ => return Outcome::PassedOver,
        }
        Outcome::Applied
    }

    fn process(&mut self, inputs: &Inputs<'_>, out: &mut [i32]) {
        self.sounding = true;
        let length = out.len().min(inputs.len());
        let modulator = self.modulator.map_or(&[][..], |channel| inputs.channel(channel));
        let carrier_channel = self.carrier_channel().map_or(&[][..], |channel| inputs.channel(channel));
        let mut own = [0_i32; PULLED_BLOCK_SAMPLES];
        let own = own.get_mut(..length).unwrap_or_default();
        self.carrier.render(own);
        let (mut modulator_sounded, mut carrier_sounded) = (false, false);
        for (sample, place) in out.iter_mut().take(length).enumerate() {
            let input = held(modulator.get(sample).copied().unwrap_or(0));
            modulator_sounded |= input != 0;
            let bands = self.bands();

            // Analysis and followers: the levels (stages 2 to 4). Each step
            // runs across every band before the next starts, so that the
            // bands' independent products overlap; band by band, each
            // band's chain of products waits on itself, which measured a
            // third slower on oldvga.
            let mut stage = [0_i32; MOST_BANDS];
            for (band, place) in self.analysis.iter_mut().zip(&mut stage).take(bands) {
                *place = band.first(input);
            }
            for (band, place) in self.analysis.iter_mut().zip(&mut stage).take(bands) {
                *place = band.second(*place);
            }
            if !self.frozen {
                let gate = self.gate;
                for ((follower, keeps), (level, &band)) in
                    self.followers.iter_mut().zip(&self.keeps).zip(self.levels.iter_mut().zip(&stage)).take(bands)
                {
                    let followed = follower.tick(rectified(band, keeps.rectifier), keeps);
                    // Gated by a mask: a level near the gate crosses it at
                    // random.
                    *level = followed & !select_mask(followed < gate);
                }
            }

            // The unvoiced measure, spread over the samples between
            // updates; sibilance and air by it (stages 6, 7 and 11).
            self.unvoiced_now = self.unvoiced_now.saturating_add(self.unvoiced_step).max(0);
            let sibilance = amplify_toward_zero(self.unvoiced_now, self.sibilance.towards(self.sibilance_wanted));
            let air = amplify_toward_zero(self.unvoiced_now, self.air.towards(self.air_wanted));
            let hiss = amplify_toward_zero(self.noise.tick() >> NOISE_SHIFT, sibilance);
            let top = amplify_toward_zero(self.air_filter.tick(input).high, air);
            let carrier = carrier_channel
                .get(sample)
                .copied()
                .unwrap_or(0)
                .saturating_add(own.get(sample).copied().unwrap_or(0))
                .saturating_add(hiss);
            let carrier = held(carrier);
            carrier_sounded |= carrier != 0;

            // Synthesis, band gains and the sum with alternate signs
            // (stages 5, 8, 9 and 10).
            for (band, place) in self.synthesis.iter_mut().zip(&mut stage).take(bands) {
                *place = band.first(carrier);
            }
            for (band, place) in self.synthesis.iter_mut().zip(&mut stage).take(bands) {
                *place = band.second(*place);
            }
            let sensitivity = self.sensitivity;
            let mut sum = 0_i32;
            let levels = self.levels.get(..bands).unwrap_or_default();
            if self.shift == 0 {
                for (index, (&tone, &level)) in stage.iter().zip(levels).enumerate() {
                    let band = banded(tone, sensitised(level, sensitivity));
                    sum = if index & 1 == 0 { sum.saturating_add(band) } else { sum.saturating_sub(band) };
                }
            } else {
                for (index, (&tone, source)) in stage.iter().zip(&self.sources).take(bands).enumerate() {
                    let level = scale(Self::level_at(levels, source.lower), source.lower_weight).saturating_add(scale(
                        Self::level_at(levels, source.lower.saturating_add(1)),
                        source.upper_weight,
                    ));
                    let band = banded(tone, sensitised(level, sensitivity));
                    sum = if index & 1 == 0 { sum.saturating_add(band) } else { sum.saturating_sub(band) };
                }
            }
            let fade = self.next_fade();
            *place = amplify_toward_zero(limit(sum.saturating_add(top)), fade);

            self.until_update = self.until_update.saturating_sub(1);
            if self.until_update == 0 {
                self.until_update = CONTROL_INTERVAL;
                self.update();
            }
        }

        // The idle test (section 10): a modulator silent for twenty release
        // times has left its levels at zero, or within a few units of it
        // where the gate is off, and they are made exactly zero; a carrier
        // silent while the synthesis bank rings down leaves that bank
        // empty.
        let samples = u32::try_from(length).unwrap_or(u32::MAX);
        self.modulator_quiet = if modulator_sounded { 0 } else { self.modulator_quiet.saturating_add(samples) };
        self.carrier_quiet = if carrier_sounded { 0 } else { self.carrier_quiet.saturating_add(samples) };
        if modulator_sounded {
            self.levels_clear = false;
        } else if !self.frozen && !self.levels_clear && self.modulator_quiet > self.modulator_longest {
            self.empty_levels();
        }
        let ring = LAYOUTS.get(self.layout).map_or(0, |layout| layout.ring_samples);
        if carrier_sounded {
            self.synthesis_clear = false;
        } else if !self.synthesis_clear && self.carrier_quiet > ring {
            self.empty_synthesis();
        }
    }

    fn reads(&self) -> u8 {
        let bit = |channel: Option<usize>| channel.map_or(0, |channel| 1_u8.checked_shl(channel as u32).unwrap_or(0));
        bit(self.modulator) | bit(self.carrier_channel())
    }

    fn is_idle(&self) -> bool {
        self.carrier.is_silent()
            && self.synthesis_clear
            && (self.levels_clear || self.frozen)
            && self.fade == Fade::Steady
            && self.pending.is_none()
    }

    fn tail(&self) -> Option<u32> {
        // Frozen, the levels hold whatever the modulator does: the author's
        // choice (section 10).
        if self.frozen { None } else { Some(self.modulator_longest.saturating_add(IDLE_TEST_LATENESS)) }
    }

    fn clear(&mut self) {
        self.cells.as_mut().fill(0);
        self.words.as_mut().fill(0);
        self.empty_levels();
        self.empty_synthesis();
        self.carrier.silence();
        self.modulator_quiet = u32::MAX;
        self.carrier_quiet = u32::MAX;
    }

    fn reset_controllers(&mut self) {
        self.carrier.bend(crate::midi::PITCH_BEND_CENTRE);
        self.carrier.sustain(false);
    }

    fn notes_off(&mut self) {
        self.carrier.all_keys_up();
    }

    fn meter(&self) -> Meter {
        self.carrier.meter()
    }
}

impl<C, W> bandvocoder<C, W> {
    /// The carrier's audio channel: the one controller 103 names, unless it
    /// is the modulator's, which is taken as the own carrier.
    fn carrier_channel(&self) -> Option<usize> {
        self.carrier_channel.filter(|&channel| Some(channel) != self.modulator)
    }
}
