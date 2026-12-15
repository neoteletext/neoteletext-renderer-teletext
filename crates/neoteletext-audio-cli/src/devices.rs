//! The devices by name: what each is, its settings, and how a patch, a
//! bank and settings make one ready to play.
//!
//! Every instrument is played through its MIDI interface
//! ([`Instrument`]): it starts from a bank, and a patch given alone is
//! made a bank of one, so that the instrument starts on it as it would on
//! program 0 of any bank. Settings are applied to that patch before it is
//! made a bank, except where a device takes them only as messages: the
//! synth7's function settings and its operator switch, which are
//! parameter changes sent after the start.

use std::fmt;

use neoteletext_audio_devices::effects::interface::{self as effect_interface, Kind};
use neoteletext_audio_devices::midi::{Banks, ChannelMessage, Instrument, PatchField, SettingError, status};
use neoteletext_audio_devices::{synth7, synth8, synth53, synth80, synth106, synth303, synth808, synth6581, synthd};

/// What a device is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types, reason = "DEC-8236: a device's name is always lower case")]
pub enum Device {
    /// A sound chip of three voices and a filter, in either revision.
    synth6581(synth6581::Variant),
    /// The six-operator FM synthesizer.
    synth7,
    /// The six-voice analogue polysynth, or its earlier sixty.
    synth106(synth106::Model),
    /// The three-oscillator analogue monosynth.
    synthd,
    /// The five-voice analogue polysynth, in one of three revisions.
    synth53(synth53::Model),
    /// The eight-voice analogue polysynth with two patches.
    synth8,
    /// The two-channel analogue polysynth with presets.
    synth80,
    /// The bass line synthesizer.
    synth303,
    /// The analogue drum machine.
    synth808,
    /// An effect that plays a recording through itself.
    Effect(Kind),
}

/// A device's name and its one line for a musician.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// The name it is called by on the command line.
    pub name: &'static str,
    /// The device.
    pub device: Device,
    /// What it is, in a line.
    pub summary: &'static str,
}

/// Every device, in the order `neottx-audio list` gives them.
pub const DEVICES: [Entry; 17] = [
    Entry {
        name: "synth6581",
        device: Device::synth6581(synth6581::Variant::synth6581),
        summary: "8-bit home computer sound chip: 3 voices, a resonant filter that bends and distorts",
    },
    Entry {
        name: "synth8580",
        device: Device::synth6581(synth6581::Variant::synth8580),
        summary: "the same chip's later revision: a cleaner, straighter filter",
    },
    Entry {
        name: "synth7",
        device: Device::synth7,
        summary: "six-operator FM synthesizer, 16 voices; reads synth7 voice and 32-voice bank .syx files",
    },
    Entry {
        name: "synth106",
        device: Device::synth106(synth106::Model::synth106),
        summary: "six-voice analogue polysynth, one oscillator a voice with sub, chorus I and II",
    },
    Entry {
        name: "synth60",
        device: Device::synth106(synth106::Model::synth60),
        summary: "the same polysynth's earlier model, with its own panel",
    },
    Entry {
        name: "synthd",
        device: Device::synthd,
        summary: "three-oscillator analogue monosynth with a ladder filter",
    },
    Entry {
        name: "synth53",
        device: Device::synth53(synth53::Model::synth53),
        summary: "five-voice analogue polysynth with poly-mod, later revision",
    },
    Entry {
        name: "synth52",
        device: Device::synth53(synth53::Model::synth52),
        summary: "the same polysynth, earlier revisions and their filter chips",
    },
    Entry {
        name: "synth51",
        device: Device::synth53(synth53::Model::synth51),
        summary: "the same polysynth, earliest revision (sounds as synth52)",
    },
    Entry {
        name: "synth8",
        device: Device::synth8,
        summary: "eight-voice analogue polysynth, two patches split or layered",
    },
    Entry {
        name: "synth80",
        device: Device::synth80,
        summary: "eight-voice two-channel analogue polysynth with its factory presets",
    },
    Entry {
        name: "synth303",
        device: Device::synth303,
        summary: "monophonic bass line synthesizer with accent and slide",
    },
    Entry {
        name: "synth808",
        device: Device::synth808,
        summary: "analogue drum machine: kick, snare, toms, claps, hats, cymbal and more",
    },
    Entry { name: "tapeecho", device: Device::Effect(Kind::tapeecho), summary: "tape echo with spring reverb" },
    Entry { name: "hallreverb", device: Device::Effect(Kind::hallreverb), summary: "hall reverb" },
    Entry {
        name: "bandvocoder",
        device: Device::Effect(Kind::bandvocoder),
        summary: "channel vocoder: a voice shapes its own carrier, played by notes",
    },
    Entry {
        name: "graphicequaliser",
        device: Device::Effect(Kind::graphicequaliser),
        summary: "ten-band graphic equaliser, 31.5 Hz to 16 kHz, each band -12 to +12 dB",
    },
];

