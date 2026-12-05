//! The low, mid and high toms and their congas (specification section 6;
//! validation `tom/`, the low pair).
//!
//! Each is one circuit with a switch (LT/LC, MT/MC, HT/HC): the trigger
//! strikes a bridged-T resonator whose output `IC15b` (`IC17b`, `IC18b`) inverts
//! and returns to the centre through a resistor equal to the one across
//! the capacitors, so that the decay depends on the input side's capacitor
//! alone ([`super::resonator`]); TUNING sets the centre's resistance, and
//! two germanium diodes across part of it raise the pitch while the swing
//! is large. The tom position adds a capacitor on the output side and a
//! burst of the "pink" noise; the conga position leaves both out.
//!
//! The diodes' sweep is the validation's with its generic germanium model,
//! the specification's default (its open question 4); with the silicon
//! diode Werner's dissertation assumes there is none ([`SILICON_SWEEP`]).

use crate::analog::filter::OnePole;

use super::law::{self, Discharge, Pulse, RAIL, SoftClip, Taper, VOLT, attenuate, gain, millivolts, ratio_q24};
use super::resonator::{Coefficients, Parts, RETURN_ONE, Resonator};

/// One of the three circuits' parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Circuit {
    /// The input side's capacitor at the tom and at the conga, picofarads.
    input_side: [u32; 2],
    /// The output side's capacitor at the tom and at the conga.
    output_side: [u32; 2],
    /// The excitation's capacitor.
    excitation: u32,
    /// The mixer's input capacitor.
    mixer: u32,
    /// The noise envelope's capacitor.
    noise_envelope: u32,
    /// The noise low-pass's resistor and capacitor.
    noise_filter: (u32, u32),
}

/// The low tom and conga.
///
/// Source: specification section 6, table "Part": C76 .056 µF; C78
/// .012 µF, with C77 .047 µF in parallel at LT; C73 .0068 µF; C81
/// .047 µF; C72 .039 µF; R222 22 kΩ, C75 .018 µF.
pub const LOW: Circuit = Circuit {
    input_side: [56_000, 56_000],
    output_side: [59_000, 12_000],
    excitation: 6_800,
    mixer: 47_000,
    noise_envelope: 39_000,
    noise_filter: (22_000, 18_000),
};
/// The mid tom and conga.
///
/// Source: specification section 6: C90 .027 µF with C89 .0082 µF in
/// parallel at MT (PHD Table 2.2, "C89 + C90 0.0352 µF"); C92 .012 µF
/// with C91 .027 µF at MT; C86 .0027 µF; C96 .039 µF; C85 .033 µF; R250
/// 22 kΩ, C88 .015 µF.
pub const MID: Circuit = Circuit {
    input_side: [35_200, 27_000],
    output_side: [39_000, 12_000],
    excitation: 2_700,
    mixer: 39_000,
    noise_envelope: 33_000,
    noise_filter: (22_000, 15_000),
};
/// The high tom and conga.
///
/// Source: specification section 6: C103 .027 µF; C105 .0056 µF with
/// C104 .022 µF at HT; C99 .0027 µF; C108 .033 µF; C100 .033 µF; R278
/// 22 kΩ, C102 .01 µF.
pub const HIGH: Circuit = Circuit {
    input_side: [27_000, 27_000],
    output_side: [27_600, 5_600],
    excitation: 2_700,
    mixer: 33_000,
    noise_envelope: 33_000,
    noise_filter: (22_000, 10_000),
};

/// The resistors every circuit shares: across the capacitors and the
/// return (R228 and R230, 820 kΩ each); the centre's R231 1 kΩ and the
/// TUNING potentiometer VR11 500 Ω ("B"); the excitation's R226 22 kΩ;
/// the mixer's R234 47 kΩ; the noise transistor's bias R218 2.2 MΩ.
///
/// Source: specification section 6.
const ACROSS: u32 = 820_000;
/// See [`ACROSS`].
const CENTRE_FIXED: u32 = 1_000;
/// See [`ACROSS`].
const TUNING_POT: u32 = 500;
/// See [`ACROSS`].
const EXCITATION_OHMS: u32 = 22_000;
/// See [`ACROSS`].
const MIXER_OHMS: u32 = 47_000;
/// See [`ACROSS`].
const NOISE_BIAS_OHMS: u64 = 2_200_000;

