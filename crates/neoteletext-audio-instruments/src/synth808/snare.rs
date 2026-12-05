//! The snare drum (specification section 5; validation `snare/`).
//!
//! Two bridged-T resonators on IC14, "for fundamental waveforms and
//! harmonic waveforms", each struck through its own input network; SD
//! TONE's wiper mixes them; the snappy envelope (SNAPPY's wiper into the
//! follower Q47, charging C51) opens the noise VCA Q48, whose output
//! passes a Sallen-Key high-pass; the mixer `IC13a` sums the two with SD
//! LEVEL in its feedback.
//!
//! The drawn part values are taken, as the specification's open question
//! 3 directs: they reproduce the service notes' table; the "PORTION
//! CHANGED" values are kept as [`CHANGED_LOW`] and [`CHANGED_HIGH`] and
//! not used.

use crate::analog::filter::{OnePole, StateVariable};

use super::law::{self, Pulse, RAIL, SoftClip, Taper, VOLT, attenuate, gain, millivolts, mul_volts, ratio_q24};
use super::resonator::{Coefficients, Parts, Resonator};

/// The low resonator, `IC14a`: C58 and C59 .027 µF, R197 820 kΩ, R196
/// 680 Ω; 249.6 Hz, 51 ms to a tenth (validation: 248.6 Hz, 53 ms).
///
/// Source: specification section 5 (drawn values).
const LOW: Parts =
    Parts { input_side: 27_000, output_side: 27_000, across: 820_000, centre: 680, returned: 0, return_gain: 0 };
/// The high resonator, `IC14b`: C60 and C61 .0068 µF, R198 1 MΩ, R195
/// 2.2 kΩ; 499 Hz, 15.7 ms to a tenth (validation: 499.1 Hz, 17 ms).
///
/// Source: specification section 5 (drawn values).
const HIGH: Parts =
    Parts { input_side: 6_800, output_side: 6_800, across: 1_000_000, centre: 2_200, returned: 0, return_gain: 0 };
/// The "PORTION CHANGED" low resonator: C58 .056 µF (173 Hz in the
/// validation). Not used: the drawn values are the default.
///
/// Source: specification section 5, "PORTION CHANGED" box (SN page 9).
#[expect(
    dead_code,
    reason = "the brief keeps the changed part values documented beside the drawn ones, which are the default"
)]
pub const CHANGED_LOW: Parts = Parts { input_side: 56_000, ..LOW };
/// The "PORTION CHANGED" high resonator: C61 .015 µF (335 Hz in the
/// validation), with R191 10 kΩ in its input divider. Not used.
///
/// Source: specification section 5, "PORTION CHANGED" box.
#[expect(
    dead_code,
    reason = "the brief keeps the changed part values documented beside the drawn ones, which are the default"
)]
pub const CHANGED_HIGH: Parts = Parts { output_side: 15_000, ..HIGH };

/// The low resonator's input: C57 .0068 µF ‖ R189 100 kΩ into R190 680 Ω,
/// a share R190 / (R189 + R190) at rest and one at the edges, the edge's
/// time constant (R189 ‖ R190) C57 = 4.6 µs.
///
/// Source: specification section 5.
const LOW_REST: i32 = ((680_i64 << 30) / (680 + 100_000)) as i32;
/// The low resonator's excitation as it reaches it, Q24: own calibration
/// to validation `snare/results/transient-summary.csv`, `low_pp_v`
/// 2.93 V, the low resonator's largest cycle at 4 V (TODO-7783 item 7;
/// the network alone gives 3.15).
const LOW_TRIM: i32 = ratio_q24(932, 1_000);
/// See [`LOW_REST`]: R189 ‖ R190 in ohms.
const LOW_EDGE_OHMS: u32 = 675;
/// See [`LOW_REST`]: C57 in picofarads.
const LOW_EDGE_PICOFARADS: u32 = 6_800;
/// The high resonator's input: the divider R191 8.2 kΩ over R192 220 Ω.
///
/// Source: specification section 5; times 0.928, own calibration to
/// validation `snare/results/transient-summary.csv`, `high_pp_v` 6.15 V,
/// the high resonator's largest cycle at 4 V (TODO-7783 item 7).
const HIGH_SHARE: i32 = ((220_i64 << 30) / (8_200 + 220) * 928 / 1_000) as i32;

