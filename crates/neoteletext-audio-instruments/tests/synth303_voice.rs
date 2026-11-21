//! synth303's voice against the circuit simulations of its envelope,
//! accent and filter control (`synthesizer-reference/tb-303/validation/`,
//! settled run of 21 November 2026: `env_decay.csv`,
//! `env_accent_sweep.csv`, `vcf_envmod_dc.csv`) and the service notes'
//! calibration of the filter; and its amplifier against Whittle's
//! measurements (specification, sections 2, 6, 7 and 9): read through
//! the voice's probe and its output (DEC-7018, TODO-7019).

// Without the feature there is nothing here to test.
#![cfg(feature = "synth303")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::trivially_copy_pass_by_ref,
    clippy::unreadable_literal,
    reason = "a test, whose tables are the simulations' figures as their files print them, and whose patches are passed as the instrument's set_patch takes them"
)]

#[path = "synth303_support.rs"]
mod support;

use std::fmt::Write as _;

use neoteletext_audio_instruments::synth303::law::{self, TRAVEL};
use neoteletext_audio_instruments::synth303::{Patch, Probe, Synth303};
use support::{
    ACCENTED, NOTE_OFF, NOTE_ON, PLAIN, RATE, falls_to, frequency, instrument, octaves, peak, probed, probes, q28, q30,
    render, rms, samples,
};

/// The patch the service notes calibrate the filter with (page 7):
/// CUTOFF centre, RESONANCE full, ENV MOD, DECAY and ACCENT at nothing,
/// the sawtooth.
fn calibration() -> Patch {
    Patch { cutoff: 64, resonance: 127, env_mod: 0, decay: 0, accent: 0, ..Patch::DEFAULT }
}

/// The period of the ringing that each reset of the sawtooth starts, in
/// seconds: in each cycle, from just after the sharpest rise, the first three peaks
/// that stand a quarter of the burst's height above its median, as the
/// simulation found them (`run_vcf.py`, `ringing_period`).
fn ringing(signal: &[f64], hertz: f64) -> Vec<f64> {
    let period = (RATE / hertz) as usize;
    let window = (0.009 * RATE) as usize;
    let mut found = Vec::new();
    let mut start = 0;
    while start + period + window < signal.len() {
        let cycle = &signal[start..start + period];
        let rise = (1..cycle.len()).max_by(|&a, &b| (cycle[a] - cycle[a - 1]).total_cmp(&(cycle[b] - cycle[b - 1])));
        // From 0.1 ms after the reset, as the simulation looked.
        let burst = &signal[start + rise.unwrap_or(0) + (0.000_1 * RATE) as usize..][..window];
        let mut sorted = burst.to_vec();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let bar = median + 0.25 * (sorted[sorted.len() - 1] - median);
        // A peak is the highest within 0.2 ms either way, so that the
        // output's last bit makes no second peak beside one.
        let reach = (0.000_2 * RATE) as usize;
        let peaks: Vec<f64> = (reach..burst.len() - reach)
            .filter(|&index| {
                let around = &burst[index - reach..=index + reach];
                burst[index] > bar
                    && burst[index - 1] < burst[index]
                    && around.iter().all(|&value| value <= burst[index])
                    && around[..reach].iter().all(|&value| value < burst[index])
            })
            .map(|index| {
                let (before, at, after) = (burst[index - 1], burst[index], burst[index + 1]);
                index as f64 + 0.5 * (before - after) / (before - 2.0 * at + after)
            })
            .take(3)
            .collect();
        if peaks.len() == 3 {
            found.push((peaks[2] - peaks[0]) / 2.0 / RATE);
        }
        start += period;
    }
    found
}

