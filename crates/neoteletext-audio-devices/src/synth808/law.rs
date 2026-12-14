//! What every voice circuit shares: the rate it is run at, volts as
//! numbers, the trigger and accent bus, the voicing board's trigger
//! shaper, the potentiometers' laws, the noise source and the op-amps'
//! rails.
//!
//! The circuit reference these figures come from is the ngspice
//! simulation of the service notes' schematics filed with the instrument's
//! documents (`synthesizer-reference/tr-808/validation/`, cited here as "validation"), and the
//! specification written from those documents (`tr-808/specification.md`,
//! cited by section).

use crate::analog::Oversampling;
use crate::analog::filter::{SATURATION, saturate};
use crate::analog::fixed::{limit, mul_high};
use crate::analog::octave::{octaves, raise};
use crate::midi::DATA_MAX;

/// How many times the output rate every voice runs at.
///
/// Source: own choice: the metal oscillators' square waves, the
/// swing-type amplifiers' switching and the clap's distortion put
/// harmonics far above the output band, and at twice the rate the
/// decimator takes off what would fold below 20 kHz. The aliasing left is
/// measured and stated in the module's documentation.
pub const OVERSAMPLING: Oversampling = Oversampling::FourTimes;
/// The voices' rate in hertz: 192,000.
pub const RATE: u32 = OVERSAMPLING.rate();

/// One volt as a signal: a signal is an `i32` of volts with 22 bits of
/// fraction.
///
/// Source: own choice: the op-amps' rails, 13.5 V, are then 2^25.8, the
/// sum of every voice at its loudest stays inside
/// [`LIMIT`](crate::analog::LIMIT), and a microvolt is four units.
pub const VOLT: i32 = 1 << 22;

/// Millivolts in a volt.
const MILLIVOLTS: i64 = 1_000;

/// A signal of `millivolts`.
#[must_use]
pub const fn millivolts(millivolts: i32) -> i32 {
    let value = (millivolts as i64).saturating_mul(VOLT as i64) / MILLIVOLTS;
    if value > i32::MAX as i64 {
        i32::MAX
    } else if value < i32::MIN as i64 {
        i32::MIN
    } else {
        value as i32
    }
}

/// Samples at [`RATE`] in `microseconds`, rounded down.
#[must_use]
pub const fn samples(microseconds: u32) -> u32 {
    ((microseconds as u64).saturating_mul(RATE as u64) / 1_000_000) as u32
}

/// How long the common trigger pulse lasts, in microseconds.
///
/// Source: specification section 2.2, from the service notes page 4: "a
/// 1 ms" pulse, "nearly equal to the width of instrument data signal".
pub const TRIGGER_MICROSECONDS: u32 = 1_000;
/// The trigger pulse in samples.
pub const TRIGGER_SAMPLES: u32 = samples(TRIGGER_MICROSECONDS);

/// The common trigger of an unaccented note, in millivolts.
///
/// Source: validation `trigger-bus/results/trigger-levels.csv`, accent
/// off, one voice open: 4.283 V.
pub const UNACCENTED_MILLIVOLTS: i32 = 4_283;
/// The common trigger of an accented note at ACCENT LEVEL 0, a quarter,
/// a half, three quarters and full, in millivolts: VR3's share of its
/// track, taken as linear in its rotation (VR3 is a "B" taper).
///
/// Source: validation `trigger-bus/results/trigger-levels.csv`, accent
/// on, one voice open.
pub const ACCENTED_MILLIVOLTS: [i32; 5] = [4_202, 6_549, 8_894, 11_271, 13_724];

/// The voicing board's trigger (cowbell, cymbal and hi-hats) for a common
/// trigger of 4.0 V to 14.0 V in steps of half a volt, in millivolts: the
/// transfer of `IC2a`.
///
/// Source: validation `trigger-bus/results/ic2a-transfer.csv`, every
/// second row from 4.00 V.
pub const VOICING_MILLIVOLTS: [i32; 21] = [
    6_510, 6_957, 7_400, 7_840, 8_277, 8_712, 9_145, 9_576, 10_006, 10_435, 10_863, 11_291, 11_717, 12_142, 12_567,
    12_992, 13_416, 13_839, 14_066, 14_072, 14_074,
];
/// The common trigger at [`VOICING_MILLIVOLTS`]'s first entry, and the
/// step between entries, in millivolts.
const VOICING_FIRST: i32 = 4_000;
/// See [`VOICING_FIRST`].
const VOICING_STEP: i32 = 500;

