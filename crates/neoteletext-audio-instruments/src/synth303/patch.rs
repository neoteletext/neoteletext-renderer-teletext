//! A patch: the panel of the instrument, its eight bytes, the
//! controllers that move it and a bank of patches.
//!
//! The instrument has no memory for sounds and no MIDI: a sound is where
//! its six knobs, its waveform switch and its volume stand. A patch is
//! those eight places, a byte each, in the panel's order:
//!
//! | Byte | Control | Values |
//! |---|---|---|
//! | 0 | TUNING | 0 to 127, 64 the centre |
//! | 1 | CUT OFF FREQ | 0 to 127 |
//! | 2 | RESONANCE | 0 to 127 |
//! | 3 | ENV MOD | 0 to 127 |
//! | 4 | DECAY | 0 to 127 |
//! | 5 | ACCENT | 0 to 127 |
//! | 6 | WAVEFORM | 0 the sawtooth, 1 the square wave |
//! | 7 | VOLUME | 0 to 127 |
//!
//! A knob's value is its rotation, 0 fully anticlockwise and 127 fully
//! clockwise. Eight bytes within those ranges are a patch; anything else
//! is refused ([`PatchFault`]).
//!
//! Source: the controls are the panel's (specification, section 1: "Tone
//! controls: CUTOFF FREQUENCY, RESONANCE, ENVELOPE MODULATION, DECAY,
//! ACCENT, and the WAVEFORM switch", owner's manual page 89; sections 3
//! and 10 for TUNING and VOLUME). The bytes and the controllers are own
//! choices: no interface of the instrument's exists to adopt, and none of
//! a later instrument's is among the documents filed.

use crate::midi::{Banks, DATA_MAX, MOST_BANK_PATCHES, Outcome};

/// The value of the TUNING knob at its centre.
///
/// Source: own choice: the middle of the 128 places a controller gives a
/// knob, the place of a centre detent.
pub const TUNING_CENTRE: u8 = 64;

/// Bytes of a patch.
pub const PATCH_BYTES: usize = 8;
/// The most patches a bank holds: program changes 0 to 127.
pub const MOST_PATCHES: usize = MOST_BANK_PATCHES;
const _: () = assert!(MOST_PATCHES * PATCH_BYTES <= crate::midi::MOST_BANK_BYTES);

/// Where each control's byte lies in a patch.
pub mod byte {
    /// TUNING.
    pub const TUNING: usize = 0;
    /// CUT OFF FREQ.
    pub const CUTOFF: usize = 1;
    /// RESONANCE.
    pub const RESONANCE: usize = 2;
    /// ENV MOD.
    pub const ENV_MOD: usize = 3;
    /// DECAY.
    pub const DECAY: usize = 4;
    /// ACCENT.
    pub const ACCENT: usize = 5;
    /// WAVEFORM.
    pub const WAVEFORM: usize = 6;
    /// VOLUME.
    pub const VOLUME: usize = 7;
}

/// The controller of each byte of a patch, in the patch's order.
///
/// Source: own choice. CUT OFF FREQ and RESONANCE take the two sound
/// controllers whose default names MIDI 1.0 gives them, 74 (brightness)
/// and 71 (timbre, or harmonic intensity); DECAY takes sound controller 6,
/// 75; the rest take the general purpose controllers 16 to 19 and 80
/// (MIDI 1.0 4.2, Table III). None is one the common layer acts on.
pub const CONTROLLERS: [u8; PATCH_BYTES] = [18, 74, 71, 16, 75, 17, 19, 80];
/// The slide switch: the portamento switch MIDI 1.0 names, on from 64.
/// It is no part of a patch.
pub const SLIDE_CONTROLLER: u8 = crate::midi::controller::PORTAMENTO;

/// A switch's controller is on from this value (MIDI 1.0 4.2, printed
/// page 12).
pub const SWITCH_ON: u8 = 64;

/// The WAVEFORM switch.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Waveform {
    /// The sawtooth.
    #[default]
    Sawtooth,
    /// The square wave.
    Square,
}

impl Waveform {
    /// The switch's byte in a patch.
    #[must_use]
    pub const fn byte(self) -> u8 {
        match self {
            Self::Sawtooth => 0,
            Self::Square => 1,
        }
    }
}

/// Why bytes are no patch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PatchFault {
    /// They are not [`PATCH_BYTES`] bytes: how many they are.
    Length(usize),
    /// A knob's byte is above 127: which byte, and its value.
    Knob {
        /// The byte's place in the patch.
        byte: usize,
        /// Its value.
        value: u8,
    },
    /// The WAVEFORM byte is neither 0 nor 1: its value.
    Waveform(u8),
}