#[test]
fn the_filter_rings_at_2_ms_when_set_as_the_service_notes_say() {
    // Service notes page 7: TM3 is set for ringing of 2 ms +/- 0.5 ms at
    // TP6 on the C key's sawtooth ("15 ms KEY C"); the settled simulation
    // gives 1.999 ms at TM3 117.1 kohm (`vcf_calibration.txt`). Measured
    // once the main envelope, which ENV MOD at nothing still lets move the
    // cutoff, has died away.
    let mut synth303 = instrument(&calibration());
    synth303.event(NOTE_ON, 36, PLAIN);
    let signal = render(&mut synth303, 1.6);
    let tail = &signal[samples(1.0)..];
    let hertz = frequency(tail, 65.41, 10);
    let periods = ringing(tail, hertz);
    let mean = periods.iter().sum::<f64>() / periods.len().max(1) as f64;
    let spread = periods.iter().map(|period| (period - mean).abs()).fold(0.0, f64::max);
    println!("{} bursts: ringing period {:.4} ms, each within {:.4} ms", periods.len(), mean * 1e3, spread * 1e3);
    assert!(periods.len() > 20);
    // The settled simulation's 1.999 ms, within 5 %; the service notes
    // allow a quarter either way.
    assert!((mean - 0.002).abs() < 0.000_1, "{} ms", mean * 1e3);
    assert!(spread < 0.000_1, "bursts differ by {} ms", spread * 1e3);
}

#[test]
fn the_cutoff_knob_gives_the_settled_simulations_ladder_currents() {
    // `vcf_ac_summary.csv` (settled): 3.616, 4.749, 7.436, 13.857 and
    // 31.513 uA at CUTOFF 0, a quarter, a half, three quarters and full.
    // The knob's values 32 and 95 stand a quarter of a percent of the
    // track from those rotations, and its audio taper moves the current a
    // little with it.
    for (value, microamperes, near) in
        [(0u8, 3.616, 0.02), (32, 4.749, 0.02), (64, 7.436, 0.02), (95, 13.857, 0.02), (127, 31.513, 0.01)]
    {
        let found = law::cutoff_current(law::rotation(value)) as f64 / 1e6;
        println!("CUTOFF {value}: {found:.3} uA for {microamperes}");
        assert!((found / microamperes - 1.0).abs() < near, "CUTOFF {value}: {found} uA");
    }
}

/// The main envelope of a note of `velocity` with `patch`, held: the
/// probe's level each sample for `seconds`.
fn envelope(patch: &Patch, velocity: u8, seconds: f64) -> Vec<f64> {
    let mut synth303 = instrument(patch);
    synth303.event(NOTE_ON, 45, velocity);
    probes(&mut synth303, seconds).iter().map(|probe| q30(probe.envelope)).collect()
}

/// The time from the envelope's peak to `share` of it, in seconds, and
/// the peak's time after the gate.
fn decay_time(levels: &[f64], share: f64) -> (f64, f64) {
    let (at, top) = levels.iter().enumerate().fold(
        (0, 0.0),
        |best, (index, &level)| {
            if level > best.1 { (index, level) } else { best }
        },
    );
    let fall = falls_to(levels, at, share * top).unwrap_or(f64::NAN);
    ((fall - at as f64) / RATE, (at + 1) as f64 / RATE)
}

/// The simulation's main envelope: DECAY's value nearest each rotation it
/// was run at, and the times from the peak to a half, a tenth and a
/// hundredth (NaN where the run ended first), in seconds.
///
/// Source: `tb-303/validation/env_decay.csv`, `time_to_50pct_ms`,
/// `time_to_10pct_ms`, `time_to_1pct_ms`; rotations 0, 0.25, 0.5, 0.75
/// and 1 are the knob's 0, 32 (0.252), 64 (0.504), 95 (0.748) and 127.
const DECAYS: [(u8, f64, f64, f64); 5] = [
    (0, 0.049_825_7, 0.173_852, 0.449_502),
    (32, 0.081_651_4, 0.281_251, 0.667_501),
    (64, 0.156_79, 0.531_64, 1.153_89),
    (95, 0.333_515, 1.110_87, 2.225_87),
    (127, 0.747_72, 2.442_22, f64::NAN),
];