/// A straight line through `table`, whose entries stand `step` apart from
/// `first`, read at `at`; held to the table's ends.
fn interpolate(table: &[i32], first: i32, step: i32, at: i32) -> i32 {
    let offset = at.saturating_sub(first).max(0);
    let index = usize::try_from(offset.checked_div(step).unwrap_or(0)).unwrap_or(usize::MAX);
    match (table.get(index), table.get(index.saturating_add(1))) {
        (Some(&before), Some(&after)) => {
            let part = offset.checked_rem(step).unwrap_or(0);
            before.saturating_add(after.saturating_sub(before).saturating_mul(part).checked_div(step).unwrap_or(0))
        }
        _ => table.last().copied().unwrap_or(0),
    }
}

/// The common trigger a note gives, in millivolts: unaccented, or accented
/// at ACCENT LEVEL `accent_level`, the knob's byte 0 to 127.
#[must_use]
pub fn trigger_millivolts(accented: bool, accent_level: u8) -> i32 {
    if !accented {
        return UNACCENTED_MILLIVOLTS;
    }
    // The table's four steps across the knob's 127.
    let steps = i32::try_from(ACCENTED_MILLIVOLTS.len().saturating_sub(1)).unwrap_or(0);
    let position = i32::from(accent_level.min(DATA_MAX))
        .saturating_mul(steps)
        .saturating_mul(VOICING_STEP)
        .checked_div(i32::from(DATA_MAX))
        .unwrap_or(0);
    interpolate(&ACCENTED_MILLIVOLTS, 0, VOICING_STEP, position)
}

/// The voicing board's trigger for a common trigger of `millivolts`.
#[must_use]
pub fn voicing_millivolts(millivolts: i32) -> i32 {
    interpolate(&VOICING_MILLIVOLTS, VOICING_FIRST, VOICING_STEP, millivolts)
}

/// One in Q30: the fixed point of a potentiometer's share of its track and
/// of a gain.
pub const ONE_Q30: i32 = 1 << 30;

/// A potentiometer's taper: how the share of its track in circuit follows
/// the rotation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Taper {
    /// "A", logarithmic: (32^x - 1) / 31 at a rotation x.
    ///
    /// Source: the A law of `tb-303/validation`, as the synth808 writer's
    /// brief directs (the specification's open question 10 leaves the
    /// laws open).
    A,
    /// "B", linear.
    ///
    /// Source: the synth808 writer's brief: B as linear.
    B,
    /// "C", the reverse logarithm: 1 - A(1 - x).
    ///
    /// Source: own choice: a "C" taper is conventionally an "A" turned
    /// end for end, and the documents give no law for it (specification
    /// open question 10).
    C,
}

/// The rotation's power of two under the A law, (32^x): 2^(5x).
const A_LAW_OCTAVES: i32 = 5;
/// 32 - 1, the A law's denominator.
const A_LAW_SPAN: u32 = 31;
/// The fraction bits [`raise`] is given the A law's one in.
const A_LAW_BITS: u32 = 25;

/// The A law's share of the track at a knob's `byte`, in Q30.
fn a_law(byte: u8) -> i32 {
    let byte = i32::from(byte.min(DATA_MAX));
    let raised = raise(1 << A_LAW_BITS, octaves(A_LAW_OCTAVES.saturating_mul(byte), i32::from(DATA_MAX)));
    let share = raised.saturating_sub(1 << A_LAW_BITS) / A_LAW_SPAN;
    i32::try_from(share << (30 - A_LAW_BITS)).unwrap_or(ONE_Q30).min(ONE_Q30)
}

/// The share of a potentiometer's track in circuit at a knob's `byte`, in
/// Q30, under `taper`.
#[must_use]
pub fn share(taper: Taper, byte: u8) -> i32 {
    let byte = byte.min(DATA_MAX);
    match taper {
        Taper::A => a_law(byte),
        Taper::B => {
            i32::try_from((i64::from(byte) << 30).checked_div(i64::from(DATA_MAX)).unwrap_or(0)).unwrap_or(ONE_Q30)
        }
        Taper::C => ONE_Q30.saturating_sub(a_law(DATA_MAX.saturating_sub(byte))),
    }
}