/// The panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Patch {
    /// TUNING, 0 to 127: 64 is the centre, 700 cents either way.
    pub tuning: u8,
    /// CUT OFF FREQ, 0 to 127.
    pub cutoff: u8,
    /// RESONANCE, 0 to 127.
    pub resonance: u8,
    /// ENV MOD, 0 to 127.
    pub env_mod: u8,
    /// DECAY, 0 to 127.
    pub decay: u8,
    /// ACCENT, 0 to 127.
    pub accent: u8,
    /// The WAVEFORM switch.
    pub waveform: Waveform,
    /// VOLUME, 0 to 127.
    pub volume: u8,
}

impl Default for Patch {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Patch {
    /// The patch an instrument starts with: every knob at its centre, the
    /// sawtooth, and the volume full.
    ///
    /// Source: own choice: the settings the service notes calibrate the
    /// oscillator at, and a level that is the instrument's whole.
    pub const DEFAULT: Self = Self {
        tuning: TUNING_CENTRE,
        cutoff: 64,
        resonance: 64,
        env_mod: 64,
        decay: 64,
        accent: 64,
        waveform: Waveform::Sawtooth,
        volume: DATA_MAX,
    };

    /// The patch of eight bytes, or why they are none. Never panics,
    /// whatever the bytes.
    ///
    /// # Errors
    ///
    /// [`PatchFault`] says which rule the bytes break.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PatchFault> {
        let &[tuning, cutoff, resonance, env_mod, decay, accent, waveform, volume] = bytes else {
            return Err(PatchFault::Length(bytes.len()));
        };
        let knobs = [tuning, cutoff, resonance, env_mod, decay, accent, 0, volume];
        if let Some((byte, &value)) = knobs.iter().enumerate().find(|&(_, &value)| value > DATA_MAX) {
            return Err(PatchFault::Knob { byte, value });
        }
        let waveform = match waveform {
            0 => Waveform::Sawtooth,
            1 => Waveform::Square,
            other => return Err(PatchFault::Waveform(other)),
        };
        Ok(Self { tuning, cutoff, resonance, env_mod, decay, accent, waveform, volume })
    }

    /// The patch's eight bytes, each knob held to 127: they read back as
    /// the same patch.
    #[must_use]
    pub const fn to_bytes(&self) -> [u8; PATCH_BYTES] {
        const fn knob(value: u8) -> u8 {
            if value > DATA_MAX { DATA_MAX } else { value }
        }
        [
            knob(self.tuning),
            knob(self.cutoff),
            knob(self.resonance),
            knob(self.env_mod),
            knob(self.decay),
            knob(self.accent),
            self.waveform.byte(),
            knob(self.volume),
        ]
    }
}

/// [`Patch::DEFAULT`]'s bytes.
pub const DEFAULT_BYTES: [u8; PATCH_BYTES] = Patch::DEFAULT.to_bytes();

/// Where `controller` lies in a patch, or `None` for a controller that
/// moves no control of the panel.
#[must_use]
pub fn place(controller: u8) -> Option<usize> {
    CONTROLLERS.iter().position(|&number| number == controller)
}

/// The byte a control change of `value`, 0 to 127, sets at `place` of a
/// patch: the value for a knob, and for the WAVEFORM switch the square
/// wave from 64 and the sawtooth below.
#[must_use]
pub const fn controlled(place: usize, value: u8) -> u8 {
    let value = if value > DATA_MAX { DATA_MAX } else { value };
    if place == byte::WAVEFORM { if value >= SWITCH_ON { 1 } else { 0 } } else { value }
}

/// The patch at `program` of bank index 0, whose image is patches of
/// [`PATCH_BYTES`] bytes back to back: the default patch where the bank
/// holds none there ([`Outcome::PassedOver`]) or its bytes are no patch
/// ([`Outcome::PatchRefused`]).
#[must_use]
pub fn bank_patch(banks: &Banks<'_>, program: u8) -> (Patch, Outcome) {
    match banks.fixed_patch(0, usize::from(program), PATCH_BYTES) {
        None => (Patch::DEFAULT, Outcome::PassedOver),
        Some(bytes) => match Patch::from_bytes(bytes) {
            Ok(patch) => (patch, Outcome::Applied),
            Err(_) => (Patch::DEFAULT, Outcome::PatchRefused),
        },
    }
}
