//! The arpeggiator of synth60 and of synth8: the keys held, played one
//! at a time, up, down, up and down or at random, over one to four
//! octaves, at a rate of its own or on MIDI's timing clock (DEC-7904 item
//! 11).
//!
//! It decides which key sounds when, and nothing of the sound: the
//! family's front end to a player gives it the keys, the pedal and the
//! clock, renders up to each instant it names ([`Arpeggiator::until`]),
//! and plays each [`Step`] it answers as a key going up and a key going
//! down. Integers only, no allocation: the keys are a fixed array of one
//! place for each MIDI key.
//!
//! What the two instruments share is here; how they differ is an
//! [`Order`] and a most of keys, given when one is made:
//!
//! - **synth60** (Juno-60 owner's manual, printed page 19): modes UP,
//!   UP/DOWN and DOWN, range 1, 2 or 3 octaves, a RATE knob, and an
//!   ARPEGGIO CLOCK IN jack, "1 note per 1 pulse", which when used leaves
//!   the RATE knob idle (printed page 21). Its figure of the patterns for a
//!   chord C, E, G plays the keys from the lowest up, and in UP/DOWN turns
//!   at the top and the bottom without playing either twice: C E G E C
//!   E G E over one octave; so the keys are in the order of their pitch.
//! - **synth8** (Jupiter-8 owner's manual, printed pages 12 and 13):
//!   modes UP, DOWN, U&D and RANDOM, range 1 to 4 octaves, a RATE knob, an
//!   internal or external clock. The manual: "The Jupiter-8 will sequence any notes
//!   played on the keyboard, in the order that they are played", "and
//!   will reproduce any sequence up to eight notes in length before
//!   repeating the pattern": the keys are in the order played, eight at
//!   most. "The Down Mode follows the same procedure in a downward
//!   direction"; "The Random Mode will select notes at random from among
//!   those played and play them over the distance selected by the Range
//!   selectors." Its DIN clock input's switch plays "straight eighth
//!   notes, eighth note triplets, or sixteenth notes".
//!
//! Readings of this project's own, where the manuals say nothing:
//!
//! - Each step's key sounds for the first half of the step and is let go
//!   for the second, on either clock.
//! - On its own clock the first key of an empty arpeggio starts a step at
//!   its instant, once every message of that instant has come: the keys
//!   of a chord, which MIDI sends one after another, begin it together.
//!   On the timing clock it waits for the next step's clock.
//! - Range n plays the sequence at its keys, then each key an octave up,
//!   and so on to n − 1 octaves up; a key that would pass MIDI's highest,
//!   127, is played as many octaves lower as bring it to 127 or below, as
//!   synth60 repeats its highest octave where the range passes its
//!   keyboard ("the highest pitch range will be repeated",
//!   Juno-60 owner's manual, printed page 19).
//! - DOWN plays the same keys from the top: the sequence backwards, from
//!   the highest octave down. Up and down turns at each end without
//!   playing the end twice, as the figure in the Juno-60 owner's manual
//!   shows (printed page 19), on both instruments. Random draws every key
//!   of every octave alike.
//! - The hold ([`Arpeggiator::hold`]) keeps the keys after the fingers
//!   leave them, as synth60's HOLD does with its arpeggio ("it will
//!   continue to be played even after the keys are released",
//!   Juno-60 owner's manual, printed page 20) and synth8's pedal on the
//!   arpeggio's keys (Jupiter-8 owner's manual, printed page 13); a key
//!   pressed while it holds and no finger is down begins a new sequence,
//!   "a new Arpeggio" (Juno-60 owner's manual, printed page 20).
//! - On the timing clock, a step is so many clocks of MIDI's 24 a quarter
//!   note ([`Clock`]); start begins the sequence again at the next clock,
//!   continue goes on with it, stop halts it and lets its key go (MIDI 1.0
//!   4.2, printed page 30, PDF 62). Before any start the clock is
//!   followed, as the instruments' trigger jacks follow every pulse. On
//!   its own clock start, continue and stop change nothing that is heard,
//!   as synth8's internal clock is not its outside one
//!   (Jupiter-8 owner's manual, printed page 13); the transport's state they leave takes effect when the
//!   timing clock is chosen.

