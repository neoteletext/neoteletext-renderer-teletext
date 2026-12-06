//! A kernel behind the common controllers: the path from taps to samples
//! (`neoteletext-common/docs/audio/effects.md` sections 2 and 3).

use super::common::{Common, Taken};
use super::{CHANNELS, Inputs, Kernel, PULLED_BLOCK_SAMPLES, sample_of, signal_of};
use crate::midi::{DATA_MAX, Message, Meter, Outcome, status};

/// One effect: a family's kernel, and the settings every family shares.
#[derive(Clone, Debug)]
pub struct Effect<K> {
    kernel: K,
    common: Common,
    /// Samples rendered since the last pulled block's boundary, counted
    /// from the effect's start: the blocks lie on one grid however the
    /// calls to render are cut, so the memory an all sound off empties is
    /// emptied at the same sample whatever the cut.
    phase: usize,
}

/// The tap sample of `tap` that stands `age` samples before the end of
/// the samples rendered, 1 being the last: the taps are aligned at their
/// end with what is rendered, so a block hears its inputs one pulled block
/// late (effects.md section 2 item 2). Silence before the taps' start.
fn tap_at(tap: &[i16], age: usize) -> i16 {
    tap.len().checked_sub(age).and_then(|place| tap.get(place)).copied().unwrap_or(0)
}

impl<K: Kernel> Effect<K> {
    /// The effect of `kernel`, with the common settings at their start
    /// ([`Common::new`]).
    #[must_use]
    pub fn new(kernel: K) -> Self {
        Self { kernel, common: Common::new(), phase: 0 }
    }

    /// The kernel.
    #[must_use]
    pub const fn kernel(&self) -> &K {
        &self.kernel
    }

    /// The common settings.
    #[must_use]
    pub const fn common(&self) -> &Common {
        &self.common
    }

    /// Renders `out` from `taps`: for each channel, its tap samples, the
    /// oldest first, aligned at their end with `out`'s end, so that a
    /// shorter tap is silence at the start and a missing one silence
    /// throughout (`Taps::read` of `neoteletext-audio-mix` fills them so).
    /// The taps of the effect's own channel and the higher ones are the
    /// mixer's silence; a channel the effect does not read
    /// ([`Effect::reads`]) may be given empty.
    ///
    /// Each sample is the dry path (the taken channels' inputs) and the
    /// kernel's wet sound at the mix's gains, then at the return level and
    /// the fade of an all sound off. The kernel is not run while its inputs
    /// are silent and it is idle.
    ///
    /// The samples are processed in pulled blocks on one grid from the
    /// effect's start, a call that ends inside a block leaving the rest of
    /// it to the next, so that the same taps give the same samples however
    /// the calls are cut.
    pub fn render(&mut self, taps: &[&[i16]; CHANNELS], out: &mut [i16]) {
        let total = out.len();
        let mut done: usize = 0;
        while done < total {
            let length = PULLED_BLOCK_SAMPLES.saturating_sub(self.phase).min(total.saturating_sub(done));
            let Some(block) = out.get_mut(done..done.saturating_add(length)) else { break };
            let mut inputs = [[0_i32; PULLED_BLOCK_SAMPLES]; CHANNELS];
            let mut sounded = false;
            for ((channel, input), tap) in inputs.iter_mut().enumerate().zip(taps) {
                // A channel not heard, or heard at a settled level from
                // silent taps, is silence: its input stays zero.
                let first_age = total.saturating_sub(done);
                let silent = || (0..length).all(|offset| tap_at(tap, first_age.saturating_sub(offset)) == 0);
                if self.common.deaf_to(channel) || (self.common.level_settled(channel) && silent()) {
                    continue;
                }
                for (offset, place) in input.iter_mut().take(length).enumerate() {
                    let age = total.saturating_sub(done).saturating_sub(offset);
                    *place = self.common.input(channel, signal_of(tap_at(tap, age)));
                    sounded |= *place != 0;
                }
            }
            let idle = !sounded && self.kernel.is_idle();
            // Silence in, an idle kernel and settled gains: silence out,
            // exactly, for a check (effects.md section 9).
            if idle && self.common.settled() {
                block.fill(0);
                self.advance(length);
                done = done.saturating_add(length);
                continue;
            }
            let mut wet = [0_i32; PULLED_BLOCK_SAMPLES];
            let wet = wet.get_mut(..length).unwrap_or_default();
            if !idle {
                self.kernel.process(&Inputs::new(&inputs, length), wet);
            }
            let take = self.common.take();
            for (offset, (place, &wet)) in block.iter_mut().zip(wet.iter()).enumerate() {
                let dry = inputs.iter().enumerate().fold(0_i32, |sum, (channel, input)| {
                    if super::in_mask(take, channel) {
                        sum.saturating_add(input.get(offset).copied().unwrap_or(0))
                    } else {
                        sum
                    }
                });
                *place = sample_of(self.common.output(dry, wet));
            }
            self.advance(length);
            // At the fade's foot the memory is emptied, unheard, at the end
            // of the block on the grid in which the foot was reached.
            if self.phase == 0 && self.common.faded_out() {
                self.kernel.clear();
                self.common.faded_in();
            }
            done = done.saturating_add(length);
        }
    }

