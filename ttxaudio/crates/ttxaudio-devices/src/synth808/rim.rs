//! The rim shot and the claves (specification section 7; validation
//! `rim-shot/`).
//!
//! Two bridged-T resonators: IC21 at 450 Hz, and `IC20a`, the claves', at
//! 2.5 kHz. At the rim shot SW11 puts C118 in parallel with C117, which
//! takes `IC20a` to 1.77 kHz, and the two resonators' outputs, `IC20a`'s
//! through the inverting buffer `IC20b`, meet at the base of the swing-type
//! amplifier Q62, whose collector the envelope C24 feeds; its output
//! passes the high-pass Q63 and R324 to the mixer IC19. At the claves
//! SW11 returns `IC20b`'s inverted output to `IC20a`'s centre through R313,
//! holding the resonator just below oscillation, and sends it to the mixer
//! through R319. The JFET Q74 shorts the mixer's level control except
//! for about 33 ms after each trigger, which ends the claves' ring.
//!
//! C118's connection is the validation's reading (its answer to the
//! specification's open question 6), and R324 the value the validation
//! calibrated (167 kΩ, its question B).

use crate::analog::filter::{OnePole, StateVariable};

use super::law::{self, Discharge, Pulse, RAIL, SoftClip, Taper, VOLT, attenuate, gain, millivolts, ratio_q24};
use super::resonator::{Coefficients, Parts, Resonator};

/// The rim shot's resonator IC21: C115 and C116 .0047 µF, R316 1 MΩ, R315
/// 5.6 kΩ; 452 Hz, 10.8 ms to a tenth (validation 450.5 Hz, 12 ms).
///
/// Source: specification section 7.
const RIM: Parts =
    Parts { input_side: 4_700, output_side: 4_700, across: 1_000_000, centre: 5_600, returned: 0, return_gain: 0 };
/// The claves' resonator `IC20a` with C118 .0022 µF in parallel with C117
/// (the rim shot): C119 .0022 µF on the input side, C117 + C118 on the
/// output side, R308 820 kΩ, R312 1 kΩ ([`CLAVES_CENTRE`]); 1.76 kHz,
/// 6.1 ms to a tenth (validation 1767.6 Hz, 6.9 ms).
///
/// Source: specification section 7; validation `README.md` (C118's
/// connection).
const CLAVES_AT_RIM: Parts = Parts {
    input_side: 2_200,
    output_side: 4_400,
    across: 820_000,
    centre: CLAVES_CENTRE,
    returned: 0,
    return_gain: 0,
};
/// The centre of the claves' resonator as the loop behaves: R312 1 kΩ
/// taken as 1,030 Ω. With the parts' own 1 kΩ it rings at 1,787 Hz at
/// the rim shot and 2,527 Hz at the claves, 1.1 and 1.9 % above the
/// simulation's 1,767.6 and 2,480 Hz, which its op-amps' finite gain pulls
/// down; 1,030 Ω lowers both by 1.5 %, to 1,761 and 2,490 Hz, within
/// 0.4 %.
///
/// Source: own calibration to validation `rim-shot/results/transient-summary.csv`
/// (`claves_resonator_hz` 1767.6 at the rim shot and 2479.5 to 2479.9 at
/// the claves; TODO-7783 item 9).
const CLAVES_CENTRE: u32 = 1_030;
/// The claves' resonator without C118: 2.53 kHz (validation 2480 Hz).
///
/// Source: specification section 7.
const CLAVES: Parts = Parts { output_side: 2_200, ..CLAVES_AT_RIM };
/// The claves' resonator's loss with R313's return: the ideal circuit's
/// loop gain through R313 390 kΩ (k1 = Cb + Ca (1 - 820/390)) is a
/// little above one and would grow; the op-amps' lag holds it just below,
/// and it falls to a tenth in 149 ms. The loss is that fall's: 2 ln 10 ÷
/// (0.149 s × the voices' rate), Q31.
///
/// Source: validation `rim-shot/results/transient-summary.csv`
/// (`claves_resonator_tenth_ms` 149.3 to 149.4).
const CLAVES_LOSS: i32 = (((2 * 2_303_i64) << 31) / (149 * law::RATE as i64)) as i32;

