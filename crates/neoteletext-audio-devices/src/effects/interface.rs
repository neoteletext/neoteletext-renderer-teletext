//! Each effect family's settings, without its processing: the name of
//! every setting, its range, the controller that sets it and its value at
//! the start (`neoteletext-common/docs/audio/effects.md`).
//!
//! The table from a setting to the controller that sets it is public
//! ([`settings`], [`setting`], [`set_messages`]), so that a program sets an
//! effect by its setting's name in the setting's own scale and finds here
//! the control change, or for the tape echo's time the pair, that carries
//! it; and [`accepts`] says which messages an effect takes, as each
//! synthesizer family's interface does.
//!
//! It builds under the feature `interface` alone, as every family's
//! interface does, so that a program reads the same tables with no effect
//! kernel built; where a kernel is built, its controllers and defaults are
//! asserted equal to these.
//!
//! A setting's value is its controller's, 0 to 127, as a synthesizer's
//! knob is its byte; the tape echo's time is its 14-bit pair (controllers
//! 27 and 59) in milliseconds, and its tape length the value set before
//! the start, held to the longest tape; and the vocoder's band count and
//! its own carrier's waveform are choices of their named positions, the
//! place of the range their controller's value falls in, each sent as its
//! range's first value (BV-3), as synth106's switch is sent as the first
//! value of its position's band (S106-24); and the graphic equaliser's bands
//! are decibels, −12 to +12, each sent as its controller's centre, 64, plus
//! the decibels (`graphicequaliser.md` GEQ-3). A page's rules read a band as
//! its controller's value, 52 to 76, since a rule's values are unsigned
//! (GEQ-10, RULE-44): [`rule_fields`] is the table they read, the same as
//! [`parameters`] but for the bands. A setting's number is its place in
//! its family's table and is never reused or reordered; new settings are
//! added at the end.

use crate::midi::controller::{ALL_NOTES_OFF, ALL_SOUND_OFF, OMNI_OFF, POLY_ON, RESET_ALL_CONTROLLERS};
use crate::midi::{ChannelMessage, DATA_MAX, Linear, Message, PatchField, Unit, status};

/// The return level (effects.md EFX-3; MIDI-82's square law).
pub const RETURN_LEVEL: u8 = crate::midi::controller::VOLUME;
/// The input level of input 0; input `c`'s is this plus `c`.
pub const INPUT_LEVEL_FIRST: u8 = 20;
/// The input level of input 3.
pub const INPUT_LEVEL_LAST: u8 = 23;
/// The take mask: its low four bits.
pub const TAKE_MASK: u8 = 24;
/// The mix.
pub const MIX: u8 = 25;
/// The first of each family's own controllers.
pub const FAMILY_FIRST: u8 = 102;
/// The bits of the take mask: one for each input.
const TAKE_BITS: u8 = 0x0F;

/// The tape echo's time, coarse: it sets the time's seven high bits and
/// clears the low seven (MIDI-75).
pub const ECHO_TIME_COARSE: u8 = 27;
/// The tape echo's time, fine: the low seven bits.
pub const ECHO_TIME_FINE: u8 = 59;
/// The tape echo's tape length, read before the start only.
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

/// The fields every family has first, in this order (effects.md
/// EFX-13): the return level, the four input levels, the take mask and the mix.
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
    /// pair (MIDI-75; `neoteletext-common/docs/audio/tapeecho.md`, TE-3).
    Time,
    /// The tape echo's tape length, controller [`ECHO_TAPE_LENGTH`], 0 to
    /// [`ECHO_TAPE_LENGTH_MOST`]: read before the start alone, so that
    /// after the start it sets nothing.
    Tape,
    /// One controller read in ranges, the field a choice of one position a
    /// range: the field's value is the place of the range the controller's
    /// value falls in, and a position is sent as its range's first value.
    /// The slice is each range's first value, rising from 0; the last runs
    /// to 127. The vocoder's band count, controller 104 (BV-3).
    Ranges(u8, &'static [u8]),
    /// One controller centred at [`CENTRED_AT`]: the field's value is the
    /// controller's less 64, held to the field's range, and a value is
    /// sent as 64 plus it. The graphic equaliser's bands, controllers 102
    /// to 111, in decibels from −12 to +12 (`graphicequaliser.md` GEQ-3).
    /// The setting's `start` is the controller's value at the start.
    Centred(u8),
}

