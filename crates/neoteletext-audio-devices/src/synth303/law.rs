//! The controls' laws and the circuit's figures: what each knob's place
//! means in amperes, octaves, seconds and levels.
//!
//! The figures come from the specification filed with the instrument's
//! documents (`synthesizer-reference/tb-303/specification.md`, cited here
//! as "specification" with its section), which names the service notes'
//! page or the schematic's component for each, and from the circuit
//! simulations beside it (`synthesizer-reference/tb-303/validation/`, cited by file). Where a
//! figure was fitted to a simulation's table, or chosen, its constant says
//! so and why.
//!
//! What a law works out with a division or a product wider than a word
//! belongs where a control changes, and says so; nothing here runs for
//! each sample but [`raise`].

use crate::analog::diode::{SLOPE_BITS, UNIT};
use crate::analog::envelope::ENVELOPE_ONE;
use crate::analog::filter::ONE_Q28;
use crate::analog::fixed::{mul_high_unsigned, scale};
pub use crate::analog::octave::{CENTS, OCTAVE, OCTAVE_BITS, SEMITONES, cents, keys, octaves};
use crate::analog::octave::{ONE_Q30, square_root};
use crate::analog::{Oversampling, frequency};
use crate::midi::DATA_MAX;

/// How many times the output rate the voice runs at. The ladder's pairs
/// bend, and what they make of the oscillator's edges folds back from the
/// rate; and at four times the output rate the ladder's integrator gains
/// are small enough for its equations to settle in the passes they are
/// given, however far the envelope and the accent open it.
///
/// It is also what carries the filter's own oscillation above the CUT OFF
/// FREQ knob's range ([`LOOP_LIFT_FITTED`]), which reaches 39 kHz at
/// [`CURRENT_CEILING`]: that is below half the voice's rate, 96 kHz, so
/// the ladder makes it where the circuit does, and the decimators that
/// bring the voice to the output rate take off what of it lies above the
/// output's band, as they do the oscillator's harmonics. Nothing is done
/// to it before them.
///
/// Source: own choice, as synthd's ladder, whose measurements were the
/// reason for it there. For the oscillation: own choice, measured on this
/// filter standing in oscillation at every 10 uA from 340 to 630 uA and
/// brought to the output rate by the voice's two decimators: below 20 kHz
/// nothing of it is left above the measurement's floor, 93 dB below the
/// oscillation, until 570 uA, and from there its fifth harmonic, folded
/// from the voice's rate, 80 to 86 dB below it. An oscillation between 24
/// and 28 kHz (360 to 440 uA) leaves an image between 20 and 24 kHz, as
/// any sound there does at the decimators' edge. The alternatives: a
/// ceiling below the output's band, as a rate of 16 kHz was, stops the
/// current at 343 uA where the circuit goes on to 630; eight times the
/// output rate doubles the voice's cost for the 6 dB the fifth harmonic
/// would then fall further.
pub const OVERSAMPLING: Oversampling = Oversampling::FourTimes;
/// The voice's rate in hertz.
pub const RATE: u32 = OVERSAMPLING.rate();
/// The rate the envelopes, the accent's network and the controls' laws
/// run at: the output rate, once for each sample of output.
pub const CONTROL_RATE: u32 = crate::SAMPLE_RATE;

/// One volt in the fixed point the control circuits' voltages are kept
/// in, Q24: the 12 V rail is then inside a word eight times over.
pub const VOLT: i32 = 1 << 24;
/// Millionths in one.
const MILLION: i128 = 1_000_000;

/// A voltage in millionths of a volt, in [`VOLT`]s.
const fn microvolts(microvolts: i64) -> i32 {
    over(product(&[microvolts as i128, VOLT as i128]), MILLION) as i32
}

/// The product of whole numbers, held to the largest: what the laws
/// multiply are resistances in ohms, voltages in millionths of a volt and
/// powers of two, a few at a time, which 127 bits hold with room.
const fn product(factors: &[i128]) -> i128 {
    let mut product: i128 = 1;
    let mut rest = factors;
    while let [factor, others @ ..] = rest {
        product = product.saturating_mul(*factor);
        rest = others;
    }
    product
}

/// A quotient rounded towards zero; nothing for a divisor of nothing.
const fn over(numerator: i128, denominator: i128) -> i128 {
    match numerator.checked_div(denominator) {
        Some(quotient) => quotient,
        None => 0,
    }
}

/// A whole number held to a word.
const fn word(value: i128) -> i32 {
    if value > i32::MAX as i128 {
        i32::MAX
    } else if value < i32::MIN as i128 {
        i32::MIN
    } else {
        value as i32
    }
}

// ---------------------------------------------------------------------
// The exponential of the oscillator and of the filter's control.
// ---------------------------------------------------------------------

/// Sixty-fourths of an octave: the table's steps.
const TABLE_BITS: u32 = 6;
/// Bits of an interval below a step of the table.
const REST_BITS: u32 = OCTAVE_BITS - TABLE_BITS;
/// The natural logarithm of two in Q14.
///
/// Source: ln 2 = 0.693147180559945, times 2¹⁴, rounded.
const LN2_Q14: u32 = 11_357;
/// The right shift that makes the rest of an interval, times
/// [`LN2_Q14`], its natural logarithm in Q32.
const LOG_SHIFT: u32 = OCTAVE_BITS + 14 - 32;

/// The largest ratio below two in Q30, to which [`raise`] holds its ratio
/// before doubling it into a word. In the last few units of an interval
/// below a whole octave, the table's rounding and [`LN2_Q14`]'s, which
/// is rounded up, make the ratio two itself, whose double is nothing in a
/// word: the step collapsed to zero there, and the oscillator or the
/// filter whose control stood on it stopped. synthd, whose converter this
/// is too, was found silent so on every B (TODO-8182).
const RATIO_BELOW_TWO: u32 = u32::MAX >> 1;
const _: () = assert!(RATIO_BELOW_TWO as u64 == 2 * ONE_Q30 - 1);

/// 2^(k/64) in Q30 for k from 0 to 63: each is a product of the square
/// root of two taken one to six times.
///
/// Source: computed here; the roots are whole square roots of numbers in
/// Q60, so each entry is within a few units of 2⁻³⁰ of its value.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
const SIXTY_FOURTHS: [u32; 1 << TABLE_BITS] = {
    // roots[i] = 2^(1 / 2^(i+1)).
    let mut roots = [0u64; TABLE_BITS as usize];
    let mut value = 2 * ONE_Q30;
    let mut index = 0;
    while index < roots.len() {
        value = square_root((value as u128) << 30) as u64;
        roots[index] = value;
        index += 1;
    }
    let mut table = [0u32; 1 << TABLE_BITS];
    let mut entry = 0;
    while entry < table.len() {
        let mut ratio = ONE_Q30;
        let mut bit = 0;
        while bit < roots.len() {
            // The top bit of the entry's number is the half octave.
            if entry & (1 << (roots.len() - 1 - bit)) != 0 {
                ratio = (ratio * roots[bit]) >> 30;
            }
            bit += 1;
        }
        table[entry] = ratio as u32;
        entry += 1;
    }
    table
};

