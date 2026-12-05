//! The channel vocoder's silence, idle state and change of band count
//! against its design (DEC-7772; `~/devel/synthesizer-reference/vocoder/design.md`
//! sections 8 and 10, section 11 item 8; effects.md section 8 item 2): a
//! silent modulator gives exact zero within twenty release times; then,
//! with no carrier note, the kernel is idle; a change of the band count
//! while it sounds crossfades through silence over 5 ms.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

#![cfg(feature = "bandvocoder")]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "measures over indices the test makes"
)]

mod bandvocoder_support;

use bandvocoder_support::{RATE, centre, note, render, render_with, samples, sine, vocoder_of};
use neoteletext_audio_instruments::effects::Kernel;
use neoteletext_audio_instruments::effects::bandvocoder::{BANDS, CARRIER, GATE, MODULATOR, RELEASE};
use neoteletext_audio_instruments::effects::common::FADE_SAMPLES;

/// Twenty release times of the slowest band at the default release:
/// the release floored at 8 cycles of the 100 Hz band, 80 ms (section 5),
/// twenty times (section 11 item 8).
const TWENTY_RELEASES: f64 = 20.0 * 8.0 / 100.0;

/// A modulator chord of a tone at three bands' centres, half of full
/// scale in all.
fn modulator(n: usize) -> i32 {
    [2, 9, 16].iter().map(|&band| sine(centre(20, band), 0.16, n)).sum()
}

// Verifies DEC-7772, design section 11 item 8 and section 10 ("a silent
// modulator gives levels of exactly zero, so zero output whatever the
// carrier does, within about 20 release times"), with the gate on and
// off: with an own carrier note held, the output after the modulator stops
// is exactly zero from within twenty release times, and stays so; the
// kernel's stated tail covers it.
//
// The modulator is stopped at the end of a block of 128 and one sample into
// one, since the kernel's idle test runs at the end of a block.
#[test]
fn a_silent_modulator_gives_exact_zero_within_twenty_release_times() {
    for (gate, into_block) in [(24_u8, 0), (0, 0), (24, 1), (0, 1)] {
        let mut vocoder = vocoder_of(20, &[(MODULATOR, 0), (CARRIER, 127), (GATE, gate)]);
        note(&mut vocoder, true, 60);
        let sounding = samples(0.5);
        render(&mut vocoder, sounding, |channel, n| if channel == 0 { modulator(n) } else { 0 });
        // Then a block of which only the first `into_block` samples sound.
        let _ =
            render(
                &mut vocoder,
                128,
                |channel, n| if channel == 0 && n < into_block { modulator(sounding + n).max(1) } else { 0 },
            );
        let gap = 128 - into_block;
        let tail = vocoder.tail().expect("not frozen");
        let after = render(&mut vocoder, samples(TWENTY_RELEASES + 0.5), |_, _| 0);
        // Counted from the first silent sample of the modulator.
        let last = after.iter().rposition(|&sample| sample != 0).map_or(0, |index| index + 1 + gap);
        println!(
            "gate {gate}, {into_block} into a block: the last sound {:.3} s after the modulator stops; tail {:.3} s",
            last as f64 / RATE,
            f64::from(tail) / RATE
        );
        assert!((last as f64) <= TWENTY_RELEASES * RATE, "gate {gate}: sound {:.3} s on", last as f64 / RATE);
        assert!(last <= tail as usize, "gate {gate}: sound past the stated tail");
        assert!(vocoder.levels().iter().all(|&level| level == 0), "gate {gate}: a level stands");
        assert!(!vocoder.is_idle(), "gate {gate}: idle with a note held");
    }
}

