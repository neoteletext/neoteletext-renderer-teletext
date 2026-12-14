//! The chip's analogue half, and the board after it: the voices' levels
//! and offsets, the state-variable filter, the mixer with its volume
//! control, and the board's output stage. It runs at the decimator's
//! intermediate rate, a quarter of the chip clock.
//!
//! Signals are in voice units: one unit is one step of the 12-bit waveform
//! at one step of the 8-bit envelope, so a voice at full envelope spans
//! [`FULL_SWING`] units.

use super::oscillator::WAVEFORM_MAX;
use super::{ChipClock, Variant};

/// The span of one voice at full envelope, in voice units.
const FULL_SWING: i32 = WAVEFORM_MAX as i32 * 255;

/// The same span in millivolts at the audio output of a synth6581 at full
/// volume.
///
/// Source: Levente Harsfalvi in "The C64 Digi" (C=Hacking 20, "Tests and
/// results"), measured on a 6581 with one voice in the mixer and its
/// envelope fully open: 5.29 V with the waveform at $FFF and 6.34 V with it
/// at 0.
const FULL_SWING_MILLIVOLTS: i32 = 6_340 - 5_290;

/// The waveform value at which a synth6581's envelope has no effect on the
/// voice's level, and what each voice adds to the mixer whatever its
/// envelope, in voice units.
///
/// Source: "The C64 Digi", "Tests and results". A voice with its envelope
/// closed puts the output at 5.70 V, between the 6.34 V of waveform 0 and
/// the 5.29 V of waveform $FFF at an open envelope: a higher waveform
/// value is a lower voltage, and the envelope has no effect at (6.34 -
/// 5.70) / (6.34 - 5.29) of the waveform's range. Each voice with a closed
/// envelope raises the output by 0.26 V ("5.69 - 5.43 = 0.26 volts"),
/// 0.25 of a voice's full swing. These offsets are what the volume
/// register multiplies when it is used to play samples (Yannes interview:
/// "By stopping an Oscillator, it was possible to apply a DC voltage to
/// this D/A"). Two emulators run as separate programs (sidplayfp 2.16.0,
/// both engines, measured 17 November 2026) have each silent voice add
/// 0.21 to 0.36 of a full swing.
const WAVEFORM_ZERO_6581: i32 = (6_340 - 5_700) * WAVEFORM_MAX as i32 / FULL_SWING_MILLIVOLTS;
const VOICE_OFFSET_6581: i32 = 260 * FULL_SWING / FULL_SWING_MILLIVOLTS;
/// What a synth6581's mixer adds by itself, in millivolts at the output of the
/// chip measured in "The C64 Digi", and in voice units: 0.08 of a voice's full
/// swing.
///
/// Source: fitted so that the step heard when the volume goes from 0 to
/// 15 with the chip silent, three voices' offsets and this one, is 0.82
/// of the span of a triangle at full volume: the middle of four real
/// chips, which have 0.57, 0.69, 0.98 and 1.53.
///
/// - 0.69 is the chip measured in "The C64 Digi": 0.72 V from volume 0 to 15
///   against the 1.05 V of a voice, its mixer alone 0.04 V the other way.
/// - The others are Stone Oakvalley's 6581 R4, R2 and R3, from his
///   recordings of Martin Galway's "Arkanoid" (6581-8580.com), which
///   opens with samples played by the volume register while the voices
///   are next to silent. Measured 17 November 2026: the loudness of that
///   opening against the loudness of the music from 8 to 22 s is -16.9,
///   -12.2 and -8.3 dB on the three chips, and -11.5 and -7.9 dB in two
///   emulators run as separate programs on the same tune (sidplayfp
///   2.16.0, both engines), whose own steps, measured from their output,
///   are 1.08 and 1.58 of a triangle's span. Each chip's step is an
///   emulator's times the ratio of the two loudnesses; the two emulators
///   give the same within 0.05.
///
/// Chips differ threefold in how loudly they play samples, and this is
/// the middle. (TODO-6427 fault 4: the offset at first, the -0.04 V
/// measured in "The C64 Digi", gave a step of 0.73; the second, fitted to one
/// emulator, 1.57.)
const MIXER_OFFSET_6581_MILLIVOLTS: i32 = 80;
const MIXER_OFFSET_6581: i32 = MIXER_OFFSET_6581_MILLIVOLTS * FULL_SWING / FULL_SWING_MILLIVOLTS;

/// The same for an synth8580: the waveform swings about its middle, each voice
/// adds a twentieth of a voice's full swing, and the mixer nothing.
///
/// Source: fitted so that the step heard when the volume goes from 0 to
/// 15 with the chip silent is 0.15 of the span of a triangle at full
/// volume, as on the one real chip measured: Stone Oakvalley's 8580 R5,
/// from his recording of "Arkanoid" (at [`MIXER_OFFSET_6581`]), whose
/// opening is 27.3 dB below its music where two emulators' are 24.6 and
/// 22.4 dB below with steps of 0.21 and 0.28; either gives the R5 0.15 to
/// 0.16. That the offset is the voices' and not the mixer's is public:
/// "There is no (or no significant) DC offset on the master volume D/A in the 8580"
/// ("The C64 Digi", "The 8580"), and samples played by the
/// volume register are "very quiet" on it (retroisle.com); both
/// emulators have each voice add 0.07, and one of them the mixer as much
/// again. That the waveform swings about its middle is from the two
/// emulators only: a voice held at waveform $FFF and at 0 with its
/// envelope open moves the step by half a swing one way and the other.
/// (TODO-6427 fault 4: a step of 0.05 at first, and 0.29 when fitted to
/// one emulator.)
const WAVEFORM_ZERO_8580: i32 = (WAVEFORM_MAX as i32 + 1) / 2;
const VOICE_OFFSET_8580: i32 = FULL_SWING / 20;
const MIXER_OFFSET_8580: i32 = 0;

/// The levels of a chip model's converters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Levels {
    /// The waveform value at which the envelope has no effect on the
    /// voice's level: the waveform swings about it.
    pub(super) waveform_zero: i32,
    /// What a voice adds to the mixer whatever its envelope, in voice
    /// units.
    pub(super) voice_offset: i32,
    /// What the mixer adds by itself.
    mixer_offset: i32,
}

