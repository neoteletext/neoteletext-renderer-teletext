//! What a page's rules read of an effect, without its processing
//! (`neoteletext-common/docs/page-rules.md` RULE-28 and RULE-29, appendix
//! A.11 to A.13; `neoteletext-common/docs/audio/effects.md`): each effect
//! family's readable settings, the controller that sets each, its value at
//! the start, and the tracker that follows them through the setup block
//! and the messages given afterwards.
//!
//! The table from a field to the controller that sets it is public
//! ([`settings`], [`setting`], [`set_messages`]), so that a page's script
//! sets an effect by its field's name in the field's own scale
//! (`neoteletext-common/docs/script-api.md` section 3.5.6, `Effect.set`;
//! DEC-7830 choice 6) and finds here the control change, or for the tape
//! echo's time the pair, that carries it; and [`accepts`] says which
//! messages an effect takes, as each synthesizer family's interface does.
//!
//! It builds under the feature `interface` alone, as every family's
//! interface does (`server.md` SRV-88), so that a page's rules and the
//! server read the same tables with no effect kernel built; where a kernel
//! is built, its controllers and defaults are asserted equal to these.
//!
//! A field reads its controller's value as last given, 0 to 127, as a
//! synthesizer's knob reads its byte; the tape echo's time reads its
//! 14-bit pair (controllers 27 and 59) in milliseconds as given, and its
//! tape length the setup's value, held to the longest tape. A field's
//! number is its place in its family's table and is never reused or
//! reordered; new fields are added at the end.

use crate::midi::controller::{ALL_NOTES_OFF, ALL_SOUND_OFF, OMNI_OFF, POLY_ON, RESET_ALL_CONTROLLERS};
use crate::midi::{ChannelMessage, DATA_MAX, Message, PatchField, family, status};

/// The return level (effects.md section 3; MIDI-82's square law).
pub const RETURN_LEVEL: u8 = crate::midi::controller::VOLUME;
/// The input level from audio channel 0; channel `c`'s is this plus `c`.
pub const INPUT_LEVEL_FIRST: u8 = 20;
/// The input level from audio channel 3.
pub const INPUT_LEVEL_LAST: u8 = 23;
/// The take mask: its low four bits.
pub const TAKE_MASK: u8 = 24;
/// The mix.
pub const MIX: u8 = 25;
/// The first of each family's own controllers.
pub const FAMILY_FIRST: u8 = 102;
/// The bits of the take mask: one for each audio channel.
const TAKE_BITS: u8 = 0x0F;

/// The tape echo's time, coarse: it sets the time's seven high bits and
/// clears the low seven (MIDI-75).
pub const ECHO_TIME_COARSE: u8 = 27;
/// The tape echo's time, fine: the low seven bits.
pub const ECHO_TIME_FINE: u8 = 59;
/// The tape echo's tape length, read from the setup block only.
pub const ECHO_TAPE_LENGTH: u8 = 119;
/// The longest tape's value of [`ECHO_TAPE_LENGTH`]: 16.5 s; higher values
/// hold at it.
pub const ECHO_TAPE_LENGTH_MOST: u8 = 32;
/// The bits of the fine controller's share of the time.
const FINE_BITS: u32 = 7;
/// The fine part's mask.
const FINE_MASK: u16 = (1 << FINE_BITS) - 1;
/// The largest time the pair can say, in milliseconds.
const TIME_MOST: i32 = (1 << (2 * FINE_BITS)) - 1;

/// A controller's whole range as a field reads it.
const VALUE_MOST: i32 = DATA_MAX as i32;

/// The fields every family has first, in this order (effects.md section
/// 3): the return level, the four input levels, the take mask and the mix.
const COMMON_FIELDS: usize = 7;