// Verifies DEC-7772, design section 10 ("Idle: when both inputs have been
// exactly zero for 20 release times ... and the own carrier has no voice
// sounding, the kernel does nothing") and section 11 item 8 ("then idle"):
// once the modulator is silent and the note let go, the kernel is idle
// within twenty release times, and from then its output is silence; a note
// or a modulator sound makes it busy again.
#[test]
fn silent_inputs_and_no_note_leave_the_kernel_idle() {
    let mut vocoder = vocoder_of(20, &[(MODULATOR, 0), (CARRIER, 127)]);
    assert!(vocoder.is_idle(), "not idle when new");
    note(&mut vocoder, true, 60);
    render(&mut vocoder, samples(0.5), |channel, n| if channel == 0 { modulator(n) } else { 0 });
    note(&mut vocoder, false, 60);
    let mut idle_at = None;
    let out = render_with(
        &mut vocoder,
        samples(TWENTY_RELEASES + 0.5),
        128,
        |_, _| 0,
        |vocoder, done| {
            if idle_at.is_none() && vocoder.is_idle() {
                idle_at = Some(done);
            }
        },
    );
    let idle_at = idle_at.expect("never idle");
    println!("idle {:.3} s after the modulator stops", idle_at as f64 / RATE);
    assert!((idle_at as f64) <= TWENTY_RELEASES * RATE + 128.0);
    assert!(out[idle_at..].iter().all(|&sample| sample == 0));
    note(&mut vocoder, true, 64);
    assert!(!vocoder.is_idle(), "a note leaves it idle");
}

// Verifies DEC-7772, design section 8 controller 104 ("A change empties the
// filters behind a 5 ms fade"; "a change of the band count crossfades
// through silence over 5 ms") and MIDI-83 (no click): while the vocoder
// sounds, a new count fades the output to exactly zero over the path's
// fade (`FADE_SAMPLES`, 240), takes the new count there, and fades back in
// over as many samples; no sample-to-sample step through the fades is
// larger than the steady sound's largest before them.
#[test]
fn a_change_of_band_count_crossfades_through_silence() {
    let mut vocoder = vocoder_of(20, &[(MODULATOR, 0), (CARRIER, 127)]);
    note(&mut vocoder, true, 57);
    note(&mut vocoder, true, 64);
    let before = render(&mut vocoder, samples(0.5), |channel, n| if channel == 0 { modulator(n) } else { 0 });
    let steady_step =
        before[samples(0.3)..].windows(2).map(|pair| (pair[1] - pair[0]).unsigned_abs()).max().unwrap_or(0);
    assert_eq!(vocoder.control(BANDS, 127), neoteletext_audio_instruments::midi::Outcome::Applied);
    assert_eq!(vocoder.band_count(), 20, "the count changed before its fade");
    let start = samples(0.5);
    let mut counts = Vec::new();
    let through = render_with(
        &mut vocoder,
        4 * FADE_SAMPLES as usize,
        1,
        |channel, n| if channel == 0 { modulator(start + n) } else { 0 },
        |vocoder, _| counts.push(vocoder.band_count()),
    );
    let switched = counts.iter().position(|&count| count == 32).expect("the count never changed");
    // The layout is taken at the foot of the fade: the sample at which the
    // fade's gain reaches zero, which is silent.
    assert_eq!(switched + 1, FADE_SAMPLES as usize, "switched {switched} samples in");
    assert_eq!(through[switched], 0, "not silent at the foot");
    // The fade out and the fade in, from the sample before the change: the
    // new count's levels then build from nothing, by their attacks, which
    // is the new sound's own onset and not the crossfade.
    let fades = &through[..2 * FADE_SAMPLES as usize];
    let largest_step = before[before.len() - 1..]
        .iter()
        .chain(fades)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).unsigned_abs())
        .max()
        .unwrap_or(0);
    println!("steady step {steady_step}, through the fades {largest_step}");
    assert!(largest_step <= steady_step, "a step of {largest_step} through the fades, {steady_step} steady");
    // Back at full gain a fade's length after the foot: the fade in has
    // ended, so a further change of release does not restart it.
    assert!(through[switched + FADE_SAMPLES as usize..].iter().any(|&sample| sample != 0));
    let _ = vocoder.control(RELEASE, 36);
}