/// The controller value a [`Source::Centred`] field reads as zero: 64,
/// a 7-bit controller's centre (`graphicequaliser.md` GEQ-3: "sent as 64
/// plus the decibels").
pub const CENTRED_AT: u8 = 64;

/// The place of the range `value` falls in, of the ranges starting at
/// `firsts` ([`Source::Ranges`]).
#[must_use]
pub const fn range_of(firsts: &[u8], value: u8) -> u16 {
    let place = crate::midi::band_of(firsts, value);
    if place > u16::MAX as usize { 0 } else { place as u16 }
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
    /// Its value at the start in the field's own scale: [`Setting::start`],
    /// or for a field centred on its controller ([`Source::Centred`]) the
    /// controller's value at the start less [`CENTRED_AT`].
    #[must_use]
    pub const fn start_value(self) -> i32 {
        match self.source {
            Source::Centred(_) => (self.start as i32).saturating_sub(CENTRED_AT as i32),
            _ => self.start as i32,
        }
    }

    /// Whether a message after the start still sets it: every setting but
    /// the tape length, which sizes the effect's memory and is set only
    /// before the start.
    #[must_use]
    pub const fn settable_after_start(self) -> bool {
        !matches!(self.source, Source::Tape)
    }
}

/// A setting of one controller.
const fn controlled(controller: u8, start: u8) -> Setting {
    Setting { source: Source::Controller(controller), start: start as u16 }
}

/// A setting of one controller read in the ranges starting at `firsts`,
/// starting at the range that holds the controller's value `start`.
const fn ranged(controller: u8, firsts: &'static [u8], start: u8) -> Setting {
    Setting { source: Source::Ranges(controller, firsts), start: range_of(firsts, start) }
}

/// The common settings at the start: the return at the top, every input
/// level at nothing, no take, and the wet sound alone (effects.md
/// EFX-3, the table's column "At the start").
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

// An effect has no panel: its sections are its design documents'. The
// common settings are `neoteletext-common/docs/audio/effects.md`'s; each
// family's own are its design's section "Controls", but for those its design
// gives a section of their own.

/// The settings every family has: `neoteletext-common/docs/audio/effects.md`,
/// EFX-3, "The common controllers".
const COMMON_CONTROLLERS: &str = "The common controllers";
/// A family's own settings: section 6 of the echo's and the reverb's
/// designs and section 8 of the vocoder's, each headed "Controls".
const CONTROLS: &str = "Controls";
/// The tape echo's spring, built behind its own feature: the echo's
/// design, section 8, "The optional spring".
const OPTIONAL_SPRING: &str = "The optional spring";
/// The vocoder's own carrier, silent while the carrier is an audio
/// channel: the vocoder's design, section 7, "The own carrier".
const OWN_CARRIER: &str = "The own carrier";

/// The common fields' names, ranges and units.
///
/// The levels and the mix are positions: the levels follow MIDI-82's
/// square law and the mix splits `v ÷ 127` into a dry and a wet gain
/// (EFX-3). The take is the mask of the channels taken, a bit each.
macro_rules! common_fields {
    () => {
        [
            PatchField::range("return", 0, VALUE_MOST).group(COMMON_CONTROLLERS),
            PatchField::range("input_0", 0, VALUE_MOST).group(COMMON_CONTROLLERS),
            PatchField::range("input_1", 0, VALUE_MOST).group(COMMON_CONTROLLERS),
            PatchField::range("input_2", 0, VALUE_MOST).group(COMMON_CONTROLLERS),
            PatchField::range("input_3", 0, VALUE_MOST).group(COMMON_CONTROLLERS),
            PatchField::range("take", 0, TAKE_BITS as i32).unit(Unit::Bits).group(COMMON_CONTROLLERS),
            PatchField::range("mix", 0, VALUE_MOST).group(COMMON_CONTROLLERS).main(),
        ]
    };
}

