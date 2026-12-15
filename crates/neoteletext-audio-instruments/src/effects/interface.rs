//! The effects' settings without their processing, for the server and
//! the watched state (the feature `interface`; `server.md` SRV-88): the
//! devices' core's (`neoteletext_audio_devices::effects::interface`), named there by
//! [`Kind`], and here by the effect's codec code as a page's rules and a
//! script name it (DEC-7769 item 4), with the tracker of one effect's
//! settings as a page's rules read them ([`Tracker`]).

use crate::midi::{CHANNEL_MASK, ChannelMessage, DATA_MAX, Message, PatchField, family, status};

pub use neoteletext_audio_devices::effects::interface::*;

/// The kind of effect of codec code `code`; `None` for a code that is no
/// effect's.
#[must_use]
pub const fn kind_of_code(code: u8) -> Option<Kind> {
    match code {
        family::tapeecho => Some(Kind::tapeecho),
        family::hallreverb => Some(Kind::hallreverb),
        family::bandvocoder => Some(Kind::bandvocoder),
        family::graphicequaliser => Some(Kind::graphicequaliser),
        _ => None,
    }
}

/// The codec code of the effect of kind `kind`.
#[must_use]
pub const fn code_of_kind(kind: Kind) -> u8 {
    match kind {
        Kind::tapeecho => family::tapeecho,
        Kind::hallreverb => family::hallreverb,
        Kind::bandvocoder => family::bandvocoder,
        Kind::graphicequaliser => family::graphicequaliser,
    }
}

/// The readable fields of the effect family of codec code `code`, a
/// field's number being its place; `None` for a code that is no effect's.
#[must_use]
pub const fn parameters_of_code(code: u8) -> Option<&'static [PatchField]> {
    match kind_of_code(code) {
        Some(kind) => Some(parameters(kind)),
        None => None,
    }
}

/// The fields of the effect family of codec code `code` as a page's rules
/// read them ([`rule_fields`]: the graphic equaliser's bands as their
/// controllers' values, `graphicequaliser.md` GEQ-10); `None` for a code
/// that is no effect's.
#[must_use]
pub const fn rule_fields_of_code(code: u8) -> Option<&'static [PatchField]> {
    match kind_of_code(code) {
        Some(kind) => Some(rule_fields(kind)),
        None => None,
    }
}

/// The settings of the effect family of codec code `code`, field by field
/// in the order of its fields; empty for a code that is no effect's.
#[must_use]
pub const fn settings_of_code(code: u8) -> &'static [Setting] {
    match kind_of_code(code) {
        Some(kind) => settings(kind),
        None => &[],
    }
}

/// The number and setting of the field named `name` of the effect family
/// of codec code `code`; `None` for no such field or no such family.
#[must_use]
pub fn setting_of_code(code: u8, name: &str) -> Option<(u16, Setting)> {
    setting(kind_of_code(code)?, name)
}

/// The control changes, on channel 0, that set field `number` of the
/// effect family of codec code `code` to `value`; `None` for no such field
/// or family, or a value outside the field's range.
#[must_use]
pub fn set_messages_of_code(code: u8, number: u16, value: i32) -> Option<([ChannelMessage; MOST_SET_MESSAGES], usize)> {
    set_messages(kind_of_code(code)?, number, value)
}

/// Whether the effect family of codec code `code` takes `message`; false
/// for a code that is no effect's.
#[must_use]
pub fn accepts_of_code(code: u8, message: &Message<'_>) -> bool {
    kind_of_code(code).is_some_and(|kind| accepts(kind, message))
}

/// The most fields of any effect family: the tracker's room.
const MOST_FIELDS: usize = tapeecho_PARAMETERS.len();
const _: () = assert!(
    hallreverb_PARAMETERS.len() <= MOST_FIELDS
        && bandvocoder_PARAMETERS.len() <= MOST_FIELDS
        && graphicequaliser_PARAMETERS.len() <= MOST_FIELDS
);
/// The bits of the take mask's value that are kept: one for each of the
/// four input channels, the low bits of a channel number (effects.md
/// EFX-3).
const TAKE_BITS: u8 = CHANNEL_MASK;
/// The bits of the fine half of a 14-bit pair (MIDI-75).
const FINE_BITS: u32 = 7;
/// The fine half's bits in place.
const FINE_MASK: u16 = (1 << FINE_BITS) - 1;
const _: () = assert!(FINE_MASK == DATA_MAX as u16);