/// MIDI keys: the arpeggio holds each at most once.
pub const KEYS: usize = 128;
/// The highest MIDI key.
const HIGHEST: u8 = 127;
/// Keys in an octave.
const OCTAVE: u8 = 12;
/// The most octaves of a range: synth8's 4
/// (Jupiter-8 owner's manual, printed page 12, the RANGE buttons 1 to 4).
pub const MOST_OCTAVES: u8 = 4;
/// Timing clocks in a quarter note (MIDI 1.0 4.2, printed page 30, PDF
/// 62: "sent at a rate of 24 per quarter note").
pub const CLOCKS_PER_QUARTER: u8 = 24;
/// Steps in a quarter note of straight eighth notes, of eighth note
/// triplets and of sixteenth notes.
const EIGHTHS_PER_QUARTER: u8 = 2;
const TRIPLETS_PER_QUARTER: u8 = 3;
const SIXTEENTHS_PER_QUARTER: u8 = 4;
/// Millihertz in a hertz: the internal clock's rate is in millihertz.
const MILLIHERTZ: u64 = 1_000;
/// The length of a step on the internal clock, in millihertz-samples: a
/// step at a rate of r millihertz lasts this ÷ r samples.
const STEP_LENGTH: u64 = crate::SAMPLE_RATE as u64 * MILLIHERTZ;
/// The share of a step its key sounds: the first half.
const GATE_LENGTH: u64 = STEP_LENGTH / 2;
/// The seed of the random mode's draws.
///
/// Source: own choice: any number but zero; the same draws every time.
const SEED: u32 = 0x6172_7067;

/// The direction the keys are played in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// From the first key to the last, octave by octave upwards.
    Up,
    /// From the last key to the first, octave by octave downwards.
    Down,
    /// Up, then down, without playing either end twice.
    UpAndDown,
    /// Any key of any octave of the range, drawn at random.
    Random,
}

/// The order the held keys stand in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// Lowest first: synth60's.
    Pitch,
    /// First played first: synth8's.
    Played,
}

/// What steps the arpeggio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clock {
    /// Its own rate ([`Settings::millihertz`]).
    Internal,
    /// MIDI's timing clock, a step each eighth note: 12 clocks.
    Eighths,
    /// The timing clock, a step each eighth note triplet: 8 clocks.
    EighthTriplets,
    /// The timing clock, a step each sixteenth note: 6 clocks.
    Sixteenths,
}

impl Clock {
    /// The clocks a step, or `None` for the internal clock.
    #[must_use]
    pub const fn clocks_per_step(self) -> Option<u8> {
        match self {
            Self::Internal => None,
            Self::Eighths => Some(CLOCKS_PER_QUARTER / EIGHTHS_PER_QUARTER),
            Self::EighthTriplets => Some(CLOCKS_PER_QUARTER / TRIPLETS_PER_QUARTER),
            Self::Sixteenths => Some(CLOCKS_PER_QUARTER / SIXTEENTHS_PER_QUARTER),
        }
    }
}

/// The arpeggiator's controls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// Whether it plays.
    pub on: bool,
    /// The direction.
    pub mode: Mode,
    /// The range: 1 to [`MOST_OCTAVES`] octaves; outside, the nearer end.
    pub octaves: u8,
    /// The internal clock's rate, steps a second in thousandths, which the
    /// family's law gives from its RATE knob; 0 stops it.
    pub millihertz: u32,
    /// What steps it.
    pub clock: Clock,
}

/// What the voices are to do at an instant: a key let go, then a key
/// pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Step {
    /// The key to let go.
    pub up: Option<u8>,
    /// The key to press.
    pub down: Option<u8>,
}

impl Step {
    /// Nothing.
    pub const NONE: Self = Self { up: None, down: None };
}

/// An arpeggiator: the keys under the fingers and those it plays, where it
/// stands in its sequence and its clocks.
#[derive(Clone, Debug)]
pub struct Arpeggiator {
    order: Order,
    most: usize,
    settings: Settings,
    /// The keys it plays, `count` of them, in its order.
    keys: [u8; KEYS],
    count: usize,
    /// The keys under the fingers, a bit a key, whether it plays or not.
    fingers: u128,
    /// Whether the hold keeps the keys the fingers leave.
    hold: bool,
    /// Steps begun since the sequence began.
    position: u32,
    /// The internal clock: millihertz-samples into the step.
    phase: u64,
    /// Timing clocks into the step, and whether the transport runs.
    clocks: u8,
    running: bool,
    /// The key sounding, and whether a step has begun since the sequence
    /// last emptied.
    sounding: Option<u8>,
    begun: bool,
    random: u32,
}