#[test]
fn decay_sets_the_main_envelopes_fall_from_174_ms_to_2_4_s() {
    // The ends are the knob's own; between them its values stand a
    // little from the simulated rotations, on an audio taper whose slope
    // is steep (DECAY_TIMES' Source line: "within 3 %").
    for (decay, half, tenth, hundredth) in DECAYS {
        let seconds = if decay == 127 { 3.0 } else { (hundredth * 1.2).max(0.6) };
        let levels = envelope(&Patch { decay, ..Patch::DEFAULT }, PLAIN, seconds);
        let (found_tenth, peak_time) = decay_time(&levels, 0.1);
        let found_half = decay_time(&levels, 0.5).0;
        let near = if decay == 0 || decay == 127 { 0.02 } else { 0.05 };
        println!(
            "DECAY {decay}: peak {:.2} ms after the gate; half {:.1} ms for {:.1}; tenth {:.1} ms for {:.1}",
            peak_time * 1e3,
            found_half * 1e3,
            half * 1e3,
            found_tenth * 1e3,
            tenth * 1e3
        );
        assert!((found_tenth / tenth - 1.0).abs() < near, "DECAY {decay}: {found_tenth} s to a tenth");
        assert!((found_half / half - 1.0).abs() < near + 0.02, "DECAY {decay}: {found_half} s to a half");
        // `env_decay.csv`, `peak_after_gate_ms`: 1.30 to 1.34 ms.
        assert!((peak_time - 0.0013).abs() < 0.000_15, "DECAY {decay}: peak at {peak_time} s");
        if hundredth.is_finite() {
            let found = decay_time(&levels, 0.01).0;
            assert!((found / hundredth - 1.0).abs() < near + 0.03, "DECAY {decay}: {found} s to a hundredth");
        }
    }
}

#[test]
fn an_accented_notes_decay_is_174_ms_whatever_decay_says() {
    // `env_decay.csv`, accented: 173.7 and 173.9 ms at DECAY 0 and full;
    // the specification, section 6: "the decay is shorted to its
    // minimum". Accent from velocity 100 (`law::ACCENT_VELOCITY`).
    for decay in [0u8, 64, 127] {
        for velocity in [100u8, ACCENTED] {
            let levels = envelope(&Patch { decay, ..Patch::DEFAULT }, velocity, 0.6);
            let tenth = decay_time(&levels, 0.1).0;
            assert!((tenth / 0.173_8 - 1.0).abs() < 0.02, "DECAY {decay}, velocity {velocity}: {tenth} s");
        }
    }
    // Velocity 99 is no accent: DECAY full holds the envelope up.
    let levels = envelope(&Patch { decay: 127, ..Patch::DEFAULT }, 99, 0.6);
    assert!(levels[samples(0.5)] > 0.5, "velocity 99 decays as an accent");
    assert_eq!(law::ACCENT_VELOCITY, 100);
}

