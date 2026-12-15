//! One synthesizer sound's state as a page's rules read it
//! (`neoteletext-common/docs/page-rules.md`, RULE-28 to RULE-30): the
//! family's tracker, which holds its patch fields, and the performance
//! state every family that plays notes shares, both fed with every message
//! given to the sound, in order.
//!
//! A receiver keeps a [`Watched`] beside each synthesizer sound whose page
//! has rules that read it (RULE-30): for a local sound it is fed the
//! sound's setup block and then every MIDI message the rules send it, so a
//! value is read with no question put to the instrument. It holds no
//! synthesis code and needs only the families' interface modules (the
//! feature `interface`, which holds every family's), so the server, which
//! turns a field's name into its number, reads the same tables through
//! [`fields`].

use crate::midi::block::{Events, Read, whole_system_exclusive};
use crate::midi::{Banks, MOST_SYSTEM_EXCLUSIVE_BYTES, Message, PatchField, Performance, class, family, rule_message};

use crate::effects::interface as effect;
use crate::synth7::interface as synth7;
use crate::synth8::interface as synth8;
use crate::synth53::interface as synth53;
use crate::synth80::interface as synth80;
use crate::synth106::interface as synth106;
use crate::synth303::interface as synth303;
use crate::synth808::interface as synth808;
use crate::synth6581::interface as synth6581;
use crate::synthd::interface as synthd;

/// The variant of the synth6581 family's that is synth8580, of the synth106
/// family's that is synth60 (RULE-28: "the low byte the variant").
const SECOND_VARIANT: u8 = 1;

/// The family's tracker of one sound: the state a sender tracks (MIDI-94).
#[derive(Clone, Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "a sound's tracker is held in place: the crate has no allocator to box it with, and synth7's sixteen voices are the largest"
)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
enum Tracker {
    /// The synth6581 family: the chip's registers.
    synth6581(synth6581::Tracker),
    /// synth7: sixteen parts.
    synth7(synth7::Tracker),
    /// synth106 or synth60: one panel.
    synth106(synth106::Tracker),
    /// synthd: one panel.
    synthd(synthd::Tracker),
    /// The synth53 family: one part.
    synth53(synth53::Tracker),
    /// synth8: two halves.
    synth8(synth8::Tracker),
    /// synth80: one patch.
    synth80(synth80::Tracker),
    /// synth303: one panel.
    synth303(synth303::Tracker),
    /// synth808: one panel.
    synth808(synth808::Tracker),
    /// An effect (effects.md): its settings.
    Effect(effect::Tracker),
}

/// The readable patch fields of the family of codec code `code` and variant
/// `variant` (RULE-29; appendix A of page-rules.md), a field's number being
/// its place; `None` for a code that is no family's, a variant the family
/// does not have, or a family this build leaves out.
///
/// These are the patch's fields alone: the leading part of [`settings`],
/// without the settings no patch holds that the devices' core appends to
/// synth106's, synth60's and synth8's tables for a script (portamento, the
/// arpeggio and its clock, the halves' live controls; `script-api.md`
/// section 3.5.7, DEC-7904), which appendix A, the server's schema at
/// version 13, does not have.
#[must_use]
pub fn fields(code: u8, variant: u8) -> Option<&'static [PatchField]> {
    match (code, variant) {
        (family::synth106, 0) => Some(synth106_patch_fields(synth106::Model::synth106)),
        (family::synth106, SECOND_VARIANT) => Some(synth106_patch_fields(synth106::Model::synth60)),
        (family::synth8, 0) => synth8::PARAMETERS.get(..synth8::PATCH_BYTES),
        // An effect's rules read the graphic equaliser's bands as their
        // controllers' values (`graphicequaliser.md` GEQ-10).
        (code, 0) if effect::kind_of_code(code).is_some() => effect::rule_fields_of_code(code),
        _ => settings(code, variant),
    }
}

/// The leading fields of `model`'s table that a patch holds: every one
/// before the first live setting, which the core places last.
fn synth106_patch_fields(model: synth106::Model) -> &'static [PatchField] {
    let table = synth106::parameters(model);
    let patch = (0..table.len())
        .take_while(|&number| u16::try_from(number).is_ok_and(|number| !synth106::is_live(model, number)))
        .count();
    table.get(..patch).unwrap_or(table)
}

