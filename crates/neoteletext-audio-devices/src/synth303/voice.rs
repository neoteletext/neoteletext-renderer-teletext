//! synth303's voice: the sound engine and its reader of channel messages.

use crate::analog::allocator::{Allocator, Mode, Priority, Stage as KeyStage, Trigger};
use crate::analog::decimator::Decimator;
use crate::analog::diode::{DiodeLadder, UNIT, steepen};
use crate::analog::envelope::{ENVELOPE_ONE, apply, time_constant};
use crate::analog::filter::{ONE_Q28, OnePole, saturate};
use crate::analog::fixed::{accumulate, amplify, mul_high, mul_high_unsigned, ratio, scale};
use crate::analog::oscillator::{Oscillator, waveform};
use crate::analog::volume::{self, VolumeGain};
use crate::analog::{LEVEL, frequency, to_sample};
use crate::midi::common::PEDAL_DOWN;
use crate::midi::{DATA_MAX, KIND_MASK, Meter, MeterStage, PITCH_BEND_CENTRE, controller, meter_level, status};

use super::law::{self, Accent, CONTROL_RATE, Decay, EnvelopeDepth, RATE, VOLT};
use super::patch::{self, PATCH_BYTES, Patch, Waveform};

/// Messages kept while all sound off takes the sound out, to be taken
/// when it has gone: more than come in the 5.3 ms that lasts but from a
/// stream that means to flood, whose next message ends the wait.
///
/// Source: own choice, as synthd's.
const DEFERRED: usize = 16;

/// The step of [`law::PITCH`] at the voice's rate: what the oscillator's
/// interval is raised from.
const PITCH_STEP: u32 = frequency(law::PITCH, RATE);
/// Bits of a coefficient of the envelopes and the slide.
const COEFFICIENT_BITS: u32 = 31;
/// The share of the amplifier's output that is a sample, in Q28. One
/// sawtooth through the open filter, with no resonance, at the volume
/// envelope's peak, then stands near [`crate::REFERENCE_LEVEL_TENTHS`].
///
/// Source: own choice: the gain at which the reference note stands at
/// [`crate::REFERENCE_LEVEL_TENTHS`] (`tests/levels.rs`, and
/// `examples/synth303_demo.rs` prints it): the A of 220 Hz, key 57, held
/// below the accent with CUT OFF FREQ full, RESONANCE and ENV MOD at
/// nothing and VOLUME full, over its first second, the volume envelope
/// falling after it. With the gain of 2445 ten-thousandths that the A an
/// octave lower was first set by, the reference note stood 1.3 dB under
/// the level: the open filter with no resonance passes less of the
/// higher note.
pub const OUTPUT_GAIN: i32 = (ONE_Q28 as i64 * 2835 / 10000) as i32;

/// The right shift from a control's whole range to the most of it that a
/// sample of output moves it: the whole in 1,024 samples, 21 ms.
///
/// Source: own choice, as synthd's filter knobs: a knob is under a hand,
/// which passes every place between two, and a control change that set it
/// in no time would step a sounding note.
const POT_SLEW_SHIFT: u32 = 10;
/// The span of the ladder's rate the CUT OFF FREQ knob is taken to cross
/// in those samples, in thousandths of a hertz.
///
/// Source: own choice: 16 kHz, eleven times the knob's own range, which it
/// so crosses in 2 ms: the knob's law is an exponential, and most of its
/// range in hertz is its last part.
const CUTOFF_SLEW_SPAN: u32 = 16_000_000;
/// The most a sample moves the cutoff's step, the envelope's depth and
/// rest, the resonance and the volume.
const CUTOFF_SLEW: i32 = (frequency(CUTOFF_SLEW_SPAN, RATE) >> POT_SLEW_SHIFT).cast_signed();
/// See [`CUTOFF_SLEW`]: ENV MOD's depth is below four octaves, and its
/// rest below two.
const DEPTH_SLEW: i32 = (4 * law::OCTAVE) >> POT_SLEW_SHIFT;
/// See [`CUTOFF_SLEW`]: the resonance is below 32 in its fixed point.
const RESONANCE_SLEW: i32 = i32::MAX >> POT_SLEW_SHIFT;
/// See [`CUTOFF_SLEW`].
const VOLUME_SLEW: i32 = i32::MAX >> POT_SLEW_SHIFT;

/// The main envelope's peak in [`VOLT`]s.
const ENVELOPE_PEAK: i32 = ((law::ENVELOPE_PEAK as i128 * VOLT as i128) / 1_000_000) as i32;
/// The junctions the amplifier's accent branch ends in, in [`VOLT`]s.
const BRANCH_DROP: i32 = ((law::ACCENT_BRANCH_DROP as i128 * VOLT as i128) / 1_000_000) as i32;
/// The most the amplifier's gain may be, in Q28: short of the eight the
/// fixed point holds. An accent at its fullest asks for 3.6.
const GAIN_LIMIT: i32 = 7 * ONE_Q28;
/// The amplifier's gain below which a note whose gate is off has ended:
/// 90 dB below the volume envelope's peak.
///
/// Source: own choice: below a 16-bit sample's last bit.
const SILENT_GAIN: i32 = ONE_Q28 >> 15;

