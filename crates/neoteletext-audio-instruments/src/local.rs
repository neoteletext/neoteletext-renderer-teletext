//! A local sound's instrument (`neoteletext-common/docs/page-rules.md`,
//! RULE-60, RULE-62): the instrument of any synthesizer family, made from
//! what a local sound's start names (the family's codec code, its variant
//! and its option), started with the sound's banks and its setup block,
//! and then played a message at a time as a page's rules and scripts send
//! them: a channel message ([`Local::channel_message`]) or one system
//! exclusive message ([`Local::system_exclusive`]). The synth6581 family,
//! which has no notes, is played by ASID's register data messages alone
//! (`synth6581-synth8580.md`, S6581-2, S6581-52).
//!
//! It is what a receiver's sound output stage holds for each local sound
//! and renders in its audio callback: [`Local`] is an
//! [`Instrument`], so it is given messages, rendered in calls of any
//! length and metered ([`Instrument::meter`], RULE-31) as every family is.
//! Nothing here allocates, waits or computes in floating point.
//!
//! An effect is a local sound too (`neoteletext-common/docs/audio/effects.md`
//! section 2 item 1), behind the feature `effects`: `Local::effect` makes
//! one over the storage its caller allocates, which is why [`Local`] is
//! generic over storage, and `Local::render_effect` renders it from the
//! taps of the channels below its own. An instrument needs no storage, and
//! [`Local::new`] makes one with none.

#[cfg(feature = "effects")]
use crate::effects;
use crate::midi::block::{carried_real_time, whole_system_exclusive};
use crate::midi::{Banks, Instrument, Message, Meter, Outcome, Played, play_block, rule_message};
#[cfg(feature = "synth7")]
use crate::synth7;
#[cfg(feature = "synth8")]
use crate::synth8;
#[cfg(feature = "synth53")]
use crate::synth53;
#[cfg(feature = "synth80")]
use crate::synth80;
#[cfg(feature = "synth106")]
use crate::synth106;
#[cfg(feature = "synth303")]
use crate::synth303;
#[cfg(feature = "synth808")]
use crate::synth808;
#[cfg(feature = "synth6581")]
use crate::synth6581;
#[cfg(feature = "synthd")]
use crate::synthd;

/// Storage of no cells: an instrument's, which needs none.
pub type NoCells = [i16; 0];
/// Storage of no words: an instrument's, which needs none.
pub type NoWords = [i32; 0];

/// The instrument of one local sound: the family's, behind its front end;
/// or an effect, over the storage `C` and `W` its caller gives it.
#[derive(Clone, Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "a local sound's instrument is held in place: the crate has no allocator to box it with, and the holder needs room for the largest"
)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub enum Local<C = NoCells, W = NoWords> {
    /// synth6581 or synth8580, played by ASID register writes.
    #[cfg(feature = "synth6581")]
    synth6581(synth6581::midi::Midi),
    /// synth7.
    #[cfg(feature = "synth7")]
    synth7(synth7::midi::Midi),
    /// synth106 or synth60.
    #[cfg(feature = "synth106")]
    synth106(synth106::midi::Midi),
    /// synthd.
    #[cfg(feature = "synthd")]
    synthd(synthd::midi::Midi),
    /// synth53, synth52 or synth51.
    #[cfg(feature = "synth53")]
    synth53(synth53::midi::Midi),
    /// synth8.
    #[cfg(feature = "synth8")]
    synth8(synth8::midi::Midi),
    /// synth80.
    #[cfg(feature = "synth80")]
    synth80(synth80::midi::Midi),
    /// synth303.
    #[cfg(feature = "synth303")]
    synth303(synth303::midi::Midi),
    /// synth808.
    #[cfg(feature = "synth808")]
    synth808(synth808::midi::Midi),
    /// An effect (effects.md).
    #[cfg(feature = "effects")]
    Effect(effects::AnyEffect<C, W>),
    /// Never made: holds the storage types where no effect is built.
    #[cfg(not(feature = "effects"))]
    #[doc(hidden)]
    Unused(core::convert::Infallible, core::marker::PhantomData<(C, W)>),
}

