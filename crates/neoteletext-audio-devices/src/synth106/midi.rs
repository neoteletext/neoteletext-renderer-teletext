//! synth106 and synth60 as a player plays them ([`crate::midi::Instrument`]):
//! every message read by the family's [`Tracker`], as
//! `neoteletext-common/docs/audio/synth106-synth60.md` says, and what it
//! does to the sound given to the engine ([`Synth106`]). synth60's keys,
//! pedal and clock pass through its arpeggio ([`Arpeggiator`]), which
//! while it is off gives every key to the engine as it came.

use super::interface::{Effect, Live, Tracker};
use super::{Patch, Synth106, law};
use crate::arpeggio::{Arpeggiator, KEYS, Order, Step};
use crate::midi::{Banks, Instrument, Message, Meter, Outcome, status};

/// synth106 or synth60 as a player plays it.
#[derive(Clone, Debug)]
pub struct Midi {
    engine: Synth106,
    tracker: Tracker,
    /// Whether the panel has moved since the engine was last given it.
    /// The engine is given the panel only before a key or before samples,
    /// so that the messages of one instant (a program change and a patch
    /// message, S106-40) are one change of the panel, and the
    /// panel the engine already plays changes nothing (MIDI-97).
    panel_moved: bool,
    /// synth60's arpeggio, which plays the keys in the order of their
    /// pitch; synth106's is never turned on.
    arpeggiator: Arpeggiator,
}

impl Midi {
    /// `engine`, behind a fresh tracker of its model.
    #[must_use]
    pub fn new(engine: Synth106) -> Self {
        let tracker = Tracker::new(engine.model());
        let arpeggiator = Arpeggiator::new(Order::Pitch, KEYS, arpeggio(*tracker.live()));
        Self { engine, tracker, panel_moved: true, arpeggiator }
    }

    /// synth60's arpeggio.
    #[must_use]
    pub const fn arpeggiator(&self) -> &Arpeggiator {
        &self.arpeggiator
    }

    /// The engine plays what the arpeggio does at an instant.
    fn play(&mut self, step: Step) {
        if let Some(key) = step.up {
            self.engine.key_up(key);
        }
        if let Some(key) = step.down {
            self.settle();
            self.engine.key_down(key);
        }
    }

    /// The arpeggio's controls moved. Turned on, it takes the keys under
    /// the fingers from the engine, and the pedal with them; turned off,
    /// it gives them back.
    fn arpeggio_moved(&mut self) {
        let was_on = self.arpeggiator.on();
        let settings = arpeggio(*self.tracker.live());
        if !was_on && settings.on {
            for key in self.arpeggiator.fingers().collect::<KeySet>().iter() {
                self.engine.key_up(key);
            }
            self.engine.sustain(false);
        }
        let step = self.arpeggiator.set(settings);
        self.play(step);
        if was_on && !settings.on {
            for key in self.arpeggiator.fingers().collect::<KeySet>().iter() {
                self.settle();
                self.engine.key_down(key);
            }
            self.engine.sustain(self.arpeggiator.holding());
        }
    }

    /// A system real-time message the arpeggio follows. The JU-06A takes
    /// continue as start (its chart, page 1, note 1), and so does synth60.
    fn real_time(&mut self, byte: u8) {
        let step = match byte {
            status::TIMING_CLOCK => self.arpeggiator.clock(),
            status::START | status::CONTINUE => self.arpeggiator.start(),
            status::STOP => self.arpeggiator.stop(),
            _ => Step::NONE,
        };
        self.play(step);
    }

    /// The engine.
    #[must_use]
    pub const fn engine(&self) -> &Synth106 {
        &self.engine
    }

    /// The state the messages have set.
    #[must_use]
    pub const fn tracker(&self) -> &Tracker {
        &self.tracker
    }

    /// The panel as the messages have set it (S106-13).
    #[must_use]
    pub const fn panel(&self) -> &Patch {
        self.tracker.panel()
    }

    /// Gives the engine the panel, if it has moved.
    fn settle(&mut self) {
        if self.panel_moved {
            self.panel_moved = false;
            self.engine.set_patch(self.tracker.panel());
        }
    }
}

impl Instrument for Midi {
    fn start(&mut self, banks: &Banks<'_>) -> Outcome {
        let outcome = self.tracker.start(banks);
        self.panel_moved = true;
        outcome
    }