/// A control's place a sample on: `most` nearer to `wanted` than `now`,
/// or `wanted` itself once it is that near.
#[inline]
const fn approach(now: i32, wanted: i32, most: i32) -> i32 {
    let distance = wanted.saturating_sub(now);
    let step = if distance > most {
        most
    } else if distance < most.saturating_neg() {
        most.saturating_neg()
    } else {
        distance
    };
    now.saturating_add(step)
}

/// What the knobs that set the filter and the level come to, where a
/// patch puts them or where they stand on their way there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Pots {
    /// The ladder's cutoff with no envelope, as a frequency step.
    cutoff: i32,
    /// ENV MOD: octaves for the whole envelope, and at rest.
    depth: i32,
    rest: i32,
    /// RESONANCE, as the gain around the loop in the ladder's Q26.
    resonance: i32,
    /// VOLUME, in Q31.
    volume: i32,
}

impl Pots {
    #[inline]
    const fn approach(&mut self, wanted: &Self) {
        self.cutoff = approach(self.cutoff, wanted.cutoff, CUTOFF_SLEW);
        self.depth = approach(self.depth, wanted.depth, DEPTH_SLEW);
        self.rest = approach(self.rest, wanted.rest, DEPTH_SLEW);
        self.resonance = approach(self.resonance, wanted.resonance, RESONANCE_SLEW);
        self.volume = approach(self.volume, wanted.volume, VOLUME_SLEW);
    }
}

/// What a patch asks of the voice, worked out once when it is set.
#[derive(Clone, Copy, Debug)]
struct Settings {
    tuning: i32,
    square: bool,
    decay: Decay,
    /// The decay of an accented note: DECAY at nothing, whatever the knob
    /// (specification, section 6, "Accented notes").
    accented_decay: Decay,
    accent: Accent,
    pots: Pots,
}

impl Settings {
    fn new(patch: Patch) -> Self {
        let resonance = law::rotation(patch.resonance);
        let EnvelopeDepth { depth, rest } = law::envelope_depth(law::rotation(patch.env_mod));
        Self {
            tuning: law::tuning(patch.tuning),
            square: patch.waveform == Waveform::Square,
            decay: law::decay_of(law::rotation(patch.decay)),
            accented_decay: law::decay(law::DECAY_TIMES.0),
            accent: law::accent(law::rotation(patch.accent), resonance),
            pots: Pots {
                cutoff: law::cutoff_step(law::rotation(patch.cutoff)).min(law::KNOB_FULL_STEP).cast_signed(),
                depth,
                rest,
                resonance: law::resonance(resonance),
                volume: law::volume(law::rotation(patch.volume)),
            },
        }
    }
}

/// The main envelope: a capacitor charged by each gate's edge and
/// discharged through DECAY, whatever the gate does afterwards
/// (specification, section 6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct MainEnvelope {
    /// The level, in Q30 of the peak, and what it holds below a unit.
    level: i32,
    fraction: u32,
    /// Samples of charging left.
    charging: u32,
}

impl MainEnvelope {
    const fn new() -> Self {
        Self { level: 0, fraction: 0, charging: 0 }
    }

    const fn trigger(&mut self) {
        self.charging = law::samples(law::ATTACK_TIME);
    }

    /// One sample of [`CONTROL_RATE`]: moves on, and gives the level.
    #[inline]
    fn tick(&mut self, decay: Decay) -> i32 {
        if self.charging > 0 {
            self.charging = self.charging.saturating_sub(1);
            let distance = law::ATTACK_TARGET.wrapping_sub(self.level);
            let moved = accumulate(distance, ATTACK, COEFFICIENT_BITS, &mut self.fraction);
            self.level = self.level.wrapping_add(moved).clamp(0, ENVELOPE_ONE);
        } else if self.level > 0 {
            // dx = -x × x / (x + tail) × rate: the tail's slowing as a
            // quotient with no division.
            let level = self.level.cast_unsigned();
            let slowed = ratio(level, level.wrapping_add(decay.tail.cast_unsigned()));
            let falling = mul_high_unsigned(level, slowed).cast_signed();
            let lost = accumulate(falling, decay.rate, COEFFICIENT_BITS, &mut self.fraction);
            self.level = self.level.wrapping_sub(lost).clamp(0, ENVELOPE_ONE);
        }
        self.level
    }
}

