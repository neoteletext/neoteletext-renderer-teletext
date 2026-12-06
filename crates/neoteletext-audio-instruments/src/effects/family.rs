//! The effect families, by codec code and by name, and an effect of any of
//! them.
//!
//! The codes 22 `tapeecho`, 23 `hallreverb` and 24 `bandvocoder` are the
//! effects' (`neoteletext-common/docs/audio/effects.md` section 4 item 1;
//! [`crate::midi::family`]). Each family is in [`Family`] and [`AnyEffect`]
//! with its kernel behind the feature of its name; in a build without that
//! feature its code names no family here, and a port starts nothing for it,
//! so every source is heard dry (effects.md section 4 item 5).
//! [`Family::PassThrough`] has no code and is never a codec.

#[cfg(feature = "bandvocoder")]
use super::bandvocoder::BandVocoder;
#[cfg(feature = "hallreverb")]
use super::hallreverb::HallReverb;
use super::passthrough::PassThrough;
#[cfg(feature = "tapeecho")]
use super::tapeecho::TapeEcho;
use super::{CHANNELS, Effect, Kernel, Storage};
use crate::midi::block::{Events, Read};
use crate::midi::{Message, Meter, Outcome, status};

/// An effect family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    /// The pass-through ([`super::passthrough`]): for testing the path
    /// alone.
    /// No code names it.
    PassThrough,
    /// The tape echo, `tapeecho` (codec 22, DEC-7770).
    #[cfg(feature = "tapeecho")]
    TapeEcho,
    /// The hall reverb ([`super::hallreverb`], DEC-7771), code 23.
    #[cfg(feature = "hallreverb")]
    HallReverb,
    /// The channel vocoder ([`super::bandvocoder`], DEC-7772), code 24.
    #[cfg(feature = "bandvocoder")]
    BandVocoder,
}

/// Every family this build has.
pub const FAMILIES: &[Family] = &[
    Family::PassThrough,
    #[cfg(feature = "tapeecho")]
    Family::TapeEcho,
    #[cfg(feature = "hallreverb")]
    Family::HallReverb,
    #[cfg(feature = "bandvocoder")]
    Family::BandVocoder,
];

impl Family {
    /// The family of codec code `code`, where this build has its kernel.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            #[cfg(feature = "tapeecho")]
            crate::midi::family::TAPEECHO => Some(Self::TapeEcho),
            #[cfg(feature = "hallreverb")]
            crate::midi::family::HALLREVERB => Some(Self::HallReverb),
            #[cfg(feature = "bandvocoder")]
            crate::midi::family::BANDVOCODER => Some(Self::BandVocoder),
            _ => None,
        }
    }

    /// The family's codec code; `None` for the pass-through, which has
    /// none.
    #[must_use]
    pub const fn code(self) -> Option<u8> {
        match self {
            Self::PassThrough => None,
            #[cfg(feature = "tapeecho")]
            Self::TapeEcho => Some(crate::midi::family::TAPEECHO),
            #[cfg(feature = "hallreverb")]
            Self::HallReverb => Some(crate::midi::family::HALLREVERB),
            #[cfg(feature = "bandvocoder")]
            Self::BandVocoder => Some(crate::midi::family::BANDVOCODER),
        }
    }

    /// The family's name, as its document and the script API name it
    /// (effects.md section 5).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PassThrough => "passthrough",
            #[cfg(feature = "tapeecho")]
            Self::TapeEcho => "tapeecho",
            #[cfg(feature = "hallreverb")]
            Self::HallReverb => "hallreverb",
            #[cfg(feature = "bandvocoder")]
            Self::BandVocoder => "bandvocoder",
        }
    }

    /// The family named `name` ([`Family::name`]).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        FAMILIES.iter().copied().find(|family| family.name() == name)
    }

    /// The storage the family's kernel needs for the setup block `setup`
    /// (an event list, MIDI-23), whose control changes that size memory
    /// are read; every other event, and a block that cannot be read past a
    /// point, leave the default.
    #[must_use]
    pub fn storage(self, setup: &[u8]) -> Storage {
        match self {
            Self::PassThrough => {
                PassThrough::<[i16; 0], [i32; 0]>::storage(&setup_of::<PassThrough<[i16; 0], [i32; 0]>>(setup))
            }
            #[cfg(feature = "tapeecho")]
            Self::TapeEcho => TapeEcho::<[i16; 0], [i32; 0]>::storage(&setup_of::<TapeEcho<[i16; 0], [i32; 0]>>(setup)),
            #[cfg(feature = "hallreverb")]
            Self::HallReverb => {
                HallReverb::<[i16; 0], [i32; 0]>::storage(&setup_of::<HallReverb<[i16; 0], [i32; 0]>>(setup))
            }
            #[cfg(feature = "bandvocoder")]
            Self::BandVocoder => {
                BandVocoder::<[i16; 0], [i32; 0]>::storage(&setup_of::<BandVocoder<[i16; 0], [i32; 0]>>(setup))
            }
        }
    }
}

