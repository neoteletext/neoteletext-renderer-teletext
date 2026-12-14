//! synth808's engine: the eleven circuits, the sources they share, the
//! mix, and its reader of channel messages.

use crate::analog::decimator::Decimator;
use crate::analog::filter::{ONE_Q28, StateVariable};
use crate::analog::fixed::{amplify, scale};
use crate::analog::oscillator::Noise;
use crate::analog::to_sample;
use crate::analog::volume::{self, VolumeGain};
use crate::midi::{DATA_MAX, KIND_MASK, Meter, MeterStage, controller, meter_level, status};

use super::bass::{self, BassDrum};
use super::clap::{self, HandClap};
use super::cymbal::{self, Cymbal};
use super::hats::{self, ClosedHat, OpenHat};
use super::law::{self, VOLT};
use super::metal::{Cowbell, CowbellSettings, Source};
use super::patch::{ACCENT_VELOCITY, CIRCUITS, Circuit, Drum, Patch, byte, drum_of_key, place};
use super::rim::{self, RimShot};
use super::snare::{self, Snare};
use super::tom::{self, Tom};

/// Messages kept while all sound off takes the sound out, to be taken
/// when it has gone.
///
/// Source: own choice, as synth303's and synthd's.
const DEFERRED: usize = 16;

/// The gain from the mix, in volts, to a sample, in Q28: a sample's
/// full scale is 58.7 V of mix, and the output's limiter's knee
/// ([`crate::output::LIMIT_KNEE`], 2.5 dB below full scale) 44 V.
///
/// Source: own choice, so that nothing reaches the limiter with every
/// circuit struck at once at full accent and every LEVEL full: the mix of
/// the eleven, at full accent and with every TONE, DECAY, SNAPPY and
/// TUNING at either end or the middle, peaks at 39.7 V at most (measured
/// at the voices' rate with the probe, the toms and rim shot and clap
/// struck, the congas, claves and maracas 29.5 V), and 44 V leaves a
/// tenth more for the noise's chance. The machine's own mixer is not
/// legible (specification open question 11), and each circuit enters it
/// at its own simulated output. A drum played alone is then far below
/// full scale: the unaccented bass drum peaks near -31 dBFS.
pub const OUTPUT_GAIN: i32 = (ONE_Q28 as i64 * 682 / 10_000) as i32;

/// The seed of the noise source.
///
/// Source: own choice: any word; one source for every voice, as the
/// instrument has one.
const NOISE_SEED: u32 = 0x0808_1980;

/// Where each circuit's output stands, for whoever measures the instrument
/// against its circuit: what [`synth808::probe`] gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Probe {
    /// Each circuit's output at the last sample of the voices' rate, in
    /// volts with 22 bits of fraction ([`law::VOLT`]), after its LEVEL
    /// knob, by [`Circuit::index`].
    pub outputs: [i32; CIRCUITS],
}

/// Every circuit's settings, worked out from the panel.
#[derive(Clone, Copy, Debug)]
struct Settings {
    bass: bass::Settings,
    snare: snare::Settings,
    toms: [tom::Settings; 3],
    rim: rim::Settings,
    clap: clap::Settings,
    cowbell: CowbellSettings,
    cymbal: cymbal::Settings,
    hats: hats::Settings,
}