/// The device named `name`.
#[must_use]
pub fn find(name: &str) -> Option<Entry> {
    DEVICES.iter().copied().find(|entry| entry.name == name)
}

/// Why a device could not be made ready.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DeviceError {
    /// A setting the device does not have.
    NoSuchSetting(String),
    /// A value that is not a number or one of the setting's choices.
    NotAValue {
        /// The setting.
        name: String,
        /// The value given.
        value: String,
    },
    /// A value outside the setting's range.
    OutOfRange {
        /// The setting.
        name: String,
        /// The value given.
        value: i32,
        /// Its least value.
        least: i32,
        /// Its greatest.
        greatest: i32,
    },
    /// A value the table's range allows that the device refuses where it
    /// is given: the setting.
    Refused {
        /// The setting.
        name: String,
        /// Why.
        reason: &'static str,
    },
    /// A patch file the device does not read, with the device's reason.
    Patch(String),
    /// Settings given with a bank, which holds many patches.
    SettingsOnBank,
    /// Something the device does not do.
    NotDone(&'static str),
}

impl fmt::Display for DeviceError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchSetting(name) => {
                write!(out, "no setting is named {name}: `neottx-audio describe DEVICE` lists them")
            }
            Self::NotAValue { name, value } => write!(out, "{name}={value}: not a number or one of its choices"),
            Self::OutOfRange { name, value, least, greatest } => {
                write!(out, "{name}={value}: outside its range, {least} to {greatest}")
            }
            Self::Refused { name, reason } => write!(out, "{name}: {reason}"),
            Self::Patch(reason) => write!(out, "the patch file is not one this device reads: {reason}"),
            Self::SettingsOnBank => write!(
                out,
                "--set changes one patch, and this file is a bank: give one patch, or pick the bank's patch with --program alone"
            ),
            Self::NotDone(what) => write!(out, "{what}"),
        }
    }
}

impl std::error::Error for DeviceError {}

/// A device's settings, by number: the number is the place in this table.
#[must_use]
pub fn parameters(device: Device) -> &'static [PatchField] {
    match device {
        Device::synth6581(_) => &synth6581::interface::PARAMETERS,
        Device::synth7 => &synth7::interface::PARAMETERS,
        Device::synth106(model) => synth106::interface::parameters(model),
        Device::synthd => &synthd::interface::PARAMETERS,
        Device::synth53(_) => &synth53::interface::PARAMETERS,
        Device::synth8 => &synth8::interface::PARAMETERS,
        Device::synth80 => &synth80::interface::PARAMETERS,
        Device::synth303 => &synth303::interface::PARAMETERS,
        Device::synth808 => &synth808::interface::PARAMETERS,
        Device::Effect(kind) => effect_interface::parameters(kind),
    }
}

/// The value setting `number` takes when nothing sets it, as the device's
/// own table gives it: in its default patch, or for an effect at its start.
#[must_use]
pub fn default_value(device: Device, number: u16) -> Option<i32> {
    match device {
        Device::synth6581(_) => synth6581::interface::default_value(number),
        Device::synth7 => synth7::interface::default_value(number),
        Device::synth106(model) => synth106::interface::default_value(model, number),
        Device::synthd => synthd::interface::default_value(number),
        Device::synth53(model) => synth53::interface::default_value(model.variant(), number),
        Device::synth8 => synth8::interface::default_value(number),
        Device::synth80 => synth80::interface::default_value(number),
        Device::synth303 => synth303::interface::default_value(number),
        Device::synth808 => synth808::interface::default_value(number),
        Device::Effect(kind) => effect_interface::default_value(kind, number),
    }
}

