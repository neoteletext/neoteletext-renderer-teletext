//! The controls' laws: what each slider's position means in hertz,
//! octaves and seconds on each model, and the arithmetic that turns an
//! interval in octaves into a frequency.
//!
//! The service notes and manuals give the ends of most ranges and a few calibration
//! points; how a slider travels between the ends they do not say. Each
//! figure below names its document, and each law between two documented
//! ends says that it is an own choice and why.

use crate::analog::envelope::ENVELOPE_ONE;

use super::patch::SLIDER_MAX;
pub use crate::analog::octave::{OCTAVE, OCTAVE_BITS, cents, keys, octaves, raise};

/// A value between two ends for a slider's position, along the cube of
/// the position: `low + (high - low) * (slider / 127)³`.
///
/// Source: own choice of the law for the times of both models' envelopes.
/// The service notes give only the ends. A straight line would put half of every
/// range in the slider's first tenth of a second; the pure exponential
/// between ends 2,000 to 8,000 times apart puts the slider's middle at
/// 0.07 to 0.15 s. The cube lies between what the two reference programs
/// measured show at a quarter, a half and three quarters of the travel
/// (the validation table in the instrument's rdm record), and keeps both
/// ends exact.
#[must_use]
pub fn cubic(low: u32, high: u32, slider: u8) -> u32 {
    const FULL: u64 = (SLIDER_MAX as u64).pow(3);
    let position = u64::from(slider.min(SLIDER_MAX));
    let span = u64::from(high.saturating_sub(low));
    let raised = span.saturating_mul(position.pow(3)).saturating_add(FULL / 2) / FULL;
    low.saturating_add(u32::try_from(raised).unwrap_or(u32::MAX))
}

/// A value between two ends for a slider's position, along an
/// exponential: `low * (high / low)^(slider / 127)`, given the whole
/// interval from low to high in octaves.
#[must_use]
pub fn exponential(low: u32, octaves: i32, slider: u8) -> u32 {
    raise(low, share(octaves, slider))
}

/// `amount * slider / 127`, rounded towards zero.
#[must_use]
pub fn share(amount: i32, slider: u8) -> i32 {
    const FULL: i64 = SLIDER_MAX as i64;
    let product = i64::from(amount).saturating_mul(i64::from(slider.min(SLIDER_MAX))) / FULL;
    i32::try_from(product).unwrap_or(0)
}

/// `amount * part / whole`, rounded towards zero; nothing for a whole of
/// zero.
#[must_use]
pub fn share_of(amount: i32, part: i32, whole: i32) -> i32 {
    let product = i64::from(amount).saturating_mul(i64::from(part)).checked_div(i64::from(whole));
    i32::try_from(product.unwrap_or(0)).unwrap_or(0)
}

/// A slider's position as a level in Q30: 127 is one.
#[must_use]
pub fn level(slider: u8) -> i32 {
    share(ENVELOPE_ONE, slider)
}

/// What differs between the two models, but for the oscillator's clock
/// and the envelope's kind, which the voice holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Law {
    /// The cutoff with the slider at 0, the key at middle C and nothing
    /// modulating, in thousandths of a hertz.
    pub cutoff_base: u32,
    /// The octaves the cutoff slider covers from 0 to 127.
    pub cutoff_span: i32,
    /// The lowest and highest cutoff the filter chip reaches, in
    /// thousandths of a hertz.
    pub cutoff_bounds: (u32, u32),
    /// The octaves the envelope at its peak moves the cutoff with its
    /// slider at 127.
    pub cutoff_envelope: i32,
    /// The octaves the low-frequency oscillator at its peak moves the
    /// cutoff either way with its slider at 127.
    pub cutoff_lfo: i32,
    /// The interval the low-frequency oscillator at its peak moves the
    /// pitch either way with its slider at 127, in octaves.
    pub pitch_lfo: i32,
    /// The attack's shortest and longest time, in millionths of a second.
    pub attack: (u32, u32),
    /// The decay's and the release's shortest and longest time.
    pub decay: (u32, u32),
    /// The low-frequency oscillator's lowest rate in thousandths of a
    /// hertz, and the octaves to its highest.
    pub lfo_rate: (u32, i32),
    /// The longest delay of the low-frequency oscillator, in millionths
    /// of a second.
    pub lfo_delay: u32,
    /// The high-pass filter's cutoff at each position of its switch, in
    /// thousandths of a hertz; zero is no filter.
    pub hpf: [u32; 4],
    /// Whether position 0 of the high-pass switch lifts the bass.
    pub bass_boost: bool,
}