/// SD TONE: VR8 100 kΩ ("B") with the low resonator at its end and the
/// high one through R200 47 kΩ at the other, its wiper loaded by R204
/// 100 kΩ into the mixer's virtual ground. The wiper stands at each
/// source's conductance to it over the sum of all three.
///
/// Source: specification section 5 (VR8, R200, R204).
const TONE_POT: i64 = 100_000;
/// See [`TONE_POT`].
const R200: i64 = 47_000;
/// See [`TONE_POT`].
const R204: i64 = 100_000;
/// The mixer's gain from the tone wiper to the output at SD LEVEL full,
/// Q24: R210 ‖ VR7 over R204, 0.825. The mixer inverts.
///
/// Source: specification section 5 (R210 470 kΩ, VR7 100 kΩ, R204
/// 100 kΩ); validation `snare/sd.cir`'s waveforms at 4 V fit the output
/// as -0.200 and -0.421 of the two resonators at SD TONE full and -0.402
/// and -0.210 at its middle, the wiper's shares times 0.825.
const LOW_TO_OUTPUT: i32 = ratio_q24(825, 1_000);

/// The snappy envelope: Q47 follows SNAPPY's share of the trigger and
/// charges C51; the noise VCA Q48 passes nothing until it stands
/// [`SNAPPY_THRESHOLD`] up, and the envelope falls to a tenth in 49.5 ms
/// (validation: 47 to 52 ms): a time constant of 21.5 ms.
///
/// Source: validation `snare/results/noise-summary.csv` (decay to a tenth
/// 47 to 52 ms; the noise's RMS 98 and 260 mV at SNAPPY 0.5 and 1 at
/// 4 V, which a threshold of 0.79 V on SNAPPY's share of the trigger
/// gives).
const SNAPPY_MICROSECONDS: u32 = 21_500;
/// See [`SNAPPY_MICROSECONDS`].
const SNAPPY_THRESHOLD: i32 = millivolts(790);
/// The noise VCA's gain per volt of envelope above the threshold, Q24:
/// the white noise's 130 mV RMS becomes 260 mV RMS past the high-pass at
/// SNAPPY 1 and a 4 V trigger, 3.21 V above it.
///
/// Source: validation `snare/results/noise-summary.csv` (260 mV), as
/// above; own calibration of the gain to it.
const SNAPPY_GAIN: i32 = ratio_q24(570, 1_000);

/// The noise high-pass: C66 and C67 .0018 µF, R201 22 kΩ and R202 47 kΩ,
/// the follower Q49: 2.75 kHz, Q ½√(R202 / R201) = 0.73.
///
/// Source: specification section 5 (computed there; validation 2.71 kHz).
const NOISE_CORNER_MILLIHERTZ: u32 = 2_750_000;
/// See [`NOISE_CORNER_MILLIHERTZ`]: Q 0.73.
const NOISE_DAMPING: i32 = law::damping(73);
/// The noise's coupling into the mixer: C69 .01 µF into R205 27 kΩ.
///
/// Source: specification section 5.
const NOISE_COUPLING: (u32, u32) = (27_000, 10_000);
/// The mixer's gain from the noise, against its gain from the tone wiper:
/// R204 100 kΩ over R205 27 kΩ, times the low resonator's
/// [`LOW_TO_OUTPUT`].
///
/// Source: specification section 5 (R204, R205); the validation's mixer
/// gain as above.
const NOISE_TO_OUTPUT: i32 = ratio_q24(825 * 100, 1_000 * 27);

/// The mixer's swing.
const OUTPUT_CLIP: SoftClip = SoftClip::new(RAIL);

/// SD LEVEL: VR7 100 kΩ ("A") in the mixer's feedback, in parallel with
/// R210 470 kΩ.
///
/// Source: specification section 5.
const LEVEL_FIXED: u32 = 470_000;
/// See [`LEVEL_FIXED`].
const LEVEL_POT: u32 = 100_000;

/// The settings the panel gives the snare.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// SD TONE's wiper's shares of the low and the high resonator, Q30.
    tone: (i32, i32),
    /// SNAPPY's share of the trigger, Q30.
    snappy: i32,
    /// SD LEVEL's gain, Q30.
    level: i32,
}

impl Settings {
    /// From the knobs' bytes.
    #[must_use]
    pub fn new(level: u8, tone: u8, snappy: u8) -> Self {
        Self {
            tone: wiper(law::share(Taper::B, tone)),
            snappy: law::share(Taper::B, snappy),
            level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, level)),
        }
    }
}