/// A device's named presets, which `--preset` chooses.
#[must_use]
pub fn presets(device: Device) -> Vec<&'static str> {
    match device {
        Device::synth80 => synth80::presets::PRESETS.iter().map(|(name, _)| *name).collect(),
        _ => Vec::new(),
    }
}

/// What MIDI a device takes besides notes, for `describe`.
#[must_use]
pub const fn messages(device: Device) -> &'static str {
    match device {
        Device::synth6581(_) => {
            "Notes do not play it: it is played by ASID system exclusive register writes, as a tracker for the chip sends them. A patch is one full register update."
        }
        Device::synth7 => {
            "16 parts, one a MIDI channel. Notes, velocity, pitch bend, modulation wheel, breath, foot, aftertouch, sustain; program change chooses a voice of the bank; synth7 voice dumps and parameter changes are taken as system exclusive."
        }
        Device::synth106(_) => {
            "Notes, pitch bend, modulation wheel, sustain, volume; the panel's sliders and switches as its own system exclusive and control changes; program change chooses a patch of the bank."
        }
        Device::synthd => {
            "One voice on every channel. Notes, pitch bend, modulation wheel, volume, sustain; program change chooses a patch of the bank."
        }
        Device::synth53(_) => {
            "One part on every channel. Notes, pitch bend, modulation wheel, sustain; program and edit buffer dumps as system exclusive; program change chooses a program of the bank."
        }
        Device::synth8 => {
            "Two patches, upper and lower, on channels 1 and 2. Notes, pitch bend, modulation, sustain; program change chooses a patch of the bank."
        }
        Device::synth80 => {
            "One instrument on every channel. Notes, velocity, pitch bend, modulation wheel, sustain; program change chooses a patch of the bank; the settings as control changes."
        }
        Device::synth303 => {
            "One voice on every channel. Notes (a held note slides into the next), velocity 100 and above accents; the settings as control changes."
        }
        Device::synth808 => {
            "Each drum on its own key, the General MIDI drum map's; velocity 100 and above accents; the settings as control changes."
        }
        Device::Effect(Kind::bandvocoder) => {
            "The settings as control changes on any channel. Notes play the vocoder's own carrier, with pitch bend."
        }
        Device::Effect(_) => "The settings as control changes on any channel.",
    }
}

/// A value for setting `field`: a whole number, or one of its choices by
/// name.
///
/// # Errors
/// [`DeviceError::NotAValue`] and [`DeviceError::OutOfRange`].
pub fn parse_value(field: &PatchField, value: &str) -> Result<i32, DeviceError> {
    let number = match field.values.iter().position(|choice| choice.eq_ignore_ascii_case(value)) {
        Some(place) => i32::try_from(place).ok(),
        None => value.parse::<i32>().ok(),
    }
    .ok_or_else(|| DeviceError::NotAValue { name: field.name.to_owned(), value: value.to_owned() })?;
    field.check(number).map_err(|_| DeviceError::OutOfRange {
        name: field.name.to_owned(),
        value: number,
        least: field.least,
        greatest: field.greatest,
    })
}

/// The settings `settings` read against `device`'s table: each setting's
/// number and value.
///
/// # Errors
/// A [`DeviceError`] for an unknown name or a value it does not take.
pub fn resolve(device: Device, settings: &[(String, String)]) -> Result<Vec<(u16, i32)>, DeviceError> {
    let table = parameters(device);
    settings
        .iter()
        .map(|(name, value)| {
            let (place, field) = table
                .iter()
                .enumerate()
                .find(|(_, field)| field.name == name)
                .ok_or_else(|| DeviceError::NoSuchSetting(name.clone()))?;
            let number = u16::try_from(place).map_err(|_| DeviceError::NoSuchSetting(name.clone()))?;
            Ok((number, parse_value(field, value)?))
        })
        .collect()
}

/// What a device is given before it plays.
#[derive(Clone, Debug, Default)]
pub struct Choice<'a> {
    /// The bytes of a patch or bank file, in the device's own form.
    pub patch: Option<&'a [u8]>,
    /// The settings, by number, in order.
    pub settings: Vec<(u16, i32)>,
    /// The program to choose before the first note, from a bank.
    pub program: Option<u8>,
    /// A preset to start from, by name.
    pub preset: Option<String>,
}