impl Settings {
    fn new(patch: &Patch) -> Self {
        let knob = |place: usize| patch.knob(place);
        Self {
            bass: bass::Settings::new(knob(byte::BD_LEVEL), knob(byte::BD_TONE), knob(byte::BD_DECAY)),
            snare: snare::Settings::new(knob(byte::SD_LEVEL), knob(byte::SD_TONE), knob(byte::SD_SNAPPY)),
            toms: [
                tom::Settings::new(&tom::LOW, knob(byte::LT_LEVEL), knob(byte::LT_TUNING)),
                tom::Settings::new(&tom::MID, knob(byte::MT_LEVEL), knob(byte::MT_TUNING)),
                tom::Settings::new(&tom::HIGH, knob(byte::HT_LEVEL), knob(byte::HT_TUNING)),
            ],
            rim: rim::Settings::new(knob(byte::RS_LEVEL)),
            clap: clap::Settings::new(knob(byte::CP_LEVEL)),
            cowbell: CowbellSettings::new(knob(byte::CB_LEVEL)),
            cymbal: cymbal::Settings::new(knob(byte::CY_LEVEL), knob(byte::CY_TONE), knob(byte::CY_DECAY)),
            hats: hats::Settings::new(knob(byte::OH_LEVEL), knob(byte::OH_DECAY), knob(byte::CH_LEVEL)),
        }
    }
}

/// synth808.
///
/// It holds no reference and allocates nothing. Two instruments given the
/// same patch and messages and rendered in calls of any lengths give the
/// same samples.
#[derive(Clone, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub struct synth808 {
    patch: Patch,
    settings: Settings,
    bass: BassDrum,
    snare: Snare,
    toms: [Tom; 3],
    rim: RimShot,
    clap: HandClap,
    cowbell: Cowbell,
    cymbal: Cymbal,
    open_hat: OpenHat,
    closed_hat: ClosedHat,
    metal: Source,
    noise: Noise,
    /// The noise's value, and how many samples it has been held.
    white: i32,
    noise_held: u32,
    pink: StateVariable,
    wide: Decimator,
    decimator: Decimator,
    volume: u8,
    volume_gain: VolumeGain,
    /// While all sound off takes the sound out: its fade.
    cut: Option<VolumeGain>,
    deferred: [(u8, u8, u8); DEFERRED],
    deferred_count: usize,
    ignored: u64,
    probe: Probe,
    /// Which circuits sound, and each one's output's height, followed.
    active: [bool; CIRCUITS],
    heights: [i32; CIRCUITS],
    /// The circuit struck last.
    newest: Option<Circuit>,
}

impl Default for synth808 {
    fn default() -> Self {
        Self::new()
    }
}

/// The height a meter reads as full: 13 V, an op-amp's swing.
const METER_FULL_HEIGHT: i32 = law::RAIL;
/// How fast a followed height falls: 1/4096 of itself a sample, a time
/// constant of 43 ms.
///
/// Source: own choice: slower than the drums' cycles, quicker than their
/// decays.
const HEIGHT_FALL_SHIFT: u32 = 12;

impl synth808 {
    /// An instrument at rest with the default patch.
    #[must_use]
    pub fn new() -> Self {
        let mut pink = StateVariable::new();
        pink.set(law::step(law::PINK_CUTOFF_MILLIHERTZ), law::PINK_DAMPING);
        Self {
            patch: Patch::DEFAULT,
            settings: Settings::new(&Patch::DEFAULT),
            bass: BassDrum::new(),
            snare: Snare::new(),
            toms: [Tom::new(tom::LOW), Tom::new(tom::MID), Tom::new(tom::HIGH)],
            rim: RimShot::new(),
            clap: HandClap::new(),
            cowbell: Cowbell::new(),
            cymbal: Cymbal::new(),
            open_hat: OpenHat::new(),
            closed_hat: ClosedHat::new(),
            metal: Source::new(),
            noise: Noise::new(NOISE_SEED),
            white: 0,
            noise_held: 0,
            pink,
            wide: Decimator::wide(),
            decimator: Decimator::sharp(),
            volume: DATA_MAX,
            volume_gain: VolumeGain::full(),
            cut: None,
            deferred: [(0, 0, 0); DEFERRED],
            deferred_count: 0,
            ignored: 0,
            probe: Probe::default(),
            active: [false; CIRCUITS],
            heights: [0; CIRCUITS],
            newest: None,
        }
    }

