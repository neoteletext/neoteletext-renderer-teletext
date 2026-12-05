//! The six-oscillator metal source the cowbell, cymbal and hi-hats share
//! (specification section 9; validation `metal-oscillators-cymbal/`), and
//! the cowbell (specification section 12; validation `cowbell/`).
//!
//! Six Schmitt-trigger oscillators run all the time; a trigger never
//! touches them. Their square waves meet at one node through 120 kΩ each,
//! which the two band-passes of IC3 split into a band near 3.4 kHz and one
//! near 6.9 kHz. Oscillators 5 and 6, trimmed to 800 and 540 Hz, also
//! gate the cowbell's two amplifiers.

use crate::analog::LEVEL;
use crate::analog::filter::StateVariable;
use crate::analog::fixed::scale;
use crate::analog::oscillator::{Oscillator, waveform};

use super::law::{self, ONE_Q30, RAIL, SoftClip, Taper, VOLT, attenuate, gain, millivolts, ratio_q24};

/// The oscillators' frequencies, in thousandths of a hertz: 1 to 4 at the
/// chip's typical thresholds, 5 and 6 trimmed by TM2 and TM1 to the
/// service notes' 1.25 ms and 1.85 ms.
///
/// Source: validation `metal-oscillators-cymbal/results/oscillators.csv`,
/// case "trimmed" (ICMC page 1455: 205.3, 369.6, 304.4, 522.7 Hz; 800 and
/// 540 Hz).
pub const FREQUENCIES: [u32; 6] = [205_070, 369_060, 303_960, 521_430, 800_020, 540_620];
/// The share of each cycle an oscillator is high, as a width in units of
/// 2⁻³² cycle: 48.16 % for 1 to 4, 48.79 % for 5 and 6, which carry the
/// cowbell's dividers.
///
/// Source: validation `metal-oscillators-cymbal/results/oscillators.csv`
/// (`duty_percent`, case "trimmed").
const WIDTHS: [u32; 6] = [width(4_816), width(4_816), width(4_816), width(4_816), width(4_879), width(4_879)];

/// A width of `hundredths` of a per cent.
const fn width(hundredths: u64) -> u32 {
    ((hundredths << 32) / 10_000) as u32
}

/// The node's swing for one oscillator's: each swings 0 to 5 V into 120
/// kΩ, the six meeting over R53 1 kΩ, so the node moves by 5 V ÷ 126 for
/// each (its whole swing 0.238 V; validation 0.236 V). An oscillator's
/// wave peaks at ±[`LEVEL`], so half the step, Q31 of that.
///
/// Source: specification section 9 (R35 to R50 120 kΩ, R53 1 kΩ; the
/// MC14584B's 5 V swing).
const NODE_SHARE: i32 = ((2_500_i64 * VOLT as i64 / 1_000 / 126) << 31 >> 24) as i32;

/// Band-pass 1, `IC3a`: 3406 Hz, Q 6.26, 22.86 dB at its peak; band-pass 2,
/// `IC3b`: 6882 Hz, Q 6.19, 23.91 dB.
///
/// Source: validation `metal-oscillators-cymbal/results/ac-summary.csv`.
const BAND_ONE: (u32, i64, i32) = (3_406_000, 626, ratio_q24(1_392, 626));
/// See [`BAND_ONE`]: the gain is the peak's 15.67 against the filter's
/// band output, whose peak is Q.
const BAND_TWO: (u32, i64, i32) = (6_882_000, 619, ratio_q24(1_567, 619));

/// What the source gives each voice that shares it, at one sample.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Metal {
    /// Band-pass 1's output, in volts.
    pub band_one: i32,
    /// Band-pass 2's output, in volts.
    pub band_two: i32,
    /// Whether oscillators 5 and 6 are low, as shares of the sample, Q30:
    /// what turns the cowbell's amplifiers off.
    pub low_five: i32,
    /// See [`Metal::low_five`].
    pub low_six: i32,
}

/// From twice an oscillator's peak to Q30: a low oscillator's
/// `LEVEL - pulse` is twice its peak.
const LOW_SCALE: i32 = 1 << (30 - LEVEL.trailing_zeros() - 1);

/// The source.
#[derive(Clone, Debug)]
pub struct Source {
    oscillators: [Oscillator; 6],
    band_one: StateVariable,
    band_two: StateVariable,
}

impl Default for Source {
    fn default() -> Self {
        Self::new()
    }
}

