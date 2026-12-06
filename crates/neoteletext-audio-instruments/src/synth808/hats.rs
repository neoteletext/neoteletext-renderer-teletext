//! The open and closed hi-hats (specification section 11; validation
//! `hi-hats/`).
//!
//! Both take band 2 of the metal source, each through its own swing-type
//! amplifier (Q27 for the open hat, Q30 for the closed), high-pass and
//! half of the buffer IC7. The open hat's envelope C62 is charged by the
//! trigger and falls slowly through R139 until the decay timer C60, which
//! the trigger empties and OH DECAY charges, turns Q22 on to discharge it
//! through R134 100 kΩ. The closed hat's envelope C63 turns Q23 on through
//! R173, which discharges C62 through the same R134: a closed hat cuts an
//! open hat as a fade with a time constant of 47 ms, not at once.

use crate::analog::filter::{OnePole, StateVariable};
use crate::analog::fixed::{self, accumulate, mul_high};

use super::law::{self, Discharge, RAIL, SoftClip, Taper, VOLT, attenuate, gain, millivolts, ratio_q24, swing};
use super::metal::Metal;

/// The open hat's envelope C62 is charged to the voicing board's trigger
/// less 0.53 V (6.25 V at 6.78 V, 13.5 V at 14.05 V).
///
/// Source: validation `hi-hats/results/transient-summary.csv`
/// (`envelope_peak_v` 6.248 to 6.250 and 13.499).
const OPEN_DROP: i32 = millivolts(530);
/// C62's own fall, through R139 1 MΩ and the buffer Q29: a time constant
/// of 436 ms (R139 × C62 alone is 470 ms).
///
/// Source: fitted to validation `hi-hats/results/envelope-oh_v4.3_decay0.5.csv`
/// (5.97 V at 20 ms to 3.02 V at 300 ms, before the timer acts).
const OPEN_FALL_MICROSECONDS: u32 = 436_000;
/// Q22's and Q23's discharge of C62 through R134 100 kΩ: 47 ms.
///
/// Source: specification section 11 (R134 100 kΩ, C62 0.47 µF);
/// validation `README.md` ("a time constant of 47 ms").
const CUT_MICROSECONDS: u32 = 47_000;
/// The decay timer C60 10 µF, which the trigger empties through Q21,
/// charges from the 15 V rail through R132 100 kΩ and OH DECAY's VR3 2 MΩ
/// ("B"): its rise each second, which is the rail's 14.5 V over (R132 +
/// VR3 k) C60.
///
/// Source: specification section 11 (R132, VR3, C60); the rise fitted to
/// validation `hi-hats/results/envelope-oh_v4.3_decay*.csv` (C60 rising
/// 14.5, 1.36 and 0.71 V a second at OH DECAY 0, 0.5 and 1: the ratios
/// of 100 kΩ, 1.1 MΩ and 2.1 MΩ).
const TIMER_VOLTS_MILLIVOLTS: i64 = 14_500;
/// See [`TIMER_VOLTS_MILLIVOLTS`].
const R132: i64 = 100_000;
/// See [`TIMER_VOLTS_MILLIVOLTS`].
const VR3: i64 = 2_000_000;
/// See [`TIMER_VOLTS_MILLIVOLTS`]: C60 in microfarads.
const C60_MICROFARADS: i64 = 10;
/// Where a transistor's base, fed from a capacitor through a resistor,
/// begins to discharge C62 and where it is fully on: Q22 from C60 through
/// R133, Q23 from C63 through R173.
///
/// Source: own fit to validation `hi-hats/results/envelope-oh_v4.3_decay*.csv`
/// and `envelope-choke_v4.3_decay1.csv`: C62 leaves its own fall when C60
/// has risen to 0.43 to 0.46 V, and stops being cut when C63 has fallen
/// to about 0.45 V; a straight line over 0.15 V is taken for the
/// transistors' turning on.
const TURN_ON: (i32, i32) = (millivolts(420), millivolts(570));
/// The open hat's amplifier is fed from C62 through the buffer Q29 and
/// D13, two junctions in series: the feed is `w ln(1 + e^((C62 - d) / w))`
/// of a drop `d` and a bend `w`, nothing far below the drop, C62 less the
/// drop far above it, and an exponential tail between. A hard drop left a
/// cut hat silent once C62 had fallen to it (1.2 V, 45 to 65 ms after the
/// closed hat), where the circuit's output fades on below it (TODO-7868;
/// synth808.md S808-11).
///
/// Source: own fit to the output against C62 of validation
/// `hi-hats/results/envelope-oh_v4.3_decay0.csv`, `decay0.5.csv`,
/// `decay1.csv` and `envelope-choke_v4.3_decay1.csv`, their 334 windows of
/// 0.8 mV and more. Alone, the curve fits best at a drop of 0.92 V and a
/// bend of 55 mV (a root mean square error of 0.15 in the logarithm; 0.30
/// at the values taken), but with this engine's hit, whose swing is scaled
/// once at the strike ([`OPEN_SWING`]), it holds the open hat at OH DECAY
/// full to a tenth for 0.615 s against the reference's 0.556 s. At 1.05 V
/// and 80 mV the open hat is a tenth in 0.090, 0.395 and 0.595 s at OH
/// DECAY 0, half and full (the reference's 0.088, 0.390 and 0.556 s), and
/// a hat cut 100 ms after it is struck (`envelope-choke_v4.3_decay1.csv`)
/// stands -25.6, -41.1, -44.6 and -53.9 dB 60, 80, 100 and 150 ms after
/// the closed hat, where the reference stands -25.0, -35.9, -42.6 and
/// -53.6 dB. The bend is about three thermal voltages over the two
/// junctions.
const OPEN_FEED_DROP: i32 = millivolts(1_050);
/// See [`OPEN_FEED_DROP`].
const OPEN_FEED_BEND: i32 = millivolts(80);
/// Beyond this many bends from the drop the feed is the straight line,
/// or nothing, to the last unit of [`VOLT`]: the tail `w e^-13` is below
/// one, as the bend in units is below e^13.
const OPEN_FEED_REACH: i32 = 13;
/// e^13, rounded down.
const E_TO_THE_REACH: i32 = 442_413;
const _: () = assert!(OPEN_FEED_BEND < E_TO_THE_REACH, "the tail beyond the reach is below a unit");
/// The feed is below [`QUIET`], 15 µV, this far under the drop: `w e^-9`
/// is 9.9 µV, and `w e^-8` 27 µV.
const OPEN_FEED_SILENT: i32 = OPEN_FEED_DROP.saturating_sub(OPEN_FEED_BEND.saturating_mul(9));
/// log₂ e = 1 / ln 2 = 1.442 695 040 888 963 4, in Q30.
const LOG2_E_Q30: i64 = 1_549_082_005;
/// ln 2 = 0.693 147 180 559 945 3, in Q31.
const LN2_Q31: i32 = 1_488_522_236;
const _: () = assert!(
    ((LOG2_E_Q30 * LN2_Q31 as i64) >> 31).abs_diff(1 << 30) <= 1,
    "log₂ e and ln 2 are each other's reciprocals"
);
/// `2⁴⁸ log₂ e / w`: [`mul_high`] of it and a distance `v` from the
/// drop, in [`VOLT`] units shifted up [`FEED_SHIFT`] places, is `v / w`
/// in powers of two (`v log₂ e / w`), with [`POWER_FRACTION_BITS`] bits
/// of fraction.
const FEED_POWERS: i32 = {
    let value = (LOG2_E_Q30 << 18) / OPEN_FEED_BEND as i64;
    assert!(value <= i32::MAX as i64, "the factor fits a word");
    value as i32
};
/// See [`FEED_POWERS`].
const FEED_SHIFT: u32 = 8;
/// See [`FEED_POWERS`]: the shift, and 48 less the product's 32.
const POWER_FRACTION_BITS: u32 = FEED_SHIFT + 16;
const _: () = assert!(
    (OPEN_FEED_BEND as i64 * OPEN_FEED_REACH as i64) << FEED_SHIFT <= i32::MAX as i64,
    "the reach, shifted, fits a word"
);
/// e^-x's Taylor series to its sixth power, by Horner's rule from the
/// last term: `1 / k` in Q30 for k from 6 down to 1. For x below ln 2 it
/// is within 2·10⁻⁵ of e^-x.
const EXPONENTIAL_TERMS: [i32; 6] =
    [law::ONE_Q30 / 6, law::ONE_Q30 / 5, law::ONE_Q30 / 4, law::ONE_Q30 / 3, law::ONE_Q30 / 2, law::ONE_Q30];