    /// Empties every voice and the mix; the patch and the volume stay.
    pub fn reset(&mut self) {
        let (patch, volume) = (self.patch, self.volume);
        *self = Self::new();
        self.set_patch(&patch);
        self.volume = volume;
    }

    /// Sets the whole panel.
    pub fn set_patch(&mut self, patch: &Patch) {
        self.patch = *patch;
        self.settings = Settings::new(patch);
    }

    /// The panel as it stands.
    #[must_use]
    pub const fn patch(&self) -> &Patch {
        &self.patch
    }

    /// Controller 7's value.
    #[must_use]
    pub const fn volume(&self) -> u8 {
        self.volume
    }

    /// Each circuit's output at the last sample.
    #[must_use]
    pub const fn probe(&self) -> Probe {
        self.probe
    }

    /// How many messages [`synth808::event`] has ignored since the
    /// instrument was made or reset.
    #[must_use]
    pub const fn ignored_events(&self) -> u64 {
        self.ignored
    }

    /// How many circuits sound.
    #[must_use]
    pub fn sounding(&self) -> usize {
        self.active.iter().filter(|&&active| active).count()
    }

    /// The circuit struck last, while it sounds: decaying, at its
    /// output's followed height; with the count of circuits sounding.
    #[must_use]
    pub fn meter(&self) -> Meter {
        let position = self.newest.and_then(|circuit| {
            let index = circuit.index();
            if !self.active.get(index).copied().unwrap_or(false) {
                return None;
            }
            let height = self.heights.get(index).copied().unwrap_or(0);
            Some((MeterStage::Decay, meter_level(height, METER_FULL_HEIGHT)))
        });
        Meter::of(position, self.sounding())
    }

    /// Takes one MIDI 1.0 channel voice message. The instrument is one
    /// part and hears every channel alike.
    ///
    /// - Note on (0x9n) of a key of the drum map ([`drum_of_key`]) strikes
    ///   its drum, accented from a velocity of [`ACCENT_VELOCITY`]; a
    ///   switched drum sets its circuit's switch for the hit. A note off
    ///   (0x8n), and a note on of velocity 0, does nothing: the voices are
    ///   struck and die away by themselves. A note of another key is
    ///   ignored and counted.
    /// - Control change (0xBn) of a panel controller turns its knob;
    ///   volume, 7; all sound off, 120, which takes the sound out over
    ///   5.3 ms, then empties every voice, a message coming before then
    ///   being taken when the sound has gone. The sustain pedal, 64, reset
    ///   all controllers, 121, all notes off and the mode messages, 123 to
    ///   127, change nothing a voice has.
    /// - Pitch bend (0xEn) changes nothing: no voice has a pitch it moves.
    ///
    /// Anything else is ignored and counted ([`synth808::ignored_events`]).
    /// Nothing is an error.
    pub fn event(&mut self, status_byte: u8, data1: u8, data2: u8) {
        if self.cut.is_some() {
            if let Some(slot) = self.deferred.get_mut(self.deferred_count) {
                *slot = (status_byte, data1, data2);
                self.deferred_count = self.deferred_count.saturating_add(1);
                return;
            }
            self.cut();
        }
        if data1 > DATA_MAX || data2 > DATA_MAX {
            self.ignore();
            return;
        }
        match status_byte & KIND_MASK {
            status::NOTE_ON if data2 > 0 => match drum_of_key(data1) {
                Some(drum) => self.strike(drum, data2 >= ACCENT_VELOCITY),
                None => self.ignore(),
            },
            status::NOTE_OFF | status::NOTE_ON => {
                if drum_of_key(data1).is_none() {
                    self.ignore();
                }
            }
            status::CONTROL_CHANGE => self.control_change(data1, data2),
            status::PITCH_BEND => {}
            _ => self.ignore(),
        }
    }

    fn ignore(&mut self) {
        self.ignored = self.ignored.saturating_add(1);
    }