/// The wiper's shares of the two resonators at SD TONE's `share` of its
/// track from the low end, Q30.
fn wiper(share: i32) -> (i32, i32) {
    let from_low = TONE_POT.saturating_mul(i64::from(share)) >> 30;
    if from_low <= 0 {
        return (law::ONE_Q30, 0);
    }
    let from_high = TONE_POT.saturating_sub(from_low).saturating_add(R200);
    // Conductances in units of 2^-40 siemens.
    let conductance = |ohms: i64| (1_i64 << 40).checked_div(ohms).unwrap_or(0);
    let (low, high, load) = (conductance(from_low), conductance(from_high), conductance(R204));
    let total = low.saturating_add(high).saturating_add(load);
    let share_of = |part: i64| i32::try_from((part << 30).checked_div(total).unwrap_or(0)).unwrap_or(0);
    (share_of(low), share_of(high))
}

/// The resonators' loops, worked out by the compiler.
const LOW_LOOP: Coefficients = Coefficients::of(&LOW);
/// See [`LOW_LOOP`].
const HIGH_LOOP: Coefficients = Coefficients::of(&HIGH);

/// The snare drum.
#[derive(Clone, Debug)]
pub struct Snare {
    pulse: Pulse,
    low_edge: OnePole,
    low: Resonator,
    high: Resonator,
    envelope: law::Discharge,
    noise_filter: StateVariable,
    coupling: OnePole,
}

/// Below this the voice is at rest: 2 µV.
const QUIET: i32 = VOLT >> 19;
/// The snappy envelope's fall each sample.
const SNAPPY_FALL: i32 = law::fall(SNAPPY_MICROSECONDS);

impl Snare {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let mut low_edge = OnePole::new();
        low_edge.set_cutoff(law::corner(LOW_EDGE_OHMS, LOW_EDGE_PICOFARADS));
        let mut noise_filter = StateVariable::new();
        noise_filter.set(law::step(NOISE_CORNER_MILLIHERTZ), NOISE_DAMPING);
        let mut coupling = OnePole::new();
        coupling.set_cutoff(law::corner(NOISE_COUPLING.0, NOISE_COUPLING.1));
        Self {
            pulse: Pulse::new(),
            low_edge,
            low: Resonator::new(),
            high: Resonator::new(),
            envelope: law::Discharge::new(),
            noise_filter,
            coupling,
        }
    }

    /// Struck by a trigger of `millivolts`, with `settings`.
    pub fn strike(&mut self, millivolts_level: i32, settings: &Settings) {
        let trigger = millivolts(millivolts_level);
        self.pulse.start(trigger);
        self.envelope.charge(attenuate(trigger, settings.snappy).saturating_sub(SNAPPY_THRESHOLD));
    }

    /// One sample of the voice's output, given the white noise `white`.
    #[inline]
    pub fn tick(&mut self, settings: &Settings, white: i32) -> i32 {
        let trigger = self.pulse.tick();
        let low_in = gain(
            attenuate(trigger, LOW_REST)
                .saturating_add(attenuate(self.low_edge.high_pass(trigger), law::ONE_Q30 - LOW_REST)),
            LOW_TRIM,
        );
        let high_in = attenuate(trigger, HIGH_SHARE);
        let low = low_in.saturating_add(self.low.tick(low_in, &LOW_LOOP, LOW_LOOP.low, RAIL)).clamp(-RAIL, RAIL);
        let high = high_in.saturating_add(self.high.tick(high_in, &HIGH_LOOP, HIGH_LOOP.low, RAIL)).clamp(-RAIL, RAIL);
        let (low_share, high_share) = settings.tone;
        let tones = gain(attenuate(low, low_share).saturating_add(attenuate(high, high_share)), LOW_TO_OUTPUT);
        let envelope = self.envelope.tick(SNAPPY_FALL).max(0);
        let vca = gain(mul_volts(white, envelope), SNAPPY_GAIN);
        let noise = self.coupling.high_pass(self.noise_filter.tick(vca).high);
        let mixed = tones.saturating_add(gain(noise, NOISE_TO_OUTPUT));
        // `IC13a` sums into its inverting input.
        attenuate(OUTPUT_CLIP.apply(mixed.saturating_neg()), settings.level)
    }

    /// Whether nothing sounds or is on its way.
    #[must_use]
    pub fn idle(&self) -> bool {
        !self.pulse.high() && self.low.quiet(QUIET) && self.high.quiet(QUIET) && self.envelope.value < QUIET
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

impl Default for Snare {
    fn default() -> Self {
        Self::new()
    }
}
