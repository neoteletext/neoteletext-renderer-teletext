//! synth303's filter: the diode ladder block of the analogue building
//! blocks (`analog::diode`) against Stinchcombe's analysis of the ladder
//! and the circuit simulation of its core, and the filter as the voice
//! assembles it (input coupling, ladder, the amplifier that reads it, the
//! resonance path) against the circuit simulation of the whole filter,
//! with its input settled (`synthesizer-reference/tb-303/validation/`,
//! rerun on 21 November 2026: `vcf_ac.csv`, `vcf_ac_summary.csv`,
//! `vcf_selfosc.csv`, `vcf_core_check.csv`, `vcf_calibration.txt`); above
//! the CUT OFF FREQ knob's range, where the envelope and the accent take
//! the ladder's current and the filter oscillates as the simulated circuit
//! does, against the runs filed for it on 22 November 2026
//! (`vcf_high_current.csv`, `vcf_high_summary.txt`,
//! `vcf_high_ceiling.txt`); then its bounds at every extreme, and the
//! voice's own figures there (DEC-7018, TODO-7019, DEC-7076, TODO-7072).
//!
//! The voice's own chain is private; [`Chain`] builds it again from the
//! public block and laws, line for line as `Synth303`'s sample does, so
//! that the figures of the laws are what is measured. The simulation's
//! settled currents (TM3 117.1 kohm) are used, not the first run's: the
//! block takes a current, so either set measures it, and the settled one
//! is the reference the voice was calibrated to.

// Without the feature there is nothing here to test.
#![cfg(feature = "synth303")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreadable_literal,
    reason = "a test, whose tables are the simulations' figures as their files print them"
)]

#[path = "analog_support.rs"]
mod analog;
#[path = "synth303_support.rs"]
mod support;

use std::f64::consts::PI;

use analog::{Random, amplitude, decibels};
use neoteletext_audio_instruments::analog::diode::{BOTTOM_LIMIT, DiodeLadder, SLOPE_LIMIT, UNIT, steepen};
use neoteletext_audio_instruments::analog::filter::{ONE_Q28, OnePole, saturate};
use neoteletext_audio_instruments::analog::fixed::scale;
use neoteletext_audio_instruments::analog::{LIMIT, frequency};
use neoteletext_audio_instruments::synth303::law::{self, RATE, TRAVEL};
use neoteletext_audio_instruments::synth303::{Patch, Synth303, Waveform};

/// The voice's rate as f64.
const VOICE: f64 = RATE as f64;

/// One response of the simulated filter: CUTOFF and RESONANCE as
/// rotations, the ladder current the simulation's operating point gives,
/// and the gain from the waveform switch to TP6 in decibels at some of
/// its frequencies. For RESONANCE at a half and more the last point is
/// the response's highest above 30 Hz.
struct Curve {
    cutoff: f64,
    resonance: f64,
    microamperes: f64,
    points: &'static [(f64, f64)],
}

/// Source: `tb-303/validation/vcf_ac.csv` (settled, TM3 117.1 kohm): the
/// rows nearest 8.3 Hz and to every doubling from 20 Hz to 5 kHz, and the
/// row of `max_gain_above_30hz_freq_hz` of `vcf_ac_summary.csv`, whose
/// `ladder_current_ua` is the current.
const AC: [Curve; 25] = [
    Curve {
        cutoff: 0.0,
        resonance: 0.0,
        microamperes: 3.6160,
        points: &[
            (8.3, -18.472),
            (19.9, -13.552),
            (39.8, -12.881),
            (79.4, -15.570),
            (158.5, -21.644),
            (316.2, -31.608),
            (631.0, -46.640),
            (1259.0, -66.534),
            (2512.0, -89.183),
            (5012.0, -112.804),
        ],
    },
    Curve {
        cutoff: 0.0,
        resonance: 0.25,
        microamperes: 3.6160,
        points: &[
            (8.3, -16.991),
            (19.9, -16.394),
            (39.8, -18.160),
            (79.4, -18.771),
            (158.5, -20.590),
            (316.2, -30.644),
            (631.0, -46.573),
            (1259.0, -66.542),
            (2512.0, -89.184),
            (5012.0, -112.804),
        ],
    },
    Curve {
        cutoff: 0.0,
        resonance: 0.5,
        microamperes: 3.6160,
        points: &[
            (8.3, -15.606),
            (19.9, -19.015),
            (39.8, -21.260),
            (79.4, -21.485),
            (158.5, -20.579),
            (316.2, -29.626),
            (631.0, -46.513),
            (1259.0, -66.550),
            (2512.0, -89.187),
            (5012.0, -112.806),
            (158.5, -20.579),
        ],
    },
    Curve {
        cutoff: 0.0,
        resonance: 0.75,
        microamperes: 3.6160,
        points: &[
            (8.3, -14.129),
            (19.9, -21.348),
            (39.8, -23.767),
            (79.4, -23.931),
            (158.5, -21.713),
            (316.2, -28.323),
            (631.0, -46.449),
            (1259.0, -66.560),
            (2512.0, -89.191),
            (5012.0, -112.809),
            (199.5, -20.709),
        ],
    },
    Curve {
        cutoff: 0.0,
        resonance: 1.0,
        microamperes: 3.6160,
        points: &[
            (8.3, -12.428),
            (19.9, -23.650),
            (39.8, -26.211),
            (79.4, -26.434),
            (158.5, -23.956),
            (316.2, -26.254),
            (631.0, -46.369),
            (1259.0, -66.575),
            (2512.0, -89.197),
            (5012.0, -112.814),
            (239.9, -19.665),
        ],
    },
    Curve {
        cutoff: 0.25,
        resonance: 0.0,
        microamperes: 4.7485,
        points: &[
            (8.3, -18.220),
            (19.9, -12.563),
            (39.8, -10.964),
            (79.4, -12.791),
            (158.5, -17.983),
            (316.2, -26.598),
            (631.0, -39.786),
            (1259.0, -58.117),
            (2512.0, -80.031),
            (5012.0, -103.426),
        ],
    },
    Curve {
        cutoff: 0.25,
        resonance: 0.25,
        microamperes: 4.7485,
        points: &[
            (8.3, -16.536),
            (19.9, -15.206),
            (39.8, -17.097),
            (79.4, -17.657),
            (158.5, -18.099),
            (316.2, -24.910),
            (631.0, -39.533),
            (1259.0, -58.125),
            (2512.0, -80.034),
            (5012.0, -103.427),
        ],
    },
    Curve {
        cutoff: 0.25,
        resonance: 0.5,
        microamperes: 4.7485,
        points: &[
            (8.3, -14.846),
            (19.9, -18.051),
            (39.8, -20.513),
            (79.4, -20.922),
            (158.5, -19.798),
            (316.2, -23.023),
            (631.0, -39.297),
            (1259.0, -58.134),
            (2512.0, -80.038),
            (5012.0, -103.429),
            (208.9, -19.191),
        ],
    },
    Curve {
        cutoff: 0.25,
        resonance: 0.75,
        microamperes: 4.7485,
        points: &[
            (8.3, -12.897),
            (19.9, -20.594),
            (39.8, -23.203),
            (79.4, -23.612),
            (158.5, -22.157),
            (316.2, -20.504),
            (631.0, -39.035),
            (1259.0, -58.145),
            (2512.0, -80.043),
            (5012.0, -103.432),
            (263.0, -18.948),
        ],
    },
    Curve {
        cutoff: 0.25,
        resonance: 1.0,
        microamperes: 4.7485,
        points: &[
            (8.3, -10.462),
            (19.9, -23.072),
            (39.8, -25.777),
            (79.4, -26.245),
            (158.5, -24.910),
            (316.2, -17.108),
            (631.0, -38.696),
            (1259.0, -58.161),
            (2512.0, -80.052),
            (5012.0, -103.437),
            (316.2, -17.108),
        ],
    },
    Curve {
        cutoff: 0.5,
        resonance: 0.0,
        microamperes: 7.4356,
        points: &[
            (8.3, -17.999),
            (19.9, -11.556),
            (39.8, -8.627),
            (79.4, -8.997),
            (158.5, -12.894),
            (316.2, -19.743),
            (631.0, -30.161),
            (1259.0, -45.452),
            (2512.0, -65.449),
            (5012.0, -88.126),
        ],
    },
    Curve {
        cutoff: 0.5,
        resonance: 0.25,
        microamperes: 7.4356,
        points: &[
            (8.3, -16.101),
            (19.9, -13.631),
            (39.8, -15.726),
            (79.4, -16.379),
            (158.5, -16.260),
            (316.2, -17.662),
            (631.0, -29.029),
            (1259.0, -45.389),
            (2512.0, -65.458),
            (5012.0, -88.127),
        ],
    },
    Curve {
        cutoff: 0.5,
        resonance: 0.5,
        microamperes: 7.4356,
        points: &[
            (8.3, -14.046),
            (19.9, -16.797),
            (39.8, -19.565),
            (79.4, -20.217),
            (158.5, -19.685),
            (316.2, -17.324),
            (631.0, -27.815),
            (1259.0, -45.335),
            (2512.0, -65.468),
            (5012.0, -88.130),
            (346.7, -17.218),
        ],
    },
    Curve {
        cutoff: 0.5,
        resonance: 0.75,
        microamperes: 7.4356,
        points: &[
            (8.3, -11.419),
            (19.9, -19.651),
            (39.8, -22.496),
            (79.4, -23.156),
            (158.5, -22.644),
            (316.2, -19.207),
            (631.0, -26.233),
            (1259.0, -45.278),
            (2512.0, -65.480),
            (5012.0, -88.134),
            (416.9, -16.297),
        ],
    },
    Curve {
        cutoff: 0.5,
        resonance: 1.0,
        microamperes: 7.4356,
        points: &[
            (8.3, -7.558),
            (19.9, -22.378),
            (39.8, -25.242),
            (79.4, -25.932),
            (158.5, -25.532),
            (316.2, -22.472),
            (631.0, -23.656),
            (1259.0, -45.209),
            (2512.0, -65.497),
            (5012.0, -88.141),
            (501.2, -12.835),
        ],
    },
    Curve {
        cutoff: 0.75,
        resonance: 0.0,
        microamperes: 13.8569,
        points: &[
            (8.3, -17.887),
            (19.9, -10.949),
            (39.8, -6.861),
            (79.4, -5.377),
            (158.5, -7.422),
            (316.2, -12.447),
            (631.0, -19.994),
            (1259.0, -31.113),
            (2512.0, -47.106),
            (5012.0, -67.567),
        ],
    },
    Curve {
        cutoff: 0.75,
        resonance: 0.25,
        microamperes: 13.8569,
        points: &[
            (8.3, -15.846),
            (19.9, -12.122),
            (39.8, -14.434),
            (79.4, -15.235),
            (158.5, -15.275),
            (316.2, -14.772),
            (631.0, -17.009),
            (1259.0, -30.169),
            (2512.0, -47.077),
            (5012.0, -67.575),
        ],
    },
    Curve {
        cutoff: 0.75,
        resonance: 0.5,
        microamperes: 13.8569,
        points: &[
            (8.3, -13.517),
            (19.9, -15.622),
            (39.8, -18.695),
            (79.4, -19.532),
            (158.5, -19.515),
            (316.2, -18.524),
            (631.0, -15.170),
            (1259.0, -29.197),
            (2512.0, -47.053),
            (5012.0, -67.585),
            (631.0, -15.170),
        ],
    },
    Curve {
        cutoff: 0.75,
        resonance: 0.75,
        microamperes: 13.8569,
        points: &[
            (8.3, -10.280),
            (19.9, -18.813),
            (39.8, -21.863),
            (79.4, -22.680),
            (158.5, -22.688),
            (316.2, -21.803),
            (631.0, -16.772),
            (1259.0, -28.003),
            (2512.0, -47.029),
            (5012.0, -67.596),
            (794.3, -13.284),
        ],
    },
    Curve {
        cutoff: 0.75,
        resonance: 1.0,
        microamperes: 13.8569,
        points: &[
            (8.3, -4.447),
            (19.9, -21.788),
            (39.8, -24.774),
            (79.4, -25.588),
            (158.5, -25.635),
            (316.2, -24.934),
            (631.0, -20.846),
            (1259.0, -26.268),
            (2512.0, -47.004),
            (5012.0, -67.612),
            (912.0, -6.439),
        ],
    },
    Curve {
        cutoff: 1.0,
        resonance: 0.0,
        microamperes: 31.5134,
        points: &[
            (8.3, -17.863),
            (19.9, -10.722),
            (39.8, -6.053),
            (79.4, -3.199),
            (158.5, -3.005),
            (316.2, -5.625),
            (631.0, -10.709),
            (1259.0, -17.975),
            (2512.0, -28.458),
            (5012.0, -43.609),
        ],
    },
    Curve {
        cutoff: 1.0,
        resonance: 0.25,
        microamperes: 31.5134,
        points: &[
            (8.3, -15.756),
            (19.9, -11.010),
            (39.8, -13.480),
            (79.4, -14.389),
            (158.5, -14.590),
            (316.2, -14.465),
            (631.0, -13.845),
            (1259.0, -14.656),
            (2512.0, -27.086),
            (5012.0, -43.536),
        ],
    },
    Curve {
        cutoff: 1.0,
        resonance: 0.5,
        microamperes: 31.5134,
        points: &[
            (8.3, -13.287),
            (19.9, -14.768),
            (39.8, -18.075),
            (79.4, -19.006),
            (158.5, -19.201),
            (316.2, -19.048),
            (631.0, -18.161),
            (1259.0, -14.328),
            (2512.0, -25.582),
            (5012.0, -43.472),
            (1445.0, -13.539),
        ],
    },
    Curve {
        cutoff: 1.0,
        resonance: 0.75,
        microamperes: 31.5134,
        points: &[
            (8.3, -9.700),
            (19.9, -18.233),
            (39.8, -21.424),
            (79.4, -22.310),
            (158.5, -22.500),
            (316.2, -22.381),
            (631.0, -21.638),
            (1259.0, -17.692),
            (2512.0, -23.578),
            (5012.0, -43.407),
            (1820.0, -10.748),
        ],
    },
    Curve {
        cutoff: 1.0,
        resonance: 1.0,
        microamperes: 31.5134,
        points: &[
            (8.3, -2.167),
            (19.9, -21.396),
            (39.8, -24.455),
            (79.4, -25.318),
            (158.5, -25.512),
            (316.2, -25.430),
            (631.0, -24.855),
            (1259.0, -21.902),
            (2512.0, -20.290),
            (5012.0, -43.332),
            (2089.0, 2.143),
        ],
    },
];