/// `step * 2^octaves` for an interval in octaves with [`OCTAVE_BITS`] of
/// fraction, held to a word: the oscillator's antilog converter and the
/// filter's. It is within a hundredth of a cent of the exponential for a
/// step of 16 bits or more, takes no division and no 64-bit product, and
/// runs for every sample of output.
#[inline]
#[must_use]
pub fn raise(step: u32, octaves: i32) -> u32 {
    let whole = octaves >> OCTAVE_BITS;
    let fraction = (octaves & (OCTAVE - 1)).cast_unsigned();
    let coarse = SIXTY_FOURTHS.get((fraction >> REST_BITS) as usize).copied().unwrap_or(ONE_Q30 as u32);
    // The rest is below a sixty-fourth of an octave: y = rest * ln 2 is
    // below 0.011, and e^y = 1 + y + y²/2 to within 2⁻²².
    let rest = fraction & ((1 << REST_BITS) - 1);
    let y = rest.wrapping_mul(LN2_Q14) >> LOG_SHIFT;
    let fine = y.wrapping_add(mul_high_unsigned(y, y) >> 1);
    // The ratio, from one to below two, in Q30; and half the step times
    // it.
    let ratio = coarse.wrapping_add(mul_high_unsigned(coarse, fine)).min(RATIO_BELOW_TWO);
    let half = mul_high_unsigned(step, ratio << 1);
    match whole.wrapping_add(1) {
        shift @ 0..=31 => {
            let shift = shift.cast_unsigned();
            if half.leading_zeros() < shift { u32::MAX } else { half << shift }
        }
        shift @ -31..=-1 => half >> shift.unsigned_abs(),
        i32::MIN..=-32 => 0,
        _ => u32::MAX,
    }
}

// ---------------------------------------------------------------------
// The potentiometers.
// ---------------------------------------------------------------------

/// A knob's whole travel, in the fixed point its place is kept in.
pub const TRAVEL: i32 = 1 << 24;
/// The largest value of a knob of the patch.
pub const KNOB_MAX: u8 = DATA_MAX;

/// A knob's place, 0 to [`TRAVEL`], from its value of 0 to 127.
#[must_use]
pub const fn rotation(value: u8) -> i32 {
    let value = if value > KNOB_MAX { KNOB_MAX } else { value };
    word(over(product(&[value as i128, TRAVEL as i128]), KNOB_MAX as i128))
}

/// The octaves an audio-taper track's exponential spans: 2⁵ is 32.
const TAPER_OCTAVES: i32 = 5;
/// The base of the audio taper, less one.
const TAPER_SPAN: i32 = (1 << TAPER_OCTAVES) - 1;

/// The share of an audio-taper ("A") track that lies below the wiper at a
/// rotation, 0 to [`TRAVEL`]: (32^x - 1) / 31, which is 15 % at the
/// middle.
///
/// Source: the simulations' assumption (`validation/README.md`,
/// "Models"), kept so that their figures are this law's; the documents
/// give only the letter (specification, sections 11 and 14 item 5). A
/// linear ("B") track's share is the rotation itself.
#[must_use]
pub fn audio_taper(rotation: i32) -> i32 {
    let rotation = rotation.clamp(0, TRAVEL);
    // TRAVEL is OCTAVE, so the rotation times five is 5x octaves.
    let raised = crate::analog::octave::raise(TRAVEL.cast_unsigned(), rotation.saturating_mul(TAPER_OCTAVES));
    (raised.cast_signed().saturating_sub(TRAVEL) / TAPER_SPAN).clamp(0, TRAVEL)
}

/// `ohms * share / TRAVEL`: the resistance of a share of a track.
const fn track(ohms: i64, share: i32) -> i64 {
    over(product(&[ohms as i128, share as i128]), TRAVEL as i128) as i64
}

/// Two resistances in parallel; nothing where either is nothing.
const fn parallel(first: i64, second: i64) -> i64 {
    over(product(&[first as i128, second as i128]), first.saturating_add(second) as i128) as i64
}

// ---------------------------------------------------------------------
// The oscillator.
// ---------------------------------------------------------------------

/// The key whose pitch is [`PITCH`], and that pitch in thousandths of a
/// hertz, with TUNING at its centre.
///
/// Source: specification, section 3, "Calibration" and "Pitch law":
/// service notes page 7 and the schematic's note, "TUNE: 110 Hz (SET
/// TUNING centre, CV OUT 2.75 V (A KEY))". 110 Hz is key 45 of MIDI, so
/// every key sounds its MIDI pitch.
pub const PITCH_KEY: u8 = 45;
/// See [`PITCH_KEY`].
pub const PITCH: u32 = 110_000;
/// The oscillator's control voltage at [`PITCH_KEY`], in thousandths of a
/// volt, at one volt an octave.
///
/// Source: as [`PITCH_KEY`].
pub const PITCH_CV: i32 = 2_750;

/// How far TUNING moves the pitch either way, in cents.
///
/// Source: specification, section 3, "TUNING control", and section 14
/// item 1: the service notes' "perfect fifth", taken over the owner's
/// manual's 500 cents and the 1,096 cents the schematic as read gives.
pub const TUNING_CENTS: i32 = 700;

pub use super::patch::TUNING_CENTRE;

/// The values of the TUNING knob either side of [`TUNING_CENTRE`].
const TUNING_SIDE: i32 = (KNOB_MAX - TUNING_CENTRE) as i32;

/// What TUNING adds to the pitch, in octaves: a linear ("B") track
/// (specification, section 11), nothing at 64, 700 cents up at 127 and
/// down at 1 and 0.
#[must_use]
pub fn tuning(value: u8) -> i32 {
    let side = i32::from(value.min(KNOB_MAX)).saturating_sub(i32::from(TUNING_CENTRE)).max(-TUNING_SIDE);
    cents(side.saturating_mul(TUNING_CENTS) / TUNING_SIDE)
}

/// The control voltage of the first entry of the oscillator's tables, in
/// thousandths of a volt, and the step from each entry to the next.
///
/// Source: `validation/vco_sweep.csv`, column `cv_volts`: 0.5 V to 5.5 V
/// in steps of 0.25 V.
pub const SWEEP_FIRST_CV: i32 = 500;
/// See [`SWEEP_FIRST_CV`].
pub const SWEEP_STEP_CV: i32 = 250;
/// Entries of the oscillator's tables.
pub const SWEEP: usize = 21;

/// How far the oscillator stands from one volt an octave at each control
/// voltage of the sweep, in thousandths of a cent, after the service
/// notes' calibration: sharp at the bottom, where what leaks from the
/// timing capacitor is a larger share of its current, and flat at the
/// top, where the reset takes a larger share of the cycle.
///
/// Source: `validation/vco_sweep.csv`, column `error_cents`.
pub const TRACKING: [i32; SWEEP] = [
    4_233, 3_289, 2_442, 1_730, 1_182, 742, 435, 215, 88, 10, 11, -7, 9, 9, -7, -112, -248, -518, -875, -1_416, -2_127,
];

/// The share of each cycle for which the square wave is high, in
/// millionths, at each control voltage of the sweep: the waveshaper's
/// transistor turns on later in the cycle the faster the sawtooth falls.
///
/// Source: `validation/vco_sweep.csv`, column `square_duty`
/// (specification, sections 13 and 14 item 10: a result of the
/// simulation, measured on no instrument).
pub const SQUARE_DUTY: [i32; SWEEP] = [
    644_345, 619_913, 596_489, 574_752, 555_368, 538_510, 524_166, 511_684, 500_712, 490_456, 480_391, 469_942,
    458_866, 446_868, 433_662, 419_672, 404_950, 389_725, 374_280, 359_436, 345_267,
];

/// The square wave's height where it turns on, in millionths of a volt
/// above its low level, at each control voltage of the sweep.
///
/// Source: `validation/vco_sweep.csv`, columns `square_max_v` less
/// `square_min_v`.
pub const SQUARE_HEIGHT: [i32; SWEEP] = [
    2_867_030, 3_029_920, 3_209_760, 3_371_290, 3_480_340, 3_541_150, 3_530_370, 3_492_110, 3_454_110, 3_422_390,
    3_398_900, 3_384_420, 3_379_260, 3_383_250, 3_395_790, 3_415_920, 3_442_760, 3_474_450, 3_510_330, 3_547_310,
    3_582_620,
];

