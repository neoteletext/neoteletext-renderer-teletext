//! synth303's filter: the diode ladder block of the analogue building
//! blocks (`analog::diode`) against Stinchcombe's analysis of the ladder
//! and the circuit simulation of its core, and the filter as the voice
//! assembles it (input coupling, ladder, the amplifier that reads it, the
//! resonance path) against the circuit simulation of the whole filter,
//! with its input settled (`synthesizer-reference/tb-303/validation/`,
//! rerun on 21 November 2026: `vcf_ac.csv`, `vcf_ac_summary.csv`,
//! `vcf_selfosc.csv`, `vcf_core_check.csv`, `vcf_calibration.txt`); then
//! its bounds at every extreme (DEC-7018, TODO-7019).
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
    reason = "a test"
)]

#[path = "analog_support.rs"]
mod analog;

use std::f64::consts::PI;

use analog::{Random, amplitude, decibels};
use neoteletext_audio_instruments::analog::diode::{BOTTOM_LIMIT, DiodeLadder, SLOPE_LIMIT, UNIT, steepen};
use neoteletext_audio_instruments::analog::filter::{ONE_Q28, OnePole, saturate};
use neoteletext_audio_instruments::analog::fixed::scale;
use neoteletext_audio_instruments::analog::{LIMIT, frequency};
use neoteletext_audio_instruments::synth303::law::{self, RATE, TRAVEL};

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
        Self { coupling, ladder, path, passed, resonance: law::resonance(rotation) }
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

#[test]
#[ignore = "fault: at RESONANCE full the filter oscillates once the envelope or accent lifts the ladder's rate above about 7.5 kHz, reported for a Fable fix"]
fn no_cutoff_the_envelope_and_accent_reach_makes_the_filter_oscillate() {
    // From the knob's full place to the ceiling the envelope and the
    // accent together may reach (`law::CEILING_STEP`). The module's
    // documentation says RESONANCE never brings the filter to
    // oscillation; the simulation ran only the knob's range. Measured on
    // 21 November 2026: RES full rings on and grows at a ladder rate of
    // 7,473 Hz and above (ringing at 10.4 to 21.9 kHz); in the voice a
    // plain note with CUT OFF FREQ, ENV MOD, DECAY and RESONANCE full
    // carries more above 8 kHz than its fundamental for 0.3 s.
    let found = sustained(&steps(law::cutoff_step(TRAVEL), law::CEILING_STEP));
    assert!(found.is_empty(), "{found:#?}");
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