/// Where a field's value comes from: the controller or controllers that
/// set it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// One controller's value, 0 to 127, the field's own scale.
    Controller(u8),
    /// The tape echo's time in milliseconds, 0 to 16,383: controllers
    /// [`ECHO_TIME_COARSE`] (the seven high bits, which also clears the
    /// low seven) and then [`ECHO_TIME_FINE`] (the low seven), as a 14-bit
    /// pair (MIDI-75; `tapeecho.md`, TE-3).
    Time,
    /// The tape echo's tape length, controller [`ECHO_TAPE_LENGTH`], 0 to
    /// [`ECHO_TAPE_LENGTH_MOST`]: read from the setup block alone, so that
    /// after the start it sets nothing.
    Tape,
}

/// One readable setting of a family: where it comes from and its value at
/// the start. A field's number is its place in its family's [`settings`],
/// the same place as in its [`parameters`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Setting {
    /// The controller or controllers that set it.
    pub source: Source,
    /// Its value at the start, in the field's own scale.
    pub start: u16,
}

impl Setting {
    /// Whether a message after the start still sets it: every setting but
    /// the tape length, which only the setup block sets.
    #[must_use]
    pub const fn settable_after_start(self) -> bool {
        !matches!(self.source, Source::Tape)
    }
}

/// A setting of one controller.
const fn controlled(controller: u8, start: u8) -> Setting {
    Setting { source: Source::Controller(controller), start: start as u16 }
}

/// The common settings at the start: the return at the top, every input
/// level at nothing, no take, and the wet sound alone (effects.md section
/// 3, the table's column "Default").
const COMMON: [Setting; COMMON_FIELDS] = [
    controlled(RETURN_LEVEL, DATA_MAX),
    controlled(INPUT_LEVEL_FIRST, 0),
    controlled(INPUT_LEVEL_FIRST + 1, 0),
    controlled(INPUT_LEVEL_FIRST + 2, 0),
    controlled(INPUT_LEVEL_LAST, 0),
    controlled(TAKE_MASK, 0),
    controlled(MIX, DATA_MAX),
];
const _: () = assert!(INPUT_LEVEL_LAST - INPUT_LEVEL_FIRST == 3);

/// The common fields' names and ranges.
macro_rules! common_fields {
    () => {
        [
            PatchField::range("return", 0, VALUE_MOST),
            PatchField::range("input_0", 0, VALUE_MOST),
            PatchField::range("input_1", 0, VALUE_MOST),
            PatchField::range("input_2", 0, VALUE_MOST),
            PatchField::range("input_3", 0, VALUE_MOST),
            PatchField::range("take", 0, TAKE_BITS as i32),
            PatchField::range("mix", 0, VALUE_MOST),
        ]
    };
}

/// A family's own controller field, 0 to 127.
const fn own(name: &'static str) -> PatchField {
    PatchField::range(name, 0, VALUE_MOST)
}

/// The tape echo's fields: the common ones, then its own in controller
/// order (`neoteletext-common/docs/audio/tapeecho.md`; DEC-7770, the
/// design's section 6).
pub const TAPEECHO_PARAMETERS: [PatchField; TAPEECHO_FIELDS] = {
    let common = common_fields!();
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        PatchField::range("time", 0, TIME_MOST),
        own("feedback"),
        own("head_1"),
        own("head_2"),
        own("head_3"),
        own("head_4"),
        own("wow_depth"),
        own("wow_rate"),
        own("flutter_depth"),
        own("flutter_rate"),
        own("tone"),
        own("low_cut"),
        own("drive"),
        own("hiss"),
        own("inertia"),
        own("spring_level"),
        own("spring_decay"),
        own("spring_length"),
        PatchField::range("tape_length", 0, ECHO_TAPE_LENGTH_MOST as i32),
    ]
};
/// How many fields the tape echo has.
const TAPEECHO_FIELDS: usize = COMMON_FIELDS + 19;

