//! The messages that set one setting ([`SettingMessages`]): what each
//! family's `setting_messages` answers, held in a fixed array so that
//! setting a setting by its number allocates nothing.
//!
//! A family sets a setting by the message its own document gives for the
//! control (DEC-7904's "every setting by name through one `set`"): one
//! control change, a coarse and fine pair, a non-registered parameter
//! number with its data entry, a parameter change, or a register write.
//! The longest of each kind sizes the array.

use super::{ChannelMessage, Message};

/// The most channel messages one setting takes: synth53's non-registered
/// parameter number, coarse then fine, and its value by data entry, coarse
/// then fine, four control changes (S53-22, S53-23). Every other family
/// takes one control change, or synthD's pair two (SD-18); each family
/// asserts that its longest fits.
pub const MOST_SETTING_CHANNEL_MESSAGES: usize = 4;

/// The most bytes after its `0xF0` of the one system exclusive message
/// that sets a setting: synth6581's register data message carrying one
/// register, 12 + 1 bytes in MIDI form less its `0xF0` (S6581-10). synth7's
/// parameter change is 7 bytes, 6 after its `0xF0` (S7-43). Each family
/// asserts that its message fits.
pub const MOST_SETTING_EXCLUSIVE_BYTES: usize = 12;

/// What carries a setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Carried {
    /// Channel messages, the first `count` of `messages`, in order.
    Channel { messages: [ChannelMessage; MOST_SETTING_CHANNEL_MESSAGES], count: usize },
    /// One system exclusive message: the first `length` bytes of `bytes`,
    /// every byte after its `0xF0`.
    Exclusive { bytes: [u8; MOST_SETTING_EXCLUSIVE_BYTES], length: usize },
}

/// The messages, in the order they are given, that set one setting of a
/// family on one part: one to [`MOST_SETTING_CHANNEL_MESSAGES`] channel
/// messages, or one system exclusive message of at most
/// [`MOST_SETTING_EXCLUSIVE_BYTES`] bytes after its `0xF0`. Never empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SettingMessages {
    carried: Carried,
}

impl SettingMessages {
    /// The channel messages `messages`, in order; `None` for none or more
    /// than [`MOST_SETTING_CHANNEL_MESSAGES`].
    #[must_use]
    pub fn channel(messages: &[ChannelMessage]) -> Option<Self> {
        if messages.is_empty() || messages.len() > MOST_SETTING_CHANNEL_MESSAGES {
            return None;
        }
        let mut held = [ChannelMessage { status: 0, data1: 0, data2: 0 }; MOST_SETTING_CHANNEL_MESSAGES];
        for (place, message) in held.iter_mut().zip(messages) {
            *place = *message;
        }
        Some(Self { carried: Carried::Channel { messages: held, count: messages.len() } })
    }

    /// The system exclusive message whose bytes after its `0xF0` are
    /// `after_start`; `None` for no byte or more than
    /// [`MOST_SETTING_EXCLUSIVE_BYTES`].
    #[must_use]
    pub fn exclusive(after_start: &[u8]) -> Option<Self> {
        if after_start.is_empty() || after_start.len() > MOST_SETTING_EXCLUSIVE_BYTES {
            return None;
        }
        let mut bytes = [0; MOST_SETTING_EXCLUSIVE_BYTES];
        for (place, byte) in bytes.iter_mut().zip(after_start) {
            *place = *byte;
        }
        Some(Self { carried: Carried::Exclusive { bytes, length: after_start.len() } })
    }

    /// How many messages: 1 to [`MOST_SETTING_CHANNEL_MESSAGES`].
    #[must_use]
    pub const fn len(&self) -> usize {
        match self.carried {
            Carried::Channel { count, .. } => count,
            Carried::Exclusive { .. } => 1,
        }
    }

    /// Never: a setting is set by one message at least. Here because a
    /// length asks for it.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Message `index`, from 0; `None` past the last.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<Message<'_>> {
        match &self.carried {
            Carried::Channel { messages, count } => {
                messages.get(..*count)?.get(index).map(|message| Message::Channel(*message))
            }
            Carried::Exclusive { bytes, length } => {
                (index == 0).then(|| bytes.get(..*length).map(Message::SystemExclusive)).flatten()
            }
        }
    }

    /// The messages, in the order they are to be given.
    pub fn iter(&self) -> impl Iterator<Item = Message<'_>> {
        (0..self.len()).filter_map(|index| self.get(index))
    }
}