/// ln(1 + y) = 2 artanh(s) = 2 (s + s³/3 + s⁵/5 + …) for s = y / (2 + y),
/// to its ninth power, by Horner's rule from the last term: `1 / k` in
/// Q30 for k from 9 down to 1 by twos. For y up to one, s is up to a
/// third, and the sum is within 10⁻⁶.
const LOGARITHM_TERMS: [i32; 5] =
    [law::ONE_Q30 / 9, law::ONE_Q30 / 7, law::ONE_Q30 / 5, law::ONE_Q30 / 3, law::ONE_Q30];

/// What the open hat's amplifier is fed from C62: `w ln(1 + e^((C62 - d) / w))`
/// ([`OPEN_FEED_DROP`]), in [`VOLT`] units.
fn feed(c62: i32) -> i32 {
    let above = c62.saturating_sub(OPEN_FEED_DROP);
    let reach = OPEN_FEED_BEND.saturating_mul(OPEN_FEED_REACH);
    if above >= reach {
        return above;
    }
    if above <= reach.saturating_neg() {
        return 0;
    }
    // ln(1 + e^(-|v| / w)) is the tail either side: the feed is it below
    // the drop, and v plus it above.
    let powers = mul_high(above.unsigned_abs().cast_signed() << FEED_SHIFT, FEED_POWERS);
    let whole = powers >> POWER_FRACTION_BITS;
    let fraction = powers & ((1 << POWER_FRACTION_BITS) - 1);
    // 2^-fraction as e^-(fraction ln 2).
    let exponent = mul_high(fraction << (31 - POWER_FRACTION_BITS), LN2_Q31);
    let mut falling = law::ONE_Q30;
    for reciprocal in EXPONENTIAL_TERMS {
        falling = law::ONE_Q30.saturating_sub(attenuate(attenuate(falling, exponent), reciprocal));
    }
    let tail_exponential = falling.checked_shr(whole.cast_unsigned()).unwrap_or(0);
    // ln(1 + y) = 2 (s + s³/3 + s⁵/5 + …) for s = y / (2 + y).
    let argument = (fixed::ratio(
        tail_exponential.cast_unsigned(),
        law::ONE_Q30.cast_unsigned().saturating_mul(2).saturating_add(tail_exponential.cast_unsigned()),
    ) >> 2)
        .cast_signed();
    let square = attenuate(argument, argument);
    let mut series = 0;
    for reciprocal in LOGARITHM_TERMS {
        series = reciprocal.saturating_add(attenuate(series, square));
    }
    let tail = attenuate(OPEN_FEED_BEND, attenuate(argument, series).saturating_mul(2));
    above.max(0).saturating_add(tail)
}