/// A family's own controller field, 0 to 127, in section `group`: a
/// position, which the family's law turns into its amount along a curve
/// (each design's table of controls, the column "Range and law").
const fn own(name: &'static str, group: &'static str) -> PatchField {
    PatchField::range(name, 0, VALUE_MOST).group(group)
}

/// The tape echo's fields: the common ones, then its own in controller
/// order (`neoteletext-common/docs/audio/tapeecho.md`, the design's section 6).
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const tapeecho_PARAMETERS: [PatchField; tapeecho_FIELDS] = {
    let common = common_fields!();
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        // The time is its pair's 14-bit value in milliseconds, held to at
        // least 20 ms (and at most the tape length, which the law cannot
        // know), and the feedback the value in per cent, 121 to 127 held
        // at 120 (TE-3).
        PatchField::range("time", 0, TIME_MOST)
            .unit(Unit::Milliseconds)
            .group(CONTROLS)
            .main()
            .law(Linear::new(Unit::Milliseconds, 0, 1, 1).held(ECHO_TIME_LEAST_MS, TIME_MOST)),
        own("feedback", CONTROLS)
            .unit(Unit::Percent)
            .main()
            .law(Linear::new(Unit::Percent, 0, 1, 1).held(0, ECHO_FEEDBACK_MOST)),
        own("head_1", CONTROLS),
        own("head_2", CONTROLS),
        own("head_3", CONTROLS),
        own("head_4", CONTROLS),
        own("wow_depth", CONTROLS),
        own("wow_rate", CONTROLS),
        own("flutter_depth", CONTROLS),
        own("flutter_rate", CONTROLS),
        own("tone", CONTROLS),
        own("low_cut", CONTROLS),
        own("drive", CONTROLS),
        // 0 off; otherwise −90 + 50 (v − 1) ÷ 126 dBFS (TE-3), in tenths
        // of a decibel: (−113,900 + 500 v) ÷ 126.
        own("hiss", CONTROLS).law(Linear::new(Unit::Decibels, -113_900, 500, 126).in_parts(10).on_from(1)),
        own("inertia", CONTROLS),
        own("spring_level", OPTIONAL_SPRING),
        own("spring_decay", OPTIONAL_SPRING),
        // 30 + 50 v ÷ 127 ms (TE-3), in tenths of a millisecond:
        // (38,100 + 500 v) ÷ 127.
        own("spring_length", OPTIONAL_SPRING).law(Linear::new(Unit::Milliseconds, 38_100, 500, 127).in_parts(10)),
        // 0.5 s × (v + 1), v held to 32 (TE-3): a position, since 0 is
        // half a second. It sizes the echo's memory, so it is read before
        // the start alone (TE-10).
        PatchField::range("tape_length", 0, ECHO_TAPE_LENGTH_MOST as i32)
            .group(CONTROLS)
            .at_start_only()
            .law(Linear::new(Unit::Milliseconds, TAPE_HALF_SECOND_MS, TAPE_HALF_SECOND_MS, 1)),
    ]
};
/// How many fields the tape echo has.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const tapeecho_FIELDS: usize = COMMON_FIELDS + 19;
/// The shortest time the echo's law reads, in milliseconds (TE-3).
const ECHO_TIME_LEAST_MS: i32 = 20;
/// The most feedback, in per cent: 121 to 127 hold at it (TE-3).
const ECHO_FEEDBACK_MOST: i32 = 120;
/// Half a second, in milliseconds: the tape length's step (TE-3).
const TAPE_HALF_SECOND_MS: i32 = 500;

/// The tape echo's settings at the start, field by field.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const tapeecho: [Setting; tapeecho_FIELDS] = [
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
/// Source: the echo's design, section 6, the column "Default";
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

/// Why the hall reverb's `size` changes nothing, in the words HR-5 requires
/// its description to publish (`neoteletext-common/docs/audio/hallreverb.md`,
/// HR-5).
pub const SIZE_INERT: &str = "accepted and changes nothing: the size is fixed at 0.80";