/// One effect's settings as a page's rules and its script read them: every
/// field's value, from the setup block and every control change given
/// since, as the effect takes them. A field centred on its controller
/// ([`Source::Centred`]) keeps the controller's value, which a rule reads
/// ([`Tracker::read_rule`]) and a script reads as its distance from the
/// centre ([`Tracker::read`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tracker {
    kind: Kind,
    values: [u16; MOST_FIELDS],
    /// Whether the setup block has been taken: the tape length is read
    /// from it alone.
    started: bool,
}

impl Tracker {
    /// The settings of a new effect of the family of codec code `code` at
    /// its start; `None` for a code that is no effect's.
    #[must_use]
    pub fn new(code: u8) -> Option<Self> {
        let kind = kind_of_code(code)?;
        let mut values = [0; MOST_FIELDS];
        for (value, setting) in values.iter_mut().zip(settings(kind)) {
            *value = setting.start;
        }
        Some(Self { kind, values, started: false })
    }

    /// The setup block has been taken: what follows is played, and the
    /// tape length no longer changes (the echo's design, section 6,
    /// controller 119).
    pub const fn start(&mut self) {
        self.started = true;
    }

    /// Takes one channel message given to the effect. Every MIDI channel
    /// addresses the effect; a control change of a readable setting sets
    /// it, and nothing else changes a setting: reset all controllers
    /// changes none (effects.md section 3; MIDI-9, RP-015).
    pub fn take(&mut self, message: ChannelMessage) {
        if message.kind() != status::CONTROL_CHANGE || message.data2 > DATA_MAX {
            return;
        }
        let (controller, value) = (message.data1, message.data2);
        for (place, setting) in settings(self.kind).iter().enumerate() {
            let Some(kept) = self.values.get_mut(place) else { return };
            match setting.source {
                Source::Controller(TAKE_MASK) if controller == TAKE_MASK => *kept = u16::from(value & TAKE_BITS),
                Source::Controller(own) | Source::Centred(own) if own == controller => *kept = u16::from(value),
                Source::Ranges(own, firsts) if own == controller => *kept = range_of(firsts, value),
                Source::Time if controller == ECHO_TIME_COARSE => *kept = u16::from(value) << FINE_BITS,
                Source::Time if controller == ECHO_TIME_FINE => *kept = (*kept & !FINE_MASK) | u16::from(value),
                Source::Tape if controller == ECHO_TAPE_LENGTH && !self.started => {
                    *kept = u16::from(value.min(ECHO_TAPE_LENGTH_MOST));
                }
                _ => {}
            }
        }
    }

    /// The present value of field `number` as a script reads it, in the
    /// field's own scale ([`parameters`]); `None` past the family's table.
    #[must_use]
    pub fn read(&self, number: u16) -> Option<i32> {
        let place = usize::from(number);
        let field = parameters(self.kind).get(place)?;
        let kept = i32::from(*self.values.get(place)?);
        let value = match settings(self.kind).get(place)?.source {
            Source::Centred(_) => kept.saturating_sub(i32::from(CENTRED_AT)),
            _ => kept,
        };
        Some(field.hold(value))
    }

    /// The present value of field `number` as a page's rules read it
    /// ([`rule_fields`]): [`Tracker::read`], but a field centred on its
    /// controller reads the controller's value held to the field's range
    /// for a rule, the graphic equaliser's bands 52 to 76
    /// (`graphicequaliser.md` GEQ-10); `None` past the family's table.
    #[must_use]
    pub fn read_rule(&self, number: u16) -> Option<i32> {
        let place = usize::from(number);
        let field = rule_fields(self.kind).get(place)?;
        match settings(self.kind).get(place)?.source {
            Source::Centred(_) => Some(field.hold(i32::from(*self.values.get(place)?))),
            _ => self.read(number),
        }
    }
}