impl Levels {
    /// The levels of a chip model.
    pub(super) const fn of(model: Variant) -> Self {
        match model {
            Variant::synth6581 => Self {
                waveform_zero: WAVEFORM_ZERO_6581,
                voice_offset: VOICE_OFFSET_6581,
                mixer_offset: MIXER_OFFSET_6581,
            },
            Variant::synth8580 => Self {
                waveform_zero: WAVEFORM_ZERO_8580,
                voice_offset: VOICE_OFFSET_8580,
                mixer_offset: MIXER_OFFSET_8580,
            },
        }
    }
}

/// Fraction bits of a filter coefficient.
const COEFFICIENT_BITS: u32 = 16;
/// Fraction bits of the damping, which reaches the square root of two.
const DAMPING_BITS: u32 = 15;

/// The largest magnitude a filter state may reach, in voice units. Three
/// voices are 2²² at most and the highest resonance here four times that;
/// the bound keeps every product in the filter inside 32 bits whatever the
/// registers hold.
const STATE_LIMIT: i32 = 1 << 25;
/// The largest magnitude of the mixer's sum: with the volume's four bits
/// it stays below 2³⁰, which [`scale`] takes.
const MIX_LIMIT: i32 = 1 << 26;

/// The cutoff register's width (data sheet, registers $15 and $16: "an
/// 11-bit number").
const CUTOFF_MAX: u32 = (1 << 11) - 1;

/// Fraction bits of synth6581's rise in hertz for each register step, and
/// of the bend's coefficient below that: as many as keep the square of
/// the bend's width times the coefficient inside 32 bits.
const CUTOFF_SLOPE_BITS: u32 = 8;
const CUTOFF_BEND_BITS: u32 = 11;

/// synth6581's cutoff curve: the middle one of seven real chips, in four
/// parts. From the bottom of the register the cutoff lies at a floor; it
/// bends upwards to a straight rise; the rise slackens at a knee; and it
/// stops at a top.
///
/// Source: the shape of its foot is an own model of the designer's
/// account that the cutoff is set by "FETs as voltage-controlled
/// resistors" (Yannes interview): a transistor does not conduct below its
/// threshold, so the bottom of the register leaves the cutoff at its
/// floor; above it the conductance, and with it the cutoff, rises in
/// proportion; the bend between is a parabola that meets both lines with
/// their slopes. That the 6581's curve is far from the straight line of
/// the data sheet, and that no two chips share one, is public
/// ("SID filter measurements", Michiel Boland: "On the old SID this did not really work";
/// "one probably won't find two identical 6581 chips", "The C64 Digi"; csdb.dk forum,
/// "6581 filter curves"). The data sheet's own figures give a floor of 140 Hz (30 Hz with
/// 2,200 pF capacitors, a cutoff inversely proportional to them, and the 470 pF on the
/// board around the chip, Commodore 64 schematic for assembly 250469) and a top of 12 kHz.
///
/// The figures are fitted to real chips, measured 17 November 2026 from
/// what their owners published:
///
/// - Stone Oakvalley's recordings of his 6581 R2 (date code 4982) and R4
///   (3387) playing Plogue's test program, "one-page BASIC SID benchmark", which sends
///   noise through each filter output with no resonance while the
///   cutoff's upper byte counts from 0 to 255
///   (6581-8580.com, "The SID Chips visualized & benched", 1 September 2015). Measured: the corner
///   of a two-pole low-pass fitted to the noise's spectrum in each 64
///   register steps, against the same chip's unfiltered noise.
/// - Michiel Boland's spectrogram of four real 6581s, his b1, b2, b5 and
///   b6, playing noise through the band-pass while the register sweeps
///   logarithmically ("SID filter measurements", November 2024).
///   Measured: the brightest frequency of each column of the picture,
///   which can be read to about a tenth, and no higher than 6 kHz.
/// - Stone Oakvalley's recordings of tunes on his 6581 R3 (2383), which
///   has no test recording: in the two tunes that sweep the filter its
///   spectrum is brighter than the R2's and darker than no other's.
///
/// The seven keep one order of brightness along the register: b2, b6 and
/// the R3, then the R2, then b5, the R4 and b1. The R2 is the middle chip,
/// and this curve is fitted to its corners. In hertz, the darkest chip,
/// the R2, the brightest chip, and this curve:
///
/// | Register | Darkest | R2 | Brightest | Here |
/// |---|---|---|---|---|
/// | $100 | 275 | 414 | 1,949 | 400 |
/// | $1A0 | 280 | 799 | 5,600 | 581 |
/// | $220 | 290 | 1,348 | above 6,000 | 1,388 |
/// | $2A0 | 330 | 2,723 | above 6,000 | 2,839 |
/// | $320 | 363 | 4,741 | above 6,000 | 4,936 |
/// | $3A0 | 450 | 7,479 | above 6,000 | 7,668 |
/// | $420 | 600 | 11,121 | above 6,000 | 10,612 |
/// | $4A0 | 800 | 12,010 | above 6,000 | 12,660 |
/// | $520 | 950 | 15,231 | above 6,000 | 14,708 |
/// | $7FF | 6,900 | above 16,000 | above 16,000 | 16,000 |
///
/// Two emulators run as separate programs (sidplayfp 2.16.0, both
/// engines at their defaults, measured the same way as the R2) lie
/// between the R2 and b6 below register $300, at 2.0 and 2.4 kHz for
/// $220, and with the R2 above it; the darkest and brightest settings of
/// the one that has a setting span 0.4 to 8.3 kHz there.
///
/// On every one of these chips the cutoff also rises with the level of
/// the signal in the filter, most where the curve bends; that is not
/// modelled, and the R2's corners are those of one voice of noise at
/// sustain 12. The test `the_6581_curve_is_the_middle_chips` holds the
/// curve to them. (TODO-6427 fault 2: the first curve, with a floor of
/// 140 Hz to register 384 and a top of 12 kHz, lay below the R2 by half
/// between $220 and $320; the second, fitted to one emulator's output,
/// lay above it by up to two between $1A0 and $2A0.)
mod curve_6581 {
    use super::CUTOFF_SLOPE_BITS;

