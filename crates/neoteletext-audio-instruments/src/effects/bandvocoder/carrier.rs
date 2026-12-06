//! The vocoder's own carrier (design section 7): eight voices, each two
//! band-limited oscillators detuned either way by the ensemble amount, with
//! a linear attack and release and optional noise, played by notes, pitch
//! bend and the sustain pedal.
//!
//! The voices run at twice the output rate and are brought down by the
//! analogue blocks' sharp decimator: at the output rate the oscillators'
//! residual aliasing is 48 dB down to 1 kHz and 34 dB at 4 kHz
//! (`analog` module documentation), short of the design's 60 dB at C7
//! (section 11 item 7); at twice the rate, through the decimator, it is
//! 91 dB.

use crate::analog::allocator::{Allocator, Assign, Mode, Stage};
use crate::analog::decimator::Decimator;
use crate::analog::envelope::{ENVELOPE_ONE, apply, linear_step};
use crate::analog::fixed::amplify_toward_zero;
use crate::analog::octave::{OCTAVE, keys, raise, semitones};
use crate::analog::oscillator::{Noise, Oscillator, waveform};
use crate::analog::volume::{VolumeGain, wanted};
use crate::analog::{LEVEL, Oversampling, frequency};
use crate::effects::FULL_SCALE;
use crate::midi::{Meter, MeterStage, PITCH_BEND_CENTRE, meter_level};

/// The carrier's voices.
///
/// Source: design section 7 ("8, allocated by the engine's
/// `analog::Allocator`"), DEC-7772.
pub const VOICES: usize = 8;

/// Oscillators in a voice.
///
/// Source: design section 7 ("two of `analog`'s band-limited
/// oscillators").
const OSCILLATORS: usize = 2;

/// How many times the output rate the voices run at.
///
/// Source: own choice, for the design's 60 dB at C7 (module
/// documentation).
const OVERSAMPLING: Oversampling = Oversampling::Twice;
/// The voices' rate, hertz.
const VOICE_RATE: u32 = OVERSAMPLING.rate();
/// The voices' samples for each output sample.
const VOICE_SAMPLES: usize = OVERSAMPLING.factor() as usize;
// The decimator takes two samples to one.
const _: () = assert!(VOICE_SAMPLES == 2);

/// A4's frequency in thousandths of a hertz, and its key.
///
/// Source: design section 7 ("equal temperament at A4 = 440 Hz"); MIDI 1.0
/// key 69 is A4.
const A4: (u32, u8) = (440_000, 69);
/// A4's frequency step at the voices' rate.
const A4_STEP: u32 = frequency(A4.0, VOICE_RATE);

/// The pitch bend's reach either way, in semitones.
///
/// Source: design section 7 ("bent by ±2 semitones by pitch bend").
const BEND_SEMITONES: i32 = 2;
/// The bend's reach in octaves, Q24.
const BEND_OCTAVES: i32 = semitones(BEND_SEMITONES);
/// The bend value's distance from centre to either end, as a shift: a
/// 14-bit value centred on 2¹³ (MIDI-91).
const BEND_HALF_BITS: u32 = PITCH_BEND_CENTRE.trailing_zeros();
const _: () = assert!(PITCH_BEND_CENTRE.is_power_of_two());

/// The ensemble detune's largest amount, in cents either way.
///
/// Source: design section 8, controller 113 ("30 × v ÷ 127 cents").
const DETUNE_MOST_CENTS: i64 = 30;
/// Cents in an octave.
const CENTS_PER_OCTAVE: i64 = 1_200;
/// A controller's largest value.
const CONTROLLER_TOP: i64 = crate::midi::DATA_MAX as i64;

/// Microseconds of the linear attack and release.
///
/// Source: own choice, recorded in design section 7 ("a linear attack of
/// 2 ms and release of 30 ms (own)"): an attack quick enough for the
/// modulator to shape the start, a release that does not click.
const ATTACK_MICROSECONDS: u32 = 2_000;
const RELEASE_MICROSECONDS: u32 = 30_000;
/// The envelope's rise and fall at each voice sample.
const ATTACK_STEP: i32 = linear_step(ATTACK_MICROSECONDS, VOICE_RATE);
const RELEASE_STEP: i32 = linear_step(RELEASE_MICROSECONDS, VOICE_RATE);