impl Arpeggiator {
    /// An arpeggiator holding its keys in `order`, at most `most` of them
    /// (held to 1 to [`KEYS`]), with `settings`, holding nothing.
    #[must_use]
    pub const fn new(order: Order, most: usize, settings: Settings) -> Self {
        let most = if most == 0 {
            1
        } else if most > KEYS {
            KEYS
        } else {
            most
        };
        Self {
            order,
            most,
            settings,
            keys: [0; KEYS],
            count: 0,
            fingers: 0,
            hold: false,
            position: 0,
            phase: 0,
            clocks: 0,
            running: true,
            sounding: None,
            begun: false,
            random: SEED,
        }
    }

    /// The controls.
    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Whether it plays.
    #[must_use]
    pub const fn on(&self) -> bool {
        self.settings.on
    }

    /// The key it has down, if any.
    #[must_use]
    pub const fn sounding(&self) -> Option<u8> {
        self.sounding
    }

    /// The keys it plays, in its order.
    #[must_use]
    pub fn keys(&self) -> &[u8] {
        self.keys.get(..self.count).unwrap_or(&[])
    }

    /// Whether a finger is on `key`.
    #[must_use]
    pub const fn finger(&self, key: u8) -> bool {
        key <= HIGHEST && self.fingers & (1u128 << key) != 0
    }