/// The gain, in Q30 of its full, of a LEVEL potentiometer of `pot` ohms
/// whose `share` (Q30) is in circuit, in parallel with or in series with
/// a fixed resistor of `fixed` ohms: `share × (fixed + pot) ÷ (fixed + pot
/// × share)`. That is the gain of a mixer whose feedback is the fixed
/// resistor in parallel with the potentiometer, and of a divider whose
/// upper arm is the fixed resistor and whose lower is the potentiometer.
#[must_use]
pub fn level_gain(fixed: u32, pot: u32, share: i32) -> i32 {
    let share = i64::from(share.clamp(0, ONE_Q30));
    let pot_in = i64::from(pot).saturating_mul(share) >> 30;
    let numerator = share.saturating_mul(i64::from(fixed).saturating_add(i64::from(pot)));
    let denominator = i64::from(fixed).saturating_add(pot_in);
    i32::try_from(numerator.checked_div(denominator).unwrap_or(0)).unwrap_or(ONE_Q30).min(ONE_Q30)
}

/// `value × gain` for a gain in Q30 of at most one.
#[inline]
#[must_use]
pub const fn attenuate(value: i32, gain: i32) -> i32 {
    mul_high(value, gain) << 2
}

/// `value × gain` for a gain in Q24, below 128 in magnitude, held to
/// [`LIMIT`](crate::analog::LIMIT).
#[inline]
#[must_use]
pub const fn gain(value: i32, gain: i32) -> i32 {
    /// Q24 against the Q32 of [`mul_high`].
    const SHIFT: u32 = 8;
    let product = mul_high(limit(value), gain);
    limit(product.saturating_mul(1 << SHIFT))
}

/// A gain of `numerator ÷ denominator` in Q24, worked out by the compiler.
#[must_use]
pub const fn ratio_q24(numerator: i64, denominator: i64) -> i32 {
    match (numerator << 24).checked_div(denominator) {
        Some(value) if value <= i32::MAX as i64 && value >= i32::MIN as i64 => value as i32,
        _ => 0,
    }
}

/// The swing of a `µPC4558` op-amp's output into the voices' loads, either way.
///
/// Source: specification, "Part datasheets used": output swing ±13 V
/// typical at RL ≥ 2 kΩ on ±15 V (DS-4558 page 63).
pub const RAIL: i32 = millivolts(13_000);

/// A soft limit: `ceiling × tanh(value ÷ ceiling)`, the analogue blocks'
/// curve ([`saturate`]) scaled to a ceiling of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SoftClip {
    /// Beyond this either way the curve is at its ceiling.
    bound: i32,
    /// `SATURATION ÷ ceiling` in Q24, and `ceiling ÷ SATURATION` in Q28.
    up: i32,
    down: i32,
}

/// Where [`saturate`] is flat: eight times its level.
const SATURATION_REACH: i32 = 8;

impl SoftClip {
    /// The curve with its ceiling at `ceiling`, a signal of at least a
    /// sixteenth of [`SATURATION`].
    #[must_use]
    pub const fn new(ceiling: i32) -> Self {
        let floor = SATURATION / 16;
        let ceiling = if ceiling < floor { floor } else { ceiling };
        Self {
            bound: ceiling.saturating_mul(SATURATION_REACH),
            up: ratio_q24(SATURATION as i64, ceiling as i64),
            down: match ((ceiling as i64) << 28).checked_div(SATURATION as i64) {
                Some(value) if value <= i32::MAX as i64 => value as i32,
                _ => i32::MAX,
            },
        }
    }

    /// One value through the curve.
    #[inline]
    #[must_use]
    pub fn apply(&self, value: i32) -> i32 {
        let held = value.clamp(self.bound.saturating_neg(), self.bound);
        let curved = saturate(gain(held, self.up));
        mul_high(curved, self.down) << 4
    }
}

/// The white noise's level, RMS, in millivolts.
///
/// Source: specification section 3: TM4 is set for "130 mV rms at TP4"
/// (service notes page 14).
pub const NOISE_RMS_MILLIVOLTS: i32 = 130;
/// The noise generator's words are uniform; a uniform signal's peak is √3
/// times its RMS. √3 in thousandths.
const ROOT_THREE_THOUSANDTHS: i64 = 1_732;
/// The white noise's peak as a signal: uniform between minus and plus it.
pub const NOISE_PEAK: i32 = millivolts((NOISE_RMS_MILLIVOLTS as i64 * ROOT_THREE_THOUSANDTHS / 1_000) as i32);
/// The noise generator's peak, 2^24 ([`crate::analog::LEVEL`]), against
/// [`NOISE_PEAK`], as the Q31 scale between them.
pub const NOISE_SCALE: i32 = ((NOISE_PEAK as i64) << 31 >> 24) as i32;
const _: () = assert!(NOISE_PEAK < crate::analog::LEVEL);