/// The tape echo's settings at the start, field by field.
const TAPEECHO: [Setting; TAPEECHO_FIELDS] = [
    COMMON[0],
    COMMON[1],
    COMMON[2],
    COMMON[3],
    COMMON[4],
    COMMON[5],
    COMMON[6],
    Setting { source: Source::Time, start: echo::TIME_MS },
    controlled(FAMILY_FIRST, echo::FEEDBACK),
    controlled(FAMILY_FIRST + 1, echo::HEAD_LEVELS[0]),
    controlled(FAMILY_FIRST + 2, echo::HEAD_LEVELS[1]),
    controlled(FAMILY_FIRST + 3, echo::HEAD_LEVELS[2]),
    controlled(FAMILY_FIRST + 4, echo::HEAD_LEVELS[3]),
    controlled(FAMILY_FIRST + 5, echo::WOW_DEPTH),
    controlled(FAMILY_FIRST + 6, echo::WOW_RATE),
    controlled(FAMILY_FIRST + 7, echo::FLUTTER_DEPTH),
    controlled(FAMILY_FIRST + 8, echo::FLUTTER_RATE),
    controlled(FAMILY_FIRST + 9, echo::TONE),
    controlled(FAMILY_FIRST + 10, echo::LOW_CUT),
    controlled(FAMILY_FIRST + 11, echo::SATURATION),
    controlled(FAMILY_FIRST + 12, echo::HISS),
    controlled(FAMILY_FIRST + 13, echo::INERTIA),
    controlled(FAMILY_FIRST + 14, echo::SPRING[0]),
    controlled(FAMILY_FIRST + 15, echo::SPRING[1]),
    controlled(FAMILY_FIRST + 16, echo::SPRING[2]),
    Setting { source: Source::Tape, start: echo::TAPE_LENGTH as u16 },
];
const _: () = assert!(FAMILY_FIRST + 17 == ECHO_TAPE_LENGTH);

/// The tape echo's values at the start.
///
/// Source: the echo's design, section 6, the column "Default" (DEC-7770);
/// asserted equal to the kernel's `tapeecho::default` where it is built.
pub mod echo {
    /// The time, 500 ms.
    pub const TIME_MS: u16 = 500;
    /// Feedback, 40 %.
    pub const FEEDBACK: u8 = 40;
    /// Heads 1 to 4: head 4 alone.
    pub const HEAD_LEVELS: [u8; 4] = [0, 0, 0, 127];
    /// Wow depth, 0.097 %.
    pub const WOW_DEPTH: u8 = 28;
    /// Wow rate, 0.89 Hz.
    pub const WOW_RATE: u8 = 71;
    /// Flutter depth, 0.030 %.
    pub const FLUTTER_DEPTH: u8 = 31;
    /// Flutter rate, 11.0 Hz.
    pub const FLUTTER_RATE: u8 = 80;
    /// Tone, 6.0 kHz.
    pub const TONE: u8 = 74;
    /// Low cut, 81 Hz.
    pub const LOW_CUT: u8 = 55;
    /// Drive 2.0.
    pub const SATURATION: u8 = 32;
    /// Hiss off.
    pub const HISS: u8 = 0;
    /// Inertia, 1.08 s.
    pub const INERTIA: u8 = 66;
    /// The spring's level, decay and length.
    pub const SPRING: [u8; 3] = [0, 76, 65];
    /// The tape length, 4.0 s.
    pub const TAPE_LENGTH: u8 = 7;
}

/// The hall reverb's fields: the common ones, then its own in controller
/// order (`neoteletext-common/docs/audio/hallreverb.md`; DEC-7771, the
/// design's section 6). `size` is accepted and changes nothing while the
/// size is fixed (DEC-7771 version 3).
pub const HALLREVERB_PARAMETERS: [PatchField; HALLREVERB_FIELDS] = {
    let common = common_fields!();
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        own("decay"),
        own("pre_delay"),
        own("size"),
        own("damping"),
        own("bass"),
        own("depth"),
        own("early_level"),
        own("high_cut"),
        own("low_cut"),
    ]
};
/// The hall reverb's own controllers, 102 to 110.
const REVERB_OWN: usize = 9;
/// How many fields the hall reverb has.
const HALLREVERB_FIELDS: usize = COMMON_FIELDS + REVERB_OWN;