/// The main envelope's charging, as the share of the way it goes each
/// sample of [`CONTROL_RATE`].
const ATTACK: i32 = time_constant(law::ATTACK_TIME_CONSTANT, CONTROL_RATE);
/// The slide's lag, likewise.
const SLIDE: i32 = time_constant(law::SLIDE, CONTROL_RATE);
/// The volume envelope's fall, likewise.
const VOLUME_DECAY: i32 = time_constant(law::VOLUME_DECAY, CONTROL_RATE);
/// The accent's softening on its way to the amplifier, likewise.
const BRANCH: i32 = time_constant(law::ACCENT_BRANCH_TIME, CONTROL_RATE);
/// The square wave's top, falling, as the share it loses each sample of
/// the voice.
const DROOP: i32 = time_constant(law::SQUARE_DROOP, RATE);
/// What the volume envelope's rise and its last fall move each sample.
const VOLUME_RISE: i32 = ENVELOPE_ONE / law::samples(law::VOLUME_ATTACK).cast_signed();
/// See [`VOLUME_RISE`].
const VOLUME_FALL: i32 = ENVELOPE_ONE / law::samples(law::VOLUME_RELEASE).cast_signed();

/// Where the volume envelope is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum VolumeStage {
    /// No note.
    Idle,
    /// The gate is on and the note has not started: samples left.
    Delay(u32),
    /// The note rises.
    Attack,
    /// The gate is on.
    On,
    /// The gate is off and the note still stands: samples left.
    Hold(u32),
    /// The note falls.
    Release,
}

/// The volume envelope: the current into the amplifier's control input,
/// which each gate starts at its peak and which falls while the gate is
/// on; and the gate's own slow edges, which start and end the note
/// (specification, sections 2 and 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct VolumeEnvelope {
    stage: VolumeStage,
    /// What the gate's edges let through, in Q30.
    gate: i32,
    /// The capacitor's share of its fall still to go, in Q30, and what it
    /// holds below a unit.
    charge: i32,
    fraction: u32,
}

impl VolumeEnvelope {
    const fn new() -> Self {
        Self { stage: VolumeStage::Idle, gate: 0, charge: 0, fraction: 0 }
    }

    /// The gate rises: the capacitor is discharged, and the note starts
    /// after the delay; a note still sounding rises from where it is.
    const fn gate_on(&mut self) {
        self.charge = ENVELOPE_ONE;
        self.fraction = 0;
        self.stage =
            if self.gate > 0 { VolumeStage::Attack } else { VolumeStage::Delay(law::samples(law::VOLUME_DELAY)) };
    }

    /// The gate falls.
    const fn gate_off(&mut self) {
        self.stage = match self.stage {
            VolumeStage::Idle | VolumeStage::Delay(_) => VolumeStage::Idle,
            VolumeStage::Attack | VolumeStage::On => VolumeStage::Hold(law::samples(law::VOLUME_HOLD)),
            VolumeStage::Hold(_) | VolumeStage::Release => self.stage,
        };
    }

    const fn idle(&self) -> bool {
        matches!(self.stage, VolumeStage::Idle)
    }

    /// The level as it stands, in Q30 of the peak.
    #[inline]
    const fn level(&self) -> i32 {
        // (1 + floor) × charge - floor, stopped at nothing.
        let current = self.charge.wrapping_add(apply(self.charge, law::VOLUME_FLOOR)).wrapping_sub(law::VOLUME_FLOOR);
        apply(if current < 0 { 0 } else { current }, self.gate)
    }

    /// One sample of [`CONTROL_RATE`]: moves on, and gives the level.
    #[inline]
    const fn tick(&mut self) -> i32 {
        match self.stage {
            VolumeStage::Idle => return 0,
            VolumeStage::Delay(left) => {
                self.stage = if left <= 1 { VolumeStage::Attack } else { VolumeStage::Delay(left.wrapping_sub(1)) };
            }
            VolumeStage::Attack => {
                self.gate = self.gate.saturating_add(VOLUME_RISE);
                if self.gate >= ENVELOPE_ONE {
                    self.gate = ENVELOPE_ONE;
                    self.stage = VolumeStage::On;
                }
            }
            VolumeStage::On => {}
            VolumeStage::Hold(left) => {
                self.stage = if left <= 1 { VolumeStage::Release } else { VolumeStage::Hold(left.wrapping_sub(1)) };
            }
            VolumeStage::Release => {
                self.gate = self.gate.saturating_sub(VOLUME_FALL);
                if self.gate <= 0 {
                    self.gate = 0;
                    self.stage = VolumeStage::Idle;
                }
            }
        }
        // The capacitor charges only while the gate is on.
        if matches!(self.stage, VolumeStage::Delay(_) | VolumeStage::Attack | VolumeStage::On) {
            let lost = accumulate(self.charge, VOLUME_DECAY, COEFFICIENT_BITS, &mut self.fraction);
            self.charge = self.charge.wrapping_sub(lost);
        }
        self.level()
    }

    /// The envelope's position as the meter reads it.
    fn meter(&self) -> (MeterStage, u8) {
        let stage = match self.stage {
            VolumeStage::Idle => return (MeterStage::Idle, 0),
            VolumeStage::Delay(_) | VolumeStage::Attack => MeterStage::Attack,
            VolumeStage::On => MeterStage::Decay,
            VolumeStage::Hold(_) | VolumeStage::Release => MeterStage::Release,
        };
        (stage, meter_level(self.level(), ENVELOPE_ONE))
    }
}