/// D56 holds the excitation at a diode's drop below ground.
///
/// Source: specification section 6 ("D56 clamp to ground").
const CLAMP: i32 = millivolts(-600);

/// The excitation's share that reaches the resonator, Q24, at the tom
/// and the conga: the divider R225 and R224, which SW8 puts in parallel
/// with R226 at the tom and to ground at the conga.
///
/// Source: own calibration to validation `tom/results/transient-summary.csv`
/// (resonator 5.22 Vpp for the low tom and 4.00 Vpp for the low conga at
/// TUNING 0.5 and 4 V); the network's own reading is uncertain
/// (specification section 6: "R, uncertain").
const EXCITATION_SHARE: [i32; 2] = [ratio_q24(356, 1_000), ratio_q24(49, 1_000)];
/// The mixer's gain from the resonator to the output at LEVEL full, Q24.
///
/// Source: own calibration to validation `tom/results/transient-summary.csv`
/// (3.67 Vpp output for 5.22 Vpp of resonator, low tom, TUNING 0.5, 4 V).
const MIXER_GAIN: i32 = ratio_q24(895, 1_000);

/// The diodes' sweep: how far above its own frequency the resonator rings
/// at the trigger, as a share in thousandths, at TUNING's share 0, 0.5
/// and 1 (from VR11's ground end), at the tom and at the conga, for a
/// 14 V trigger. It falls with the swing, here as e^(-t / 57 ms), and
/// grows as the square of the trigger.
///
/// Source: fitted to validation `tom/results/transient-summary.csv`
/// (germanium diodes, 14 V: the low tom 25.9 %, 22.9 % ... at 10 ms and
/// 15.8 %, 12.1 % at 50 ms; the low conga 11.9 %, 4.7 %, 2.0 % at 10 ms),
/// and the 4 V runs for the square (low tom, TUNING 0.5: 1.7 % at 10 ms
/// against 21.3 % at 14 V). The mid and high toms take the low tom's,
/// their centres swinging as much for their output (Rf ω Ca 24.5 and 25.3
/// against the low tom's 25.4); the mid and high congas the low conga's.
const SWEEP: [[i32; 3]; 2] = [[318, 254, 198], [142, 56, 24]];
/// How far above the parts' own frequency the germanium diodes hold each
/// circuit once it has settled, as a share in ten-thousandths, at
/// TUNING's share 0, 0.5 and 1 (from VR11's ground end), at the tom and
/// at the conga: what the diodes still conduct at a small swing, in
/// parallel with part of the centre's resistance. With the validation's
/// silicon diodes the low tom settles at 86.5 Hz, the parts' own
/// frequency; with its germanium diodes at 88.4 Hz.
///
/// Source: own calibration to validation `tom/results/transient-summary.csv`
/// (`f_late` at 4 V, germanium: the low tom 99.4, 88.4 and 80.5 Hz, the
/// low conga 219.7, 195.7 and 178.1 Hz, at `tune` 0, 0.5 and 1) against
/// the parts' frequencies as this build gives them without it (96.93,
/// 86.94 and 79.12 Hz; 214.57, 192.05 and 175.20 Hz); validation
/// `tom/README.md` for the silicon diodes' 86.5 Hz (TODO-7783 item 5).
/// The mid and high circuits take the low pair's, as for [`SWEEP`]: the
/// same diodes across the same resistors.
const SETTLED: [[i32; 3]; 2] = [[255, 168, 174], [239, 190, 166]];
/// Ten-thousandths in one.
const TEN_THOUSAND: i64 = 10_000;
/// The trigger the sweep's table is at, in millivolts.
const SWEEP_TRIGGER: i64 = 14_000;
/// The sweep's time constant, in microseconds.
const SWEEP_MICROSECONDS: u32 = 57_000;
/// With silicon diodes (Werner's dissertation, Appendix C: IS 2.52 nA)
/// the validation finds no sweep at all. Kept as the alternative; not
/// used.
///
/// Source: validation `tom/README.md`.
#[expect(
    dead_code,
    reason = "the brief keeps the silicon diodes' reading documented beside the germanium one, which is the default"
)]
pub const SILICON_SWEEP: [[i32; 3]; 2] = [[0; 3]; 2];

