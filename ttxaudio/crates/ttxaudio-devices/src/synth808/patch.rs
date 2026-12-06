//! A patch: the instrument's panel, its 22 bytes, the controllers that
//! move it and a bank of patches.
//!
//! The instrument keeps no sound in memory: a sound is where the 22 knobs
//! of its panel stand (its pattern memory holds rhythms, not sounds). A
//! patch is those 22 places, a byte each, in the order of their
//! controllers:
//!
//! | Byte | Controller | Control |
//! |---|---|---|
//! | 0 | 20 | BD LEVEL |
//! | 1 | 21 | BD TONE |
//! | 2 | 22 | BD DECAY |
//! | 3 | 23 | SD LEVEL |
//! | 4 | 24 | SD TONE |
//! | 5 | 25 | SD SNAPPY |
//! | 6 | 26 | LT/LC LEVEL |
//! | 7 | 27 | LT/LC TUNING |
//! | 8 | 28 | MT/MC LEVEL |
//! | 9 | 29 | MT/MC TUNING |
//! | 10 | 30 | HT/HC LEVEL |
//! | 11 | 31 | HT/HC TUNING |
//! | 12 | 85 | RS/CL LEVEL |
//! | 13 | 86 | CP/MA LEVEL |
//! | 14 | 87 | CB LEVEL |
//! | 15 | 88 | CY LEVEL |
//! | 16 | 89 | CY TONE |
//! | 17 | 90 | CY DECAY |
//! | 18 | 102 | OH LEVEL |
//! | 19 | 103 | OH DECAY |
//! | 20 | 104 | CH LEVEL |
//! | 21 | 105 | ACCENT LEVEL |
//!
//! Each byte is a knob's rotation, 0 fully anticlockwise and 127 fully
//! clockwise. Twenty-two bytes of 0 to 127 are a patch; anything else is
//! refused ([`PatchFault`]). MASTER VOLUME is controller 7, the common
//! layer's volume, and no part of a patch.
//!
//! Source: the controls are the panel's (specification, sections 4 to 12:
//! each voice's LEVEL, TONE, DECAY, SNAPPY and TUNING; section 2.1 for
//! ACCENT LEVEL; owner's manual page 22). The bytes and the controllers
//! are the synth808 writer's brief's (DEC-7774 item 6): the instrument has
//! no MIDI, and the controllers are taken from MIDI 1.0's undefined ranges
//! so that none is one the common layer acts on.

use crate::midi::{Banks, DATA_MAX, MOST_BANK_PATCHES, Outcome};

/// Bytes of a patch.
pub const PATCH_BYTES: usize = 22;
/// The most patches a bank holds: program changes 0 to 127.
pub const MOST_PATCHES: usize = MOST_BANK_PATCHES;
const _: () = assert!(MOST_PATCHES * PATCH_BYTES <= crate::midi::MOST_BANK_BYTES);

/// Where each control's byte lies in a patch.
pub mod byte {
    /// BD LEVEL.
    pub const BD_LEVEL: usize = 0;
    /// BD TONE.
    pub const BD_TONE: usize = 1;
    /// BD DECAY.
    pub const BD_DECAY: usize = 2;
    /// SD LEVEL.
    pub const SD_LEVEL: usize = 3;
    /// SD TONE.
    pub const SD_TONE: usize = 4;
    /// SD SNAPPY.
    pub const SD_SNAPPY: usize = 5;
    /// LT/LC LEVEL.
    pub const LT_LEVEL: usize = 6;
    /// LT/LC TUNING.
    pub const LT_TUNING: usize = 7;
    /// MT/MC LEVEL.
    pub const MT_LEVEL: usize = 8;
    /// MT/MC TUNING.
    pub const MT_TUNING: usize = 9;
    /// HT/HC LEVEL.
    pub const HT_LEVEL: usize = 10;
    /// HT/HC TUNING.
    pub const HT_TUNING: usize = 11;
    /// RS/CL LEVEL.
    pub const RS_LEVEL: usize = 12;
    /// CP/MA LEVEL.
    pub const CP_LEVEL: usize = 13;
    /// CB LEVEL.
    pub const CB_LEVEL: usize = 14;
    /// CY LEVEL.
    pub const CY_LEVEL: usize = 15;
    /// CY TONE.
    pub const CY_TONE: usize = 16;
    /// CY DECAY.
    pub const CY_DECAY: usize = 17;
    /// OH LEVEL.
    pub const OH_LEVEL: usize = 18;
    /// OH DECAY.
    pub const OH_DECAY: usize = 19;
    /// CH LEVEL.
    pub const CH_LEVEL: usize = 20;
    /// ACCENT LEVEL.
    pub const ACCENT_LEVEL: usize = 21;
}

