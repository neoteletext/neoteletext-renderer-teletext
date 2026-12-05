//! The cymbal (specification section 10; validation
//! `metal-oscillators-cymbal/`; Werner, Abel and Smith, ICMC-SMC 2014,
//! cited as "ICMC").
//!
//! The metal source's two bands feed three swing-type amplifiers: band 1
//! into VCA1 (Q18), whose envelope CY DECAY sets; band 2 into VCA2 (Q17),
//! fed from envelope 2 and from envelope 1; band 2 into VCA3 (Q16), whose
//! envelope is short. Each amplifier's output passes its own high-pass;
//! CY TONE sets how much of the third band reaches the output buffer
//! against the first two.
//!
//! The envelopes follow the structure ICMC sets out (sections 6 and 7):
//! the attack smoother, then envelope 1's capacitor C41 discharged
//! through R93 and CY DECAY, buffered, into a high shelf (EG 1.2) and a
//! divider (EG 1.3); envelope 2 (C40 into C39) and envelope 3 (C38 with
//! C37), whose loads are fitted here.

use crate::analog::filter::{OnePole, StateVariable};

use super::law::{
    self, Discharge, Pair, PairShares, Pulse, RAIL, SoftClip, Taper, VOLT, attenuate, gain, millivolts, ratio_q24,
    rc_share, swing,
};
use super::metal::Metal;

/// The attack smoother: a one-pole filter of the trigger less `V_BE`, with
/// `V_BE` 0.7258 V and a time constant of 0.10244 ms.
///
/// Source: ICMC section 6, equation 6, its fitted constants.
const SMOOTHER_DROP: i32 = millivolts(726);
/// See [`SMOOTHER_DROP`]: the time constant, in ohms and picofarads whose
/// product is 102.44 µs.
const SMOOTHER: (u32, u32) = (10_244, 10_000);
/// The envelopes' diodes conduct from 0.5899 V.
///
/// Source: ICMC section 7, `V_on`, its fitted constant.
const DIODE_ON: i32 = millivolts(590);
/// Envelope 1's emitter follower Q20 drops 0.6195 V.
///
/// Source: ICMC section 7, its fitted `V_BE`.
const FOLLOWER_DROP: i32 = millivolts(620);
/// Envelope 1's capacitor C41 1 µF discharges through R93 470 kΩ and CY
/// DECAY's VR2 2 MΩ ("B").
///
/// Source: specification section 10; ICMC equation 9.
const C41_PICOFARADS: u64 = 1_000_000;
/// See [`C41_PICOFARADS`].
const R93: u64 = 470_000;
/// See [`C41_PICOFARADS`].
const VR2: u64 = 2_000_000;
/// EG 1.2: R104 22 kΩ and R105 33 kΩ with C45 2.2 µF, a gain of R104 ÷
/// (R104 + R105) = 0.4 with a time constant of (R104 ‖ R105) C45 =
/// 29.0 ms; EG 1.3: the divider R89 R91 ÷ (R89 R91 + R89 R92 + R91 R92) =
/// 0.189 (R89 10 kΩ, R91 and R92 33 kΩ).
///
/// Source: ICMC equations 10 and 11; specification section 10.
const SHELF_GAIN: i32 = ((1_i64 << 30) * 22 / 55) as i32;
/// See [`SHELF_GAIN`]: (R104 ‖ R105) in ohms and C45 in picofarads.
const SHELF: (u32, u32) = (13_200, 2_200_000);
/// See [`SHELF_GAIN`].
const DIVIDER_GAIN: i32 = ((1_i64 << 30) * 330 / 1_749) as i32;
/// Envelope 2: C40 1 µF into R88 33 kΩ into C39 0.47 µF, which R90 33 kΩ
/// and VCA2's supply draw down, 66 kΩ in all.
///
/// Source: specification section 10 (C40, R88, C39, R90); the load fitted
/// so that C39 peaks at 2.43 V 24 ms after a 7 V trigger (validation
/// `metal-oscillators-cymbal/results/cymbal-summary.csv`: e2b 2.50 V at
/// 21 ms).
const ENVELOPE_TWO: PairShares = PairShares {
    into_first: rc_share(33_000, 1_000_000),
    into_second: rc_share(33_000, 470_000),
    first_leak: 0,
    second_leak: rc_share(66_000, 470_000),
};
/// Envelope 3: C38 1 µF, with R87 22 kΩ in series with C37 2.2 µF across
/// it, and R94 39 kΩ and VCA3's supply drawing it down, 82 kΩ in all.
///
/// Source: specification section 10 (C38, R87, C37, R94); the load fitted
/// so that C38 falls to a tenth 262 ms after a 7 V trigger (validation:
/// e3 at 5.78 V at 1.2 ms, a tenth at 262 to 263 ms).
const ENVELOPE_THREE: PairShares = PairShares {
    into_first: rc_share(22_000, 1_000_000),
    into_second: rc_share(22_000, 2_200_000),
    first_leak: rc_share(82_000, 1_000_000),
    second_leak: 0,
};