    /// The keys under the fingers, lowest first.
    pub fn fingers(&self) -> impl Iterator<Item = u8> + '_ {
        (0..=HIGHEST).filter(|&key| self.finger(key))
    }

    /// Whether the hold is on.
    #[must_use]
    pub const fn holding(&self) -> bool {
        self.hold
    }

    /// Sets the controls. Turned on, it plays the keys under the fingers,
    /// in its order, from the start of a sequence; turned off, it lets its
    /// key go and keeps only the keys under the fingers, which the front
    /// end then gives to the voices itself.
    pub fn set(&mut self, settings: Settings) -> Step {
        let was_on = self.settings.on;
        let clock_moved = self.settings.clock != settings.clock;
        self.settings = Settings { octaves: settings.octaves.clamp(1, MOST_OCTAVES), ..settings };
        if clock_moved {
            self.phase = 0;
            self.clocks = 0;
        }
        let step = match (was_on, settings.on) {
            // Off, the sequence is the keys under the fingers, in its
            // order: they are its first.
            (false, true) => self.begin_sequence(),
            (true, false) => {
                self.keep_fingers();
                self.begun = false;
                self.let_go()
            }
            _ => Step::NONE,
        };
        // A stop taken on its own clock takes effect when the timing clock
        // is chosen: the sequence halts there, and the key its own clock
        // left sounding goes up, as a stop on the timing clock lets it go
        // (S8-33 items 4 and 6).
        if clock_moved && !self.running && self.settings.clock != Clock::Internal {
            return Step { up: step.up.or(self.let_go().up), down: step.down };
        }
        step
    }

    /// A key goes down. Answers what the voices are to do now; with the
    /// arpeggiator off, nothing: the key is the voices' own.
    pub fn key_down(&mut self, key: u8) -> Step {
        let key = key.min(HIGHEST);
        let no_finger = self.fingers == 0;
        self.fingers |= 1u128 << key;
        if !self.settings.on {
            self.insert(key);
            return Step::NONE;
        }
        // A key while the hold keeps a sequence no finger is on begins a
        // new one.
        let fresh = self.count == 0 || (self.hold && no_finger);
        if fresh {
            self.count = 0;
        }
        self.insert(key);
        if fresh { self.begin_sequence() } else { Step::NONE }
    }

    /// A key goes up. The hold keeps it in the sequence; otherwise it
    /// leaves, and with the last key the arpeggio lets its key go.
    pub fn key_up(&mut self, key: u8) -> Step {
        let key = key.min(HIGHEST);
        self.fingers &= !(1u128 << key);
        if !self.settings.on {
            self.remove(key);
            return Step::NONE;
        }
        if self.hold {
            return Step::NONE;
        }
        self.remove(key);
        self.emptied()
    }

    /// The hold goes on or off. Off, the keys no finger is on leave the
    /// sequence.
    pub fn hold(&mut self, down: bool) -> Step {
        self.hold = down;
        if down || !self.settings.on {
            return Step::NONE;
        }
        self.keep_fingers();
        self.emptied()
    }

    /// The keys no finger is on leave the sequence.
    fn keep_fingers(&mut self) {
        let mut place = 0usize;
        while let Some(&key) = self.keys().get(place) {
            if self.finger(key) {
                place = place.saturating_add(1);
            } else {
                self.remove(key);
            }
        }
    }

    /// Every finger leaves its key, as each key's going up would (all
    /// notes off): the hold still holds.
    pub fn fingers_up(&mut self) -> Step {
        let mut step = Step::NONE;
        for key in 0..=HIGHEST {
            if self.finger(key) {
                let up = self.key_up(key);
                step.up = step.up.or(up.up);
            }
        }
        step
    }

    /// Every key leaves: no finger, no sequence, the arpeggio's key let
    /// go (all sound off, a lost input). The hold stands as it is.
    pub fn clear(&mut self) -> Step {
        self.fingers = 0;
        self.count = 0;
        self.begun = false;
        self.let_go()
    }

    /// Samples until the internal clock's next instant, at which the
    /// front end calls [`Arpeggiator::elapse`]: 0 when a sequence's first
    /// step is due now; `None` while nothing is due on it (off, no key,
    /// the timing clock, a rate of 0).
    #[must_use]
    pub fn until(&self) -> Option<u32> {
        if !self.internal_running() {
            return None;
        }
        let target = if self.sounding.is_some() { GATE_LENGTH } else { STEP_LENGTH };
        let left = target.saturating_sub(self.phase);
        let samples = left.div_ceil(u64::from(self.settings.millihertz));
        Some(u32::try_from(samples).unwrap_or(u32::MAX))
    }

    /// `samples` of the internal clock pass, no more than
    /// [`Arpeggiator::until`] answered: at its instant the key goes up,
    /// or the next step begins.
    pub fn elapse(&mut self, samples: u32) -> Step {
        if !self.internal_running() {
            return Step::NONE;
        }
        let rate = u64::from(self.settings.millihertz);
        self.phase = self.phase.saturating_add(u64::from(samples).saturating_mul(rate));
        let mut step = Step::NONE;
        if self.phase >= GATE_LENGTH && self.sounding.is_some() {
            step = self.let_go();
        }
        if self.phase >= STEP_LENGTH {
            self.phase = self.phase.saturating_sub(STEP_LENGTH);
            let next = self.next_step();
            step = Step { up: step.up.or(next.up), down: next.down };
        }
        step
    }

    /// A timing clock (`0xF8`): on the timing clock, while the transport
    /// runs, a step begins every so many clocks and its key goes up half
    /// way.
    pub fn clock(&mut self) -> Step {
        let Some(per_step) = self.settings.clock.clocks_per_step() else { return Step::NONE };
        if !self.running {
            return Step::NONE;
        }
        let at = self.clocks;
        self.clocks = at.saturating_add(1).checked_rem(per_step).unwrap_or(0);
        if !self.settings.on || self.count == 0 {
            return Step::NONE;
        }
        if at == 0 {
            self.next_step()
        } else if at == per_step / 2 {
            self.let_go()
        } else {
            Step::NONE
        }
    }

    /// Start (`0xFA`): the transport runs and the count of clocks begins
    /// again. On the timing clock the sequence begins again too, at the
    /// next clock, and its key goes up; on its own clock nothing that is
    /// heard changes, the sequence going on at its rate
    /// (`neoteletext-common/docs/audio/synth8.md` S8-33 item 6,
    /// `neoteletext-common/docs/audio/synth106-synth60.md` S106-42): the
    /// transport's state takes effect when the timing clock is chosen.
    pub fn start(&mut self) -> Step {
        self.running = true;
        self.clocks = 0;
        if self.settings.clock == Clock::Internal {
            return Step::NONE;
        }
        self.position = 0;
        self.let_go()
    }

    /// Continue (`0xFB`): the sequence goes on from where it stopped; on
    /// its own clock nothing that is heard changes (S8-33 item 6).
    pub const fn resume(&mut self) {
        self.running = true;
    }

    /// Stop (`0xFC`): on the timing clock, the sequence halts and its key
    /// goes up; on its own clock nothing that is heard changes, and the
    /// halt takes effect when the timing clock is chosen (S8-33 items 4
    /// and 6).
    pub fn stop(&mut self) -> Step {
        self.running = false;
        if self.settings.clock == Clock::Internal { Step::NONE } else { self.let_go() }
    }

    const fn internal_running(&self) -> bool {
        self.settings.on
            && self.count != 0
            && self.begun
            && self.settings.millihertz != 0
            && matches!(self.settings.clock, Clock::Internal)
    }

    /// The first step of a sequence: on the internal clock, due now
    /// ([`Arpeggiator::until`] answers 0); on the timing clock, at its
    /// next step.
    const fn begin_sequence(&mut self) -> Step {
        self.position = 0;
        if self.count == 0 {
            return Step::NONE;
        }
        self.begun = true;
        self.phase = STEP_LENGTH;
        Step::NONE
    }

    /// The next step's key goes down, the key sounding, if any, up first.
    fn next_step(&mut self) -> Step {
        let up = self.sounding.take();
        let down = self.key_at();
        self.position = self.position.wrapping_add(1);
        self.sounding = down;
        Step { up, down }
    }

    fn let_go(&mut self) -> Step {
        Step { up: self.sounding.take(), down: None }
    }

    /// With no key left, the arpeggio's key goes up.
    fn emptied(&mut self) -> Step {
        if self.count == 0 {
            self.begun = false;
            self.let_go()
        } else {
            Step::NONE
        }
    }

    /// The key of the step at [`Arpeggiator::position`].
    fn key_at(&mut self) -> Option<u8> {
        let count = u32::try_from(self.count).ok().filter(|&count| count != 0)?;
        let octaves = u32::from(self.settings.octaves.clamp(1, MOST_OCTAVES));
        let places = count.saturating_mul(octaves);
        let place = match self.settings.mode {
            Mode::Up | Mode::Down => self.position.checked_rem(places)?,
            Mode::UpAndDown => {
                // There and back, the ends once: 2n − 2 steps, or 1.
                let period = places.saturating_mul(2).saturating_sub(2).max(1);
                let at = self.position.checked_rem(period)?;
                if at < places { at } else { period.saturating_sub(at) }
            }
            Mode::Random => self.draw().checked_rem(places)?,
        };
        let (octave, index) = (place.checked_div(count)?, place.checked_rem(count)?);
        let (octave, index) = if self.settings.mode == Mode::Down {
            (octaves.saturating_sub(1).saturating_sub(octave), count.saturating_sub(1).saturating_sub(index))
        } else {
            (octave, index)
        };
        let key = *self.keys.get(usize::try_from(index).ok()?)?;
        let mut raised = u32::from(key).saturating_add(octave.saturating_mul(u32::from(OCTAVE)));
        while raised > u32::from(HIGHEST) {
            raised = raised.saturating_sub(u32::from(OCTAVE));
        }
        u8::try_from(raised).ok()
    }

    /// Marsaglia's xorshift in 32 bits: the next draw.
    const fn draw(&mut self) -> u32 {
        let mut value = self.random;
        value ^= value << 13;
        value ^= value >> 17;
        value ^= value << 5;
        self.random = value;
        value
    }

    /// Puts `key` in the sequence in its order, if it is not there and
    /// there is room.
    fn insert(&mut self, key: u8) {
        if self.keys().contains(&key) || self.count >= self.most {
            return;
        }
        let place = match self.order {
            Order::Played => self.count,
            Order::Pitch => self.keys().iter().position(|&held| held > key).unwrap_or(self.count),
        };
        if let Some(moved) = self.keys.get_mut(place..=self.count) {
            moved.rotate_right(1);
            if let Some(first) = moved.first_mut() {
                *first = key;
            }
            self.count = self.count.saturating_add(1);
        }
    }

    /// Takes `key` out of the sequence.
    fn remove(&mut self, key: u8) {
        if let Some(place) = self.keys().iter().position(|&held| held == key)
            && let Some(moved) = self.keys.get_mut(place..self.count)
        {
            moved.rotate_left(1);
            self.count = self.count.saturating_sub(1);
        }
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::unwrap_used, reason = "a test")]
mod tests {
    extern crate std;
    use super::{Arpeggiator, Clock, Mode, Order, Settings, Step};
    use std::{vec, vec::Vec};