/// The accent's network: the sweep's capacitor and what reaches the
/// amplifier (specification, section 7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Sweep {
    /// The capacitor's voltage above the control node, in [`VOLT`]s, and
    /// what it holds below a unit, charging and draining.
    capacitor: i32,
    charged: u32,
    drained: u32,
    /// The amplifier's extra gain, in Q28, and what it holds below a
    /// unit.
    loudness: i32,
    softened: u32,
}

impl Sweep {
    const fn new() -> Self {
        Self { capacitor: 0, charged: 0, drained: 0, loudness: 0, softened: 0 }
    }

    /// One sample of [`CONTROL_RATE`], for the envelope's level in Q30
    /// and whether the note is accented: gives the octaves the sweep adds
    /// to the cutoff.
    #[inline]
    fn tick(&mut self, network: &Accent, envelope: i32, accented: bool) -> i32 {
        let idle = scale(self.capacitor, network.idle_share);
        let wiper = scale(apply(ENVELOPE_PEAK, envelope), network.wiper_share).wrapping_add(network.wiper_offset);
        let source = wiper.wrapping_sub(network.source_drop);
        let above = if accented && source > idle {
            // The diode conducts: the capacitor is charged from the
            // source and drained to the control node together.
            let gained = accumulate(source.wrapping_sub(self.capacitor), network.charge, 31, &mut self.charged);
            let lost = accumulate(self.capacitor, network.drain, 31, &mut self.drained);
            let above =
                scale(source, network.source_share).wrapping_add(scale(self.capacitor, network.capacitor_share));
            self.capacitor = self.capacitor.wrapping_add(gained).wrapping_sub(lost);
            above
        } else {
            let lost = accumulate(self.capacitor, network.idle_drain, 31, &mut self.drained);
            self.capacitor = self.capacitor.wrapping_sub(lost);
            idle
        };
        self.capacitor = self.capacitor.max(0);
        // The amplifier's branch, through its capacitor.
        let over = if accented { wiper.wrapping_sub(BRANCH_DROP).max(0) } else { 0 };
        let wanted = (mul_high(over, network.loudness) << 8).clamp(0, GAIN_LIMIT);
        let moved = accumulate(wanted.wrapping_sub(self.loudness), BRANCH, COEFFICIENT_BITS, &mut self.softened);
        self.loudness = self.loudness.wrapping_add(moved);
        // Volts times octaves a volt, both in Q24.
        mul_high(above.max(0), law::SWEEP_OCTAVES) << 8
    }
}

/// Where the voice's control circuits stand, for whoever measures the
/// instrument against its circuit: what [`synth303::probe`] gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Probe {
    /// The main envelope, in Q30 of its peak.
    pub envelope: i32,
    /// What ENV MOD's share of the envelope and the accent's sweep add to
    /// the cutoff, in octaves with 24 bits of fraction, against the
    /// envelope at rest with ENV MOD at nothing.
    pub octaves: i32,
    /// The accent's sweep alone, likewise.
    pub sweep: i32,
    /// The ladder's cutoff, the rate of its upper stages, as a frequency
    /// step at four times the output rate.
    pub cutoff: u32,
    /// The gain around the resonance loop at that cutoff, as a slope of
    /// the ladder block, Q26 ([`law::loop_gain`]).
    pub resonance: i32,
    /// The amplifier's gain, in Q28 of the volume envelope's peak.
    pub gain: i32,
    /// The oscillator's pitch, in octaves from key 45 with 24 bits of
    /// fraction, with the slide, the bend, TUNING and the tracking.
    pub pitch: i32,
}

/// What a sample of output works out for the voice's samples within it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Control {
    /// The share of a cycle for which the square wave is low, as the
    /// oscillator's width, and the square wave's height.
    low: u32,
    height: i32,
    /// The amplifier's gain, in Q28.
    gain: i32,
    /// The gain around the resonance loop at the cutoff as it stands, in
    /// the ladder's Q26.
    resonance: i32,
}