/// The time constant with which the square wave's top falls while it is
/// high, in millionths of a second: the waveshaper's emitter capacitor
/// through its resistor.
///
/// Source: specification, section 3, "Waveshaper": R45 22 kohm and C11
/// 1 uF, 22 ms; `validation/vco_wave_110hz.csv` shows the top fall from
/// 3.41 V to 2.78 V in the 4.46 ms it is high at 110 Hz, which is 21.9 ms.
pub const SQUARE_DROOP: u32 = 22_000;

/// The sawtooth's swing at the oscillator's output, in millionths of a
/// volt, at every frequency.
///
/// Source: `validation/vco_calibration.txt`: "saw (Q28 source) 5.581 ..
/// 11.153 V"; specification, section 13 and section 14 item 3 (the
/// schematic marks 5.5 V and 12 V; the top is the simulation's).
pub const SAW_SWING: i64 = 11_153_000 - 5_581_000;

/// The time constant of the slide: the pitch converter's output
/// resistance charging the slide capacitor, in millionths of a second.
///
/// Source: specification, sections 2 and 8: 100 kohm into C35 0.22 uF,
/// 22 ms, the Devil Fish manual's page 16; its "normally 60 ms" (page 4)
/// is the time to arrive.
pub const SLIDE: u32 = 22_000;

pub use super::interface::{BEND_RANGE_CENTS as BEND_CENTS, MOST_BEND_RANGE_CENTS as MOST_BEND_CENTS};

// ---------------------------------------------------------------------
// The filter.
// ---------------------------------------------------------------------

/// The thermal voltage, in millionths of a volt: kT/q at 27 °C, the
/// temperature the circuit was simulated at.
///
/// Source: `validation/run_vcf.py`, `THERMAL_VOLTAGE`.
pub const THERMAL_VOLTAGE: i64 = 25_852;
/// The voltage [`UNIT`] stands for at the ladder: twice the thermal
/// voltage, in millionths of a volt.
pub const UNIT_VOLTAGE: i64 = 2 * THERMAL_VOLTAGE;

/// The ladder's three upper capacitors and its lowest, in picofarads.
///
/// Source: specification, section 5, "Ladder": C19, C24 and C26 0.033 uF,
/// C18 0.018 uF.
pub const LADDER_CAPACITOR: i64 = 33_000;
/// See [`LADDER_CAPACITOR`].
pub const BOTTOM_CAPACITOR: i64 = 18_000;
/// The ratio of an upper capacitor to the lowest, in Q28.
pub const BOTTOM_RATIO: i32 = ((LADDER_CAPACITOR * ONE_Q28 as i64) / BOTTOM_CAPACITOR) as i32;

/// Pi as a fraction, within a part in ten million.
///
/// Source: Zu Chongzhi's 355 / 113.
const PI: (i128, i128) = (355, 113);

/// The frequency of 1 / (2 pi R C), in thousandths of a hertz, for ohms
/// and picofarads.
const fn corner(ohms: i64, picofarads: i64) -> u32 {
    // 10¹² / (2 pi R C) hertz for C in picofarads.
    let numerator = product(&[1_000_000_000_000_000, PI.1]);
    word(over(numerator, product(&[2, PI.0, ohms as i128, picofarads as i128]))).cast_unsigned()
}

/// The rate of each upper stage of the ladder as a frequency, w / (2 pi)
/// with w = I / (4 Vt C), in thousandths of a hertz, for a ladder current
/// in picoamperes (the block's cutoff, `analog::diode`). It divides.
#[must_use]
pub const fn ladder_frequency(picoamperes: i64) -> u32 {
    // I / (8 pi Vt C): 10⁻¹² A over 10⁻⁶ V × 10⁻¹² F, in millihertz.
    let numerator = product(&[picoamperes as i128, 1_000_000_000, PI.1]);
    let quotient = over(numerator, product(&[8, PI.0, THERMAL_VOLTAGE as i128, LADDER_CAPACITOR as i128]));
    if quotient > u32::MAX as i128 {
        u32::MAX
    } else if quotient < 0 {
        0
    } else {
        quotient.cast_unsigned() as u32
    }
}

/// The most current the ladder carries, in picoamperes: the envelope and
/// the accent together ask for more than the control's own transistor can
/// pass, and it saturates.
///
/// Source: `validation/vcf_high_ceiling.txt`: with CUTOFF, ENV MOD, ACCENT
/// and RESONANCE full the simulated filter's current is 616.6 uA at the
/// highest control of 16 accented sixteenths at 120 crotchets a minute,
/// 629.0 uA at 300, and 632.2 uA with the accent's capacitor at 12 V,
/// beyond any accent: "the ladder current's ceiling is about 630 uA"
/// (`validation/README.md`, "VCF above the CUTOFF knob's range"). The
/// circuit comes to it by degrees (at 120 crotchets a minute it passes
/// 616.6 uA where it is asked for 786); here the current is what is asked
/// for until it reaches the ceiling, and the ceiling from there.
pub const CURRENT_CEILING: i64 = 630_000_000;
/// The highest rate the ladder is opened to, in thousandths of a hertz:
/// that of [`CURRENT_CEILING`], 29.4 kHz, at which RESONANCE full rings at
/// 38 kHz.
pub const CUTOFF_CEILING: u32 = ladder_frequency(CURRENT_CEILING);
/// The ladder block holds its lowest stage's integrator gain below one
/// (`analog::diode`, "Bounds"): with this ratio of capacitors that is a
/// rate of atan(18 / 33) / pi of the voice's, 0.1589. The ceiling must
/// lie below it, or the block would stop the current short of it.
const _: () = assert!(CUTOFF_CEILING as u64 * 10_000 < RATE as u64 * 1_000 * 1_589);

/// The voltage of the filter's control node, where the envelope's and the
/// accent's currents are summed and where the accent's capacitor rests,
/// in millionths of a volt.
///
/// Source: `validation/env_accent_sweep.csv`, `c13_at_note_start_v` of
/// the first note: 3.2247 V (specification, section 5, "Cutoff control":
/// node E "at about 3.2 V").
pub const CONTROL_NODE: i64 = 3_224_700;
/// The supply the CUTOFF track hangs from, in millionths of a volt.
///
/// Source: specification, section 5: "CUTOFF VR3 50 kohm A: pin 3 +12 V".
pub const SUPPLY: i64 = 12_000_000;
/// The tracks of CUTOFF, ENV MOD, RESONANCE, ACCENT and VOLUME, in ohms.
///
/// Source: specification, section 11: each 50 kohm.
pub const TRACK: i64 = 50_000;
/// The resistor from the foot of the CUTOFF track, and of the ENV MOD
/// track, to the control's bias node, in ohms.
///
/// Source: specification, section 5: R47 and R61, 10 kohm each.
pub const TRACK_FOOT: i64 = 10_000;
/// The voltage of the node the CUTOFF wiper's current flows into, in
/// millionths of a volt, and the share of that current that the ladder
/// carries.
///
/// Source: fitted to the ladder currents of `validation/vcf_ac_summary.csv`
/// (5.80, 7.61, 11.88, 22.07 and 52.58 uA across CUTOFF with the trimmer
/// at 30.6 kohm), which this law then gives within 1 %: the node is the
/// control node and one junction above it, and the share is what the two
/// control transistors' unequal currents leave.
pub const CUTOFF_NODE: i64 = 3_716_000;
/// See [`CUTOFF_NODE`], in millionths.
pub const CUTOFF_SHARE: i64 = 829_000;
/// The resistance between the CUTOFF wiper and that node, in ohms: R73
/// and the trimmer TM3 as the factory sets it.
///
/// Source: specification, section 5, "Filter calibration" (service notes
/// page 7): with CUTOFF at its centre, RESONANCE full, and ENV MOD, DECAY
/// and ACCENT at nothing, TM3 is set for ringing of 2 ms at the filter's
/// output on a sawtooth at the C key. Own calibration by that procedure
/// on this model, in floating point: the ringing's first four peaks stand
/// 2.000 ms apart at a ladder current of 7.455 uA, which the trimmer gives
/// at 117.8 kohm of its 470 kohm. The simulation's 30.6 kohm and 11.88 uA
/// are not taken: its sawtooth was measured while the input capacitor C17
/// still held the charge of the run's first instant, which stood the
/// pair's input 0.4 of a unit off its centre and slowed the ringing to
/// 2 ms; with the capacitor settled its own circuit rings at 1.29 ms,
/// outside the service notes' 2 ms +/- 0.5 ms. At 117.8 kohm the
/// resonance with CUTOFF full is near 2.1 kHz, where the Devil Fish
/// manual (page 6) measures "about 2.5 kHz" on instruments.
pub const CUTOFF_SERIES: i64 = 100_000 + 117_800;