/// The hall reverb's values at the start, from controller 102 on: decay
/// 1.99 s, pre-delay 19.4 ms, size 0.80, damping 0.40, bass 1.20, depth
/// 12.1 samples, early level −11.9 dB, high cut 10.1 kHz, low cut 39.9 Hz.
///
/// Source: the reverb's design, section 6, the column "Default"
/// (DEC-7771); asserted equal to the kernel's `hallreverb::laws::DEFAULTS`
/// where it is built.
pub const REVERB_DEFAULTS: [u8; REVERB_OWN] = [59, 25, 106, 50, 80, 48, 64, 98, 29];

/// The hall reverb's settings at the start, field by field.
const HALLREVERB: [Setting; HALLREVERB_FIELDS] = {
    let [decay, pre_delay, size, damping, bass, depth, early, high_cut, low_cut] = REVERB_DEFAULTS;
    [
        COMMON[0],
        COMMON[1],
        COMMON[2],
        COMMON[3],
        COMMON[4],
        COMMON[5],
        COMMON[6],
        controlled(FAMILY_FIRST, decay),
        controlled(FAMILY_FIRST + 1, pre_delay),
        controlled(FAMILY_FIRST + 2, size),
        controlled(FAMILY_FIRST + 3, damping),
        controlled(FAMILY_FIRST + 4, bass),
        controlled(FAMILY_FIRST + 5, depth),
        controlled(FAMILY_FIRST + 6, early),
        controlled(FAMILY_FIRST + 7, high_cut),
        controlled(FAMILY_FIRST + 8, low_cut),
    ]
};

/// The channel vocoder's fields: the common ones, then its own in
/// controller order (`neoteletext-common/docs/audio/bandvocoder.md`;
/// DEC-7772, the design's section 8).
pub const BANDVOCODER_PARAMETERS: [PatchField; BANDVOCODER_FIELDS] = {
    let common = common_fields!();
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        own("modulator"),
        own("carrier"),
        own("bands"),
        own("release"),
        own("attack"),
        own("formant_shift"),
        own("sensitivity"),
        own("sibilance"),
        own("air"),
        own("gate"),
        own("waveform"),
        own("detune"),
        own("carrier_noise"),
    ]
};
/// The vocoder's own controllers, 102 to 114.
const VOCODER_OWN: usize = 13;
/// How many fields the vocoder has.
const BANDVOCODER_FIELDS: usize = COMMON_FIELDS + VOCODER_OWN;

/// The vocoder's values at the start, from controller 102 on: the
/// modulator on channel 0, the own carrier, 20 bands, a release of 29.7 ms,
/// the automatic attack, no formant shift, +12 dB, sibilance 64, air 32, a
/// gate at −84 dBFS, the sawtooth, 5.9 cents of detune and no carrier
/// noise.
///
/// Source: the vocoder's design, section 8 (DEC-7772); asserted equal to
/// the kernel's `bandvocoder::defaults` where it is built.
pub const VOCODER_DEFAULTS: [u8; VOCODER_OWN] = [0, 127, 74, 36, 0, 64, 64, 64, 32, 24, 0, 25, 0];

/// The vocoder's settings at the start, field by field.
const BANDVOCODER: [Setting; BANDVOCODER_FIELDS] = {
    let [
        modulator,
        carrier,
        bands,
        release,
        attack,
        formant,
        sensitivity,
        sibilance,
        air,
        gate,
        waveform,
        detune,
        noise,
    ] = VOCODER_DEFAULTS;
    [
        COMMON[0],
        COMMON[1],
        COMMON[2],
        COMMON[3],
        COMMON[4],
        COMMON[5],
        COMMON[6],
        controlled(FAMILY_FIRST, modulator),
        controlled(FAMILY_FIRST + 1, carrier),
        controlled(FAMILY_FIRST + 2, bands),
        controlled(FAMILY_FIRST + 3, release),
        controlled(FAMILY_FIRST + 4, attack),
        controlled(FAMILY_FIRST + 5, formant),
        controlled(FAMILY_FIRST + 6, sensitivity),
        controlled(FAMILY_FIRST + 7, sibilance),
        controlled(FAMILY_FIRST + 8, air),
        controlled(FAMILY_FIRST + 9, gate),
        controlled(FAMILY_FIRST + 10, waveform),
        controlled(FAMILY_FIRST + 11, detune),
        controlled(FAMILY_FIRST + 12, noise),
    ]
};

