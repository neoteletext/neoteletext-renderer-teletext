//! The bass drum (specification section 4; validation `bass-drum/`).
//!
//! The trigger passes a pulse shaper (C40 ‖ R163 into R162, D53) into the
//! non-inverting input of `IC12a`, whose feedback is the bridged-T
//! ([`super::resonator`]): C41 and C42 .015 µF, R167 1 MΩ across, R166
//! 6.8 kΩ and R165 47 kΩ from the centre to ground, R161 1 MΩ into the
//! centre from the retrigger capacitor C39, and R170 470 kΩ from the
//! feedback buffer `IC12b`, whose gain BD DECAY sets. For the first 5.1 ms
//! Q43 shorts R165 and the resonator rings at 130 Hz; then at 49.4 Hz,
//! sighing down from about 60 Hz over the first hundred milliseconds, and
//! C39, emptied when Q42 turns on, pulls the centre through R161 as it
//! recharges. The output passes the tone low-pass (R171, VR5 ‖ R172 into
//! C45) and BD LEVEL.

use crate::analog::filter::OnePole;

use super::law::{self, Pulse, Taper, VOLT, attenuate, millivolts, samples};
use super::resonator::{Coefficients, Parts, RETURN_BITS, RETURN_ONE, Resonator};

/// The bridged-T with Q43 off: C41, C42, R167; the centre's R166 + R165
/// in parallel with R161 (whose far end, C39, is a voltage source); R170
/// from the feedback buffer.
///
/// Source: specification section 4 (C41 .015 µF, C42 .015 µF, R167 1 MΩ,
/// R166 6.8 kΩ, R165 47 kΩ, R161 1 MΩ, R170 470 kΩ). The return's
/// resistance is [`RETURN_FITTED`], not R170's 470 kΩ (see there).
const PARTS: Parts = Parts {
    input_side: 15_000,
    output_side: 15_000,
    across: 1_000_000,
    centre: parallel(6_800 + 47_000, R161),
    returned: RETURN_FITTED,
    return_gain: 0,
};
/// R161, from C39 to the centre, in ohms.
///
/// Source: specification section 4.
const R161: u32 = 1_000_000;
/// The centre to ground with Q43 on: R166 alone, in parallel with R161.
///
/// Source: specification section 4: Q43 "shorts R165".
const ATTACK_CENTRE: u32 = parallel(6_800, R161);
/// The return's resistance as the loop's decay behaves: 1 MΩ ÷ 2.105.
/// R167 ÷ R170 is 2.128; with it the decay to a tenth comes to 327 ms at
/// BD DECAY's middle and 1.24 s at its end, against the validation's 291
/// and 892 ms. A ratio of 2.105 gives 291 ms and 1.07 s; the op-amps'
/// own gain, which the derivation takes as endless, is the likeliest
/// cause.
///
/// Source: fitted to validation `bass-drum/results/transient-summary.csv`
/// (decay to 1/10 of the resonator, 4 V trigger: 34, 292, 872 ms at decay
/// 0, 0.5, 1).
const RETURN_FITTED: u32 = 475_059;

/// Two resistances in parallel, worked out by the compiler.
const fn parallel(first: u32, second: u32) -> u32 {
    let product = (first as u64).saturating_mul(second as u64);
    match product.checked_div((first as u64).saturating_add(second as u64)) {
        Some(value) if value <= u32::MAX as u64 => value as u32,
        _ => 0,
    }
}

/// How long Q43 is on from the trigger, in microseconds.
///
/// Source: validation `bass-drum/results/transient-summary.csv`, `q43_on_ms`
/// 5.14 to 5.15 at every trigger level (service notes page 5: "4 ms";
/// DAFx-14 section 8.1: "approximately 5 ms").
const ATTACK_MICROSECONDS: u32 = 5_140;