/// The ladder's current for a CUTOFF rotation, 0 to [`TRAVEL`], in
/// picoamperes, with no envelope and ENV MOD at nothing: the wiper of an
/// audio-taper track between the supply and the control's bias node,
/// through [`CUTOFF_SERIES`]. It divides.
#[must_use]
pub fn cutoff_current(rotation: i32) -> i64 {
    wiper_current(audio_taper(rotation))
}

/// The ladder's current, in picoamperes, with a share of the CUTOFF track,
/// 0 to [`TRAVEL`], below its wiper.
const fn wiper_current(share: i32) -> i64 {
    let below = track(TRACK, share).saturating_add(TRACK_FOOT);
    let whole = TRACK.saturating_add(TRACK_FOOT);
    let above = whole.saturating_sub(below);
    let wiper = over(
        product(&[SUPPLY as i128, below as i128]).saturating_add(product(&[CONTROL_NODE as i128, above as i128])),
        whole as i128,
    );
    let source = parallel(above, below);
    // Microvolts over ohms are millions of picoamperes.
    let current = over(
        product(&[wiper.saturating_sub(CUTOFF_NODE as i128), CUTOFF_SHARE as i128]),
        source.saturating_add(CUTOFF_SERIES) as i128,
    );
    if current < 0 || current > i64::MAX as i128 { 0 } else { current as i64 }
}

/// The ladder's current with CUT OFF FREQ full, in picoamperes: 31.5 uA,
/// the most the knob gives by itself. No rotation gives more, the taper's
/// share never being above the whole track.
pub const KNOB_FULL_CURRENT: i64 = wiper_current(TRAVEL);
/// The step of the ladder's rate at [`KNOB_FULL_CURRENT`]: the top of the
/// knob's range, above which only the envelope and the accent bring the
/// cutoff.
pub const KNOB_FULL_STEP: u32 = frequency(ladder_frequency(KNOB_FULL_CURRENT), RATE);

/// The ladder's cutoff for a CUTOFF rotation, as the block's frequency
/// step at the voice's rate. It divides.
#[must_use]
pub fn cutoff_step(rotation: i32) -> u32 {
    frequency(ladder_frequency(cutoff_current(rotation)), RATE)
}

/// The step of [`CUTOFF_CEILING`].
pub const CEILING_STEP: u32 = frequency(CUTOFF_CEILING, RATE);

/// The resistor across which the control's currents become the voltage
/// the antilog pair turns into current, and the resistors that bring the
/// envelope's and the accent's to it, in ohms.
///
/// Source: specification, section 5, "Cutoff control": R71 2.2 kohm, R63
/// 220 kohm from the ENV MOD wiper, R72 100 kohm from the accent's.
pub const SUMMING: i64 = 2_200;
/// See [`SUMMING`].
pub const ENVELOPE_FEED: i64 = 220_000;
/// See [`SUMMING`].
pub const ACCENT_FEED: i64 = 100_000;
/// The natural logarithm of two, in millionths.
const LN2: i128 = 693_147;
/// The natural logarithm of ten, in millionths.
const LN10: i128 = 2_302_585;
/// What a fall to a tenth multiplies the tail's share by: 1 / 0.1 - 1.
const TAIL_SPAN: i128 = 9;

/// Octaves of cutoff for each [`VOLT`] across `SUMMING`, as a fraction
/// `num / den` of a volt at the feeding end: 1 / (Vt ln 2) octaves a
/// volt, times the divider, times a share in millionths. It divides.
fn octaves_per_volt(num: i64, den: i64, share: i64) -> i32 {
    let numerator = product(&[num.into(), share.into(), MILLION, OCTAVE.into()]);
    word(over(numerator, product(&[den.into(), THERMAL_VOLTAGE.into(), LN2])))
}

/// The share of the ENV MOD path's current that the antilog pair sees, in
/// millionths.
///
/// Source: fitted to `validation/vcf_envmod_dc.csv`: the schematic's
/// resistors alone give 1.065 to 6.63 semitones a volt of envelope across
/// ENV MOD, the simulation 1.035 to 6.40.
pub const ENVELOPE_SHARE: i64 = 970_000;
/// The voltage about which the ENV MOD track turns, in millionths of a
/// volt: with the envelope at this voltage the knob moves nothing.
///
/// Source: fitted to `validation/vcf_envmod_dc.csv`: ENV MOD full lowers
/// the cutoff at rest by 17.6 semitones, which 6.40 less 1.035 semitones a
/// volt give at 3.285 V (the control's bias node, a little above
/// [`CONTROL_NODE`]).
pub const ENVELOPE_PIVOT: i64 = 3_285_000;

/// The main envelope's peak, in millionths of a volt.
///
/// Source: `validation/env_decay.csv`, `meg_peak_v`: 10.18 V to 10.23 V
/// (specification, section 13: "peak 10.2 V").
pub const ENVELOPE_PEAK: i64 = 10_180_000;

/// What ENV MOD makes of the envelope: octaves of cutoff for the envelope
/// at its peak, and octaves at rest, against ENV MOD at nothing with the
/// envelope at rest.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EnvelopeDepth {
    /// Octaves for the whole envelope.
    pub depth: i32,
    /// Octaves at rest: none at nothing, and falling as the knob rises
    /// (specification, section 5: "ENV MOD lowers the base cutoff").
    pub rest: i32,
}

/// Octaves a volt of envelope for an ENV MOD rotation.
fn envelope_slope(rotation: i32) -> i32 {
    // The wiper of an audio-taper track from the envelope down to the
    // control's bias node, through R63 into R71.
    let below = track(TRACK, audio_taper(rotation)).saturating_add(TRACK_FOOT);
    let whole = TRACK.saturating_add(TRACK_FOOT);
    let source = parallel(whole.saturating_sub(below), below);
    let path = source.saturating_add(ENVELOPE_FEED).saturating_add(SUMMING);
    octaves_per_volt(below.saturating_mul(SUMMING), whole.saturating_mul(path), ENVELOPE_SHARE)
}

