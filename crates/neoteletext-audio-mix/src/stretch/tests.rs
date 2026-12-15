#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    reason = "a test, measuring in f64 the output it built to a known size"
)]

// Tests of REQ-8311, the time stretcher (DEC-8301 item 1.5, TODO-8290).
use super::*;
use core::f64::consts::PI;
use std::println;
use std::vec::Vec;

/// The engine's streams' rate (Opus at 48 kHz).
const RATE: u32 = 48_000;
/// A decoder's piece: one 20-millisecond Opus frame at 48 kHz.
const OPUS_FRAME: usize = 960;
/// Ten seconds at [`RATE`].
const TEN_SECONDS: usize = 480_000;
/// The peak of the test tones: half of full scale, so that a crossfade
/// of two tones out of phase could not be confused with clipping.
const PEAK: f64 = 16_384.0;

/// A sum of sines of `hertz`, each of `PEAK` divided by their count.
fn tones(hertz: &[f64], samples: usize) -> Vec<i16> {
    let share = PEAK / hertz.len() as f64;
    (0..samples)
        .map(|index| {
            let time = index as f64 / f64::from(RATE);
            hertz.iter().map(|&hertz| share * (2.0 * PI * hertz * time).sin()).sum::<f64>().round() as i16
        })
        .collect()
}

/// Everything `stretch` makes of `input`, fed `chunk` samples at a time
/// and taken `chunk` at a time, then played out to its end.
fn stretch_all(stretch: &mut Stretch, input: &[i16], chunk: usize) -> Vec<i16> {
    let mut output = Vec::new();
    let mut piece = std::vec![0; chunk];
    let mut at = 0;
    while at < input.len() {
        let end = (at + chunk).min(input.len());
        let (taken, made) = stretch.process(&input[at..end], &mut piece);
        output.extend_from_slice(&piece[..made]);
        at += taken;
        assert!(taken > 0 || made > 0, "a call with input and room makes progress");
    }
    stretch.finish();
    loop {
        let (_, made) = stretch.process(&[], &mut piece);
        if made == 0 {
            break;
        }
        output.extend_from_slice(&piece[..made]);
    }
    output
}

/// Stretches `input` at `rate` hundredths, an Opus frame at a time.
fn stretched(input: &[i16], rate: u16) -> Vec<i16> {
    let mut stretch = Stretch::new(RATE);
    stretch.set_rate(rate);
    stretch_all(&mut stretch, input, OPUS_FRAME)
}

/// The steady middle of `samples`: a second in from either end.
fn middle(samples: &[i16]) -> &[i16] {
    let edge = RATE as usize;
    &samples[edge..samples.len() - edge]
}

/// The frequency of a sine by its upward zero crossings, in hertz.
fn crossing_frequency(samples: &[i16]) -> f64 {
    let crossings = samples.windows(2).filter(|pair| pair[0] < 0 && pair[1] >= 0).count();
    crossings as f64 * f64::from(RATE) / samples.len() as f64
}

/// The fundamental of a periodic signal by its autocorrelation: the lag,
/// from `shortest` to `longest` samples, at which it best matches itself.
fn autocorrelation_frequency(samples: &[i16], shortest: usize, longest: usize) -> f64 {
    let window = samples.len() - longest;
    let correlation = |lag: usize| -> f64 {
        (0..window).map(|index| f64::from(samples[index]) * f64::from(samples[index + lag])).sum()
    };
    let best = (shortest..=longest).max_by(|&a, &b| correlation(a).total_cmp(&correlation(b))).unwrap_or(shortest);
    f64::from(RATE) / best as f64
}