/// The pulse shaper: the trigger reaches the input through C40 .015 µF ‖
/// R163 100 kΩ, with R162 4.7 kΩ to ground. Its gain is R162 / (R162 +
/// R163) at rest and one at the edges: `a x + (1 - a) HP(x)`, the
/// high-pass's time constant (R162 ‖ R163) C40 = 67.3 µs.
///
/// Source: specification section 4 (C40, R163, R162; DAFx-14 section 4).
const SHAPER_REST: i32 = ((4_700_i64 << 30) / (4_700 + 100_000)) as i32;
/// See [`SHAPER_REST`]: (R162 ‖ R163) × C40, in ohms and picofarads.
const SHAPER_OHMS: u32 = parallel(4_700, 100_000);
/// C40, in picofarads.
const SHAPER_PICOFARADS: u32 = 15_000;
/// D53 holds the shaper's output at a diode's drop below ground.
///
/// Source: validation `bass-drum/README.md`: the falling edge reaches
/// -0.55 to -0.62 V.
const CLAMP: i32 = millivolts(-600);

/// `IC12a`'s swing: the resonator's output reaches 24.4 V peak to peak on an
/// accented note.
///
/// Source: validation `bass-drum/results/transient-summary.csv`,
/// `vbt_pp_max_v` 24.41 to 24.67 at 14 V.
const RAIL: i32 = millivolts(12_300);

/// What C39 pulls the centre to when Q42 turns on, and its recharge
/// through R161, C39 .033 µF: 33 ms.
///
/// Source: validation `bass-drum/results/wave-first15ms-v4_k0.5_t0.5.csv`
/// (node vrp: -11.87 V at 5.5 ms, falling back with a time constant of 33
/// to 36 ms); specification section 4 (C39, R161).
const RETRIGGER: i32 = millivolts(-11_870);
/// See [`RETRIGGER`]: R161 × C39 in microseconds.
const RETRIGGER_MICROSECONDS: u32 = 33_000;
/// The retrigger's gain into the band state: a current of (C39's voltage
/// ÷ R161) into the centre adds `-T / Cb` of it each sample (see
/// [`super::resonator`]: the band-pass from a current into the centre is
/// `-s Ca Rf / D`), in Q28 per volt.
const RETRIGGER_GAIN: i32 =
    -(((1_i128 << 28) * 1_000_000_000_000) / (15_000_i128 * R161 as i128 * law::RATE as i128)) as i32;

/// The pitch's sigh after the attack: the resonator stands `excess` hertz
/// above its own frequency, falling as `(1 - t / T)²` to it at `T` after
/// the trigger: (trigger in millivolts, excess in thousandths of a hertz,
/// T in milliseconds), at 4, 8 and 14 V.
///
/// Source: fitted to validation `bass-drum/results/frequency-v*_k0.5_t0.5.csv`
/// (the half-cycle frequency from 8 to 300 ms, least squares in the
/// excess over 49.42 Hz) at 8 and 14 V. The 4 V row is own calibration
/// to validation `transient-summary.csv` as its `f_10ms`, `f_30ms` and
/// `f_100ms` read it, the cycle nearest each time (TODO-7783 item 11):
/// 59.3, 56.0 and 49.5 Hz against 59.4, 56.0 and 49.5; the least-squares
/// row (13.67 Hz, 107 ms) gave 60.9 and 57.4 Hz at 10 and 30 ms. The
/// circuit's own cause, leakage through Q43's base (DAFx-14 section 8.2),
/// is not modelled.
const SIGH: [(i32, i32, i32); 3] = [(4_000, 11_800, 100), (8_000, 12_260, 173), (14_000, 11_920, 268)];
/// The resonator's own frequency, in thousandths of a hertz, against which
/// the sigh's excess is a share.
///
/// Source: validation `bass-drum/README.md`: settled at 49.4 Hz (49.42 in
/// the frequency tables).
const SETTLED_MILLIHERTZ: i32 = 49_420;

/// The tone low-pass: R171 220 Ω and VR5 10 kΩ ("C") in parallel with
/// R172 10 kΩ, into C45 0.1 µF.
///
/// Source: specification section 4; DAFx-14 equation 11 (`R_eq` = R171 +
/// R172 ‖ VR5·l).
const TONE_SERIES: u32 = 220;
/// See [`TONE_SERIES`]: R172.
const TONE_PARALLEL: u32 = 10_000;
/// See [`TONE_SERIES`]: VR5.
const TONE_POT: u32 = 10_000;
/// See [`TONE_SERIES`]: C45 in picofarads.
const TONE_PICOFARADS: u32 = 100_000;

