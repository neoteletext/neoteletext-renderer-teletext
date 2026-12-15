//! The effect families, by name, and an effect of any of them.
//!
//! Each family is in [`Family`] and [`AnyEffect`] with its kernel behind
//! the feature of its name. [`Family::PassThrough`] is for testing the path
//! alone.

#[cfg(feature = "bandvocoder")]
use super::bandvocoder::bandvocoder;
#[cfg(feature = "graphicequaliser")]
use super::graphicequaliser::graphicequaliser;
#[cfg(feature = "hallreverb")]
use super::hallreverb::hallreverb;
use super::interface::Kind;
use super::passthrough::PassThrough;
#[cfg(feature = "tapeecho")]
use super::tapeecho::tapeecho;
use super::{CHANNELS, Effect, Kernel, Storage};
use crate::midi::{ChannelMessage, Message, Meter, Outcome, status};

/// An effect family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub enum Family {
    /// The pass-through ([`super::passthrough`]): for testing the path
    /// alone.
    PassThrough,
    /// The tape echo, `tapeecho`.
    #[cfg(feature = "tapeecho")]
    tapeecho,
    /// The hall reverb ([`super::hallreverb`]).
    #[cfg(feature = "hallreverb")]
    hallreverb,
    /// The channel vocoder ([`super::bandvocoder`]).
    #[cfg(feature = "bandvocoder")]
    bandvocoder,
    /// The ten-band graphic equaliser ([`super::graphicequaliser`]).
    #[cfg(feature = "graphicequaliser")]
    graphicequaliser,
}

/// Every family this build has.
pub const FAMILIES: &[Family] = &[
    Family::PassThrough,
    #[cfg(feature = "tapeecho")]
    Family::tapeecho,
    #[cfg(feature = "hallreverb")]
    Family::hallreverb,
    #[cfg(feature = "bandvocoder")]
    Family::bandvocoder,
    #[cfg(feature = "graphicequaliser")]
    Family::graphicequaliser,
];

impl Family {
    /// The family's settings' kind; `None` for the pass-through, which has
    /// no settings of its own.
    #[must_use]
    pub const fn kind(self) -> Option<Kind> {
        match self {
            Self::PassThrough => None,
            #[cfg(feature = "tapeecho")]
            Self::tapeecho => Some(Kind::tapeecho),
            #[cfg(feature = "hallreverb")]
            Self::hallreverb => Some(Kind::hallreverb),
            #[cfg(feature = "bandvocoder")]
            Self::bandvocoder => Some(Kind::bandvocoder),
            #[cfg(feature = "graphicequaliser")]
            Self::graphicequaliser => Some(Kind::graphicequaliser),
        }
    }

    /// The family's name (effects.md EFX-6).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PassThrough => "passthrough",
            #[cfg(feature = "tapeecho")]
            Self::tapeecho => "tapeecho",
            #[cfg(feature = "hallreverb")]
            Self::hallreverb => "hallreverb",
            #[cfg(feature = "bandvocoder")]
            Self::bandvocoder => "bandvocoder",
            #[cfg(feature = "graphicequaliser")]
            Self::graphicequaliser => "graphicequaliser",
        }
    }

    /// The family named `name` ([`Family::name`]).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        FAMILIES.iter().copied().find(|family| family.name() == name)
    }

    /// The storage the family's kernel needs for the setup `setup`, the
    /// messages given before the start, whose control changes that size
    /// memory are read; every other message leaves the default.
    #[must_use]
    pub fn storage(self, setup: &[ChannelMessage]) -> Storage {
        match self {
            Self::PassThrough => {
                PassThrough::<[i16; 0], [i32; 0]>::storage(&setup_of::<PassThrough<[i16; 0], [i32; 0]>>(setup))
            }
            #[cfg(feature = "tapeecho")]
            Self::tapeecho => tapeecho::<[i16; 0], [i32; 0]>::storage(&setup_of::<tapeecho<[i16; 0], [i32; 0]>>(setup)),
            #[cfg(feature = "hallreverb")]
            Self::hallreverb => {
                hallreverb::<[i16; 0], [i32; 0]>::storage(&setup_of::<hallreverb<[i16; 0], [i32; 0]>>(setup))
            }
            #[cfg(feature = "bandvocoder")]
            Self::bandvocoder => {
                bandvocoder::<[i16; 0], [i32; 0]>::storage(&setup_of::<bandvocoder<[i16; 0], [i32; 0]>>(setup))
            }
            #[cfg(feature = "graphicequaliser")]
            Self::graphicequaliser => graphicequaliser::<[i16; 0], [i32; 0]>::storage(&setup_of::<
                graphicequaliser<[i16; 0], [i32; 0]>,
            >(setup)),
        }
    }
}