/// The pink noise burst at the tom: Q52 passes the noise more as C72
/// falls through R218, most at half its charge; its height at the output,
/// Q24 of the pink noise, at LEVEL full.
///
/// Source: own calibration to validation `tom/README.md`: 5 to 8 mV RMS
/// added to the low tom's output, rising from 20 ms to a peak near 100
/// ms; the shape 4u(1 - u) of the envelope's share u is own choice. The
/// burst comes to 6.5 mV RMS at its height, 50 to 100 ms after a plain
/// low tom.
const NOISE_GAIN: i32 = ratio_q24(72, 100);

/// The mixer's swing.
const OUTPUT_CLIP: SoftClip = SoftClip::new(RAIL);

/// LEVEL: a 100 kΩ "A" potentiometer in the mixer's feedback, in parallel
/// with 470 kΩ (R235).
///
/// Source: specification section 6.
const LEVEL_FIXED: u32 = 470_000;
/// See [`LEVEL_FIXED`].
const LEVEL_POT: u32 = 100_000;

/// Thousandths in one.
const THOUSAND: i64 = 1_000;

/// The settings the panel gives one tom circuit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// The loop at the tom and at the conga.
    loops: [Coefficients; 2],
    /// The sweep's share at a 14 V trigger, Q30, at each.
    sweep: [i32; 2],
    /// The settled rise's share, Q30, at each ([`SETTLED`]).
    settled: [i32; 2],
    /// LEVEL's gain, Q30.
    level: i32,
}

impl Settings {
    /// From the knobs' bytes, for `circuit`.
    #[must_use]
    pub fn new(circuit: &Circuit, level: u8, tuning: u8) -> Self {
        // TUNING clockwise is higher: less of VR11 in the centre.
        let share = law::share(Taper::B, crate::midi::DATA_MAX.saturating_sub(tuning));
        let pot = u32::try_from(i64::from(TUNING_POT).saturating_mul(i64::from(share)) >> 30).unwrap_or(TUNING_POT);
        let loop_of = |position: usize| {
            Coefficients::of(&Parts {
                input_side: circuit.input_side.get(position).copied().unwrap_or(0),
                output_side: circuit.output_side.get(position).copied().unwrap_or(0),
                across: ACROSS,
                centre: CENTRE_FIXED.saturating_add(pot),
                returned: ACROSS,
                return_gain: RETURN_ONE,
            })
        };
        // On straight lines between TUNING's shares 0, 0.5 and 1, a row
        // in parts of `whole`, as a share in Q30.
        let along_row = |row: &[i32; 3], whole: i64| {
            let half = law::ONE_Q30 >> 1;
            let &[at_zero, at_half, at_one] = row;
            let (first, second, along) = if share < half {
                (at_zero, at_half, share.saturating_mul(2))
            } else {
                (at_half, at_one, share.saturating_sub(half).saturating_mul(2))
            };
            let parts = i64::from(first)
                .saturating_add(i64::from(second.saturating_sub(first)).saturating_mul(i64::from(along)) >> 30);
            i32::try_from((parts << 30).checked_div(whole).unwrap_or(0)).unwrap_or(0)
        };
        Self {
            loops: [loop_of(0), loop_of(1)],
            sweep: [along_row(&SWEEP[0], THOUSAND), along_row(&SWEEP[1], THOUSAND)],
            settled: [along_row(&SETTLED[0], TEN_THOUSAND), along_row(&SETTLED[1], TEN_THOUSAND)],
            level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, level)),
        }
    }
}

/// One tom circuit.
#[derive(Clone, Debug)]
pub struct Tom {
    circuit: Circuit,
    /// 0 for the tom, 1 for the conga: the switch as the last hit set it.
    position: usize,
    pulse: Pulse,
    excitation: OnePole,
    resonator: Resonator,
    mixer: OnePole,
    sweep: Discharge,
    noise_envelope: Discharge,
    noise_peak: i32,
    noise_fall: i32,
    noise_filter: OnePole,
}

