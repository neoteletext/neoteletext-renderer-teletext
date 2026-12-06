//! The hand clap and the maracas (specification section 8; validation
//! `hand-clap/`, the clap alone).
//!
//! The clap: white noise through the band-pass IC21 into the
//! transconductance amplifier IC22, whose control current an exponential
//! converter makes from the sawtooth on C144. The trigger opens a window
//! of 30.7 ms (C140 into R350); within it C144 is charged to -14.4 V and
//! let rise through R365, and charged again each time it reaches -10 V,
//! three teeth 12.9 ms apart; at the window's end it is charged once more
//! and then rises through R368 and R371 alone. An accented clap's charge
//! on C143 shifts the converter, lengthening the decay, and opens the
//! reverb amplifier Q70 for a burst of its own.
//!
//! The window is the 30 ms one the service notes describe, not the 4 ms
//! one the drawn C140 .0027 µF gives (validation question A; the synth808
//! writer's brief).
//!
//! The maracas: white noise gated by Q65 through the high-pass Q68, with
//! an envelope from Q66 and Q67; no simulation of it is filed, and it is
//! set to the service notes' table.

use crate::analog::filter::StateVariable;

use super::law::{self, Discharge, Pulse, RAIL, SoftClip, Taper, VOLT, attenuate, gain, millivolts, ratio_q24};

/// The band-pass IC21: C128 and C129 .0047 µF, R333 10 kΩ, R334 100 kΩ, a
/// multiple-feedback band-pass at 1/(2π √(R333 R334) C) = 1.07 kHz, Q
/// ½√(R334 / R333) = 1.58, gain R334 / (2 R332) = 1.85 with R332 27 kΩ.
///
/// Source: specification section 8 (frequency computed there; Q and gain
/// by the multiple-feedback band-pass's textbook equations).
const BAND_MILLIHERTZ: u32 = 1_070_000;
/// See [`BAND_MILLIHERTZ`].
const BAND_DAMPING: i32 = law::damping(158);
/// The band-pass's gain at its peak, against the state-variable filter's
/// band output, whose peak is Q: 1.85 ÷ 1.58, Q24.
const BAND_GAIN: i32 = ratio_q24(185, 158);
/// The amplifier's input divider, R382 1 kΩ under R372 39 kΩ.
///
/// Source: specification section 8.
const DIVIDER: i32 = ((1_i64 << 30) / 40) as i32;
/// One over twice the thermal voltage, Q24: a transconductance amplifier's
/// output is its control current times tanh(v / 2Vt).
///
/// Source: the BA662A taken as a CA3080-type amplifier (validation
/// `README.md`, "Models added"; specification section 8); Vt 25.85 mV.
const OVER_TWICE_THERMAL: i32 = ratio_q24(1_000, 52);
/// The hyperbolic tangent, as a curve whose ceiling is one volt.
const TANH: SoftClip = SoftClip::new(VOLT);

/// The comparators' window and C144's charges.
///
/// Source: validation `hand-clap/results/transient-summary.csv`, C140
/// .027 µF: the window 30.7 ms; C144 charged to -14.38 V; validation
/// `README.md`: the charge comes again when C144 has risen to -10.1 V,
/// at 0, 13.0, 25.8 and 30.7 ms.
const WINDOW_MICROSECONDS: u32 = 30_700;
/// See [`WINDOW_MICROSECONDS`].
const CHARGED: i32 = millivolts(-14_380);
/// See [`WINDOW_MICROSECONDS`]: the level that charges it again.
const RECHARGE: i32 = millivolts(-10_020);
/// C144's rise within the window, through R365 82 kΩ and D71 with R368
/// and R371 beside, as a time constant: 35.7 ms, which puts the teeth
/// 12.9 ms apart.
///
/// Source: fitted to validation `hand-clap/results/envelope-c0.027u_v4.3.csv`
/// (from -14.24 V to -10.02 V in 12 ms); (82 kΩ ‖ 485 kΩ) × 0.47 µF is
/// 33 ms.
const WINDOW_RISE_MICROSECONDS: u32 = 35_700;
/// C144's rise after the window, through R368 470 kΩ and R371 15 kΩ: a
/// time constant of 485 kΩ × 0.47 µF = 228 ms.
///
/// Source: specification section 8 (parts); validation `README.md`
/// ("470k + 15k: 0.23 s"), and its envelope's fall from 31.8 to 67.8 ms.
const FINAL_RISE_MICROSECONDS: u32 = 228_000;

