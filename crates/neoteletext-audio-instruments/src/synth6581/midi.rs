//! synth6581 and synth8580 as the receiver plays them: the devices' core's
//! instrument ([`neoteletext_audio_devices::synth6581::midi::Midi`]), which takes
//! every ASID message it is given, held to a block's budget
//! (`synth6581-synth8580.md`, S6581-42): at most
//! [`MOST_REGISTER_DATA_A_BLOCK`](super::interface::MOST_REGISTER_DATA_A_BLOCK)
//! register data messages and one start and one stop message a block, the
//! rest passed over and counted. A block is NeoTeletext's, so the budget is
//! the engine's and not the core's.

use crate::BLOCK_SAMPLES;
use crate::midi::{Banks, Instrument, Message, Meter, Outcome};

use super::interface::{self, BlockBudget};
use super::{ChipClock, Variant, synth6581};

/// synth6581 or synth8580 as the receiver plays it.
#[derive(Clone, Debug)]
pub struct Midi {
    core: neoteletext_audio_devices::synth6581::midi::Midi,
    /// What the block being played may still hold (S6581-42).
    budget: BlockBudget,
    /// Samples rendered of the block being played. The receiver renders
    /// each block's 960 samples whole, around its events
    /// ([`crate::midi::play_block`]), so a message is in the block whose
    /// samples are being rendered, and the block's budget starts again
    /// when its last sample is rendered.
    rendered: usize,
}

impl Midi {
    /// A chip of `model` on `clock`, reset (S6581-36).
    #[must_use]
    pub const fn new(model: Variant, clock: ChipClock) -> Self {
        Self {
            core: neoteletext_audio_devices::synth6581::midi::Midi::new(model, clock),
            budget: BlockBudget::new(),
            rendered: 0,
        }
    }

    /// The chip.
    #[must_use]
    pub const fn chip(&self) -> &synth6581 {
        self.core.chip()
    }
}

impl Instrument for Midi {
    fn start(&mut self, banks: &Banks<'_>) -> Outcome {
        self.core.start(banks)
    }

    fn midi(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> Outcome {
        // S6581-8: a malformed message is the core's to pass over whole;
        // a well-formed one is counted against the block (S6581-42).
        if let Message::SystemExclusive(after_start) = message
            && let Ok(asid) = interface::read(after_start)
            && !self.budget.admit(&asid)
        {
            return Outcome::PassedOver;
        }
        self.core.midi(message, banks)
    }

    fn lost(&mut self) {
        self.core.lost();
    }

    fn render(&mut self, out: &mut [i16]) {
        self.core.render(out);
        self.rendered = self.rendered.saturating_add(out.len());
        if self.rendered >= BLOCK_SAMPLES {
            self.rendered %= BLOCK_SAMPLES;
            self.budget = BlockBudget::new();
        }
    }

    fn meter(&self, part: u8) -> Meter {
        self.core.meter(part)
    }

    fn polyphony(&self) -> u8 {
        self.core.polyphony()
    }

    fn set_most_voices(&mut self, most: u8) {
        self.core.set_most_voices(most);
    }
}
