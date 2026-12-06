//! The structure's fixed figures: the size, the lines and their all-passes,
//! the input diffusers, the early reflections, the modulation, and the
//! storage they make (`~/devel/synthesizer-reference/reverb/design.md`
//! sections 2, 3, 5 and 7; DEC-7771).
//!
//! Every length is worked out here by the compiler from the design's own
//! figures, so that the derivation is in the code and not only its result.

use crate::SAMPLE_RATE;

/// The lines of the network.
///
/// Source: design.md section 2 item 7 ("16 delay lines").
pub const LINES: usize = 16;

/// The size every length is built at, as a fraction: 0.80, fixed.
///
/// Source: DEC-7771 version 3, "The size control, and the live patent on
/// it": claim 10 of US 10,559,295 (Abel, live to 7 December 2038) reads on
/// a network of delay lines each with a nominal length, at least one
/// adjusted from it by a room size control. Proposed there, pending the
/// owner's ruling: "build with the size fixed at its default, 0.80. The 16
/// line lengths, their all-passes and the early-reflection times are
/// computed once at size 0.80 and never change; controller 104 is accepted
/// and changes nothing". 0.80 is the design's default (controller 104 at
/// 106, `0.25 × 4^(106 ÷ 127)` = 0.7998, design.md section 6), taken as
/// four fifths. Should the owner rule the size control in, this becomes a
/// setting and the storage is sized at size 1.
pub const SIZE: (u32, u32) = (4, 5);

/// The lines' lengths at full size, in samples at 48 kHz: the nearest
/// distinct primes to 16 points geometric from 30 to 100 ms.
///
/// Source: design.md section 3, "Lengths at full size".
const FULL_SIZE_LINES: [u32; LINES] =
    [1439, 1559, 1693, 1831, 1987, 2153, 2333, 2531, 2741, 2963, 3217, 3491, 3769, 4091, 4423, 4801];

/// The lengths of the all-passes inside the lines at full size: the
/// nearest unused primes to 16 points geometric from 3 to 13 ms.
///
/// Source: design.md section 3, "The all-passes inside them".
const FULL_SIZE_ALL_PASSES: [u32; LINES] =
    [149, 157, 173, 193, 211, 233, 257, 283, 317, 347, 383, 421, 467, 509, 569, 619];

/// Whether `value` is prime, by trial division.
#[allow(clippy::arithmetic_side_effects, reason = "evaluated by the compiler alone: every caller is a constant item")]
const fn is_prime(value: u32) -> bool {
    if value < 2 {
        return false;
    }
    let mut divisor = 2;
    while divisor * divisor <= value {
        if value.is_multiple_of(divisor) {
            return false;
        }
        divisor += 1;
    }
    true
}

/// Whether `candidate` is not among the first `taken` of `used`.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: every caller is a constant item"
)]
const fn unused(candidate: u32, used: &[u32], taken: usize) -> bool {
    let mut index = 0;
    while index < taken {
        if used[index] == candidate {
            return false;
        }
        index += 1;
    }
    true
}

/// The prime nearest `value × numerator ÷ denominator` that is not among
/// the first `taken` of `used`; of two as near, the lower.
///
/// The search starts at the nearest whole number and widens a sample at a
/// time; the first width at which a prime is found holds the nearest,
/// since the start is within half a sample of the point.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: every caller is a constant item"
)]
const fn nearest_prime(value: u32, numerator: u32, denominator: u32, used: &[u32], taken: usize) -> u32 {
    let point = value as u64 * numerator as u64;
    let denominator = denominator as u64;
    let start = ((2 * point + denominator) / (2 * denominator)) as u32;
    let mut width = 0;
    loop {
        let lower = start.saturating_sub(width);
        let upper = start + width;
        let lower_fits = width <= start && is_prime(lower) && unused(lower, used, taken);
        let upper_fits = is_prime(upper) && unused(upper, used, taken);
        // Distances from the point, in units of 1 ÷ denominator.
        let lower_distance = (lower as u64 * denominator).abs_diff(point);
        let upper_distance = (upper as u64 * denominator).abs_diff(point);
        if lower_fits && (!upper_fits || lower_distance <= upper_distance) {
            return lower;
        }
        if upper_fits {
            return upper;
        }
        width += 1;
    }
}