/// synth303.
///
/// It holds no reference and allocates nothing. Two instruments given
/// the same patch and messages and rendered in calls of any lengths give
/// the same samples.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one thing that is on or off: the gate, the accent, the slide, its switch and the pedal"
)]
#[derive(Clone, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub struct synth303 {
    patch: Patch,
    settings: Settings,
    /// The knobs as they stand, on their way to where the patch has them.
    pots: Pots,
    /// The panel moved since the voice last took it, and whether the
    /// knobs go there at once: no note was sounding when it first moved.
    pending: Option<bool>,
    allocator: Allocator<1>,
    /// The trigger count and the key the voice last acted on.
    triggers: u32,
    key: u8,
    /// Whether the gate is on, the note accented, and the pitch sliding.
    gate: bool,
    accented: bool,
    sliding: bool,
    /// The slide switch (controller 65).
    slide: bool,
    oscillator: Oscillator,
    /// The oscillator's phase a sample ago, and the square wave's top as
    /// it has fallen in this cycle, in Q30.
    phase: u32,
    top: i32,
    top_fraction: u32,
    coupling: OnePole,
    ladder: DiodeLadder,
    /// The resonance path's coupling capacitors, and the share of a
    /// signal that passes all three within a sample, in Q31.
    path: [OnePole; 3],
    passed: i32,
    envelope: MainEnvelope,
    volume_envelope: VolumeEnvelope,
    sweep: Sweep,
    control: Control,
    probe: Probe,
    /// The key's pitch, and the pitch as the slide has brought it, in
    /// octaves from [`law::PITCH_KEY`]; what the slide holds below a
    /// unit.
    target: i32,
    pitch: i32,
    pitch_fraction: u32,
    /// The pitch bend, in octaves, from its 14-bit value and its range.
    bend: i32,
    bend_value: u16,
    bend_range: i32,
    volume: u8,
    pedal: bool,
    /// The volume controller's gain as it stands, in Q28.
    volume_gain: VolumeGain,
    /// All sound off has come and the sound is on its way out.
    cut: Option<VolumeGain>,
    deferred: [(u8, u8, u8); DEFERRED],
    deferred_count: usize,
    wide: Decimator,
    decimator: Decimator,
    ignored: u64,
}

impl Default for synth303 {
    fn default() -> Self {
        Self::new()
    }
}

impl synth303 {
    /// An instrument at rest playing [`Patch::DEFAULT`].
    #[must_use]
    pub fn new() -> Self {
        let settings = Settings::new(Patch::DEFAULT);
        let mut coupling = OnePole::new();
        coupling.set_cutoff(frequency(law::INPUT_CORNER, RATE));
        let mut ladder = DiodeLadder::new();
        ladder.set_bottom(law::BOTTOM_RATIO);
        ladder.set_reader(frequency(law::READER_LOAD_CORNER, RATE), frequency(law::READER_COUPLING_CORNER, RATE));
        let path = law::FEEDBACK_CORNERS.map(|corner| {
            let mut capacitor = OnePole::new();
            capacitor.set_cutoff(frequency(corner, RATE));
            capacitor
        });
        // What the three pass of a unit, at rest, is the share they pass.
        let through = path.iter().fold(UNIT, |signal, capacitor| capacitor.peek_high_pass(signal));
        let passed = (i64::from(through) << 31)
            .checked_div(i64::from(UNIT))
            .map_or(i32::MAX, |share| i32::try_from(share).unwrap_or(i32::MAX));
        let mut oscillator = Oscillator::new();
        oscillator.enable(waveform::SAWTOOTH);
        let mut synth = Self {
            patch: Patch::DEFAULT,
            settings,
            pots: settings.pots,
            pending: None,
            // The newest key sounds, and a key that goes down while
            // another is held slides to it without a new gate.
            allocator: Allocator::new(Mode::Mono(Priority::Last, Trigger::Single)),
            triggers: 0,
            key: law::PITCH_KEY,
            gate: false,
            accented: false,
            sliding: false,
            slide: false,
            oscillator,
            phase: 0,
            top: ENVELOPE_ONE,
            top_fraction: 0,
            coupling,
            ladder,
            path,
            passed,
            envelope: MainEnvelope::new(),
            volume_envelope: VolumeEnvelope::new(),
            sweep: Sweep::new(),
            control: Control { low: 0, height: 0, gain: 0, resonance: 0 },
            probe: Probe { envelope: 0, octaves: 0, sweep: 0, cutoff: 0, resonance: 0, gain: 0, pitch: 0 },
            target: 0,
            pitch: 0,
            pitch_fraction: 0,
            bend: 0,
            bend_value: PITCH_BEND_CENTRE,
            bend_range: law::cents(i32::from(law::BEND_CENTS)),
            volume: DATA_MAX,
            pedal: false,
            volume_gain: VolumeGain::full(),
            cut: None,
            deferred: [(0, 0, 0); DEFERRED],
            deferred_count: 0,
            wide: Decimator::wide(),
            decimator: Decimator::sharp(),
            ignored: 0,
        };
        synth.apply_patch();
        synth
    }

    /// Puts the instrument back as [`synth303::new`] made it, but for the
    /// patch, which it keeps.
    pub fn reset(&mut self) {
        let patch = self.patch;
        *self = Self::new();
        self.set_patch(&patch);
    }

    /// Gives the instrument a patch, which it copies, each knob held to
    /// 127. It takes effect on a sounding note too, as moving the panel
    /// does: the switch at once, and the knobs of the filter and the
    /// volume over 21 thousandths of a second at the most. With no note
    /// sounding, all of it is there at once.
    pub fn set_patch(&mut self, patch: &Patch) {
        let patch = Patch::from_bytes(&patch.to_bytes()).unwrap_or(Patch::DEFAULT);
        if patch != self.patch {
            self.patch = patch;
            self.moved();
        }
    }

    /// The patch being played.
    #[must_use]
    pub const fn patch(&self) -> &Patch {
        &self.patch
    }

    /// The pitch bend's 14-bit value, centre 8,192.
    #[must_use]
    pub const fn pitch_bend(&self) -> u16 {
        self.bend_value
    }