/// The rim shot's excitation: C111 .01 µF into R302 10 kΩ (100 µs), and
/// the claves': C114 .001 µF into R311 10 kΩ (10 µs), each with its diode
/// (D62, D64) holding it a drop below ground.
///
/// Source: specification section 7.
const RIM_EDGE: (u32, u32) = (10_000, 10_000);
/// See [`RIM_EDGE`].
const CLAVES_EDGE: (u32, u32) = (10_000, 1_000);
/// See [`RIM_EDGE`].
const CLAMP: i32 = millivolts(-600);
/// The share of each excitation that reaches its resonator, Q24: the rim
/// shot's, the claves' at the rim shot, and the claves'.
///
/// Source: own calibration to validation `rim-shot/results/transient-summary.csv`
/// at 4.3 V: the rim shot's resonator 7.37 Vpp, the claves' at the rim
/// shot 2.25 Vpp, and the claves' output 6.0 Vpp.
const EXCITATION: [i32; 3] = [ratio_q24(1_000, 1_000), ratio_q24(1_000, 1_000), ratio_q24(330, 1_000)];

/// The node at Q62's base: IC21's output through R318 220 kΩ and `IC20b`'s
/// through R320 22 kΩ, with R317 10 kΩ to ground: each output's share.
///
/// Source: validation `rim-shot/rs.cir` (the netlist's reading of the
/// schematic); the shares are the divider's.
const BASE_FROM_RIM: i32 = ((1_i64 << 30) * 100 / 3_300) as i32;
/// See [`BASE_FROM_RIM`]: (1/22k) ÷ (1/220k + 1/22k + 1/10k).
const BASE_FROM_CLAVES: i32 = ((1_i64 << 30) * 1_000 / 3_300) as i32;

/// The envelope C24, charged from the trigger through D61 and R107:
/// 0.833 of the trigger less 0.46 V (3.1 V at 4.3 V, 11.1 V at 13.9 V).
/// R108 10 kΩ alone would let it fall with 4.7 ms; in the simulation it
/// falls more slowly, with about 9.5 ms after an unaccented trigger and
/// more slowly still after an accented one, its fall slowing as it goes
/// (10 ms from 2 to 4 ms, 18 ms from 12 to 15 ms): the load the swing-type
/// amplifier Q62 puts on it, which [`law::swing`] does not solve. Its time
/// constant here is set by the trigger ([`ENVELOPE_MICROSECONDS`]), 7.5 ms
/// unaccented and 17 ms at full accent, the values whose output falls to a
/// tenth as the simulation's does. Q62's collector stands a diode's drop
/// below it (D63).
///
/// Source: validation `rim-shot/results/transient-summary.csv`
/// (`envelope_c24_peak_v` 3.117 and 11.11), a straight line through the
/// two; specification section 7 (R108, C24 0.47 µF). The time constants
/// are own calibration (TODO-7783 item 8) to the output's decays to a
/// tenth over 2.5 ms windows (`output_decay_tenth_ms` 10 and 15 ms;
/// 4.7 ms gave 7.5 and 10 ms), with the simulation's C24 (2.91, 1.24 and
/// 0.74 V at 2, 10 and 15 ms at 4.3 V; 10.28, 4.96 and 3.63 V at 13.9 V,
/// in the runs `rim-shot/run.sh` leaves in its work folder) as the guide
/// to their order: the decays hold from 6.5 to 8.5 ms unaccented and from
/// 16 to 18 ms accented.
const ENVELOPE_SLOPE: i32 = (law::ONE_Q30 as i64 * 833 / 1_000) as i32;
/// See [`ENVELOPE_SLOPE`].
const ENVELOPE_OFFSET: i32 = millivolts(-460);
/// See [`ENVELOPE_SLOPE`]: (trigger in millivolts, time constant in
/// microseconds) at the unaccented and the full accented trigger.
const ENVELOPE_MICROSECONDS: [(i32, u32); 2] = [(4_300, 7_500), (13_900, 17_000)];
/// See [`ENVELOPE_SLOPE`].
const DIODE: i32 = millivolts(600);