/// The filter as `Synth303` assembles it, for a ladder current and a
/// RESONANCE rotation: the input's coupling capacitor, the ladder with
/// its lowest capacitor and its reader, and the three coupling
/// capacitors of the resonance path, closed within the sample.
struct Chain {
    coupling: OnePole,
    ladder: DiodeLadder,
    path: [OnePole; 3],
    passed: i32,
    resonance: i32,
}

impl Chain {
    fn new(picoamperes: i64, rotation: i32) -> Self {
        let mut chain = Self::at_step(frequency(law::ladder_frequency(picoamperes), RATE), rotation);
        chain.ladder.set(frequency(law::ladder_frequency(picoamperes), RATE));
        chain
    }

    fn at_step(step: u32, rotation: i32) -> Self {
        let mut coupling = OnePole::new();
        coupling.set_cutoff(frequency(law::INPUT_CORNER, RATE));
        let mut ladder = DiodeLadder::new();
        ladder.set_bottom(law::BOTTOM_RATIO);
        ladder.set_reader(frequency(law::READER_LOAD_CORNER, RATE), frequency(law::READER_COUPLING_CORNER, RATE));
        ladder.set(step);
        let path = law::FEEDBACK_CORNERS.map(|corner| {
            let mut capacitor = OnePole::new();
            capacitor.set_cutoff(frequency(corner, RATE));
            capacitor
        });
        let through = path.iter().fold(UNIT, |signal, capacitor| capacitor.peek_high_pass(signal));
        let passed = ((i64::from(through) << 31) / i64::from(UNIT)).min(i64::from(i32::MAX)) as i32;
        // As the voice: the knob's gain, and above the knob's range the
        // loop's excess at this cutoff (DEC-7076).
        Self { coupling, ladder, path, passed, resonance: law::loop_gain(law::resonance(rotation), step) }
    }

    /// One sample at the voice's rate: the signal at the waveform switch
    /// as the pair sees it in, what the amplifier reads out.
    fn tick(&mut self, source: i32) -> i32 {
        let input = self.coupling.high_pass(source);
        let (path, resonance) = (&self.path, self.resonance);
        let slope = scale(resonance, self.passed);
        let top = self.ladder.tick(input, slope, |read| {
            let returned = path.iter().fold(saturate(read), |signal, capacitor| capacitor.peek_high_pass(signal));
            steepen(returned, resonance)
        });
        let filtered = saturate(top.read);
        let mut returned = filtered;
        for capacitor in &mut self.path {
            returned = capacitor.high_pass(returned);
        }
        filtered
    }
}

/// A rotation of 0 to 1 as the laws take it.
fn rotation(share: f64) -> i32 {
    (share * f64::from(TRAVEL)).round() as i32
}

/// The level of a test tone: 36 dB below the pair's unit, far below where
/// its tanh bends.
const TONE: f64 = UNIT as f64 / 64.0;

/// The gains in decibels of `tick` at each of `hertz`, from one run of
/// all the tones together, each at `level` with phases spread so that
/// their sum stays small, measured after `settle` seconds over `window`
/// seconds. The tones lie on the window's grid, so that each reads none
/// of the others. A single tone is taken at its own frequency.
fn gains(mut tick: impl FnMut(i32) -> i32, hertz: &[f64], level: f64, settle: f64, window: f64) -> Vec<f64> {
    let settle = (settle * VOICE) as usize;
    let count = (window * VOICE) as usize;
    let tones: Vec<f64> = if hertz.len() == 1 {
        vec![hertz[0] / VOICE]
    } else {
        hertz.iter().map(|&hz| (hz * window).round() / window / VOICE).collect()
    };
    let mut out = Vec::with_capacity(count);
    for index in 0..settle + count {
        let time = index as f64;
        let input: f64 = tones
            .iter()
            .enumerate()
            .map(|(number, &cycles)| (2.0 * PI * cycles * time + number as f64 * 2.4).sin())
            .sum::<f64>()
            * level;
        let output = tick(input as i32);
        if index >= settle {
            out.push(f64::from(output));
        }
    }
    tones.iter().map(|&cycles| decibels(amplitude(&out, cycles) / level)).collect()
}

/// The ladder alone, as the instrument has it: its lowest capacitor and
/// no reader, with no resonance.
fn core(picoamperes: i64, bottom: i32) -> DiodeLadder {
    let mut ladder = DiodeLadder::new();
    ladder.set_bottom(bottom);
    ladder.set(frequency(law::ladder_frequency(picoamperes), RATE));
    ladder
}

/// The ladder's gain at `hz`, from one sine.
fn core_gain(picoamperes: i64, bottom: i32, hz: f64) -> f64 {
    let mut ladder = core(picoamperes, bottom);
    gains(|input| ladder.tick(input, 0, |_| 0).top, &[hz], TONE, 0.1, 0.25)[0]
}