/// The closed hat's envelope C63: charged to the voicing board's trigger
/// less 0.6 V (6.18 V at 6.78 V, 13.39 V at 14.04 V), falling fast with
/// a time constant of 19.2 ms but for [`CLOSED_TAIL`], which falls with
/// 438 ms.
///
/// Source: validation `hi-hats/results/transient-summary.csv`
/// (`envelope_peak_v` 6.180 and 13.394) and `envelope-ch_v4.3.csv` (2.40,
/// 1.03, 0.41, 0.25 and 0.20 V at 20, 40, 80, 160 and 260 ms), fitted.
const CLOSED_DROP: i32 = millivolts(600);
/// See [`CLOSED_DROP`].
const CLOSED_FAST_MICROSECONDS: u32 = 19_200;
/// See [`CLOSED_DROP`].
const CLOSED_SLOW_MICROSECONDS: u32 = 438_000;
/// See [`CLOSED_DROP`].
const CLOSED_TAIL: i32 = millivolts(360);
/// The closed hat's amplifier is fed from C63 through R142 and D14: one
/// drop.
///
/// Source: specification section 11.
const CLOSED_FEED_DROP: i32 = millivolts(600);

/// The high-passes: the open hat's, C66 and C68 .0015 µF, R147 2.7 kΩ
/// and R146 68 kΩ, 7.8 kHz, Q ½√(68 / 2.7) = 2.5; the closed hat's, C72
/// and C73 .001 µF, R153 2.7 kΩ and R155 68 kΩ, 11.7 kHz, Q 2.5; then
/// each output's coupling, C80 470 pF into R160 39 kΩ and C74 470 pF into
/// R162 33 kΩ.
///
/// Source: specification section 11 (parts and the computed corners).
const OPEN_HIGH_PASS: u32 = 7_800_000;
/// See [`OPEN_HIGH_PASS`].
const CLOSED_HIGH_PASS: u32 = 11_700_000;
/// See [`OPEN_HIGH_PASS`].
const HIGH_PASS_Q: i64 = 250;
/// See [`OPEN_HIGH_PASS`].
const OPEN_COUPLING: (u32, u32) = (39_000, 470);
/// See [`OPEN_HIGH_PASS`].
const CLOSED_COUPLING: (u32, u32) = (33_000, 470);
/// The buffer's gain from each, Q24.
///
/// Source: own calibration to validation `hi-hats/results/transient-summary.csv`
/// at 4.3 V, through [`feed`]: the open hat 4.23 Vpp at OH DECAY 0.5, the closed hat 3.2 Vpp,
/// with each amplifier's swing limited by [`OPEN_SWING`] and
/// [`CLOSED_SWING`].
const OPEN_GAIN: i32 = ratio_q24(596, 1_000);
/// See [`OPEN_GAIN`].
const CLOSED_GAIN: i32 = ratio_q24(968, 1_000);
/// How far each swing-type amplifier's swing follows its envelope. In
/// the circuit the swing does not grow in step with the envelope: an
/// accented hat (C62 at 13.5 V, C63 at 13.4 V) is only 1.88 and 1.60
/// times as high as an unaccented one (6.25 and 6.18 V), where a swing
/// equal to the envelope gives 2.44 and 2.29; and through the whole of
/// an accented closed hat its output stands lower than an unaccented
/// one's at the same C63 (1.54 against 1.80 V peak to peak at about
/// 4.1 V), so the limit is not a curve of the envelope alone. The
/// transistor, a 2SC945 whose collector the envelope feeds through R144
/// or R142 33 kΩ, is not solved ([`swing`]); each hit's swing is scaled
/// instead by `L tanh(top ÷ L) ÷ top` of the `top` it is struck to,
/// which leaves the decay's shape as the envelope gives it.
///
/// Source: own calibration to validation `hi-hats/results/transient-summary.csv`:
/// `L` solves the accented to unaccented ratio of `output_pp_max_v`,
/// 7.943 ÷ 4.227 for the open hat (OH DECAY 0.5), with the envelope
/// peaks above through [`feed`], and 5.118 ÷ 3.205 for the closed hat.
const OPEN_SWING: SoftClip = SoftClip::new(millivolts(11_973));
/// See [`OPEN_SWING`].
const CLOSED_SWING: SoftClip = SoftClip::new(millivolts(8_784));

