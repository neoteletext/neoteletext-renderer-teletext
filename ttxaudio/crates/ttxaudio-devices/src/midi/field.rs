//! One setting of a family's table of settings ([`PatchField`]): the name
//! a person sets it by, the values it takes, what one step of it measures
//! ([`Unit`]) and the section of the real device's panel it sits in.

/// One setting of a family: its name, and the least and the greatest
/// value it takes. A field that is an enumeration there reads as
/// the ordinal of its value, from 0, and names its values in order; a
/// boolean is the enumeration `false`, `true`. A field's number is its
/// place in its family's table, from 0, and is never reused or reordered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PatchField {
    /// The field's name.
    pub name: &'static str,
    /// The least value it reads.
    pub least: i32,
    /// The greatest value it reads.
    pub greatest: i32,
    /// An enumeration's values in order, the first reading as 0; empty for
    /// a number.
    pub values: &'static [&'static str],
    /// What the number measures.
    pub unit: Unit,
    /// The section of the real device's panel the control sits in, by the
    /// panel's own name for it (`VCF`, `OPERATOR 1`, `LFO`); empty only
    /// before a family's table names it, which its tests refuse.
    pub group: &'static str,
}

/// What a setting's number measures.
///
/// Most settings are the position of a knob or slider, which the device's
/// law turns into hertz, seconds or decibels along a curve; their unit is
/// [`Unit::Position`], since one step is not a fixed amount of anything,
/// and the curve is the family's design document's. A setting whose number
/// is a physical amount in equal steps names that amount.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    /// A control's position along its travel, from its least to its
    /// greatest: the device's law decides what each position does.
    Position,
    /// The number the real device itself shows or prints for the control,
    /// in its own scale (the FM synthesizer's 0 to 99 levels and rates).
    Shown,
    /// One of the setting's named choices, by its place in the list.
    Choice,
    /// A switch with no named positions: off at its least value and on at
    /// its greatest. Between them the family's own threshold decides,
    /// which its table's comments name (MIDI's switch controllers turn on
    /// from 64; synth80's panel switches from 65).
    Switch,
    /// Semitones.
    Semitones,
    /// Cents: hundredths of a semitone.
    Cents,
    /// Octaves.
    Octaves,
    /// Milliseconds.
    Milliseconds,
    /// Seconds.
    Seconds,
    /// Hertz.
    Hertz,
    /// Percent of the control's full effect.
    Percent,
    /// Decibels.
    Decibels,
    /// A MIDI key number, 60 the middle C.
    Key,
    /// A count of things: bands, voices, steps.
    Count,
    /// A byte of a chip's register, its bits fields of the chip's data
    /// sheet.
    Register,
    /// A set of bits, each one thing switched on.
    Bits,
}

impl Unit {
    /// The unit's name, as `describe` shows it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Position => "position",
            Self::Shown => "panel number",
            Self::Choice => "choice",
            Self::Switch => "switch",
            Self::Semitones => "semitones",
            Self::Cents => "cents",
            Self::Octaves => "octaves",
            Self::Milliseconds => "milliseconds",
            Self::Seconds => "seconds",
            Self::Hertz => "hertz",
            Self::Percent => "percent",
            Self::Decibels => "decibels",
            Self::Key => "MIDI key",
            Self::Count => "count",
            Self::Register => "register byte",
            Self::Bits => "bits",
        }
    }
}

impl PatchField {
    /// A number from `least` to `greatest`.
    #[must_use]
    pub const fn range(name: &'static str, least: i32, greatest: i32) -> Self {
        Self { name, least, greatest, values: &[], unit: Unit::Position, group: "" }
    }

    /// An enumeration of `values`, read as 0 to one less than their count.
    #[must_use]
    pub const fn choice(name: &'static str, values: &'static [&'static str]) -> Self {
        let mut greatest: i32 = 0;
        let mut counted: usize = 1;
        while counted < values.len() {
            greatest = greatest.saturating_add(1);
            counted = counted.saturating_add(1);
        }
        Self { name, least: 0, greatest, values, unit: Unit::Choice, group: "" }
    }

    /// The field measuring `unit`.
    #[must_use]
    pub const fn unit(self, unit: Unit) -> Self {
        Self { unit, ..self }
    }

    /// The field in panel section `group`.
    #[must_use]
    pub const fn group(self, group: &'static str) -> Self {
        Self { group, ..self }
    }

    /// `value` held to the field's range: what a read function answers for
    /// a stored byte beyond it.
    #[must_use]
    pub const fn hold(&self, value: i32) -> i32 {
        if value < self.least {
            self.least
        } else if value > self.greatest {
            self.greatest
        } else {
            value
        }
    }
}

/// Why a setting cannot be given a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingError {
    /// The family has no setting of that number.
    NoSuchSetting,
    /// The value is outside the setting's range.
    OutOfRange,
    /// The part is not one the family has: above 15, the last MIDI
    /// channel, or past a family's own last part (synth8's two halves).
    NoSuchPart,
}

// Only the families whose settings are control changes use these.
#[cfg(any(
    feature = "interface",
    feature = "synth53",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808"
))]
/// The MIDI channels a part is, 0 to 15 for channels 1 to 16: a family's
/// part is the channel its messages are sent on (MIDI 1.0 4.2, Table I,
/// PDF 100).
const MOST_PART: u8 = super::CHANNEL_MASK;

#[cfg(any(
    feature = "interface",
    feature = "synth53",
    feature = "synth80",
    feature = "synth303",
    feature = "synth808"
))]
/// The control change on part `part`'s channel that moves `controller` to
/// `value`: the message most settings are set by.
///
/// # Errors
/// [`SettingError::NoSuchPart`] for a part above 15;
/// [`SettingError::OutOfRange`] for a value above 127.
pub(crate) fn control_change(part: u8, controller: u8, value: u8) -> Result<super::ChannelMessage, SettingError> {
    if part > MOST_PART {
        return Err(SettingError::NoSuchPart);
    }
    if value > super::DATA_MAX {
        return Err(SettingError::OutOfRange);
    }
    Ok(super::ChannelMessage::new(super::status::CONTROL_CHANGE, part, controller, value))
}

impl PatchField {
    /// `value` if it is in the field's range.
    ///
    /// # Errors
    /// [`SettingError::OutOfRange`] for a value below [`PatchField::least`]
    /// or above [`PatchField::greatest`].
    pub const fn check(&self, value: i32) -> Result<i32, SettingError> {
        if value < self.least || value > self.greatest { Err(SettingError::OutOfRange) } else { Ok(value) }
    }
}