/// The high-pass Q63: C121 and C122 .0047 µF, R322 10 kΩ and R325
/// 330 kΩ: 591 Hz, Q ½√(330 / 10) = 2.87.
///
/// Source: specification section 7; the Sallen-Key high-pass's textbook
/// equations.
const HIGH_PASS_MILLIHERTZ: u32 = 591_000;
/// See [`HIGH_PASS_MILLIHERTZ`].
const HIGH_PASS_DAMPING: i32 = law::damping(287);
/// The mixer's gain from the high-pass at the rim shot (through R324),
/// and from `IC20b` at the claves (through R319 220 kΩ and R326 10 kΩ), Q24.
///
/// Source: validation `rim-shot/results/wave-first20ms-rs_v4.3.csv`
/// (output -0.668 of the high-pass's swing, which sets R324's 167 kΩ);
/// the claves' own calibration to 6.0 Vpp at 4.3 V.
const MIXER: [i32; 2] = [ratio_q24(668, 1_000), ratio_q24(359, 1_000)];

/// The mute: Q74 lets the mixer pass for 31 ms after the trigger and
/// shuts it by 35 ms, as C113 brings its gate back above pinch-off.
///
/// Source: validation `rim-shot/results/transient-summary.csv` (`mute_open_ms`
/// 31.0 to 34.7) and `README.md` ("31 to 35 ms after the trigger"); the
/// straight fade between is own choice.
const MUTE_OPEN_MICROSECONDS: u32 = 31_000;
/// See [`MUTE_OPEN_MICROSECONDS`].
const MUTE_SHUT_MICROSECONDS: u32 = 35_000;

/// The claves' resonator swings rail to rail: 28 V peak to peak.
///
/// Source: validation `rim-shot/results/transient-summary.csv`
/// (`claves_resonator_pp_v` 28.18).
const CLAVES_RAIL: i32 = millivolts(14_000);

/// The mixer's swing.
const OUTPUT_CLIP: SoftClip = SoftClip::new(RAIL);

/// RS/CL LEVEL: VR16 100 kΩ ("A") in the mixer's feedback, in parallel
/// with R330 470 kΩ.
///
/// Source: specification section 7.
const LEVEL_FIXED: u32 = 470_000;
/// See [`LEVEL_FIXED`].
const LEVEL_POT: u32 = 100_000;

/// The settings the panel gives the circuit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// RS/CL LEVEL's gain, Q30.
    level: i32,
}

impl Settings {
    /// From the knob's byte.
    #[must_use]
    pub fn new(level: u8) -> Self {
        Self { level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, level)) }
    }
}

/// The loops, worked out by the compiler.
const RIM_LOOP: Coefficients = Coefficients::of(&RIM);
/// See [`RIM_LOOP`].
const CLAVES_AT_RIM_LOOP: Coefficients = Coefficients::of(&CLAVES_AT_RIM);
/// See [`RIM_LOOP`].
const CLAVES_LOOP: Coefficients = Coefficients { loss: CLAVES_LOSS, ..Coefficients::of(&CLAVES) };

/// The rim shot and claves circuit.
#[derive(Clone, Debug)]
pub struct RimShot {
    claves: bool,
    pulse: Pulse,
    rim_edge: OnePole,
    claves_edge: OnePole,
    rim: Resonator,
    claves_resonator: Resonator,
    envelope: Discharge,
    high_pass: StateVariable,
    /// Samples since the trigger, for the mute.
    since: u32,
    /// The envelope's fall each sample, as the last trigger set it.
    envelope_fall: i32,
}

/// Below this the voice is at rest.
const QUIET: i32 = VOLT >> 19;