/// The base-two logarithm of 10,000 in octaves: the cutoff's range of 5
/// Hz to 50 kHz.
///
/// Source: log₂ 10,000 = 13.287712.
const LOG2_TEN_THOUSAND: i32 = octaves(13_287_712, 1_000_000);

/// synth106.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const synth106: Law = Law {
    // Source: JUNO-106 service notes, page 1, Specifications: "VCF CUTOFF
    // FREQ. 5Hz to 50kHz". Own choice: that the slider alone covers that
    // range, exponentially, as the chip's converter makes of a voltage
    // (AMSynths, "All about the IR3109 chip": "anti-log circuitry").
    //
    // AN OPEN CONFLICT. The notes' adjustment 7-1 (page 19: test program
    // 3, FREQ 6.3, RES 10, KYBD 10, key C4) trims every voice to "248Hz
    // (B3 pitch)", and 8-1 trims C6 to 992 Hz. This law gives 1,650 Hz
    // and 6,600 Hz there: the two octaves between them hold, and both
    // stand 2.7 octaves high. No exponential through both ends of the
    // specification passes through 248 Hz at 6.3 of 10. One hung from
    // that point with its top at 50 kHz (20.7 octaves for the slider)
    // was tried and withdrawn: it is flat at 5 Hz from 0 to 3.6 of 10
    // and 41 Hz at the middle, which no synth106 is.
    //
    // What the notes settle of the reading of 7-1:
    // - The key follow turns about C4, so KYBD 10 adds nothing there:
    //   page 1, "KEY FOLLOW +3/-2 octaves", on the keyboard of page 19's
    //   KEY DESIGNATION, C2 to C7, whose C4 is the third C (the owner's
    //   manual, printed page 16: at 8' the "(C) 3rd from the lowest
    //   falls on the Middle C").
    // - FREQ 6.3 is the slider's step 80 of 127: the table's other odd
    //   values are such steps too (1.3 is 16, 5 is 64).
    // - Nothing else moves the cutoff in program 3: ENV 0, LFO 0.
    // What they do not give is how many octaves the processor adds for
    // the slider's travel: it sums the slider, the envelope, the
    // oscillator, the key follow and the bender (page 9) and sends the
    // sum through a 12-bit converter (page 8), and that sum's scale is
    // in its program alone. So the assumption that fails may be this
    // law's own: that the specification's 5 Hz to 50 kHz is the slider's
    // travel, where it may be the range of the whole sum.
    //
    // What would settle it: the frequency of a real synth106's
    // oscillating filter at three or more known positions of the slider
    // with KYBD 10 at C4, from a recording or a measurement; or a
    // service document or manual that gives the slider's octaves. A sealed run
    // of one reference program has 248 Hz at step 49 and 2,729 Hz at
    // step 80, 14.2 octaves for the slider, near this law and 3.5
    // octaves above the notes at step 80.
    cutoff_base: 5_000,
    cutoff_span: LOG2_TEN_THOUSAND,
    cutoff_bounds: (5_000, 50_000_000),
    // Source: the same Specifications: "ENV MOD. ±14 octaves", "LFO MOD.
    // ±3.5 octaves" (VCF), "LFO MOD. ±400 cents" (DCO).
    cutoff_envelope: 14 * OCTAVE,
    cutoff_lfo: octaves(7, 2),
    pitch_lfo: cents(400),
    // Source: the same Specifications: "ATTACK TIME 1.5ms to 3s", "DECAY
    // TIME 1.5ms to 12s", "RELEASE TIME 1.5ms to 12s".
    attack: (1_500, 3_000_000),
    decay: (1_500, 12_000_000),
    // Source: the same Specifications: "LFO RATE 0.1Hz to 30Hz", "DELAY
    // TIME 0 to 3s". Own choice: the rate is exponential in the slider
    // and the delay a straight line. The octaves are log₂ 300 = 8.228819.
    lfo_rate: (100, octaves(8_228_819, 1_000_000)),
    lfo_delay: 3_000_000,
    // Source: JUNO-106 service notes, jack board schematic (page 15):
    // the switch IC3 puts C11, 4,700 pF, or C10, 0.015 µF, in series
    // with 47 kΩ into the summing amplifier IC4a: 1 / (2 π R C) is 720.5
    // Hz and 225.8 Hz. Position 1 is flat and position 0 lifts the bass
    // (owner's manual, printed page 18).
    hpf: [0, 0, 225_800, 720_500],
    bass_boost: true,
};