    fn control_change(&mut self, number: u8, value: u8) {
        match number {
            controller::VOLUME => self.volume = value,
            controller::ALL_SOUND_OFF => {
                if self.sounding() > 0 {
                    self.cut = Some(VolumeGain::full());
                } else {
                    self.cut();
                }
            }
            controller::SUSTAIN
            | controller::RESET_ALL_CONTROLLERS
            | controller::ALL_NOTES_OFF..=controller::POLY_ON => {}
            number => match place(number) {
                Some(place) => {
                    self.patch = self.patch.with(place, value);
                    self.settings = Settings::new(&self.patch);
                }
                None => self.ignore(),
            },
        }
    }

    /// Strikes `drum`, accented or not.
    pub fn strike(&mut self, drum: Drum, accented: bool) {
        let trigger = law::trigger_millivolts(accented, self.patch.knob(byte::ACCENT_LEVEL));
        let voicing = law::voicing_millivolts(trigger);
        let circuit = drum.circuit();
        let settings = self.settings;
        let tom = |index: usize| settings.toms.get(index).copied();
        match circuit {
            Circuit::BassDrum => self.bass.strike(trigger),
            Circuit::Snare => self.snare.strike(trigger, &settings.snare),
            Circuit::LowTom | Circuit::MidTom | Circuit::HighTom => {
                let index = circuit.index().saturating_sub(Circuit::LowTom.index());
                if let (Some(voice), Some(settings)) = (self.toms.get_mut(index), tom(index)) {
                    voice.strike(trigger, drum.switched(), &settings);
                }
            }
            Circuit::RimShot => self.rim.strike(trigger, drum.switched()),
            Circuit::HandClap => self.clap.strike(trigger, drum.switched()),
            Circuit::Cowbell => self.cowbell.strike(voicing),
            Circuit::Cymbal => self.cymbal.strike(voicing),
            Circuit::OpenHat => self.open_hat.strike(voicing),
            Circuit::ClosedHat => self.closed_hat.strike(voicing),
        }
        if let Some(active) = self.active.get_mut(circuit.index()) {
            *active = true;
        }
        self.newest = Some(circuit);
    }

    /// Every voice emptied, the fade ended and the messages that waited
    /// taken.
    fn cut(&mut self) {
        self.cut = None;
        self.bass.reset();
        self.snare.reset();
        for tom in &mut self.toms {
            tom.reset();
        }
        self.rim.reset();
        self.clap.reset();
        self.cowbell.reset();
        self.cymbal.reset();
        self.open_hat.reset();
        self.closed_hat.reset();
        self.active = [false; CIRCUITS];
        self.heights = [0; CIRCUITS];
        self.wide = Decimator::wide();
        self.decimator = Decimator::sharp();
        let (deferred, count) = (self.deferred, self.deferred_count);
        self.deferred_count = 0;
        for &(status_byte, data1, data2) in deferred.iter().take(count) {
            self.event(status_byte, data1, data2);
        }
    }

    /// Empties one circuit.
    fn empty(&mut self, circuit: Circuit) {
        match circuit {
            Circuit::BassDrum => self.bass.reset(),
            Circuit::Snare => self.snare.reset(),
            Circuit::LowTom | Circuit::MidTom | Circuit::HighTom => {
                let index = circuit.index().saturating_sub(Circuit::LowTom.index());
                if let Some(tom) = self.toms.get_mut(index) {
                    tom.reset();
                }
            }
            Circuit::RimShot => self.rim.reset(),
            Circuit::HandClap => self.clap.reset(),
            Circuit::Cowbell => self.cowbell.reset(),
            Circuit::Cymbal => self.cymbal.reset(),
            Circuit::OpenHat => self.open_hat.reset(),
            Circuit::ClosedHat => self.closed_hat.reset(),
        }
    }