/// `lengths` at size [`SIZE`]: each the nearest prime to its scaled
/// length not already taken by an earlier one (design.md section 3,
/// "Size").
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: every caller is a constant item"
)]
const fn at_size(lengths: [u32; LINES]) -> [u32; LINES] {
    let mut scaled = [0; LINES];
    let mut index = 0;
    while index < LINES {
        scaled[index] = nearest_prime(lengths[index], SIZE.0, SIZE.1, &scaled, index);
        index += 1;
    }
    scaled
}

/// The sum of `lengths`.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: every caller is a constant item"
)]
const fn sum<const N: usize>(lengths: [u32; N]) -> u32 {
    let mut total = 0;
    let mut index = 0;
    while index < N {
        total += lengths[index];
        index += 1;
    }
    total
}

/// The lines' lengths at size 0.80, in samples: 1151, 1249, 1361, 1459,
/// 1583, 1723, 1867, 2027, 2203, 2371, 2579, 2791, 3019, 3271, 3539, 3847.
/// Distinct primes, so every pair is coprime.
pub const LINE_LENGTHS: [u32; LINES] = at_size(FULL_SIZE_LINES);
/// Their sum: 36,040 samples, 0.751 s.
pub const LINE_LENGTHS_SUM: u32 = sum(LINE_LENGTHS);
const _: () = assert!(LINE_LENGTHS_SUM == 36_040);

/// The lines' all-passes at size 0.80, in samples: 113, 127, 139, 157, 167,
/// 191, 211, 227, 251, 277, 307, 337, 373, 409, 457, 499 (2.4 to 10.4 ms).
pub const ALL_PASS_LENGTHS: [u32; LINES] = at_size(FULL_SIZE_ALL_PASSES);
/// Their sum: 4,242 samples.
pub const ALL_PASS_LENGTHS_SUM: u32 = sum(ALL_PASS_LENGTHS);
const _: () = assert!(ALL_PASS_LENGTHS_SUM == 4_242);
// Every all-pass is shorter than the shortest line, so no all-pass length
// is a line's.
#[allow(clippy::indexing_slicing, reason = "evaluated by the compiler alone")]
const _: () = assert!(ALL_PASS_LENGTHS[LINES - 1] < LINE_LENGTHS[0]);

/// The all-passes' gain inside the lines: a half, so that its two products
/// are halvings.
///
/// Source: design.md section 2 item 8 ("gain 1/2").
pub const ALL_PASS_SHIFT: u32 = 1;

/// Each line's loop length, the line and its all-pass, in samples: the
/// `m_i` of the decay law (design.md section 4).
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: a constant item"
)]
pub const LOOP_LENGTHS: [u32; LINES] = {
    let mut loops = [0; LINES];
    let mut index = 0;
    while index < LINES {
        loops[index] = LINE_LENGTHS[index] + ALL_PASS_LENGTHS[index];
        index += 1;
    }
    loops
};

/// The most a line's read moves either way, in samples.
///
/// Source: design.md section 6, controller 107 ("0 to 32").
pub const DEPTH_MOST: u32 = 32;

/// Samples a line keeps beyond its length: the most modulation and the
/// cubic's reach.
///
/// Source: design.md section 7 ("each its length plus 36 (the most
/// modulation, 32, and the cubic's 4)"). The cubic reads one sample newer
/// and two older than its point, so a line read at most `length + 32`
/// back reaches `length + 34`, inside a ring of `length + 36`.
pub const LINE_SPARE: u32 = DEPTH_MOST + 4;

/// Each line's ring, in words.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: a constant item"
)]
pub const LINE_RINGS: [u32; LINES] = {
    let mut rings = [0; LINES];
    let mut index = 0;
    while index < LINES {
        rings[index] = LINE_LENGTHS[index] + LINE_SPARE;
        index += 1;
    }
    rings
};

/// Dattorro's sample rate, at which his diffusers' lengths are given.
///
/// Source: Dattorro 1997 Part 1, Table 1 ("Fs = 29761 Hz").
const DATTORRO_RATE: u32 = 29_761;