/// Samples each value of the white noise is held for: two, a new value
/// every 10.4 µs, so that its band is the one the validation's source has
/// ("130 mV rms white noise, 50 kHz wide", a new value every 10 µs).
///
/// Source: validation `README.md` (open question 9) and the snare's
/// `README.md` ("a 10 µs step (about 50 kHz wide)").
pub const NOISE_HOLD: u32 = 2;

/// The "pink" noise's filter: `IC24b`, a unity-gain Sallen-Key low-pass of
/// 22 kΩ, 22 kΩ, .039 µF and .018 µF; cut-off 273 Hz, Q 0.74, in
/// thousandths of a hertz.
///
/// Source: specification section 3 (computed there).
pub const PINK_CUTOFF_MILLIHERTZ: u32 = 273_000;
/// Its damping 1 / Q in Q28: 1 / 0.74.
///
/// Source: specification section 3.
pub const PINK_DAMPING: i32 = ((1_i64 << 28) * 100 / 74) as i32;

const _: () = assert!(TRIGGER_SAMPLES == 192);

/// The share of the way to rest a capacitor discharging with a time
/// constant of `microseconds` goes in one sample, Q31
/// ([`time_constant`](crate::analog::envelope::time_constant) at
/// [`RATE`]).
#[must_use]
pub const fn fall(microseconds: u32) -> i32 {
    crate::analog::envelope::time_constant(microseconds, RATE)
}

/// A capacitor's voltage falling to rest exponentially: what each sample
/// takes off it is carried to the unit.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Discharge {
    /// The voltage.
    pub value: i32,
    fraction: u32,
}

impl Discharge {
    /// At rest.
    #[must_use]
    pub const fn new() -> Self {
        Self { value: 0, fraction: 0 }
    }

    /// Charged to at least `value`, as through a diode.
    pub fn charge(&mut self, value: i32) {
        if value > self.value {
            self.value = value;
        }
    }

    /// One sample's fall by `share` ([`fall`]); the voltage after it.
    #[inline]
    pub fn tick(&mut self, share: i32) -> i32 {
        self.value =
            self.value.wrapping_sub(crate::analog::fixed::accumulate(self.value, share, 31, &mut self.fraction));
        self.value
    }
}

/// The trigger pulse a voice's gate passes: the common trigger's level
/// for [`TRIGGER_SAMPLES`] samples from the note.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Pulse {
    level: i32,
    left: u32,
}

impl Pulse {
    /// No pulse.
    #[must_use]
    pub const fn new() -> Self {
        Self { level: 0, left: 0 }
    }

    /// A pulse of `level` starts.
    pub const fn start(&mut self, level: i32) {
        self.level = level;
        self.left = TRIGGER_SAMPLES;
    }

    /// The pulse's value at this sample.
    #[inline]
    pub const fn tick(&mut self) -> i32 {
        if self.left == 0 {
            return 0;
        }
        self.left = self.left.saturating_sub(1);
        self.level
    }

    /// Whether it is high.
    #[must_use]
    pub const fn high(&self) -> bool {
        self.left > 0
    }
}

/// A swing-type amplifier: a transistor whose collector is fed from an
/// envelope and whose base the signal swings, so that its output stands
/// at the envelope while the signal holds the transistor off and near
/// ground while it turns it on (specification section 10: "a wild swing
/// of the output between" the envelope and a lower edge, ICMC section 8).
/// The output is `top × (1/2 - x / (2 w))` held between nothing and `top`:
/// a straight line of width `w` across the signal's zero.
///
/// Source: own choice of the straight line and its width, a simplification
/// of ICMC equations 12 to 15, which fit a curve to one simulation of one
/// of these amplifiers: the transistor's own switching, its gain of
/// hundreds into a load of tens of kilohms, is far narrower than the
/// signals' volts, and a line one [`SWING_WIDTH`] wide bends the corners
/// enough for the rate to carry them.
#[inline]
#[must_use]
pub fn swing(signal: i32, top: i32) -> i32 {
    if top <= 0 {
        return 0;
    }
    let off = (SWING_WIDTH >> 1).saturating_sub(signal).clamp(0, SWING_WIDTH);
    // off ÷ width in Q30, then times the top.
    attenuate(top, off.saturating_mul(SWING_SHARE))
}

/// The width of a swing-type amplifier's turn, as a signal: a quarter of
/// a volt.
///
/// Source: own choice (see [`swing`]).
pub const SWING_WIDTH: i32 = VOLT / 4;
/// 2^30 ÷ [`SWING_WIDTH`].
const SWING_SHARE: i32 = ONE_Q30 / SWING_WIDTH;
const _: () = assert!(SWING_SHARE.saturating_mul(SWING_WIDTH) == ONE_Q30);