/// The setup a kernel reads from the control changes of `setup`, in order.
fn setup_of<K: Kernel>(setup: &[ChannelMessage]) -> K::Setup {
    let mut read = K::Setup::default();
    for message in setup.iter().filter(|message| message.kind() == status::CONTROL_CHANGE) {
        K::setup(&mut read, message.data1, message.data2);
    }
    read
}

/// An effect of any family over storage `C` and `W`, which its caller
/// allocates to the size [`Family::storage`] gives.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant, reason = "an effect is held in place: the crate has no allocator to box it with")]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub enum AnyEffect<C, W> {
    /// The pass-through.
    PassThrough(Effect<PassThrough<C, W>>),
    /// The tape echo.
    #[cfg(feature = "tapeecho")]
    tapeecho(Effect<tapeecho<C, W>>),
    /// The hall reverb.
    #[cfg(feature = "hallreverb")]
    hallreverb(Effect<hallreverb<C, W>>),
    /// The channel vocoder.
    #[cfg(feature = "bandvocoder")]
    bandvocoder(Effect<bandvocoder<C, W>>),
    /// The ten-band graphic equaliser.
    #[cfg(feature = "graphicequaliser")]
    graphicequaliser(Effect<graphicequaliser<C, W>>),
}

/// Does `$then` with the [`Effect`] `$value` holds, bound to `$effect`.
macro_rules! with_effect {
    ($value:expr, $effect:ident => $then:expr) => {
        match $value {
            AnyEffect::PassThrough($effect) => $then,
            #[cfg(feature = "tapeecho")]
            AnyEffect::tapeecho($effect) => $then,
            #[cfg(feature = "hallreverb")]
            AnyEffect::hallreverb($effect) => $then,
            #[cfg(feature = "bandvocoder")]
            AnyEffect::bandvocoder($effect) => $then,
            #[cfg(feature = "graphicequaliser")]
            AnyEffect::graphicequaliser($effect) => $then,
        }
    };
}

/// The effect of `K` for setup `setup` over `cells` and `words`.
fn made<K: Kernel>(setup: &[ChannelMessage], cells: K::Cells, words: K::Words) -> Option<Effect<K>> {
    K::new(&setup_of::<K>(setup), cells, words).map(Effect::new)
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> AnyEffect<C, W> {
    /// The effect of `family` for setup `setup` over `cells` and `words`,
    /// each the size [`Family::storage`] gives for that setup, or `None`
    /// where either is not. The setup's messages are not yet applied: the
    /// caller gives them to the effect ([`AnyEffect::midi`]) before it
    /// renders.
    #[must_use]
    pub fn new(family: Family, setup: &[ChannelMessage], cells: C, words: W) -> Option<Self> {
        match family {
            Family::PassThrough => made::<PassThrough<C, W>>(setup, cells, words).map(Self::PassThrough),
            #[cfg(feature = "tapeecho")]
            Family::tapeecho => made::<tapeecho<C, W>>(setup, cells, words).map(Self::tapeecho),
            #[cfg(feature = "hallreverb")]
            Family::hallreverb => made::<hallreverb<C, W>>(setup, cells, words).map(Self::hallreverb),
            #[cfg(feature = "bandvocoder")]
            Family::bandvocoder => made::<bandvocoder<C, W>>(setup, cells, words).map(Self::bandvocoder),
            #[cfg(feature = "graphicequaliser")]
            Family::graphicequaliser => made::<graphicequaliser<C, W>>(setup, cells, words).map(Self::graphicequaliser),
        }
    }

    /// The family.
    #[must_use]
    pub const fn family(&self) -> Family {
        match self {
            Self::PassThrough(_) => Family::PassThrough,
            #[cfg(feature = "tapeecho")]
            Self::tapeecho(_) => Family::tapeecho,
            #[cfg(feature = "hallreverb")]
            Self::hallreverb(_) => Family::hallreverb,
            #[cfg(feature = "bandvocoder")]
            Self::bandvocoder(_) => Family::bandvocoder,
            #[cfg(feature = "graphicequaliser")]
            Self::graphicequaliser(_) => Family::graphicequaliser,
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