/// The share of the resonator's output that reaches the output: the
/// coupling, BD LEVEL at full and the follower Q44.
///
/// Source: own calibration to validation `bass-drum/results/transient-summary.csv`,
/// `vout_pp_max_v`, the largest cycle of the output after the attack:
/// 3.494 V at a 4 V trigger and 8.804 V at 14 V, BD DECAY and BD TONE at
/// the middle (TODO-7783 items 6 and 11). The validation's
/// `wave-first15ms-v4_k0.5_t0.5.csv` gives vout as 0.46 of vbt at the
/// peaks after the attack (1.614 V for 3.518 V at 11.5 ms); 0.46 left
/// every cycle 7 % low at every trigger, the resonator's own height
/// standing that much under the simulation's, which the probe does not
/// read, so the share carries it.
const OUTPUT_SHARE: i32 = (law::ONE_Q30 as i64 * 495 / 1_000) as i32;

/// BD DECAY's feedback buffer: its gain is (R169 ‖ VR6·k) ÷ R164, R169 and
/// R164 47 kΩ, VR6 500 kΩ ("B"); C43's 33 µF in series with VR6 is a
/// short at the drum's pitch (DAFx-14 equation 6).
///
/// Source: specification section 4.
const R169: i64 = 47_000;
/// See [`R169`]: VR6.
const VR6: i64 = 500_000;

/// Q30 share of the way through the sigh, 1 at the trigger.
const SIGH_ONE: i32 = law::ONE_Q30;

/// The settings the panel gives the bass drum.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// The loop at rest and with Q43 on.
    rest: Coefficients,
    attack: Coefficients,
    /// The tone low-pass's step.
    tone: u32,
    /// BD LEVEL's gain, Q30.
    level: i32,
}

impl Settings {
    /// From the knobs' bytes.
    #[must_use]
    pub fn new(level: u8, tone: u8, decay: u8) -> Self {
        let decay = i64::from(law::share(Taper::B, decay));
        let pot = VR6.saturating_mul(decay) >> 30;
        let gain = (pot << RETURN_BITS).checked_div(R169.saturating_add(pot)).unwrap_or(0);
        let parts = Parts { return_gain: i32::try_from(gain).unwrap_or(RETURN_ONE), ..PARTS };
        let rest = Coefficients::of(&parts);
        let attack = rest.with_centre(&parts, ATTACK_CENTRE);
        // TONE clockwise is brighter: less of VR5 in circuit.
        let share = law::share(Taper::C, crate::midi::DATA_MAX.saturating_sub(tone));
        let pot = u32::try_from(i64::from(TONE_POT).saturating_mul(i64::from(share)) >> 30).unwrap_or(TONE_POT);
        let resistance = TONE_SERIES.saturating_add(parallel(TONE_PARALLEL, pot.max(1)));
        Self { rest, attack, tone: law::corner(resistance, TONE_PICOFARADS), level: law::share(Taper::A, level) }
    }
}

/// The bass drum.
#[derive(Clone, Debug)]
pub struct BassDrum {
    pulse: Pulse,
    shaper: OnePole,
    resonator: Resonator,
    tone: OnePole,
    tone_step: u32,
    /// Samples Q43 stays on.
    attack_left: u32,
    /// C39's pull on the centre, and its recharge.
    retrigger: law::Discharge,
    /// The sigh: its excess at the trigger as a share of the settled
    /// frequency (Q30), how far through it the note is (Q30, falling to
    /// zero) and the fall each sample.
    sigh_excess: i32,
    sigh_left: i32,
    sigh_step: i32,
}

/// Below this the resonator is at rest: 2 µV.
const QUIET: i32 = VOLT >> 19;