/// synth60.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const synth60: Law = Law {
    // Source: JUNO-60 service notes, page 24. Adjustment 8-2: test patch
    // 84 (FREQ 3 of 10, RES 10, KYBD 0) is trimmed to 248 Hz. Adjustment
    // 8-7: patch 87 (FREQ 3.5) under the full LFO swings "between
    // 40-50Hz and 4-5kHz", whose middle is 450 Hz: half a division of
    // the slider is log₂ (450 / 248) = 0.86 octave, so the ten divisions
    // cover 17.2 octaves and the slider's foot is 248 Hz less 5.16
    // octaves, 6.94 Hz.
    cutoff_base: 6_940,
    cutoff_span: octaves(172, 10),
    // Source: JUNO-6 service notes, page 1, Specifications, of the same
    // filter circuit: "VCF 4Hz to 40kHz".
    cutoff_bounds: (4_000, 40_000_000),
    // Source: JUNO-60 service notes, adjustment 8-9: patch 93 (FREQ 0,
    // ENV 10, sustain 10) is trimmed to "approx. 30kHz": log₂ (30,000 /
    // 6.94) = 12.08 octaves (the JUNO-6 service notes' Specifications say "ENV
    // modulation (10 octaves max.)" and "LFO modulation (6 octaves
    // max.)"). Adjustment 8-7 above: from 45 Hz to 4.5 kHz
    // is ±3.32 octaves.
    cutoff_envelope: octaves(1_208, 100),
    cutoff_lfo: octaves(332, 100),
    // Source: JUNO-60 service notes, page 14, "Master Oscillators":
    // "Variable range: LFO ±300 cents".
    pitch_lfo: cents(300),
    // Source: JUNO-60 service notes, page 1, Specifications: "ATTACK
    // Time (1ms - 3s)", "DECAY Time (2ms - 12s)", "RELEASE Time (2ms -
    // 12s)".
    attack: (1_000, 3_000_000),
    decay: (2_000, 12_000_000),
    // Source: the same Specifications: "LFO RATE (0.3 - 20Hz)"; the
    // octaves are log₂ (20 / 0.3) = 6.058894. The delay is adjustment
    // 7-4's (page 24), which every instrument was trimmed to: with DELAY
    // TIME at 10 the modulation "2 seconds later, begins to reappear";
    // the Specifications say "DELAY TIME (0 - 1.5s)".
    lfo_rate: (300, octaves(6_058_894, 1_000_000)),
    lfo_delay: 2_000_000,
    // Source: JUNO-60 service notes, chorus board schematic (page 11),
    // "HPF": the switch IC5 passes the signal straight on at position 0,
    // and at positions 1, 2 and 3 through C29, 0.022 µF, C28, 0.01 µF,
    // or C27, 0.0047 µF (the table of HPF A and B against 0 to 3 beside
    // it, and the numbers at the switch's outputs). After the capacitor
    // stand R66, 470 kΩ, to ground and R69, 33 kΩ, into the amplifier
    // IC6: 1 / (2 π R C) with R the two side by side, 30.8 kΩ, is 234.6
    // Hz, 516.2 Hz and 1,098.2 Hz. Own reading: that IC6's input stands
    // at ground, as the 33 kΩ at its output (R78) against the 33 kΩ at
    // its input says it does; if it did not, the corners would be 15 Hz
    // to 72 Hz and the switch would do nothing to hear.
    hpf: [0, 234_600, 516_200, 1_098_200],
    bass_boost: false,
};

/// synth60's arpeggio rate with its RATE knob at 0, in thousandths of a
/// hertz, and the octaves to its rate at 127.
///
/// Source: the JUNO-60 technical specifications,
/// `synthesizer-reference/juno/writeups/roland-support-juno-60-technical-specifications.txt`,
/// under ARPEGGIO: "RATE Knob (1.5Hz~50Hz)". Own choice: the rate is exponential in the knob, as the
/// low-frequency oscillator's is ([`Law::lfo_rate`]). The octaves are
/// log₂ (50 ÷ 1.5) = 5.058894.
pub const ARPEGGIO_RATE: (u32, i32) = (1_500, octaves(5_058_894, 1_000_000));