/// The hall reverb's fields: the common ones, then its own in controller
/// order (`neoteletext-common/docs/audio/hallreverb.md`, the design's section
/// 6). `size` is accepted and changes nothing while the size is fixed.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const hallreverb_PARAMETERS: [PatchField; hallreverb_FIELDS] = {
    let common = common_fields!();
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        own("decay", CONTROLS).main(),
        own("pre_delay", CONTROLS).main(),
        // Accepted at every value and changing no sample (HR-5), which the
        // description says in HR-5's own words.
        own("size", CONTROLS).inert(SIZE_INERT),
        own("damping", CONTROLS),
        own("bass", CONTROLS),
        // 32 × v ÷ 127 samples (HR-3), in tenths of a sample.
        own("depth", CONTROLS).law(Linear::new(Unit::Samples, 0, 320, 127).in_parts(10)),
        own("early_level", CONTROLS),
        own("high_cut", CONTROLS),
        own("low_cut", CONTROLS),
    ]
};
/// The hall reverb's own controllers, 102 to 110.
const REVERB_OWN: usize = 9;
/// How many fields the hall reverb has.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const hallreverb_FIELDS: usize = COMMON_FIELDS + REVERB_OWN;

/// The hall reverb's values at the start, from controller 102 on: decay
/// 1.99 s, pre-delay 19.4 ms, size 0.80, damping 0.40, bass 1.20, depth
/// 12.1 samples, early level −11.9 dB, high cut 10.1 kHz, low cut 39.9 Hz.
///
/// Source: the reverb's design, section 6, the column "Default";
/// asserted equal to the kernel's `hallreverb::laws::DEFAULTS`
/// where it is built.
pub const REVERB_DEFAULTS: [u8; REVERB_OWN] = [59, 25, 106, 50, 80, 48, 64, 98, 29];

/// The hall reverb's settings at the start, field by field.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const hallreverb: [Setting; hallreverb_FIELDS] = {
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
/// controller order (`neoteletext-common/docs/audio/bandvocoder.md`, the
/// design's section 8).
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const bandvocoder_PARAMETERS: [PatchField; bandvocoder_FIELDS] = {
    let common = common_fields!();
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        own("modulator", CONTROLS),
        own("carrier", CONTROLS),
        // A choice of the six counts, named by the count, so that a script
        // sets the count it means; each is sent as its range's first value
        // (BV-3, [`BAND_RANGES_FROM`]).
        PatchField::choice("bands", &BAND_COUNTS).group(CONTROLS).main(),
        own("release", CONTROLS).main(),
        own("attack", CONTROLS),
        // (v − 64) ÷ 64 octave (BV-3), in 64ths of an octave.
        own("formant_shift", CONTROLS).main().law(Linear::new(Unit::Octaves, -64, 1, 1).in_parts(64)),
        own("sensitivity", CONTROLS),
        own("sibilance", CONTROLS),
        own("air", CONTROLS),
        // 0 off; otherwise −96 + v ÷ 2 dBFS (BV-3), in halves of a
        // decibel.
        own("gate", CONTROLS).law(Linear::new(Unit::Decibels, -192, 1, 1).in_parts(2).on_from(1)),
        // The own carrier's two waveforms, each sent as its range's first
        // value (BV-3, [`WAVEFORM_RANGES_FROM`]).
        PatchField::choice("waveform", &CARRIER_WAVEFORMS).group(OWN_CARRIER),
        // 30 × v ÷ 127 cents (BV-3), in tenths of a cent.
        own("detune", OWN_CARRIER).law(Linear::new(Unit::Cents, 0, 300, 127).in_parts(10)),
        own("carrier_noise", OWN_CARRIER),
    ]
};
/// The vocoder's own controllers, 102 to 114.
const VOCODER_OWN: usize = 13;