/// The ladder's -3 dB point, found by halving.
fn core_corner(picoamperes: i64, bottom: i32) -> f64 {
    let (mut low, mut high) = (1.0f64, 5_000.0f64);
    for _ in 0..24 {
        let middle = (low * high).sqrt();
        if core_gain(picoamperes, bottom, middle) > -3.0103 {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low * high).sqrt()
}

/// Stinchcombe's ladder core, Htb for a lowest capacitor of half the
/// others: -1 / (s⁴ + 2^(11/4) s³ + 10 √2 s² + 2^(13/4) s + 1) in s over
/// wc = 1 / (2^(3/4) a C) with a = 2 Vt / I; its -3 dB point in hertz.
///
/// Source: specification, section 5, "Core transfer function"
/// (Stinchcombe, "Diode ladder filters"); `tb-303/validation/run_vcf.py`,
/// `htb_minus3db`, which the simulation checked its core against.
fn stinchcombe_corner(microamperes: f64) -> f64 {
    let thermal = f64::from(law::THERMAL_VOLTAGE as i32) * 1e-6;
    let capacitor = f64::from(law::LADDER_CAPACITOR as i32) * 1e-12;
    let omega = microamperes * 1e-6 / (2f64.powf(0.75) * 2.0 * thermal * capacitor);
    let magnitude = |w: f64| {
        let s = w / omega;
        // |s⁴ - 10√2 s² + 1 + j(-2^(11/4) s³ + 2^(13/4) s)| for s = jω.
        let real = s.powi(4) - 10.0 * 2f64.sqrt() * s * s + 1.0;
        let imaginary = -(2f64.powf(2.75)) * s.powi(3) + 2f64.powf(3.25) * s;
        1.0 / real.hypot(imaginary)
    };
    let (mut low, mut high) = (1e-3 * omega, 10.0 * omega);
    for _ in 0..100 {
        let middle = (low * high).sqrt();
        if magnitude(middle) > 1.0 / 2f64.sqrt() {
            low = middle;
        } else {
            high = middle;
        }
    }
    low / (2.0 * PI)
}

#[test]
fn the_ladder_passes_a_steady_input_at_unity_gain() {
    // The circuit's core has a DC gain of 1.00 (`vcf_core_check.csv`,
    // `dc_gain_db` -0.01 dB): at DC every pair carries the same current.
    for picoamperes in [3_616_000i64, 31_513_000] {
        for input in [UNIT / 100, -UNIT / 7] {
            let mut ladder = core(picoamperes, law::BOTTOM_RATIO);
            let mut top = 0;
            for _ in 0..(0.3 * VOICE) as usize {
                top = ladder.tick(input, 0, |_| 0).top;
            }
            let gain = f64::from(top) / f64::from(input);
            assert!((gain - 1.0).abs() < 1e-3, "{picoamperes} pA, input {input}: gain {gain}");
        }
    }
}

#[test]
fn the_reader_draws_nothing_at_dc_and_reads_nothing_of_it() {
    // The reader is a resistor behind coupling capacitors: at DC it draws
    // no current, so the top still follows the input, and what the
    // amplifier sees of a steady input dies away.
    let mut ladder = core(7_436_000, law::BOTTOM_RATIO);
    ladder.set_reader(frequency(law::READER_LOAD_CORNER, RATE), frequency(law::READER_COUPLING_CORNER, RATE));
    let input = UNIT / 50;
    let mut last = neoteletext_audio_instruments::analog::diode::Top::default();
    for _ in 0..(0.5 * VOICE) as usize {
        last = ladder.tick(input, 0, |_| 0);
    }
    assert!((f64::from(last.top) / f64::from(input) - 1.0).abs() < 2e-3, "top {}", last.top);
    assert!(last.read.abs() < input / 1_000, "read {}", last.read);
}

/// The simulated core's currents.
///
/// Source: `tb-303/validation/vcf_core_check.csv`, `ladder_current_ua`.
const CORE_CURRENTS: [f64; 4] = [5.80, 11.88, 22.07, 52.59];

/// The ladder's equations made straight, solved at `hz` for a ladder
/// current and a ratio of an upper capacitor to the lowest: the gain from
/// the pair's input to the top capacitor, with nothing reading it.
///
/// Source: the module's equations (`analog::diode`, after Civolani and
/// Fontana, DAFx-08, equations 14 to 19) with tanh(v) taken as v: for
/// s u = A u + b x, A is the three-term matrix below.
fn linear_gain(microamperes: f64, bottom: f64, hz: f64) -> f64 {
    let thermal = f64::from(law::THERMAL_VOLTAGE as i32) * 1e-6;
    let capacitor = f64::from(law::LADDER_CAPACITOR as i32) * 1e-12;
    // w = I / (4 Vt C), and the lowest stage's w times the ratio.
    let w = microamperes * 1e-6 / (4.0 * thermal * capacitor);
    let w1 = w * bottom;
    let s = (0.0, 2.0 * PI * hz);
    let complex = |real: f64| (real, 0.0);
    let mul = |a: (f64, f64), b: (f64, f64)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
    let sub = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0, a.1 - b.1);
    let div = |a: (f64, f64), b: (f64, f64)| {
        let norm = b.0 * b.0 + b.1 * b.1;
        ((a.0 * b.0 + a.1 * b.1) / norm, (a.1 * b.0 - a.0 * b.1) / norm)
    };
    // (s + w1) u1 - w1 u2 = w1 x; -w u(k-1) + (s + 2w) u(k) - w u(k+1) = 0;
    // -w u3 + (s + 2w) u4 = 0. Eliminated from the top: u(k+1) = r(k) u(k).
    let diagonal = |weight: f64| (s.0 + weight, s.1);
    let r3 = div(complex(w), diagonal(2.0 * w));
    let r2 = div(complex(w), sub(diagonal(2.0 * w), mul(complex(w), r3)));
    let r1 = div(complex(w), sub(diagonal(2.0 * w), mul(complex(w), r2)));
    let u1 = div(complex(w1), sub(diagonal(w1), mul(complex(w1), r1)));
    let u4 = mul(mul(mul(u1, r1), r2), r3);
    u4.0.hypot(u4.1)
}