/// Below this the voice is at rest: 2 µV.
const QUIET: i32 = VOLT >> 19;
/// The sweep's fall each sample.
const SWEEP_FALL: i32 = law::fall(SWEEP_MICROSECONDS);

impl Tom {
    /// At rest.
    #[must_use]
    pub fn new(circuit: Circuit) -> Self {
        let mut excitation = OnePole::new();
        excitation.set_cutoff(law::corner(EXCITATION_OHMS, circuit.excitation));
        let mut mixer = OnePole::new();
        mixer.set_cutoff(law::corner(MIXER_OHMS, circuit.mixer));
        let mut noise_filter = OnePole::new();
        noise_filter.set_cutoff(law::corner(circuit.noise_filter.0, circuit.noise_filter.1));
        let microseconds = NOISE_BIAS_OHMS.saturating_mul(u64::from(circuit.noise_envelope)) / 1_000_000;
        Self {
            circuit,
            position: 0,
            pulse: Pulse::new(),
            excitation,
            resonator: Resonator::new(),
            mixer,
            sweep: Discharge::new(),
            noise_envelope: Discharge::new(),
            noise_peak: 0,
            noise_fall: law::fall(u32::try_from(microseconds).unwrap_or(u32::MAX)),
            noise_filter,
        }
    }

    /// Struck by a trigger of `millivolts`, at the conga if `conga`.
    pub fn strike(&mut self, millivolts_level: i32, conga: bool, settings: &Settings) {
        self.position = usize::from(conga);
        let trigger = millivolts(millivolts_level);
        self.pulse.start(trigger);
        // The sweep as the square of the trigger against the table's.
        let level = (i64::from(millivolts_level) << 15) / SWEEP_TRIGGER;
        let square = (level.saturating_mul(level)) >> 15;
        let sweep = settings.sweep.get(self.position).copied().unwrap_or(0);
        self.sweep.charge(i32::try_from((i64::from(sweep).saturating_mul(square)) >> 15).unwrap_or(0));
        if !conga {
            self.noise_envelope.value = law::ONE_Q30;
            self.noise_peak = law::ONE_Q30;
        }
    }

    /// One sample of the voice's output, given the pink noise `pink`.
    #[inline]
    pub fn tick(&mut self, settings: &Settings, pink: i32) -> i32 {
        let trigger = self.pulse.tick();
        let excitation = gain(
            self.excitation.high_pass(trigger).max(CLAMP),
            EXCITATION_SHARE.get(self.position).copied().unwrap_or(0),
        );
        let coefficients = settings.loops.get(self.position).copied().unwrap_or_default();
        let settled = settings.settled.get(self.position).copied().unwrap_or(0);
        let ratio = law::ONE_Q30.saturating_add(settled).saturating_add(self.sweep.tick(SWEEP_FALL));
        let low = wide(wide(coefficients.low, ratio), ratio);
        let resonator =
            excitation.saturating_add(self.resonator.tick(excitation, &coefficients, low, RAIL)).clamp(-RAIL, RAIL);
        let mut mixed = gain(self.mixer.high_pass(resonator), MIXER_GAIN);
        if self.noise_envelope.value > 0 {
            let charge = self.noise_envelope.tick(self.noise_fall);
            // 4u(1 - u), most at half.
            let shape = attenuate(charge, law::ONE_Q30.saturating_sub(charge)).saturating_mul(4);
            let noise = self.noise_filter.low_pass(pink);
            mixed = mixed.saturating_add(gain(attenuate(noise, shape), NOISE_GAIN));
        }
        let _ = self.circuit;
        attenuate(OUTPUT_CLIP.apply(mixed), settings.level)
    }

    /// Whether nothing sounds or is on its way.
    #[must_use]
    pub fn idle(&self) -> bool {
        !self.pulse.high() && self.resonator.quiet(QUIET) && self.noise_envelope.value < (law::ONE_Q30 >> 12)
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new(self.circuit);
    }
}

/// `value × gain` for a gain in Q30 below two.
#[inline]
fn wide(value: i32, gain: i32) -> i32 {
    crate::analog::fixed::mul_high(value, gain).saturating_mul(1 << 2)
}