#[test]
fn env_mod_lowers_the_cutoff_at_rest_and_scales_the_envelope_as_simulated() {
    // `vcf_envmod_dc.csv`: semitones of ladder current against ENV MOD
    // at nothing with the envelope at rest, for ENV MOD 0 to full and the
    // envelope at 0 to 10 V. The law's depth is for the envelope's peak,
    // 10.18 V (`env_decay.csv`, `meg_peak_v`).
    const TABLE: [(f64, f64, f64); 25] = [
        (0.0, 0.0, 0.0),
        (0.0, 2.5, 2.58192),
        (0.0, 5.0, 5.17063),
        (0.0, 7.5, 7.7624),
        (0.0, 10.0, 10.3552),
        (0.25, 0.0, -0.724312),
        (0.25, 2.5, 2.41641),
        (0.25, 5.0, 5.56379),
        (0.25, 7.5, 8.71365),
        (0.25, 10.0, 11.8636),
        (0.5, 0.0, -2.43261),
        (0.5, 2.5, 2.02609),
        (0.5, 5.0, 6.49075),
        (0.5, 7.5, 10.9555),
        (0.5, 10.0, 15.4166),
        (0.75, 0.0, -6.49673),
        (0.75, 2.5, 1.09774),
        (0.75, 5.0, 8.69416),
        (0.75, 7.5, 16.2789),
        (0.75, 10.0, 23.8384),
        (1.0, 0.0, -17.6276),
        (1.0, 2.5, -1.44473),
        (1.0, 5.0, 14.7175),
        (1.0, 7.5, 30.7586),
        (1.0, 10.0, 46.4796),
    ];
    let peak_volts = law::ENVELOPE_PEAK as f64 / 1e6;
    for (env_mod, volts, semitones) in TABLE {
        let depth = law::envelope_depth((env_mod * f64::from(TRAVEL)).round() as i32);
        let found = 12.0 * (octaves(depth.rest) + octaves(depth.depth) * volts / peak_volts);
        assert!((found - semitones).abs() < 0.5, "ENV MOD {env_mod}, {volts} V: {found} semitones for {semitones}");
    }
    // In the voice: at rest the cutoff stands at the law's rest, and at
    // the envelope's peak at its depth more.
    for env_mod in [0u8, 64, 127] {
        let depth = law::envelope_depth(law::rotation(env_mod));
        let mut synth303 = instrument(&Patch { env_mod, decay: 0, ..Patch::DEFAULT });
        let rest = probes(&mut synth303, 0.01)[0];
        assert!((octaves(rest.octaves) - octaves(depth.rest)).abs() < 0.002, "ENV MOD {env_mod} at rest");
        synth303.event(NOTE_ON, 45, PLAIN);
        let held = probes(&mut synth303, 0.01);
        let top = held.iter().max_by_key(|probe| probe.envelope).copied().unwrap_or(rest);
        let wanted = octaves(depth.rest) + octaves(depth.depth) * q30(top.envelope);
        assert!((octaves(top.octaves) - wanted).abs() < 0.002, "ENV MOD {env_mod} at the peak");
        assert!(q30(top.envelope) > 0.99);
    }
}

/// The simulation's accent sweep: ACCENT and RESONANCE as rotations
/// (0.5 as the knob's 64), and for each of eight accented sixteenths at
/// 120 BPM with ENV MOD at nothing and CUTOFF centre, the cutoff's peak
/// in semitones over its rest and that peak's time after the note's
/// start in milliseconds.
///
/// Source: `tb-303/validation/env_accent_sweep.csv`, `cutoff_peak_semitones`
/// and `peak_after_note_start_ms`; the gate as `run_env.py` has it, 3.5 of
/// the 6 clocks of a 125 ms sixteenth.
const SWEEPS: [AccentRun; 6] = [
    (
        64,
        0,
        [
            (14.1738, 1.479),
            (14.6001, 1.327),
            (14.6960, 1.324),
            (14.7350, 1.324),
            (14.7510, 1.324),
            (14.7574, 1.326),
            (14.7601, 1.327),
            (14.7611, 1.325),
        ],
    ),
    (
        64,
        64,
        [
            (12.2429, 1.425),
            (12.6962, 1.325),
            (12.8136, 1.324),
            (12.8534, 1.322),
            (12.8669, 1.322),
            (12.8716, 1.325),
            (12.8731, 1.324),
            (12.8737, 1.325),
        ],
    ),
    (
        64,
        127,
        [
            (9.9898, 1.338),
            (10.5208, 1.324),
            (10.6562, 1.325),
            (10.6907, 1.324),
            (10.6996, 1.324),
            (10.7019, 1.324),
            (10.7025, 1.325),
            (10.7027, 1.324),
        ],
    ),
    (
        127,
        0,
        [
            (47.1723, 1.319),
            (50.9772, 1.299),
            (52.1311, 1.293),
            (52.4985, 1.283),
            (52.6165, 1.285),
            (52.6545, 1.285),
            (52.6667, 1.286),
            (52.6706, 1.286),
        ],
    ),
    (
        127,
        64,
        [
            (30.0599, 1.340),
            (35.4634, 1.325),
            (36.8040, 1.325),
            (37.1425, 1.321),
            (37.2287, 1.324),
            (37.2506, 1.324),
            (37.2562, 1.324),
            (37.2574, 1.325),
        ],
    ),
    (
        127,
        127,
        [
            (21.5967, 34.706),
            (25.7568, 28.634),
            (26.5089, 27.576),
            (26.6389, 27.420),
            (26.6613, 27.394),
            (26.6649, 27.405),
            (26.6655, 27.376),
            (26.6657, 27.380),
        ],
    ),
];
/// One run of [`SWEEPS`].
type AccentRun = (u8, u8, [(f64, f64); 8]);