/// Every setting of the family of codec code `code` and variant `variant`
/// as a page's script names it (`script-api.md` section 3.5.7): the
/// devices' core's table, [`fields`] followed by the settings no patch
/// holds; `None` as for [`fields`].
#[must_use]
pub fn settings(code: u8, variant: u8) -> Option<&'static [PatchField]> {
    match (code, variant) {
        (family::synth6581, 0 | SECOND_VARIANT) => Some(&synth6581::PARAMETERS),
        (family::synth7, 0) => Some(&synth7::PARAMETERS),
        (family::synth106, 0) => Some(synth106::parameters(synth106::Model::synth106)),
        (family::synth106, SECOND_VARIANT) => Some(synth106::parameters(synth106::Model::synth60)),
        (family::synthd, 0) => Some(&synthd::PARAMETERS),
        (family::synth53, variant) if synth53::Variant::from_tag(variant).is_some() => Some(&synth53::PARAMETERS),
        (family::synth8, 0) => Some(&synth8::PARAMETERS),
        (family::synth80, 0) => Some(&synth80::PARAMETERS),
        (family::synth303, 0) => Some(&synth303::PARAMETERS),
        (family::synth808, 0) => Some(&synth808::PARAMETERS),
        (code, 0) => effect::parameters_of_code(code),
        _ => None,
    }
}

/// The most bytes of one system exclusive message of the family of codec
/// code `code`, from its `0xF0` to its `0xF7` (`script-api.md`,
/// `MOST_MESSAGE_BYTES`; DEC-7904 item 13, gap M7): the largest its own
/// interface defines, 4,104 for synth7's 32-voice dump (`synth7.md`
/// S7-41), and for every other family a block's bound, 256.
#[must_use]
pub const fn most_message_bytes(code: u8) -> usize {
    match code {
        family::synth7 => crate::synth7::patch::SYSEX_BYTES,
        _ => MOST_SYSTEM_EXCLUSIVE_BYTES,
    }
}
const _: () = assert!(most_message_bytes(family::synth7) == 4_104 && most_message_bytes(family::synth8) == 256);

/// Whether `message`, a whole system exclusive message from its `0xF0` to
/// its `0xF7`, is one the family of codec code `code` takes as the bank
/// its programs choose among rather than as a message (`script-api.md`
/// section 3.5.7, `synth7.bank`; DEC-7904 item 13, gap M7): synth7's 32-voice
/// dump whose frame its check passes (S7-41, S7-45). A page's sound helper
/// holds such a message as the local sound's bank and gives it with every
/// message after; no other family has one.
#[must_use]
pub fn bank_message(code: u8, message: &[u8]) -> bool {
    code == family::synth7
        && message.len() <= most_message_bytes(code)
        && crate::synth7::sysex::check_bank_dump(message).is_ok()
}

/// Whether the family of codec code `code` and variant `variant` acts on
/// `message`, by its own interface's check: the check the server makes of
/// every event (`server.md`, SRV-24), and a page's script of every message
/// before it is sent to a local sound (`neoteletext-common/docs/
/// script-api.md` section 3.5.1). A system exclusive message is every
/// byte after its `0xF0` (MIDI-27). False for a code that is no family's
/// or effect's, a variant the family does not have, and every message of a
/// family this build leaves out.
#[must_use]
pub fn accepts(code: u8, variant: u8, message: &Message<'_>) -> bool {
    if fields(code, variant).is_none() {
        return false;
    }
    match code {
        family::synth6581 => synth6581::accepts(message).is_ok(),
        family::synth7 => synth7::accepts(message),
        family::synth106 => {
            let model = if variant == 0 { synth106::Model::synth106 } else { synth106::Model::synth60 };
            synth106::accepts(model, message)
        }
        family::synthd => synthd::accepts(message),
        family::synth53 => synth53::accepts(message),
        family::synth8 => synth8::accepts(message).is_ok(),
        family::synth80 => synth80::accepts(message),
        family::synth303 => synth303::accepts(message),
        family::synth808 => synth808::accepts(message),
        code => effect::accepts_of_code(code, message),
    }
}