    fn midi(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> Outcome {
        let (outcome, effect) = self.tracker.take(message, banks);
        match effect {
            Effect::None => {}
            Effect::Panel => self.panel_moved = true,
            Effect::KeyDown(key) => {
                let step = self.arpeggiator.key_down(key);
                if self.arpeggiator.on() {
                    self.play(step);
                } else {
                    // A note sounds with the panel as it stands at its
                    // instant (S106-20).
                    self.settle();
                    self.engine.key_down(key);
                }
            }
            Effect::KeyUp(key) => {
                let step = self.arpeggiator.key_up(key);
                if self.arpeggiator.on() {
                    self.play(step);
                } else {
                    self.engine.key_up(key);
                }
            }
            // While the arpeggio plays, the pedal holds its keys and not
            // the voices: the Juno-60's HOLD keeps an arpeggio playing
            // after the keys are released (owner's manual, printed page
            // 20).
            Effect::Sustain(down) => {
                let step = self.arpeggiator.hold(down);
                if self.arpeggiator.on() {
                    self.play(step);
                } else {
                    self.engine.sustain(down);
                }
            }
            Effect::AllNotesOff => {
                let step = self.arpeggiator.fingers_up();
                if self.arpeggiator.on() {
                    self.play(step);
                } else {
                    self.engine.all_notes_off();
                }
            }
            Effect::AllSoundOff => {
                let _ = self.arpeggiator.clear();
                self.engine.all_sound_off();
            }
            Effect::ResetControllers => {
                let step = self.arpeggiator.hold(false);
                self.play(step);
                self.engine.reset_controllers();
                // synth106's portamento switch, which the tracker has set
                // off (S106-29 item 2), and its knob as it stands.
                let portamento = self.tracker.live().portamento;
                self.engine.set_portamento(portamento.on, portamento.time);
            }
            Effect::Arpeggio => self.arpeggio_moved(),
            Effect::Portamento => {
                let portamento = self.tracker.live().portamento;
                self.engine.set_portamento(portamento.on, portamento.time);
            }
            Effect::RealTime(byte) => self.real_time(byte),
            Effect::Bend(value) => self.engine.set_bend(value),
            Effect::BendRange(cents) => self.engine.set_bend_range_cents(cents),
            Effect::Volume(value) => self.engine.set_volume(value),
            Effect::Wheel(value) => self.engine.set_wheel(value),
        }
        outcome
    }

    fn lost(&mut self) {
        self.tracker.lost();
        let _ = self.arpeggiator.clear();
        let _ = self.arpeggiator.hold(false);
        self.engine.release_all();
    }

    /// Renders up to each instant of the arpeggio's own clock, and plays
    /// what it does there; a step due now is played before any sample,
    /// even of an empty render.
    fn render(&mut self, mut out: &mut [i16]) {
        loop {
            self.settle();
            let due = self.arpeggiator.until();
            if due == Some(0) {
                let step = self.arpeggiator.elapse(0);
                self.play(step);
                continue;
            }
            if out.is_empty() {
                return;
            }
            let length = due.map_or(out.len(), |due| out.len().min(usize::try_from(due).unwrap_or(usize::MAX)));
            let (now, later) = core::mem::take(&mut out).split_at_mut(length);
            self.engine.render(now);
            if due.is_some() {
                let step = self.arpeggiator.elapse(u32::try_from(length).unwrap_or(u32::MAX));
                self.play(step);
            }
            out = later;
        }
    }

    /// Every channel is the one part (S106-2).
    fn meter(&self, _part: u8) -> Meter {
        self.engine.meter()
    }

    fn polyphony(&self) -> u8 {
        super::engine::POLYPHONY
    }

    fn set_most_voices(&mut self, most: u8) {
        self.engine.set_most_voices(usize::from(most));
    }
}

/// The arpeggio's controls as the arpeggiator takes them, its rate by
/// synth60's law.
fn arpeggio(live: Live) -> crate::arpeggio::Settings {
    live.arpeggio.settings(law::arpeggio_millihertz(live.arpeggio.rate))
}

/// A set of keys, kept while the arpeggiator that answered it changes.
struct KeySet(u128);

impl FromIterator<u8> for KeySet {
    fn from_iter<I: IntoIterator<Item = u8>>(keys: I) -> Self {
        Self(keys.into_iter().filter(|&key| usize::from(key) < KEYS).fold(0, |set, key| set | 1u128 << key))
    }
}

impl KeySet {
    /// The keys, lowest first.
    fn iter(&self) -> impl Iterator<Item = u8> + '_ {
        (0..=crate::midi::DATA_MAX).filter(|&key| self.0 & (1u128 << key) != 0)
    }
}