/// One oscillator's peak in the carrier: a quarter of an effect's full
/// scale, so that a voice of two peaks at half of it and a chord of four
/// at twice it, which the synthesis bank holds (its sections pass at most
/// ten times their input, inside `analog::LIMIT`).
///
/// Source: own choice.
const OSCILLATOR_PEAK: i32 = FULL_SCALE / 16;
/// The shift from an oscillator's wave, peaking at [`LEVEL`], to it.
const OSCILLATOR_SHIFT: u32 = LEVEL.trailing_zeros() - OSCILLATOR_PEAK.trailing_zeros();
const _: () = assert!(LEVEL >> OSCILLATOR_SHIFT == OSCILLATOR_PEAK && OSCILLATOR_PEAK.count_ones() == 1);

/// The noise generator's seed.
///
/// Source: own choice: any seed but the sibilance noise's, so the two are
/// not the same sequence.
const NOISE_SEED: u32 = 0x2545_F491;

/// One voice: its oscillators, its envelope's level (Q30), the trigger
/// count last seen, and the key and waveform it is set for.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Voice {
    oscillators: [Oscillator; OSCILLATORS],
    level: i32,
    triggers: u32,
    key: u8,
    waveform: u8,
}

impl Voice {
    fn new() -> Self {
        let mut oscillators = [Oscillator::new(), Oscillator::new()];
        for oscillator in &mut oscillators {
            oscillator.enable(waveform::SAWTOOTH);
        }
        Self { oscillators, level: 0, triggers: 0, key: 0, waveform: waveform::SAWTOOTH }
    }
}

/// The own carrier.
#[derive(Clone, Debug)]
pub struct Carrier {
    allocator: Allocator<VOICES>,
    voices: [Voice; VOICES],
    decimator: Decimator,
    noise: Noise,
    /// The waveform a voice takes when it next starts from rest.
    waveform: u8,
    /// The detune either way, in octaves Q24.
    detune: i32,
    /// The pitch bend, in octaves Q24.
    bend: i32,
    /// The pitches need setting again.
    retune: bool,
    noise_wanted: i32,
    noise_gain: VolumeGain,
}

impl Carrier {
    /// The carrier at rest: sawtooths, no detune, no bend, no noise.
    #[must_use]
    pub fn new() -> Self {
        Self {
            allocator: Allocator::new(Mode::Poly(Assign::Cyclic)),
            voices: core::array::from_fn(|_| Voice::new()),
            decimator: Decimator::sharp(),
            noise: Noise::new(NOISE_SEED),
            waveform: waveform::SAWTOOTH,
            detune: 0,
            bend: 0,
            retune: false,
            noise_wanted: 0,
            noise_gain: VolumeGain::at(0),
        }
    }

    /// A key goes down. Velocity is not heard: the modulator gives the
    /// dynamics (design section 7).
    pub fn key_down(&mut self, key: u8) {
        self.allocator.key_down(key, 0);
    }

    /// A key goes up.
    pub fn key_up(&mut self, key: u8) {
        self.allocator.key_up(key);
    }

    /// The sustain pedal (controller 64).
    pub fn sustain(&mut self, down: bool) {
        self.allocator.sustain(down);
    }

    /// Every key and the pedal up (controller 123).
    pub fn all_keys_up(&mut self) {
        self.allocator.all_keys_up();
    }

    /// The pitch bend, its 14-bit value (MIDI-91).
    pub fn bend(&mut self, value: u16) {
        let distance = i64::from(value).saturating_sub(i64::from(PITCH_BEND_CENTRE));
        let octaves = distance.saturating_mul(i64::from(BEND_OCTAVES)) >> BEND_HALF_BITS;
        self.bend = i32::try_from(octaves).unwrap_or(0);
        self.retune = true;
    }

    /// The waveform (controller 112): the pulse, a square, or the
    /// sawtooth. A voice takes it when it next starts from rest, so a
    /// sounding note does not lose its oscillators' edges in a click.
    pub const fn set_pulse(&mut self, pulse: bool) {
        self.waveform = if pulse { waveform::PULSE } else { waveform::SAWTOOTH };
    }

    /// The ensemble detune (controller 113): `value` of 127 is
    /// 30 cents either way (design section 8).
    pub fn set_detune(&mut self, value: u8) {
        let octaves = i64::from(value)
            .saturating_mul(DETUNE_MOST_CENTS)
            .saturating_mul(i64::from(OCTAVE))
            .checked_div(CONTROLLER_TOP.saturating_mul(CENTS_PER_OCTAVE))
            .unwrap_or(0);
        self.detune = i32::try_from(octaves).unwrap_or(0);
        self.retune = true;
    }

    /// The carrier's noise (controller 114), MIDI-82's square law: slewed
    /// once the vocoder sounds, standing at once before.
    pub fn set_noise(&mut self, value: u8, sounding: bool) {
        self.noise_wanted = wanted(value);
        if !sounding {
            self.noise_gain = VolumeGain::at(self.noise_wanted);
        }
    }