/// The setup a kernel reads from the control changes of setup block
/// `setup`, in order (RULE-60: every event at tick 0).
fn setup_of<K: Kernel>(setup: &[u8]) -> K::Setup {
    let mut read = K::Setup::default();
    for event in Events::new(setup) {
        if let Read::Event(event) = event
            && let Message::Channel(message) = event.message
            && message.kind() == status::CONTROL_CHANGE
        {
            K::setup(&mut read, message.data1, message.data2);
        }
    }
    read
}

/// An effect of any family over storage `C` and `W`, which its caller
/// allocates to the size [`Family::storage`] gives.
#[derive(Clone, Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "an effect is held in place, as a local sound's instrument is: the crate has no allocator to box it with"
)]
pub enum AnyEffect<C, W> {
    /// The pass-through.
    PassThrough(Effect<PassThrough<C, W>>),
    /// The tape echo.
    #[cfg(feature = "tapeecho")]
    TapeEcho(Effect<TapeEcho<C, W>>),
    /// The hall reverb.
    #[cfg(feature = "hallreverb")]
    HallReverb(Effect<HallReverb<C, W>>),
    /// The channel vocoder.
    #[cfg(feature = "bandvocoder")]
    BandVocoder(Effect<BandVocoder<C, W>>),
}

/// Does `$then` with the [`Effect`] `$value` holds, bound to `$effect`.
macro_rules! with_effect {
    ($value:expr, $effect:ident => $then:expr) => {
        match $value {
            AnyEffect::PassThrough($effect) => $then,
            #[cfg(feature = "tapeecho")]
            AnyEffect::TapeEcho($effect) => $then,
            #[cfg(feature = "hallreverb")]
            AnyEffect::HallReverb($effect) => $then,
            #[cfg(feature = "bandvocoder")]
            AnyEffect::BandVocoder($effect) => $then,
        }
    };
}

/// The effect of `K` for setup block `setup` over `cells` and `words`.
fn made<K: Kernel>(setup: &[u8], cells: K::Cells, words: K::Words) -> Option<Effect<K>> {
    K::new(&setup_of::<K>(setup), cells, words).map(Effect::new)
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> AnyEffect<C, W> {
    /// The effect of `family` for setup block `setup` over `cells` and
    /// `words`, each the size [`Family::storage`] gives for that setup,
    /// or `None` where either is not. The setup's events are not yet
    /// applied: the caller plays the setup into the effect as into any
    /// local sound (`Local::start_with`).
    #[must_use]
    pub fn new(family: Family, setup: &[u8], cells: C, words: W) -> Option<Self> {
        match family {
            Family::PassThrough => made::<PassThrough<C, W>>(setup, cells, words).map(Self::PassThrough),
            #[cfg(feature = "tapeecho")]
            Family::TapeEcho => made::<TapeEcho<C, W>>(setup, cells, words).map(Self::TapeEcho),
            #[cfg(feature = "hallreverb")]
            Family::HallReverb => made::<HallReverb<C, W>>(setup, cells, words).map(Self::HallReverb),
            #[cfg(feature = "bandvocoder")]
            Family::BandVocoder => made::<BandVocoder<C, W>>(setup, cells, words).map(Self::BandVocoder),
        }
    }

    /// The family.
    #[must_use]
    pub const fn family(&self) -> Family {
        match self {
            Self::PassThrough(_) => Family::PassThrough,
            #[cfg(feature = "tapeecho")]
            Self::TapeEcho(_) => Family::TapeEcho,
            #[cfg(feature = "hallreverb")]
            Self::HallReverb(_) => Family::HallReverb,
            #[cfg(feature = "bandvocoder")]
            Self::BandVocoder(_) => Family::BandVocoder,
        }
    }

    /// Renders `out` from `taps` ([`Effect::render`]).
    pub fn render(&mut self, taps: &[&[i16]; CHANNELS], out: &mut [i16]) {
        with_effect!(self, effect => effect.render(taps, out));
    }

    /// Takes one message ([`Effect::midi`]).
    pub fn midi(&mut self, message: &Message<'_>) -> Outcome {
        with_effect!(self, effect => effect.midi(message))
    }

    /// The channels whose taps the effect wants next ([`Effect::reads`]).
    #[must_use]
    pub fn reads(&self) -> u8 {
        with_effect!(self, effect => effect.reads())
    }

    /// The take mask ([`Effect::take`]).
    #[must_use]
    pub fn take(&self) -> u8 {
        with_effect!(self, effect => effect.take())
    }

    /// Whether the effect makes silence from silence ([`Effect::is_idle`]).
    #[must_use]
    pub fn is_idle(&self) -> bool {
        with_effect!(self, effect => effect.is_idle())
    }

    /// The samples after which silent inputs give exact silence
    /// ([`Effect::tail`]).
    #[must_use]
    pub fn tail(&self) -> Option<u32> {
        with_effect!(self, effect => effect.tail())
    }

    /// Releases the effect's notes and empties its memory behind its fade
    /// ([`Effect::release`]).
    pub fn release(&mut self) {
        with_effect!(self, effect => effect.release());
    }

    /// The effect's meter ([`Effect::meter`]).
    #[must_use]
    pub fn meter(&self) -> Meter {
        with_effect!(self, effect => effect.meter())
    }
}