/// A hit's share of its swing (Q30): `curve(top) ÷ top`, one for a top
/// of nothing.
fn swing_share(curve: &SoftClip, top: i32) -> i32 {
    if top <= 0 {
        return law::ONE_Q30;
    }
    let share = (i64::from(curve.apply(top)) << 30).checked_div(i64::from(top)).unwrap_or(0);
    i32::try_from(share).unwrap_or(law::ONE_Q30).clamp(0, law::ONE_Q30)
}

/// The buffer's swing.
const OUTPUT_CLIP: SoftClip = SoftClip::new(RAIL);

/// OH LEVEL and CH LEVEL: VR7 and VR8 100 kΩ ("A") in the buffer's
/// feedback, each in parallel with 470 kΩ (R159, R161).
///
/// Source: specification section 11.
const LEVEL_FIXED: u32 = 470_000;
/// See [`LEVEL_FIXED`].
const LEVEL_POT: u32 = 100_000;

/// The settings the panel gives the hats.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// The timer's rise each sample, in volts.
    timer_rise: i32,
    open_level: i32,
    closed_level: i32,
}

impl Settings {
    /// From the knobs' bytes.
    #[must_use]
    pub fn new(open_level: u8, open_decay: u8, closed_level: u8) -> Self {
        let decay = i64::from(law::share(Taper::B, open_decay));
        let ohms = R132.saturating_add(VR3.saturating_mul(decay) >> 30);
        // Volts a second over (R C), then a sample's share of it.
        let per_second = (TIMER_VOLTS_MILLIVOLTS.saturating_mul(i64::from(VOLT)) / 1_000)
            .saturating_mul(1_000_000)
            .checked_div(ohms.saturating_mul(C60_MICROFARADS))
            .unwrap_or(0);
        Self {
            timer_rise: i32::try_from(per_second.checked_div(i64::from(law::RATE)).unwrap_or(0)).unwrap_or(0),
            open_level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, open_level)),
            closed_level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, closed_level)),
        }
    }
}