/// A sixteenth at 120 BPM, and the gate's share of it.
const SIXTEENTH: f64 = 0.125;
const GATE: f64 = 3.5 / 6.0;

/// The probe through eight accented sixteenths.
fn accented_sixteenths(accent: u8, resonance: u8) -> Vec<Vec<Probe>> {
    let mut synth303 = instrument(&Patch { cutoff: 64, env_mod: 0, accent, resonance, ..Patch::DEFAULT });
    (0..8)
        .map(|_| {
            synth303.event(NOTE_ON, 45, ACCENTED);
            let mut step = probes(&mut synth303, SIXTEENTH * GATE);
            synth303.event(NOTE_OFF, 45, 0);
            step.extend(probes(&mut synth303, SIXTEENTH * (1.0 - GATE)));
            step
        })
        .collect()
}

#[test]
fn successive_accents_sweep_the_cutoff_higher_as_simulated() {
    for (accent, resonance, notes) in SWEEPS {
        let steps = accented_sixteenths(accent, resonance);
        let mut line = format!("ACCENT {accent} RES {resonance}:");
        for (index, (step, &(semitones, at))) in steps.iter().zip(&notes).enumerate() {
            let (when, top) = step.iter().enumerate().fold((0, i32::MIN), |best, (index, probe)| {
                if probe.octaves > best.1 { (index, probe.octaves) } else { best }
            });
            let found = 12.0 * octaves(top);
            let time = (when + 1) as f64 / RATE * 1e3;
            let _ = write!(line, " {found:.1} ({semitones:.1}) at {time:.1} ms ({at:.1});");
            assert!((found - semitones).abs() < 1.0, "ACCENT {accent} RES {resonance} note {}: {found}", index + 1);
            // The peak's time: at once where RESONANCE is low, 27 to 35 ms
            // in where C13 smooths it.
            let near = if at > 10.0 { 3.0 } else { 0.5 };
            assert!((time - at).abs() < near, "ACCENT {accent} RES {resonance} note {}: {time} ms", index + 1);
        }
        println!("{line}");
        // Each accent after the first goes higher, or holds.
        let tops: Vec<i32> =
            steps.iter().map(|step| step.iter().map(|probe| probe.octaves).max().unwrap_or(0)).collect();
        assert!(tops.windows(2).all(|pair| pair[1] >= pair[0] - 2), "{tops:?}");
        assert!(tops[7] > tops[0], "{tops:?}");
    }
}

#[test]
fn a_plain_note_has_no_sweep() {
    let mut synth303 = instrument(&Patch { accent: 127, resonance: 127, ..Patch::DEFAULT });
    synth303.event(NOTE_ON, 45, PLAIN);
    assert!(probes(&mut synth303, 0.2).iter().all(|probe| probe.sweep == 0 && q28(probe.gain) <= 1.0 + 1e-6));
}