/// The control current, in microamperes, the exponential converter gives
/// for C144 at -14.5 V to -4.5 V in steps of half a volt, at an
/// unaccented 4.3 V trigger and at 13.9 V: the converter with TM3 at 0.583
/// of its track, and C143's charge shifting Q71's base.
///
/// Source: validation `hand-clap/results/envelope-c0.027u_v4.3.csv` and
/// `envelope-c0.027u_v13.9.csv` (control current against C144, averaged
/// within 60 mV of each step; the first row's -14.5 V taken from -14.3 V).
const CURRENT: [[i32; 21]; 2] = [
    [860, 817, 742, 662, 566, 468, 376, 285, 202, 139, 85, 51, 29, 16, 9, 5, 3, 1, 1, 0, 0],
    [970, 951, 924, 889, 830, 747, 668, 571, 469, 375, 247, 166, 104, 59, 33, 17, 9, 5, 2, 1, 1],
];
/// The first step and the step of [`CURRENT`], in millivolts.
const CURRENT_FIRST: i32 = -14_500;
/// See [`CURRENT_FIRST`].
const CURRENT_STEP: i32 = 500;
/// The triggers of [`CURRENT`]'s two rows, in millivolts.
const CURRENT_TRIGGERS: (i32, i32) = (4_300, 13_900);
/// A microampere of control current, as the amplifier's gain is one at a
/// milliampere: Q30 ÷ 1,000.
const MICROAMPERE: i32 = law::ONE_Q30 / 1_000;

/// The output's height for the amplifier's at a milliampere, Q24.
///
/// Source: own calibration to validation `hand-clap/results/transient-summary.csv`
/// (5.05 Vpp at an unaccented trigger, the 30 ms window).
const OUTPUT_GAIN: i32 = ratio_q24(70_000, 1_000);

/// The reverb amplifier Q70's burst, at full accent: it opens 18 ms after
/// the trigger, is at its height (2.7 V peak to peak) for about 5 ms and
/// falls with a time constant of 5 ms, leaving a tail of a twelfth that
/// falls with 80 ms.
///
/// Source: validation `hand-clap/results/envelope-c0.027u_v13.9.csv`
/// (`reverb_vca_window_pp_v`: 0.05 V from 15 ms, 2.70 V from 20 ms, 1.68 V
/// from 25 ms, 0.51 V from 30 ms, 0.1 to 0.25 V to 150 ms, 0.05 V at 250
/// ms), fitted.
const REVERB_DELAY_MICROSECONDS: u32 = 18_000;
/// See [`REVERB_DELAY_MICROSECONDS`].
const REVERB_FAST_MICROSECONDS: u32 = 5_000;
/// See [`REVERB_DELAY_MICROSECONDS`].
const REVERB_SLOW_MICROSECONDS: u32 = 80_000;
/// See [`REVERB_DELAY_MICROSECONDS`]: the tail's share, Q30.
const REVERB_TAIL: i32 = law::ONE_Q30 / 12;
/// The reverb's height at the output, for the band-passed noise, Q24.
///
/// Source: own calibration: 2.7 V peak to peak at its height, as at Q70's
/// collector in the validation; how much of it the mixer passes is not
/// simulated, and one is taken.
const REVERB_GAIN: i32 = ratio_q24(4_000, 1_000);
/// The trigger at which Q70 begins to open, and at which it is fully
/// open, in millivolts.
///
/// Source: own choice: the validation finds Q70 shut at the unaccented
/// 4.3 V and open at 13.9 V and simulates nothing between; a straight
/// line between the two is taken.
const REVERB_TRIGGERS: (i32, i32) = (4_300, 13_900);

/// The maracas' high-pass Q68: C132 and C133 .001 µF, R339 3.3 kΩ and
/// R340 68 kΩ: 1/(2π √(3.3 kΩ × 68 kΩ) × 1 nF) = 10.6 kHz, Q ½√(68 / 3.3)
/// = 2.27.
///
/// Source: specification section 8 (parts); the Sallen-Key high-pass's
/// textbook equations.
const MARACAS_MILLIHERTZ: u32 = 10_600_000;
/// See [`MARACAS_MILLIHERTZ`].
const MARACAS_DAMPING: i32 = law::damping(227);
/// The maracas' decay to a tenth and height, unaccented and at full
/// accent: 25 and 35 ms; 3 and 5 V peak to peak.
///
/// Source: specification section 8, the service notes' table (page 14):
/// MA decay 25 ms (short) and 35 ms (long), amplitude 3 / 5 Vpp. No
/// simulation of the maracas is filed. Which of the two decays is which
/// note is not given; own choice: the longer for the accented, whose
/// envelope capacitor is charged higher, as the clap's and the hats' are.
const MARACAS_TENTH_MICROSECONDS: (i32, i32) = (25_000, 35_000);
/// See [`MARACAS_TENTH_MICROSECONDS`], in millivolts peak to peak.
const MARACAS_HEIGHT: (i32, i32) = (3_000, 5_000);
/// The maracas' height for the high-passed noise, Q24.
///
/// Source: own calibration to [`MARACAS_HEIGHT`].
const MARACAS_GAIN: i32 = ratio_q24(4_500, 1_000);
/// ln 10 in thousandths: a time to a tenth is ln 10 time constants.
const LN_TEN_THOUSANDTHS: i64 = 2_303;

