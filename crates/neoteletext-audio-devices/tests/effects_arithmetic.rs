//! The two pieces of arithmetic the effect path added to the analogue
//! blocks (rdm DEC-7769, TODO-7797 items 1 and 2;
//! `neoteletext-common/docs/audio/effects.md` at ad429e1, section 8): the
//! product that rounds toward zero, by which every decay inside an effect's
//! loop ends at exact zero, and a volume gain set where it stands, by which an
//! effect's input levels start at nothing.

// Without the analogue blocks there is nothing here to test.
#![cfg(feature = "analog")]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "a test computes its expected values in wider integers, and draws random words as signed ones"
)]

use neoteletext_audio_devices::analog::LIMIT;
use neoteletext_audio_devices::analog::fixed::{amplify, amplify_toward_zero, mul_high, mul_high_halves};
use neoteletext_audio_devices::analog::volume::{VOLUME_SLEW, VolumeGain};

/// One in Q28.
const ONE: i32 = 1 << 28;
/// The largest Q28 gain below eight: `i32::MAX`, eight less one unit.
const JUST_UNDER_EIGHT: i32 = i32::MAX;
/// The nearest to zero `amplify`'s negative tail stops: its upper word's
/// -1 shifted back by the four bits Q28 keeps below a Q32 product.
const AMPLIFY_FLOOR: i32 = -1 << 4;
/// The most samples [`VolumeGain::towards`] takes from nothing to one
/// (MIDI-82: 256 samples, 5.3 ms).
const WHOLE_SLEW_SAMPLES: usize = 256;

/// `value × gain ÷ 2²⁸` exactly, rounded toward zero (Rust's integer
/// division truncates), held to [`LIMIT`] either way: what
/// `amplify_toward_zero` is to give.
fn exact(value: i32, gain: i32) -> i32 {
    let quotient = (i128::from(value) * i128::from(gain)) / i128::from(ONE);
    quotient.clamp(-i128::from(LIMIT), i128::from(LIMIT)) as i32
}

/// A small generator of uniform 32-bit words (xorshift64), seeded, so a
/// failure repeats.
struct Words(u64);

impl Iterator for Words {
    type Item = i32;

    fn next(&mut self) -> Option<i32> {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        Some((self.0 >> 32) as u32 as i32)
    }
}

/// The edge values of a signal (TODO-7797 item 1).
const EDGE_VALUES: [i32; 12] =
    [0, 1, -1, 2, -2, LIMIT, -LIMIT, LIMIT + 1, -LIMIT - 1, i32::MAX, i32::MIN, i32::MIN + 1];
/// The edge gains (TODO-7797 item 1): nothing, one, just under eight, and
/// negative ones, with the smallest gains of either sign.
const EDGE_GAINS: [i32; 10] = [0, 1, -1, ONE, -ONE, ONE - 1, JUST_UNDER_EIGHT, -JUST_UNDER_EIGHT, i32::MIN, ONE / 3];

// Verifies DEC-7769, effect-path.md section 8 (TODO-7797 item 1):
// `amplify_toward_zero` is the exact product `value × gain ÷ 2²⁸` rounded
// toward zero and held to the analogue blocks' LIMIT either way, at the edge
// values and gains.
#[test]
fn the_product_is_exact_and_rounded_toward_zero_at_the_edges() {
    for value in EDGE_VALUES {
        for gain in EDGE_GAINS {
            assert_eq!(amplify_toward_zero(value, gain), exact(value, gain), "{value} × {gain}");
        }
    }
}

// Verifies DEC-7769, effect-path.md section 8 (TODO-7797 item 1): the same over
// a million random values and gains, of every magnitude: whole words, and
// words shifted down so that small signals and small gains are drawn as
// often as large ones.
#[test]
fn the_product_is_exact_and_rounded_toward_zero_for_random_values() {
    let mut words = Words(0x9E37_79B9_7F4A_7C15);
    for index in 0..1_000_000_u32 {
        let value = words.next().unwrap_or(0) >> (index % 31);
        let gain = words.next().unwrap_or(0) >> ((index / 31) % 31);
        assert_eq!(amplify_toward_zero(value, gain), exact(value, gain), "{value} × {gain}");
    }
}