/// The amplifier's gain through a note of `velocity` held `held` seconds
/// with `patch`, and `after` more.
fn gains(patch: &Patch, velocity: u8, held: f64, after: f64) -> Vec<f64> {
    let mut synth303 = instrument(patch);
    synth303.event(NOTE_ON, 45, velocity);
    let mut gains: Vec<f64> = probes(&mut synth303, held).iter().map(|probe| q28(probe.gain)).collect();
    synth303.event(NOTE_OFF, 45, 0);
    gains.extend(probes(&mut synth303, after).iter().map(|probe| q28(probe.gain)));
    gains
}

/// The first sample at which a gain is above `level`.
fn first_above(gains: &[f64], level: f64) -> usize {
    gains.iter().position(|&gain| gain > level).unwrap_or(gains.len())
}

#[test]
fn a_note_starts_4_ms_after_the_gate_and_rises_in_3_ms() {
    // Whittle (Devil Fish manual page 4): "a (typical) 4 ms delay and then
    // a 3 ms attack time" (specification, section 2).
    let gains = gains(&Patch::DEFAULT, PLAIN, 0.1, 0.0);
    let start = first_above(&gains, 0.0) as f64 / RATE;
    let top = gains[samples(0.008)..samples(0.009)].iter().copied().fold(0.0, f64::max);
    let risen = first_above(&gains, 0.99 * top) as f64 / RATE;
    println!("starts {:.2} ms, at its top {:.2} ms", start * 1e3, risen * 1e3);
    assert!((start - 0.004).abs() < 0.000_1, "{start} s");
    assert!((risen - start - 0.003).abs() < 0.000_15, "{} s to rise", risen - start);
    // A straight rise: half way at half the time.
    let half = first_above(&gains, 0.5 * top) as f64 / RATE;
    assert!((half - start - 0.0015).abs() < 0.000_15, "{} s to half", half - start);
}

#[test]
fn a_note_holds_8_ms_after_the_key_then_falls_in_8_ms() {
    // Whittle (Devil Fish manual page 6): "8 ms at full level, then 8 ms
    // of linear decay" (specification, section 2).
    let key_down = 0.1;
    let gains = gains(&Patch::DEFAULT, PLAIN, key_down, 0.05);
    let off = samples(key_down);
    let level = gains[off - 1];
    let falling = (off..gains.len()).find(|&index| gains[index] < 0.995 * level).unwrap_or(gains.len());
    let silent = (off..gains.len()).find(|&index| gains[index] == 0.0).unwrap_or(gains.len());
    let (hold, fall) = ((falling - off) as f64 / RATE, (silent - falling) as f64 / RATE);
    println!("holds {:.2} ms, falls in {:.2} ms", hold * 1e3, fall * 1e3);
    assert!((hold - 0.008).abs() < 0.000_15, "{hold} s");
    assert!((fall - 0.008).abs() < 0.000_15, "{fall} s");
    // A straight fall: half way at half the time.
    let half = (falling..silent).find(|&index| gains[index] < 0.5 * gains[falling - 1]).unwrap_or(silent);
    assert!(((half - falling) as f64 / RATE - 0.004).abs() < 0.000_15);
}

#[test]
fn a_held_note_falls_over_seconds() {
    // The volume envelope: C42 1 uF through R123 1.5 Mohm, to a tenth in
    // about 2.9 s (law::VOLUME_DECAY), Whittle's "about 3 to 4 seconds".
    let gains = gains(&Patch::DEFAULT, PLAIN, 4.0, 0.0);
    let top = gains.iter().copied().fold(0.0, f64::max);
    let tenth = first_below(&gains, samples(0.01), 0.1 * top) as f64 / RATE;
    println!("a held note falls to a tenth in {tenth:.2} s");
    assert!((2.5..3.4).contains(&tenth), "{tenth} s");
}

/// The first sample from `from` at which a gain is below `level`.
fn first_below(gains: &[f64], from: usize, level: f64) -> usize {
    (from..gains.len()).find(|&index| gains[index] < level).unwrap_or(gains.len())
}