/// The mixer's swing.
const OUTPUT_CLIP: SoftClip = SoftClip::new(RAIL);

/// CP/MA LEVEL: VR17 100 kΩ ("A") in the mixer's feedback, in parallel
/// with R375 470 kΩ.
///
/// Source: specification section 8.
const LEVEL_FIXED: u32 = 470_000;
/// See [`LEVEL_FIXED`].
const LEVEL_POT: u32 = 100_000;

/// The settings the panel gives the clap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// CP/MA LEVEL's gain, Q30.
    level: i32,
}

impl Settings {
    /// From the knob's byte.
    #[must_use]
    pub fn new(level: u8) -> Self {
        Self { level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, level)) }
    }
}

/// The hand clap and maracas circuit.
#[derive(Clone, Debug)]
pub struct HandClap {
    maracas: bool,
    band: StateVariable,
    /// C144, the window's samples left, and the share of the way between
    /// the converter's two rows the trigger puts it.
    sawtooth: Discharge,
    window_left: u32,
    accent: i32,
    /// The reverb's delay, its two parts and its height.
    reverb_delay: u32,
    reverb_fast: Discharge,
    reverb_slow: Discharge,
    reverb_height: i32,
    maracas_filter: StateVariable,
    maracas_envelope: Discharge,
    maracas_fall: i32,
    pulse: Pulse,
}

/// Below this the voice is at rest.
const QUIET: i32 = VOLT >> 19;
/// The falls each sample.
const WINDOW_RISE: i32 = law::fall(WINDOW_RISE_MICROSECONDS);
/// See [`WINDOW_RISE`].
const FINAL_RISE: i32 = law::fall(FINAL_RISE_MICROSECONDS);
/// See [`WINDOW_RISE`].
const REVERB_FAST: i32 = law::fall(REVERB_FAST_MICROSECONDS);
/// See [`WINDOW_RISE`].
const REVERB_SLOW: i32 = law::fall(REVERB_SLOW_MICROSECONDS);