/// The controller of each byte of a patch, in the patch's order.
///
/// Source: the synth808 writer's brief (DEC-7774 item 6): controllers 20
/// to 31, 85 to 90 and 102 to 105, all undefined in MIDI 1.0 (MIDI 1.0
/// 4.2, Table III), so that none is one the common layer acts on (1, 7,
/// 64, 120, 121, 123 and the parameter and data controllers).
pub const CONTROLLERS: [u8; PATCH_BYTES] =
    [20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 85, 86, 87, 88, 89, 90, 102, 103, 104, 105];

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
}

/// The panel: every knob's rotation, 0 to 127.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Patch {
    /// The 22 knobs in the patch's order ([`byte`]).
    knobs: [u8; PATCH_BYTES],
}

impl Default for Patch {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A knob at its centre, 12 o'clock.
///
/// Source: own choice: the middle of the 128 places a controller gives a
/// knob.
pub const KNOB_CENTRE: u8 = 64;
/// A knob fully clockwise.
pub const KNOB_FULL: u8 = DATA_MAX;

impl Patch {
    /// The patch an instrument starts with: every LEVEL and ACCENT LEVEL
    /// fully clockwise, every TONE, DECAY, SNAPPY and TUNING at 12
    /// o'clock.
    ///
    /// Source: the service notes' settings for their table of each voice's
    /// sound, page 14 ("set ACCENT LEVEL to FCCW position and the VOICE
    /// LEVEL to FCW, then turn ACCENT FCW. DECAY, TONE, etc. ... set at 12
    /// o'clock"; specification section 13).
    pub const DEFAULT: Self = Self {
        knobs: [
            KNOB_FULL,
            KNOB_CENTRE,
            KNOB_CENTRE,
            KNOB_FULL,
            KNOB_CENTRE,
            KNOB_CENTRE,
            KNOB_FULL,
            KNOB_CENTRE,
            KNOB_FULL,
            KNOB_CENTRE,
            KNOB_FULL,
            KNOB_CENTRE,
            KNOB_FULL,
            KNOB_FULL,
            KNOB_FULL,
            KNOB_FULL,
            KNOB_CENTRE,
            KNOB_CENTRE,
            KNOB_FULL,
            KNOB_CENTRE,
            KNOB_FULL,
            KNOB_FULL,
        ],
    };

    /// The patch of 22 bytes, or why they are none. Never panics, whatever
    /// the bytes.
    ///
    /// # Errors
    ///
    /// [`PatchFault`] says which rule the bytes break.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PatchFault> {
        let Ok(knobs) = <[u8; PATCH_BYTES]>::try_from(bytes) else {
            return Err(PatchFault::Length(bytes.len()));
        };
        if let Some((byte, &value)) = knobs.iter().enumerate().find(|&(_, &value)| value > DATA_MAX) {
            return Err(PatchFault::Knob { byte, value });
        }
        Ok(Self { knobs })
    }

    /// The patch's 22 bytes: they read back as the same patch.
    #[must_use]
    pub const fn to_bytes(&self) -> [u8; PATCH_BYTES] {
        self.knobs
    }

    /// The knob at `place` ([`byte`]), 0 to 127; 0 for a place past the
    /// patch.
    #[must_use]
    pub fn knob(&self, place: usize) -> u8 {
        self.knobs.get(place).copied().unwrap_or(0)
    }

    /// The patch with the knob at `place` turned to `value`, held to 127;
    /// a place past the patch changes nothing.
    #[must_use]
    pub fn with(mut self, place: usize, value: u8) -> Self {
        if let Some(knob) = self.knobs.get_mut(place) {
            *knob = value.min(DATA_MAX);
        }
        self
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

/// The 11 voice circuits, each of which sounds one note at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Circuit {
    /// Bass drum.
    BassDrum,
    /// Snare drum.
    Snare,
    /// Low tom or low conga (switch LT/LC).
    LowTom,
    /// Mid tom or mid conga (switch MT/MC).
    MidTom,
    /// High tom or high conga (switch HT/HC).
    HighTom,
    /// Rim shot or claves (switch RS/CL).
    RimShot,
    /// Hand clap or maracas (switch CP/MA).
    HandClap,
    /// Cowbell.
    Cowbell,
    /// Cymbal.
    Cymbal,
    /// Open hi-hat.
    OpenHat,
    /// Closed hi-hat.
    ClosedHat,
}

/// How many voice circuits there are.
pub const CIRCUITS: usize = 11;

impl Circuit {
    /// Every circuit, in the order of [`Circuit::index`].
    pub const ALL: [Self; CIRCUITS] = [
        Self::BassDrum,
        Self::Snare,
        Self::LowTom,
        Self::MidTom,
        Self::HighTom,
        Self::RimShot,
        Self::HandClap,
        Self::Cowbell,
        Self::Cymbal,
        Self::OpenHat,
        Self::ClosedHat,
    ];