/// The swing-type amplifiers' lower edge: each swings between its
/// envelope and this, so what it passes is the envelope less it.
///
/// Source: ICMC section 8.3, equation 14 and Table 1: the lower edge is
/// 0.47 V at an envelope of 1.5 V and 0.57 V above 3 V. Own calibration:
/// 0.3 V is taken throughout, because at 0.45 V and above the share of
/// EG 1.3 that holds VCA2 open (see [`joined`]) falls under the edge and
/// band 2 stops following CY DECAY (fitted against validation
/// `cymbal-summary.csv`, 5 December 2026: the output's decays then miss
/// by up to 18 % against 11 % at 0.3 V).
const LOWER_EDGE: i32 = millivolts(300);

/// The high-passes: 1, the Sallen-Key with Q25 (C48 and C59 .0015 µF, R124
/// 22 kΩ, R127 82 kΩ): 2.50 kHz, Q 0.97; 2, `IC5b`'s (C51 and C52 .001 µF,
/// R113 and R107 18 kΩ, a gain of 2): 8.84 kHz, Q 1; 3, `IC5a`'s third
/// order (C49 .0033 µF into R106 6.8 kΩ, 7.09 kHz, then C53 and C54
/// .001 µF, R108 and R109 18 kΩ, a gain of 2.77): 8.84 kHz, Q 4.35.
///
/// Source: specification section 10 (parts); the Sallen-Key's textbook
/// equations; validation `ac-summary.csv` (high-pass 1 -3 dB at 2.17 kHz;
/// 2 +7.2 dB at 12.2 kHz; 3 +22.7 dB at 10.19 kHz).
const HIGH_PASS_ONE: (u32, i64, i32) = (2_500_000, 97, ratio_q24(BAND_TRIM[0], 1_000));
/// See [`HIGH_PASS_ONE`].
const HIGH_PASS_TWO: (u32, i64, i32) = (8_840_000, 100, ratio_q24(2 * BAND_TRIM[1], 1_000));
/// See [`HIGH_PASS_ONE`].
const HIGH_PASS_THREE: (u32, i64, i32) = (8_840_000, 435, ratio_q24(277 * BAND_TRIM[2], 100_000));
/// Each band's level against the high-passes' own gains, in thousandths:
/// the swing-type amplifiers' real heights rest on the 2SC945's
/// saturation, which [`swing`] does not model.
///
/// Source: own calibration to validation `cymbal-summary.csv`, fitted
/// with [`OUTPUT_GAIN`] on 5 December 2026 (TODO-7783 items 1 and 2) so
/// that the worst miss of the fourteen figures is least: the output's
/// heights and decays to a tenth (5 ms windows) at 7 V and CY TONE's
/// middle, 4.28, 3.95, 3.86 and 4.19 V and 265, 420, 580 and 820 ms at CY
/// DECAY 0, 0.25, 0.5 and 1; at CY DECAY 0.25, 2.40 V and 635 ms at CY
/// TONE none and 4.82 V and 185 ms at full; at 14 V and CY DECAY 0.5,
/// 8.70 V and 990 ms. Built: 3.95 V throughout and 250, 375, 595 and
/// 865 ms; 2.43 V and 605 ms, 5.10 V and 205 ms; 9.4 V and 1,055 ms.
/// The output's last tenth is a flat tail (at CY DECAY full it stands
/// between 0.10 and 0.14 of the peak from 520 to 860 ms), so a few
/// percent of balance move a decay by a hundred milliseconds or more; the
/// balance is taken in the middle of the span where every decay is
/// within 11 %.
const BAND_TRIM: [i64; 3] = [136, 422, 230];
/// See [`HIGH_PASS_ONE`]: the third's first section.
const HIGH_PASS_THREE_FIRST: (u32, u32) = (6_800, 3_300);

/// The tone stage: band 3 comes from `IC5a` through C55 and R112 22 kΩ
/// to VR4's pin 1, which grounds through the share of VR4's 20 kΩ ("B")
/// between it and the grounded wiper, and goes on through R119 22 kΩ to
/// the summing node; bands 1 and 2 come through R121 and R120, 10 kΩ each,
/// to pin 3's side, which grounds through R125 2.2 kΩ and the rest of
/// VR4, and goes on through R129 15 kΩ. The summing node is held at
/// `IC6`'s virtual ground through C90, so what each band gives the output
/// is the current through R119 or R129: its node's divider, the source's
/// resistance against the shunt and the resistor to the summing node in
/// parallel, over that resistor. Each band of the pair is loaded by the
/// other's 10 kΩ.
///
/// Source: validation `metal-oscillators-cymbal/cy.cir`, the tone stage
/// (R112, R119, R120, R121, R125, R129, `RVR4a`, `RVR4b`, C90 into
/// `IC6`'s inverting input); specification section 10. Taken as resistors
/// with the summing node at ground, which holds above C90's corner with
/// the network (see [`BUFFER_HIGH_PASS`]).
const R112: i64 = 22_000;
/// See [`R112`].
const R119: i64 = 22_000;
/// See [`R112`]: R120 and R121.
const R120: i64 = 10_000;
/// See [`R112`].
const R129: i64 = 15_000;
/// See [`R112`].
const R125: i64 = 2_200;
/// See [`R112`].
const VR4: i64 = 20_000;