    /// Moves the grid on by `length` samples of the block being rendered.
    fn advance(&mut self, length: usize) {
        self.phase = self.phase.saturating_add(length) % PULLED_BLOCK_SAMPLES;
    }

    /// Takes one message (MIDI-9, effects.md section 3): a control change
    /// of a common controller is the path's, any other the kernel's; note
    /// off, note on and pitch bend are the kernel's (the vocoder's
    /// carrier). Every MIDI channel addresses the effect, which is one
    /// part. Program changes, pressure and system exclusive are passed
    /// over: an effect has no patch (effects.md section 4 item 6).
    pub fn midi(&mut self, message: &Message<'_>) -> Outcome {
        let Message::Channel(message) = *message else { return Outcome::PassedOver };
        if message.data1 > DATA_MAX || message.data2 > DATA_MAX {
            return Outcome::PassedOver;
        }
        match message.kind() {
            status::CONTROL_CHANGE => self.control(message.data1, message.data2),
            status::NOTE_OFF | status::NOTE_ON | status::PITCH_BEND => self.kernel.note(message),
            _ => Outcome::PassedOver,
        }
    }

    /// Takes a control change.
    fn control(&mut self, controller: u8, value: u8) -> Outcome {
        match self.common.control(controller, value) {
            Taken::Applied | Taken::AllSoundOff => Outcome::Applied,
            Taken::ResetAllControllers => {
                self.kernel.reset_controllers();
                Outcome::Applied
            }
            Taken::AllNotesOff => {
                self.kernel.notes_off();
                Outcome::Applied
            }
            Taken::PassedOver => Outcome::PassedOver,
            Taken::Family => self.kernel.control(controller, value),
        }
    }

    /// The channels whose taps the effect wants with its next block, as a
    /// channel mask: those it hears at a level and its kernel reads
    /// (effects.md section 7 item 2). The sound helper masks it with the
    /// channels below the effect's own.
    #[must_use]
    pub fn reads(&self) -> u8 {
        self.common.hearing() & self.kernel.reads()
    }

    /// The take mask (controller 24), for the mixer.
    #[must_use]
    pub const fn take(&self) -> u8 {
        self.common.take()
    }

    /// Whether the effect makes silence from silence at once: its kernel
    /// is idle, its gains are settled and no fade is under way.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.kernel.is_idle() && self.common.settled()
    }

    /// The most samples after which silent inputs give exact silence: the
    /// kernel's tail and any fade under way. `None` where the kernel's
    /// settings sustain a sound.
    #[must_use]
    pub fn tail(&self) -> Option<u32> {
        let fade = if self.common.fading() { super::common::FADE_SAMPLES.saturating_mul(2) } else { 0 };
        self.kernel.tail().map(|tail| tail.saturating_add(fade))
    }

    /// The effect ends or its page pauses (RULE-60, RULE-111): its carrier's
    /// notes are released, and its memory emptied behind the fade of an all
    /// sound off, so that it resumes from silence.
    pub fn release(&mut self) {
        let _ = self.control(super::common::ALL_NOTES_OFF, 0);
        let _ = self.control(super::common::ALL_SOUND_OFF, 0);
    }

    /// The kernel's meter (RULE-31).
    #[must_use]
    pub fn meter(&self) -> Meter {
        self.kernel.meter()
    }
}