/// An instrument ready to start: the instrument, its bank images, and the
/// messages to give it at the start, in order, before anything else.
pub struct Ready {
    /// The instrument.
    pub instrument: Box<dyn Instrument>,
    /// Its banks: images in the device's own bank form.
    pub images: Vec<Vec<u8>>,
    /// Messages to give it right after its start.
    pub start: Vec<StartMessage>,
}

impl Ready {
    /// The banks, borrowed.
    #[must_use]
    pub fn banks(&self) -> Banks<'_> {
        let images: Vec<&[u8]> = self.images.iter().map(Vec::as_slice).collect();
        Banks::new(&images)
    }
}

/// A message given at the start.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StartMessage {
    /// A channel message.
    Channel(ChannelMessage),
    /// A system exclusive message, every byte after its `F0`.
    SystemExclusive(Vec<u8>),
}

/// Every MIDI channel, for a program change that must reach every part.
const MIDI_CHANNELS: u8 = 16;

/// Program changes to `program` on every channel.
fn program_changes(program: Option<u8>) -> Vec<StartMessage> {
    program.map_or_else(Vec::new, |program| {
        (0..MIDI_CHANNELS)
            .map(|channel| StartMessage::Channel(ChannelMessage::new(status::PROGRAM_CHANGE, channel, program, 0)))
            .collect()
    })
}

/// A patch given, or a bank: the result of reading a patch file.
enum Given<P> {
    Patch(P),
    Bank(Vec<u8>),
}

/// Reads `bytes` as one patch with `check_patch`, or as a bank with
/// `check_bank`, the patch first.
fn given<P, E1: fmt::Debug, E2: fmt::Debug>(
    bytes: &[u8],
    check_patch: impl Fn(&[u8]) -> Result<P, E1>,
    check_bank: impl Fn(&[u8]) -> Result<(), E2>,
) -> Result<Given<P>, DeviceError> {
    match check_patch(bytes) {
        Ok(patch) => Ok(Given::Patch(patch)),
        Err(patch_error) => match check_bank(bytes) {
            Ok(()) => Ok(Given::Bank(bytes.to_vec())),
            Err(bank_error) => {
                Err(DeviceError::Patch(format!("as one patch: {patch_error:?}; as a bank: {bank_error:?}")))
            }
        },
    }
}

/// The patch of a device that takes its settings on a patch, or its bank.
fn patch_or_bank<P: Clone, E1: fmt::Debug, E2: fmt::Debug>(
    device: Device,
    choice: &Choice<'_>,
    default: P,
    check_patch: impl Fn(&[u8]) -> Result<P, E1>,
    check_bank: impl Fn(&[u8]) -> Result<(), E2>,
    set: impl Fn(&mut P, u16, i32) -> Result<(), SettingError>,
) -> Result<Given<P>, DeviceError> {
    let given = match choice.patch {
        Some(bytes) => given(bytes, check_patch, check_bank)?,
        None => Given::Patch(default),
    };
    match given {
        Given::Bank(_) if !choice.settings.is_empty() => Err(DeviceError::SettingsOnBank),
        Given::Bank(image) => Ok(Given::Bank(image)),
        Given::Patch(mut patch) => {
            for &(number, value) in &choice.settings {
                set(&mut patch, number, value).map_err(|error| setting_error(device, error, number))?;
            }
            Ok(Given::Patch(patch))
        }
    }
}

/// A setting refused by a device's setter after [`resolve`] passed it,
/// named by the device's table.
fn setting_error(device: Device, error: SettingError, number: u16) -> DeviceError {
    let name = parameters(device)
        .get(usize::from(number))
        .map_or_else(|| format!("setting {number}"), |field| field.name.to_owned());
    let in_table = parameters(device).get(usize::from(number)).is_some();
    match error {
        // A setting of the table that the patch has no place for: the
        // synth6581's second writes to its control registers.
        SettingError::NoSuchSetting if in_table => DeviceError::Refused {
            name,
            reason: "the device takes this setting only as a message while it plays, never on a patch",
        },
        SettingError::NoSuchSetting => DeviceError::NoSuchSetting(name),
        SettingError::OutOfRange => DeviceError::Refused { name, reason: "the device does not take this value here" },
        SettingError::NoSuchPart => DeviceError::Refused { name, reason: "the device has no such part" },
    }
}