/// synth60's arpeggio steps a second, in thousandths, at its RATE knob's
/// `knob` (0 to 127).
#[must_use]
pub fn arpeggio_millihertz(knob: u8) -> u32 {
    exponential(ARPEGGIO_RATE.0, ARPEGGIO_RATE.1, knob)
}

/// synth106's portamento: the time its pitch takes to glide an octave
/// with the PORTAMENTO knob at its top, in thousandths of a second.
///
/// Source: own choice. The Juno-106 manual says only that the knob
/// "determines the time required to change pitches" (printed page 23),
/// and the service notes only that the divide data sums the key with the
/// portamento (page 8): no time is published. Three seconds an octave
/// puts the knob's top at a slow slide across the keyboard.
pub const PORTAMENTO_LONGEST_MILLISECONDS: u64 = 3_000;

/// synth106's frames a second: its processor's cycle of 4.17 ms.
const FRAMES_PER_SECOND: u64 = (super::voice::TICK_RATE / super::voice::FRAME_TICKS) as u64;

/// How far synth106's portamento moves the pitch in a frame, in octaves
/// (Q24), at its PORTAMENTO knob's `knob` (0 to 127, above as 127):
/// `i32::MAX`, no glide, at 0.
///
/// Own law: the glide moves at a steady rate in octaves, as a processor
/// stepping its divide data towards the key's would, and its time an
/// octave is the longest times the square of the knob's travel, `T(v) =
/// 3 s × (v ÷ 127)²`, so that the lower half of the knob, under 0.75 s an
/// octave, has room for the short glides most played.
#[must_use]
pub fn portamento_step(knob: u8) -> i32 {
    let travel = u64::from(knob.min(SLIDER_MAX));
    let full = u64::from(SLIDER_MAX).pow(2);
    // OCTAVE ÷ (frames a second × T in seconds), T = longest × travel² ÷ full.
    let per_second = u64::from(OCTAVE.cast_unsigned()).saturating_mul(THOUSANDTHS).saturating_mul(full);
    let frames = FRAMES_PER_SECOND.saturating_mul(PORTAMENTO_LONGEST_MILLISECONDS).saturating_mul(travel.pow(2));
    per_second.checked_div(frames).map_or(i32::MAX, |step| i32::try_from(step.max(1)).unwrap_or(i32::MAX))
}

/// Thousandths in a whole.
const THOUSANDTHS: u64 = 1_000;

#[cfg(test)]
#[allow(clippy::cast_precision_loss, clippy::arithmetic_side_effects, reason = "a test, in f64")]
mod tests {
    use super::{OCTAVE, arpeggio_millihertz, cubic, portamento_step};

    // Verifies the portamento's own law: at the top, an octave in 3 s, a
    // step of the 240 frames a second; at half travel a quarter of that
    // time; at 0, no glide.
    #[test]
    fn the_portamento_law() {
        let seconds = |knob| f64::from(OCTAVE) / f64::from(portamento_step(knob)) / 240.0;
        assert!((seconds(127) - 3.0).abs() < 1e-3, "{}", seconds(127));
        let half = 3.0 * (64.0f64 / 127.0).powi(2);
        assert!((seconds(64) / half - 1.0).abs() < 1e-3, "{}", seconds(64));
        assert_eq!(portamento_step(0), i32::MAX);
    }

    // Verifies the arpeggio's rate keeps the specification's ends, 1.5 Hz
    // and 50 Hz, to a thousandth.
    #[test]
    fn the_arpeggio_rate_keeps_its_ends() {
        assert_eq!(arpeggio_millihertz(0), 1_500);
        let top = f64::from(arpeggio_millihertz(127));
        assert!((top / 50_000.0 - 1.0).abs() < 1e-3, "{top}");
    }

    #[test]
    fn the_cube_keeps_both_ends() {
        assert_eq!((cubic(1_500, 12_000_000, 0), cubic(1_500, 12_000_000, 127)), (1_500, 12_000_000));
        assert_eq!(cubic(0, 1_000, 255), 1_000);
    }
}