    /// Whether the sustain pedal is down.
    #[must_use]
    pub const fn pedal(&self) -> bool {
        self.pedal
    }

    /// Whether the slide switch, controller 65, is on.
    #[must_use]
    pub const fn slide(&self) -> bool {
        self.slide
    }

    /// Controller 7's value.
    #[must_use]
    pub const fn volume(&self) -> u8 {
        self.volume
    }

    /// Where the control circuits stood at the last sample rendered.
    #[must_use]
    pub const fn probe(&self) -> Probe {
        self.probe
    }

    /// The panel moved: the voice takes it before its next sample.
    fn moved(&mut self) {
        if self.pending.is_none() {
            self.pending = Some(!self.sounding());
        }
    }

    /// The voice takes the panel moved since it last did.
    fn take_panel(&mut self) {
        if let Some(at_once) = self.pending.take() {
            self.apply_patch();
            if at_once {
                self.pots = self.settings.pots;
            }
        }
    }

    fn apply_patch(&mut self) {
        self.settings = Settings::new(self.patch);
        self.oscillator.enable(if self.settings.square { waveform::PULSE } else { waveform::SAWTOOTH });
    }

    /// Sets the pitch bend's range at either end, in cents, held to
    /// [`law::MOST_BEND_CENTS`]; the bend where it stands moves by the
    /// new range.
    pub fn set_bend_range_cents(&mut self, cents: u16) {
        self.bend_range = law::cents(i32::from(cents.min(law::MOST_BEND_CENTS)));
        self.bend_from_value();
    }

    /// The bend in octaves: `(value − 8,192) ÷ 8,192` of the range.
    fn bend_from_value(&mut self) {
        let centre = i64::from(PITCH_BEND_CENTRE);
        let offset = i64::from(self.bend_value).saturating_sub(centre);
        let bend = i64::from(self.bend_range).saturating_mul(offset).checked_div(centre).unwrap_or(0);
        self.bend = i32::try_from(bend).unwrap_or(0);
    }

    /// How many messages [`synth303::event`] has ignored since the
    /// instrument was made or reset.
    #[must_use]
    pub const fn ignored_events(&self) -> u64 {
        self.ignored
    }

    /// Whether a note is sounding: a key is held, or the note of a
    /// released one has not yet ended.
    #[must_use]
    pub fn sounding(&self) -> bool {
        self.allocator.sounding() > 0
    }

    /// The volume envelope's position while the voice is not at rest, and
    /// whether it is, as a count of 0 or 1.
    #[must_use]
    pub fn meter(&self) -> Meter {
        let position = self.allocator.newest().map(|(_, gate)| Meter::keyed(self.volume_envelope.meter(), gate));
        Meter::of(position, self.allocator.sounding())
    }

    /// Takes one MIDI 1.0 channel voice message. The instrument is one
    /// part and hears every channel alike.
    ///
    /// - Note off (0x8n), and note on (0x9n) with a velocity of 0; note
    ///   on, which is accented from a velocity of
    ///   [`law::ACCENT_VELOCITY`]. Key 45 sounds 110 Hz with TUNING at
    ///   its centre, and every key its MIDI pitch. The newest key held
    ///   sounds. A key that goes down with none held starts a note: the
    ///   gate, both envelopes, and the pitch at once (or sliding, with
    ///   the slide switch on). A key that goes down while another is held
    ///   slides: the pitch moves to it with the slide's lag, the gate
    ///   stays on and no envelope starts again, and the accent is the new
    ///   key's.
    /// - Control change (0xBn) of a panel controller
    ///   ([`patch::CONTROLLERS`]); the slide switch, 65, on from 64;
    ///   volume, 7; the sustain pedal, 64; all sound off, 120, which
    ///   takes the sound out over 5.3 ms, then empties the voice, a
    ///   message coming before then being taken when the sound has gone;
    ///   reset all controllers, 121, which centres the bend, lifts the
    ///   pedal and turns the slide switch off; all notes off and the mode
    ///   messages, 123 to 127.
    /// - Pitch bend (0xEn), 14 bits, `data1` the low seven, at the range
    ///   of [`synth303::set_bend_range_cents`].
    ///
    /// Anything else is ignored and counted
    /// ([`synth303::ignored_events`]). Nothing is an error. Registered
    /// parameter numbers and program changes are the player's front
    /// end's ([`super::midi::Midi`]).
    pub fn event(&mut self, status: u8, data1: u8, data2: u8) {
        // While all sound off takes the sound out, a message waits for
        // it to have gone; with no room to wait, the sound is cut now.
        if self.cut.is_some() {
            if let Some(slot) = self.deferred.get_mut(self.deferred_count) {
                *slot = (status, data1, data2);
                self.deferred_count = self.deferred_count.saturating_add(1);
                return;
            }
            self.cut();
        }
        if data1 > DATA_MAX || data2 > DATA_MAX {
            self.ignore();
            return;
        }
        match status & KIND_MASK {
            status::NOTE_OFF => self.allocator.key_up(data1),
            status::NOTE_ON if data2 == 0 => self.allocator.key_up(data1),
            status::NOTE_ON => self.allocator.key_down(data1, data2),
            status::CONTROL_CHANGE => self.control_change(data1, data2),
            status::PITCH_BEND => {
                self.bend_value = u16::from(data2) << 7 | u16::from(data1);
                self.bend_from_value();
            }
            _ => self.ignore(),
        }
        self.keys();
    }