impl HandClap {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let mut band = StateVariable::new();
        band.set(law::step(BAND_MILLIHERTZ), BAND_DAMPING);
        let mut maracas_filter = StateVariable::new();
        maracas_filter.set(law::step(MARACAS_MILLIHERTZ), MARACAS_DAMPING);
        Self {
            maracas: false,
            band,
            sawtooth: Discharge::new(),
            window_left: 0,
            accent: 0,
            reverb_delay: 0,
            reverb_fast: Discharge::new(),
            reverb_slow: Discharge::new(),
            reverb_height: 0,
            maracas_filter,
            maracas_envelope: Discharge::new(),
            maracas_fall: 0,
            pulse: Pulse::new(),
        }
    }

    /// Struck by a trigger of `millivolts`, the maracas if `maracas`.
    pub fn strike(&mut self, millivolts_level: i32, maracas: bool) {
        self.maracas = maracas;
        self.pulse.start(millivolts(millivolts_level));
        if maracas {
            let tenth = along(MARACAS_TENTH_MICROSECONDS, millivolts_level);
            let constant = i64::from(tenth).saturating_mul(1_000) / LN_TEN_THOUSANDTHS;
            self.maracas_fall = law::fall(u32::try_from(constant).unwrap_or(u32::MAX));
            let height = along(MARACAS_HEIGHT, millivolts_level);
            self.maracas_envelope.value =
                i32::try_from((i64::from(height) << 30).checked_div(i64::from(MARACAS_HEIGHT.0)).unwrap_or(0))
                    .unwrap_or(law::ONE_Q30);
            return;
        }
        self.sawtooth.value = CHARGED;
        self.window_left = law::samples(WINDOW_MICROSECONDS);
        self.accent = share_between(CURRENT_TRIGGERS, millivolts_level);
        self.reverb_height = share_between(REVERB_TRIGGERS, millivolts_level);
        self.reverb_delay = law::samples(REVERB_DELAY_MICROSECONDS);
    }

    /// One sample of the voice's output, given the white noise `white`.
    #[inline]
    pub fn tick(&mut self, settings: Settings, white: i32) -> i32 {
        let _ = self.pulse.tick();
        let band = gain(self.band.tick(white).band, BAND_GAIN);
        let mut output = 0i32;
        // The sawtooth: charged again within the window each time it
        // has risen to the comparator's level, and once at its end.
        if self.sawtooth.value < 0 {
            if self.window_left > 0 {
                self.window_left = self.window_left.saturating_sub(1);
                let level = self.sawtooth.tick(WINDOW_RISE);
                if level >= RECHARGE || self.window_left == 0 {
                    self.sawtooth.value = CHARGED;
                }
            } else {
                let _ = self.sawtooth.tick(FINAL_RISE);
            }
            let current = control_current(self.sawtooth.value, self.accent);
            let amplified = TANH.apply(gain(attenuate(band, DIVIDER), OVER_TWICE_THERMAL));
            output = gain(attenuate_long(amplified, current), OUTPUT_GAIN);
        }
        // The reverb amplifier, on accented claps.
        if self.reverb_height > 0 {
            if self.reverb_delay > 0 {
                self.reverb_delay = self.reverb_delay.saturating_sub(1);
                if self.reverb_delay == 0 {
                    self.reverb_fast.value = self.reverb_height;
                    self.reverb_slow.value = attenuate(self.reverb_height, REVERB_TAIL);
                }
            }
            let opened = self.reverb_fast.tick(REVERB_FAST).saturating_add(self.reverb_slow.tick(REVERB_SLOW));
            output = output.saturating_add(gain(attenuate(band, opened), REVERB_GAIN));
            if self.reverb_delay == 0 && opened <= 0 {
                self.reverb_height = 0;
            }
        }
        if self.maracas_envelope.value > 0 {
            let envelope = self.maracas_envelope.tick(self.maracas_fall);
            let high = self.maracas_filter.tick(white).high;
            output = output.saturating_add(gain(attenuate_long(high, envelope), MARACAS_GAIN));
        }
        attenuate(OUTPUT_CLIP.apply(output), settings.level)
    }

    /// Whether nothing sounds or is on its way.
    #[must_use]
    pub fn idle(&self) -> bool {
        self.sawtooth.value >= -QUIET
            && self.window_left == 0
            && self.reverb_height == 0
            && self.maracas_envelope.value < (law::ONE_Q30 >> 16)
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

impl Default for HandClap {
    fn default() -> Self {
        Self::new()
    }
}

/// `value × share` for a share in Q30 that may exceed one a little.
#[inline]
fn attenuate_long(value: i32, share: i32) -> i32 {
    crate::analog::fixed::mul_high(value, share).saturating_mul(1 << 2)
}

/// Where `millivolts` lies between the two triggers, Q30, held to 0 and 1.
fn share_between((from, to): (i32, i32), millivolts_level: i32) -> i32 {
    let span = i64::from(to.saturating_sub(from));
    let part = i64::from(millivolts_level.saturating_sub(from)).clamp(0, span);
    i32::try_from((part << 30).checked_div(span).unwrap_or(0)).unwrap_or(law::ONE_Q30)
}

/// A pair's value for a trigger between the two, on a straight line.
fn along((first, last): (i32, i32), millivolts_level: i32) -> i32 {
    let share = share_between(CURRENT_TRIGGERS, millivolts_level);
    first.saturating_add(attenuate(last.saturating_sub(first), share))
}

/// The converter's control current as a gain, Q30 of a milliampere, for
/// C144 at `level` and the trigger's share `accent` between the table's
/// two rows.
fn control_current(level: i32, accent: i32) -> i32 {
    let millivolts_level = i32::try_from(i64::from(level).saturating_mul(1_000) >> VOLT.trailing_zeros()).unwrap_or(0);
    let offset = millivolts_level.saturating_sub(CURRENT_FIRST).max(0);
    let index = usize::try_from(offset / CURRENT_STEP).unwrap_or(usize::MAX);
    let part = offset % CURRENT_STEP;
    let read = |row: &[i32; 21]| match (row.get(index), row.get(index.saturating_add(1))) {
        (Some(&before), Some(&after)) => {
            before.saturating_mul(CURRENT_STEP.saturating_sub(part)).saturating_add(after.saturating_mul(part))
                / CURRENT_STEP
        }
        (Some(&before), None) => before,
        _ => 0,
    };
    let [unaccented, accented] = &CURRENT;
    let (low, high) = (read(unaccented), read(accented));
    let microamperes = low.saturating_add(attenuate(high.saturating_sub(low), accent));
    microamperes.saturating_mul(MICROAMPERE)
}

const _: () = assert!(CURRENT_FIRST + CURRENT_STEP * 20 == -4_500);