impl BassDrum {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let mut shaper = OnePole::new();
        shaper.set_cutoff(law::corner(SHAPER_OHMS, SHAPER_PICOFARADS));
        Self {
            pulse: Pulse::new(),
            shaper,
            resonator: Resonator::new(),
            tone: OnePole::new(),
            tone_step: 0,
            attack_left: 0,
            retrigger: law::Discharge::new(),
            sigh_excess: 0,
            sigh_left: 0,
            sigh_step: 0,
        }
    }

    /// Struck by a trigger of `millivolts`. Nothing the circuit keeps is
    /// emptied: the resonator rings on and the new pulse adds to it.
    pub fn strike(&mut self, millivolts_level: i32) {
        self.pulse.start(millivolts(millivolts_level));
        self.attack_left = samples(ATTACK_MICROSECONDS);
        let (excess, time) = sigh(millivolts_level);
        self.sigh_excess =
            i32::try_from((i64::from(excess) << 30).checked_div(i64::from(SETTLED_MILLIHERTZ)).unwrap_or(0))
                .unwrap_or(0);
        self.sigh_left = SIGH_ONE;
        let span = i32::try_from(samples(u32::try_from(time).unwrap_or(0).saturating_mul(1_000))).unwrap_or(1).max(1);
        self.sigh_step = SIGH_ONE.checked_div(span).unwrap_or(SIGH_ONE);
    }

    /// One sample of the voice's output before BD LEVEL's taper, with
    /// `settings`; and its level.
    #[inline]
    pub fn tick(&mut self, settings: &Settings) -> i32 {
        let trigger = self.pulse.tick();
        let shaped = attenuate(trigger, SHAPER_REST)
            .saturating_add(attenuate(self.shaper.high_pass(trigger), law::ONE_Q30 - SHAPER_REST))
            .max(CLAMP);
        let (coefficients, low) = if self.attack_left > 0 {
            self.attack_left = self.attack_left.saturating_sub(1);
            if self.attack_left == 0 {
                self.retrigger.value = RETRIGGER;
            }
            (&settings.attack, settings.attack.low)
        } else {
            (&settings.rest, self.swept(settings.rest.low))
        };
        let pulled = gain_q28(self.retrigger.tick(RETRIGGER_FALL), RETRIGGER_GAIN);
        let band = self.resonator.tick(shaped, coefficients, low, RAIL);
        // The retrigger's current is a second input into the band state.
        self.resonator.push(pulled, RAIL);
        let resonator = shaped.saturating_add(band).clamp(-RAIL, RAIL);
        if self.tone_step != settings.tone {
            self.tone_step = settings.tone;
            self.tone.set_cutoff(settings.tone);
        }
        let toned = self.tone.low_pass(resonator);
        attenuate(attenuate(toned, OUTPUT_SHARE), settings.level)
    }

    /// `Fa` with the sigh: the resonator's own times the frequency's
    /// ratio, squared.
    fn swept(&mut self, low: i32) -> i32 {
        if self.sigh_left <= 0 {
            return low;
        }
        self.sigh_left = self.sigh_left.saturating_sub(self.sigh_step).max(0);
        let left = self.sigh_left;
        // excess × left² in Q30, then (1 + it)².
        let excess = attenuate(attenuate(self.sigh_excess, left), left);
        let ratio = law::ONE_Q30.saturating_add(excess);
        attenuate_wide(attenuate_wide(low, ratio), ratio)
    }

    /// Whether nothing sounds or is on its way.
    #[must_use]
    pub fn idle(&self) -> bool {
        !self.pulse.high() && self.attack_left == 0 && self.resonator.quiet(QUIET) && self.retrigger.value > -QUIET
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

impl Default for BassDrum {
    fn default() -> Self {
        Self::new()
    }
}

/// C39's recharge each sample.
const RETRIGGER_FALL: i32 = law::fall(RETRIGGER_MICROSECONDS);

/// The sigh's excess (thousandths of a hertz) and its length
/// (milliseconds) for a trigger of `millivolts`, on straight lines
/// between [`SIGH`]'s rows.
fn sigh(millivolts_level: i32) -> (i32, i32) {
    let mut found = (SIGH[0].1, SIGH[0].2);
    for pair in SIGH.windows(2) {
        let &[(from, excess_from, time_from), (to, excess_to, time_to)] = pair else { continue };
        if millivolts_level >= from {
            let span = to.saturating_sub(from);
            let part = millivolts_level.min(to).saturating_sub(from);
            let along = |first: i32, last: i32| {
                first.saturating_add(last.saturating_sub(first).saturating_mul(part).checked_div(span).unwrap_or(0))
            };
            found = (along(excess_from, excess_to), along(time_from, time_to));
        }
    }
    found
}

/// `value × gain` for a gain in Q28 of either sign.
#[inline]
fn gain_q28(value: i32, gain: i32) -> i32 {
    crate::analog::fixed::mul_high(value, gain).saturating_mul(1 << 4)
}

/// `value × gain` for a gain in Q30 below two.
#[inline]
fn attenuate_wide(value: i32, gain: i32) -> i32 {
    crate::analog::fixed::mul_high(value, gain).saturating_mul(1 << 2)
}
