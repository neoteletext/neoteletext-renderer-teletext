//! `graphicequaliser`, NeoTeletext's ten-band graphic equaliser: an effect
//! on the effect path (DEC-8300 item 6, DEC-8301 item 2). Its specification
//! is `neoteletext-common/docs/audio/graphicequaliser.md`; "GEQ-n" below is
//! a requirement of it.
//!
//! - **Bands** (GEQ-3, GEQ-4): ten, at the exact base-ten octave centres
//!   1,000 Hz × 10^(3x ÷ 10) for x from −5 to 4 (31.62 Hz to 15.85 kHz, the
//!   ISO 266 nominal 31.5 Hz to 16 kHz), each a whole number of decibels
//!   from −12 to +12, sent on controllers 102 to 111 as 64 plus the
//!   decibels.
//! - **Sections** (GEQ-4): each band is Zavalishin's band-shelving filter
//!   ("The Art of VA Filter Design" 2.1.2, section 10.6, equation 10.19) on
//!   one trapezoidal state-variable filter (section 4.4): the input plus
//!   (M⁻² − 1) · 2RM times the filter's band-pass output at damping 2RM, so
//!   its gain at the centre is M⁻², the decibels asked, and its half-gain
//!   points an octave apart (R = sinh(ln 2 ÷ 2), equation 4.20). The ten
//!   are in series, lowest first; a band at 0 dB is unity and is skipped.
//!   Every coefficient comes from [`tables`], which
//!   `examples/graphicequaliser_tables.rs` writes, so no floating point
//!   runs here (REQ-GEN-016).
//! - **Changes** (GEQ-3): a band's gain moves toward its setting one
//!   decibel every pulled block, so that no change clicks; a setting the
//!   setup block gives stands at once.
//! - **Silence** (GEQ-7): inputs silent for the slowest section's ring-down
//!   leave every state within a few units of zero, which the idle test then
//!   empties: the output is exact zero within the stated tail.
//!
//! # Whose work this is
//!
//! Newly written from the book and the family document; the arithmetic
//! follows this crate's [`crate::analog::filter::StateVariable`].
//!
//! # Memory
//!
//! None of the caller's (GEQ-8): every state is inline, ten sections of two
//! states and their fractions.

pub mod tables;

use tables::{BANDS as BAND_TABLE, RING_SAMPLES};

use super::common::FAMILY_FIRST;
use super::{FULL_SCALE, Inputs, Kernel, PULLED_BLOCK_SAMPLES, Storage};
use crate::analog::fixed::{accumulate, limit, mul_high};
use crate::midi::{DATA_MAX, Outcome};

/// The bands (GEQ-3).
pub const BANDS: usize = 10;
const _: () = assert!(BAND_TABLE.len() == BANDS);

/// Controller 102: the lowest band, 31.5 Hz; band `n`'s is this plus `n`,
/// to 111, 16 kHz (GEQ-3).
pub const BAND_FIRST: u8 = FAMILY_FIRST;
/// Controller 111: the highest band.
pub const BAND_LAST: u8 = BAND_FIRST + BANDS as u8 - 1;

/// A band's controller value at 0 dB: a band's value is 64 plus its
/// decibels (GEQ-3).
pub const CENTRE: u8 = 64;
/// The most decibels a band is raised or cut: a value below 52 reads as
/// −12 dB and above 76 as +12 dB (GEQ-3).
pub const MOST_DECIBELS: u8 = 12;
/// The least controller value a band reads, −12 dB.
pub const LEAST_VALUE: u8 = CENTRE - MOST_DECIBELS;
/// The greatest controller value a band reads, +12 dB.
pub const GREATEST_VALUE: u8 = CENTRE + MOST_DECIBELS;

/// The gains of a band, whole decibels from −12 to +12: the places of
/// each band's table of sections.
pub const GAINS: usize = 2 * MOST_DECIBELS as usize + 1;
/// The place of 0 dB in a band's table: a band there is unity.
const FLAT: u8 = MOST_DECIBELS;

