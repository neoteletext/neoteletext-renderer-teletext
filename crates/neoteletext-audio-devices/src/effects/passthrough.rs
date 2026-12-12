//! A kernel that hands the sum of its inputs on, behind a delay its setup
//! sizes: a test family, never a device of its own
//! (`neoteletext-common/docs/audio/effects.md` at ad429e1, section 13 step
//! 1: the design's order of work, not carried into effects.md's
//! requirements). It exercises everything the path gives a device (the input
//! stage, the dry path and the mix, the return level, storage sized by the
//! setup and refused at the wrong size, the idle test, the empty memory
//! behind the fade of an all sound off, the exact tail) before any device
//! exists, and its output is exactly its input, so a test compares
//! samples bit for bit.
//!
//! Its one controller, [`DELAY_BLOCKS`], sizes its memory, so it is read
//! from the setup; a later change to another value is passed over,
//! as the echo's tape length is (DEC-7770, controller 119).

use super::{Idle, Inputs, Kernel, PULLED_BLOCK_SAMPLES, Storage};
use crate::midi::{DATA_MAX, Outcome};

/// The delay, in pulled blocks of [`PULLED_BLOCK_SAMPLES`]: 0 to 127,
/// none to 339 ms. In the setup only.
///
/// Source: own choice, the first of a family's own controllers
/// (effects.md EFX-3: "each family's own start at 102").
pub const DELAY_BLOCKS: u8 = super::common::FAMILY_FIRST;

/// What the pass-through's setup fixes: its delay in blocks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Setup {
    /// The delay in pulled blocks, 0 to 127.
    pub blocks: u8,
}

impl Setup {
    /// The delay in samples.
    #[must_use]
    pub const fn samples(self) -> usize {
        (self.blocks as usize).saturating_mul(PULLED_BLOCK_SAMPLES)
    }
}

/// The pass-through kernel over its storage: no cells, and one word for
/// each sample of its delay.
#[derive(Clone, Debug)]
pub struct PassThrough<C, W> {
    setup: Setup,
    /// Its cells, always empty, held as a kernel holds its storage.
    cells: C,
    /// The delay line, one word a sample.
    line: W,
    /// The place in the line read and then written next.
    place: usize,
    idle: Idle,
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Kernel for PassThrough<C, W> {
    type Cells = C;
    type Words = W;
    type Setup = Setup;

    fn setup(setup: &mut Setup, controller: u8, value: u8) {
        if controller == DELAY_BLOCKS && value <= DATA_MAX {
            setup.blocks = value;
        }
    }

    fn storage(setup: &Setup) -> Storage {
        Storage { cells: 0, words: setup.samples() }
    }

    fn new(setup: &Setup, mut cells: C, mut line: W) -> Option<Self> {
        if !cells.as_mut().is_empty() || line.as_mut().len() != setup.samples() {
            return None;
        }
        line.as_mut().fill(0);
        let longest = u32::try_from(setup.samples()).unwrap_or(u32::MAX);
        Some(Self { setup: *setup, cells, line, place: 0, idle: Idle::new(longest) })
    }

    fn control(&mut self, controller: u8, value: u8) -> Outcome {
        // The delay is fixed at the start; the setup's own value is taken
        // again without change.
        if controller == DELAY_BLOCKS && value == self.setup.blocks { Outcome::Applied } else { Outcome::PassedOver }
    }

    fn process(&mut self, inputs: &Inputs<'_>, out: &mut [i32]) {
        let mut sounded = false;
        let line = self.line.as_mut();
        for (sample, place) in out.iter_mut().enumerate().take(inputs.len()) {
            let input = inputs.sum(sample);
            sounded |= input != 0;
            *place = match line.get_mut(self.place) {
                Some(cell) => core::mem::replace(cell, input),
                // No delay: the input itself.
                None => input,
            };
            self.place = self.place.saturating_add(1);
            if self.place >= line.len() {
                self.place = 0;
            }
        }
        self.idle.count(out.len(), sounded);
    }

    fn is_idle(&self) -> bool {
        self.idle.is_idle()
    }

    fn tail(&self) -> Option<u32> {
        Some(self.idle.longest())
    }

    fn clear(&mut self) {
        self.cells.as_mut().fill(0);
        self.line.as_mut().fill(0);
        self.idle.emptied();
    }
}