/// Does `$then` with the [`Instrument`] `$value` holds, whichever it is,
/// bound to `$instrument`, or `$otherwise` with the effect it holds,
/// bound to `$effect`.
macro_rules! with_instrument {
    ($value:expr, $instrument:ident => $then:expr, $effect:ident => $otherwise:expr) => {
        match $value {
            #[cfg(feature = "synth6581")]
            Local::synth6581($instrument) => $then,
            #[cfg(feature = "synth7")]
            Local::synth7($instrument) => $then,
            #[cfg(feature = "synth106")]
            Local::synth106($instrument) => $then,
            #[cfg(feature = "synthd")]
            Local::synthd($instrument) => $then,
            #[cfg(feature = "synth53")]
            Local::synth53($instrument) => $then,
            #[cfg(feature = "synth8")]
            Local::synth8($instrument) => $then,
            #[cfg(feature = "synth80")]
            Local::synth80($instrument) => $then,
            #[cfg(feature = "synth303")]
            Local::synth303($instrument) => $then,
            #[cfg(feature = "synth808")]
            Local::synth808($instrument) => $then,
            #[cfg(feature = "effects")]
            Local::Effect($effect) => $otherwise,
            #[cfg(not(feature = "effects"))]
            Local::Unused(never, _) => match *never {},
        }
    };
}

impl Local {
    /// The instrument a local sound's start names, new, with no storage:
    /// [`Local::instrument`]'s.
    #[must_use]
    pub fn new(code: u8, variant: u8, option: u8, split: u8) -> Option<Self> {
        Self::instrument(code, variant, option, split)
    }
}

impl<C, W> Local<C, W> {
    /// The instrument a local sound's start names, new (MIDI-3): the family
    /// of codec code `code`, 12 to 18, 20 or 21; its `variant` (0, or 1 for
    /// synth8580, synth60 and synth52, 2 for synth51); for the synth6581
    /// family its clock `option` ([`synth6581::ChipClock::from_code`]:
    /// `synth6581::interface::CLOCK_PAL` or `CLOCK_NTSC`, S6581-39); and
    /// for synth8 its key mode `option`
    /// (`synth8::interface::KEY_MODE_WHOLE` and the others) and its split
    /// point `split`, a MIDI key. A new chip is reset (S6581-36). `None`
    /// for a code that is no family's or an effect's (`Local::effect` makes
    /// those); for a variant or an option the family does not have; and
    /// for a family this build leaves out.
    #[must_use]
    pub fn instrument(code: u8, variant: u8, option: u8, split: u8) -> Option<Self> {
        // Each is read by the families that have it, where they are built.
        let _ = (option, split);
        match (code, variant) {
            #[cfg(feature = "synth6581")]
            (crate::midi::family::synth6581, variant) => {
                let model = synth6581::Variant::from_code(variant)?;
                Some(Self::synth6581(synth6581::midi::Midi::new(model, synth6581::ChipClock::from_code(option)?)))
            }
            #[cfg(feature = "synth7")]
            (crate::midi::family::synth7, 0) => Some(Self::synth7(synth7::midi::Midi::new())),
            #[cfg(feature = "synth106")]
            (crate::midi::family::synth106, 0 | 1) => {
                let model = if variant == 0 { synth106::Model::synth106 } else { synth106::Model::synth60 };
                Some(Self::synth106(synth106::midi::Midi::new(synth106::synth106::new(model))))
            }
            #[cfg(feature = "synthd")]
            (crate::midi::family::synthd, 0) => Some(Self::synthd(synthd::midi::Midi::new(synthd::synthd::new()))),
            #[cfg(feature = "synth53")]
            (crate::midi::family::synth53, variant) => {
                let model = synth53::Model::of(synth53::interface::Variant::from_tag(variant)?);
                Some(Self::synth53(synth53::midi::Midi::new(synth53::synth53::new(model))))
            }
            #[cfg(feature = "synth8")]
            (crate::midi::family::synth8, 0) => {
                let mut synth = synth8::synth8::new();
                synth.set_key_mode(synth8::KeyMode::from_code(option)?);
                synth.set_split(split.min(crate::midi::DATA_MAX));
                Some(Self::synth8(synth8::midi::Midi::new(synth)))
            }
            #[cfg(feature = "synth80")]
            (crate::midi::family::synth80, 0) => Some(Self::synth80(synth80::midi::Midi::new(synth80::synth80::new()))),
            #[cfg(feature = "synth303")]
            (crate::midi::family::synth303, 0) => {
                Some(Self::synth303(synth303::midi::Midi::new(synth303::synth303::new())))
            }
            #[cfg(feature = "synth808")]
            (crate::midi::family::synth808, 0) => {
                Some(Self::synth808(synth808::midi::Midi::new(synth808::synth808::new())))
            }
            _ => None,
        }
    }
}