/// The -3 dB point of [`linear_gain`], found by halving.
fn linear_corner(microamperes: f64, bottom: f64) -> f64 {
    let (mut low, mut high) = (1.0f64, 5_000.0f64);
    for _ in 0..60 {
        let middle = (low * high).sqrt();
        if linear_gain(microamperes, bottom, middle) > 1.0 / 2f64.sqrt() {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low * high).sqrt()
}

/// The ratio of the instrument's upper capacitors to its lowest, 0.033 uF
/// over 0.018 uF (specification, section 5, "Ladder").
const BOTTOM: f64 = 33.0 / 18.0;

/// How near the block's corner is to its equations' made straight: what
/// the trapezoidal integrators' warping and the fixed point leave at the
/// voice's rate.
const EQUATIONS_NEAR: f64 = 0.005;

#[test]
fn the_ladders_corner_is_its_equations_and_near_stinchcombes_at_every_current() {
    // The simulated core lies 0.9 % to 1.8 % below Stinchcombe's Htb
    // (`vcf_core_check.csv`, `ratio`), which is for a lowest capacitor of
    // exactly half the others; with the instrument's 0.018 uF the
    // equations give a little less.
    let mut faults = Vec::new();
    for microamperes in CORE_CURRENTS {
        let found = core_corner((microamperes * 1e6) as i64, law::BOTTOM_RATIO);
        let straight = linear_corner(microamperes, BOTTOM);
        let stinchcombe = stinchcombe_corner(microamperes);
        println!(
            "{microamperes} uA: -3 dB at {found:.3} Hz; the equations {straight:.3} Hz ({:+.3} %); Stinchcombe {stinchcombe:.3} Hz ({:+.2} %)",
            100.0 * (found / straight - 1.0),
            100.0 * (found / stinchcombe - 1.0)
        );
        if (found / straight - 1.0).abs() > EQUATIONS_NEAR || (found / stinchcombe - 1.0).abs() > 0.03 {
            faults.push(microamperes);
        }
    }
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn the_lowest_capacitor_raises_the_corner_as_the_simulation_found() {
    // The simulation's core at 11.88 uA has its -3 dB point at 81.3 Hz
    // with C18 0.018 uF and 65.3 Hz with all four at 0.033 uF, a ratio of
    // 1.245 (`vcf_calibration.txt`), each read on a grid of a hundred
    // points a decade, 2.3 % apart.
    assert_eq!(law::BOTTOM_RATIO, ((33_000i64 << 28) / 18_000) as i32);
    let picoamperes = 11_880_000;
    let built = core_corner(picoamperes, law::BOTTOM_RATIO);
    let equal = core_corner(picoamperes, ONE_Q28);
    let straight = linear_corner(11.88, BOTTOM) / linear_corner(11.88, 1.0);
    println!(
        "C18 0.018 uF: {built:.2} Hz; 0.033 uF: {equal:.2} Hz; ratio {:.4}, the equations' {straight:.4}",
        built / equal
    );
    assert!((built / 81.3 - 1.0).abs() < 0.025, "{built} Hz for 81.3");
    assert!((equal / 65.3 - 1.0).abs() < 0.025, "{equal} Hz for 65.3");
    assert!((built / equal / 1.245 - 1.0).abs() < 0.035, "ratio {}", built / equal);
    assert!((built / equal / straight - 1.0).abs() < EQUATIONS_NEAR, "ratio {}", built / equal);
}

/// How near the voice's filter is to the simulation at each point, in
/// decibels, and over all of them, RMS; points more than 80 dB down are
/// left out, where the simulation's stop band meets this measurement's
/// fixed point.
const POINT_NEAR: f64 = 1.5;
const ALL_NEAR: f64 = 0.5;
const DEEPEST: f64 = -80.0;
/// The simulation's frequency grid: fifty points a decade, so that its
/// highest point may stand 2.3 % from the response's true peak, where a
/// resonance of Q 32 is 4 dB down.
const GRID: f64 = 0.023;
const PEAK_NEAR: f64 = 4.0;

#[test]
fn the_voices_filter_follows_the_circuits_small_signal_response() {
    let mut errors = Vec::new();
    for curve in &AC {
        let mut chain = Chain::new((curve.microamperes * 1e6).round() as i64, rotation(curve.resonance));
        // From 20 Hz, a quarter of a second after a quarter of a second.
        // Each frequency once: a peak on a doubling is listed twice.
        let mut points: Vec<(f64, f64)> = Vec::new();
        for &point in curve.points.iter().filter(|point| point.0 > 15.0) {
            if !points.iter().any(|other| (other.0 - point.0).abs() < 1e-9) {
                points.push(point);
            }
        }
        let hertz: Vec<f64> = points.iter().map(|point| point.0).collect();
        let wanted: Vec<f64> = points.iter().map(|point| point.1).collect();
        let found = gains(|input| chain.tick(input), &hertz, TONE / 4.0, 0.25, 0.25);
        let peak = curve.resonance >= 0.5;
        let highest = curve.points[curve.points.len() - 1].0;
        for ((&hz, &found), &wanted) in hertz.iter().zip(&found).zip(&wanted) {
            if wanted < DEEPEST {
                continue;
            }
            let at_peak = peak && (hz - highest).abs() < 1e-9;
            let near = if at_peak { PEAK_NEAR } else { POINT_NEAR };
            println!(
                "CUTOFF {:.2} RES {:.2} {:7.1} Hz: {found:7.2} dB for {wanted:7.2} ({:+.2})",
                curve.cutoff,
                curve.resonance,
                hz,
                found - wanted
            );
            assert!((found - wanted).abs() < near, "CUTOFF {} RES {} at {hz} Hz", curve.cutoff, curve.resonance);
            errors.push(found - wanted);
        }
    }
    let rms = (errors.iter().map(|error| error * error).sum::<f64>() / errors.len() as f64).sqrt();
    println!("{} points, RMS {rms:.3} dB", errors.len());
    assert!(rms < ALL_NEAR, "RMS {rms} dB");
}

/// The step the simulation kicks the filter with: 0.5 V at the waveform
/// switch, as the pair sees it.
///
/// Source: `tb-303/validation/run_vcf.py`, `selfosc_runs`.
const KICK: i32 = law::drive(500_000);

/// The ringing after a kick: its frequency in hertz from the first ten
/// cycles, its decay's time constant in seconds from a straight line
/// through the logarithms of the cycles' heights while they stand above
/// a fiftieth of the first, and the largest height in the last 20 ms of
/// 300 ms against the first's.
fn kicked(chain: &mut Chain) -> (f64, f64, f64) {
    let length = (0.3 * VOICE) as usize;
    let signal: Vec<f64> = (0..length).map(|index| f64::from(chain.tick(if index > 0 { KICK } else { 0 }))).collect();
    let mut cycles: Vec<(f64, f64)> = Vec::new();
    let mut last_peak = None;
    for index in 1..length - 1 {
        if signal[index - 1] < signal[index] && signal[index] >= signal[index + 1] {
            last_peak = Some((index, signal[index]));
        } else if signal[index - 1] > signal[index]
            && signal[index] <= signal[index + 1]
            && let Some((at, high)) = last_peak.take()
        {
            cycles.push((at as f64 / VOICE, high - signal[index]));
        }
    }
    let first = cycles.first().map_or(0.0, |cycle| cycle.1);
    let late = cycles.iter().filter(|cycle| cycle.0 > 0.28).map(|cycle| cycle.1).fold(0.0, f64::max);
    let followed: Vec<(f64, f64)> =
        cycles.iter().copied().take_while(|cycle| cycle.1 > first / 50.0).take(40).collect();
    let ring = if followed.len() > 3 {
        let tens = &followed[..followed.len().min(10)];
        (tens.len() - 1) as f64 / (tens[tens.len() - 1].0 - tens[0].0)
    } else {
        f64::NAN
    };
    let tau = if followed.len() > 4 {
        let count = followed.len() as f64;
        let mean_time = followed.iter().map(|cycle| cycle.0).sum::<f64>() / count;
        let mean_log = followed.iter().map(|cycle| cycle.1.ln()).sum::<f64>() / count;
        let slope = followed.iter().map(|cycle| (cycle.0 - mean_time) * (cycle.1.ln() - mean_log)).sum::<f64>()
            / followed.iter().map(|cycle| (cycle.0 - mean_time).powi(2)).sum::<f64>();
        -1.0 / slope
    } else {
        f64::NAN
    };
    (ring, tau, late / first)
}

/// The simulation's ringing at RESONANCE full after its kick: the ladder
/// current, the ringing's frequency in hertz and its decay's time
/// constant in seconds, at CUTOFF a half, three quarters and full.
///
/// Source: `tb-303/validation/vcf_selfosc.csv` (settled) and
/// `vcf_ac_summary.csv`'s currents.
const RINGING: [(f64, f64, f64); 3] =
    [(7.4356, 492.32, 2.67368e-3), (13.8569, 915.565, 3.24019e-3), (31.5134, 2067.06, 4.89598e-3)];

#[test]
fn resonance_full_rings_at_the_circuits_frequency_and_dies_as_fast() {
    for (microamperes, hertz, tau) in RINGING {
        let mut chain = Chain::new((microamperes * 1e6) as i64, TRAVEL);
        let (ring, decay, _) = kicked(&mut chain);
        println!(
            "{microamperes} uA: rings at {ring:.1} Hz for {hertz:.1}, dies with {:.2} ms for {:.2}",
            decay * 1e3,
            tau * 1e3
        );
        assert!((ring / hertz - 1.0).abs() < 0.03, "{microamperes} uA: {ring} Hz");
        assert!((decay / tau - 1.0).abs() < 0.3, "{microamperes} uA: {decay} s");
    }
}

/// Steps of the ladder's rate from `lowest` to `highest`, twelve
/// equal ratios apart.
fn steps(lowest: u32, highest: u32) -> Vec<u32> {
    (0..=12)
        .map(|index| {
            let share = f64::from(index) / 12.0;
            (f64::from(lowest) * (f64::from(highest) / f64::from(lowest)).powf(share)) as u32
        })
        .collect()
}

/// Whether the filter kicked at each step and RESONANCE of 0.8, 0.9 and
/// full still rings 280 ms on, by a hundredth of its first cycle or
/// more: the settings that do.
fn sustained(steps: &[u32]) -> Vec<String> {
    let mut found = Vec::new();
    for resonance in [0.8, 0.9, 1.0] {
        for &step in steps {
            let mut chain = Chain::at_step(step, rotation(resonance));
            let (ring, _, left) = kicked(&mut chain);
            let rate = f64::from(step) * VOICE / 4_294_967_296.0;
            if left >= 0.01 {
                found.push(format!("RES {resonance}, ladder rate {rate:.0} Hz: rings at {ring:.0} Hz, {left:.2} left"));
            }
        }
    }
    found
}

#[test]
fn no_place_of_the_cutoff_knob_makes_the_filter_oscillate() {
    // As the circuit (`vcf_selfosc.csv`: "no" everywhere), RESONANCE at
    // 0.8, 0.9 and full, CUT OFF FREQ from nothing to full.
    let found = sustained(&steps(law::cutoff_step(0), law::cutoff_step(TRAVEL)));
    assert!(found.is_empty(), "{found:#?}");
}

/// One run of the simulated filter above the CUT OFF FREQ knob's range,
/// RESONANCE, CUTOFF and ENV MOD full: the ladder current in microamperes;
/// after the small kick, the ringing's frequency in hertz and its growth
/// rate in nepers a second (negative where it dies); after the filed
/// kick, what stands in the last 20 ms, peak to trough at TP6 in volts
/// (nothing where it dies), and the frequency it stands at (none where it
/// dies).
struct High {
    microamperes: f64,
    ringing: f64,
    growth: f64,
    standing: f64,
    standing_hertz: f64,
}

/// Source: `tb-303/validation/vcf_high_current.csv` (TM3 117.1 kohm;
/// `validation/README.md`, "VCF above the CUTOFF knob's range"), its
/// columns `ladder_current_ua`, `small_signal_ringing_hz`,
/// `growth_rate_per_s`, `standing_pp_v_last_20ms` (where `sustained` is yes) and
/// `standing_oscillation_hz`.
const HIGH: [High; 36] = {
    const fn dies(microamperes: f64, ringing: f64, growth: f64) -> High {
        High { microamperes, ringing, growth, standing: 0.0, standing_hertz: f64::NAN }
    }
    const fn stands(microamperes: f64, ringing: f64, growth: f64, standing: f64, hertz: f64) -> High {
        High { microamperes, ringing, growth, standing, standing_hertz: hertz }
    }
    [
        dies(31.5145, 2067.91, -198.246),
        dies(39.998, 2618.88, -155.491),
        dies(49.9935, 3267.41, -107.332),
        dies(57.7446, 3769.09, -79.3028),
        dies(64.9634, 4236.34, -56.1966),
        dies(70.0033, 4561.82, -39.7274),
        dies(74.0353, 4822.34, -21.9807),
        dies(77.4254, 5041.12, -9.01328),
        dies(79.03, 5143.48, -2.67018),
        stands(80.0682, 5211.19, 1.43565, 0.0167614, 5210.7),
        stands(80.9688, 5269.0, 4.98686, 0.0313445, 5267.69),
        stands(82.0321, 5338.58, 9.16312, 0.0422656, 5334.82),
        stands(82.9545, 5396.19, 12.7842, 0.0496511, 5393.15),
        stands(84.0436, 5467.63, 17.0437, 0.0569773, 5462.27),
        stands(85.7835, 5580.03, 23.8328, 0.0667177, 5571.88),
        stands(88.0495, 5724.62, 32.6389, 0.0771107, 5715.15),
        stands(92.0721, 5984.25, 48.133, 0.0917071, 5969.55),
        stands(95.2074, 6186.91, 60.0827, 0.100888, 6167.49),
        stands(99.9227, 6489.07, 77.8497, 0.112313, 6465.3),
        stands(109.037, 7073.72, 111.497, 0.129128, 7039.77),
        stands(120.074, 7783.7, 151.033, 0.143781, 7735.48),
        stands(140.0, 9056.24, 219.02, 0.161393, 8988.54),
        stands(159.88, 10335.9, 287.895, 0.17339, 10223.9),
        stands(187.595, 12101.9, 373.466, 0.183677, 11961.0),
        stands(219.952, 14152.7, 464.919, 0.190756, 13983.0),
        stands(260.02, 16685.0, 566.136, 0.195353, 16478.1),
        stands(299.942, 19187.1, 654.367, 0.197218, 18953.8),
        stands(350.036, 22307.0, 748.254, 0.197231, 22045.6),
        stands(400.102, 25418.1, 824.49, 0.195579, 25119.7),
        stands(463.322, 29298.4, 897.232, 0.191931, 28977.5),
        stands(484.118, 30558.9, 915.707, 0.190445, 30240.4),
        stands(520.082, 32744.5, 941.691, 0.187606, 32417.7),
        stands(559.799, 35152.6, 962.051, 0.18415, 34814.0),
        stands(600.231, 37586.5, 977.181, 0.180627, 37268.0),
        stands(616.675, 38559.1, 980.851, 0.179092, 38261.0),
        stands(628.49, 39276.5, 982.134, 0.177907, 38969.2),
    ]
};

/// The simulation's threshold of oscillation, in microamperes, and the
/// ringing there, in hertz: where the growth rate passes zero, between
/// 79.0 and 80.1 uA against the logarithm of the current.
///
/// Source: `tb-303/validation/vcf_high_summary.txt`, "Threshold of
/// oscillation".
const THRESHOLD: (f64, f64) = (79.7, 5188.0);

/// TP6 volts for one unit of the filter's output: the ladder's unit is
/// two thermal voltages across the input pair, and the waveform switch
/// is (R62 + R70) / R70 of the pair's input, which is the gain to TP6
/// that the small-signal figures above are measured with.
const TP6: f64 =
    law::UNIT_VOLTAGE as f64 * 1e-6 * (law::INPUT_SERIES + law::INPUT_SHUNT) as f64 / law::INPUT_SHUNT as f64;

/// A value of the filter's output in volts at TP6.
fn volts(output: f64) -> f64 {
    output / f64::from(UNIT) * TP6
}

/// The kicks at the waveform switch, in microvolts: the filed one, a
/// hundredth of it as the simulation's small kick (from 200 uA up, where
/// the ringing grows too fast for a larger one to be followed), and five
/// times that below, where the fixed point needs the larger to follow
/// the ringing down to a fiftieth of its first cycle.
///
/// Source: `vcf_high_summary.txt`, "Runs": "small kick 5 mV at S1",
/// "filed kick 0.5 V"; the 25 mV is the writer's (`law::LOOP_LIFT_FITTED`).
const FILED_KICK: i64 = 500_000;
/// See [`FILED_KICK`].
const SMALL_KICK: i64 = 5_000;
/// See [`FILED_KICK`].
const SMALL_KICK_LOW: i64 = 25_000;
/// Where the small kick changes, in microamperes.
const SMALL_KICK_FROM: f64 = 200.0;

/// The filter as the voice assembles it at a ladder current, RESONANCE
/// full, kicked by a step of so many microvolts at the waveform switch:
/// so many seconds of its output.
fn kick_run(microamperes: f64, microvolts: i64, seconds: f64) -> Vec<f64> {
    let mut chain = Chain::new((microamperes * 1e6).round() as i64, TRAVEL);
    let kick = law::drive(microvolts);
    (0..(seconds * VOICE) as usize).map(|index| f64::from(chain.tick(if index > 0 { kick } else { 0 }))).collect()
}

/// Every cycle of a ringing: the time of its peak in seconds and its
/// height, the peak less the mean of the troughs either side of it (so
/// that a slow drift underneath does not count), each extreme placed
/// between samples by a parabola.
fn cycles(signal: &[f64]) -> Vec<(f64, f64)> {
    let place = |index: usize| {
        let (before, at, after) = (signal[index - 1], signal[index], signal[index + 1]);
        let curve = before - 2.0 * at + after;
        if curve == 0.0 {
            (index as f64, at)
        } else {
            let offset = 0.5 * (before - after) / curve;
            (index as f64 + offset, at - 0.25 * (before - after) * offset)
        }
    };
    // Alternating peaks and troughs: (time, value, whether a peak).
    let mut extremes: Vec<(f64, f64, bool)> = Vec::new();
    for index in 1..signal.len() - 1 {
        let peak = signal[index - 1] < signal[index] && signal[index] >= signal[index + 1];
        let trough = signal[index - 1] > signal[index] && signal[index] <= signal[index + 1];
        if peak || trough {
            let (time, value) = place(index);
            match extremes.last_mut() {
                Some(last) if last.2 == peak => {
                    if (peak && value > last.1) || (!peak && value < last.1) {
                        *last = (time, value, peak);
                    }
                }
                _ => extremes.push((time, value, peak)),
            }
        }
    }
    extremes
        .windows(3)
        .filter(|three| three[1].2)
        .map(|three| (three[1].0 / VOICE, three[1].1 - f64::midpoint(three[0].1, three[2].1)))
        .collect()
}

/// The ringing after a small kick, as the simulation measured it: its
/// frequency over the first 20 cycles after the first two, and its growth
/// rate from a straight line through the logarithms of the cycles'
/// heights against time, from the third cycle until it falls to 2 % of
/// the first or grows past `ceiling`.
fn small_ringing(signal: &[f64], ceiling: f64) -> (f64, f64) {
    let found = cycles(signal);
    let hertz = if found.len() > 22 { 20.0 / (found[22].0 - found[2].0) } else { f64::NAN };
    let first = found.first().map_or(0.0, |cycle| cycle.1);
    let fitted: Vec<(f64, f64)> =
        found.iter().copied().skip(2).take_while(|cycle| cycle.1 > 0.02 * first && cycle.1 < ceiling).collect();
    let rate = if fitted.len() > 4 {
        let count = fitted.len() as f64;
        let mean_time = fitted.iter().map(|cycle| cycle.0).sum::<f64>() / count;
        let mean_log = fitted.iter().map(|cycle| cycle.1.ln()).sum::<f64>() / count;
        fitted.iter().map(|cycle| (cycle.0 - mean_time) * (cycle.1.ln() - mean_log)).sum::<f64>()
            / fitted.iter().map(|cycle| (cycle.0 - mean_time).powi(2)).sum::<f64>()
    } else {
        f64::NAN
    };
    (hertz, rate)
}

/// Where the small kick's fit stops when the ringing grows, in volts at
/// TP6: about a tenth of what stands just above the threshold, where the
/// ringing is still small enough to be the linear circuit's.
const SMALL_CEILING: f64 = 0.005;

/// The simulation's runs: 0.3 s, and a second for the filed kick up to
/// 150 uA (`vcf_high_summary.txt`, "Runs").
const SHORT_RUN: f64 = 0.3;
/// See [`SHORT_RUN`].
const LONG_RUN: f64 = 1.0;
/// See [`SHORT_RUN`].
const LONG_RUN_TO: f64 = 150.0;
/// Below this growth or decay rate, per second, the small kick runs a
/// second, so that the fit has cycles enough (own choice: at 30 a second
/// 0.3 s is 9 nepers, well past the fit's end either way).
const SLOW_RATE: f64 = 30.0;

/// The small kick's ringing at one of [`HIGH`]'s currents: its frequency
/// and growth rate.
fn small_at(high: &High) -> (f64, f64) {
    let kick = if high.microamperes < SMALL_KICK_FROM { SMALL_KICK_LOW } else { SMALL_KICK };
    let seconds = if high.growth.abs() < SLOW_RATE { LONG_RUN } else { SHORT_RUN };
    small_ringing(&kick_run(high.microamperes, kick, seconds), SMALL_CEILING / TP6 * f64::from(UNIT))
}

/// The last `seconds` of a signal less the straight line and parabola
/// that best fit it, which takes off the slow settling of the couplings
/// and the low resonance near 8 Hz and leaves the ringing.
fn detrended(signal: &[f64], seconds: f64) -> Vec<f64> {
    let part = &signal[signal.len() - (seconds * VOICE) as usize..];
    let count = part.len() as f64;
    // Least squares in t from -1 to 1: the even and odd parts apart.
    let times: Vec<f64> = (0..part.len()).map(|index| 2.0 * index as f64 / (count - 1.0) - 1.0).collect();
    let moment = |power: i32| times.iter().map(|time| time.powi(power)).sum::<f64>();
    let weighted = |power: i32| times.iter().zip(part).map(|(time, value)| time.powi(power) * value).sum::<f64>();
    let (m0, m2, m4) = (moment(0), moment(2), moment(4));
    let (w0, w1, w2) = (weighted(0), weighted(1), weighted(2));
    let slope = w1 / m2;
    let curve = (w2 * m0 - w0 * m2) / (m4 * m0 - m2 * m2);
    let level = (w0 - curve * m2) / m0;
    times.iter().zip(part).map(|(time, value)| value - level - slope * time - curve * time * time).collect()
}

/// What stands at the end of a run: peak to trough as a sine's (twice the
/// square root of two times its RMS) in volts at TP6 over the last 20 ms,
/// the same over the 20 ms before, and the frequency of its rising
/// crossings over the last 20 ms.
fn standing(signal: &[f64]) -> (f64, f64, f64) {
    let window = 0.02;
    let sine = |part: &[f64]| {
        volts(2.0 * 2f64.sqrt() * (part.iter().map(|value| value * value).sum::<f64>() / part.len() as f64).sqrt())
    };
    let last = detrended(signal, window);
    let before = detrended(&signal[..signal.len() - (window * VOICE) as usize], window);
    let crossings: Vec<f64> = last
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] < 0.0 && pair[1] >= 0.0)
        .map(|(index, pair)| index as f64 + pair[0] / (pair[0] - pair[1]))
        .collect();
    let hertz = if crossings.len() > 2 {
        (crossings.len() - 1) as f64 * VOICE / (crossings[crossings.len() - 1] - crossings[0])
    } else {
        f64::NAN
    };
    (sine(&last), sine(&before), hertz)
}