#[test]
fn accent_makes_a_note_about_11_db_louder() {
    // The accent's current joins the volume envelope's at the amplifier
    // (specification, section 7, "To the VCA"). The writer's figure is
    // about +11 dB at ACCENT full; no filed document measures it. Taken
    // as the output's RMS over the first 60 ms of the note, accented
    // against plain, filter open.
    let patch = Patch { cutoff: 127, resonance: 0, env_mod: 0, accent: 127, decay: 0, ..Patch::DEFAULT };
    let level = |velocity| {
        let mut synth303 = instrument(&patch);
        synth303.event(NOTE_ON, 45, velocity);
        rms(&render(&mut synth303, 0.06))
    };
    let louder = 20.0 * (level(ACCENTED) / level(PLAIN)).log10();
    let peak_gain = gains(&patch, ACCENTED, 0.06, 0.0).iter().copied().fold(0.0, f64::max);
    println!("accent: {louder:+.2} dB over 60 ms; the amplifier's gain peaks at {peak_gain:.3} of a plain note's");
    assert!((louder - 11.0).abs() < 1.5, "{louder} dB");
    // At ACCENT nothing there is no extra loudness.
    let quiet = Patch { accent: 0, ..patch };
    assert!(gains(&quiet, ACCENTED, 0.06, 0.0).iter().all(|&gain| gain <= 1.0 + 1e-6));
}

#[test]
fn an_accented_note_sounds_on_after_its_key_with_the_main_envelope() {
    // The accent's path to the amplifier is the main envelope through a
    // switch, not the gate (specification, section 7): an accented note
    // dies away with the envelope after its key is up, where a plain one
    // has gone 16 ms after it.
    let patch = Patch { cutoff: 127, resonance: 0, env_mod: 0, accent: 127, decay: 0, ..Patch::DEFAULT };
    let after = |velocity| {
        let mut synth303 = instrument(&patch);
        synth303.event(NOTE_ON, 45, velocity);
        let _ = render(&mut synth303, 0.03);
        synth303.event(NOTE_OFF, 45, 0);
        render(&mut synth303, 0.3)
    };
    let (accented, plain) = (after(ACCENTED), after(PLAIN));
    let window = |signal: &[f64], from: f64, to: f64| peak(&signal[samples(from)..samples(to)]);
    println!(
        "after the key: accented {:.4} at 30-50 ms, {:.4} at 100-120 ms; plain {:.5} at 30-50 ms",
        window(&accented, 0.03, 0.05),
        window(&accented, 0.1, 0.12),
        window(&plain, 0.03, 0.05)
    );
    assert!(window(&plain, 0.03, 0.3) == 0.0, "the plain note outlives its 16 ms");
    assert!(window(&accented, 0.03, 0.05) > 0.05);
    assert!(window(&accented, 0.1, 0.12) < window(&accented, 0.03, 0.05));
    // It is still a note: the voice is sounding, and its end is silence.
    let mut synth303 = instrument(&patch);
    synth303.event(NOTE_ON, 45, ACCENTED);
    let _ = render(&mut synth303, 0.03);
    synth303.event(NOTE_OFF, 45, 0);
    let _ = render(&mut synth303, 0.05);
    assert!(synth303.sounding());
    let _ = render(&mut synth303, 3.0);
    assert!(!synth303.sounding());
}

#[test]
fn the_probe_reads_the_voices_control_circuits() {
    let mut synth303 = Synth303::new();
    let rest = probes(&mut synth303, 0.001)[0];
    assert_eq!((rest.envelope, rest.sweep, rest.gain), (0, 0, 0));
    synth303.event(NOTE_ON, 57, PLAIN);
    let (_, held) = probed(&mut synth303, 0.02);
    let last = held[held.len() - 1];
    assert!((octaves(last.pitch) - 1.0).abs() < 0.001, "an octave above key 45");
    assert!(last.envelope > 0 && last.gain > 0 && last.cutoff > 0);
}