/// The vocoder's band counts, the positions of its `bands` setting, each
/// named by its count, in the order of controller 104's ranges (BV-3).
pub const BAND_COUNTS: [&str; 6] = ["8", "12", "16", "20", "24", "32"];
/// The first value of each of controller 104's ranges, in the order of
/// [`BAND_COUNTS`] (BV-3: "0 to 21: 8; 22 to 42: 12; 43 to 63: 16; 64 to
/// 84: 20; 85 to 105: 24; 106 to 127: 32"): the value each count is sent
/// as. Asserted equal to the kernel's where it is built.
pub const BAND_RANGES_FROM: [u8; 6] = [0, 22, 43, 64, 85, 106];
const _: () = assert!(BAND_RANGES_FROM[0] == 0);
/// The own carrier's waveforms, the positions of the vocoder's `waveform`
/// setting, in the order of controller 112's ranges (BV-3).
pub const CARRIER_WAVEFORMS: [&str; 2] = ["sawtooth", "pulse"];
/// The first value of each of controller 112's ranges, in the order of
/// [`CARRIER_WAVEFORMS`] (BV-3: "0 to 63 sawtooth, 64 to 127 pulse"): the
/// value each waveform is sent as. Asserted equal to the kernel's where it
/// is built.
pub const WAVEFORM_RANGES_FROM: [u8; 2] = [0, 64];
const _: () = assert!(WAVEFORM_RANGES_FROM[0] == 0 && WAVEFORM_RANGES_FROM.len() == CARRIER_WAVEFORMS.len());
/// How many fields the vocoder has.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const bandvocoder_FIELDS: usize = COMMON_FIELDS + VOCODER_OWN;

/// The vocoder's values at the start, from controller 102 on: the
/// modulator on channel 0, the own carrier, 20 bands, a release of 29.7 ms,
/// the automatic attack, no formant shift, +12 dB, sibilance 64, air 32, a
/// gate at −84 dBFS, the sawtooth, 5.9 cents of detune and no carrier
/// noise.
///
/// Source: the vocoder's design, section 8; asserted equal to
/// the kernel's `bandvocoder::defaults` where it is built.
pub const VOCODER_DEFAULTS: [u8; VOCODER_OWN] = [0, 127, 74, 36, 0, 64, 64, 64, 32, 24, 0, 25, 0];

/// The vocoder's settings at the start, field by field.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const bandvocoder: [Setting; bandvocoder_FIELDS] = {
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
        ranged(FAMILY_FIRST + 2, &BAND_RANGES_FROM, bands),
        controlled(FAMILY_FIRST + 3, release),
        controlled(FAMILY_FIRST + 4, attack),
        controlled(FAMILY_FIRST + 5, formant),
        controlled(FAMILY_FIRST + 6, sensitivity),
        controlled(FAMILY_FIRST + 7, sibilance),
        controlled(FAMILY_FIRST + 8, air),
        controlled(FAMILY_FIRST + 9, gate),
        ranged(FAMILY_FIRST + 10, &WAVEFORM_RANGES_FROM, waveform),
        controlled(FAMILY_FIRST + 11, detune),
        controlled(FAMILY_FIRST + 12, noise),
    ]
};

/// The graphic equaliser's bands, each named by its ISO 266 nominal centre
/// in hertz (`graphicequaliser.md` GEQ-3), controllers 102 to 111.
pub const EQUALISER_BANDS: [&str; EQUALISER_OWN] = [
    "band_31_5",
    "band_63",
    "band_125",
    "band_250",
    "band_500",
    "band_1000",
    "band_2000",
    "band_4000",
    "band_8000",
    "band_16000",
];
/// The graphic equaliser's own controllers, 102 to 111.
const EQUALISER_OWN: usize = 10;
/// The most decibels a band is raised or cut (GEQ-3): its field reads
/// −12 to +12.
pub const EQUALISER_MOST_DECIBELS: i32 = 12;
/// The graphic equaliser's section of settings: `graphicequaliser.md`'s
/// table of GEQ-3 names them bands.
const BANDS: &str = "Bands";

/// A band of the graphic equaliser as a script sets and reads it: decibels,
/// −12 to +12.
const fn band(name: &'static str) -> PatchField {
    PatchField::range(name, -EQUALISER_MOST_DECIBELS, EQUALISER_MOST_DECIBELS).unit(Unit::Decibels).group(BANDS)
}