/// The input diffusers: four Schroeder all-passes in series.
pub const DIFFUSERS: usize = 4;

/// The input diffusers' lengths at 48 kHz: Dattorro's 142, 107, 379 and 277
/// samples at his rate, each the nearest prime once scaled: 229, 173, 613
/// and 449.
///
/// Source: Dattorro 1997 Part 1, Fig. 1 and Table 1; design.md section 2
/// item 5 ("scaled to 48 kHz and made prime").
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: a constant item"
)]
pub const DIFFUSER_LENGTHS: [u32; DIFFUSERS] = {
    let dattorro = [142, 107, 379, 277];
    let mut lengths = [0; DIFFUSERS];
    let mut index = 0;
    while index < DIFFUSERS {
        lengths[index] = nearest_prime(dattorro[index], SAMPLE_RATE, DATTORRO_RATE, &lengths, index);
        index += 1;
    }
    lengths
};
/// Their sum: 1,464 words.
pub const DIFFUSER_LENGTHS_SUM: u32 = sum(DIFFUSER_LENGTHS);
const _: () = assert!(DIFFUSER_LENGTHS_SUM == 1_464);

/// One in Q28, the fixed point of every gain.
pub const ONE_Q28: i32 = 1 << 28;

/// The input diffusers' gains, Q28: 0.75, 0.75, 0.625 and 0.625.
///
/// Source: Dattorro 1997 Part 1, Table 1 ("input diffusion 1: 0.750",
/// "input diffusion 2: 0.625"), the first for the first two all-passes and
/// the second for the last two (Fig. 1).
pub const DIFFUSER_GAINS: [i32; DIFFUSERS] = [ONE_Q28 / 4 * 3, ONE_Q28 / 4 * 3, ONE_Q28 / 8 * 5, ONE_Q28 / 8 * 5];

/// The early reflections.
pub const TAPS: usize = 8;

/// The early reflections' times after the pre-delay at full size, in
/// tenths of a millisecond.
///
/// Source: design.md section 5 ("7.1, 11.9, 17.3, 23.9, 31.1, 41.3, 53.9
/// and 70.1 ms times the size").
const FULL_SIZE_TAP_TENTHS: [u32; TAPS] = [71, 119, 173, 239, 311, 413, 539, 701];

/// Tenths of a millisecond in a second.
const TENTHS_PER_SECOND: u32 = 10_000;

/// The early reflections' times after the pre-delay at size 0.80, in
/// samples, each rounded to the nearest: 273, 457, 664, 918, 1194, 1586,
/// 2070 and 2692 (5.7 to 56.1 ms). They are fixed with the size: they do
/// not form part of the feedback network, but scaling them by a size
/// control is near enough claim 10's purpose that the cautious build fixes
/// them too (`reverb/patents/search-2026-12-04.md`, "What can replace it",
/// item 2).
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: a constant item"
)]
pub const TAP_SAMPLES: [u32; TAPS] = {
    let mut taps = [0; TAPS];
    let mut index = 0;
    while index < TAPS {
        let scaled = FULL_SIZE_TAP_TENTHS[index] as u64 * SAMPLE_RATE as u64 * SIZE.0 as u64;
        let denominator = TENTHS_PER_SECOND as u64 * SIZE.1 as u64;
        taps[index] = ((2 * scaled + denominator) / (2 * denominator)) as u32;
        index += 1;
    }
    taps
};

/// The early reflections' gains, Q28: 0.84, −0.71, 0.62, −0.55, 0.47,
/// −0.39, 0.33 and −0.27, falling about 1.5 dB a tap, alternating in sign.
///
/// Source: design.md section 5 (own choices of the design, to be judged).
pub const TAP_GAINS: [i32; TAPS] = {
    /// Hundredths in a whole.
    const HUNDREDTHS: i64 = 100;
    let hundredths: [i64; TAPS] = [84, -71, 62, -55, 47, -39, 33, -27];
    let mut gains = [0; TAPS];
    let mut index = 0;
    while index < TAPS {
        #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects, reason = "evaluated by the compiler alone")]
        {
            gains[index] = (hundredths[index] * ONE_Q28 as i64 / HUNDREDTHS) as i32;
            index += 1;
        }
    }
    gains
};