/// The output buffer IC6: C90 .01 µF into its inverting input, a
/// high-pass whose resistance is the tone network's as the summing node
/// sees it, (R119 + VR4's pin-1 share ‖ R112) ‖ (R129 + (R125 + the rest)
/// ‖ R120 ‖ R121): 10.2, 11.3 and 10.9 kΩ at CY TONE none, middle and
/// full, taken at the middle's 11.3 kΩ, 1.41 kHz; and R128 470 kΩ ‖ C77
/// 220 pF ‖ CY LEVEL's VR6 100 kΩ ("A") in its feedback, a low-pass at
/// 8.8 kHz with LEVEL full. (R118 47 kΩ biases the non-inverting input
/// and is no part of the signal's path.)
///
/// Source: validation `metal-oscillators-cymbal/cy.cir` (C90 from the
/// summing node to `IC6`'s inverting input; R118 from its non-inverting
/// input to ground); specification section 10.
const BUFFER_HIGH_PASS: (u32, u32) = (11_300, 10_000);
/// See [`BUFFER_HIGH_PASS`]: (R128 ‖ VR6) and C77.
const BUFFER_LOW_PASS: (u32, u32) = (82_500, 220);
/// The gain from the tone node to the output, Q24.
///
/// Source: own calibration to validation `cymbal-summary.csv`, with
/// [`BAND_TRIM`] (3.86 Vpp at a 7 V trigger, CY DECAY and CY TONE at the
/// middle, LEVEL full, and the other heights it names).
const OUTPUT_GAIN: i32 = ratio_q24(6_341, 1_000);

/// The output's swing.
const OUTPUT_CLIP: SoftClip = SoftClip::new(RAIL);

/// CY LEVEL: VR6 100 kΩ ("A") in the buffer's feedback, in parallel with
/// R128 470 kΩ.
///
/// Source: specification section 10.
const LEVEL_FIXED: u32 = 470_000;
/// See [`LEVEL_FIXED`].
const LEVEL_POT: u32 = 100_000;

/// The settings the panel gives the cymbal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// C41's fall each sample.
    decay: i32,
    /// The tone stage's shares of bands 1 and 2 and of band 3, Q30.
    tone: (i32, i32),
    level: i32,
}

impl Settings {
    /// From the knobs' bytes.
    #[must_use]
    pub fn new(level: u8, tone: u8, decay: u8) -> Self {
        let decay = i64::from(law::share(Taper::B, decay));
        let ohms = R93.saturating_add((VR2.saturating_mul(decay.unsigned_abs())) >> 30);
        let microseconds = ohms.saturating_mul(C41_PICOFARADS) / 1_000_000;
        // TONE clockwise lets more of band 3 through.
        let share = i64::from(law::share(Taper::B, tone));
        let three_to_ground = (VR4.saturating_mul(share)) >> 30;
        let twelve_to_ground = (VR4.saturating_sub(three_to_ground)).saturating_add(R125);
        let parallel = |first: i64, second: i64| {
            first.saturating_mul(second).checked_div(first.saturating_add(second)).unwrap_or(0)
        };
        // A band's current into the summing node, as a share of what its
        // source would drive through R129 alone, Q30.
        let current = |shunt: i64, source: i64, onward: i64| {
            let load = parallel(shunt, onward);
            let node = (load << 30).checked_div(source.saturating_add(load)).unwrap_or(0);
            i32::try_from(node.saturating_mul(R129).checked_div(onward).unwrap_or(0)).unwrap_or(0)
        };
        let twelve = current(parallel(twelve_to_ground, R120), R120, R129);
        let three = current(three_to_ground, R112, R119);
        Self {
            decay: law::fall(u32::try_from(microseconds).unwrap_or(u32::MAX)),
            tone: (twelve, three),
            level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, level)),
        }
    }
}

/// The cymbal.
#[derive(Clone, Debug)]
pub struct Cymbal {
    pulse: Pulse,
    smoother: OnePole,
    c41: Discharge,
    shelf: OnePole,
    two: Pair,
    three: Pair,
    high_passes: [StateVariable; 3],
    third_first: OnePole,
    buffer_high: OnePole,
    buffer_low: OnePole,
}