/// One synthesizer sound's state as a page's rules read it.
#[derive(Clone, Debug)]
pub struct Watched {
    code: u8,
    variant: u8,
    performance: Performance,
    tracker: Tracker,
}

impl Watched {
    /// The state of a sound of the family of codec code `code` and variant
    /// `variant` at its start, with the sound's banks (MIDI-61): `None`
    /// wherever [`fields`] is.
    #[must_use]
    pub fn new(code: u8, variant: u8, banks: &Banks<'_>) -> Option<Self> {
        fields(code, variant)?;
        let tracker = match code {
            family::synth6581 => Tracker::synth6581(synth6581::Tracker::new()),
            family::synth7 => Tracker::synth7(synth7::Tracker::new(banks)),
            family::synth106 => {
                let model = if variant == 0 { synth106::Model::synth106 } else { synth106::Model::synth60 };
                let mut tracker = synth106::Tracker::new(model);
                tracker.start(banks);
                Tracker::synth106(tracker)
            }
            family::synthd => Tracker::synthd(synthd::Tracker::new(banks)),
            family::synth53 => {
                let mut part = synth53::Tracker::new(synth53::Variant::from_tag(variant)?);
                part.start(banks);
                Tracker::synth53(part)
            }
            family::synth8 => Tracker::synth8(synth8::Tracker::new()),
            family::synth80 => Tracker::synth80(synth80::Tracker::new()),
            family::synth303 => Tracker::synth303(synth303::Tracker::new()),
            family::synth808 => Tracker::synth808(synth808::Tracker::new()),
            code => Tracker::Effect(effect::Tracker::new(code)?),
        };
        Some(Self { code, variant, performance: Performance::new(), tracker })
    }

    /// The family's codec code.
    #[must_use]
    pub const fn code(&self) -> u8 {
        self.code
    }

    /// The variant of the family.
    #[must_use]
    pub const fn variant(&self) -> u8 {
        self.variant
    }