/// How far a transistor fed from `level` is on, Q30.
fn turned_on(level: i32) -> i32 {
    let (from, to) = TURN_ON;
    let part = i64::from(level.saturating_sub(from).clamp(0, to.saturating_sub(from)));
    i32::try_from((part << 30).checked_div(i64::from(to.saturating_sub(from))).unwrap_or(0)).unwrap_or(law::ONE_Q30)
}

/// The open hat.
#[derive(Clone, Debug)]
pub struct OpenHat {
    c62: i32,
    /// The last hit's share of its swing, Q30 ([`OPEN_SWING`]).
    swing: i32,
    fractions: [u32; 2],
    timer: i32,
    high_pass: StateVariable,
    coupling: OnePole,
}

/// The closed hat.
#[derive(Clone, Debug)]
pub struct ClosedHat {
    /// The last hit's share of its swing, Q30 ([`CLOSED_SWING`]).
    swing: i32,
    fast: Discharge,
    slow: Discharge,
    high_pass: StateVariable,
    coupling: OnePole,
}

/// Below this a hat is at rest.
const QUIET: i32 = VOLT >> 16;
/// The falls each sample.
const OPEN_FALL: i32 = law::fall(OPEN_FALL_MICROSECONDS);
/// See [`OPEN_FALL`].
const CUT_FALL: i32 = law::fall(CUT_MICROSECONDS);
/// See [`OPEN_FALL`].
const CLOSED_FAST: i32 = law::fall(CLOSED_FAST_MICROSECONDS);
/// See [`OPEN_FALL`].
const CLOSED_SLOW: i32 = law::fall(CLOSED_SLOW_MICROSECONDS);
/// The timer's ceiling: where Q22 is fully on and more changes nothing.
const TIMER_CEILING: i32 = TURN_ON.1;

/// A hat's high-pass and coupling.
fn filters(millihertz: u32, coupling: (u32, u32)) -> (StateVariable, OnePole) {
    let mut high_pass = StateVariable::new();
    high_pass.set(law::step(millihertz), law::damping(HIGH_PASS_Q));
    let mut pole = OnePole::new();
    pole.set_cutoff(law::corner(coupling.0, coupling.1));
    (high_pass, pole)
}

impl Default for OpenHat {
    fn default() -> Self {
        Self::new()
    }
}