/// ENV MOD's law for a rotation, 0 to [`TRAVEL`]. It divides.
///
/// It gives the simulation's figures (`validation/vcf_envmod_dc.csv`)
/// within half a semitone: 10.4 to 46.4 semitones for an envelope of 10 V,
/// and 0 to -17.6 semitones at rest.
#[must_use]
pub fn envelope_depth(rotation: i32) -> EnvelopeDepth {
    let slope = i128::from(envelope_slope(rotation));
    let least = i128::from(envelope_slope(0));
    EnvelopeDepth {
        depth: word(over(product(&[slope, ENVELOPE_PEAK.into()]), MILLION)),
        rest: word(over(product(&[least.saturating_sub(slope), ENVELOPE_PIVOT.into()]), MILLION)),
    }
}

/// What reads the ladder's top: the output pair's input resistance, in
/// ohms, behind its two coupling capacitors in series, in picofarads.
///
/// Source: the capacitors are C25 and C27, 0.1 uF each (specification,
/// section 5, "Output amplifier"). The resistance is fitted to
/// `validation/vcf_ac.csv`, whose 25 responses this filter then gives
/// within 0.16 dB RMS from 2 Hz to 20 kHz: 49.2 kohm, where the
/// schematic's values give about 45 kohm (each transistor's input
/// resistance at a quarter of a milliampere beside R113 and R114, 100
/// kohm). It is what makes resonance weaker the lower the cutoff.
pub const READER: i64 = 49_238;
/// See [`READER`].
pub const READER_COUPLING: i64 = 50_000;
/// The load's corner, 1 / (2 pi R C) against an upper capacitor of the
/// ladder, and the coupling's, in thousandths of a hertz.
pub const READER_LOAD_CORNER: u32 = corner(READER, LADDER_CAPACITOR);
/// See [`READER_LOAD_CORNER`].
pub const READER_COUPLING_CORNER: u32 = corner(READER, READER_COUPLING);

/// The corners of the coupling capacitors of the signal's path, in
/// thousandths of a hertz: at the filter's input, and in the resonance
/// path after the output, after the RESONANCE track and at the pair's
/// other input.
///
/// Source: fitted, with [`READER`], to `validation/vcf_ac.csv`. The
/// schematic's own products are 0.72 Hz (C17 1 uF with R62 and R70), 3.2 Hz
/// (C14 1 uF into the 50 kohm track), 1.6 Hz (C15 1 uF with R67 and R99) and
/// 13 Hz (C23 1 uF with R97 and R98) (specification, sections 4 and 5);
/// the fit stands in for what else loads each. With the reader's corner
/// they make the second, low resonance near 8 Hz that Stinchcombe found
/// (specification, section 5, "Coupling capacitors in the loop").
pub const INPUT_CORNER: u32 = 923;
/// See [`INPUT_CORNER`].
pub const FEEDBACK_CORNERS: [u32; 3] = [4_271, 335, 16_367];

/// The resonance path's gain around the loop with RESONANCE full, in
/// millionths: the output amplifier's gain times the divider at the
/// pair's other input.
///
/// Source: fitted to `validation/vcf_ac.csv`: 17.451. The schematic's
/// divider is R98 / (R97 + R98), 0.18 (specification, section 5,
/// "Resonance loop"); the ladder alone would oscillate at 17, and the
/// loop's capacitors and the reader's load keep this one short of it at
/// every place of the CUT OFF FREQ knob (`validation/vcf_selfosc.csv`:
/// "no"). Their hold is a share of the ladder's current and falls as the
/// current rises, so above the knob's range, where the envelope and the
/// accent take the current, the loop does oscillate
/// ([`LOOP_LIFT_FITTED`]).
pub const RESONANCE_FULL: i64 = 17_451_000;
/// What the RESONANCE wiper feeds, in ohms.
///
/// Source: fitted to `validation/vcf_ac.csv`: 112 kohm; the schematic's
/// R67 and R99 are 102.2 kohm.
pub const RESONANCE_LOAD: i64 = 112_453;

/// The gain around the loop for a RESONANCE rotation, 0 to [`TRAVEL`],
/// as a slope of the ladder block, Q26: a linear ("B") track from the
/// filter's output to ground, its wiper loaded. It divides.
#[must_use]
pub fn resonance(rotation: i32) -> i32 {
    let turned = track(TRACK, rotation.clamp(0, TRAVEL));
    let below = parallel(turned, RESONANCE_LOAD);
    let above = TRACK.saturating_sub(turned);
    let numerator = product(&[RESONANCE_FULL.into(), below.into(), 1 << SLOPE_BITS]);
    word(over(numerator, product(&[MILLION, above.saturating_add(below).into()]))).max(0)
}

/// How much more the gain around the loop is above the CUT OFF FREQ
/// knob's range than [`resonance`] gives: at each ladder current, in
/// billionths of an ampere, the excess in millionths. Between two currents
/// it follows the straight line; from [`KNOB_FULL_CURRENT`], where it is
/// nothing, it rises along one to the first; above the last it stays.
///
/// With it the filter at RESONANCE full does above the knob's range what
/// the simulated circuit does: its ringing dies more and more slowly as
/// the current rises from the knob's full place, 31.5 uA, stops dying at
/// 79.8 uA (the simulation: 79.7 uA), ringing at 5.2 kHz, and above that
/// grows into an oscillation that stands at a bounded height, from
/// nothing at the threshold to 0.198 V peak to peak at the filter's
/// output near 400 uA (the simulation: 0.197 V near 300 to 350 uA), at a
/// frequency that rises with the current to 38 kHz at
/// [`CURRENT_CEILING`] (the simulation: 39 kHz). What bounds it is the
/// bending of the ladder's pairs, which no constant here sets.
///
/// Source: fitted to `validation/vcf_high_current.csv` (TM3 117.1 kohm,
/// RESONANCE, CUTOFF and ENV MOD full; `validation/README.md`, "VCF above
/// the CUTOFF knob's range"): at each of these currents, which are that
/// file's, the gain at which this filter's small ringing dies or grows at
/// the rate of the column `growth_rate_per_s`, found by halving on this
/// filter in its own fixed point after a step of 25 mV at the waveform
/// switch (5 mV, the file's own, from 220 uA up, where the ringing grows
/// too fast for the larger to be followed). The file's 31.5 uA is not
/// fitted: within the knob's range the gain stays the one fitted to the
/// simulation's 25 responses there, with which the ringing at the knob's
/// full place dies in 3.9 ms where this file has 5.04 ms; the rise from
/// there to the first current is an own choice, no run lying between. No
/// document says which part of the circuit the excess is (the simulation
/// found the gain it needs to oscillate, not its cause); it is taken as
/// the loop's, so RESONANCE scales it as it scales the rest, though only
/// RESONANCE full was run.
pub const LOOP_LIFT_FITTED: [(i64, i64); 19] = [
    (39_998, 19_970),
    (49_994, 20_100),
    (57_745, 19_060),
    (64_963, 17_630),
    (70_003, 16_900),
    (77_425, 16_940),
    (80_068, 16_920),
    (82_032, 16_746),
    (85_784, 16_585),
    (92_072, 16_373),
    (99_923, 16_101),
    (120_074, 15_251),
    (159_880, 13_912),
    (219_952, 12_444),
    (299_942, 9_785),
    (400_102, 7_335),
    (484_118, 5_480),
    (559_799, 3_044),
    (628_490, 1_515),
];