/// The most fields of any effect family: the tracker's room.
const MOST_FIELDS: usize = TAPEECHO_FIELDS;
const _: () = assert!(HALLREVERB_FIELDS <= MOST_FIELDS && BANDVOCODER_FIELDS <= MOST_FIELDS);

/// The readable fields of the effect family of codec code `code`, a
/// field's number being its place; `None` for a code that is no effect's.
#[must_use]
pub const fn parameters(code: u8) -> Option<&'static [PatchField]> {
    match code {
        family::TAPEECHO => Some(&TAPEECHO_PARAMETERS),
        family::HALLREVERB => Some(&HALLREVERB_PARAMETERS),
        family::BANDVOCODER => Some(&BANDVOCODER_PARAMETERS),
        _ => None,
    }
}

/// The settings of the effect family of codec code `code`, field by
/// field in the order of its [`parameters`]: the table from each field to
/// the controller that sets it. Empty for a code that is no effect's.
#[must_use]
pub const fn settings(code: u8) -> &'static [Setting] {
    match code {
        family::TAPEECHO => &TAPEECHO,
        family::HALLREVERB => &HALLREVERB,
        family::BANDVOCODER => &BANDVOCODER,
        _ => &[],
    }
}

/// The number and setting of the field named `name` of the effect family of
/// codec code `code`; `None` for a name the family does not have or a code
/// that is no effect's.
#[must_use]
pub fn setting(code: u8, name: &str) -> Option<(u16, Setting)> {
    let fields = parameters(code)?;
    let place = fields.iter().position(|field| field.name == name)?;
    let setting = *settings(code).get(place)?;
    Some((u16::try_from(place).ok()?, setting))
}

/// The most control changes one setting takes: the tape echo's time, a
/// coarse and a fine controller.
pub const MOST_SET_MESSAGES: usize = 2;

/// The control changes, in order, that set field `number` of the effect
/// family of codec code `code` to `value`, in the field's own scale (the
/// range its [`parameters`] give): one control change, or for the tape
/// echo's time the coarse controller with the seven high bits and then the
/// fine one with the low seven. Each is on MIDI channel 1, since every
/// channel addresses an effect (effects.md section 3). `None` for a field
/// past the family's table, a value outside the field's range, and a code
/// that is no effect's. The tape length is given too, for a setup block:
/// after the start the effect passes it over
/// ([`Setting::settable_after_start`]).
#[must_use]
pub fn set_messages(code: u8, number: u16, value: i32) -> Option<([ChannelMessage; MOST_SET_MESSAGES], usize)> {
    let place = usize::from(number);
    let field = parameters(code)?.get(place)?;
    if value < field.least || value > field.greatest {
        return None;
    }
    let value = u16::try_from(value).ok()?;
    let control = |controller: u8, value: u16| -> Option<ChannelMessage> {
        Some(ChannelMessage { status: status::CONTROL_CHANGE, data1: controller, data2: u8::try_from(value).ok()? })
    };
    let unused = ChannelMessage { status: status::CONTROL_CHANGE, data1: 0, data2: 0 };
    match settings(code).get(place)?.source {
        Source::Controller(controller) => Some(([control(controller, value)?, unused], 1)),
        Source::Tape => Some(([control(ECHO_TAPE_LENGTH, value)?, unused], 1)),
        Source::Time => {
            let coarse = control(ECHO_TIME_COARSE, value >> FINE_BITS)?;
            let fine = control(ECHO_TIME_FINE, value & FINE_MASK)?;
            Some(([coarse, fine], MOST_SET_MESSAGES))
        }
    }
}