/// The filed kick's run at one of [`HIGH`]'s currents, as long as the
/// simulation's.
fn filed_at(high: &High) -> Vec<f64> {
    kick_run(high.microamperes, FILED_KICK, if high.microamperes < LONG_RUN_TO { LONG_RUN } else { SHORT_RUN })
}

/// How near the decay or growth rate is to the simulation's above the
/// knob's range: 3.5 % of it or 2.6 a second, whichever is more, as the
/// writer reached in fitting `law::LOOP_LIFT_FITTED` (refit commit
/// f7e5f599). Each of the writer's figures here is taken with half a unit
/// of its last printed digit, since this test's measurement is its own
/// (cycle by cycle, as the simulation's), not the writer's.
const RATE_SHARE: f64 = 0.0355;
/// See [`RATE_SHARE`].
const RATE_FLOOR: f64 = 2.65;
/// How near the small ringing's frequency is: 1 % up to 520 uA, 2.3 %
/// above, as the writer reached.
const RINGING_NEAR: f64 = 0.0105;
/// See [`RINGING_NEAR`].
const RINGING_NEAR_TOP: f64 = 0.0235;
/// Where [`RINGING_NEAR_TOP`] and [`STANDING_HERTZ_NEAR_TOP`] begin, in
/// microamperes: above the file's 520.1 uA.
const TOP_FROM: f64 = 521.0;