/// Milliseconds in a second.
const MS_PER_SECOND: u32 = 1_000;

/// The earliest any early reflection may come after the input, in
/// milliseconds.
///
/// Source: DEC-7771 version 3, "The early reflections, and a second live
/// patent": claims 18 and 46 of US 8,041,045 (Burwen, in force to 18 June
/// 2030 if its fees were paid) read on a delay line of input samples read
/// at a stored list of (time, gain) pairs and summed, where at least one
/// position is "delayed from the then current digital sample of the input
/// waveform by no more than 15 milliseconds". Proposed there, pending the
/// owner's ruling: "no early tap comes sooner than 16 ms after the input
/// ... moving all eight taps later together when the pre-delay is short,
/// so their pattern is kept". Should the fee record show the patent
/// lapsed, this can be zero.
pub const EARLIEST_TAP_MS: u32 = 16;

/// [`EARLIEST_TAP_MS`] in samples: 768.
pub const EARLIEST_TAP: u32 = SAMPLE_RATE / MS_PER_SECOND * EARLIEST_TAP_MS;

/// The least the taps' common start (the pre-delay, ordinarily) may be, in
/// samples, so that the first tap comes no sooner than [`EARLIEST_TAP`]
/// after the input: 495.
#[allow(clippy::indexing_slicing, reason = "evaluated by the compiler alone: a constant item")]
pub const TAP_START_LEAST: u32 = EARLIEST_TAP.saturating_sub(TAP_SAMPLES[0]);
// The taps rise, so the first is the earliest.
#[allow(clippy::indexing_slicing, reason = "evaluated by the compiler alone")]
const _: () = {
    let mut index = 1;
    while index < TAPS {
        assert!(TAP_SAMPLES[index] > TAP_SAMPLES[index - 1]);
        index += 1;
    }
    assert!(TAP_START_LEAST + TAP_SAMPLES[0] >= EARLIEST_TAP);
};

/// The longest pre-delay, in milliseconds.
///
/// Source: design.md section 6, controller 103 ("500 ms × (v ÷ 127)²").
pub const PRE_DELAY_MOST_MS: u32 = 500;

/// The longest pre-delay, in samples: 24,000.
pub const PRE_DELAY_MOST: u32 = SAMPLE_RATE / MS_PER_SECOND * PRE_DELAY_MOST_MS;

/// The pre-delay line's cells: the longest pre-delay and the last tap after
/// it, and the sample written now, which a pre-delay of nothing reads:
/// 26,693 (556 ms).
#[allow(clippy::indexing_slicing, reason = "evaluated by the compiler alone: a constant item")]
pub const PRE_DELAY_CELLS: u32 = PRE_DELAY_MOST + TAP_SAMPLES[TAPS - 1] + 1;

/// The modulation's rates of lines 0 to 7, in thousandths of a hertz.
///
/// Source: design.md section 3, "Modulation" ("0.13, 0.19, 0.27, 0.37,
/// 0.53, 0.71, 0.89 and 1.13 Hz").
const FIRST_RATES_MILLIHERTZ: [u32; LINES / 2] = [130, 190, 270, 370, 530, 710, 890, 1_130];

/// The ratio of lines 8 to 15's rates to lines 0 to 7's, in hundredths.
///
/// Source: design.md section 3 ("lines 8 to 15 at 1.31 times those").
const SECOND_RATES_HUNDREDTHS: u32 = 131;

/// Each line's modulation rate, in thousandths of a hertz: 0.13 to 1.48 Hz.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: a constant item"
)]
pub const RATES_MILLIHERTZ: [u32; LINES] = {
    /// Hundredths in a whole.
    const HUNDREDTHS: u32 = 100;
    let mut rates = [0; LINES];
    let mut index = 0;
    while index < LINES / 2 {
        rates[index] = FIRST_RATES_MILLIHERTZ[index];
        rates[index + LINES / 2] = FIRST_RATES_MILLIHERTZ[index] * SECOND_RATES_HUNDREDTHS / HUNDREDTHS;
        index += 1;
    }
    rates
};