impl Source {
    /// The oscillators started together, as at power on.
    #[must_use]
    pub fn new() -> Self {
        let oscillators = core::array::from_fn(|index| {
            let mut oscillator = Oscillator::new();
            oscillator.enable(waveform::PULSE);
            oscillator.set_step(law::step(FREQUENCIES.get(index).copied().unwrap_or(0)));
            oscillator.set_width(WIDTHS.get(index).copied().unwrap_or(0));
            oscillator
        });
        let band = |(millihertz, q, _): (u32, i64, i32)| {
            let mut filter = StateVariable::new();
            filter.set(law::step(millihertz), law::damping(q));
            filter
        };
        Self { oscillators, band_one: band(BAND_ONE), band_two: band(BAND_TWO) }
    }

    /// One sample.
    #[inline]
    pub fn tick(&mut self) -> Metal {
        let mut node = 0i32;
        let mut pulses = [0i32; 6];
        for (oscillator, pulse) in self.oscillators.iter_mut().zip(&mut pulses) {
            *pulse = oscillator.tick(None).pulse;
            node = node.saturating_add(scale(*pulse, NODE_SHARE));
        }
        let low = |pulse: i32| LEVEL.saturating_sub(pulse).saturating_mul(LOW_SCALE);
        let [_, _, _, _, five, six] = pulses;
        Metal {
            band_one: gain(self.band_one.tick(node).band, BAND_ONE.2),
            band_two: gain(self.band_two.tick(node).band, BAND_TWO.2),
            low_five: low(five),
            low_six: low(six),
        }
    }
}

/// The cowbell's envelope: C9 0.47 µF, charged from the voicing board's
/// trigger through R122 and D2 to 0.844 of it less 0.485 V (5.2 V at
/// 6.78 V, 11.2 V at 13.9 V), with R82 33 kΩ in series with C34 1 µF
/// across it and the amplifiers' 100 kΩ feeds drawing it down,
/// [`COWBELL_NETWORK`] in all.
///
/// Source: specification section 12 (C9, R82, C34); validation
/// `cowbell/results/transient-summary.csv` (`envelope_peak_v` 5.235 and
/// 11.249), a straight line through the two.
const COWBELL_SLOPE: i32 = (ONE_Q30 as i64 * 844 / 1_000) as i32;
/// See [`COWBELL_SLOPE`].
const COWBELL_OFFSET: i32 = millivolts(-485);
/// The envelope's network: R82 33 kΩ joining C9 0.47 µF and C34 1 µF,
/// and C9 drawn down by 500 kΩ throughout and by the amplifiers' feeds
/// through their diodes D3 and D4, 110 kΩ above 0.35 V
/// ([`COWBELL_FEED`]). An accented cowbell's envelope falls faster for
/// its height than a plain one's (at 100 ms 0.135 of its peak against
/// 0.154), which a leak through a resistor alone cannot give.
///
/// Source: specification section 12 (R82, C9, C34, D3, D4); the leaks
/// own calibration to validation `cowbell/results/envelope-v4.3_level1.csv`
/// and `envelope-v13.9_level1.csv` (C9 from 5 to 195 ms at both
/// triggers, least squares in the logarithm: every point within 6 %; one
/// leak of 140 kΩ, the earlier fit, left the accented envelope 20 to 30 %
/// high from 50 ms on; TODO-7783 item 8).
const COWBELL_NETWORK: law::PairShares = law::PairShares {
    into_first: law::rc_share(33_000, 470_000),
    into_second: law::rc_share(33_000, 1_000_000),
    first_leak: law::rc_share(500_000, 470_000),
    second_leak: 0,
};
/// The feeds' draw on C9 above [`COWBELL_FEED_ON`]: T ÷ (110 kΩ × C9).
///
/// Source: see [`COWBELL_NETWORK`].
const COWBELL_FEED: i32 = law::rc_share(110_000, 470_000);
/// See [`COWBELL_FEED`].
const COWBELL_FEED_ON: i32 = millivolts(350);