/// Bits of a step of the ladder's rate below an entry of [`LOOP_LIFT`]:
/// the entries are 2²³ of step apart, 375 Hz of rate and 8 uA of current,
/// nearer than any two of the fitted currents whose excesses differ by
/// more than two parts in ten thousand of the gain.
///
/// Source: own choice.
const LIFT_STEP_BITS: u32 = 23;
/// Entries of [`LOOP_LIFT`]: from [`KNOB_FULL_STEP`] to the first at or
/// above [`CEILING_STEP`].
const LIFT_ENTRIES: usize = (((CEILING_STEP - KNOB_FULL_STEP) >> LIFT_STEP_BITS) + 2) as usize;

/// The excess of [`LOOP_LIFT_FITTED`] at a ladder current in picoamperes,
/// in millionths.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
const fn fitted_lift(picoamperes: i64) -> i64 {
    /// Picoamperes in a billionth of an ampere.
    const NANO: i64 = 1_000;
    let (mut from, mut index) = ((KNOB_FULL_CURRENT, 0), 0);
    while index < LOOP_LIFT_FITTED.len() {
        let to = (LOOP_LIFT_FITTED[index].0 * NANO, LOOP_LIFT_FITTED[index].1);
        if picoamperes <= to.0 {
            let along = if picoamperes > from.0 { picoamperes - from.0 } else { 0 };
            return from.1 + ((to.1 - from.1) as i128 * along as i128 / (to.0 - from.0) as i128) as i64;
        }
        from = to;
        index += 1;
    }
    from.1
}
/// The fitted currents rise from above the knob's own, so that each line
/// has a length.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
const _: () = {
    let (mut last, mut index) = (KNOB_FULL_CURRENT, 0);
    while index < LOOP_LIFT_FITTED.len() {
        let current = LOOP_LIFT_FITTED[index].0 * 1_000;
        assert!(current > last);
        last = current;
        index += 1;
    }
};

/// [`LOOP_LIFT_FITTED`] as a share in Q31 at each [`LIFT_STEP_BITS`] of
/// step above [`KNOB_FULL_STEP`], the first entry nothing.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
const LOOP_LIFT: [i32; LIFT_ENTRIES] = {
    let mut table = [0; LIFT_ENTRIES];
    let mut entry = 0;
    while entry < LIFT_ENTRIES {
        // The current is as the rate, and the rate as the step.
        let step = KNOB_FULL_STEP as i128 + ((entry as i128) << LIFT_STEP_BITS);
        let current = (KNOB_FULL_CURRENT as i128 * step / KNOB_FULL_STEP as i128) as i64;
        table[entry] = ((fitted_lift(current) as i128) << 31).div_euclid(MILLION) as i32;
        entry += 1;
    }
    table
};

/// The excess of the gain around the loop at a cutoff, the step of the
/// ladder's rate, as a share of the gain in Q31: nothing at and below
/// [`KNOB_FULL_STEP`], and [`LOOP_LIFT_FITTED`] above it, along the
/// straight line between the two nearest entries of its table. No
/// division: it runs for each sample of output.
#[inline]
#[must_use]
pub fn loop_lift(cutoff: u32) -> i32 {
    let above = cutoff.saturating_sub(KNOB_FULL_STEP);
    let index = (above >> LIFT_STEP_BITS) as usize;
    let (Some(&before), Some(&after)) = (LOOP_LIFT.get(index), LOOP_LIFT.get(index.saturating_add(1))) else {
        // Above the ceiling's entry the excess stays.
        return LOOP_LIFT.last().copied().unwrap_or(0);
    };
    let part = (above & ((1 << LIFT_STEP_BITS) - 1)).cast_signed();
    before.wrapping_add(scale(after.wrapping_sub(before), part << (31 - LIFT_STEP_BITS)))
}

/// The gain around the loop at a cutoff, for the gain [`resonance`] gives
/// for the knob's place: that gain and its excess of [`loop_lift`], as a
/// slope of the ladder block, Q26.
#[inline]
#[must_use]
pub fn loop_gain(resonance: i32, cutoff: u32) -> i32 {
    resonance.saturating_add(scale(resonance, loop_lift(cutoff)))
}

/// The resistors of the divider at the filter's input, in ohms.
///
/// Source: specification, section 4: R62 220 kohm against R70 2.2 kohm,
/// "the input is so divided by about 100".
pub const INPUT_SERIES: i64 = 220_000;
/// See [`INPUT_SERIES`].
pub const INPUT_SHUNT: i64 = 2_200;

/// A voltage at the waveform switch, in millionths of a volt, as the
/// signal it is across the filter's input pair.
#[must_use]
pub const fn drive(microvolts: i64) -> i32 {
    let numerator = product(&[microvolts as i128, INPUT_SHUNT as i128, UNIT as i128]);
    word(over(numerator, product(&[INPUT_SERIES.saturating_add(INPUT_SHUNT) as i128, UNIT_VOLTAGE as i128])))
}

/// The sawtooth's peak either way across the input pair, as the gain in
/// Q28 that makes it of the oscillator block's sawtooth.
pub const SAW_GAIN: i32 = ((drive(SAW_SWING / 2) as i64 * ONE_Q28 as i64) / crate::analog::LEVEL as i64) as i32;

// ---------------------------------------------------------------------
// The main envelope.
// ---------------------------------------------------------------------

/// How long the gate's edge charges the envelope's capacitor, in
/// millionths of a second, and the time constant it is charged with.
///
/// Source: the time is `validation/env_decay.csv`, `peak_after_gate_ms`:
/// 1.3 ms (specification, section 6, "Trigger": a one-shot of about
/// 1.4 ms). The time constant is an own choice: the documents give the
/// path (R152 100 ohm into C62 1 uF, 0.1 ms, behind a diode and the
/// one-shot's transistor) and no shape; a quarter of a millisecond brings
/// the level within 1 % of the peak in the time.
pub const ATTACK_TIME: u32 = 1_300;
/// See [`ATTACK_TIME`].
pub const ATTACK_TIME_CONSTANT: u32 = 250;
/// The level the attack charges towards, in Q30, so that the peak is
/// reached as the charging ends.
///
/// Source: own choice, with [`ATTACK_TIME_CONSTANT`]: 1 / (1 - e^-5.2).
pub const ATTACK_TARGET: i32 = ENVELOPE_ONE + ENVELOPE_ONE / 180;

/// The envelope's time from its peak to a tenth of it with DECAY at
/// nothing, which is also every accented note's, and with DECAY full, in
/// millionths of a second.
///
/// Source: `validation/env_decay.csv`, `time_to_10pct_ms`: 173.9 ms and
/// 2,442 ms (the schematic's note says 200 ms and 2.5 s, specification,
/// section 6; the simulation's are taken, as the first reference).
/// Between them the time follows the DECAY track's resistance, an
/// audio-taper rheostat: the simulation's other three rotations are then
/// given within 3 %.
pub const DECAY_TIMES: (u32, u32) = (173_900, 2_442_000);
/// How much longer the envelope's tail is than an exponential's, as the
/// share of the peak at which its rate has halved, in millionths, with
/// DECAY at nothing; it shrinks as the decay lengthens.
///
/// Source: fitted to `validation/env_decay.csv`: the capacitor discharges
/// through diodes, whose resistance rises as the current falls, so the
/// level takes 49.8 ms to a half, 173.9 ms to a tenth and 450 ms to a
/// hundredth where an exponential would take 332 ms; 0.02 gives 49.9 ms
/// and 461 ms, and the same share times 173.9 ms over the decay's time
/// gives the other rotations' within 3 %.
pub const DECAY_TAIL: i64 = 20_000;

/// The envelope's decay: what it loses of its level each sample of
/// [`CONTROL_RATE`], and the level at which that rate has halved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decay {
    /// The share lost each sample, in Q31, before the tail's slowing.
    pub rate: i32,
    /// The tail's level, in Q30.
    pub tail: i32,
}