/// A preset is a synth80 thing alone.
fn no_preset(choice: &Choice<'_>) -> Result<(), DeviceError> {
    if choice.preset.is_some() {
        return Err(DeviceError::NotDone("this device has no presets: `neottx-audio describe DEVICE` lists any"));
    }
    Ok(())
}

/// The patch a device would start on, in the device's own patch file form:
/// what `neottx-audio patch` writes.
///
/// # Errors
/// A [`DeviceError`] for a patch file, a bank, a setting or a preset the
/// device does not take.
pub fn patch_file(device: Device, choice: &Choice<'_>) -> Result<Vec<u8>, DeviceError> {
    let one = |given: Given<Vec<u8>>| match given {
        Given::Patch(bytes) => Ok(bytes),
        Given::Bank(_) => Err(DeviceError::NotDone("the file is a bank: `neottx-audio patch` writes one patch")),
    };
    let ready = prepare_patch(device, choice)?;
    one(ready)
}

/// The device's patch, settings applied, as patch file bytes, or its bank.
#[allow(clippy::too_many_lines, reason = "one arm a device, each of the same shape: split, they would be read apart")]
fn prepare_patch(device: Device, choice: &Choice<'_>) -> Result<Given<Vec<u8>>, DeviceError> {
    if !matches!(device, Device::synth80) {
        no_preset(choice)?;
    }
    let ok = |result: Result<(), SettingError>| result;
    Ok(match device {
        Device::synth6581(_) => {
            use synth6581::interface::{Patch, check_patch, pack_patch};
            match patch_or_bank(
                device,
                choice,
                Patch::default(),
                check_patch,
                |_| Err("a register update is one patch"),
                set_6581,
            )? {
                Given::Patch(patch) => Given::Patch(pack_patch(&patch).to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synth7 => {
            let (voice, _functions) = synth7_voice(choice)?;
            match voice {
                Given::Patch(voice) => Given::Patch(synth7::interface::pack_patch(&voice, 0).to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synth106(model) => {
            use synth106::interface::{MOST_PATCH_BYTES, check_bank, check_patch, pack_patch, set_parameter};
            match patch_or_bank(
                device,
                choice,
                synth106::Patch::default_for(model),
                |bytes| check_patch(model, bytes),
                |bytes| check_bank(model, bytes).map(|_| ()),
                |patch, number, value| ok(set_parameter(model, patch, number, value)),
            )? {
                Given::Patch(patch) => {
                    let mut out = [0; MOST_PATCH_BYTES];
                    let length = pack_patch(model, &patch, 0, 0, &mut out);
                    Given::Patch(out.get(..length).unwrap_or_default().to_vec())
                }
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synthd => {
            use synthd::interface::{DEFAULT_PATCH, PATCH_BYTES, check_bank, check_patch, set_parameter};
            let check = |bytes: &[u8]| {
                check_patch(bytes)?;
                <[u8; PATCH_BYTES]>::try_from(bytes).map_err(|_| synthd::PatchFault::Length(bytes.len()))
            };
            match patch_or_bank(
                device,
                choice,
                DEFAULT_PATCH,
                check,
                |bytes| check_bank(bytes).map(|_| ()),
                set_parameter,
            )? {
                Given::Patch(values) => Given::Patch(values.to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synth53(model) => {
            use synth53::interface::{Program, check_bank, check_patch, edit_buffer_dump, set_parameter};
            match patch_or_bank(
                device,
                choice,
                Program::default_for(model.variant()),
                check_patch,
                |bytes| check_bank(bytes).map(|_| ()),
                set_parameter,
            )? {
                Given::Patch(program) => Given::Patch(edit_buffer_dump(&program).to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synth8 => {
            use synth8::interface::{check_bank, check_patch, pack_patch, set_parameter};
            match patch_or_bank(
                device,
                choice,
                synth8::Patch::DEFAULT,
                check_patch,
                |bytes| check_bank(bytes).map(|_| ()),
                set_parameter,
            )? {
                Given::Patch(patch) => Given::Patch(pack_patch(&patch).to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synth80 => {
            use synth80::interface::{check_bank, check_patch, pack_patch, set_parameter};
            let start = match &choice.preset {
                None => synth80::Patch::DEFAULT,
                Some(name) => synth80_preset(name)?,
            };
            match patch_or_bank(
                device,
                choice,
                start,
                check_patch,
                |bytes| check_bank(bytes).map(|_| ()),
                set_parameter,
            )? {
                Given::Patch(patch) => Given::Patch(pack_patch(&patch).to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synth303 => {
            use synth303::interface::{check_bank, check_patch, pack_patch, set_parameter};
            match patch_or_bank(
                device,
                choice,
                synth303::Patch::default(),
                check_patch,
                |bytes| check_bank(bytes).map(|_| ()),
                set_parameter,
            )? {
                Given::Patch(patch) => Given::Patch(pack_patch(&patch).to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::synth808 => {
            use synth808::interface::{check_bank, check_patch, pack_patch, set_parameter};
            match patch_or_bank(
                device,
                choice,
                synth808::Patch::default(),
                check_patch,
                |bytes| check_bank(bytes).map(|_| ()),
                set_parameter,
            )? {
                Given::Patch(patch) => Given::Patch(pack_patch(&patch).to_vec()),
                Given::Bank(image) => Given::Bank(image),
            }
        }
        Device::Effect(_) => return Err(DeviceError::NotDone("an effect has no patch: give its settings with --set")),
    })
}

/// The synth80 patch of preset `name`, its tone on both channels.
fn synth80_preset(name: &str) -> Result<synth80::Patch, DeviceError> {
    synth80::presets::PRESETS
        .iter()
        .find(|(preset, _)| preset.eq_ignore_ascii_case(name))
        .map(|&(_, tone)| synth80::Patch::with_tones(tone, tone))
        .ok_or(DeviceError::NotDone("no preset of that name: `neottx-audio describe synth80` lists them"))
}

/// Sets register `number` of a synth6581 full update.
fn set_6581(patch: &mut synth6581::interface::Patch, number: u16, value: i32) -> Result<(), SettingError> {
    let field = synth6581::interface::PARAMETERS.get(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    let value = u8::try_from(field.check(value)?).map_err(|_| SettingError::OutOfRange)?;
    let place = patch.values.get_mut(usize::from(number)).ok_or(SettingError::NoSuchSetting)?;
    *place = value;
    Ok(())
}

/// The synth7's voice, its voice settings applied, or its bank; and the
/// settings that are not of the voice, as parameter changes.
fn synth7_voice(
    choice: &Choice<'_>,
) -> Result<(Given<synth7::Patch>, Vec<synth7::sysex::ParameterChange>), DeviceError> {
    use synth7::interface::{check_bank, check_patch, parameter_of};
    use synth7::sysex::{Parameter, ParameterChange};
    let mut given_voice = match choice.patch {
        Some(bytes) => given(bytes, check_patch, check_bank)?,
        None => Given::Patch(synth7::Patch::DEFAULT),
    };
    let mut changes = Vec::new();
    for &(number, value) in &choice.settings {
        let parameter =
            parameter_of(number).ok_or_else(|| setting_error(Device::synth7, SettingError::NoSuchSetting, number))?;
        let byte = u8::try_from(value).map_err(|_| setting_error(Device::synth7, SettingError::OutOfRange, number))?;
        match (&mut given_voice, parameter) {
            (Given::Patch(patch), Parameter::Voice(voice_parameter)) => {
                match patch.with_parameter(voice_parameter, byte) {
                    Ok(edited) => *patch = edited,
                    // The operator switch is the part's, not the voice's.
                    Err(_) => changes.push(ParameterChange { channel: 0, parameter, value: byte }),
                }
            }
            (Given::Bank(_), Parameter::Voice(_)) => return Err(DeviceError::SettingsOnBank),
            (_, Parameter::Function(_)) => changes.push(ParameterChange { channel: 0, parameter, value: byte }),
        }
    }
    Ok((given_voice, changes))
}

/// Makes instrument `device` ready: its patch or bank, its settings and its
/// program.
///
/// # Errors
/// A [`DeviceError`] for a patch file, a setting, a preset or a program the
/// device does not take.
pub fn prepare(device: Device, choice: &Choice<'_>) -> Result<Ready, DeviceError> {
    let mut start = Vec::new();
    let instrument: Box<dyn Instrument> = match device {
        Device::synth6581(variant) => {
            // The chip has no bank: its patch is a register update given
            // at the start.
            if (choice.patch.is_some() || !choice.settings.is_empty())
                && let Given::Patch(bytes) = prepare_patch(device, choice)?
            {
                start.push(StartMessage::SystemExclusive(bytes.get(1..).unwrap_or_default().to_vec()));
            }
            if choice.program.is_some() {
                return Err(DeviceError::NotDone("the chip has no programs: give a register update with --patch"));
            }
            no_preset(choice)?;
            Box::new(synth6581::midi::Midi::new(variant, synth6581::ChipClock::Pal))
        }
        Device::synth7 => return prepare_synth7(choice),
        Device::synth106(model) => Box::new(synth106::midi::Midi::new(synth106::synth106::new(model))),
        Device::synthd => Box::new(synthd::midi::Midi::new(synthd::synthd::new())),
        Device::synth53(model) => Box::new(synth53::midi::Midi::new(synth53::synth53::new(model))),
        Device::synth8 => Box::new(synth8::midi::Midi::new(synth8::synth8::new())),
        Device::synth80 => Box::new(synth80::midi::Midi::new(synth80::synth80::new())),
        Device::synth303 => Box::new(synth303::midi::Midi::new(synth303::synth303::new())),
        Device::synth808 => Box::new(synth808::midi::Midi::new(synth808::synth808::new())),
        Device::Effect(_) => {
            return Err(DeviceError::NotDone("an effect plays a recording: use `neottx-audio effect`"));
        }
    };
    if matches!(device, Device::synth6581(_)) {
        return Ok(Ready { instrument, images: Vec::new(), start });
    }
    let image = match prepare_patch(device, choice)? {
        Given::Bank(image) => image,
        Given::Patch(bytes) => bank_of_one(device, &bytes)?,
    };
    start.extend(program_changes(choice.program));
    Ok(Ready { instrument, images: vec![image], start })
}

/// Makes the synth7 ready: its voice or bank, the program, and the settings
/// that are not of the voice as parameter changes to every part.
fn prepare_synth7(choice: &Choice<'_>) -> Result<Ready, DeviceError> {
    no_preset(choice)?;
    let (voice, changes) = synth7_voice(choice)?;
    let image = match voice {
        Given::Patch(voice) => {
            synth7::interface::build_bank(&[voice]).map_err(|_| DeviceError::NotDone("a bank of one voice"))?.to_vec()
        }
        Given::Bank(image) => image,
    };
    let mut start = program_changes(choice.program);
    // A function setting is the part's: every part takes it.
    for change in changes {
        for channel in 0..MIDI_CHANNELS {
            let message = synth7::sysex::parameter_change(synth7::sysex::ParameterChange { channel, ..change })
                .ok_or(DeviceError::NotDone("a parameter change the synth7 does not take"))?;
            start.push(StartMessage::SystemExclusive(message.get(1..).unwrap_or_default().to_vec()));
        }
    }
    Ok(Ready { instrument: Box::new(synth7::midi::Midi::new()), images: vec![image], start })
}

/// The bank image of one patch, given in the device's patch file form.
fn bank_of_one(device: Device, bytes: &[u8]) -> Result<Vec<u8>, DeviceError> {
    let fault = |_| DeviceError::NotDone("a bank of one patch");
    match device {
        Device::synth106(model) => {
            let patch = synth106::interface::check_patch(model, bytes).map_err(|_| DeviceError::NotDone("a patch"))?;
            let mut out = [0; synth106::interface::MOST_PATCH_BYTES];
            let length = synth106::interface::build_bank(model, &[patch], 0, &mut out).map_err(fault)?;
            Ok(out.get(..length).unwrap_or_default().to_vec())
        }
        Device::synth53(_) => {
            let program = synth53::interface::check_patch(bytes).map_err(|_| DeviceError::NotDone("a program"))?;
            let mut out = [0; synth53::interface::PROGRAM_DUMP_BYTES];
            let length =
                synth53::interface::build_bank(0, &[program], &mut out).map_err(|_| DeviceError::NotDone("a bank"))?;
            Ok(out.get(..length).unwrap_or_default().to_vec())
        }
        // Every other device's bank is its patches back to back.
        _ => Ok(bytes.to_vec()),
    }
}