#[cfg(feature = "effects")]
impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Local<C, W> {
    /// The effect of `family` for its setup block `setup`, over `cells`
    /// and `words`, each the size [`effects::Family::storage`] gives for
    /// that setup's messages ([`effects::SetupMessages`]); `None` where
    /// either is not. Its setup is then applied by [`Local::start_with`],
    /// as any local sound's is.
    #[must_use]
    pub fn effect(family: effects::Family, setup: &[u8], cells: C, words: W) -> Option<Self> {
        effects::AnyEffect::new(family, effects::SetupMessages::read(setup).as_slice(), cells, words).map(Self::Effect)
    }

    /// Renders the next `out.len()` samples from `taps`, each channel's
    /// tap samples aligned at their end with `out`'s
    /// ([`effects::Effect::render`]). An instrument renders as
    /// [`Instrument::render`] does and hears no tap.
    pub fn render_effect(&mut self, taps: &[&[i16]; effects::CHANNELS], out: &mut [i16]) {
        with_instrument!(self, instrument => instrument.render(out), effect => effect.render(taps, out));
    }

    /// The channels whose taps the sound wants with its next block, as a
    /// channel mask ([`effects::Effect::reads`]); none for an instrument.
    #[must_use]
    pub fn reads(&self) -> u8 {
        with_instrument!(self, _instrument => 0, effect => effect.reads())
    }

    /// The sound's take mask ([`effects::Effect::take`]); none for an
    /// instrument.
    #[must_use]
    pub fn take(&self) -> u8 {
        with_instrument!(self, _instrument => 0, effect => effect.take())
    }

    /// The effect this sound is, if it is one.
    #[must_use]
    pub fn as_effect(&self) -> Option<&effects::AnyEffect<C, W>> {
        with_instrument!(self, _instrument => None, effect => Some(effect))
    }

    /// Renders the next `out.len()` samples from `taps`, as
    /// [`Local::render_effect`] does, with the messages `placed` given each
    /// at its sample ([`crate::placed::place`]; `script-api.md` section
    /// 3.5.3, gap M2): each segment hears its own part of every tap. Answers
    /// how many of `placed` were given; those from the first whose sample is
    /// at or past `out.len()` are left for the next pull.
    pub fn render_effect_placed<P>(
        &mut self,
        taps: &[&[i16]; effects::CHANNELS],
        out: &mut [i16],
        placed: &[P],
        offset_of: impl Fn(&P) -> usize,
        give: impl FnMut(&mut Self, &P),
    ) -> usize {
        let length = out.len();
        crate::placed::place(
            self,
            length,
            placed,
            offset_of,
            |local, range| {
                let parts: [&[i16]; effects::CHANNELS] = core::array::from_fn(|channel| {
                    taps.get(channel).map_or(&[][..], |tap| crate::placed::tap_part(tap, length, range.clone()))
                });
                if let Some(segment) = out.get_mut(range) {
                    local.render_effect(&parts, segment);
                }
            },
            give,
        )
    }
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Local<C, W> {
    /// Starts the instrument with the sound's banks and applies its setup
    /// block (RULE-60): an event list (MIDI-23) whose every event is given
    /// in order, whatever its tick, before any sample is rendered. Answers
    /// what the setup held, for the receiver's counts (MIDI-123); a patch
    /// the start refused (MIDI-63) is counted among its patches refused.
    pub fn start_with(&mut self, banks: &Banks<'_>, setup: &[u8]) -> Played {
        let started = self.start(banks);
        // With no samples to render, every event is applied at once.
        let mut played = play_block(self, setup, banks, &mut []);
        if started == Outcome::PatchRefused {
            played.patches_refused = played.patches_refused.saturating_add(1);
        }
        played
    }

    /// Gives the instrument the channel message of a rule's `midi` action
    /// (RULE-21): note off, note on, polyphonic key pressure, control
    /// change, program change, channel pressure (the last two without
    /// their second data byte) or pitch bend, each data byte 0 to 127
    /// ([`rule_message`]). Any other status, and a data byte above 127, is
    /// passed over and changes nothing; a family that does not act on a
    /// pressure counts it as ignored (MIDI-34).
    pub fn channel_message(&mut self, status: u8, data1: u8, data2: u8, banks: &Banks<'_>) -> Outcome {
        match rule_message(status, data1, data2) {
            Some(message) => self.midi(&Message::Channel(message), banks),
            None => Outcome::PassedOver,
        }
    }

    /// Gives the instrument one system exclusive message of its family's
    /// adopted interface (RULE-60; `neoteletext-common/docs/script-api.md`
    /// sections 3.5.4 and 3.5.5): synth7's voice and parameter messages, the
    /// synth106 family's patch and manual messages, the synth53 family's
    /// dumps, or the synth6581 family's ASID register data. `bytes` are
    /// every byte after the message's `0xF0`, as a block's system exclusive
    /// event holds them (MIDI-27): 1 to
    /// [`crate::midi::MOST_SYSTEM_EXCLUSIVE_BYTES`] bytes, the last `0xF7`
    /// and every other a data byte. Bytes that are not one whole message
    /// are passed over and change nothing; a whole message is given to the
    /// instrument as a block's would be, and one its family does not take
    /// is passed over there.
    pub fn system_exclusive(&mut self, bytes: &[u8], banks: &Banks<'_>) -> Outcome {
        if !whole_system_exclusive(bytes) {
            return Outcome::PassedOver;
        }
        self.midi(&Message::SystemExclusive(bytes), banks)
    }

    /// Gives the instrument one system real-time message from a page's
    /// script (`script-api.md` section 3.5.7, gap M5): the timing clock,
    /// start, continue or stop, which synth8's and synth60's arpeggiators
    /// follow (`synth8.md` S8-33, `synth106-synth60.md` S106-42), the same
    /// four a block carries (MIDI-8, MIDI-23). Any other byte is passed
    /// over and changes nothing; a family that does not take them counts
    /// each as ignored.
    pub fn real_time(&mut self, byte: u8, banks: &Banks<'_>) -> Outcome {
        if !carried_real_time(byte) {
            return Outcome::PassedOver;
        }
        self.midi(&Message::RealTime(byte), banks)
    }

    /// Renders the next `out.len()` samples with the messages `placed`
    /// given each at its sample, from the pull's first (`script-api.md`
    /// section 3.5.3, gap M2): the instrument is rendered up to a message's
    /// sample, given the message by `give` (a channel message, a system
    /// exclusive message, a real-time message, or a release, as the caller
    /// holds it), and rendered on from there ([`crate::placed::place`]). A
    /// note placed at sample 480 is heard from sample 480, exactly as if the
    /// pull had been rendered in two calls around it. Answers how many of
    /// `placed` were given; those from the first whose sample is at or past
    /// `out.len()` are left for the next pull. An effect renders here with
    /// silent taps ([`Instrument::render`]); `render_effect_placed` gives it
    /// its taps.
    pub fn render_placed<P>(
        &mut self,
        out: &mut [i16],
        placed: &[P],
        offset_of: impl Fn(&P) -> usize,
        give: impl FnMut(&mut Self, &P),
    ) -> usize {
        let length = out.len();
        crate::placed::place(
            self,
            length,
            placed,
            offset_of,
            |local, range| {
                if let Some(segment) = out.get_mut(range) {
                    local.render(segment);
                }
            },
            give,
        )
    }

    /// Releases every note, lifts the sustain pedal on every part and
    /// clears every parameter selection: a local sound ends "with all notes
    /// released" (RULE-60). It is [`Instrument::lost`]; an effect's memory
    /// is emptied besides, behind its fade (`effects::Effect::release`).
    pub fn release_all(&mut self) {
        self.lost();
    }
}

impl<C: AsMut<[i16]>, W: AsMut<[i32]>> Instrument for Local<C, W> {
    /// An effect has no patch and no bank: it starts as it is.
    fn start(&mut self, banks: &Banks<'_>) -> Outcome {
        with_instrument!(self, instrument => instrument.start(banks), _effect => {
            let _ = banks;
            Outcome::Applied
        })
    }

    fn midi(&mut self, message: &Message<'_>, banks: &Banks<'_>) -> Outcome {
        // An effect has no bank to read.
        with_instrument!(self, instrument => instrument.midi(message, banks), effect => {
            let _ = banks;
            effect.midi(message)
        })
    }

    fn lost(&mut self) {
        with_instrument!(self, instrument => instrument.lost(), effect => effect.release());
    }

    /// An effect renders here with silent taps: what it makes from no
    /// input (`Local::render_effect` gives it its taps).
    fn render(&mut self, out: &mut [i16]) {
        with_instrument!(self, instrument => instrument.render(out), effect => effect.render(&[&[]; NO_TAPS], out));
    }

    fn meter(&self, part: u8) -> Meter {
        // An effect is one part, whatever the channel.
        with_instrument!(self, instrument => instrument.meter(part), effect => {
            let _ = part;
            effect.meter()
        })
    }

    /// The family's voices (DEC-7888); an effect is one.
    fn polyphony(&self) -> u8 {
        with_instrument!(self, instrument => instrument.polyphony(), _effect => 1)
    }

    /// The family's own limit on the voices sounding at once (DEC-7888's
    /// step (a)); an effect has no voices to limit.
    fn set_most_voices(&mut self, most: u8) {
        with_instrument!(self, instrument => instrument.set_most_voices(most), _effect => {
            let _ = most;
        });
    }
}

/// The channels of silent taps an effect renders from without them.
#[cfg(feature = "effects")]
const NO_TAPS: usize = effects::CHANNELS;