/// The root mean square of `samples`.
fn rms(samples: &[i16]) -> f64 {
    (samples.iter().map(|&sample| f64::from(sample).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The largest step between two neighbouring samples.
fn largest_step(samples: &[i16]) -> i32 {
    samples.windows(2).map(|pair| (i32::from(pair[1]) - i32::from(pair[0])).abs()).max().unwrap_or(0)
}

// Verifies REQ-8311, DEC-8301 item 1.5: at exactly 1.00 the samples pass bit for bit,
// with no delay, whatever the pieces' sizes.
#[test]
fn the_unit_rate_passes_the_input_as_it_is_at_once() {
    let input = tones(&[440.0, 1_234.0], RATE as usize);
    for chunk in [1, 7, OPUS_FRAME, 4_096] {
        let mut stretch = Stretch::new(RATE);
        let mut output = std::vec![0; chunk];
        for piece in input.chunks(chunk) {
            let (taken, made) = stretch.process(piece, &mut output);
            assert_eq!((taken, made), (piece.len(), piece.len()), "each piece passes whole, at once");
            assert_eq!(&output[..made], piece, "bit for bit");
            assert_eq!(stretch.position(), stretch.taken(), "its stream time is what it took");
        }
    }
}

// Verifies REQ-8311, DEC-8301 item 1.5: the output is the input's length divided by
// the rate, within a frame.
#[test]
fn the_output_is_the_input_divided_by_the_rate() {
    let input = tones(&[220.0, 660.0], TEN_SECONDS);
    let frame = Stretch::new(RATE).hop * 2;
    for rate in [50, 75, 125, 150, 200] {
        let output = stretched(&input, rate);
        let expected = TEN_SECONDS * usize::from(STRETCH_RATE_UNIT) / usize::from(rate);
        assert!(output.len().abs_diff(expected) <= frame, "rate {rate}: {} samples, {expected} expected", output.len());
    }
}

// Verifies REQ-8311, DEC-8301 items 1.2 and 1.5: the pitch is kept.
#[test]
fn the_pitch_is_kept_within_one_per_cent() {
    let sine = tones(&[440.0], TEN_SECONDS);
    let mixture = tones(&[220.0, 660.0], TEN_SECONDS);
    // The lags of 300 and 150 hertz bound the mixture's search.
    let (shortest, longest) = (RATE as usize / 300, RATE as usize / 150);
    for rate in [50, 150, 200] {
        let found = crossing_frequency(middle(&stretched(&sine, rate)));
        assert!((found / 440.0 - 1.0).abs() < 0.01, "rate {rate}: the sine at {found:.2} Hz");
        let found = autocorrelation_frequency(middle(&stretched(&mixture, rate)), shortest, longest);
        assert!((found / 220.0 - 1.0).abs() < 0.01, "rate {rate}: the mixture's fundamental at {found:.2} Hz");
    }
}

// Verifies REQ-8311, DEC-8301 item 1.5: a steady sine keeps its level within ±1 dB.
#[test]
fn a_steady_sine_keeps_its_level_within_a_decibel() {
    let input = tones(&[440.0], TEN_SECONDS);
    let level = rms(middle(&input));
    for rate in [50, 75, 125, 150, 200] {
        let decibels = 20.0 * (rms(middle(&stretched(&input, rate))) / level).log10();
        assert!(decibels.abs() <= 1.0, "rate {rate}: {decibels:+.2} dB");
    }
}

// Verifies REQ-8311, DEC-8301 item 1.5: the frames join without a click. On a sine
// the largest step between neighbouring samples stays within an eighth of
// the input's own: a join that broke the waveform would step by up to
// twice the peak.
#[test]
fn frames_join_a_sine_without_a_break() {
    for hertz in [110.0, 440.0, 1_000.0] {
        let input = tones(&[hertz], TEN_SECONDS);
        let bound = largest_step(&input) + largest_step(&input) / 8;
        for rate in [50, 75, 125, 150, 200] {
            let step = largest_step(&stretched(&input, rate));
            assert!(step <= bound, "{hertz} Hz at rate {rate}: a step of {step}, against {bound}");
        }
    }
}

// Verifies REQ-8311, DEC-8301 item 1.5: a rate changed while playing takes effect
// at the next hop without a click, and back at 1.00 the input passes.
#[test]
fn a_rate_change_does_not_click() {
    let input = tones(&[440.0], TEN_SECONDS);
    let bound = largest_step(&input) + largest_step(&input) / 8;
    let mut stretch = Stretch::new(RATE);
    let mut output = Vec::new();
    let mut piece = std::vec![0; OPUS_FRAME];
    let mut at = 0;
    for (index, rate) in [100, 150, 50, 200, 100, 75, 100].into_iter().cycle().take(40).enumerate() {
        stretch.set_rate(rate);
        // A rate for a quarter of a second of input or so.
        let until = ((index + 1) * TEN_SECONDS / 40).min(input.len());
        while at < until {
            let (taken, made) = stretch.process(&input[at..until], &mut piece);
            output.extend_from_slice(&piece[..made]);
            at += taken;
        }
    }
    let step = largest_step(&output);
    assert!(step <= bound, "a step of {step}, against {bound}");
}

// Verifies REQ-8311, DEC-8301 item 1.5: pieces of any size give the same output.
#[test]
fn the_output_is_the_same_whatever_the_pieces() {
    let input = tones(&[220.0, 660.0, 1_500.0], 2 * RATE as usize);
    for rate in [50, 150, 200] {
        let whole: Vec<Vec<i16>> = [1, OPUS_FRAME, 4_096]
            .into_iter()
            .map(|chunk| {
                let mut stretch = Stretch::new(RATE);
                stretch.set_rate(rate);
                stretch_all(&mut stretch, &input, chunk)
            })
            .collect();
        assert!(whole[0] == whole[1] && whole[1] == whole[2], "rate {rate}: the same output");
    }
}

// Verifies REQ-8311, DEC-8301 item 1.1: the rate is held to 0.5 to 2.0.
#[test]
fn the_rate_is_held_to_its_bounds() {
    let mut stretch = Stretch::new(RATE);
    stretch.set_rate(10);
    assert_eq!(stretch.rate(), STRETCH_RATE_LEAST);
    stretch.set_rate(500);
    assert_eq!(stretch.rate(), STRETCH_RATE_MOST);
    stretch.set_rate(137);
    assert_eq!(stretch.rate(), 137);
    assert_eq!((STRETCH_RATE_LEAST, STRETCH_RATE_UNIT, STRETCH_RATE_MOST), (50, 100, 200));
}

// Verifies REQ-8311, DEC-8301 item 1.6: the stream time follows the rate, and a
// reset forgets the stream and keeps the rate.
#[test]
fn the_stream_time_follows_the_rate_and_a_reset_clears_it() {
    let input = tones(&[440.0], 4 * RATE as usize);
    let mut stretch = Stretch::new(RATE);
    stretch.set_rate(150);
    let mut output = std::vec![0; RATE as usize];
    let (taken, made) = stretch.process(&input, &mut output);
    assert_eq!(made, output.len(), "a second of output from four of input");
    let expected = made as u64 * 150 / 100;
    let slack = (stretch.hop + stretch.search) as u64;
    assert!(stretch.position().abs_diff(expected) <= slack, "{} against {expected}", stretch.position());
    assert!(stretch.taken() == taken as u64 && stretch.position() < stretch.taken(), "it holds some ahead");

    let first = stretch_all(&mut Stretch::new(RATE), &input[..RATE as usize], OPUS_FRAME);
    stretch.reset();
    assert_eq!((stretch.taken(), stretch.position(), stretch.rate()), (0, 0, 150));
    stretch.set_rate(100);
    assert_eq!(stretch_all(&mut stretch, &input[..RATE as usize], OPUS_FRAME), first, "as if made anew");
}

/// The measurement behind `FRAME_MS` and `SEARCH_MS`: for each frame and
/// search, the worst over the test tones and the rates 0.5, 1.5 and 2.0 of
/// the level's departure in decibels, the fundamental's in per cent (by
/// autocorrelation, whose whole-sample lag alone is 0.15 % at 110 hertz),
/// the largest step between samples against the input's largest, and the
/// time a stretched sample took. On foundintelquiet4060, 15 December 2026:
///
/// | frame, search (ms) | level dB | pitch % | step ratio | ns |
/// |---|---|---|---|---|
/// | 15, 5 | 0.46 | 16.64 (55 Hz) | 1.500 | 44 |
/// | 15, 10 | 0.00 | 0.15 | 1.288 | 85 |
/// | 20, 5 | 0.20 | 11.31 (55 Hz) | 1.339 | 42 |
/// | 20, 10 | 0.00 | 0.15 | 1.008 | 81 |
/// | 20, 15 | 0.00 | 0.15 | 1.008 | 120 |
/// | 25, 5 | 0.21 | 3.16 (55 Hz) | 1.220 | 41 |
/// | **25, 10** | 0.00 | 0.15 | 1.008 | 79 |
/// | 25, 15 | 0.00 | 0.15 | 1.008 | 153 |
/// | 30, 5 | 0.64 | 16.64 (55 Hz) | 1.178 | 69 |
/// | 30, 10 | 0.00 | 0.15 | 1.102 | 82 |
/// | 40, 5 | 0.21 | 9.09 (55 Hz) | 1.102 | 41 |
/// | 40, 10 | 0.00 | 0.15 | 1.008 | 79 |
#[test]
#[ignore = "a measurement, run by hand: cargo test -p neoteletext-audio-mix --release -- --ignored --nocapture frame_and_search_measured"]
fn frame_and_search_measured() {
    let signals: [&[f64]; 6] = [&[55.0], &[110.0], &[220.0], &[440.0], &[1_000.0], &[110.0, 330.0, 550.0]];
    let inputs: Vec<Vec<i16>> = signals.iter().map(|hertz| tones(hertz, TEN_SECONDS)).collect();
    println!(
        "frame ms, search ms: worst level dB, worst pitch % (and the signal's fundamental), worst step ratio, ns per output sample"
    );
    for frame_ms in [15, 20, 25, 30, 40] {
        for search_ms in [5, 10, 15] {
            let (mut level, mut pitch, mut step, mut nanoseconds, mut outputs) =
                (0.0_f64, (0.0_f64, 0.0), 0.0_f64, 0, 0);
            for (hertz, input) in signals.iter().zip(&inputs) {
                // The fundamental's lag, and a fifth either side of it.
                let period = f64::from(RATE) / hertz[0];
                let (shortest, longest) = ((period * 0.8) as usize, (period * 1.2) as usize);
                for rate in [50, 150, 200] {
                    let mut stretch =
                        Stretch::with_sizes(RATE as usize * frame_ms / 1_000 / 2, RATE as usize * search_ms / 1_000);
                    stretch.set_rate(rate);
                    let start = std::time::Instant::now();
                    let output = stretch_all(&mut stretch, input, OPUS_FRAME);
                    nanoseconds += start.elapsed().as_nanos();
                    outputs += output.len();
                    let decibels = 20.0 * (rms(middle(&output)) / rms(middle(input))).log10();
                    level = level.max(decibels.abs());
                    let found = autocorrelation_frequency(&middle(&output)[..RATE as usize], shortest, longest);
                    let error = (found / hertz[0] - 1.0).abs() * 100.0;
                    if error > pitch.0 {
                        pitch = (error, hertz[0]);
                    }
                    step = step.max(f64::from(largest_step(&output)) / f64::from(largest_step(input)));
                }
            }
            println!(
                "{frame_ms}, {search_ms}: {level:.2}, {:.2} ({} Hz), {step:.3}, {:.1}",
                pitch.0,
                pitch.1,
                nanoseconds as f64 / outputs as f64
            );
        }
    }
}
