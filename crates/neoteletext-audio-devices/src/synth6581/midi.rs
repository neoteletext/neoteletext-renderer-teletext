//! synth6581 and synth8580 as an instrument ([`crate::midi::Instrument`]):
//! ASID's register data message writes the chip's registers, its start and
//! stop messages are accepted with no effect, and everything else is passed
//! over and counted (`neoteletext-common/docs/audio/synth6581-synth8580.md`,
//! S6581-2, S6581-9, S6581-26).
//!
//! There is no bank (S6581-51) and no note layer (S6581-52): a channel
//! message or a system exclusive message that is not ASID changes nothing.
//! The chip is made new with its model and clock (S6581-1, S6581-36,
//! S6581-39) and sounds on unchanged when input is lost (S6581-48).

use crate::midi::{Banks, Instrument, Message, Outcome};

use super::interface::{self, Asid};
use super::{ChipClock, Variant, synth6581};

/// synth6581 or synth8580 as an instrument.
#[derive(Clone, Debug)]
pub struct Midi {
    chip: synth6581,
}

impl Midi {
    /// A chip of `model` on `clock`, reset (S6581-36).
    #[must_use]
    pub const fn new(model: Variant, clock: ChipClock) -> Self {
        Self { chip: synth6581::new(model, clock) }
    }

    /// The chip.
    #[must_use]
    pub const fn chip(&self) -> &synth6581 {
        &self.chip
    }
}

impl Instrument for Midi {
    /// Nothing to ready: no bank, and the chip is new (S6581-36, S6581-51).
    fn start(&mut self, _banks: &Banks<'_>) -> Outcome {
        Outcome::Applied
    }

    fn midi(&mut self, message: &Message<'_>, _banks: &Banks<'_>) -> Outcome {
        // S6581-7, S6581-26: only an ASID system exclusive message is
        // taken; S6581-8: a malformed one is dropped whole.
        let Message::SystemExclusive(after_start) = message else { return Outcome::PassedOver };
        let Ok(asid) = interface::read(after_start) else { return Outcome::PassedOver };
        // S6581-15: every write at this instant, in ascending ID, with no
        // chip time between; both writes of a control register made.
        if let Asid::RegisterData(data) = asid {
            for (address, value) in data.writes() {
                self.chip.write(address, value);
            }
        }
        Outcome::Applied
    }

    /// The registers sound on (S6581-48).
    fn lost(&mut self) {}

    fn render(&mut self, out: &mut [i16]) {
        self.chip.render(out);
    }

    /// The part is the voice, 0 to 2.
    fn meter(&self, part: u8) -> crate::midi::Meter {
        self.chip.meter(usize::from(part))
    }
}