/// Each band's controller value at the start: 0 dB (GEQ-3, the column "At
/// the start").
pub mod defaults {
    /// Every band at 64, 0 dB.
    pub const BANDS: [u8; super::BANDS] = [super::CENTRE; super::BANDS];
}

/// The largest magnitude a section passes on, 2²⁶: eight times an effect's
/// full scale, above the most every band at +12 dB lifts a full-scale
/// input (+18.4 dB at its peak, DEC-8301 item 2.5, which is clipped at the
/// path's 16-bit output whatever is held here, GEQ-6). Held there, each
/// section's states stay below `analog::LIMIT`: the largest sum of the
/// magnitudes of any state's impulse response, the 16 kHz band's at
/// +12 dB, is 7.4 (measured in design), and 7.4 × 2²⁶ is below 2²⁹.
pub const SECTION_LIMIT: i32 = 8 * FULL_SCALE;
const _: () = assert!(SECTION_LIMIT <= crate::analog::LIMIT >> 3);

/// The shift from the upper word of a state's product with a Q29
/// coefficient to the state's units.
const Q29_SHIFT: u32 = 3;
/// The shift for a Q30 coefficient.
const Q30_SHIFT: u32 = 2;
/// The shift for a Q31 coefficient.
const Q31_SHIFT: u32 = 1;
/// The bits below a unit of a trapezoidal integrator's step 2 g x for g in
/// Q30: the step is x g ÷ 2²⁹.
const STEP_BITS: u32 = 29;

/// The most samples by which the idle test empties the sections after the
/// input's last sound has stayed in them [`RING_SAMPLES`]: it counts the
/// quiet from the end of the block the input last sounded in, which may be
/// a block's samples less one after its last sound, and runs at the end of
/// a block, which may end a block's samples less one after the count
/// passes.
const IDLE_TEST_LATENESS: u32 = 2 * PULLED_BLOCK_SAMPLES as u32;

/// One section's coefficients at one gain ([`tables`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Section {
    /// The first integrator's feedback, 2RM + g, Q29.
    pub feedback: i32,
    /// The loop's solution 1 ÷ (1 + 2RM g + g²), Q31.
    pub solution: i32,
    /// The band-pass output's share of the output, (M⁻² − 1) · 2RM, Q30.
    pub mix: i32,
}

/// One band's table ([`tables::BANDS`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    /// The prewarped integrator gain g = tan(π f ÷ 48,000) at the band's
    /// exact centre, Q30: above one for the 16 kHz band (1.69).
    pub gain: i32,
    /// The section at each gain, −12 dB first.
    pub sections: [Section; GAINS],
}

/// One band-shelving section: the state-variable filter of
/// [`crate::analog::filter::StateVariable`] (Zavalishin, equation 4.14)
/// written for its band-pass output, whose integrators carry their
/// fractions of a unit so that the lowest band (g = 0.0021) is neither
/// deaf to small signals nor biased, and the output the input plus the
/// band-pass at the mix (equation 10.19).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Shelf {
    coefficients: Section,
    gain: i32,
    states: [i32; 2],
    fractions: [u32; 2],
}

impl Shelf {
    /// Runs `samples` through the section in place.
    #[inline]
    fn run(&mut self, samples: &mut [i32]) {
        let Section { feedback, solution, mix } = self.coefficients;
        let gain = self.gain;
        let [mut first, mut second] = self.states;
        let [mut first_fraction, mut second_fraction] = self.fractions;
        for sample in samples {
            let input = *sample;
            // The high-pass output solves the loop; the band-pass output is
            // the first state moved by half its step, and each integrator
            // then moves by twice g times what it integrates, its fraction
            // carried. Each sum is held, so no value of any state wraps.
            let fed = limit(input.saturating_sub(mul_high(first, feedback) << Q29_SHIFT).saturating_sub(second));
            let high = mul_high(fed, solution) << Q31_SHIFT;
            let band = limit(first.saturating_add(mul_high(high, gain) << Q30_SHIFT));
            first = limit(first.saturating_add(accumulate(high, gain, STEP_BITS, &mut first_fraction)));
            second = limit(second.saturating_add(accumulate(band, gain, STEP_BITS, &mut second_fraction)));
            *sample = held(input.saturating_add(mul_high(band, mix) << Q30_SHIFT));
        }
        self.states = [first, second];
        self.fractions = [first_fraction, second_fraction];
    }