impl OpenHat {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let (high_pass, coupling) = filters(OPEN_HIGH_PASS, OPEN_COUPLING);
        Self { c62: 0, swing: law::ONE_Q30, fractions: [0; 2], timer: TIMER_CEILING, high_pass, coupling }
    }

    /// Struck by a voicing board trigger of `millivolts`: C62 charged, the
    /// timer emptied.
    pub fn strike(&mut self, millivolts_level: i32) {
        let peak = millivolts(millivolts_level).saturating_sub(OPEN_DROP);
        self.c62 = self.c62.max(peak);
        self.swing = swing_share(&OPEN_SWING, feed(peak));
        self.timer = 0;
    }

    /// One sample of the voice's output, with the closed hat's envelope
    /// `closed`, which cuts it.
    #[inline]
    pub fn tick(&mut self, settings: &Settings, metal: &Metal, closed: i32) -> i32 {
        self.timer = self.timer.saturating_add(settings.timer_rise).min(TIMER_CEILING);
        // Both transistors discharge C62 through the one R134: together they
        // can do no more than either fully on.
        let cut = turned_on(self.timer).saturating_add(turned_on(closed)).min(law::ONE_Q30);
        let [own, cutting] = &mut self.fractions;
        let fallen = accumulate(self.c62, OPEN_FALL, 31, own).saturating_add(accumulate(
            attenuate_long(self.c62, cut),
            CUT_FALL,
            31,
            cutting,
        ));
        self.c62 = self.c62.saturating_sub(fallen).max(0);
        let top = attenuate(feed(self.c62), self.swing);
        let output = self.coupling.high_pass(self.high_pass.tick(swing(metal.band_two, top)).high);
        attenuate(OUTPUT_CLIP.apply(gain(output, OPEN_GAIN)), settings.open_level)
    }

    /// Whether nothing sounds.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.c62 < OPEN_FEED_SILENT
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

impl Default for ClosedHat {
    fn default() -> Self {
        Self::new()
    }
}

impl ClosedHat {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let (high_pass, coupling) = filters(CLOSED_HIGH_PASS, CLOSED_COUPLING);
        Self { swing: law::ONE_Q30, fast: Discharge::new(), slow: Discharge::new(), high_pass, coupling }
    }

    /// Struck by a voicing board trigger of `millivolts`.
    pub fn strike(&mut self, millivolts_level: i32) {
        let peak = millivolts(millivolts_level).saturating_sub(CLOSED_DROP);
        self.swing = swing_share(&CLOSED_SWING, peak.saturating_sub(CLOSED_FEED_DROP));
        self.fast.charge(peak.saturating_sub(CLOSED_TAIL));
        self.slow.value = CLOSED_TAIL;
    }

    /// C63's voltage.
    #[must_use]
    pub fn envelope(&self) -> i32 {
        self.fast.value.saturating_add(self.slow.value)
    }

    /// One sample of the voice's output.
    #[inline]
    pub fn tick(&mut self, settings: &Settings, metal: &Metal) -> i32 {
        let c63 = self.fast.tick(CLOSED_FAST).saturating_add(self.slow.tick(CLOSED_SLOW));
        let top = attenuate(c63.saturating_sub(CLOSED_FEED_DROP), self.swing);
        let output = self.coupling.high_pass(self.high_pass.tick(swing(metal.band_two, top)).high);
        attenuate(OUTPUT_CLIP.apply(gain(output, CLOSED_GAIN)), settings.closed_level)
    }

    /// Whether nothing sounds.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.envelope() < TURN_ON.0.min(CLOSED_FEED_DROP).saturating_sub(QUIET)
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

/// `value × share` for a share in Q30 below two.
#[inline]
fn attenuate_long(value: i32, share: i32) -> i32 {
    mul_high(value, share).saturating_mul(1 << 2)
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "a test, in f64")]
mod tests {
    use super::{OPEN_FEED_BEND, OPEN_FEED_DROP, OPEN_FEED_SILENT, QUIET, VOLT, feed, millivolts};

    // Verifies that the feed is `w ln(1 + e^((C62 - d) / w))` to within a
    // tenth of a millivolt, or a thousandth of itself, from silence to
    // well above the drop, and nothing below the silent level.
    #[test]
    fn the_feed_is_the_soft_drop_it_is_fitted_as() {
        let volts = |value: i32| f64::from(value) / f64::from(VOLT);
        let (drop, bend) = (volts(OPEN_FEED_DROP), volts(OPEN_FEED_BEND));
        // The level in millivolts times VOLT passes i32 above 512 mV, so the
        // level is made by the law's own conversion, which works in i64.
        for level in 0..3_000 {
            let c62 = millivolts(level);
            let exact = bend * ((volts(c62) - drop) / bend).exp().ln_1p();
            let built = volts(feed(c62));
            assert!(
                (built - exact).abs() <= (exact / 1_000.0).max(1e-4),
                "at {level} mV: built {built}, exact {exact}"
            );
        }
        assert!(feed(OPEN_FEED_SILENT) < QUIET, "silent below {}", volts(OPEN_FEED_SILENT));
    }
}
