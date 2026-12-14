//! The exponential converter synthD and synth303 share in form, each in
//! its own `law::raise`: every interval within a sixty-fourth of an
//! octave either side of each whole octave a voice reaches gives its power
//! of two within the hundredth of a cent the converter states. Just below
//! a whole octave the ratio reached two and its double wrapped to nothing
//! in a word, so a filter or oscillator whose control stood there stopped:
//! synthD's square sounded no B (TODO-8182).

// Without either instrument there is nothing here to test.
#![cfg(any(feature = "synthd", feature = "synth303"))]
#![allow(clippy::cast_precision_loss, clippy::arithmetic_side_effects, reason = "a test")]

use neoteletext_audio_devices::analog::octave::OCTAVE;

/// How far either side of a whole octave is checked: the converters'
/// table steps by sixty-fourths, and the fault lay in its last step.
const NEAR: i32 = OCTAVE / 64;
/// The step raised.
const STEP: u32 = 1 << 24;
/// The whole octaves checked: raised by them and a sixty-fourth either
/// side, [`STEP`] gives steps from just below 2¹⁷ to just above 2³¹, all
/// of the 16 bits and more for which the converters state the hundredth
/// of a cent, and within a word.
const OCTAVES: core::ops::RangeInclusive<i32> = -7..=7;
/// What each converter states for a step of 16 bits or more: within a
/// hundredth of a cent of the exponential, beyond the step's last unit,
/// which a whole step cannot help (at 2¹⁷ that unit alone is 0.013 cent).
const CENTS_ALLOWED: f64 = 0.01;

/// The worst error in cents of `raise` near every whole octave of
/// [`OCTAVES`], beyond the last unit of the step it gives, with the
/// interval where it lies.
fn worst(raise: fn(u32, i32) -> u32) -> (f64, i32) {
    let mut worst = (0.0f64, 0);
    for whole in OCTAVES {
        for interval in (whole * OCTAVE - NEAR)..=(whole * OCTAVE + NEAR) {
            let exact = f64::from(STEP) * (f64::from(interval) / f64::from(OCTAVE)).exp2();
            let found = f64::from(raise(STEP, interval));
            let error = (1200.0 * (found / exact).log2()).abs();
            let last_unit = 1200.0 * ((exact + 1.0) / exact).log2();
            let beyond = error - last_unit;
            if beyond > worst.0 {
                worst = (beyond, interval);
            }
        }
    }
    worst
}

#[cfg(feature = "synthd")]
#[test]
fn synthd_raises_by_every_interval_near_a_whole_octave_within_a_hundredth_of_a_cent() {
    let (error, interval) = worst(neoteletext_audio_devices::synthd::law::raise);
    println!(
        "synthD: worst {error:.5} cents beyond the last unit, at {:.8} octaves",
        f64::from(interval) / f64::from(OCTAVE)
    );
    assert!(error <= CENTS_ALLOWED, "{error} cents at {interval}");
}

#[cfg(feature = "synth303")]
#[test]
fn synth303_raises_by_every_interval_near_a_whole_octave_within_a_hundredth_of_a_cent() {
    let (error, interval) = worst(neoteletext_audio_devices::synth303::law::raise);
    println!(
        "synth303: worst {error:.5} cents beyond the last unit, at {:.8} octaves",
        f64::from(interval) / f64::from(OCTAVE)
    );
    assert!(error <= CENTS_ALLOWED, "{error} cents at {interval}");
}