/// The frequency step at [`RATE`] of an RC section of `ohms` and
/// `picofarads`: 1 / (2π R C).
#[must_use]
pub fn corner(ohms: u32, picofarads: u32) -> u32 {
    /// 2π in millionths.
    const TWO_PI_MILLIONTHS: u128 = 6_283_185;
    /// Millihertz in a hertz, millionths in one, and picofarads in a
    /// farad.
    const SCALE: u128 = 1_000 * 1_000_000 * 1_000_000_000_000;
    let product = u128::from(ohms).saturating_mul(u128::from(picofarads)).saturating_mul(TWO_PI_MILLIONTHS);
    let millihertz = SCALE.checked_div(product).unwrap_or(0);
    crate::analog::frequency(u32::try_from(millihertz).unwrap_or(u32::MAX), RATE)
}

/// The frequency step at [`RATE`] of a frequency in thousandths of a
/// hertz.
#[must_use]
pub const fn step(millihertz: u32) -> u32 {
    crate::analog::frequency(millihertz, RATE)
}

/// A damping 1 / Q in Q28 for a Q in hundredths.
#[must_use]
pub const fn damping(q_hundredths: i64) -> i32 {
    match ((1_i64 << 28) * 100).checked_div(q_hundredths) {
        Some(value) => value as i32,
        None => i32::MAX,
    }
}

/// `signal × volts`, both in volts: the product in volts.
#[inline]
#[must_use]
pub fn mul_volts(signal: i32, volts: i32) -> i32 {
    mul_high(signal, volts).saturating_mul(VOLT_PRODUCT)
}
/// 2^32 ÷ [`VOLT`], the factor [`mul_volts`] restores to the upper word
/// of a product.
const VOLT_PRODUCT: i32 = 1 << (32 - VOLT.trailing_zeros());

/// T ÷ (R C) in Q31 for `ohms` and `picofarads`: the share of a voltage
/// that moves through the resistor into the capacitor in one sample.
#[must_use]
pub const fn rc_share(ohms: u64, picofarads: u64) -> i32 {
    // T ÷ (R C) = 10¹² ÷ (R × pF × RATE).
    match (1_000_000_000_000_u128 << 31)
        .checked_div((ohms as u128).saturating_mul(picofarads as u128).saturating_mul(RATE as u128))
    {
        Some(value) if value <= i32::MAX as u128 => value as i32,
        Some(_) => i32::MAX,
        None => 0,
    }
}

/// Two capacitors joined by a resistor, each with a leak to ground: an
/// envelope whose charge on the first spreads to the second and drains
/// away. Run forward in time at [`RATE`], whose step is far shorter than
/// any of its time constants (the shortest, 10 ms, is a thousand
/// samples).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Pair {
    /// The first capacitor's voltage, which a charge reaches.
    pub first: i32,
    /// The second's.
    pub second: i32,
    fractions: [u32; 4],
}

/// A [`Pair`]'s shares each sample ([`rc_share`]): through the joining
/// resistor into the first and into the second, and each one's leak.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PairShares {
    /// T ÷ (`R_join` `C_first`).
    pub into_first: i32,
    /// T ÷ (`R_join` `C_second`).
    pub into_second: i32,
    /// T ÷ (`R_leak` `C_first`), or 0.
    pub first_leak: i32,
    /// T ÷ (`R_leak` `C_second`), or 0.
    pub second_leak: i32,
}

impl Pair {
    /// Both empty.
    #[must_use]
    pub const fn new() -> Self {
        Self { first: 0, second: 0, fractions: [0; 4] }
    }

    /// One sample; the first's voltage after it.
    #[inline]
    pub fn tick(&mut self, shares: &PairShares) -> i32 {
        use crate::analog::fixed::accumulate;
        let [joined_first, joined_second, leak_first, leak_second] = &mut self.fractions;
        let across = self.first.saturating_sub(self.second);
        let from_first = accumulate(across, shares.into_first, 31, joined_first).saturating_add(accumulate(
            self.first,
            shares.first_leak,
            31,
            leak_first,
        ));
        let into_second = accumulate(across, shares.into_second, 31, joined_second).saturating_sub(accumulate(
            self.second,
            shares.second_leak,
            31,
            leak_second,
        ));
        self.first = self.first.saturating_sub(from_first);
        self.second = self.second.saturating_add(into_second);
        self.first
    }
}