    /// The floor, in hertz.
    pub(super) const FLOOR_HZ: u32 = 400;
    /// Where the bend from the floor to the rise starts and stops, in
    /// register steps.
    pub(super) const BEND: (u32, u32) = (320, 904);
    /// The middle of the bend: where the straight rise would meet the
    /// floor.
    pub(super) const THRESHOLD: u32 = u32::midpoint(BEND.0, BEND.1);
    /// The rise above the bend, in hertz a register step.
    pub(super) const SLOPE_HZ: u32 = 23;
    /// The same in [`CUTOFF_SLOPE_BITS`] fraction bits.
    pub(super) const SLOPE: u32 = SLOPE_HZ << CUTOFF_SLOPE_BITS;
    /// The register step at which the rise slackens.
    pub(super) const KNEE: u32 = 1056;
    /// The rise above the knee, in hertz a register step.
    pub(super) const UPPER_SLOPE_HZ: u32 = 16;
    /// The same in [`CUTOFF_SLOPE_BITS`] fraction bits.
    pub(super) const UPPER_SLOPE: u32 = UPPER_SLOPE_HZ << CUTOFF_SLOPE_BITS;
    /// The top, in hertz.
    pub(super) const TOP_HZ: u32 = 16_000;
}
/// What a squared distance into synth6581's bend is multiplied by, in
/// [`CUTOFF_BEND_BITS`] fraction bits more than the slope's: the slope
/// over twice the bend's width, so that the slope grows from nothing to
/// all of itself across the bend. Worked out here, once, so that setting
/// the cutoff does not divide.
const CUTOFF_BEND_COEFFICIENT: u32 =
    (curve_6581::SLOPE << CUTOFF_BEND_BITS) / (2 * (curve_6581::BEND.1 - curve_6581::BEND.0));

/// synth8580's cutoff at the bottom of the register, in hertz (data sheet:
/// "ranges from 30 Hz to 12 kHz").
const CUTOFF_FLOOR_8580_HZ: u32 = 30;
/// synth8580's rise: 7.25 Hz a register step, as a multiplier and a shift,
/// which puts the top of the register at 14.9 kHz.
///
/// Source: that the line is straight is public: the 8580's cutoff "is a
/// straight line on a linear scale, and is closer to the designers'
/// actual specifications" (retroisle.com), which are the data sheet's
/// 12 kHz, 5.85 Hz a step. Its slope is the middle of four real chips,
/// measured 17 November 2026:
///
/// - Michiel Boland's three 8580s, his b4, b8 and b10, whose spectrograms
///   "all look identical" ("SID filter measurements", November 2024):
///   the brightest frequency of each column of the picture where it lies
///   between 300 Hz and 4 kHz, less the 30 Hz, over the register: 7.8,
///   7.5 and 7.0 Hz a step, each readable to about a tenth.
/// - Stone Oakvalley's 8580 R5 (6581-8580.com), from his recordings of
///   three tunes that sweep the filter: with this chip playing the same
///   registers at slopes from 6.25 to 8 Hz a step, the two are as bright
///   as each other, by the spectrum's centroid, at 6.6, 6.7 and 7.3.
///
/// Two emulators run as separate programs (sidplayfp 2.16.0, both
/// engines at their defaults) have 6.75 and 9.6 Hz a step; the first was
/// this line's slope before (TODO-6427 fault 6: 12,500 Hz over the
/// register at first, 6.1 a step).
const CUTOFF_SLOPE_8580: (u32, u32) = (29, 2);

/// The damping (the reciprocal of Q) with no resonance: the square root of
/// two, a filter with no peak at all, in [`DAMPING_BITS`] fraction bits.
///
/// Source: own choice. Data sheet, register $17: "16 resonance settings
/// ranging linearly from no resonance (0) to maximum resonance (15)".
const DAMPING_NONE: u32 = 46_341;
/// synth6581's damping at the highest resonance, where the cutoff register
/// is at or below the foot of [`RESONANCE_RISE_6581`] and where it is at
/// or above its head: a Q of 1.2, a peak of 1.6 dB (1 / 1.2 = 5 / 6), and
/// a Q of 2.5, a peak of 8 dB (1 / 2.5 = 2 / 5). Between the two the
/// damping falls in proportion to the register. Between no resonance and
/// the highest it falls in equal steps, as a ladder of weighted resistors
/// feeding back a share of the output would make it (Yannes interview).
///
/// Source: the foot is fitted to three real chips. In Stone Oakvalley's
/// recordings of the tune "$11 Heaven" on his 6581 R2, R3 and R4
/// (6581-8580.com), which holds the highest resonance on a low-pass with
/// the cutoff register between 160 and 256, the loudness envelope of this
/// chip playing the same registers follows each recording better the
/// weaker the resonance: its correlation is 0.90, 0.86 and 0.85 at a Q of
/// 2.4, 0.96, 0.90 and 0.92 at 1.4, and 0.96, 0.90 and 0.93 at 1.0
/// (measured 17 November 2026). The head is from emulators only, for no
/// real chip was measured there: noise through the low-pass of two of
/// them, run as separate programs (sidplayfp 2.16.0, both engines), fits
/// a two-pole response with a Q of 0.9 to 1.4 for cutoff registers up to
/// $200, 1.7 at $2C0, 1.9 at $380 and 1.9 to 3.2 from $440 up, and of 0.6
/// to 1.3 at resonance 8, where equal steps of damping give 0.9 to 1.15.
/// That the older chip has little is public: the designer could not get
/// high resonance from the 6581 ("It would also have greatly improved the
/// filter, particularly in achieving high resonance", Yannes interview),
/// and the 8580 "can achieve higher resonances"
/// (Wikipedia, "MOS Technology 6581", "Revisions"). (TODO-6427: a Q of 2.4 at every cutoff
/// before, fitted to one emulator above register $400.)
const DAMPING_HIGHEST_6581: (u32, u32) = ((5 << DAMPING_BITS) / 6, (2 << DAMPING_BITS) / 5);
/// The cutoff registers between which synth6581's highest resonance rises,
/// and the width between them as a power of two.
///
/// Source: as [`DAMPING_HIGHEST_6581`]: the two emulators' resonance is
/// at its least up to register $200 and near its most from $500.
const RESONANCE_RISE_6581: (u32, u32) = (0x100, 0x500);
const RESONANCE_RISE_BITS: u32 = 10;
const _: () = assert!(RESONANCE_RISE_6581.1 - RESONANCE_RISE_6581.0 == 1 << RESONANCE_RISE_BITS);
/// What each step of synth8580's resonance multiplies its damping by, in
/// [`COEFFICIENT_BITS`] fraction bits: 0.9192, the fifteenth root of
/// 0.2828, so that the highest resonance is a Q of 2.5 (a peak of 8 dB;
/// 1 / 2.5 = 0.2828 * √2).
///
/// Source: from emulators only. Noise through the low-pass of two of
/// them, run as separate programs (sidplayfp 2.16.0, both engines,
/// measured 17 November 2026), fits a two-pole response with a Q of 0.64
/// to 0.81 with no resonance, 1.30 to 1.66 at resonance 8, and at
/// resonance 15 2.3 to 2.8 in one and 2.6 to 3.4 in the other. Equal
/// ratios from 0.707 to 2.5 give 1.39 at resonance 8; equal steps of
/// damping, as on the 6581, would give 1.14. No real chip settles it:
/// against Stone Oakvalley's recordings of three tunes on his 8580 R5,
/// this chip's envelope correlation and spectral distance do not move by
/// more than 0.006 and 0.1 dB for any Q from 1.5 to 3. The Q of 4 at
/// first was an own round figure (TODO-6427 fault 6). The test
/// `the_highest_resonance_is_the_one_fitted` works the fifteen steps out
/// again.
const DAMPING_RATIO_8580: u32 = 60_241;
/// Resonance settings above none.
const RESONANCE_STEPS: u32 = 15;

