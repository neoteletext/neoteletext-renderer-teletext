//! One setting of a family's table of settings ([`PatchField`]): the name
//! a person sets it by, the values it takes, what one step of it measures
//! ([`Unit`]), the section of the real device's panel it sits in, whether
//! it can be changed while the device plays, whether it changes any sample
//! at all, how prominent it is among its family's ([`Priority`]), and the
//! law from its value to a physical amount where the family's document
//! states one in integers ([`Law`]).
//!
//! Every one of these has a value for every setting, a default where the
//! family's table says nothing: settable, not inert, [`Priority::Ordinary`]
//! and [`Law::None`]. So two programs that read the table never order or
//! show a setting differently (the lesson of MIDI-CI Property Exchange's
//! `priority`, which had no default; DEC-7904, the audio API review's
//! section 4).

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
    /// Whether a message changes it while the device plays; `false` for a
    /// setting read only at the start, such as the tape echo's tape length,
    /// which sizes the effect's memory.
    pub settable: bool,
    /// Why the device accepts the setting and no value of it changes any
    /// sample, in the family document's words, or `None` for a setting
    /// that changes the sound: the hall reverb's size, "accepted and
    /// changes nothing: the size is fixed at 0.80" (`hallreverb.md` HR-5).
    /// A description publishes the reason, not a bare yes or no
    /// (`script-api.md` section 3.5.4, `inert`; gap M3), so that a page
    /// can say why a knob does nothing.
    pub inert: Option<&'static str>,
    /// How prominent the setting is among its family's.
    pub priority: Priority,
    /// The law from the setting's value to a physical amount, where the
    /// family's document states one in integers.
    pub law: Law,
}

/// How prominent a setting is among its family's: the order an editor
/// shows settings in, and which few a page that draws only the main
/// controls draws.
///
/// The ranking is each family's own, as MIDI-CI Property Exchange lets
/// each device rank its own controllers ("a subtractive synth may say that
/// the cutoff and resonance are priority of 1, while a piano module may
/// say that the cutoff and resonance are low priority"), and NKS and CLAP
/// put a plug-in's main controls on its first page. Every setting has one:
/// [`Priority::Ordinary`] unless its family names it a main control. An
/// editor shows the main controls first and then the ordinary ones, each
/// in the order of their numbers. Ordered: [`Priority::Main`] sorts first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Priority {
    /// One of the few controls that make the family's sound most, which a
    /// small panel shows alone: the TB-303's cutoff, resonance, envelope
    /// modulation, decay and accent; the DX7's algorithm and operator
    /// levels.
    Main,
    /// Every other setting.
    Ordinary,
}

/// The law from a setting's value to a physical amount, as the family's
/// document states it, published as data so that a program converts with
/// the device's own law and holds none of its own.
///
/// Only a law the document states in integers, or as an exact ratio, is
/// published; a curve stated otherwise (an exponential, a pot's taper, a
/// table of bands) is [`Law::None`], and none is invented.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Law {
    /// No integer law is published: the value is a position along a curve,
    /// a choice, a switch or a register, or its curve is not linear.
    None,
    /// A linear law ([`Linear`]).
    Linear(Linear),
}

/// A linear law: the amount, in `1 ÷ fraction` of `unit`, is
/// `floor((offset + v × numerator) ÷ denominator)`, where `v` is the value
/// held to `low` and `high`; a value below `on_from` turns the control off
/// and has no amount. Where the document rounds, its rounding is in the
/// offset (synthD's pairs, SD-18); otherwise the ratio is the document's
/// exact law and the floor only what an integer can hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Linear {
    /// The unit of the amount.
    pub unit: Unit,
    /// The amount is in this fraction of the unit: 1 for whole units, 10
    /// for tenths.
    pub fraction: i32,
    /// The constant term, in the amount's scale times `denominator`.
    pub offset: i32,
    /// What one step of the value adds, times `denominator`.
    pub numerator: i32,
    /// The divisor of the whole: at least 1.
    pub denominator: i32,
    /// The least value that is on; below it the control is off.
    pub on_from: i32,
    /// The least value the law reads: a lower value reads as this.
    pub low: i32,
    /// The greatest value the law reads: a higher value reads as this.
    pub high: i32,
}

impl Linear {
    /// The law `amount = floor((offset + v × numerator) ÷ denominator)` in
    /// whole `unit`s, on for every value and holding none.
    #[must_use]
    pub const fn new(unit: Unit, offset: i32, numerator: i32, denominator: i32) -> Self {
        Self { unit, fraction: 1, offset, numerator, denominator, on_from: i32::MIN, low: i32::MIN, high: i32::MAX }
    }

    /// The law with its amount in `1 ÷ fraction` of the unit.
    #[must_use]
    pub const fn in_parts(self, fraction: i32) -> Self {
        Self { fraction, ..self }
    }

    /// The law off below value `on_from`.
    #[must_use]
    pub const fn on_from(self, on_from: i32) -> Self {
        Self { on_from, ..self }
    }

    /// The law reading values below `low` as `low` and above `high` as
    /// `high`.
    #[must_use]
    pub const fn held(self, low: i32, high: i32) -> Self {
        Self { low, high, ..self }
    }