#[test]
fn above_the_knobs_range_the_small_ringing_dies_and_grows_at_the_simulations_rates() {
    // From 40 uA, the first of the file's currents above the knob's full
    // place, 31.5 uA, which is within the knob's range and held by
    // resonance_full_rings_at_the_circuits_frequency_and_dies_as_fast.
    let mut faults = Vec::new();
    for high in &HIGH[1..] {
        let (hertz, rate) = small_at(high);
        let rate_near = (RATE_SHARE * high.growth.abs()).max(RATE_FLOOR);
        let ringing_near = if high.microamperes < TOP_FROM { RINGING_NEAR } else { RINGING_NEAR_TOP };
        println!(
            "{:7.2} uA: rings at {hertz:8.1} Hz for {:8.1} ({:+.2} %); rate {rate:8.2} /s for {:8.2} ({:+.2}, within {rate_near:.2})",
            high.microamperes,
            high.ringing,
            100.0 * (hertz / high.ringing - 1.0),
            high.growth,
            rate - high.growth
        );
        if (rate - high.growth).abs() > rate_near || rate.is_nan() {
            faults.push(format!("{} uA: rate {rate} /s for {}", high.microamperes, high.growth));
        }
        if (hertz / high.ringing - 1.0).abs() > ringing_near || hertz.is_nan() {
            faults.push(format!("{} uA: ringing {hertz} Hz for {}", high.microamperes, high.ringing));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// How near the threshold of oscillation is to the simulation's: in
/// current 0.2 %, in the ringing's frequency there 1.0 %, as the writer
/// reached (79.85 uA for 79.7, 5,241 Hz for 5,188), with half a unit of
/// the last digit ([`RATE_SHARE`]).
const THRESHOLD_NEAR: f64 = 0.0025;
/// See [`THRESHOLD_NEAR`].
const THRESHOLD_HERTZ_NEAR: f64 = 0.0105;

#[test]
fn the_filter_begins_to_oscillate_where_the_simulated_circuit_does() {
    // As the simulation found it: the growth rate's zero between the two
    // currents either side of it, against the logarithm of the current.
    let below = &HIGH[8];
    let above = &HIGH[9];
    assert!(below.growth < 0.0 && above.growth > 0.0);
    let (low_hertz, low_rate) = small_at(below);
    let (high_hertz, high_rate) = small_at(above);
    println!(
        "{} uA: {low_rate:.3} /s at {low_hertz:.1} Hz; {} uA: {high_rate:.3} /s at {high_hertz:.1} Hz",
        below.microamperes, above.microamperes
    );
    assert!(
        low_rate < 0.0 && high_rate > 0.0,
        "no threshold between {} and {} uA",
        below.microamperes,
        above.microamperes
    );
    let share = -low_rate / (high_rate - low_rate);
    let current = (below.microamperes.ln() + share * (above.microamperes.ln() - below.microamperes.ln())).exp();
    let hertz = low_hertz + share * (high_hertz - low_hertz);
    println!(
        "threshold {current:.3} uA for {} ({:+.3} %), ringing {hertz:.1} Hz for {} ({:+.3} %)",
        THRESHOLD.0,
        100.0 * (current / THRESHOLD.0 - 1.0),
        THRESHOLD.1,
        100.0 * (hertz / THRESHOLD.1 - 1.0)
    );
    assert!((current / THRESHOLD.0 - 1.0).abs() <= THRESHOLD_NEAR, "threshold {current} uA");
    assert!((hertz / THRESHOLD.1 - 1.0).abs() <= THRESHOLD_HERTZ_NEAR, "ringing {hertz} Hz at the threshold");
}

/// How near what stands is to the simulation's height: 14 % at 80.1 uA,
/// a third of a microampere above the threshold, where the height rises
/// most steeply with the current; 3.3 % from 81 to 484 uA; 6 % above.
/// As the writer reached, with half a unit of the last digit
/// ([`RATE_SHARE`]).
const STANDING_NEAR_ONSET: f64 = 0.145;
/// See [`STANDING_NEAR_ONSET`].
const STANDING_NEAR: f64 = 0.0335;
/// See [`STANDING_NEAR_ONSET`].
const STANDING_NEAR_TOP: f64 = 0.065;
/// Where [`STANDING_NEAR`] ends, in microamperes: the file's 484.1 uA.
const STANDING_NEAR_TO: f64 = 485.0;
/// How near its frequency is: 1.1 % up to 520 uA, 2.3 % above, likewise.
const STANDING_HERTZ_NEAR: f64 = 0.0115;
/// See [`STANDING_HERTZ_NEAR`].
const STANDING_HERTZ_NEAR_TOP: f64 = 0.0235;
/// What a run that dies may leave in its last 20 ms, in volts at TP6:
/// the simulation's left nothing it reported below 79 uA.
const DIED: f64 = 0.002;
/// How nearly the last 20 ms match the 20 ms before for the oscillation
/// to stand, as the simulation's rule: within 1 %.
const STEADY: f64 = 0.01;

/// Holds the filed kick's runs of `HIGH` from `from` to `to` microamperes
/// to the simulation's: what dies dies, what stands stands, at its height
/// and frequency.
fn stands_as_the_simulation(from: f64, to: f64) {
    let mut faults = Vec::new();
    for high in HIGH.iter().filter(|high| (from..to).contains(&high.microamperes)) {
        let (height, before, hertz) = standing(&filed_at(high));
        if high.standing == 0.0 {
            println!("{:7.2} uA: leaves {height:.5} V", high.microamperes);
            // The run just below the threshold, 79.0 uA, dies too slowly
            // (2.7 a second) for a second to show it.
            if high.microamperes < HIGH[8].microamperes && height > DIED {
                faults.push(format!("{} uA: leaves {height} V", high.microamperes));
            }
            continue;
        }
        let near = if high.microamperes < HIGH[10].microamperes {
            STANDING_NEAR_ONSET
        } else if high.microamperes < STANDING_NEAR_TO {
            STANDING_NEAR
        } else {
            STANDING_NEAR_TOP
        };
        let hertz_near = if high.microamperes < TOP_FROM { STANDING_HERTZ_NEAR } else { STANDING_HERTZ_NEAR_TOP };
        println!(
            "{:7.2} uA: stands {height:.4} V for {:.4} ({:+.1} %), at {hertz:8.1} Hz for {:8.1} ({:+.2} %), last 20 ms {:.4} of those before",
            high.microamperes,
            high.standing,
            100.0 * (height / high.standing - 1.0),
            high.standing_hertz,
            100.0 * (hertz / high.standing_hertz - 1.0),
            height / before
        );
        if (height / high.standing - 1.0).abs() > near {
            faults.push(format!("{} uA: stands {height} V for {}", high.microamperes, high.standing));
        }
        if (hertz / high.standing_hertz - 1.0).abs() > hertz_near || hertz.is_nan() {
            faults.push(format!("{} uA: stands at {hertz} Hz for {}", high.microamperes, high.standing_hertz));
        }
        if (height / before - 1.0).abs() > STEADY {
            faults.push(format!("{} uA: does not stand: {height} V after {before}", high.microamperes));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn near_the_threshold_the_oscillation_dies_or_stands_as_the_simulations() {
    stands_as_the_simulation(57.0, 100.0);
}

#[test]
fn well_above_the_threshold_the_oscillation_stands_at_the_simulations_height_and_frequency() {
    stands_as_the_simulation(100.0, 640.0);
}

/// The step of the ladder's rate for a current in microamperes, and back:
/// the rate is in proportion to the current (`law::ladder_frequency`).
fn step_of(microamperes: f64) -> u32 {
    frequency(law::ladder_frequency((microamperes * 1e6).round() as i64), RATE)
}
/// See [`step_of`].
fn microamperes_of(step: u32) -> f64 {
    /// A milliampere in picoamperes, large enough that the rate's
    /// rounding is nothing.
    const MILLIAMPERE: i64 = 1_000_000_000;
    f64::from(step) / f64::from(frequency(law::ladder_frequency(MILLIAMPERE), RATE)) * 1_000.0
}

/// A share in Q31 as f64.
fn q31(value: i32) -> f64 {
    f64::from(value) / f64::from(1u32 << 31)
}

#[test]
fn the_loops_excess_is_nothing_within_the_knobs_range_and_continuous_and_bounded_above_it() {
    // Nothing at and below the knob's full place: the figures within the
    // knob's range stay those fitted there.
    assert_eq!(law::KNOB_FULL_STEP, law::cutoff_step(TRAVEL));
    // The simulation's current at CUTOFF full is 31.5134 uA
    // (`vcf_ac_summary.csv`); the law's, worked out from the parts, is
    // within a thousandth of it.
    assert!(
        (law::KNOB_FULL_CURRENT as f64 / 1e6 / AC[AC.len() - 1].microamperes - 1.0).abs() < 1e-3,
        "{} pA",
        law::KNOB_FULL_CURRENT
    );
    for step in (0..=law::KNOB_FULL_STEP).step_by(4_099).chain([law::KNOB_FULL_STEP - 1, law::KNOB_FULL_STEP]) {
        assert_eq!(law::loop_lift(step), 0, "step {step}");
        for rotation in [0, TRAVEL / 2, TRAVEL] {
            assert_eq!(law::loop_gain(law::resonance(rotation), step), law::resonance(rotation), "step {step}");
        }
    }
    // Above it: never below nothing nor above the most fitted, and past
    // its table's last entry, the first a table step (2²³) at or above the
    // ceiling, it stays, near what it is at the ceiling.
    let most = law::LOOP_LIFT_FITTED.iter().map(|fitted| fitted.1).max().unwrap_or(0) as f64 / 1e6;
    let ceiling = law::loop_lift(law::CEILING_STEP);
    let beyond = law::CEILING_STEP + (1 << 23);
    for step in [beyond, law::CEILING_STEP.saturating_mul(2), u32::MAX - 1, u32::MAX] {
        assert_eq!(law::loop_lift(step), law::loop_lift(u32::MAX), "step {step}");
    }
    assert!(
        (q31(law::loop_lift(u32::MAX)) - q31(ceiling)).abs() < 1e-4,
        "beyond the ceiling {}",
        law::loop_lift(u32::MAX)
    );
    // Continuous: no sample's step moves it by more than the steepest of
    // the fitted lines allows, the first, from nothing at the knob's full
    // place to the first fitted excess.
    let first = law::LOOP_LIFT_FITTED[0];
    let knob = law::KNOB_FULL_CURRENT as f64 / 1e6;
    let steepest = first.1 as f64 / 1e6 / (first.0 as f64 / 1e3 - knob);
    let stride = 1u32 << 12;
    let per_stride = steepest * (microamperes_of(stride));
    let (mut last, mut worst) = (law::loop_lift(law::KNOB_FULL_STEP), 0.0f64);
    let mut step = law::KNOB_FULL_STEP;
    while step < law::CEILING_STEP.saturating_add(1 << 24) {
        step += stride;
        let lift = law::loop_lift(step);
        assert!(lift >= 0 && q31(lift) <= most + 1e-6, "step {step}: {lift}");
        worst = worst.max((q31(lift) - q31(last)).abs());
        last = lift;
    }
    println!("largest move in {stride} of step: {worst:.3e}, the steepest fitted line's {per_stride:.3e}");
    assert!(worst <= per_stride * 1.01 + 2.0 / f64::from(1u32 << 31), "{worst} for {per_stride}");
    // Its value at each fitted current, read from its table of entries
    // 8 uA apart: the most it departs is at 40 uA, the knee between the
    // rise from the knob's full place and the fitted line, 9.5e-4 of the
    // gain measured on 22 November 2026 (the rates there are held by
    // above_the_knobs_range_the_small_ringing_dies_and_grows_at_the_
    // simulations_rates).
    let mut faults = Vec::new();
    for (nanoamperes, millionths) in law::LOOP_LIFT_FITTED {
        let microamperes = nanoamperes as f64 / 1e3;
        let lift = q31(law::loop_lift(step_of(microamperes)));
        let fitted = millionths as f64 / 1e6;
        println!("{microamperes:8.3} uA: {lift:.6} for {fitted:.6} ({:+.2e})", lift - fitted);
        if (lift - fitted).abs() > TABLE_NEAR {
            faults.push(microamperes);
        }
    }
    assert!(faults.is_empty(), "{faults:?}");
}

/// How near `law::loop_lift` reads `law::LOOP_LIFT_FITTED` at the fitted
/// currents, as a share of the gain.
const TABLE_NEAR: f64 = 1e-3;

/// Seconds for the knobs' slew to settle, well past its 2 ms.
const SLEW_SETTLED: f64 = 0.05;
/// Seconds each probed note is held, and then let go.
const PROBED_NOTE: (f64, f64) = (0.15, 0.05);

#[test]
fn the_probes_resonance_is_the_loops_gain_at_the_probes_cutoff() {
    // Through Synth303: the gain the voice closes the loop with, sample by
    // sample, is law::loop_gain at the cutoff it set.
    for patch in [
        Patch { cutoff: 127, resonance: 127, env_mod: 127, decay: 64, accent: 127, ..Patch::DEFAULT },
        Patch { cutoff: 64, resonance: 90, env_mod: 100, decay: 127, accent: 64, ..Patch::DEFAULT },
        Patch { cutoff: 20, resonance: 127, env_mod: 0, decay: 0, accent: 0, ..Patch::DEFAULT },
    ] {
        let mut synth303 = support::instrument(&patch);
        // The knobs' slew comes to the patch first: it crosses the whole
        // range in 2 ms (`voice.rs`, CUTOFF_SLEW_SPAN).
        let _ = support::probes(&mut synth303, SLEW_SETTLED);
        let resonance = law::resonance(law::rotation(patch.resonance));
        let mut probes = Vec::new();
        for (key, velocity) in [(45, support::ACCENTED), (57, support::PLAIN), (33, support::ACCENTED)] {
            synth303.event(support::NOTE_ON, key, velocity);
            probes.extend(support::probes(&mut synth303, PROBED_NOTE.0));
            synth303.event(support::NOTE_OFF, key, 0);
            probes.extend(support::probes(&mut synth303, PROBED_NOTE.1));
        }
        let above = probes.iter().filter(|probe| probe.cutoff > law::KNOB_FULL_STEP).count();
        println!("{patch:?}: {above} of {} samples above the knob's range", probes.len());
        for probe in &probes {
            assert_eq!(probe.resonance, law::loop_gain(resonance, probe.cutoff), "{patch:?}: {probe:?}");
        }
    }
}

/// A crotchet at the instrument's fastest tempo, in output samples, and
/// the sixteenth's gate, 3.5 of its six clocks.
///
/// Source: specification, section 2 (300 crotchets a minute; six clocks
/// a sixteenth, the gate high for 3.5), as `vcf_high_ceiling.txt` ran it.
const FASTEST_SIXTEENTH: f64 = 60.0 / 300.0 / 4.0;
/// See [`FASTEST_SIXTEENTH`].
const GATE_SHARE: f64 = 3.5 / 6.0;
/// The simulated ladder's ceiling at RESONANCE full, in microamperes:
/// 629.0 uA at 300 crotchets a minute, 632.2 uA with C13 beyond any
/// accent ("about 630 uA").
///
/// Source: `tb-303/validation/vcf_high_ceiling.txt`.
const CEILING_MICROAMPERES: (f64, f64) = (629.0, 632.2);

#[test]
fn every_control_full_and_every_note_accented_at_the_fastest_tempo_stops_at_the_ceiling_and_stays_bounded() {
    let patch = Patch { cutoff: 127, resonance: 127, env_mod: 127, decay: 127, accent: 127, ..Patch::DEFAULT };
    let mut synth303 = support::instrument(&patch);
    let (mut signal, mut probes) = (Vec::new(), Vec::new());
    for _ in 0..16 {
        synth303.event(support::NOTE_ON, 45, support::ACCENTED);
        let (held, held_probes) = support::probed(&mut synth303, FASTEST_SIXTEENTH * GATE_SHARE);
        synth303.event(support::NOTE_OFF, 45, 0);
        let (after, after_probes) = support::probed(&mut synth303, FASTEST_SIXTEENTH * (1.0 - GATE_SHARE));
        signal.extend(held.into_iter().chain(after));
        probes.extend(held_probes.into_iter().chain(after_probes));
    }
    let highest = probes.iter().map(|probe| probe.cutoff).max().unwrap_or(0);
    let at_ceiling = probes.iter().filter(|probe| probe.cutoff == law::CEILING_STEP).count();
    let clipped = signal.iter().filter(|value| value.abs() >= 32_767.0 / 32_768.0).count();
    println!(
        "highest cutoff {highest} ({:.1} uA) for the ceiling {} ({:.1} uA), {at_ceiling} samples there; peak {:.3}, {clipped} samples at full scale",
        microamperes_of(highest),
        law::CEILING_STEP,
        microamperes_of(law::CEILING_STEP),
        support::peak(&signal)
    );
    assert!(probes.iter().all(|probe| probe.cutoff <= law::CEILING_STEP));
    assert_eq!(highest, law::CEILING_STEP, "the accents never reach the ceiling");
    let ceiling = microamperes_of(law::CEILING_STEP);
    assert!((CEILING_MICROAMPERES.0..=CEILING_MICROAMPERES.1).contains(&ceiling), "ceiling {ceiling} uA");
    assert_eq!(clipped, 0, "the output reaches full scale");
    // The filter itself at the ceiling: bounded, and its oscillation
    // stands as the simulation's at 628.5 uA does.
    let mut chain = Chain::at_step(law::CEILING_STEP, TRAVEL);
    let kick = law::drive(FILED_KICK);
    let signal: Vec<f64> = (0..(0.3 * VOICE) as usize)
        .map(|index| {
            let output = chain.tick(if index > 0 { kick } else { 0 });
            assert!(output.abs() <= LIMIT);
            f64::from(output)
        })
        .collect();
    let (height, before, hertz) = standing(&signal);
    let top = &HIGH[HIGH.len() - 1];
    println!("at the ceiling: stands {height:.4} V ({:.4} of the 20 ms before) at {hertz:.0} Hz", height / before);
    assert!((height / before - 1.0).abs() < STEADY, "does not stand: {height} after {before}");
    assert!((height / top.standing - 1.0).abs() < STANDING_NEAR_TOP, "stands {height} V");
}

/// What of the oscillation the voice's decimators leave below 20 kHz, as
/// the writer measured it (`law::OVERSAMPLING`): nothing above the
/// measurement's floor, 93 dB below the oscillation, until 570 uA, and
/// from there its fifth harmonic, folded from the voice's rate, 80 to 86
/// dB below it. A decibel is allowed for this test's own window.
const IMAGE_FLOOR: f64 = -92.0;
/// See [`IMAGE_FLOOR`].
const FIFTH_HARMONIC: f64 = -79.0;
/// See [`IMAGE_FLOOR`].
const FIFTH_FROM: f64 = 570.0;
/// The currents measured, in microamperes: every 10 uA from 340 uA, where
/// the oscillation passes 21 kHz, to the ceiling, as the writer's.
const IMAGE_FROM: f64 = 340.0;
/// See [`IMAGE_FROM`].
const IMAGE_STEP: f64 = 10.0;
/// Seconds for the oscillation to stand before it is measured: it grows
/// with a time constant of 1.3 ms and less there.
const IMAGE_SETTLE: f64 = 0.1;
/// How near the largest line must lie to the folded fifth harmonic, in
/// hertz: the oscillation's frequency is read to a bin of the voice's
/// spectrum, 2.9 Hz, and five times that is 15 Hz.
const FOLD_NEAR: f64 = 30.0;
/// The top of the output's band, in hertz.
const BAND: f64 = 20_000.0;
/// Below this many hertz the kick's own slow settling (the couplings and
/// the low resonance near 8 Hz) is in the signal, which is no image.
const SETTLING: f64 = 100.0;

#[test]
fn the_oscillation_above_the_band_leaves_next_to_nothing_below_20_khz() {
    let mut faults = Vec::new();
    let length = 1 << 14;
    let currents = (0..)
        .map(|index| IMAGE_FROM + IMAGE_STEP * f64::from(index))
        .take_while(|&current| current <= CEILING_MICROAMPERES.0 + 1.0);
    for microamperes in currents {
        // Standing, then a run of the output's samples.
        let signal: Vec<i32> = {
            let mut chain = Chain::at_step(step_of(microamperes).min(law::CEILING_STEP), TRAVEL);
            let kick = law::drive(FILED_KICK);
            (0..(IMAGE_SETTLE * VOICE) as usize + 4 * length)
                .map(|index| chain.tick(if index > 0 { kick } else { 0 }))
                .collect()
        };
        let voice = analog::float(&signal[signal.len() - 4 * length..]);
        let at_voice = analog::spectrum(&voice);
        let (fundamental, bin) = at_voice
            .iter()
            .enumerate()
            .skip(1)
            .fold((0.0f64, 0usize), |best, (bin, &value)| if value > best.0 { (value, bin) } else { best });
        let oscillation = bin as f64 * VOICE / (4 * length) as f64;
        let decimated = analog::float(&analog::decimate(&signal, 4));
        let output = analog::spectrum(&decimated[decimated.len() - length..]);
        let output_rate = VOICE / 4.0;
        let (image, at) = output
            .iter()
            .enumerate()
            .map(|(bin, &value)| (value, bin as f64 * output_rate / length as f64))
            .filter(|&(_, hertz)| (SETTLING..BAND).contains(&hertz))
            .fold((0.0f64, 0.0f64), |best, line| if line.0 > best.0 { line } else { best });
        let level = decibels(image / fundamental);
        // The fifth harmonic folded from the voice's rate.
        let fifth = (5.0 * oscillation) % VOICE;
        let folded = fifth.min(VOICE - fifth);
        println!(
            "{microamperes:5.0} uA: oscillation at {oscillation:7.0} Hz; largest below 20 kHz {level:7.1} dB at {at:7.0} Hz (the fifth harmonic folds to {folded:7.0} Hz)"
        );
        let bound = if microamperes < FIFTH_FROM { IMAGE_FLOOR } else { FIFTH_HARMONIC };
        if level > bound {
            faults.push(format!("{microamperes} uA: {level} dB at {at} Hz"));
        }
        // And what is left from there is that harmonic, not another.
        if microamperes >= FIFTH_FROM && (at - folded).abs() > FOLD_NEAR {
            faults.push(format!("{microamperes} uA: the largest line is at {at} Hz, not {folded}"));
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The ranges of ladder current, in microamperes, over which a held note
/// is measured for the squeal, and the least share of the band about
/// the oscillation's frequency that lies off the note's harmonics there,
/// in decibels against what lies on them. Each lies midway between what
/// the refit (commit f7e5f599) gives and what the code before it
/// (fee6b79b) gave, measured with this test on 22 November 2026: -11.6
/// and -14.9 dB from 200 to 330 uA, -19.7 and -24.6 from 150 to 200,
/// -28.3 and -36.0 from 110 to 150. From 80 to 110 uA the refit gives
/// -41.8 dB and the code before it -47.1: printed, not held.
const SQUEAL: [(f64, f64, f64); 3] = [(200.0, 330.0, -13.0), (150.0, 200.0, -22.0), (110.0, 150.0, -32.0)];
/// The key the squeal is measured on, and its frequency in hertz: its
/// harmonics, 440 Hz apart, leave room between them for the oscillation
/// at 5 to 20 kHz (own choice).
const SQUEAL_KEY: (u8, f64) = (69, 440.0);
/// Seconds the note is held: with DECAY full the envelope takes the
/// current below the threshold in 1.2 s (measured).
const SQUEAL_HELD: f64 = 1.5;
/// The note's pitch is read over the last 0.3 s, over 20 of its cycles.
const SQUEAL_PITCH_OVER: f64 = 0.3;
/// See [`SQUEAL_PITCH_OVER`].
const SQUEAL_PITCH_CYCLES: usize = 20;
/// The range nearest the threshold, measured and printed only.
const NEAR_THRESHOLD: (f64, f64) = (80.0, 110.0);
/// How far from a harmonic of the note a bin must be to count as off
/// them: past the main lobe of the window (`analog::LOBE`).
const OFF_HARMONIC_BINS: f64 = 7.0;
/// The band about the oscillation's frequency, as a ratio either way.
const SQUEAL_BAND: f64 = 1.3;
/// Samples of output in each measurement, and the step between them.
const SQUEAL_WINDOW: usize = 2_048;

/// The frequency the oscillation stands at for a ladder current, from
/// [`HIGH`], along the straight line between the two nearest.
fn standing_hertz(microamperes: f64) -> f64 {
    let rows: Vec<&High> = HIGH.iter().filter(|high| high.standing > 0.0).collect();
    for pair in rows.windows(2) {
        if microamperes <= pair[1].microamperes {
            let share = (microamperes - pair[0].microamperes) / (pair[1].microamperes - pair[0].microamperes);
            return pair[0].standing_hertz + share * (pair[1].standing_hertz - pair[0].standing_hertz);
        }
    }
    rows[rows.len() - 1].standing_hertz
}

#[test]
fn a_note_with_cutoff_env_mod_and_resonance_full_squeals_while_the_envelope_holds_the_current_high() {
    // A plain note, held while the envelope falls through the threshold
    // (DECAY full). The squeal is the filter's own oscillation, at a
    // frequency of its own, so it is what lies between the note's
    // harmonics in the band about the frequency the oscillation stands at
    // for the current the probe gives.
    let patch = Patch { cutoff: 127, resonance: 127, env_mod: 127, decay: 127, accent: 0, ..Patch::DEFAULT };
    let mut synth303 = support::instrument(&patch);
    synth303.event(support::NOTE_ON, SQUEAL_KEY.0, support::PLAIN);
    let (signal, probes) = support::probed(&mut synth303, SQUEAL_HELD);
    let currents: Vec<f64> = probes.iter().map(|probe| microamperes_of(probe.cutoff)).collect();
    let tail = &signal[signal.len() - support::samples(SQUEAL_PITCH_OVER)..];
    let note = support::frequency(tail, SQUEAL_KEY.1, SQUEAL_PITCH_CYCLES);
    let highest = currents.iter().copied().fold(0.0, f64::max);
    let lowest = currents[currents.len() - 1];
    println!("the note at {note:.2} Hz; the ladder from {highest:.1} uA down to {lowest:.1}");
    let bin = support::RATE / SQUEAL_WINDOW as f64;
    let bounds: Vec<(f64, f64)> = SQUEAL.iter().map(|range| (range.0, range.1)).chain([NEAR_THRESHOLD]).collect();
    let mut sums = vec![(0.0f64, 0.0f64); bounds.len()];
    for start in (0..signal.len() - SQUEAL_WINDOW).step_by(SQUEAL_WINDOW / 4) {
        let spectrum = analog::spectrum(&signal[start..start + SQUEAL_WINDOW]);
        let current = currents[start + SQUEAL_WINDOW / 2];
        let centre = standing_hertz(current);
        let (mut off, mut on) = (0.0, 0.0);
        for (index, &value) in spectrum.iter().enumerate() {
            let hertz = index as f64 * bin;
            if hertz < centre / SQUEAL_BAND || hertz > (centre * SQUEAL_BAND).min(BAND) {
                continue;
            }
            let from_harmonic = (hertz / note - (hertz / note).round()).abs() * note;
            if from_harmonic > OFF_HARMONIC_BINS * bin {
                off += value * value;
            } else {
                on += value * value;
            }
        }
        for (sum, range) in sums.iter_mut().zip(&bounds) {
            if (range.0..range.1).contains(&current) {
                sum.0 += off;
                sum.1 += on;
            }
        }
    }
    let levels: Vec<f64> = sums.iter().map(|sum| 10.0 * (sum.0 / sum.1).log10()).collect();
    for (range, level) in bounds.iter().zip(&levels) {
        println!("{:3.0} to {:3.0} uA: {level:6.1} dB off the harmonics", range.0, range.1);
    }
    // Near the threshold the note's own harmonics, driving the ladder's
    // pairs, hold the filter to them, so that it does not squeal as the
    // envelope passes 80 uA: the filter alone (Chain) standing in
    // oscillation at 250 uA keeps 0.006 V of it off the harmonics of a
    // 440 Hz sawtooth at the voice's level, where it stood at 0.092 V
    // alone (measured 22 November 2026). The circuit simulation has no
    // run with the oscillator playing, so what is left near the threshold
    // is printed, not held (rdm TODO-7111).
    // The simulation's current with CUTOFF and ENV MOD full and the
    // envelope at 10 V, 463.2 uA (`vcf_high_ceiling.txt`), and the
    // threshold.
    assert!(highest > 463.0 && lowest < THRESHOLD.0, "the envelope does not pass from 463 uA through the threshold");
    for (&(from, to, least), &level) in SQUEAL.iter().zip(&levels) {
        assert!(level >= least, "{from} to {to} uA: {level} dB off the harmonics, below {least}");
    }
}

/// Patches whose cutoff stays within the knob's range, or whose
/// RESONANCE is at nothing, and the FNV-1a hash of the 16-bit samples of
/// [`phrase`] played on each by the code before the refit, fee6b79b
/// (measured on 22 November 2026 with this function).
const BEFORE_THE_REFIT: [(Patch, u64); 6] = [
    (Patch { cutoff: 64, resonance: 127, env_mod: 0, decay: 64, accent: 0, ..Patch::DEFAULT }, 0x7d7d_d760_68d7_f56d),
    (Patch::DEFAULT, 0xe7cb_b620_79b5_8949),
    (
        Patch {
            cutoff: 90,
            resonance: 127,
            env_mod: 32,
            decay: 127,
            accent: 32,
            waveform: Waveform::Square,
            ..Patch::DEFAULT
        },
        0xeefc_a510_3b0c_7594,
    ),
    (
        Patch {
            cutoff: 0,
            resonance: 127,
            env_mod: 64,
            decay: 64,
            accent: 64,
            waveform: Waveform::Square,
            ..Patch::DEFAULT
        },
        0x993b_1457_9d19_0920,
    ),
    (Patch { cutoff: 100, resonance: 127, env_mod: 0, decay: 127, accent: 0, ..Patch::DEFAULT }, 0x7279_dacd_716b_d5ff),
    (Patch { cutoff: 40, resonance: 0, env_mod: 100, decay: 0, accent: 100, ..Patch::DEFAULT }, 0x3f36_7f78_2a92_0008),
];

/// A sixteenth at 120 crotchets a minute, in seconds.
const PHRASE_SIXTEENTH: f64 = 60.0 / 120.0 / 4.0;
/// Seconds rendered after the phrase, for its last note to die away.
const PHRASE_TAIL: f64 = 0.5;

/// Twelve sixteenths at 120 crotchets a minute, every third accented,
/// the seventh sliding into the eighth, then half a second: the hash of
/// the samples, and the highest cutoff the probe gave.
fn phrase(patch: Patch) -> (u64, u32) {
    /// FNV-1a's offset basis and prime for 64 bits.
    const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    /// See [`BASIS`].
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut synth303 = support::instrument(&patch);
    let keys = [33u8, 45, 45, 57, 40, 45, 52, 33, 45, 47, 45, 33];
    let sixteenth = support::samples(PHRASE_SIXTEENTH);
    let gate = support::samples(PHRASE_SIXTEENTH * GATE_SHARE);
    // The slide's overlap, in samples (own choice).
    let overlap = 100;
    let (mut hash, mut highest) = (BASIS, 0);
    let mut one = [0i16; 1];
    let mut sample = |synth303: &mut Synth303, hash: &mut u64, highest: &mut u32| {
        synth303.render(&mut one);
        *highest = (*highest).max(synth303.probe().cutoff);
        for byte in one[0].to_le_bytes() {
            *hash = (*hash ^ u64::from(byte)).wrapping_mul(PRIME);
        }
    };
    for (number, &key) in keys.iter().enumerate() {
        let velocity = if number % 3 == 1 { support::ACCENTED } else { support::PLAIN };
        synth303.event(support::NOTE_ON, key, velocity);
        for index in 0..sixteenth {
            if index == gate && number != 6 {
                synth303.event(support::NOTE_OFF, key, 0);
            }
            if number == 7 && index == overlap {
                synth303.event(support::NOTE_OFF, keys[6], 0);
            }
            sample(&mut synth303, &mut hash, &mut highest);
        }
    }
    for _ in 0..support::samples(PHRASE_TAIL) {
        sample(&mut synth303, &mut hash, &mut highest);
    }
    (hash, highest)
}

#[test]
fn patches_that_stay_within_the_knobs_range_sound_as_before_the_refit() {
    for (patch, before) in &BEFORE_THE_REFIT {
        let (hash, highest) = phrase(*patch);
        println!("{patch:?}: {hash:#018x}, highest cutoff {highest} (the knob's full place {})", law::KNOB_FULL_STEP);
        assert!(highest <= law::KNOB_FULL_STEP || patch.resonance == 0, "{patch:?} leaves the knob's range");
        assert_eq!(hash, *before, "{patch:?}");
    }
}

#[test]
fn the_stop_band_falls_24_db_an_octave() {
    // `vcf_ac_summary.csv`: -23.4 dB an octave from eight to sixteen
    // times the peak at RESONANCE full, at every cutoff.
    for curve in AC.iter().filter(|curve| (curve.resonance - 1.0).abs() < 1e-9 && curve.cutoff <= 0.5) {
        let peak = curve.points[curve.points.len() - 1].0;
        let mut chain = Chain::new((curve.microamperes * 1e6) as i64, TRAVEL);
        let found = gains(|input| chain.tick(input), &[8.0 * peak, 16.0 * peak], TONE, 0.1, 0.1);
        let slope = found[1] - found[0];
        println!("CUTOFF {}: {slope:.2} dB an octave", curve.cutoff);
        assert!((slope + 23.4).abs() < 1.0, "CUTOFF {}: {slope}", curve.cutoff);
    }
}

#[test]
fn the_ladder_stays_bounded_at_every_extreme_of_cutoff_slope_and_input() {
    let mut random = Random(0x0303);
    let extremes = [i32::MIN, i32::MIN + 1, -LIMIT, -1, 0, 1, LIMIT, i32::MAX];
    for round in 0..400 {
        let mut ladder = DiodeLadder::new();
        let pick = |random: &mut Random| extremes[(random.word() % extremes.len() as u32) as usize];
        ladder.set_bottom(if round % 3 == 0 { pick(&mut random) } else { random.word() as i32 });
        ladder.set_reader(random.word(), if round % 2 == 0 { u32::MAX } else { random.word() >> 8 });
        ladder.set(if round % 4 == 0 { u32::MAX } else { random.word() });
        let slope = if round % 5 == 0 { pick(&mut random) } else { (random.word() >> 1) as i32 };
        let answer = pick(&mut random);
        for tick in 0..500 {
            let input = if tick % 7 == 0 { pick(&mut random) } else { random.word() as i32 };
            let top = ladder.tick(input, slope, |read| if round % 2 == 0 { answer } else { steepen(read, slope) });
            assert!(top.top.abs() <= LIMIT && top.read.abs() <= LIMIT, "round {round}: {top:?}");
            if tick == 250 {
                ladder.set(random.word());
            }
        }
        ladder.reset();
        assert_eq!(ladder.tick(0, 0, |_| 0).top, 0);
    }
    // The largest slope and the highest cutoff, driven hard: bounded.
    let mut ladder = DiodeLadder::new();
    ladder.set_bottom(BOTTOM_LIMIT);
    ladder.set(u32::MAX);
    for tick in 0..20_000 {
        let input = if tick % 100 < 50 { i32::MAX } else { i32::MIN };
        let top = ladder.tick(input, SLOPE_LIMIT, |read| steepen(read, SLOPE_LIMIT));
        assert!(top.top.abs() <= LIMIT && top.read.abs() <= LIMIT);
    }
}

#[test]
fn steepen_is_a_product_held_to_the_limit() {
    let one = 1 << 26;
    // The product keeps the upper word, so it is exact to 64 units.
    assert_eq!(steepen(1 << 20, one), 1 << 20);
    assert_eq!(steepen(1 << 20, 3 * one), 3 << 20);
    assert_eq!(steepen(-(1 << 20), one / 2), -(1 << 19));
    assert_eq!(steepen(i32::MAX, SLOPE_LIMIT), LIMIT);
    assert_eq!(steepen(i32::MIN, SLOPE_LIMIT), -LIMIT);
    assert_eq!(steepen(LIMIT, 2 * one), LIMIT);
}

#[test]
fn resonance_takes_less_hold_the_lower_the_cutoff() {
    // `vcf_ac_summary.csv`, RESONANCE full: the peak stands 6.9, 9.1,
    // 13.0, 19.0 and 27.2 dB above the response two octaves below it, at
    // CUTOFF 0 to full: the reader's load is a larger share of a smaller
    // ladder current.
    let wanted = [6.89507, 9.13656, 12.9666, 18.9681, 27.2449];
    let mut last = 0.0;
    for (curve, wanted) in AC.iter().filter(|curve| (curve.resonance - 1.0).abs() < 1e-9).zip(wanted) {
        let peak = curve.points[curve.points.len() - 1].0;
        let mut chain = Chain::new((curve.microamperes * 1e6) as i64, TRAVEL);
        let found = gains(|input| chain.tick(input), &[peak / 4.0, peak], TONE / 2.0, 0.25, 0.25);
        let prominence = found[1] - found[0];
        println!("CUTOFF {}: the peak stands {prominence:.2} dB for {wanted:.2}", curve.cutoff);
        assert!(prominence > last, "CUTOFF {}: {prominence} after {last}", curve.cutoff);
        assert!((prominence - wanted).abs() < PEAK_NEAR, "CUTOFF {}: {prominence}", curve.cutoff);
        last = prominence;
    }
    let _ = GRID;
}