    const C: u8 = 60;
    const E: u8 = 64;
    const G: u8 = 67;

    fn settings(mode: Mode, octaves: u8) -> Settings {
        Settings { on: true, mode, octaves, millihertz: 8_000, clock: Clock::Internal }
    }

    /// The keys of the first `steps` steps on the internal clock.
    fn played(arpeggiator: &mut Arpeggiator, steps: usize) -> Vec<u8> {
        let mut keys = Vec::new();
        if let Some(key) = arpeggiator.sounding() {
            keys.push(key);
        }
        while keys.len() < steps {
            let wait = arpeggiator.until().unwrap();
            if let Some(key) = arpeggiator.elapse(wait).down {
                keys.push(key);
            }
        }
        keys
    }

    /// The keys of the first `steps` steps of `keys` pressed together:
    /// held before the arpeggiator is turned on, so that none starts the
    /// sequence before the others are down.
    fn chord(order: Order, mode: Mode, octaves: u8, keys: &[u8], steps: usize) -> Vec<u8> {
        let on = settings(mode, octaves);
        let mut arpeggiator = Arpeggiator::new(order, super::KEYS, Settings { on: false, ..on });
        for &key in keys {
            let _ = arpeggiator.key_down(key);
        }
        let _ = arpeggiator.set(on);
        played(&mut arpeggiator, steps)
    }