/// A band of the graphic equaliser as a page's rules read it: its
/// controller's value, 64 plus the decibels, 52 to 76 (GEQ-10).
const fn rule_band(name: &'static str) -> PatchField {
    PatchField::range(
        name,
        (CENTRED_AT as i32).saturating_sub(EQUALISER_MOST_DECIBELS),
        (CENTRED_AT as i32).saturating_add(EQUALISER_MOST_DECIBELS),
    )
    .group(BANDS)
}

/// The graphic equaliser's fields as a script names them: the common ones,
/// then its ten bands in controller order
/// (`neoteletext-common/docs/audio/graphicequaliser.md` GEQ-3).
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const graphicequaliser_PARAMETERS: [PatchField; graphicequaliser_FIELDS] = {
    let common = common_fields!();
    let [b0, b1, b2, b3, b4, b5, b6, b7, b8, b9] = EQUALISER_BANDS;
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        band(b0),
        band(b1),
        band(b2),
        band(b3),
        band(b4),
        // The middle band is the one a small panel shows alone, as the
        // published tables say (neoteletext-common
        // `api/schemas/nt-audio.tables.json`).
        band(b5).main(),
        band(b6),
        band(b7),
        band(b8),
        band(b9),
    ]
};

/// The graphic equaliser's fields as a page's rules read them (appendix
/// A.14 of `page-rules.md`, GEQ-10): [`graphicequaliser_PARAMETERS`] with
/// each band its controller's value, 52 to 76.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
pub const graphicequaliser_RULE_FIELDS: [PatchField; graphicequaliser_FIELDS] = {
    let common = common_fields!();
    let [b0, b1, b2, b3, b4, b5, b6, b7, b8, b9] = EQUALISER_BANDS;
    [
        common[0],
        common[1],
        common[2],
        common[3],
        common[4],
        common[5],
        common[6],
        rule_band(b0),
        rule_band(b1),
        rule_band(b2),
        rule_band(b3),
        rule_band(b4),
        rule_band(b5).main(),
        rule_band(b6),
        rule_band(b7),
        rule_band(b8),
        rule_band(b9),
    ]
};
/// How many fields the graphic equaliser has.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const graphicequaliser_FIELDS: usize = COMMON_FIELDS + EQUALISER_OWN;

/// Each band's controller value at the start: 64, 0 dB (GEQ-3, the column
/// "At the start"). Asserted equal to the kernel's
/// `graphicequaliser::defaults` where it is built.
pub const EQUALISER_DEFAULTS: [u8; EQUALISER_OWN] = [CENTRED_AT; EQUALISER_OWN];

/// A band of the graphic equaliser: controller `controller`, centred.
const fn centred(controller: u8, start: u8) -> Setting {
    Setting { source: Source::Centred(controller), start: start as u16 }
}

/// The graphic equaliser's settings at the start, field by field.
#[allow(non_upper_case_globals, reason = "DEC-8236: a device's name is always lower case")]
const graphicequaliser: [Setting; graphicequaliser_FIELDS] = {
    let [b0, b1, b2, b3, b4, b5, b6, b7, b8, b9] = EQUALISER_DEFAULTS;
    [
        COMMON[0],
        COMMON[1],
        COMMON[2],
        COMMON[3],
        COMMON[4],
        COMMON[5],
        COMMON[6],
        centred(FAMILY_FIRST, b0),
        centred(FAMILY_FIRST + 1, b1),
        centred(FAMILY_FIRST + 2, b2),
        centred(FAMILY_FIRST + 3, b3),
        centred(FAMILY_FIRST + 4, b4),
        centred(FAMILY_FIRST + 5, b5),
        centred(FAMILY_FIRST + 6, b6),
        centred(FAMILY_FIRST + 7, b7),
        centred(FAMILY_FIRST + 8, b8),
        centred(FAMILY_FIRST + 9, b9),
    ]
};

/// An effect family, as its settings know it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub enum Kind {
    /// The tape echo, `tapeecho`.
    tapeecho,
    /// The hall reverb, `hallreverb`.
    hallreverb,
    /// The channel vocoder, `bandvocoder`.
    bandvocoder,
    /// The ten-band graphic equaliser, `graphicequaliser`.
    graphicequaliser,
}