    /// The amount value `value` stands for, in `1 ÷ fraction` of the unit;
    /// `None` for a value that turns the control off, or a law whose
    /// arithmetic does not fit (a denominator below 1).
    #[must_use]
    pub const fn amount(&self, value: i32) -> Option<i64> {
        if value < self.on_from || self.denominator < 1 {
            return None;
        }
        let held = if value < self.low {
            self.low
        } else if value > self.high {
            self.high
        } else {
            value
        };
        let Some(scaled) = (held as i64).checked_mul(self.numerator as i64) else { return None };
        let Some(whole) = scaled.checked_add(self.offset as i64) else { return None };
        whole.checked_div_euclid(self.denominator as i64)
    }
}

impl Law {
    /// The amount value `value` stands for, in `1 ÷ fraction` of the
    /// law's unit; `None` with no law, or where [`Linear::amount`] has
    /// none.
    #[must_use]
    pub const fn amount(&self, value: i32) -> Option<i64> {
        match self {
            Self::None => None,
            Self::Linear(linear) => linear.amount(value),
        }
    }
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
    /// Divisions of the dial printed on the panel (synthD's 0 to 10).
    Divisions,
    /// Samples at the device's rate.
    Samples,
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
            Self::Divisions => "dial divisions",
            Self::Samples => "samples",
        }
    }
}

impl PatchField {
    /// A number from `least` to `greatest`.
    #[must_use]
    pub const fn range(name: &'static str, least: i32, greatest: i32) -> Self {
        Self {
            name,
            least,
            greatest,
            values: &[],
            unit: Unit::Position,
            group: "",
            settable: true,
            inert: None,
            priority: Priority::Ordinary,
            law: Law::None,
        }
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
        Self { values, unit: Unit::Choice, ..Self::range(name, 0, greatest) }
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

    /// The field read only at the start, which no message changes while
    /// the device plays.
    #[must_use]
    pub const fn at_start_only(self) -> Self {
        Self { settable: false, ..self }
    }

    /// The field accepted and changing no sample, for `reason`, the family
    /// document's words for why.
    #[must_use]
    pub const fn inert(self, reason: &'static str) -> Self {
        Self { inert: Some(reason), ..self }
    }

    /// The field one of its family's main controls ([`Priority::Main`]).
    #[must_use]
    pub const fn main(self) -> Self {
        Self { priority: Priority::Main, ..self }
    }

    /// The field whose value turns into an amount by `law`.
    #[must_use]
    pub const fn law(self, law: Linear) -> Self {
        Self { law: Law::Linear(law), ..self }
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

/// The place, from 0, of the band of `firsts` (each band's lowest value,
/// rising from 0, the last running to the top) that holds `value`.
#[must_use]
pub const fn band_of(firsts: &[u8], value: u8) -> usize {
    let (mut rest, mut place, mut index) = (firsts, 0_usize, 0_usize);
    while let Some((first, after)) = rest.split_first() {
        if value >= *first {
            place = index;
        }
        index = index.saturating_add(1);
        rest = after;
    }
    place
}

/// A selector carried in one controller's values 0 to 127 and read in
/// bands, which a table gives as a [`Unit::Choice`] of its positions: a
/// position is sent as its canonical value and a value read as the
/// position its band selects. Most selectors have one band a position,
/// sent as the band's lowest value ([`Bands::each`]); where a band stands
/// for a position the device modelled lacks, that band selects the nearest
/// position the device has ([`Bands::folded`], synth8's waveforms, S8-21
/// item 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bands {
    /// Each band's lowest value, rising from 0; the last runs to 127.
    pub firsts: &'static [u8],
    /// The position each band selects, band by band; empty where band `k`
    /// is position `k`.
    pub selects: &'static [u8],
    /// Each position's canonical value, what it is sent as; empty where it
    /// is its band's lowest value.
    pub sent: &'static [u8],
}

impl Bands {
    /// One band a position, each sent as its lowest value.
    #[must_use]
    pub const fn each(firsts: &'static [u8]) -> Self {
        Self { firsts, selects: &[], sent: &[] }
    }

    /// One band a position, each sent as its value in `sent` rather than
    /// its band's lowest: a switch's sides, sent at 0 and 127.
    #[must_use]
    pub const fn sent_as(firsts: &'static [u8], sent: &'static [u8]) -> Self {
        Self { firsts, selects: &[], sent }
    }

    /// Bands that select the positions `selects` gives them, each position
    /// sent as its value in `sent`.
    #[must_use]
    pub const fn folded(firsts: &'static [u8], selects: &'static [u8], sent: &'static [u8]) -> Self {
        Self { firsts, selects, sent }
    }

    /// The position a controller's `value` selects.
    #[must_use]
    pub fn position(&self, value: u8) -> u8 {
        let band = band_of(self.firsts, value);
        if self.selects.is_empty() {
            u8::try_from(band).unwrap_or(0)
        } else {
            self.selects.get(band).copied().unwrap_or(0)
        }
    }

    /// The value position `place` is sent as; `None` past the positions.
    #[must_use]
    pub fn value(&self, place: usize) -> Option<u8> {
        if self.sent.is_empty() { self.firsts.get(place).copied() } else { self.sent.get(place).copied() }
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