    // Verifies synth60's patterns for C, E, G, every mode and range, by the
    // figure in the Juno-60 owner's manual (printed page 19).
    #[test]
    fn synth60s_patterns_for_a_chord() {
        let (c1, e1, g1, c2, e2, g2) = (C + 12, E + 12, G + 12, C + 24, E + 24, G + 24);
        let cases: [(Mode, u8, Vec<u8>); 9] = [
            (Mode::Up, 1, vec![C, E, G, C, E, G]),
            (Mode::Up, 2, vec![C, E, G, c1, e1, g1, C, E]),
            (Mode::Up, 3, vec![C, E, G, c1, e1, g1, c2, e2, g2, C]),
            (Mode::UpAndDown, 1, vec![C, E, G, E, C, E, G, E]),
            (Mode::UpAndDown, 2, vec![C, E, G, c1, e1, g1, e1, c1, G, E, C, E]),
            (Mode::UpAndDown, 3, vec![C, E, G, c1, e1, g1, c2, e2, g2, e2, c2, g1, e1, c1, G, E, C, E]),
            (Mode::Down, 1, vec![G, E, C, G, E, C]),
            (Mode::Down, 2, vec![g1, e1, c1, G, E, C, g1]),
            (Mode::Down, 3, vec![g2, e2, c2, g1, e1, c1, G, E, C, g2]),
        ];
        for (mode, octaves, wanted) in cases {
            // Pressed in any order, synth60 plays them lowest first.
            let found = chord(Order::Pitch, mode, octaves, &[G, C, E], wanted.len());
            assert_eq!(found, wanted, "{mode:?} over {octaves}");
        }
    }

    // Verifies synth8's order: the keys as played, eight at most,
    // and a fourth octave.
    #[test]
    fn synth8_plays_its_keys_in_the_order_played() {
        let mut arpeggiator = Arpeggiator::new(Order::Played, 8, settings(Mode::Up, 1));
        for key in [G, C, E] {
            let _ = arpeggiator.key_down(key);
        }
        assert_eq!(played(&mut arpeggiator, 6), [G, C, E, G, C, E]);
        let found = chord(Order::Played, Mode::Down, 4, &[E, C], 9);
        assert_eq!(found, [C + 36, E + 36, C + 24, E + 24, C + 12, E + 12, C, E, C + 36]);
        let found = chord(Order::Played, Mode::UpAndDown, 2, &[E, C], 7);
        assert_eq!(found, [E, C, E + 12, C + 12, E + 12, C, E]);
        let mut full = Arpeggiator::new(Order::Played, 8, settings(Mode::Up, 1));
        for key in 40..50 {
            let _ = full.key_down(key);
        }
        assert_eq!(full.keys(), [40, 41, 42, 43, 44, 45, 46, 47]);
    }