    fn ignore(&mut self) {
        self.ignored = self.ignored.saturating_add(1);
    }

    fn control_change(&mut self, number: u8, value: u8) {
        match number {
            controller::VOLUME => self.volume = value,
            controller::SUSTAIN => {
                self.pedal = value >= PEDAL_DOWN;
                self.allocator.sustain(self.pedal);
            }
            patch::SLIDE_CONTROLLER => self.slide = value >= patch::SWITCH_ON,
            // The sound goes out over the 5.3 ms a volume's gain takes,
            // and the note is cut when it has gone.
            controller::ALL_SOUND_OFF => {
                if self.sounding() {
                    self.cut = Some(VolumeGain::full());
                } else {
                    self.cut();
                }
            }
            // RP-015 (MIDI-84): the bend to rest, the pedal up, and the
            // slide switch, which is the portamento switch, off. Volume,
            // the panel and the bend range stay.
            controller::RESET_ALL_CONTROLLERS => {
                self.bend_value = PITCH_BEND_CENTRE;
                self.bend_from_value();
                self.pedal = false;
                self.allocator.sustain(false);
                self.slide = false;
            }
            // The mode messages are all notes off and nothing more
            // (MIDI-89): as a note off for every key held, the pedal
            // still holding the note. The keys that do not sound go
            // first, so that the note is not handed to one of them on its
            // way out.
            controller::ALL_NOTES_OFF..=controller::POLY_ON => {
                let sounding = self.allocator.voices().first().map(|voice| voice.key);
                for key in (0..=DATA_MAX).filter(|&key| Some(key) != sounding) {
                    self.allocator.key_up(key);
                }
                if let Some(key) = sounding {
                    self.allocator.key_up(key);
                }
            }
            _ => match patch::place(number) {
                Some(place) => {
                    let mut bytes = self.patch.to_bytes();
                    if let Some(byte) = bytes.get_mut(place) {
                        *byte = patch::controlled(place, value);
                    }
                    self.set_patch(&Patch::from_bytes(&bytes).unwrap_or(self.patch));
                }
                None => self.ignore(),
            },
        }
    }

    /// Empties the voice at once: what all sound off comes to.
    fn cut(&mut self) {
        self.cut = None;
        self.pending = None;
        self.allocator.all_keys_up();
        self.allocator.finished(0);
        self.gate = false;
        self.accented = false;
        self.sliding = false;
        self.envelope = MainEnvelope::new();
        self.volume_envelope = VolumeEnvelope::new();
        self.sweep = Sweep::new();
        self.apply_patch();
        self.pots = self.settings.pots;
        self.ladder.reset();
        self.coupling.reset();
        for capacitor in &mut self.path {
            capacitor.reset();
        }
        // The allocator lets go of the pedal with the keys; the pedal
        // has not moved, and is given back.
        self.allocator.sustain(self.pedal);
        self.take_deferred();
    }

    /// Takes the messages that waited for the sound to go, in order.
    fn take_deferred(&mut self) {
        let (deferred, count) = (self.deferred, self.deferred_count);
        self.deferred_count = 0;
        for &(status, data1, data2) in deferred.iter().take(count) {
            self.event(status, data1, data2);
        }
    }

    /// Releases the note, held by a key or by the pedal, and lifts the
    /// pedal: for when the input stops and no note off will come.
    pub fn release_all(&mut self) {
        self.pedal = false;
        self.allocator.all_keys_up();
        self.keys();
    }

    /// The gate, the envelopes and the pitch take what the keys ask.
    fn keys(&mut self) {
        let Some(&key) = self.allocator.voices().first() else {
            return;
        };
        if key.stage != KeyStage::Rest {
            // The pitch converter holds its voltage after the key is up.
            self.target = law::keys(law::PITCH_KEY, key.key);
        }
        if key.triggers != self.triggers {
            // A new gate: both envelopes, and the accent's switches for
            // the whole note (specification, section 14 item 6).
            self.triggers = key.triggers;
            self.key = key.key;
            self.gate = true;
            self.accented = key.velocity >= law::ACCENT_VELOCITY;
            self.sliding = self.slide;
            self.envelope.trigger();
            self.volume_envelope.gate_on();
        } else if key.gate() && key.key != self.key {
            // Another key with the gate still on: the slide.
            self.key = key.key;
            self.accented = key.velocity >= law::ACCENT_VELOCITY;
            self.sliding = true;
        }
        if !key.gate() && self.gate {
            self.gate = false;
            self.volume_envelope.gate_off();
        }
    }