/// Below this the voice is at rest.
const QUIET: i32 = VOLT >> 16;

impl Default for Cymbal {
    fn default() -> Self {
        Self::new()
    }
}

impl Cymbal {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let pole = |(ohms, picofarads): (u32, u32)| {
            let mut filter = OnePole::new();
            filter.set_cutoff(law::corner(ohms, picofarads));
            filter
        };
        let high = |(millihertz, q, _): (u32, i64, i32)| {
            let mut filter = StateVariable::new();
            filter.set(law::step(millihertz), law::damping(q));
            filter
        };
        Self {
            pulse: Pulse::new(),
            smoother: pole(SMOOTHER),
            c41: Discharge::new(),
            shelf: pole(SHELF),
            two: Pair::new(),
            three: Pair::new(),
            high_passes: [high(HIGH_PASS_ONE), high(HIGH_PASS_TWO), high(HIGH_PASS_THREE)],
            third_first: pole(HIGH_PASS_THREE_FIRST),
            buffer_high: pole(BUFFER_HIGH_PASS),
            buffer_low: pole(BUFFER_LOW_PASS),
        }
    }

    /// Struck by a voicing board trigger of `millivolts`.
    pub fn strike(&mut self, millivolts_level: i32) {
        self.pulse.start(millivolts(millivolts_level));
    }

    /// One sample of the voice's output.
    #[inline]
    pub fn tick(&mut self, settings: &Settings, metal: &Metal) -> i32 {
        let trigger = self.pulse.tick();
        let smooth = self.smoother.low_pass(trigger.saturating_sub(SMOOTHER_DROP).max(0));
        let charge = smooth.saturating_sub(DIODE_ON);
        // Each envelope's diode charges its capacitor while the smoothed
        // trigger is above it.
        self.c41.charge(charge);
        if charge > self.two.first {
            self.two.first = charge;
        }
        if charge > self.three.first {
            self.three.first = charge;
        }
        let one = self.c41.tick(settings.decay).saturating_sub(FOLLOWER_DROP).max(0);
        let top_one = self.shelf.low_pass(attenuate(one, SHELF_GAIN)).saturating_sub(LOWER_EDGE);
        let top_two = joined(self.two_tick(), attenuate(one, DIVIDER_GAIN)).saturating_sub(LOWER_EDGE);
        let top_three = self.three.tick(&ENVELOPE_THREE).saturating_sub(LOWER_EDGE);
        let [first, second, third] = &mut self.high_passes;
        let band_one = gain(first.tick(swing(metal.band_one, top_one)).high, HIGH_PASS_ONE.2);
        let band_two = gain(second.tick(swing(metal.band_two, top_two)).high, HIGH_PASS_TWO.2);
        let lowered = self.third_first.high_pass(swing(metal.band_two, top_three));
        let band_three = gain(third.tick(lowered).high, HIGH_PASS_THREE.2);
        let (twelve, three) = settings.tone;
        let toned = attenuate(band_one.saturating_add(band_two), twelve).saturating_add(attenuate(band_three, three));
        let buffered = self.buffer_low.low_pass(self.buffer_high.high_pass(toned));
        attenuate(OUTPUT_CLIP.apply(gain(buffered, OUTPUT_GAIN)), settings.level)
    }

    /// Envelope 2's C39.
    fn two_tick(&mut self) -> i32 {
        let _ = self.two.tick(&ENVELOPE_TWO);
        self.two.second
    }

    /// Whether nothing sounds or is on its way.
    #[must_use]
    pub fn idle(&self) -> bool {
        !self.pulse.high()
            && self.c41.value < QUIET.saturating_add(FOLLOWER_DROP)
            && self.two.first < QUIET
            && self.two.second < QUIET
            && self.three.first < QUIET
            && self.three.second < QUIET
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

/// VCA2's supply: envelope 2 through R90 33 kΩ and EG 1.3 through R92
/// meet at one node, through the amplifier's diodes: the higher of the
/// two, EG 1.3 at [`ONE_THREE_SHARE`] of itself.
///
/// Source: specification section 10 (R90, R92; ICMC footnote 17: "two
/// envelope sources ... additional capacitors to ground around the
/// diodes"); the share fitted to validation `cymbal-summary.csv` (band 2
/// to a tenth in 265, 435, 575 and 900 ms at CY DECAY 0, 0.25, 0.5 and
/// 1): band 2's part of the output then falls to a tenth in 225, 375, 610
/// and 975 ms (5 ms windows, the last at least a tenth of the largest).
fn joined(two: i32, one_three: i32) -> i32 {
    two.max(attenuate(one_three, ONE_THREE_SHARE))
}
/// See [`joined`].
const ONE_THREE_SHARE: i32 = (law::ONE_Q30 as i64 * 90 / 100) as i32;