    /// One sample of the voices' rate: the mix, in volts.
    fn sample(&mut self) -> i32 {
        // A new value of the noise every [`law::NOISE_HOLD`] samples.
        if self.noise_held == 0 {
            self.white = scale(self.noise.tick(), law::NOISE_SCALE);
        }
        self.noise_held = self.noise_held.wrapping_add(1) % law::NOISE_HOLD;
        let white = self.white;
        let pink = self.pink.tick(white).low;
        // The metal source runs whether or not a voice takes it.
        let metal = self.metal.tick();
        let settings = self.settings;
        let mut outputs = [0i32; CIRCUITS];
        let mut active = self.active;
        // Each circuit that sounds gives its sample, and is emptied when
        // it has died away.
        let mut run = |circuit: Circuit, tick: &mut dyn FnMut() -> (i32, bool)| {
            let index = circuit.index();
            if let (Some(on), Some(output)) = (active.get_mut(index), outputs.get_mut(index))
                && *on
            {
                let (value, idle) = tick();
                *output = value;
                *on = !idle;
            }
        };
        run(Circuit::BassDrum, &mut || (self.bass.tick(&settings.bass), self.bass.idle()));
        run(Circuit::Snare, &mut || (self.snare.tick(&settings.snare, white), self.snare.idle()));
        for (circuit, (tom, tom_settings)) in [Circuit::LowTom, Circuit::MidTom, Circuit::HighTom]
            .into_iter()
            .zip(self.toms.iter_mut().zip(&settings.toms))
        {
            run(circuit, &mut || (tom.tick(tom_settings, pink), tom.idle()));
        }
        run(Circuit::RimShot, &mut || (self.rim.tick(settings.rim), self.rim.idle()));
        run(Circuit::HandClap, &mut || (self.clap.tick(settings.clap, white), self.clap.idle()));
        run(Circuit::Cowbell, &mut || (self.cowbell.tick(settings.cowbell, &metal), self.cowbell.idle()));
        run(Circuit::Cymbal, &mut || (self.cymbal.tick(&settings.cymbal, &metal), self.cymbal.idle()));
        run(Circuit::ClosedHat, &mut || (self.closed_hat.tick(&settings.hats, &metal), self.closed_hat.idle()));
        let closed = self.closed_hat.envelope();
        run(Circuit::OpenHat, &mut || (self.open_hat.tick(&settings.hats, &metal, closed), self.open_hat.idle()));
        // A circuit that has died away starts again from rest.
        let before = self.active;
        for (circuit, (&was, &is)) in Circuit::ALL.into_iter().zip(before.iter().zip(&active)) {
            if was && !is {
                self.empty(circuit);
            }
        }
        self.active = active;
        let mut mix = 0i32;
        for ((height, output), &value) in self.heights.iter_mut().zip(&mut self.probe.outputs).zip(&outputs) {
            *output = value;
            let magnitude = value.saturating_abs();
            *height = if magnitude > *height { magnitude } else { height.saturating_sub(*height >> HEIGHT_FALL_SHIFT) };
            mix = mix.saturating_add(value);
        }
        mix
    }

    /// Renders the next `out.len()` samples: 16 bits, mono, 48,000 a
    /// second.
    pub fn render(&mut self, out: &mut [i16]) {
        let mut wanted = volume::wanted(self.volume);
        for sample in out {
            let mut voices = [self.sample(), self.sample(), self.sample(), self.sample()];
            if let Some(cut) = &mut self.cut {
                let gain = cut.towards(0);
                voices = voices.map(|value| amplify(value, gain));
                if gain == 0 {
                    self.cut();
                    wanted = volume::wanted(self.volume);
                }
            }
            let [first, second, third, fourth] = voices;
            let (earlier, later) = (self.wide.process(first, second), self.wide.process(third, fourth));
            let mixed = amplify(self.decimator.process(earlier, later), self.volume_gain.towards(wanted));
            *sample = to_sample(amplify(mixed, OUTPUT_GAIN));
        }
    }
}

const _: () = assert!(law::OVERSAMPLING.factor() == 4 && VOLT > 0);