/// What the amplifiers' gates take off the envelope: the cowbell's output
/// falls faster than C9, as if 0.45 V less of it passed.
///
/// Source: fitted to validation `cowbell/results/transient-summary.csv`:
/// the output at 20, 50 and 100 ms is 0.28, 0.16 and 0.10 of its peak
/// where C9 is 0.31, 0.20 and 0.14 of its own; less 0.45 V, which the
/// output's decay to a tenth (108 ms) fits best, C9 gives 0.25, 0.12
/// and 0.06. With the feeds' leak of [`COWBELL_NETWORK`] it still fits
/// both triggers best: the output's decays to a tenth come to 98 and
/// 140 ms (2 ms windows) against 108 and 142 ms; at 0.3 V and 0.15 V the
/// accented decay is 164 and 194 ms.
const COWBELL_GATE_DROP: i32 = millivolts(450);

/// The cowbell's band-pass `IC2b`: 861 Hz, Q 5.28, from the amplifiers'
/// nodes to the buffered output with CB LEVEL full 5.95 dB at its peak
/// (1.98), and the 540 Hz tone 15 dB below the 800 Hz one.
///
/// Source: validation `cowbell/results/ac-summary.csv`.
const COWBELL_BAND: (u32, i64) = (861_000, 528);
/// The gain from the band output to the voice's output, Q24: the
/// validation's 1.98 against the filter's Q, and the own calibration to
/// its 3.16 Vpp at 4.3 V (`output_pp_max_v` 3.155; 7.25 Vpp then at
/// 13.9 V against 7.205).
const COWBELL_GAIN: i32 = ratio_q24(198 * 375, 528 * 1_000);

/// The output buffer's swing.
const OUTPUT_CLIP: SoftClip = SoftClip::new(RAIL);

/// CB LEVEL: VR5 5 kΩ ("A") under R116 8.2 kΩ.
///
/// Source: specification section 12.
const LEVEL_FIXED: u32 = 8_200;
/// See [`LEVEL_FIXED`].
const LEVEL_POT: u32 = 5_000;

/// The settings the panel gives the cowbell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CowbellSettings {
    level: i32,
}

impl CowbellSettings {
    /// From the knob's byte.
    #[must_use]
    pub fn new(level: u8) -> Self {
        Self { level: law::level_gain(LEVEL_FIXED, LEVEL_POT, law::share(Taper::A, level)) }
    }
}

/// The cowbell.
#[derive(Clone, Debug)]
pub struct Cowbell {
    envelope: law::Pair,
    /// The remainder of the feeds' draw ([`COWBELL_FEED`]).
    feed_fraction: u32,
    band: StateVariable,
}

impl Default for Cowbell {
    fn default() -> Self {
        Self::new()
    }
}

impl Cowbell {
    /// At rest.
    #[must_use]
    pub fn new() -> Self {
        let mut band = StateVariable::new();
        band.set(law::step(COWBELL_BAND.0), law::damping(COWBELL_BAND.1));
        Self { envelope: law::Pair::new(), feed_fraction: 0, band }
    }

    /// Struck by a voicing board trigger of `millivolts`.
    pub fn strike(&mut self, millivolts_level: i32) {
        let peak = attenuate(millivolts(millivolts_level), COWBELL_SLOPE).saturating_add(COWBELL_OFFSET);
        self.envelope.first = self.envelope.first.max(peak);
    }

    /// One sample of the voice's output.
    #[inline]
    pub fn tick(&mut self, settings: CowbellSettings, metal: &Metal) -> i32 {
        let above = self.envelope.first.saturating_sub(COWBELL_FEED_ON).max(0);
        let drawn = crate::analog::fixed::accumulate(above, COWBELL_FEED, 31, &mut self.feed_fraction);
        self.envelope.first = self.envelope.first.saturating_sub(drawn);
        let c9 = self.envelope.tick(&COWBELL_NETWORK).saturating_sub(COWBELL_GATE_DROP).max(0);
        // Each amplifier passes the envelope while its oscillator is low.
        let gates = metal.low_five.saturating_add(metal.low_six);
        let fed = crate::analog::fixed::mul_high(c9, gates).saturating_mul(1 << 2);
        let output = gain(self.band.tick(fed).band, COWBELL_GAIN);
        attenuate(OUTPUT_CLIP.apply(output), settings.level)
    }

    /// Whether nothing sounds: neither capacitor stands above the gates'
    /// drop, and since charge only flows down from there, none will again
    /// until the next hit. (Below it the feeds' leak has stopped and the
    /// rest falls slowly, (C9 + C34) × 500 kΩ.)
    #[must_use]
    pub fn idle(&self) -> bool {
        self.envelope.first.max(self.envelope.second) < COWBELL_GATE_DROP
    }

    /// Empties it.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}