    /// The circuit's place in [`Circuit::ALL`], 0 to 10.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::BassDrum => 0,
            Self::Snare => 1,
            Self::LowTom => 2,
            Self::MidTom => 3,
            Self::HighTom => 4,
            Self::RimShot => 5,
            Self::HandClap => 6,
            Self::Cowbell => 7,
            Self::Cymbal => 8,
            Self::OpenHat => 9,
            Self::ClosedHat => 10,
        }
    }
}

/// The sixteen instruments the eleven circuits play: each circuit's sound,
/// and for the five with a switch the sound of its other position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Drum {
    /// Bass drum (BD).
    BassDrum,
    /// Snare drum (SD).
    Snare,
    /// Low tom (LT).
    LowTom,
    /// Mid tom (MT).
    MidTom,
    /// High tom (HT).
    HighTom,
    /// Low conga (LC).
    LowConga,
    /// Mid conga (MC).
    MidConga,
    /// High conga (HC).
    HighConga,
    /// Rim shot (RS).
    RimShot,
    /// Claves (CL).
    Claves,
    /// Hand clap (CP).
    HandClap,
    /// Maracas (MA).
    Maracas,
    /// Cowbell (CB).
    Cowbell,
    /// Cymbal (CY).
    Cymbal,
    /// Open hi-hat (OH).
    OpenHat,
    /// Closed hi-hat (CH).
    ClosedHat,
}

impl Drum {
    /// The circuit that plays it.
    #[must_use]
    pub const fn circuit(self) -> Circuit {
        match self {
            Self::BassDrum => Circuit::BassDrum,
            Self::Snare => Circuit::Snare,
            Self::LowTom | Self::LowConga => Circuit::LowTom,
            Self::MidTom | Self::MidConga => Circuit::MidTom,
            Self::HighTom | Self::HighConga => Circuit::HighTom,
            Self::RimShot | Self::Claves => Circuit::RimShot,
            Self::HandClap | Self::Maracas => Circuit::HandClap,
            Self::Cowbell => Circuit::Cowbell,
            Self::Cymbal => Circuit::Cymbal,
            Self::OpenHat => Circuit::OpenHat,
            Self::ClosedHat => Circuit::ClosedHat,
        }
    }

    /// Whether it is the second position of its circuit's switch: a conga,
    /// the claves or the maracas. A circuit with no switch has only the
    /// first.
    #[must_use]
    pub const fn switched(self) -> bool {
        matches!(self, Self::LowConga | Self::MidConga | Self::HighConga | Self::Claves | Self::Maracas)
    }
}

/// The drum a key plays, or `None` for a key that plays none: the General
/// MIDI percussion key map, one key per drum where the map has one, and
/// the pairs it names.
///
/// | Keys (General MIDI's names) | Drum |
/// |---|---|
/// | 35 Acoustic Bass Drum, 36 Bass Drum 1 | bass drum |
/// | 37 Side Stick | rim shot |
/// | 38 Acoustic Snare, 40 Electric Snare | snare |
/// | 39 Hand Clap | hand clap |
/// | 42 Closed Hi-Hat, 44 Pedal Hi-Hat | closed hi-hat |
/// | 46 Open Hi-Hat | open hi-hat |
/// | 41 Low Floor Tom, 43 High Floor Tom | low tom |
/// | 45 Low Tom, 47 Low-Mid Tom | mid tom |
/// | 48 Hi-Mid Tom, 50 High Tom | high tom |
/// | 49 Crash Cymbal 1, 51 Ride Cymbal 1, 57 Crash Cymbal 2, 59 Ride Cymbal 2 | cymbal |
/// | 56 Cowbell | cowbell |
/// | 62 Mute Hi Conga | high conga |
/// | 63 Open Hi Conga | mid conga |
/// | 64 Low Conga | low conga |
/// | 70 Maracas | maracas |
/// | 75 Claves | claves |
///
/// Source: the synth808 writer's brief (DEC-7774 item 6), on the General
/// MIDI percussion key map.
#[must_use]
pub const fn drum_of_key(key: u8) -> Option<Drum> {
    Some(match key {
        35 | 36 => Drum::BassDrum,
        37 => Drum::RimShot,
        38 | 40 => Drum::Snare,
        39 => Drum::HandClap,
        42 | 44 => Drum::ClosedHat,
        46 => Drum::OpenHat,
        41 | 43 => Drum::LowTom,
        45 | 47 => Drum::MidTom,
        48 | 50 => Drum::HighTom,
        49 | 51 | 57 | 59 => Drum::Cymbal,
        56 => Drum::Cowbell,
        62 => Drum::HighConga,
        63 => Drum::MidConga,
        64 => Drum::LowConga,
        70 => Drum::Maracas,
        75 => Drum::Claves,
        _ => return None,
    })
}

/// A note on of this velocity or more is accented.
///
/// Source: the synth808 writer's brief (DEC-7774 item 6): the threshold
/// synth303 takes, so that one score accents both alike.
pub const ACCENT_VELOCITY: u8 = 100;