    /// What one sample of output asks of the envelopes, the accent and
    /// the laws.
    #[inline]
    fn control(&mut self) {
        let settings = self.settings;
        self.pots.approach(&settings.pots);
        let pots = self.pots;

        // The slide: the pitch moves a share of the way to the key's.
        if self.sliding {
            let distance = self.target.wrapping_sub(self.pitch);
            let moved = accumulate(distance, SLIDE, COEFFICIENT_BITS, &mut self.pitch_fraction);
            self.pitch = self.pitch.wrapping_add(moved);
        } else {
            self.pitch = self.target;
        }
        let pitch = self.pitch.saturating_add(self.bend).saturating_add(settings.tuning);
        let tracked = pitch.saturating_add(law::sweep(&law::TRACKING_OCTAVES, pitch));
        self.oscillator.set_step(law::raise(PITCH_STEP, tracked));
        let low = law::sweep(&law::SQUARE_LOW, pitch).cast_unsigned() << 1;
        self.oscillator.set_width(low);

        // The envelope, on an accented note with DECAY at nothing.
        let decay = if self.accented { settings.accented_decay } else { settings.decay };
        let envelope = self.envelope.tick(decay);
        let swept = self.sweep.tick(&settings.accent, envelope, self.accented);
        let octaves = pots.rest.saturating_add(apply(pots.depth, envelope)).saturating_add(swept);
        let cutoff = law::raise(pots.cutoff.cast_unsigned(), octaves).min(law::CEILING_STEP);
        self.ladder.set(cutoff);
        // Above the knob's range the loop has more gain than the knob's
        // law gives it, and there the filter oscillates as the circuit
        // does.
        let resonance = law::loop_gain(pots.resonance, cutoff);

        // The amplifier: its envelope's current and the accent's, which
        // no gate stops: an accented note dies away with the main
        // envelope after its key is up.
        let level = self.volume_envelope.tick();
        let gain = (level >> 2).saturating_add(self.sweep.loudness).clamp(0, GAIN_LIMIT);
        self.control = Control { low, height: law::sweep(&law::SQUARE_DRIVE, pitch), gain, resonance };
        self.probe = Probe { envelope, octaves, sweep: swept, cutoff, resonance, gain, pitch: tracked };
        if self.volume_envelope.idle() && self.sweep.loudness < SILENT_GAIN {
            self.allocator.finished(0);
        }
    }

    /// One sample of the voice, at its rate.
    #[inline]
    fn sample(&mut self) -> i32 {
        let control = self.control;
        let waves = self.oscillator.tick(None);
        let source = if self.settings.square {
            // The square wave is low from the cycle's start and high for
            // the rest, its top falling while it is high and restored
            // while it is low.
            let phase = self.oscillator.phase();
            if phase < self.phase {
                self.top = ENVELOPE_ONE;
                self.top_fraction = 0;
            } else if phase >= control.low {
                let lost = accumulate(self.top, DROOP, COEFFICIENT_BITS, &mut self.top_fraction);
                self.top = self.top.wrapping_sub(lost);
            }
            self.phase = phase;
            let high = LEVEL.wrapping_sub(waves.pulse) >> 1;
            // The pulse's share of its peak, times the height.
            apply(mul_high(high << 4, control.height << 4), self.top)
        } else {
            // The sawtooth falls and is restored in an instant.
            amplify(waves.sawtooth.wrapping_neg(), law::SAW_GAIN)
        };
        let input = self.coupling.high_pass(source);

        // The filter: the ladder, the amplifier that reads it and bends,
        // and the resonance path back to the pair.
        let (path, resonance) = (&self.path, control.resonance);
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

        // The amplifier and the VOLUME knob.
        scale(amplify(filtered, control.gain), self.pots.volume)
    }

    /// Renders the next `out.len()` samples: 16 bits, mono, 48,000 a
    /// second. The work of a sample is the same whatever messages came.
    pub fn render(&mut self, out: &mut [i16]) {
        self.take_panel();
        let mut volume = volume::wanted(self.volume);
        for sample in out {
            self.control();
            let mut voice: [i32; 4] = core::array::from_fn(|_| self.sample());
            // Faded before the decimators, which then end on silence.
            if let Some(cut) = &mut self.cut {
                let gain = cut.towards(0);
                voice = voice.map(|sample| amplify(sample, gain));
                if gain == 0 {
                    // The messages that waited are taken now, the
                    // volume's among them.
                    self.cut();
                    self.take_panel();
                    volume = volume::wanted(self.volume);
                }
            }
            let [first, second, third, fourth] = voice;
            let (earlier, later) = (self.wide.process(first, second), self.wide.process(third, fourth));
            let signal = amplify(self.decimator.process(earlier, later), self.volume_gain.towards(volume));
            *sample = to_sample(amplify(signal, OUTPUT_GAIN));
        }
    }
}

const _: () = assert!(law::OVERSAMPLING.factor() == 4);
/// The patch's bytes are the panel's eight controls.
const _: () = assert!(PATCH_BYTES == patch::CONTROLLERS.len());