    // Verifies that random draws among the keys and octaves held, and
    // reaches each.
    #[test]
    fn random_draws_every_key_of_every_octave() {
        let found = chord(Order::Played, Mode::Random, 2, &[C, E], 200);
        for key in [C, E, C + 12, E + 12] {
            assert!(found.contains(&key), "{key}");
        }
        assert!(found.iter().all(|key| [C, E, C + 12, E + 12].contains(key)));
        assert_eq!(found, chord(Order::Played, Mode::Random, 2, &[C, E], 200), "the same draws every time");
    }

    // Verifies the timing: each step lasts the rate's period, its key
    // sounding the first half; on the timing clock, so many clocks.
    #[test]
    fn a_step_lasts_its_period_and_its_key_sounds_half_of_it() {
        // 8 steps a second: 6,000 samples a step, 3,000 sounding.
        let mut arpeggiator = Arpeggiator::new(Order::Pitch, super::KEYS, settings(Mode::Up, 1));
        assert_eq!(arpeggiator.key_down(C), Step::NONE);
        assert_eq!(arpeggiator.until(), Some(0), "the first step is due at the key's instant");
        assert_eq!(arpeggiator.elapse(0), Step { up: None, down: Some(C) });
        assert_eq!(arpeggiator.until(), Some(3_000));
        assert_eq!(arpeggiator.elapse(3_000), Step { up: Some(C), down: None });
        assert_eq!(arpeggiator.until(), Some(3_000));
        assert_eq!(arpeggiator.elapse(3_000), Step { up: None, down: Some(C) });
        // Sixteenths: a step each 6 clocks, its key up after 3.
        let mut clocked =
            Arpeggiator::new(Order::Pitch, super::KEYS, Settings { clock: Clock::Sixteenths, ..settings(Mode::Up, 1) });
        let _ = clocked.key_down(C);
        let _ = clocked.key_down(E);
        assert_eq!(clocked.until(), None);
        let steps: Vec<Step> = (0..13).map(|_| clocked.clock()).collect();
        let at = |down, up| Step { up, down };
        assert_eq!(steps[0], at(Some(C), None));
        assert_eq!(steps[3], at(None, Some(C)));
        assert_eq!(steps[6], at(Some(E), None));
        assert_eq!(steps[9], at(None, Some(E)));
        assert_eq!(steps[12], at(Some(C), None));
        assert!(steps.iter().enumerate().all(|(at, step)| at % 3 == 0 || *step == Step::NONE));
        // Stop lets the key go and halts; start begins again from C.
        let _ = clocked.clock();
        assert_eq!(clocked.stop(), Step { up: Some(C), down: None });
        assert_eq!(clocked.clock(), Step::NONE);
        let _ = clocked.start();
        assert_eq!(clocked.clock(), at(Some(C), None));
        assert_eq!(Clock::Eighths.clocks_per_step(), Some(12));
        assert_eq!(Clock::EighthTriplets.clocks_per_step(), Some(8));
    }