    /// Empties the section.
    fn empty(&mut self) {
        self.states = [0; 2];
        self.fractions = [0; 2];
    }
}

/// A signal held to [`SECTION_LIMIT`].
#[inline]
const fn held(signal: i32) -> i32 {
    if signal > SECTION_LIMIT {
        SECTION_LIMIT
    } else if signal < -SECTION_LIMIT {
        -SECTION_LIMIT
    } else {
        signal
    }
}

/// The place in a band's table of controller value `value`: 64 plus the
/// decibels, held to ±12 dB (GEQ-3).
const fn place_of(value: u8) -> u8 {
    let held = if value < LEAST_VALUE {
        LEAST_VALUE
    } else if value > GREATEST_VALUE {
        GREATEST_VALUE
    } else {
        value
    };
    held.saturating_sub(LEAST_VALUE)
}

/// The ten-band graphic equaliser's kernel. Its storage is none: `C` and
/// `W` are held only so that it is made as every kernel is.
#[derive(Clone, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub struct graphicequaliser<C, W> {
    cells: C,
    words: W,
    shelves: [Shelf; BANDS],
    /// Each band's gain as it stands, a place in its table.
    now: [u8; BANDS],
    /// Each band's gain as its controller sets it.
    wanted: [u8; BANDS],
    /// Samples until the gains next move a decibel toward their settings.
    until_step: usize,
    /// Samples since the input last sounded, held at its largest.
    quiet: u32,
    /// Whether every section is empty.
    clear: bool,
    /// Whether a sample has been processed: before it, a setting stands at
    /// once.
    sounding: bool,
}

impl<C, W> graphicequaliser<C, W> {
    /// Each band's gain as it stands, in decibels, lowest band first.
    #[must_use]
    pub fn decibels(&self) -> [i8; BANDS] {
        self.now.map(|place| place.cast_signed().wrapping_sub(FLAT.cast_signed()))
    }

    /// The largest magnitude any section's state holds (GEQ-6).
    #[must_use]
    pub fn largest_state(&self) -> i32 {
        self.shelves.iter().flat_map(|shelf| shelf.states).map(i32::unsigned_abs).max().map_or(0, u32::cast_signed)
    }

    /// Band `band`'s section set to its gain as it stands.
    fn set_section(&mut self, band: usize) {
        let place = usize::from(self.now.get(band).copied().unwrap_or(FLAT));
        let section = BAND_TABLE.get(band).and_then(|table| table.sections.get(place)).copied().unwrap_or_default();
        if let Some(shelf) = self.shelves.get_mut(band) {
            shelf.coefficients = section;
        }
    }

    /// Moves each band's gain a decibel toward its setting. A band that
    /// reaches 0 dB is emptied: it is skipped there, and its output there
    /// does not hang on its states, so emptying it is unheard and it starts
    /// again from silence when it leaves 0 dB.
    fn step(&mut self) {
        for band in 0..BANDS {
            let (Some(now), Some(&wanted)) = (self.now.get_mut(band), self.wanted.get(band)) else { continue };
            if *now == wanted {
                continue;
            }
            *now = if *now < wanted { now.saturating_add(1) } else { now.saturating_sub(1) };
            if *now == FLAT
                && let Some(shelf) = self.shelves.get_mut(band)
            {
                shelf.empty();
            }
            self.set_section(band);
        }
    }