/// Every effect family, in the order a listing shows them.
pub const KINDS: [Kind; 4] = [Kind::tapeecho, Kind::hallreverb, Kind::bandvocoder, Kind::graphicequaliser];

impl Kind {
    /// The family's name, which a person names it by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::tapeecho => "tapeecho",
            Self::hallreverb => "hallreverb",
            Self::bandvocoder => "bandvocoder",
            Self::graphicequaliser => "graphicequaliser",
        }
    }

    /// The family named `name`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        KINDS.into_iter().find(|kind| kind.name() == name)
    }
}

/// The settings of effect family `kind`, a setting's number being its
/// place.
#[must_use]
pub const fn parameters(kind: Kind) -> &'static [PatchField] {
    match kind {
        Kind::tapeecho => &tapeecho_PARAMETERS,
        Kind::hallreverb => &hallreverb_PARAMETERS,
        Kind::bandvocoder => &bandvocoder_PARAMETERS,
        Kind::graphicequaliser => &graphicequaliser_PARAMETERS,
    }
}

/// The fields of effect family `kind` as a page's rules read them (RULE-29,
/// appendix A of `page-rules.md`): [`parameters`], but for the graphic
/// equaliser's bands, which a rule reads as their controllers' values
/// (GEQ-10), since a rule's values are unsigned (RULE-44).
#[must_use]
pub const fn rule_fields(kind: Kind) -> &'static [PatchField] {
    match kind {
        Kind::graphicequaliser => &graphicequaliser_RULE_FIELDS,
        _ => parameters(kind),
    }
}

/// The settings of effect family `kind`, in the order of its
/// [`parameters`]: the table from each to the controller that sets it and
/// its value at the start.
#[must_use]
pub const fn settings(kind: Kind) -> &'static [Setting] {
    match kind {
        Kind::tapeecho => &tapeecho,
        Kind::hallreverb => &hallreverb,
        Kind::bandvocoder => &bandvocoder,
        Kind::graphicequaliser => &graphicequaliser,
    }
}

/// The value setting `number` of effect family `kind` takes at the start,
/// from its table of settings, the one place it is defined; `None` past
/// the table.
#[must_use]
pub fn default_value(kind: Kind, number: u16) -> Option<i32> {
    Some(settings(kind).get(usize::from(number))?.start_value())
}

/// The number and setting of the setting named `name` of effect family
/// `kind`; `None` for a name the family does not have.
#[must_use]
pub fn setting(kind: Kind, name: &str) -> Option<(u16, Setting)> {
    let place = parameters(kind).iter().position(|field| field.name == name)?;
    let setting = *settings(kind).get(place)?;
    Some((u16::try_from(place).ok()?, setting))
}

/// The most control changes one setting takes: the tape echo's time, a
/// coarse and a fine controller.
pub const MOST_SET_MESSAGES: usize = 2;