impl RimShot {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let mut rim_edge = OnePole::new();
        rim_edge.set_cutoff(law::corner(RIM_EDGE.0, RIM_EDGE.1));
        let mut claves_edge = OnePole::new();
        claves_edge.set_cutoff(law::corner(CLAVES_EDGE.0, CLAVES_EDGE.1));
        let mut high_pass = StateVariable::new();
        high_pass.set(law::step(HIGH_PASS_MILLIHERTZ), HIGH_PASS_DAMPING);
        Self {
            claves: false,
            pulse: Pulse::new(),
            rim_edge,
            claves_edge,
            rim: Resonator::new(),
            claves_resonator: Resonator::new(),
            envelope: Discharge::new(),
            high_pass,
            since: u32::MAX,
            envelope_fall: law::fall(ENVELOPE_MICROSECONDS[0].1),
        }
    }

    /// Struck by a trigger of `millivolts`, the claves if `claves`.
    pub fn strike(&mut self, millivolts_level: i32, claves: bool) {
        self.claves = claves;
        let trigger = millivolts(millivolts_level);
        self.pulse.start(trigger);
        if !claves {
            self.envelope.charge(attenuate(trigger, ENVELOPE_SLOPE).saturating_add(ENVELOPE_OFFSET));
            self.envelope_fall = law::fall(envelope_microseconds(millivolts_level));
        }
        self.since = 0;
    }

    /// One sample of the voice's output.
    #[inline]
    pub fn tick(&mut self, settings: Settings) -> i32 {
        let trigger = self.pulse.tick();
        let [rim_share, claves_at_rim_share, claves_share] = EXCITATION;
        let claves_in = self.claves_edge.high_pass(trigger).max(CLAMP);
        let output = if self.claves {
            let excitation = gain(claves_in, claves_share);
            let resonator = excitation
                .saturating_add(self.claves_resonator.tick(excitation, &CLAVES_LOOP, CLAVES_LOOP.low, CLAVES_RAIL))
                .clamp(-CLAVES_RAIL, CLAVES_RAIL);
            // The rim shot's resonator rings on, unheard.
            let _ = self.rim.tick(0, &RIM_LOOP, RIM_LOOP.low, RAIL);
            let _ = self.envelope.tick(self.envelope_fall);
            gain(resonator, MIXER[1])
        } else {
            let rim_in = gain(self.rim_edge.high_pass(trigger).max(CLAMP), rim_share);
            let rim = rim_in.saturating_add(self.rim.tick(rim_in, &RIM_LOOP, RIM_LOOP.low, RAIL)).clamp(-RAIL, RAIL);
            let excitation = gain(claves_in, claves_at_rim_share);
            let claves = excitation
                .saturating_add(self.claves_resonator.tick(
                    excitation,
                    &CLAVES_AT_RIM_LOOP,
                    CLAVES_AT_RIM_LOOP.low,
                    RAIL,
                ))
                .clamp(-RAIL, RAIL);
            // IC20b inverts the claves' resonator.
            let base = attenuate(rim, BASE_FROM_RIM).saturating_sub(attenuate(claves, BASE_FROM_CLAVES));
            let top = self.envelope.tick(self.envelope_fall).saturating_sub(DIODE);
            let collector = law::swing(base, top);
            gain(self.high_pass.tick(collector).high, MIXER[0])
        };
        let muted = attenuate(OUTPUT_CLIP.apply(output), self.mute());
        self.since = self.since.saturating_add(1);
        attenuate(muted, settings.level)
    }

    /// The mute's gain, Q30.
    fn mute(&self) -> i32 {
        let (open, shut) = (law::samples(MUTE_OPEN_MICROSECONDS), law::samples(MUTE_SHUT_MICROSECONDS));
        if self.since < open {
            law::ONE_Q30
        } else if self.since >= shut {
            0
        } else {
            let left = i64::from(shut.saturating_sub(self.since));
            i32::try_from((left << 30).checked_div(i64::from(shut.saturating_sub(open))).unwrap_or(0)).unwrap_or(0)
        }
    }

    /// Whether nothing sounds or is on its way.
    #[must_use]
    pub fn idle(&self) -> bool {
        !self.pulse.high()
            && self.since >= law::samples(MUTE_SHUT_MICROSECONDS)
            && self.rim.quiet(QUIET)
            && self.claves_resonator.quiet(QUIET)
            && self.envelope.value < QUIET
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

/// The envelope's time constant for a trigger of `millivolts`, on a
/// straight line between [`ENVELOPE_MICROSECONDS`]' two rows.
fn envelope_microseconds(millivolts_level: i32) -> u32 {
    let [(from, at_from), (to, at_to)] = ENVELOPE_MICROSECONDS;
    let span = i64::from(to.saturating_sub(from));
    let part = i64::from(millivolts_level.saturating_sub(from)).clamp(0, span);
    let change =
        i64::from(at_to).saturating_sub(i64::from(at_from)).saturating_mul(part).checked_div(span).unwrap_or(0);
    u32::try_from(i64::from(at_from).saturating_add(change)).unwrap_or(at_from)
}

impl Default for RimShot {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "a test, in f64"
)]
mod tests {
    extern crate std;
    use super::{CLAVES_AT_RIM_LOOP, CLAVES_LOOP, CLAVES_RAIL, Coefficients, RAIL, RIM_LOOP, Resonator, VOLT};
    use crate::synth808::law::RATE;
    use std::vec::Vec;