/// The decay whose time to a tenth is `microseconds`. It divides.
#[must_use]
pub fn decay(microseconds: u32) -> Decay {
    let time = i128::from(microseconds.max(DECAY_TIMES.0));
    // The tail's share, in millionths.
    let tail = over(product(&[DECAY_TAIL.into(), DECAY_TIMES.0.into()]), time);
    // The level x follows dx/dt = -x² / (t0 (x + tail)), which takes
    // t0 (ln 10 + 9 tail) to fall to a tenth.
    let constants = LN10.saturating_add(product(&[TAIL_SPAN, tail]));
    let rate = over(product(&[constants, 1 << 31]), product(&[time, CONTROL_RATE.into()]));
    Decay { rate: word(rate).max(0), tail: word(over(product(&[tail, ENVELOPE_ONE.into()]), MILLION)).max(0) }
}

/// The decay for a DECAY rotation, 0 to [`TRAVEL`]. It divides.
#[must_use]
pub fn decay_of(rotation: i32) -> Decay {
    let span = i64::from(DECAY_TIMES.1.saturating_sub(DECAY_TIMES.0));
    let time = i64::from(DECAY_TIMES.0).saturating_add(track(span, audio_taper(rotation)));
    decay(u32::try_from(time).unwrap_or(DECAY_TIMES.1))
}

// ---------------------------------------------------------------------
// The accent.
// ---------------------------------------------------------------------

/// A note is accented when its velocity is this or more.
///
/// Source: own choice: the instrument's accent is a switch of each step,
/// and a keyboard has only how hard a key is struck. 100 is the first
/// velocity of the loudest quarter of the range, above what a keyboard
/// played evenly sends.
pub const ACCENT_VELOCITY: u8 = 100;

/// The accent switch's resistance when on, in ohms.
///
/// Source: `validation/models.lib`, the MC14066B at 12 V: 100 ohm.
pub const ACCENT_SWITCH: i64 = 100;
/// The amplifier's branch off the ACCENT wiper: its two resistors, in
/// ohms, and the two junctions it ends in, in millionths of a volt.
///
/// Source: specification, section 7, "To the VCA": R119 47 kohm and R120
/// 22 kohm; the junctions are the branch's diode and the amplifier's
/// control input, taken at half a volt each (`validation/env.cir`
/// models the input so; no data sheet of the amplifier is filed).
pub const ACCENT_BRANCH: i64 = 47_000 + 22_000;
/// See [`ACCENT_BRANCH`].
pub const ACCENT_BRANCH_DROP: i64 = 1_000_000;
/// The time constant of that branch's capacitor, in millionths of a
/// second: C36 0.033 uF between R119 and R120, 0.49 ms, which softens the
/// accent's attack (specification, section 7).
pub const ACCENT_BRANCH_TIME: u32 = 494;
/// The sweep's diode, taken as a fixed drop and a resistance, in
/// millionths of a volt and ohms.
///
/// Source: own choice: the straight line through the simulation's diode
/// (`validation/models.lib`, 1S2473) at 8 uA and at 80 uA, the currents
/// the sweep passes at ACCENT half and full.
pub const SWEEP_DIODE: i64 = 353_000;
/// See [`SWEEP_DIODE`].
pub const SWEEP_DIODE_RESISTANCE: i64 = 1_460;
/// The resistor after the sweep's diode, and the sweep's capacitor, in
/// ohms and picofarads.
///
/// Source: specification, section 7, "Accent sweep": R46 47 kohm into the
/// second RESONANCE track, C13 1 uF on its far end.
pub const SWEEP_SERIES: i64 = 47_000;
/// See [`SWEEP_SERIES`].
pub const SWEEP_CAPACITOR: i64 = 1_000_000;
/// The share of the sweep path's current that the antilog pair sees, in
/// millionths.
///
/// Source: fitted to `validation/env_accent_sweep.csv`, whose 48 peaks
/// the sweep then gives within 0.7 of a semitone (21.6, 25.5, 26.2 and
/// 26.3 semitones on successive notes at ACCENT and RESONANCE full, for
/// the simulation's 21.6, 25.7, 26.5 and 26.6).
pub const SWEEP_SHARE: i64 = 940_000;

/// The accent's network for one setting of ACCENT and RESONANCE, as what
/// each sample of [`CONTROL_RATE`] needs of it. Voltages are in
/// [`VOLT`]s, and those of the sweep are counted from [`CONTROL_NODE`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Accent {
    /// The ACCENT wiper's voltage for an envelope voltage: a share of it
    /// in Q31, and an offset.
    pub wiper_share: i32,
    /// See [`Accent::wiper_share`].
    pub wiper_offset: i32,
    /// What the sweep's source stands below the wiper: the diode's drop
    /// and the control node.
    pub source_drop: i32,
    /// With the diode off, the RESONANCE wiper's share of the capacitor's
    /// voltage, in Q31; the diode conducts when the source is above it.
    pub idle_share: i32,
    /// With the diode on, the wiper's shares of the source and of the
    /// capacitor, in Q31.
    pub source_share: i32,
    /// See [`Accent::source_share`].
    pub capacitor_share: i32,
    /// What the capacitor gains each sample of what the source stands
    /// above it, and loses of its own voltage, with the diode on; and
    /// loses with it off: each in Q31.
    pub charge: i32,
    /// See [`Accent::charge`].
    pub drain: i32,
    /// See [`Accent::charge`].
    pub idle_drain: i32,
    /// The amplifier's gain for each [`VOLT`] the wiper stands above the
    /// branch's junctions, in Q28, against the volume envelope's peak.
    pub loudness: i32,
}

/// Octaves of cutoff for each [`VOLT`] of the RESONANCE wiper's above the
/// control node, in octaves: through R72 into R71.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
pub const SWEEP_OCTAVES: i32 = {
    let numerator = SUMMING as i128 * SWEEP_SHARE as i128 * MILLION * OCTAVE as i128;
    (numerator / ((ACCENT_FEED + SUMMING) as i128 * THERMAL_VOLTAGE as i128 * LN2)) as i32
};

/// A fraction in Q31, held below one.
fn share(numerator: i128, denominator: i128) -> i32 {
    word(over(product(&[numerator, 1 << 31]), denominator)).max(0)
}