/// Whether the effect family of codec code `code` acts on `message`
/// (effects.md section 3, and each effect's document): on any MIDI
/// channel, a control change of a setting's controller ([`settings`]: the
/// common ones, 7 and 20 to 25, and the family's own from
/// [`FAMILY_FIRST`], with the tape echo's time pair and tape length), or
/// of the channel mode messages 120, 121 and 123 to 127 (MIDI-84 to
/// MIDI-86), every data byte at most 127; and for the channel vocoder its
/// own carrier's note off, note on and pitch bend (`bandvocoder.md`,
/// BV-2). A system exclusive message, a program change, a pressure and
/// every other controller are not taken; neither is anything for a code
/// that is no effect's.
#[must_use]
pub fn accepts(code: u8, message: &Message<'_>) -> bool {
    let Message::Channel(message) = *message else { return false };
    if parameters(code).is_none() || message.data1 > DATA_MAX || message.data2 > DATA_MAX {
        return false;
    }
    match message.kind() {
        status::CONTROL_CHANGE => {
            let controller = message.data1;
            matches!(controller, ALL_SOUND_OFF | RESET_ALL_CONTROLLERS | ALL_NOTES_OFF | OMNI_OFF..=POLY_ON)
                || settings(code).iter().any(|setting| match setting.source {
                    Source::Controller(own) => own == controller,
                    Source::Time => controller == ECHO_TIME_COARSE || controller == ECHO_TIME_FINE,
                    Source::Tape => controller == ECHO_TAPE_LENGTH,
                })
        }
        status::NOTE_OFF | status::NOTE_ON | status::PITCH_BEND => code == family::BANDVOCODER,
        _ => false,
    }
}

/// One effect's settings as a page's rules read them: every field's value,
/// from the setup block and every control change given since, as the
/// effect takes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tracker {
    code: u8,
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
        parameters(code)?;
        let mut values = [0; MOST_FIELDS];
        for (value, setting) in values.iter_mut().zip(settings(code)) {
            *value = setting.start;
        }
        Some(Self { code, values, started: false })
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
        for (place, setting) in settings(self.code).iter().enumerate() {
            let Some(kept) = self.values.get_mut(place) else { return };
            match setting.source {
                Source::Controller(TAKE_MASK) if controller == TAKE_MASK => *kept = u16::from(value & TAKE_BITS),
                Source::Controller(own) if own == controller => *kept = u16::from(value),
                Source::Time if controller == ECHO_TIME_COARSE => *kept = u16::from(value) << FINE_BITS,
                Source::Time if controller == ECHO_TIME_FINE => *kept = (*kept & !FINE_MASK) | u16::from(value),
                Source::Tape if controller == ECHO_TAPE_LENGTH && !self.started => {
                    *kept = u16::from(value.min(ECHO_TAPE_LENGTH_MOST));
                }
                _ => {}
            }
        }
    }

    /// The present value of field `number`; `None` past the family's
    /// table.
    #[must_use]
    pub fn read(&self, number: u16) -> Option<i32> {
        let place = usize::from(number);
        let field = parameters(self.code)?.get(place)?;
        Some(field.hold(i32::from(*self.values.get(place)?)))
    }
}

/// Whether two lists of values are the same, for the assertions below.
#[cfg(any(feature = "hallreverb", feature = "bandvocoder"))]
const fn same(one: &[u8], other: &[u8]) -> bool {
    let (mut one, mut other) = (one, other);
    loop {
        match (one.split_first(), other.split_first()) {
            (None, None) => return true,
            (Some((first, rest)), Some((other_first, other_rest))) if *first == *other_first => {
                one = rest;
                other = other_rest;
            }
            _ => return false,
        }
    }
}