    /// The family's readable patch fields ([`fields`]).
    #[must_use]
    pub fn fields(&self) -> &'static [PatchField] {
        fields(self.code, self.variant).unwrap_or(&[])
    }

    /// Takes one message given to the sound, with the sound's banks for a
    /// program change. A message the family does not take changes nothing
    /// of its patch.
    pub fn take(&mut self, message: &Message<'_>, banks: &Banks<'_>) {
        if let Message::Channel(channel) = message {
            self.performance.take(*channel);
        }
        match &mut self.tracker {
            Tracker::synth6581(tracker) => {
                if let Message::SystemExclusive(after_start) = message
                    && let Ok(asid) = synth6581::read(after_start)
                {
                    tracker.take(&asid);
                }
            }
            Tracker::synth7(tracker) => tracker.take(message, banks),
            Tracker::synth106(tracker) => {
                tracker.take(message, banks);
            }
            Tracker::synthd(tracker) => tracker.take(message, banks),
            Tracker::synth53(part) => {
                part.take(message, banks);
            }
            Tracker::synth8(tracker) => tracker.take(message),
            Tracker::synth80(tracker) => tracker.take(message),
            Tracker::synth303(tracker) => tracker.take(message),
            Tracker::synth808(tracker) => tracker.take(message),
            Tracker::Effect(tracker) => {
                if let Message::Channel(channel) = message {
                    tracker.take(*channel);
                }
            }
        }
    }

    /// Takes every event of a block's event list, in order (MIDI-23): a
    /// local sound's setup (RULE-60), or a block the instrument was given.
    /// What the reader passes over or finds malformed is passed over here
    /// too.
    pub fn take_block(&mut self, block: &[u8], banks: &Banks<'_>) {
        for read in Events::new(block) {
            if let Read::Event(event) = read {
                self.take(&event.message, banks);
            }
        }
    }

    /// Takes the channel message of a rule's `midi` action (RULE-21): a
    /// status byte and its data bytes ([`rule_message`]), as the local
    /// sound's instrument takes it
    /// (`local::Local::channel_message`). Bytes that are none of
    /// the messages a rule may send change nothing.
    pub fn channel_message(&mut self, status: u8, data1: u8, data2: u8, banks: &Banks<'_>) {
        // What a rule sends follows the setup: an effect's tape length is
        // read from the setup alone.
        if let Tracker::Effect(tracker) = &mut self.tracker {
            tracker.start();
        }
        if let Some(message) = rule_message(status, data1, data2) {
            self.take(&Message::Channel(message), banks);
        }
    }

    /// Takes one system exclusive message given to a local sound
    /// (`local::Local::system_exclusive`): `bytes` are every byte after its
    /// `0xF0` (MIDI-27). Bytes that are not one whole message change
    /// nothing, as the instrument passes them over.
    pub fn system_exclusive(&mut self, bytes: &[u8], banks: &Banks<'_>) {
        // What is given follows the setup, as for a channel message.
        if let Tracker::Effect(tracker) = &mut self.tracker {
            tracker.start();
        }
        if whole_system_exclusive(bytes) {
            self.take(&Message::SystemExclusive(bytes), banks);
        }
    }

    /// Every note of the sound was released (RULE-60: a local sound ends
    /// "with all notes released"; MIDI-102): no key is down on any part.
    pub fn release_all(&mut self) {
        self.performance.release_all();
        match &mut self.tracker {
            Tracker::synth106(tracker) => tracker.lost(),
            Tracker::synth53(part) => part.lost(),
            _ => {}
        }
    }

    /// The present value of patch field `number` on part `part`, its MIDI
    /// channel less one (RULE-28 class 4): `None` for a number past the
    /// family's table or a part the family does not have. A family that is
    /// one part whatever the channel answers the same for every part;
    /// synth8's part 0 is the upper patch and 1 the lower.
    #[must_use]
    pub fn field(&self, part: u8, number: u16, banks: &Banks<'_>) -> Option<i32> {
        if usize::from(number) >= self.fields().len() {
            return None;
        }
        if let Tracker::Effect(tracker) = &self.tracker {
            return tracker.read_rule(number);
        }
        self.setting(part, number, banks)
    }

    /// The present value of setting `number` on part `part` as a page's
    /// script reads it (`script-api.md` section 3.5.7): [`Self::field`] for
    /// a patch's field, and beyond the fields the settings no patch holds
    /// ([`settings`]); `None` past the family's settings or for a part the
    /// family does not have.
    #[must_use]
    pub fn setting(&self, part: u8, number: u16, banks: &Banks<'_>) -> Option<i32> {
        match &self.tracker {
            Tracker::synth6581(tracker) => synth6581::read_parameter(tracker, number),
            Tracker::synth7(tracker) => synth7::read_parameter(tracker, part, number),
            Tracker::synth106(tracker) => synth106::read_parameter(tracker, number),
            Tracker::synthd(tracker) => synthd::read_parameter(tracker, number),
            Tracker::synth53(part) => synth53::read_parameter(part, number),
            Tracker::synth8(tracker) => synth8::read_parameter(tracker, banks, part, number),
            Tracker::synth80(tracker) => synth80::read_parameter(tracker, banks, number),
            Tracker::synth303(tracker) => synth303::read_parameter(tracker, banks, number),
            Tracker::synth808(tracker) => synth808::read_parameter(tracker, banks, number),
            Tracker::Effect(tracker) => tracker.read(number),
        }
    }

    /// The value of `class` for part `part`, its MIDI channel less one, 0
    /// to 15, and `index` (RULE-28): the classes read from what the sound
    /// was given, [`class::PROGRAM`], [`class::NOTES`], [`class::NOTE`],
    /// [`class::VELOCITY`], [`class::FIELD`], [`class::CONTROLLER`] and
    /// [`class::BEND`]. Whatever cannot be read is 0: another class (the
    /// envelope and the voice count are metered from the instrument,
    /// RULE-31), an index out of range, and, for the synth6581 family,
    /// which has no notes, every class but [`class::FIELD`].
    #[must_use]
    pub fn read(&self, class: u8, part: u8, index: u16, banks: &Banks<'_>) -> i32 {
        if class == class::FIELD {
            return self.field(part, index, banks).unwrap_or(0);
        }
        if self.code == family::synth6581 {
            return 0;
        }
        self.performance.read(class, part, index).unwrap_or(0)
    }
}