/// synth6581's high-pass output is mixed 3 dB below the others: 1/√2 in
/// [`COEFFICIENT_BITS`] fraction bits.
///
/// Source: retroisle.com, "The SID (Sound Interface Device) Chip": "the
/// highpass component of the filter was mixed in 3 dB attenuated compared
/// to the other outputs, making the sound more bassy". Two real chips
/// agree: in Stone Oakvalley's recordings of his 6581 R2 and R4 playing
/// Plogue's benchmark (at `curve_6581`), measured 17 November 2026, noise
/// through the high-pass lies 2 to 3 dB below the same noise sent past
/// the filter on the R2 and 4 dB below on the R4, above the cutoff.
const HIGH_PASS_GAIN_6581: u32 = 46_341;

/// Where synth6581's filter input begins to saturate, in voice units, and
/// the width of the knee above that as a power of two; beyond the knee the
/// input is flat, half the knee's width above its start.
///
/// Source: own model. The 6581's filter "often distorts" (Wikipedia) and
/// "is strongly nonlinear" ("The C64 Digi"); its amplifiers are inverters
/// with little gain (Yannes interview), which run out of swing. One voice
/// at full envelope, about 2²⁰ units, passes untouched; three together
/// are bent. The knee is a parabola from full gain to none.
const SATURATION_START: i32 = 1 << 20;
const SATURATION_WIDTH_BITS: u32 = 21;
/// The level beyond the knee.
const SATURATION_FLAT: i32 = SATURATION_START + (1 << (SATURATION_WIDTH_BITS - 1));
/// Bits dropped from the distance into the knee before it is squared, so
/// that the square fits 32 bits: the distance is below 2²¹.
const SATURATION_PRE_SHIFT: u32 = 6;
/// Shift from that square to distance² / (2 * width), the parabola's fall.
const SATURATION_POST_SHIFT: u32 = SATURATION_WIDTH_BITS + 1 - 2 * SATURATION_PRE_SHIFT;

/// What the mixer's sum times the volume's sixteen steps is multiplied by
/// to give output units, in [`COEFFICIENT_BITS`] fraction bits, for each
/// chip.
///
/// Source: own choice of scale. A sample's 16 bits stand for no voltage,
/// so the level is the crate's: one voice's sawtooth at full volume, past
/// the filter, stands on a 6581 at [`crate::REFERENCE_LEVEL_TENTHS`]
/// (`tests/levels.rs`: -23.0 dBFS RMS), and on an 8580 2.3 dB below.
/// Three pulses in step at full volume, the loudest three voices can be
/// with no filter, then peak at 13,260 of a sample's 32,767 on a 6581 and
/// 10,150 on an 8580, 7.9 dB and 10.2 dB below full scale; what the
/// filter's resonance brings near full scale is bent under it by the
/// output's limiter ([`crate::output::limit`]). (The gains were 40 and 31
/// before every instrument was given one level, and 64 for both chips at
/// first, with a hard clamp, which clipped three of nine tunes: TODO-6427
/// fault 5.) No real chip was measured for how loud one chip is against
/// the other: the recordings of real chips used elsewhere here are each
/// brought to full scale by their maker. From emulators only: one
/// triangle at full envelope and full volume spans 9,271 and 9,530 output
/// units on a 6581 in two of them run as separate programs (sidplayfp
/// 2.16.0, both engines, measured 17 November 2026) and 7,017 and 7,437
/// on an 8580, a ratio between the chips of 1.32 and 1.28; these gains'
/// ratio is 1.31.
const fn output_gain(model: Variant) -> u32 {
    match model {
        Variant::synth6581 => 34,
        Variant::synth8580 => 26,
    }
}

/// The share of the difference that the output stage's low-pass follows
/// in each intermediate sample, in [`COEFFICIENT_BITS`] fraction bits, for
/// each clock: 1 - exp(-4 / (clock * R * C)).
///
/// Source: Commodore 64 schematic for assembly 250469 (zimmers.net,
/// `250469-rev.A.pdf`, sheet 2): the chip's audio output passes R9, 10 kΩ,
/// to C74, 1 nF, at the base of the emitter follower Q3. The same parts
/// follow a 6581 on the earlier boards; the schematic's note that R8, the 1 kΩ load,
/// "should be removed for 8580 SID" (schematic, sheet 2) changes the level only, which this
/// model does not carry. The test `the_output_low_pass_is_the_boards_rc`
/// computes these again.
const fn output_low_pass(clock: ChipClock) -> u32 {
    match clock {
        ChipClock::Pal => 21_868,
        ChipClock::Ntsc => 21_214,
    }
}

/// Shift of the AC coupling's follower: the output loses its DC level
/// with a corner of the intermediate rate over 2π * 2¹¹, 19 Hz.
///
/// Source: own choice near the board's values: the output leaves through
/// C77, 10 µF (the same schematic), into a load the board does not fix;
/// 1 kΩ, the data sheet's standard load, would be 16 Hz.
const COUPLING_SHIFT: u32 = 11;
/// Fraction bits the coupling's state keeps below a sample: one more than
/// its shift, so that the level it settles to is within half a sample of
/// the true one.
const COUPLING_FRACTION_BITS: u32 = COUPLING_SHIFT + 1;
/// The largest magnitude the output stage takes, four times a sample's
/// range: with the coupling's fraction bits it stays inside 32 bits.
const OUTPUT_LIMIT: i32 = 1 << 17;