    /// Whether no voice sounds.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.allocator.sounding() == 0
    }

    /// Every voice silent at once, its oscillators and the decimator
    /// emptied: what the vocoder's empty memory (controller 120) asks.
    pub fn silence(&mut self) {
        self.allocator.all_keys_up();
        for (index, voice) in self.voices.iter_mut().enumerate() {
            voice.level = 0;
            self.allocator.finished(index);
        }
        self.decimator = Decimator::sharp();
    }

    /// The step of oscillator `which` of a voice at `key`.
    fn step(&self, key: u8, which: usize) -> u32 {
        let detune = if which == 0 { self.detune } else { self.detune.saturating_neg() };
        raise(A4_STEP, keys(A4.1, key).saturating_add(self.bend).saturating_add(detune))
    }

    /// Starts the voices newly triggered and sets the pitches that have
    /// changed.
    fn follow_keys(&mut self) {
        let retune = core::mem::take(&mut self.retune);
        for index in 0..VOICES {
            let Some(&state) = self.allocator.voices().get(index) else { continue };
            if state.stage == Stage::Rest {
                continue;
            }
            let steps = [self.step(state.key, 0), self.step(state.key, 1)];
            let waveform = self.waveform;
            let Some(voice) = self.voices.get_mut(index) else { continue };
            let triggered = voice.triggers != state.triggers;
            if !(triggered || retune || voice.key != state.key) {
                continue;
            }
            voice.triggers = state.triggers;
            voice.key = state.key;
            // A voice from rest starts its cycles afresh and takes the
            // waveform now chosen; a sounding one only changes pitch.
            let from_rest = triggered && voice.level == 0;
            if from_rest {
                voice.waveform = waveform;
            }
            for (oscillator, step) in voice.oscillators.iter_mut().zip(steps) {
                oscillator.set_step(step);
                if from_rest {
                    oscillator.enable(voice.waveform);
                    oscillator.restart();
                }
            }
        }
    }

    /// Adds the carrier to `out`, one output sample at a time; nothing,
    /// and no work, while no voice sounds.
    pub fn render(&mut self, out: &mut [i32]) {
        self.follow_keys();
        if self.is_silent() {
            return;
        }
        for place in out.iter_mut() {
            let mut halves = [0_i32; VOICE_SAMPLES];
            let noise = self.noise.tick() >> OSCILLATOR_SHIFT;
            let mut breath = 0_i32;
            for (index, voice) in self.voices.iter_mut().enumerate() {
                let Some(state) = self.allocator.voices().get(index) else { continue };
                if state.stage == Stage::Rest {
                    continue;
                }
                let gate = state.gate();
                for half in &mut halves {
                    voice.level = if gate {
                        voice.level.saturating_add(ATTACK_STEP).min(ENVELOPE_ONE)
                    } else {
                        voice.level.saturating_sub(RELEASE_STEP).max(0)
                    };
                    let shape = voice.waveform;
                    let sum = voice.oscillators.iter_mut().fold(0_i32, |sum, oscillator| {
                        let waves = oscillator.tick(None);
                        let wave = if shape == waveform::PULSE { waves.pulse } else { waves.sawtooth };
                        sum.saturating_add(wave >> OSCILLATOR_SHIFT)
                    });
                    *half = half.saturating_add(apply(sum, voice.level));
                }
                breath = breath.saturating_add(apply(noise, voice.level));
                if !gate && voice.level == 0 {
                    self.allocator.finished(index);
                }
            }
            let [earlier, later] = halves;
            let breath = amplify_toward_zero(breath, self.noise_gain.towards(self.noise_wanted));
            *place = place.saturating_add(self.decimator.process(earlier, later)).saturating_add(breath);
        }
    }

    /// The meter of the voice last started (RULE-31): its envelope's stage
    /// and level, and how many voices sound.
    #[must_use]
    pub fn meter(&self) -> Meter {
        let position = self.allocator.newest().and_then(|(index, gate)| {
            let level = self.voices.get(index)?.level;
            let stage = match (gate, level >= ENVELOPE_ONE) {
                (true, false) => MeterStage::Attack,
                (true, true) => MeterStage::Sustain,
                (false, _) => MeterStage::Release,
            };
            Some((stage, meter_level(level, ENVELOPE_ONE)))
        });
        Meter::of(position, self.allocator.sounding())
    }
}

impl Default for Carrier {
    fn default() -> Self {
        Self::new()
    }
}