// Verifies DEC-7769, effect-path.md section 8 (TODO-7797 item 1, "on both the
// 64-bit and the halves path"): `amplify_toward_zero` takes its upper word
// from `mul_high`, which on a processor without a 64-bit product is
// `mul_high_halves`; the rest of it is the same on both. The halves give
// the same upper word as the whole product for every value and gain the
// tests above use, so the product is exact on both paths.
#[test]
fn the_halves_path_gives_the_same_upper_word() {
    for value in EDGE_VALUES {
        for gain in EDGE_GAINS {
            assert_eq!(mul_high_halves(value, gain), mul_high(value, gain), "{value} × {gain}");
        }
    }
    let mut words = Words(0xD1B5_4A32_D192_ED03);
    for index in 0..1_000_000_u32 {
        let value = words.next().unwrap_or(0) >> (index % 31);
        let gain = words.next().unwrap_or(0) >> ((index / 31) % 31);
        assert_eq!(mul_high_halves(value, gain), mul_high(value, gain), "{value} × {gain}");
    }
}

// Verifies DEC-7769, effect-path.md section 8 item 2 (TODO-7797 item 1; Dattorro
// 1997 Part 1 section 1.3.4): a negative signal fed back under any gain
// below one decays to exactly 0, where `amplify`, rounding down, stops at a
// negative value it keeps for ever. TODO-7797 item 1 says `amplify` "stays
// at -1"; measured, it stops at -16 or below: `amplify` takes the
// product's upper word, rounded down, and shifts it back by Q28's four
// bits, so its smallest negative result is -16 (and under a gain a unit
// below one, -255 stops at -256). Gains from just below one down to three
// units.
#[test]
fn a_negative_tail_under_any_gain_below_one_ends_at_zero() {
    // A unit below one takes a step of one unit a pass, so it starts small;
    // the others start anywhere up to the limit.
    let cases = [(ONE - 1, &[-1, -255][..]), (ONE - (ONE >> 10), &[-1, -255, -(1 << 23), -LIMIT][..])]
        .into_iter()
        .chain([ONE / 2, ONE / 1_000, 3].map(|gain| (gain, &[-1, -255, -(1 << 23), -LIMIT][..])));
    for (gain, starts) in cases {
        for &start in starts {
            let mut toward_zero = start;
            let mut down = start;
            for _ in 0..1_000_000 {
                if toward_zero == 0 {
                    break;
                }
                toward_zero = amplify_toward_zero(toward_zero, gain);
                down = amplify(down, gain);
            }
            assert_eq!(toward_zero, 0, "{start} under {gain} rounded toward zero");
            // Rounded down, the same tail stops below zero for ever.
            for _ in 0..1_000 {
                down = amplify(down, gain);
            }
            assert!(down <= AMPLIFY_FLOOR && amplify(down, gain) == down, "{start} under {gain} rounded down: {down}");
        }
    }
    // And a positive one ends at zero too.
    let mut positive = LIMIT;
    for _ in 0..10_000 {
        positive = amplify_toward_zero(positive, ONE - (ONE >> 4));
    }
    assert_eq!(positive, 0);
}

// Verifies DEC-7769, effect-path.md section 3 (TODO-7797 item 2): a gain made
// with `VolumeGain::at` stands where it was set, and `now` reads it.
#[test]
fn a_gain_set_where_it_stands_reads_back() {
    for gain in [0, 1, ONE / 3, ONE, -ONE, i32::MAX, i32::MIN] {
        assert_eq!(VolumeGain::at(gain).now(), gain);
    }
    // `now` is the gain the last sample was given.
    let mut gain = VolumeGain::at(0);
    let given = gain.towards(ONE);
    assert_eq!((given, gain.now()), (VOLUME_SLEW, VOLUME_SLEW));
}

// Verifies DEC-7769, effect-path.md section 3 (TODO-7797 item 2; MIDI-82): from
// `at(0)` the gain reaches any target from nothing to one in at most 256
// samples, and stays there.
#[test]
fn from_nothing_a_gain_reaches_its_target_within_256_samples() {
    for target in [1, VOLUME_SLEW - 1, VOLUME_SLEW, ONE / 3 + 5, ONE - 1, ONE] {
        let mut gain = VolumeGain::at(0);
        let samples = (1..=WHOLE_SLEW_SAMPLES + 1).find(|_| gain.towards(target) == target);
        assert!(samples.is_some_and(|samples| samples <= WHOLE_SLEW_SAMPLES), "{target}: {samples:?}");
        assert_eq!((gain.towards(target), gain.now()), (target, target));
    }
    // All the way, one, is exactly 256 samples.
    let mut gain = VolumeGain::at(0);
    assert_eq!((1..=1_000).find(|_| gain.towards(ONE) == ONE), Some(WHOLE_SLEW_SAMPLES));
}