    /// Empties every section.
    fn empty(&mut self) {
        for shelf in &mut self.shelves {
            shelf.empty();
        }
        self.clear = true;
    }
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Kernel for graphicequaliser<C, W> {
    type Cells = C;
    type Words = W;
    type Setup = ();

    fn setup(_setup: &mut (), _controller: u8, _value: u8) {}

    fn storage(_setup: &()) -> Storage {
        Storage::NONE
    }

    fn new(_setup: &(), mut cells: C, mut words: W) -> Option<Self> {
        if !cells.as_mut().is_empty() || !words.as_mut().is_empty() {
            return None;
        }
        let mut shelves = [Shelf::default(); BANDS];
        for (shelf, band) in shelves.iter_mut().zip(&BAND_TABLE) {
            shelf.gain = band.gain;
        }
        let mut equaliser = Self {
            cells,
            words,
            shelves,
            now: [FLAT; BANDS],
            wanted: [FLAT; BANDS],
            until_step: 0,
            quiet: u32::MAX,
            clear: true,
            sounding: false,
        };
        for (controller, value) in (BAND_FIRST..=BAND_LAST).zip(defaults::BANDS) {
            let _ = equaliser.control(controller, value);
        }
        Some(equaliser)
    }

    fn control(&mut self, controller: u8, value: u8) -> Outcome {
        if value > DATA_MAX || !(BAND_FIRST..=BAND_LAST).contains(&controller) {
            return Outcome::PassedOver;
        }
        let band = usize::from(controller.saturating_sub(BAND_FIRST));
        let place = place_of(value);
        if let Some(wanted) = self.wanted.get_mut(band) {
            *wanted = place;
        }
        // Before the first sample, nothing sounds yet to click: the setup's
        // gain stands at once (GEQ-3).
        if !self.sounding
            && let Some(now) = self.now.get_mut(band)
        {
            *now = place;
            self.set_section(band);
        }
        Outcome::Applied
    }

    fn process(&mut self, inputs: &Inputs<'_>, out: &mut [i32]) {
        self.sounding = true;
        let length = out.len().min(inputs.len());
        let Some(out) = out.get_mut(..length) else { return };
        let mut sounded = false;
        for (sample, place) in out.iter_mut().enumerate() {
            let input = held(inputs.sum(sample));
            sounded |= input != 0;
            *place = input;
        }
        if sounded {
            self.clear = false;
        }
        // The block is run band by band, cut where the gains next move, so
        // that the moves fall every pulled block however the calls are cut.
        let mut done: usize = 0;
        while done < length {
            if self.until_step == 0 {
                self.step();
                self.until_step = PULLED_BLOCK_SAMPLES;
            }
            let run = length.saturating_sub(done).min(self.until_step);
            let Some(part) = out.get_mut(done..done.saturating_add(run)) else { break };
            for (shelf, &now) in self.shelves.iter_mut().zip(&self.now) {
                if now != FLAT {
                    shelf.run(part);
                }
            }
            done = done.saturating_add(run);
            self.until_step = self.until_step.saturating_sub(run);
        }

        // The idle test (GEQ-7): an input silent for the slowest section's
        // ring-down has left every state within a few units of zero, where
        // the integrators' rounding may hold it, and they are made exactly
        // zero.
        let samples = u32::try_from(length).unwrap_or(u32::MAX);
        self.quiet = if sounded { 0 } else { self.quiet.saturating_add(samples) };
        if !self.clear && self.quiet > RING_SAMPLES {
            self.empty();
        }
    }

    fn is_idle(&self) -> bool {
        self.clear && self.now == self.wanted
    }

    fn tail(&self) -> Option<u32> {
        Some(RING_SAMPLES.saturating_add(IDLE_TEST_LATENESS))
    }

    fn clear(&mut self) {
        self.cells.as_mut().fill(0);
        self.words.as_mut().fill(0);
        self.empty();
        self.quiet = u32::MAX;
    }
}