    // Verifies S8-33 item 6 and S106-42: on its own clock start, continue
    // and stop change nothing, whenever they come, and the transport's
    // state they leave takes effect when the timing clock is chosen: a
    // stop then halts the sequence and lets go the key its own clock left
    // sounding.
    #[test]
    fn on_its_own_clock_the_transport_changes_nothing() {
        type Transport = fn(&mut Arpeggiator) -> Step;
        let transports: [Transport; 3] = [
            Arpeggiator::start,
            |arpeggiator| {
                arpeggiator.resume();
                Step::NONE
            },
            Arpeggiator::stop,
        ];
        // The steps of 12 instants of its own clock, `transport` taken
        // before each.
        let run = |transport: Option<Transport>| {
            let mut arpeggiator = Arpeggiator::new(Order::Pitch, super::KEYS, settings(Mode::UpAndDown, 2));
            let _ = arpeggiator.key_down(C);
            let _ = arpeggiator.key_down(E);
            let mut steps = Vec::new();
            for _ in 0..12 {
                if let Some(transport) = transport {
                    steps.push(transport(&mut arpeggiator));
                }
                let wait = arpeggiator.until();
                steps.push(wait.map_or(Step::NONE, |wait| arpeggiator.elapse(wait)));
                steps.push(Step { up: None, down: arpeggiator.sounding() });
            }
            steps.retain(|step| *step != Step::NONE);
            steps
        };
        let plain = run(None);
        assert_eq!(plain.len(), 18, "it plays on: 12 instants, 6 of them a key down");
        for transport in transports {
            assert_eq!(run(Some(transport)), plain);
        }
        // Stopped on its own clock with its key down, then the timing
        // clock chosen: the key goes up and no clock steps it.
        let mut arpeggiator = Arpeggiator::new(Order::Pitch, super::KEYS, settings(Mode::Up, 1));
        let _ = arpeggiator.key_down(C);
        assert_eq!(arpeggiator.elapse(0), Step { up: None, down: Some(C) });
        assert_eq!(arpeggiator.stop(), Step::NONE);
        assert_eq!(arpeggiator.sounding(), Some(C));
        let clocked = Settings { clock: Clock::Sixteenths, ..settings(Mode::Up, 1) };
        assert_eq!(arpeggiator.set(clocked), Step { up: Some(C), down: None });
        assert!((0..12).all(|_| arpeggiator.clock() == Step::NONE), "halted");
        // Started on its own clock, the timing clock chosen begins the
        // sequence at its first clock.
        let _ = arpeggiator.set(settings(Mode::Up, 1));
        let _ = arpeggiator.start();
        assert_eq!(arpeggiator.set(clocked), Step::NONE);
        assert_eq!(arpeggiator.clock(), Step { up: None, down: Some(C) });
    }

    // Verifies the hold: it keeps the keys the fingers leave, and a key
    // pressed then with no finger down begins a new sequence.
    #[test]
    fn the_hold_keeps_the_keys_and_a_new_key_begins_again() {
        let mut arpeggiator = Arpeggiator::new(Order::Pitch, super::KEYS, settings(Mode::Up, 1));
        let _ = arpeggiator.hold(true);
        let _ = arpeggiator.key_down(C);
        let _ = arpeggiator.key_down(E);
        assert_eq!(arpeggiator.elapse(0), Step { up: None, down: Some(C) });
        let _ = arpeggiator.key_up(C);
        let _ = arpeggiator.key_up(E);
        assert_eq!(arpeggiator.keys(), [C, E]);
        assert_eq!(arpeggiator.key_down(G), Step::NONE);
        assert_eq!(arpeggiator.keys(), [G]);
        assert_eq!(arpeggiator.elapse(0), Step { up: Some(C), down: Some(G) });
        let _ = arpeggiator.key_up(G);
        let off = arpeggiator.hold(false);
        assert_eq!(arpeggiator.keys(), [] as [u8; 0]);
        assert_eq!(off, Step { up: Some(G), down: None });
        // Without the hold, the last key up lets the arpeggio's key go.
        let _ = arpeggiator.key_down(C);
        let _ = arpeggiator.elapse(0);
        assert_eq!(arpeggiator.key_up(C), Step { up: Some(C), down: None });
        assert_eq!(arpeggiator.until(), None);
    }

    // Verifies that a key past 127 is played the octaves lower that bring
    // it under.
    #[test]
    fn a_key_past_the_highest_repeats_the_highest_octave() {
        assert_eq!(chord(Order::Pitch, Mode::Up, 3, &[110], 3), [110, 122, 122]);
    }

    // Verifies that off, it plays nothing and keeps only the fingers, and
    // turned on it takes them.
    #[test]
    fn off_it_plays_nothing_and_on_it_takes_the_fingers() {
        let mut arpeggiator =
            Arpeggiator::new(Order::Pitch, super::KEYS, Settings { on: false, ..settings(Mode::Up, 1) });
        assert_eq!(arpeggiator.key_down(E), Step::NONE);
        assert_eq!(arpeggiator.key_down(C), Step::NONE);
        assert_eq!(arpeggiator.until(), None);
        assert_eq!(arpeggiator.set(settings(Mode::Up, 1)), Step::NONE);
        assert_eq!(arpeggiator.elapse(0), Step { up: None, down: Some(C) });
        assert_eq!(arpeggiator.keys(), [C, E]);
        assert_eq!(arpeggiator.set(Settings { on: false, ..settings(Mode::Up, 1) }), Step { up: Some(C), down: None });
        assert_eq!(arpeggiator.fingers().collect::<Vec<u8>>(), [C, E]);
    }
}