/// 2π * 2¹⁶ over the intermediate rate, in [`COEFFICIENT_BITS`] fraction
/// bits: the filter coefficient for a cutoff of one hertz. The coefficient
/// of the two integrators is 2 sin(π f / rate), taken as 2π f / rate: at
/// the highest cutoff here the two differ by less than one per cent.
///
/// Source: Hal Chamberlin, "Musical Applications of Microprocessors"
/// (1985), the digital state-variable filter. The test
/// `the_cutoff_scale_is_two_pi_over_the_rate` computes these again.
const fn cutoff_scale(clock: ChipClock) -> u32 {
    match clock {
        ChipClock::Pal => 109_561,
        ChipClock::Ntsc => 105_546,
    }
}

/// Bits of the mode and volume register (data sheet, register $18).
mod mode {
    pub(super) const LOW_PASS: u8 = 0x10;
    pub(super) const BAND_PASS: u8 = 0x20;
    pub(super) const HIGH_PASS: u8 = 0x40;
    pub(super) const VOICE_3_OFF: u8 = 0x80;
    pub(super) const VOLUME: u8 = 0x0F;
}

/// The filter, the mixer and the output stage.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Analogue {
    model: Variant,
    clock: ChipClock,
    cutoff: u32,
    resonance: u8,
    routing: u8,
    mode_volume: u8,
    /// The integrators' coefficient for the cutoff register: synth8580's,
    /// and synth6581's with no signal in the filter.
    coefficient: u32,
    damping: u32,
    low: i32,
    band: i32,
    /// The output stage's low-pass.
    output: i32,
    /// The DC level the coupling capacitor has taken up.
    coupling: i32,
}

impl Analogue {
    /// The analogue half as the chip's reset leaves it.
    pub(super) const fn new(model: Variant, clock: ChipClock) -> Self {
        Self {
            model,
            clock,
            cutoff: 0,
            resonance: 0,
            routing: 0,
            mode_volume: 0,
            coefficient: coefficient(model, clock, 0),
            damping: DAMPING_NONE,
            low: 0,
            band: 0,
            output: 0,
            coupling: 0,
        }
    }

    /// Writes the cutoff's low three bits (register $15).
    pub(super) fn write_cutoff_low(&mut self, value: u8) {
        self.cutoff = (self.cutoff & !0x7) | u32::from(value & 0x7);
        self.coefficient = coefficient(self.model, self.clock, self.cutoff);
        self.damping = damping(self.model, self.resonance, self.cutoff);
    }

    /// Writes the cutoff's upper eight bits (register $16).
    pub(super) fn write_cutoff_high(&mut self, value: u8) {
        self.cutoff = (self.cutoff & 0x7) | (u32::from(value) << 3);
        self.coefficient = coefficient(self.model, self.clock, self.cutoff);
        self.damping = damping(self.model, self.resonance, self.cutoff);
    }

    /// Writes the resonance and the routing bits (register $17).
    pub(super) fn write_resonance_routing(&mut self, value: u8) {
        self.resonance = value >> 4;
        self.routing = value & 0x0F;
        self.damping = damping(self.model, self.resonance, self.cutoff);
    }

    /// Writes the filter's mode and the volume (register $18).
    pub(super) fn write_mode_volume(&mut self, value: u8) {
        self.mode_volume = value;
    }

    /// Whether a voice, 0 to 2, goes through the filter.
    pub(super) const fn filters(&self, voice: u8) -> bool {
        self.routing >> voice & 1 != 0
    }

    /// Whether voice 3 is cut from the direct path (data sheet, register
    /// $18, "3 OFF").
    pub(super) const fn voice_3_off(&self) -> bool {
        self.mode_volume & mode::VOICE_3_OFF != 0
    }

    /// One intermediate sample: the sum of the voices sent to the filter
    /// and of those sent past it, in voice units, to one output sample.
    #[inline]
    pub(super) fn process(&mut self, filtered: i32, direct: i32) -> i16 {
        // The filter passes its pass band at the level it was given.
        // Source: for the 6581, Stone Oakvalley's recordings of his R2 and
        // R4 playing Plogue's benchmark (at `curve_6581`), measured 17
        // November 2026: with no resonance, noise through the low-pass
        // lies 0 to 1 dB above the same noise sent past the filter on the
        // R2 and 1 dB below it on the R4, in the pass band. Two emulators
        // run as separate programs have it 2 to 4 dB below with no
        // resonance and 1 dB above to 2 dB below with the highest; no
        // real chip was measured with resonance, and none is given here.
        let input = match self.model {
            Variant::synth6581 => saturate(filtered),
            Variant::synth8580 => filtered,
        };
        let coefficient = self.coefficient;
        // The two-integrator loop (Yannes interview: "a classic multi-mode
        // (state variable) VCF design"), in Chamberlin's digital form. Its
        // poles are inside the unit circle while the coefficient f and the
        // damping q keep f * q < 2 and f² + 2 f q < 4; the largest f here
        // is 0.42 and the largest q 1.42. The bounds on the states are for
        // synth6581's saturating input, which no such condition covers.
        let damped = scale(self.band, self.damping).wrapping_mul(1 << (COEFFICIENT_BITS - DAMPING_BITS));
        let high = input.wrapping_sub(self.low).wrapping_sub(damped);
        self.band = self.band.wrapping_add(scale(high, coefficient)).clamp(-STATE_LIMIT, STATE_LIMIT);
        self.low = self.low.wrapping_add(scale(self.band, coefficient)).clamp(-STATE_LIMIT, STATE_LIMIT);

        // "The C64 Digi": "the filter inverts phase", measured through the
        // low-pass. Each integrator of the loop inverts once more, so the
        // band-pass is upright and the high-pass inverted like the low.
        let mut mix = direct.wrapping_add(Levels::of(self.model).mixer_offset);
        if self.mode_volume & mode::LOW_PASS != 0 {
            mix = mix.wrapping_sub(self.low);
        }
        if self.mode_volume & mode::BAND_PASS != 0 {
            mix = mix.wrapping_add(self.band);
        }
        if self.mode_volume & mode::HIGH_PASS != 0 {
            mix = mix.wrapping_sub(match self.model {
                Variant::synth6581 => scale(high, HIGH_PASS_GAIN_6581),
                Variant::synth8580 => high,
            });
        }
        let volume = i32::from(self.mode_volume & mode::VOLUME);
        let level = scale(mix.clamp(-MIX_LIMIT, MIX_LIMIT).wrapping_mul(volume), output_gain(self.model))
            .clamp(-OUTPUT_LIMIT, OUTPUT_LIMIT);

        // The board: a low-pass, then the coupling capacitor.
        let step = scale(level.wrapping_sub(self.output), output_low_pass(self.clock));
        self.output = self.output.wrapping_add(step);
        let raised = self.output.wrapping_mul(1 << COUPLING_FRACTION_BITS);
        self.coupling = self.coupling.wrapping_add(raised.wrapping_sub(self.coupling) >> COUPLING_SHIFT);
        let coupled = self.output.wrapping_sub(self.coupling >> COUPLING_FRACTION_BITS);
        // The output's limiter stands here, where the chip's output
        // stage is, and not after the decimator: what it bends is then
        // bent at the chip's rate, where the harmonics that makes do not
        // fold back.
        crate::output::limit(coupled)
    }