    /// One resonator struck by a one-volt step of one sample, rung for
    /// `seconds`: its band output, in volts.
    fn rung(coefficients: &Coefficients, rail: i32, seconds: f64) -> Vec<f64> {
        let mut resonator = Resonator::new();
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|index| {
                let input = if index == 0 { VOLT } else { 0 };
                f64::from(resonator.tick(input, coefficients, coefficients.low, rail)) / f64::from(VOLT)
            })
            .collect()
    }

    /// The mean frequency over the rising crossings of zero after the
    /// first, and the time to the last crossing whose following cycle is
    /// at least a tenth of the first's height, in seconds.
    fn measured(signal: &[f64]) -> (f64, f64) {
        let rising: Vec<f64> = signal
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
            .map(|(index, pair)| index as f64 + pair[0] / (pair[0] - pair[1]))
            .collect();
        let heights: Vec<f64> = rising
            .windows(2)
            .map(|pair| {
                let span = &signal[pair[0] as usize..pair[1] as usize];
                span.iter().fold(f64::NEG_INFINITY, |high, &value| high.max(value))
                    - span.iter().fold(f64::INFINITY, |low, &value| low.min(value))
            })
            .collect();
        let first = heights.first().copied().unwrap_or(0.0);
        let last = heights.iter().rposition(|&height| height >= first / 10.0).unwrap_or(0);
        let frequency = (rising.len() - 1) as f64 * f64::from(RATE) / (rising[rising.len() - 1] - rising[0]);
        (frequency, rising[last + 1] / f64::from(RATE))
    }

    // Verifies DEC-7774 (the validation's rim-shot/, open question 6 and
    // its question E): the rim shot's resonator IC21 rings at 450.5 Hz
    // within 1 % (measured 451.5 Hz) and falls to a tenth in about 12 ms
    // (12.7 ms); the claves' resonator with C118 in parallel with C117 at
    // 1767.6 Hz within 1 % (1760.8 Hz) and 6.9 ms (6.1 ms); the claves'
    // own, held below oscillation by R313, at 2480 Hz within 1 % (2490 Hz)
    // and 149 ms. The claves' two were the parts' own frequencies, 1.1 and
    // 1.9 % sharp, until the centre took the simulation's pull (TODO-7783
    // item 9). Each frequency is read over the first 20 ms: the claves'
    // resonator at the rim shot is ten thousand times down by 30 ms, and
    // what is left of it in whole numbers rings at another frequency (it
    // read 1,795.6 Hz over 50 ms where its ring is 1,787 Hz).
    #[test]
    fn the_rim_shot_and_claves_resonators_ring_at_the_validations_frequencies() {
        let (rim, rim_tenth) = measured(&rung(&RIM_LOOP, RAIL, 0.05));
        let (high, high_tenth) = measured(&rung(&CLAVES_AT_RIM_LOOP, RAIL, 0.02));
        let (claves, claves_tenth) = measured(&rung(&CLAVES_LOOP, CLAVES_RAIL, 0.3));
        assert!((rim / 450.5 - 1.0).abs() < 0.01, "{rim} Hz");
        assert!((high / 1_767.6 - 1.0).abs() < 0.01, "{high} Hz");
        assert!((claves / 2_480.0 - 1.0).abs() < 0.01, "{claves} Hz");
        assert!((0.010..0.014).contains(&rim_tenth), "{rim_tenth} s");
        assert!((0.005..0.008).contains(&high_tenth), "{high_tenth} s");
        assert!((0.13..0.17).contains(&claves_tenth), "{claves_tenth} s");
    }
}