/// The accent's network for rotations of ACCENT and RESONANCE, each 0 to
/// [`TRAVEL`]. It divides.
#[must_use]
pub fn accent(accent: i32, resonance: i32) -> Accent {
    let accent = accent.clamp(0, TRAVEL);
    let resonance = resonance.clamp(0, TRAVEL);
    // The ACCENT track, linear, from the switched envelope to ground,
    // its wiper loaded by the amplifier's branch: as a source.
    let below = i128::from(track(TRACK, accent).max(1));
    let above = i128::from(TRACK.saturating_sub(track(TRACK, accent)).saturating_add(ACCENT_SWITCH));
    let branch = i128::from(ACCENT_BRANCH);
    let sum =
        product(&[below, branch]).saturating_add(product(&[above, branch])).saturating_add(product(&[above, below]));
    let offset = over(product(&[ACCENT_BRANCH_DROP.into(), above, below]), sum);
    let source = over(product(&[above, below, branch]), sum);
    // The sweep: the diode and R46, the RESONANCE track's near part, then
    // its far part to the capacitor, and R72 with R71 to the control node.
    let near = i128::from(track(TRACK, resonance));
    let series = source.saturating_add(SWEEP_DIODE_RESISTANCE.saturating_add(SWEEP_SERIES).into()).saturating_add(near);
    let far = i128::from(TRACK).saturating_sub(near);
    let feed = i128::from(ACCENT_FEED.saturating_add(SUMMING));
    let shares = product(&[far, feed]).saturating_add(product(&[series, feed])).saturating_add(product(&[series, far]));
    // One sample over the capacitor is 10¹² / (rate × picofarads) ohms:
    // each rate below is that over a resistance.
    let sample = 1_000_000_000_000;
    let capacitor = product(&[CONTROL_RATE.into(), SWEEP_CAPACITOR.into()]);
    let all = product(&[shares, capacitor]);
    // The volume envelope's peak current through the branch, in
    // millionths of a volt: the gain is the wiper's voltage above the
    // junctions over it.
    let full = over(product(&[VOLUME_PEAK_CURRENT.into(), branch]), MILLION);
    Accent {
        wiper_share: share(product(&[below, branch]), sum),
        wiper_offset: microvolts(i64::try_from(offset).unwrap_or(0)),
        source_drop: microvolts(SWEEP_DIODE.saturating_add(CONTROL_NODE)),
        idle_share: share(feed, far.saturating_add(feed)),
        source_share: share(product(&[far, feed]), shares),
        capacitor_share: share(product(&[series, feed]), shares),
        charge: share(product(&[sample, feed]), all),
        drain: share(product(&[sample, series]), all),
        idle_drain: share(sample, product(&[far.saturating_add(feed), capacitor])),
        loudness: word(over(product(&[MILLION, 1 << 28]), full)),
    }
}

// ---------------------------------------------------------------------
// The amplifier and its envelope.
// ---------------------------------------------------------------------

/// The volume envelope's current into the amplifier's control input at a
/// note's start, in picoamperes.
///
/// Source: specification, section 9, "VEG": the gate's 12 V through R133
/// 2.2 kohm and R131 220 kohm into a transistor's emitter whose base
/// stands on the discharged C42; 11.4 V over 222.2 kohm, the junction
/// taken at 0.6 V.
pub const VOLUME_PEAK_CURRENT: i64 = 51_300_000;
/// The time constant with which that current falls while the gate is on,
/// in millionths of a second: C42 1 uF charged through R123 1.5 Mohm.
///
/// Source: specification, section 9: the values; the current reaches a
/// tenth in 2.9 s, where the Devil Fish manual (page 4) measures "about 3
/// to 4 seconds".
pub const VOLUME_DECAY: u32 = 1_500_000;
/// What the envelope's current falls towards, below nothing, as a share
/// of its peak in Q30: the junction's 0.6 V of the 11.4 V. The current
/// stops when it reaches nothing.
pub const VOLUME_FLOOR: i32 = (ENVELOPE_ONE as i64 * 6 / 114) as i32;
/// From the gate to the note's start, and the note's rise, in millionths
/// of a second.
///
/// Source: specification, section 2, "Note start and end": "a (typical)
/// 4 ms delay and then a 3 ms attack time", measured by Whittle (Devil
/// Fish manual, page 4). The main envelope is not delayed, so its first
/// four milliseconds are not heard.
pub const VOLUME_DELAY: u32 = 4_000;
/// See [`VOLUME_DELAY`].
pub const VOLUME_ATTACK: u32 = 3_000;
/// After the gate falls: how long the note stays at its level, and how
/// long it then takes to fall in a straight line, in millionths of a
/// second.
///
/// Source: specification, section 2: "8 ms at full level, then 8 ms of
/// linear decay", measured by Whittle (Devil Fish manual, page 6).
pub const VOLUME_HOLD: u32 = 8_000;
/// See [`VOLUME_HOLD`].
pub const VOLUME_RELEASE: u32 = 8_000;

/// Samples of [`CONTROL_RATE`] in a time in millionths of a second, at
/// least one.
#[must_use]
pub const fn samples(microseconds: u32) -> u32 {
    let samples = over(product(&[microseconds as i128, CONTROL_RATE as i128]), MILLION);
    if samples < 1 { 1 } else { word(samples).cast_unsigned() }
}

/// The gain of the VOLUME knob for a rotation, in Q31: an audio-taper
/// track (specification, section 10).
#[must_use]
pub fn volume(rotation: i32) -> i32 {
    // The whole travel is one in Q24, and one in Q31 is a unit short.
    audio_taper(rotation).saturating_mul(1 << (31 - OCTAVE_BITS))
}

/// Bits of an interval below a step of the oscillator's tables, a
/// quarter of an octave.
const SWEEP_STEP_BITS: u32 = OCTAVE_BITS - 2;
const _: () = assert!(SWEEP_STEP_CV * 4 == 1_000);
/// The tables' first entry, in steps below [`PITCH_KEY`]'s control
/// voltage.
const SWEEP_FIRST_STEPS: i32 = (PITCH_CV - SWEEP_FIRST_CV) / SWEEP_STEP_CV;
const _: () = assert!(SWEEP_FIRST_STEPS * SWEEP_STEP_CV == PITCH_CV - SWEEP_FIRST_CV);
/// The tables' span above their first entry.
const SWEEP_SPAN: i32 = (SWEEP_STEPS as i32) << SWEEP_STEP_BITS;
/// Steps from the tables' first entry to their last.
const SWEEP_STEPS: u8 = 20;
const _: () = assert!(SWEEP_STEPS as usize + 1 == SWEEP);

/// [`TRACKING`] in octaves.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
pub const TRACKING_OCTAVES: [i32; SWEEP] = {
    let mut table = [0; SWEEP];
    let mut index = 0;
    while index < SWEEP {
        // Thousandths of a cent, 1,200,000 to the octave.
        table[index] = ((TRACKING[index] as i64 * OCTAVE as i64) / (CENTS as i64 * 1_000)) as i32;
        index += 1;
    }
    table
};

/// The share of each cycle, from its start, for which the square wave is
/// low, in Q31: one less [`SQUARE_DUTY`].
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
pub const SQUARE_LOW: [i32; SWEEP] = {
    let mut table = [0; SWEEP];
    let mut index = 0;
    while index < SWEEP {
        table[index] = (((1_000_000 - SQUARE_DUTY[index] as i64) << 31) / 1_000_000) as i32;
        index += 1;
    }
    table
};

/// [`SQUARE_HEIGHT`] as the signal across the filter's input pair.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "worked out by the compiler: a fault here stops the build, and no program"
)]
pub const SQUARE_DRIVE: [i32; SWEEP] = {
    let mut table = [0; SWEEP];
    let mut index = 0;
    while index < SWEEP {
        table[index] = drive(SQUARE_HEIGHT[index] as i64);
        index += 1;
    }
    table
};

/// A table of the oscillator's sweep read at a pitch in octaves from
/// [`PITCH_KEY`], along the straight line between its two nearest
/// entries; beyond either end, the end's entry. An entry and the next
/// differ by less than 2¹⁸. No division: it runs for each sample of
/// output.
#[must_use]
pub fn sweep(table: &[i32; SWEEP], octaves: i32) -> i32 {
    let above = octaves.saturating_add(SWEEP_FIRST_STEPS << SWEEP_STEP_BITS).clamp(0, SWEEP_SPAN);
    let index = (above >> SWEEP_STEP_BITS).cast_unsigned() as usize;
    let part = above & ((1 << SWEEP_STEP_BITS) - 1);
    let before = table.get(index).copied().unwrap_or(0);
    let after = table.get(index.saturating_add(1)).copied().unwrap_or(before);
    // The part in Q31, and the product doubled back.
    let rise = scale(after.wrapping_sub(before), part << (31 - SWEEP_STEP_BITS));
    before.wrapping_add(rise)
}