/// The control changes, in order, that set setting `number` of effect
/// family `kind` to `value`, in the setting's own scale (the range its
/// [`parameters`] give): one control change, or for the tape echo's time
/// the coarse controller with the seven high bits and then the fine one
/// with the low seven; a choice read in ranges is sent as its range's
/// first value ([`Source::Ranges`]), and a centred one as 64 plus the value
/// ([`Source::Centred`]). Each is on MIDI channel 1, since every channel
/// addresses an effect (effects.md EFX-3). `None` for a setting past
/// the family's table and a value outside the setting's range. The tape
/// length is given too, for the setup before the start: after the start
/// the effect passes it over ([`Setting::settable_after_start`]).
#[must_use]
pub fn set_messages(kind: Kind, number: u16, value: i32) -> Option<([ChannelMessage; MOST_SET_MESSAGES], usize)> {
    let place = usize::from(number);
    let field = parameters(kind).get(place)?;
    if value < field.least || value > field.greatest {
        return None;
    }
    let source = settings(kind).get(place)?.source;
    // A centred field's value is a distance from the controller's centre.
    let value = match source {
        Source::Centred(_) => value.checked_add(i32::from(CENTRED_AT))?,
        _ => value,
    };
    let value = u16::try_from(value).ok()?;
    let control = |controller: u8, value: u16| -> Option<ChannelMessage> {
        Some(ChannelMessage { status: status::CONTROL_CHANGE, data1: controller, data2: u8::try_from(value).ok()? })
    };
    let unused = ChannelMessage { status: status::CONTROL_CHANGE, data1: 0, data2: 0 };
    match source {
        Source::Controller(controller) | Source::Centred(controller) => {
            Some(([control(controller, value)?, unused], 1))
        }
        Source::Tape => Some(([control(ECHO_TAPE_LENGTH, value)?, unused], 1)),
        Source::Ranges(controller, firsts) => {
            Some(([control(controller, u16::from(*firsts.get(usize::from(value))?))?, unused], 1))
        }
        Source::Time => {
            let coarse = control(ECHO_TIME_COARSE, value >> FINE_BITS)?;
            let fine = control(ECHO_TIME_FINE, value & FINE_MASK)?;
            Some(([coarse, fine], MOST_SET_MESSAGES))
        }
    }
}

/// Whether effect family `kind` acts on `message`
/// (effects.md EFX-3, and each effect's document): on any MIDI
/// channel, a control change of a setting's controller ([`settings`]: the
/// common ones, 7 and 20 to 25, and the family's own from
/// [`FAMILY_FIRST`], with the tape echo's time pair and tape length), or
/// of the channel mode messages 120, 121 and 123 to 127 (MIDI-84 to
/// MIDI-86), every data byte at most 127; and for the channel vocoder its
/// own carrier's note off, note on and pitch bend
/// (`neoteletext-common/docs/audio/bandvocoder.md`, BV-2). A system exclusive
/// message, a program change, a pressure and every other controller are not
/// taken.
#[must_use]
pub fn accepts(kind: Kind, message: &Message<'_>) -> bool {
    let Message::Channel(message) = *message else { return false };
    if message.data1 > DATA_MAX || message.data2 > DATA_MAX {
        return false;
    }
    match message.kind() {
        status::CONTROL_CHANGE => {
            let controller = message.data1;
            matches!(controller, ALL_SOUND_OFF | RESET_ALL_CONTROLLERS | ALL_NOTES_OFF | OMNI_OFF..=POLY_ON)
                || settings(kind).iter().any(|setting| match setting.source {
                    Source::Controller(own) | Source::Ranges(own, _) | Source::Centred(own) => own == controller,
                    Source::Time => controller == ECHO_TIME_COARSE || controller == ECHO_TIME_FINE,
                    Source::Tape => controller == ECHO_TAPE_LENGTH,
                })
        }
        status::NOTE_OFF | status::NOTE_ON | status::PITCH_BEND => kind == Kind::bandvocoder,
        _ => false,
    }
}

/// Whether two lists of values are the same, for the assertions below.
#[cfg(any(feature = "hallreverb", feature = "bandvocoder", feature = "graphicequaliser"))]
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
    assert!(same(&kernel::BAND_RANGES_FROM, &BAND_RANGES_FROM));
    assert!(kernel::BANDS == FAMILY_FIRST + 2);
    assert!(kernel::PULSE_FROM == WAVEFORM_RANGES_FROM[1]);
    assert!(kernel::WAVEFORM == FAMILY_FIRST + 10);
};
#[cfg(feature = "graphicequaliser")]
const _: () = {
    use super::graphicequaliser::{self as kernel, defaults};
    assert!(kernel::BAND_FIRST == FAMILY_FIRST);
    assert!(kernel::BAND_LAST == FAMILY_FIRST + EQUALISER_OWN as u8 - 1);
    assert!(kernel::BANDS == EQUALISER_OWN);
    assert!(kernel::CENTRE == CENTRED_AT);
    assert!(kernel::MOST_DECIBELS as i32 == EQUALISER_MOST_DECIBELS);
    assert!(same(&defaults::BANDS, &EQUALISER_DEFAULTS));
};