/// The step between lines' modulation phases, in hundredths of a cycle:
/// line `i` starts at `1.37 × i ÷ 16` of a cycle.
///
/// Source: design.md section 3 ("phases `1.37 × 2π i ÷ 16`").
const PHASE_STEP_HUNDREDTHS: u64 = 137;

/// Each line's modulation phase at the start, in units of 2⁻³² cycle.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "evaluated by the compiler alone: a constant item"
)]
pub const PHASES: [u32; LINES] = {
    /// Hundredths in a whole.
    const HUNDREDTHS: u64 = 100;
    let mut phases = [0; LINES];
    let mut index = 0;
    while index < LINES {
        let cycles = ((PHASE_STEP_HUNDREDTHS * index as u64) << 32) / (HUNDREDTHS * LINES as u64);
        // The whole cycles drop out.
        phases[index] = cycles as u32;
        index += 1;
    }
    phases
};

/// The words of storage: the lines, their all-passes and the input
/// diffusers, in that order: 42,322.
pub const WORDS: u32 = LINE_LENGTHS_SUM + LINES as u32 * LINE_SPARE + ALL_PASS_LENGTHS_SUM + DIFFUSER_LENGTHS_SUM;
const _: () = assert!(WORDS == 42_322);

/// The bytes of storage: 222,674, against the design's 265,080 at size 1
/// (design.md section 7), since the size is fixed at 0.80 (DEC-7771
/// version 3: "Storage shrinks to what size 0.80 needs").
pub const STORAGE_BYTES: usize = WORDS as usize * size_of::<i32>() + PRE_DELAY_CELLS as usize * size_of::<i16>();
const _: () = assert!(STORAGE_BYTES == 222_674);

/// The longest any ring holds a sample: the pre-delay line's.
pub const LONGEST_RING: u32 = PRE_DELAY_CELLS;
#[allow(clippy::indexing_slicing, reason = "evaluated by the compiler alone")]
const _: () = assert!(LINE_RINGS[LINES - 1] < LONGEST_RING && DIFFUSER_LENGTHS[2] < LONGEST_RING);

/// The sign of entry `column` of row `row` of the 16-by-16 Hadamard
/// matrix in Sylvester's order: −1 where the two numbers share an odd
/// count of bits.
const fn hadamard_sign(row: usize, column: usize) -> i32 {
    if (row & column).count_ones().is_multiple_of(2) { 1 } else { -1 }
}

/// The signs the input is added to the lines' writes with: row 1 of the
/// Hadamard matrix, numbered from 0.
///
/// Source: design.md section 2 item 6 ("the signs of row 1 of the 16-by-16
/// Hadamard matrix"); the prototype numbers rows from 0
/// (`effects-bench/reverb_proto.py`, `h[1]`).
pub const INPUT_SIGNS: [i32; LINES] = {
    let mut signs = [0; LINES];
    let mut index = 0;
    while index < LINES {
        #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects, reason = "evaluated by the compiler alone")]
        {
            signs[index] = hadamard_sign(1, index);
            index += 1;
        }
    }
    signs
};

/// The signs the lines' reads are summed into the mono output with: row 2
/// of the Hadamard matrix, numbered from 0.
///
/// Source: design.md section 2 item 11 ("the lines' reads with the signs of
/// Hadamard row 2"); the prototype's `h[2]`. Only the mono output is built:
/// a stereo pair from rows 3 and 4 would come close to claims 1, 9 and 15
/// of US 8,345,887 (Sony, to about 31 August 2030), and "is not to be
/// built before 31 August 2030 without a lawyer's reading" (DEC-7771
/// version 3, "The output").
pub const OUTPUT_SIGNS: [i32; LINES] = {
    let mut signs = [0; LINES];
    let mut index = 0;
    while index < LINES {
        #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects, reason = "evaluated by the compiler alone")]
        {
            signs[index] = hadamard_sign(2, index);
            index += 1;
        }
    }
    signs
};