    /// The filter's two states, for the tests that bound them.
    #[cfg(test)]
    const fn states(&self) -> (i32, i32) {
        (self.low, self.band)
    }
}

/// `value * coefficient / 2¹⁶`, rounded down, for a coefficient below 2¹⁶
/// and a value below 2³⁰ in magnitude. It is two 32-bit multiplications of
/// the value's halves, so that a processor with no 64-bit product does
/// not need one.
#[inline]
const fn scale(value: i32, coefficient: u32) -> i32 {
    let upper = value >> COEFFICIENT_BITS;
    let lower = value.cast_unsigned() & ((1 << COEFFICIENT_BITS) - 1);
    upper
        .wrapping_mul(coefficient.cast_signed())
        .wrapping_add((lower.wrapping_mul(coefficient) >> COEFFICIENT_BITS).cast_signed())
}

/// synth6581's saturating filter input: unchanged up to the knee, flat
/// beyond it.
#[inline]
const fn saturate(value: i32) -> i32 {
    let magnitude = value.saturating_abs();
    if magnitude <= SATURATION_START {
        return value;
    }
    let into = magnitude.wrapping_sub(SATURATION_START);
    let bent = if into >= 1 << SATURATION_WIDTH_BITS {
        SATURATION_FLAT
    } else {
        // The bits dropped before the square leave the parabola's end a
        // few units above the flat level; it is held to it.
        let cut = into >> SATURATION_PRE_SHIFT;
        let parabola = magnitude.wrapping_sub(cut.wrapping_mul(cut) >> SATURATION_POST_SHIFT);
        if parabola > SATURATION_FLAT { SATURATION_FLAT } else { parabola }
    };
    if value < 0 { bent.wrapping_neg() } else { bent }
}

/// The damping, the reciprocal of Q, for a resonance setting of 0 to 15
/// at a value of the cutoff register, which synth6581's depends on. It is
/// worked out when a register is written, not for each sample.
const fn damping(model: Variant, resonance: u8, register: u32) -> u32 {
    match model {
        Variant::synth6581 => {
            let (foot, head) = RESONANCE_RISE_6581;
            let into = if register <= foot {
                0
            } else if register >= head {
                head.saturating_sub(foot)
            } else {
                register.saturating_sub(foot)
            };
            let fall = DAMPING_HIGHEST_6581.0.saturating_sub(DAMPING_HIGHEST_6581.1);
            let highest = DAMPING_HIGHEST_6581.0.saturating_sub(fall.saturating_mul(into) >> RESONANCE_RISE_BITS);
            let span = DAMPING_NONE.saturating_sub(highest);
            DAMPING_NONE.saturating_sub(span.saturating_mul(resonance as u32) / RESONANCE_STEPS)
        }
        Variant::synth8580 => {
            let mut damping = DAMPING_NONE.cast_signed();
            let mut step = 0;
            while step < resonance {
                damping = scale(damping, DAMPING_RATIO_8580);
                step = step.saturating_add(1);
            }
            damping.cast_unsigned()
        }
    }
}

/// The cutoff in hertz for a value of the cutoff register.
pub(super) const fn cutoff_hz(model: Variant, register: u32) -> u32 {
    let register = if register > CUTOFF_MAX { CUTOFF_MAX } else { register };
    match model {
        Variant::synth6581 => {
            let rise = if register <= curve_6581::BEND.0 {
                0
            } else if register < curve_6581::BEND.1 {
                // The parabola whose slope grows from nothing to the
                // line's across the bend: slope * d² / (2 * width).
                let into = register.saturating_sub(curve_6581::BEND.0);
                into.saturating_mul(into).saturating_mul(CUTOFF_BEND_COEFFICIENT) >> CUTOFF_BEND_BITS
            } else if register <= curve_6581::KNEE {
                curve_6581::SLOPE.saturating_mul(register.saturating_sub(curve_6581::THRESHOLD))
            } else {
                let knee = curve_6581::SLOPE.saturating_mul(curve_6581::KNEE.saturating_sub(curve_6581::THRESHOLD));
                knee.saturating_add(curve_6581::UPPER_SLOPE.saturating_mul(register.saturating_sub(curve_6581::KNEE)))
            };
            let hz = curve_6581::FLOOR_HZ.saturating_add(rise >> CUTOFF_SLOPE_BITS);
            if hz > curve_6581::TOP_HZ { curve_6581::TOP_HZ } else { hz }
        }
        Variant::synth8580 => {
            CUTOFF_FLOOR_8580_HZ.saturating_add(register.saturating_mul(CUTOFF_SLOPE_8580.0) >> CUTOFF_SLOPE_8580.1)
        }
    }
}

/// The integrators' coefficient for a value of the cutoff register.
const fn coefficient(model: Variant, clock: ChipClock, register: u32) -> u32 {
    cutoff_hz(model, register).saturating_mul(cutoff_scale(clock)) >> COEFFICIENT_BITS
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "a test"
)]
mod tests {
    use super::{
        Analogue, CUTOFF_BEND_COEFFICIENT, CUTOFF_MAX, ChipClock, DAMPING_BITS, DAMPING_NONE, FULL_SWING, Levels,
        MIX_LIMIT, SATURATION_FLAT, SATURATION_START, STATE_LIMIT, Variant, coefficient, curve_6581, cutoff_hz,
        cutoff_scale, damping, output_low_pass, saturate, scale,
    };