// The kernels' controllers and starting values are these, where built.
const _: () = {
    assert!(RETURN_LEVEL == crate::midi::controller::VOLUME);
};
#[cfg(feature = "effects")]
const _: () = {
    use super::common;
    assert!(common::RETURN_LEVEL == RETURN_LEVEL);
    assert!(common::INPUT_LEVEL_FIRST == INPUT_LEVEL_FIRST);
    assert!(common::INPUT_LEVEL_LAST == INPUT_LEVEL_LAST);
    assert!(common::TAKE_MASK == TAKE_MASK);
    assert!(common::MIX == MIX);
    assert!(common::FAMILY_FIRST == FAMILY_FIRST);
    assert!(super::CHANNEL_MASK == TAKE_BITS);
};
#[cfg(feature = "tapeecho")]
const _: () = {
    use super::tapeecho::{self as kernel, default};
    assert!(kernel::TIME_COARSE == ECHO_TIME_COARSE);
    assert!(kernel::TIME_FINE == ECHO_TIME_FINE);
    assert!(kernel::TAPE_LENGTH == ECHO_TAPE_LENGTH);
    assert!(kernel::TAPE_LENGTH_MOST == ECHO_TAPE_LENGTH_MOST);
    assert!(kernel::FEEDBACK == FAMILY_FIRST);
    assert!(kernel::HEAD_LEVEL_FIRST == FAMILY_FIRST + 1);
    assert!(kernel::WOW_DEPTH_CONTROLLER == FAMILY_FIRST + 5);
    assert!(kernel::HISS_CONTROLLER == FAMILY_FIRST + 12);
    assert!(kernel::INERTIA == FAMILY_FIRST + 13);
    assert!(kernel::SPRING_LEVEL == FAMILY_FIRST + 14);
    assert!(default::TIME_MS == echo::TIME_MS);
    assert!(default::FEEDBACK == echo::FEEDBACK);
    let [kernel_1, kernel_2, kernel_3, kernel_4] = default::HEAD_LEVELS;
    let [head_1, head_2, head_3, head_4] = echo::HEAD_LEVELS;
    assert!(kernel_1 == head_1 && kernel_2 == head_2 && kernel_3 == head_3 && kernel_4 == head_4);
    assert!(default::WOW_DEPTH == echo::WOW_DEPTH);
    assert!(default::WOW_RATE == echo::WOW_RATE);
    assert!(default::FLUTTER_DEPTH == echo::FLUTTER_DEPTH);
    assert!(default::FLUTTER_RATE == echo::FLUTTER_RATE);
    assert!(default::TONE == echo::TONE);
    assert!(default::LOW_CUT == echo::LOW_CUT);
    assert!(default::SATURATION == echo::SATURATION);
    assert!(default::HISS == echo::HISS);
    assert!(default::INERTIA == echo::INERTIA);
    assert!(default::SPRING[0] == echo::SPRING[0]);
    assert!(default::SPRING[1] == echo::SPRING[1]);
    assert!(default::SPRING[2] == echo::SPRING[2]);
    assert!(default::TAPE_LENGTH == echo::TAPE_LENGTH);
};
#[cfg(feature = "hallreverb")]
const _: () = {
    use super::hallreverb::laws;
    assert!(laws::DECAY == FAMILY_FIRST);
    assert!(laws::LOW_CUT == FAMILY_FIRST + REVERB_OWN as u8 - 1);
    assert!(laws::CONTROLS == REVERB_OWN);
    assert!(same(&laws::DEFAULTS, &REVERB_DEFAULTS));
};
#[cfg(feature = "bandvocoder")]
const _: () = {
    use super::bandvocoder::{self as kernel, defaults};
    assert!(kernel::MODULATOR == FAMILY_FIRST);
    assert!(kernel::CARRIER_NOISE == FAMILY_FIRST + VOCODER_OWN as u8 - 1);
    let starts = [
        defaults::MODULATOR,
        defaults::CARRIER,
        defaults::BANDS,
        defaults::RELEASE,
        defaults::ATTACK,
        defaults::FORMANT_SHIFT,
        defaults::SENSITIVITY,
        defaults::SIBILANCE,
        defaults::AIR,
        defaults::GATE,
        defaults::WAVEFORM,
        defaults::DETUNE,
        defaults::CARRIER_NOISE,
    ];
    assert!(same(&starts, &VOCODER_DEFAULTS));
};
