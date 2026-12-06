//! The hall reverb's control sweep (DEC-7771, design.md section 9 figure
//! 7: "A change of every control under a sounding tail passes the
//! control-sweep measure (MIDI-83)"): every one of the reverb's own
//! controllers, 102 to 110, changed by a step, a quarter of its range and
//! from end to end, under a held tone and under a dying tail, and the step
//! each makes in the output (`control_sweep_support.rs` says how it is
//! measured). The path's common controllers are the effect path's tests'.
//!
//! Every test here verifies REQ-7815, the effects of the audio profile, as
//! well as the record or figure its own comment names.

// Without the feature there is no reverb.
#![cfg(feature = "hallreverb")]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test's sounds, each sample within its range"
)]

mod control_sweep_support;
mod hallreverb_support;

use std::f64::consts::PI;

use control_sweep_support::{AFTER, Allowed, Change, Clock, Instrument, Sound, check, continuous, sweep, to_crest};
use hallreverb_support::{RATE, Reverb, reverb};
use neoteletext_audio_instruments::effects::hallreverb::laws;
use neoteletext_audio_instruments::effects::{CHANNELS, FULL_SCALE, Inputs, Kernel, PULLED_BLOCK_SAMPLES, sample_of};

/// What the reverb hears: a tone on channel 0, held, or sounding only for
/// its first `length` samples.
#[derive(Clone, Copy)]
struct Tone {
    hertz: f64,
    length: usize,
}

/// The reverb with its input playing, as an instrument of the sweep.
#[derive(Clone)]
struct Fed {
    kernel: Reverb,
    tone: Tone,
    played: usize,
}

impl Instrument for Fed {
    fn play(&mut self, out: &mut [i16]) {
        let mut channels = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
        let mut wet = [0_i32; PULLED_BLOCK_SAMPLES];
        for piece in out.chunks_mut(PULLED_BLOCK_SAMPLES) {
            for (offset, sample) in channels[0].iter_mut().enumerate().take(piece.len()) {
                let index = self.played + offset;
                *sample = if index < self.tone.length {
                    // Half of full scale.
                    (f64::from(FULL_SCALE) / 2.0 * (2.0 * PI * self.tone.hertz * index as f64 / RATE).sin()) as i32
                } else {
                    0
                };
            }
            self.kernel.process(&Inputs::new(&channels, piece.len()), &mut wet[..piece.len()]);
            for (sample, &signal) in piece.iter_mut().zip(&wet) {
                *sample = sample_of(signal);
            }
            self.played += piece.len();
        }
    }
}

/// A sound: the reverb at its defaults hearing `tone`, played for `lead`
/// samples and on to a crest.
fn sound(name: &'static str, tone: Tone, lead: usize) -> Sound<Fed> {
    Sound {
        name,
        make: Box::new(move || Fed { kernel: reverb(&[]), tone, played: 0 }),
        play: Box::new(move |fed: &mut Fed, clock: &mut Clock| to_crest(fed, lead, clock)),
    }
}

fn sounds() -> Vec<Sound<Fed>> {
    vec![
        // A held A at 440 Hz: the reverb full, as under a held chord.
        sound("held tone", Tone { hertz: 440.0, length: usize::MAX }, 12 * AFTER),
        // A 1 kHz tone for 200 ms, then 150 ms of its tail: a change under
        // a sound that is dying away.
        sound("tail", Tone { hertz: 1_000.0, length: 4 * AFTER }, 7 * AFTER),
    ]
}

/// Every change of every one of the reverb's own controllers.
fn changes(fed: &Fed) -> Vec<Change<Fed>> {
    let controls: [(&str, u8); 9] = [
        ("102 decay", laws::DECAY),
        ("103 pre-delay", laws::PRE_DELAY),
        ("104 size", laws::SIZE),
        ("105 damping", laws::DAMPING),
        ("106 bass", laws::BASS),
        ("107 modulation depth", laws::DEPTH),
        ("108 early level", laws::EARLY_LEVEL),
        ("109 high cut", laws::HIGH_CUT),
        ("110 low cut", laws::LOW_CUT),
    ];
    let mut all = Vec::new();
    for (name, controller) in controls {
        let at = i32::from(fed.kernel.setting(controller));
        all.extend(continuous(name, (0, 127), at, move |fed: &mut Fed, value: i32| {
            let _ = fed.kernel.control(controller, value as u8);
        }));
    }
    all
}

// Verifies DEC-7771, design.md section 9 figure 7 and section 6 ("Every
// change is smoothed over 5 ms or more (MIDI-83)"): no change of any of the
// reverb's own controls clicks, freeze and its release (decay 0 to 127
// and back) among them.
//
// One control stands above the measure's bound and is allowed, with the
// reason measured on 5 December 2026: the modulation depth turned from end
// to end under the held tone (ratios 3.03 and 1.55). A tone held in a tank
// whose lines' lengths move 32 samples either way swells and fades by
// itself, the 16 lines' copies of it falling into and out of step: its
// peak moved between 2,600 and 18,400 within a second, wider than the
// sweep's 400 ms "own" window caught. Through the change the largest step
// stays the tone's own slope, step over peak 0.057 (a 440 Hz sine's
// 2π × 440 ÷ 48,000), window after window: a swell of the tone, not a
// step. With the depth moved ten times slower (50 ms, by hand) the ratio
// was still 2.66, so it is not the speed of the move.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "it renders 4 minutes of reverb, too slow in a debug build: run it with --release"
)]
fn no_change_of_the_reverbs_controls_clicks() {
    let rows = sweep(&sounds(), &changes);
    check(
        "hallreverb",
        &rows,
        &[Allowed {
            controls: &["107 modulation depth"],
            why: "a held tone swells by itself as the lines' reads move: its step stays a sine's slope",
        }],
    );
}