    /// A small generator of test values (a 64-bit linear congruential
    /// generator; the constants are Knuth's MMIX).
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u32 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 32) as u32
        }
    }

    /// e^-(numerator / denominator) in 32 fraction bits, by its power
    /// series in integers.
    fn exp_negative(numerator: u128, denominator: u128) -> u128 {
        let one = 1u128 << 64;
        let x = (numerator << 64) / denominator;
        let (mut sum, mut term, mut negative) = (one, one, true);
        for k in 1..40u128 {
            term = term * x / one / k;
            sum = if negative { sum - term } else { sum + term };
            negative = !negative;
        }
        sum >> 32
    }

    #[test]
    fn the_output_low_pass_is_the_boards_rc() {
        // R9 = 10 kΩ and C74 = 1 nF: RC = 10 µs, so an intermediate sample
        // of four cycles is 400,000 / clock time constants.
        for clock in [ChipClock::Pal, ChipClock::Ntsc] {
            let share = (1u128 << 32) - exp_negative(400_000, u128::from(clock.hz()));
            let rounded = (share + (1 << 15)) >> 16;
            assert_eq!(u128::from(output_low_pass(clock)), rounded, "{clock:?}");
        }
    }

    #[test]
    fn the_cutoff_scale_is_two_pi_over_the_rate() {
        // 2π * 2³² / (clock / 4), with π to sixteen digits.
        const PI_E15: u128 = 3_141_592_653_589_793;
        for clock in [ChipClock::Pal, ChipClock::Ntsc] {
            let scale = 2 * PI_E15 * (1 << 32) * 4 / (u128::from(clock.hz()) * 1_000_000_000_000_000);
            assert!(u128::from(cutoff_scale(clock)).abs_diff(scale) <= 1, "{clock:?}: {scale}");
        }
    }

    #[test]
    fn levels_are_the_measured_ones() {
        let levels = Levels::of(Variant::synth6581);
        assert_eq!(levels.waveform_zero, 2496);
        // 0.26 V and 0.08 V of the 1.05 V that 4095 * 255 units are:
        // three voices and the mixer are 0.82 of them.
        assert_eq!(levels.voice_offset, 258_570);
        assert_eq!(levels.mixer_offset, 79_560);
        assert_eq!((3 * levels.voice_offset + levels.mixer_offset) * 100 / FULL_SWING, 81);
        // synth8580's: three voices of a twentieth each, 0.15.
        let levels = Levels::of(Variant::synth8580);
        assert_eq!((levels.waveform_zero, levels.voice_offset, levels.mixer_offset), (2048, 52_211, 0));
    }

    #[test]
    fn the_highest_resonance_is_the_one_fitted() {
        // No resonance is a Q of 1 / √2 on both chips at every cutoff, and
        // the damping falls with every step.
        for model in [Variant::synth6581, Variant::synth8580] {
            for register in [0, 0x300, CUTOFF_MAX] {
                assert_eq!(damping(model, 0, register), DAMPING_NONE);
                for resonance in 1..16 {
                    let (now, last) = (damping(model, resonance, register), damping(model, resonance - 1, register));
                    assert!(now < last, "{model:?} {resonance} at {register}");
                }
            }
        }
        // synth6581's highest: 1 / 1.2 up to register $100, 1 / 2.5 from
        // $500, in 15 fraction bits, and never rising with the register
        // between. TODO-6427: 1 / 2.4 at every cutoff before, 13,653.
        let highest = |register: u32| damping(Variant::synth6581, 15, register);
        assert_eq!((highest(0), highest(0x100)), (27_306, 27_306));
        assert_eq!((highest(0x500), highest(CUTOFF_MAX)), (13_107, 13_107));
        assert!(highest(0x300).abs_diff(u32::midpoint(27_306, 13_107)) <= 1);
        for register in 1..=CUTOFF_MAX {
            assert!(highest(register) <= highest(register - 1), "{register}");
        }
        // synth8580's, the same at every cutoff: 1 / 2.5, within a half
        // per cent for the rounding of its fifteen steps; and its middle,
        // 1 / 1.39.
        for register in [0, CUTOFF_MAX] {
            assert!(damping(Variant::synth8580, 15, register).abs_diff((1 << DAMPING_BITS) * 2 / 5) < 66);
            assert!(damping(Variant::synth8580, 8, register).abs_diff((1 << DAMPING_BITS) * 100 / 139) < 240);
        }
    }

    #[test]
    fn scale_is_the_64_bit_product() {
        let mut random = Random(1);
        for _ in 0..100_000 {
            let value = (random.next() as i32) >> 2;
            let coefficient = random.next() >> 16;
            let exact = (i64::from(value) * i64::from(coefficient)) >> 16;
            assert_eq!(i64::from(scale(value, coefficient)), exact, "{value} * {coefficient}");
        }
    }

    #[test]
    fn the_cutoff_rises_with_the_register_on_both_chips() {
        for model in [Variant::synth6581, Variant::synth8580] {
            for register in 1..=CUTOFF_MAX {
                assert!(cutoff_hz(model, register) >= cutoff_hz(model, register - 1), "{model:?} at {register}");
                for clock in [ChipClock::Pal, ChipClock::Ntsc] {
                    assert!(coefficient(model, clock, register) >= coefficient(model, clock, register - 1));
                }
            }
            assert!(cutoff_hz(model, CUTOFF_MAX) > 20 * cutoff_hz(model, 0));
        }
    }

    #[test]
    fn the_6581_curve_has_a_floor_a_bend_two_rises_and_a_top() {
        use curve_6581::{BEND, FLOOR_HZ, KNEE, SLOPE_HZ, THRESHOLD, TOP_HZ, UPPER_SLOPE_HZ};
        let hz = |register: u32| cutoff_hz(Variant::synth6581, register);
        assert_eq!((hz(0), hz(BEND.0)), (FLOOR_HZ, FLOOR_HZ));
        // The straight rise from where it would meet the floor, half way
        // along the bend; then the slacker rise from the knee.
        for register in [BEND.1, u32::midpoint(BEND.1, KNEE), KNEE] {
            assert_eq!(hz(register), FLOOR_HZ + (register - THRESHOLD) * SLOPE_HZ, "{register}");
        }
        assert_eq!(hz(KNEE + 100), hz(KNEE) + 100 * UPPER_SLOPE_HZ);
        // The bend leaves the floor level and meets the line at the
        // line's slope, and its arithmetic stays inside 32 bits.
        assert!(hz(BEND.0 + 1) - hz(BEND.0) <= 1);
        let near = SLOPE_HZ - 1..=SLOPE_HZ + 1;
        assert!(near.contains(&(hz(BEND.1) - hz(BEND.1 - 1))), "{}", hz(BEND.1) - hz(BEND.1 - 1));
        assert!(near.contains(&(hz(BEND.1 + 1) - hz(BEND.1))));
        let width = u64::from(BEND.1 - BEND.0);
        assert!(u32::try_from(width * width * u64::from(CUTOFF_BEND_COEFFICIENT)).is_ok());
        // The top is reached inside the register and held.
        assert!(hz(CUTOFF_MAX - 256) == TOP_HZ && hz(CUTOFF_MAX) == TOP_HZ);
        assert!(hz(KNEE) < TOP_HZ);
    }

    #[test]
    fn the_6581_curve_is_the_middle_chips() {
        // The low-pass corners of Stone Oakvalley's 6581 R2, the middle
        // one of seven real chips, measured 17 November 2026 from his
        // recording of the benchmark (the table at `curve_6581`), in
        // hertz for each register. The curve passes within three tenths
        // of each. TODO-6427 fault 2: the curve fitted to one emulator's
        // output had 2,826 Hz at $220, twice the R2's, and the one before
        // it 526 Hz, two fifths.
        let middle = [
            (0x160, 465),
            (0x1A0, 799),
            (0x1E0, 924),
            (0x220, 1_348),
            (0x260, 1_662),
            (0x2A0, 2_723),
            (0x2E0, 3_603),
            (0x320, 4_741),
            (0x360, 6_017),
            (0x3A0, 7_479),
            (0x3E0, 9_176),
            (0x420, 11_121),
            (0x460, 10_624),
            (0x4A0, 12_010),
            (0x4E0, 13_362),
            (0x520, 15_231),
        ];
        for (register, measured) in middle {
            let found = cutoff_hz(Variant::synth6581, register);
            assert!(found.abs_diff(measured) * 10 <= measured * 3, "${register:03X}: {found} Hz for {measured}");
        }
        // And between the darkest and the brightest of the seven where
        // both could be read: Michiel Boland's b1 and b2.
        for (register, darkest, brightest) in [(0x100, 275, 1_949), (0x180, 278, 5_248), (0x200, 288, 6_918)] {
            let found = cutoff_hz(Variant::synth6581, register);
            assert!(found > darkest && found < brightest, "${register:03X}: {found} Hz");
        }
    }

    #[test]
    fn the_8580_curve_is_a_straight_line() {
        assert_eq!(cutoff_hz(Variant::synth8580, 0), 30);
        assert_eq!(cutoff_hz(Variant::synth8580, 1024), 30 + 7_424);
        assert_eq!(cutoff_hz(Variant::synth8580, CUTOFF_MAX), 30 + 14_840);
        // The slope lies among four real chips', measured 17 November
        // 2026 (CUTOFF_SLOPE_8580): 6.6 to 7.3 Hz a register step on Stone
        // Oakvalley's R5, and 7.0, 7.5 and 7.8 on Michiel Boland's three.
        // In hundredths of a hertz over a thousand steps.
        let rise = cutoff_hz(Variant::synth8580, 1000) - cutoff_hz(Variant::synth8580, 0);
        assert!((7_000..=7_500).contains(&rise), "{rise}");
        for register in 1..=CUTOFF_MAX {
            let step = cutoff_hz(Variant::synth8580, register) - cutoff_hz(Variant::synth8580, register - 1);
            assert!((7..=8).contains(&step), "{register}: {step}");
        }
    }

    #[test]
    fn the_coefficient_stays_inside_the_stable_range() {
        // f * q < 2 and f² + 2 f q < 4 with the damping q at most √2: in
        // 16 fraction bits, with q rounded up to 1.4143.
        const ONE: u64 = 1 << 16;
        const DAMPING: u64 = 92_688;
        for model in [Variant::synth6581, Variant::synth8580] {
            for clock in [ChipClock::Pal, ChipClock::Ntsc] {
                let highest =
                    u64::from((0..=CUTOFF_MAX).map(|register| coefficient(model, clock, register)).max().unwrap());
                assert!(highest * DAMPING < 2 * ONE * ONE, "{model:?} {clock:?}: {highest}");
                assert!(highest * highest + 2 * highest * DAMPING < 4 * ONE * ONE, "{model:?} {clock:?}: {highest}");
                // And 2π f / rate stands for 2 sin(π f / rate) within one
                // per cent: the coefficient is below a half.
                assert!(highest < ONE / 2, "{model:?} {clock:?}: {highest}");
                assert!(coefficient(model, clock, 0) > 0);
            }
        }
    }

    #[test]
    fn saturation_is_monotonic_bounded_and_odd() {
        let mut last = saturate(-MIX_LIMIT);
        for value in (-MIX_LIMIT..=MIX_LIMIT).step_by(4_099) {
            let bent = saturate(value);
            assert!(bent >= last, "at {value}");
            assert!(bent.abs() <= SATURATION_FLAT);
            assert_eq!(saturate(-value), -bent);
            if value.abs() <= SATURATION_START {
                assert_eq!(bent, value);
            }
            last = bent;
        }
    }

    #[test]
    fn the_filter_stays_bounded_for_any_registers_and_any_input() {
        let mut random = Random(6581);
        for model in [Variant::synth6581, Variant::synth8580] {
            for clock in [ChipClock::Pal, ChipClock::Ntsc] {
                let mut analogue = Analogue::new(model, clock);
                for _ in 0..2_000 {
                    analogue.write_cutoff_low(random.next() as u8);
                    analogue.write_cutoff_high(random.next() as u8);
                    analogue.write_resonance_routing(random.next() as u8);
                    analogue.write_mode_volume(random.next() as u8);
                    // Inputs of any sign up to three voices at their
                    // largest, held, alternating and random.
                    let largest = 3 * (FULL_SWING + Levels::of(model).voice_offset);
                    let kind = random.next() % 3;
                    for sample in 0..200 {
                        let input = match kind {
                            0 => largest,
                            1 if sample % 2 == 0 => largest,
                            1 => -largest,
                            _ => (random.next() as i32) % largest,
                        };
                        let _ = analogue.process(input, -input);
                        let (low, band) = analogue.states();
                        assert!(low.abs() <= STATE_LIMIT && band.abs() <= STATE_LIMIT);
                    }
                }
            }
        }
    }

    #[test]
    fn a_silent_filter_settles_to_silence() {
        for model in [Variant::synth6581, Variant::synth8580] {
            let mut analogue = Analogue::new(model, ChipClock::Pal);
            analogue.write_cutoff_high(0x80);
            analogue.write_resonance_routing(0xF7);
            analogue.write_mode_volume(0x7F);
            for _ in 0..1_000 {
                let _ = analogue.process(FULL_SWING, 0);
            }
            for _ in 0..200_000 {
                let _ = analogue.process(0, 0);
            }
            let (low, band) = analogue.states();
            // Rounding leaves a few units of the 2²⁰ of a voice.
            assert!(low.abs() < 64 && band.abs() < 64, "{model:?}: {low} {band}");
        }
    }
}
