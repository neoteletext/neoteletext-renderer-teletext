//! `neottx-audio`: play MIDI files on software synthesizers and drum machines,
//! and recordings through effects, to WAV files.
#![forbid(unsafe_code)]
// The command reads its arguments and files from outside: nothing they
// hold may make it panic.
#![deny(
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use neoteletext_audio_cli::devices::{self, Choice, Device, DeviceError, Entry};
use neoteletext_audio_cli::json::Json;
use neoteletext_audio_cli::render::{self, Report};
use neoteletext_audio_cli::wav::{WavReader, WavWriter};
use neoteletext_audio_cli::{SAMPLE_RATE, smf, syx};

const HELP: &str = "\
neottx-audio plays MIDI files on software synthesizers and drum machines, and
recordings through effects, and writes what they play as WAV files.

Every device is computed sample by sample in whole numbers, so the same
input makes the same file, bit for bit, on every computer.

Usage:
  neottx-audio list                     the devices, one a line
  neottx-audio describe DEVICE [--json] a device's settings by panel section:
                                        ranges, units, defaults
  neottx-audio render DEVICE SONG.mid [options] -o OUT.wav
  neottx-audio effect EFFECT IN.wav [--set NAME=VALUE ...] -o OUT.wav
  neottx-audio patch DEVICE [--patch FILE] [--set NAME=VALUE ...] -o OUT
  neottx-audio help [COMMAND]

Give - for a file to read standard input or write standard output.

Run `neottx-audio help render` for an example of each command.
";

const HELP_RENDER: &str = "\
neottx-audio render DEVICE SONG.mid [options] -o OUT.wav
neottx-audio render DEVICE SONG.mid MORE.mid ... [options] --out-dir FOLDER

Plays a Standard MIDI File (type 0 or 1) on one device and writes a WAV
file: 48,000 samples a second, 16 bits, mono. Every track and channel is
played on the device; the tempo changes in the file are followed. Several
songs in one go each become FOLDER/NAME.wav.

Options:
  --patch FILE        start from this patch or bank, in the device's own
                      file form: for synth7 a single voice (.syx, 163 bytes)
                      or 32-voice bank (.syx, 4,104 bytes); for the others
                      what `neottx-audio patch` writes
  --set NAME=VALUE    change one setting of the patch; repeat for more.
                      VALUE is a number in the setting's range or one of
                      its choices by name (`neottx-audio describe DEVICE`)
  --program N         choose program N (0 to 127) of a bank before the
                      first note
  --preset NAME       start from a named preset (synth80)
  --tail SECONDS      how long to go on after the song's end, for releases
                      and echoes to finish (default 1)
  -o, --output FILE   the WAV file to write

Examples:
  neottx-audio render synth303 bassline.mid --set cutoff=40 --set resonance=100 -o bass.wav
  neottx-audio render synth7 song.mid --patch rom1a.syx --program 10 -o song.wav
  neottx-audio render synth808 beat.mid --tail 2 -o beat.wav
  neottx-audio effect tapeecho vocal.wav --set time=375 --set feedback=60 -o echo.wav
  neottx-audio patch synth7 --patch brass.syx --set op1_output_level=90 -o brighter.syx
";

const HELP_EFFECT: &str = "\
neottx-audio effect EFFECT IN.wav [--set NAME=VALUE ...] [--tail SECONDS] -o OUT.wav

Plays a WAV recording (16 or 24 bits, 48,000 samples a second, any number
of channels, mixed to mono) through an effect. The recording is heard dry
beside the effect's return, as on a mixing desk's send, at input 0's level
(input_0, 127 unless set). Set take=1 to let the effect's own mix setting
decide dry and wet instead.

  --tail SECONDS      how long to go on after the recording ends (default 1)
";

const HELP_PATCH: &str = "\
neottx-audio patch DEVICE [--patch FILE] [--set NAME=VALUE ...] [--preset NAME] -o OUT

Writes a device's patch in its own file form: the default patch, or the
patch read with --patch, with the settings changed. For synth7 the file is
a single voice dump (.syx) in the instrument's own format, which its
librarians read.
";

/// The tail when none is given: one second.
const DEFAULT_TAIL_SAMPLES: u64 = SAMPLE_RATE as u64;

/// The most bytes of a file the command reads: the largest any of its
/// readers takes.
const MOST_INPUT_BYTES: usize = {
    let midi = smf::MOST_FILE_BYTES;
    let sysex = syx::MOST_FILE_BYTES;
    if midi > sysex { midi } else { sysex }
};

/// Why the command stopped, as it says it.
type Failure = String;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            let _ = writeln!(io::stderr(), "neottx-audio: {failure}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<(), Failure> {
    let Some((command, rest)) = arguments.split_first() else {
        print(HELP);
        return Ok(());
    };
    match command.as_str() {
        "list" => list(rest),
        "describe" => describe(rest),
        "render" => render_command(rest),
        "effect" => effect_command(rest),
        "patch" => patch_command(rest),
        "help" | "--help" | "-h" => {
            print(match rest.first().map(String::as_str) {
                Some("render") => HELP_RENDER,
                Some("effect") => HELP_EFFECT,
                Some("patch") => HELP_PATCH,
                _ => HELP,
            });
            Ok(())
        }
        "--version" | "-V" => {
            print(concat!("neottx-audio ", env!("CARGO_PKG_VERSION"), "\n"));
            Ok(())
        }
        other => Err(format!("no command is named {other}: run `neottx-audio help`")),
    }
}

/// Writes to standard output; a closed pipe is no fault of the command.
fn print(text: &str) {
    let _ = io::stdout().write_all(text.as_bytes());
}

/// The options of `render`, `effect` and `patch`, read in one pass.
#[derive(Default)]
struct Options {
    inputs: Vec<String>,
    output: Option<String>,
    out_dir: Option<String>,
    patch: Option<String>,
    settings: Vec<(String, String)>,
    program: Option<u8>,
    preset: Option<String>,
    tail: Option<u64>,
    json: bool,
}

/// The value after option `name`.
fn value_of<'a>(name: &str, rest: &mut impl Iterator<Item = &'a String>) -> Result<&'a String, Failure> {
    rest.next().ok_or_else(|| format!("{name} needs a value"))
}

fn options(arguments: &[String]) -> Result<Options, Failure> {
    let mut options = Options::default();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        // `--name=value` is `--name value`.
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_owned())),
            _ => (argument.as_str(), None),
        };
        let mut value = |name: &str| -> Result<String, Failure> {
            match &inline {
                Some(value) => Ok(value.clone()),
                None => value_of(name, &mut rest).cloned(),
            }
        };
        match name {
            "-o" | "--output" => options.output = Some(value(name)?),
            "--out-dir" => options.out_dir = Some(value(name)?),
            "--patch" => options.patch = Some(value(name)?),
            "--set" => {
                let setting = value(name)?;
                let (key, val) = setting
                    .split_once('=')
                    .ok_or_else(|| format!("--set {setting}: give NAME=VALUE, as --set cutoff=64"))?;
                options.settings.push((key.to_owned(), val.to_owned()));
            }
            "--program" => {
                let text = value(name)?;
                let program = text.parse::<u8>().ok().filter(|&program| program <= MOST_PROGRAM);
                options.program = Some(program.ok_or_else(|| format!("--program {text}: give 0 to {MOST_PROGRAM}"))?);
            }
            "--preset" => options.preset = Some(value(name)?),
            "--tail" => {
                let text = value(name)?;
                options.tail = Some(
                    render::seconds_to_samples(&text).ok_or_else(|| format!("--tail {text}: give seconds, as 1.5"))?,
                );
            }
            "--json" => options.json = true,
            "-" => options.inputs.push(argument.clone()),
            flag if flag.starts_with('-') => return Err(format!("no option is named {flag}: run `neottx-audio help`")),
            _ => options.inputs.push(argument.clone()),
        }
    }
    Ok(options)
}

/// The greatest program number: MIDI's program change carries 7 bits.
const MOST_PROGRAM: u8 = 127;

fn list(rest: &[String]) -> Result<(), Failure> {
    if let Some(extra) = rest.first() {
        return Err(format!("list takes nothing after it, not {extra}"));
    }
    let width = devices::DEVICES.iter().map(|entry| entry.name.len()).max().unwrap_or(0);
    let mut text = String::new();
    for entry in devices::DEVICES {
        let kind = if matches!(entry.device, Device::Effect(_)) { "effect" } else { "instrument" };
        let _ = writeln!(text, "{:width$}  {kind:10}  {}", entry.name, entry.summary);
    }
    print(&text);
    Ok(())
}

/// The device named by the first input.
fn device_of(options: &mut Options, command: &str) -> Result<Entry, Failure> {
    if options.inputs.is_empty() {
        return Err(format!("{command} needs a device: `neottx-audio list` names them"));
    }
    let name = options.inputs.remove(0);
    devices::find(&name).ok_or_else(|| format!("no device is named {name}: `neottx-audio list` names them"))
}

fn describe(rest: &[String]) -> Result<(), Failure> {
    let mut options = options(rest)?;
    let entry = device_of(&mut options, "describe")?;
    let text = if options.json { describe_json(entry).to_text() } else { describe_text(entry) };
    print(&text);
    Ok(())
}

/// What `describe --json` prints: every setting with its number, name,
/// panel section, unit, range, choices and default.
fn describe_json(entry: Entry) -> Json {
    let fields = devices::parameters(entry.device);
    let settings = (0_u16..)
        .zip(fields)
        .map(|(number, field)| {
            let default = devices::default_value(entry.device, number);
            Json::Object(vec![
                ("number", Json::Number(i64::from(number))),
                ("name", Json::Text(field.name.to_owned())),
                ("group", Json::Text(field.group.to_owned())),
                ("unit", Json::Text(field.unit.name().to_owned())),
                ("least", Json::Number(i64::from(field.least))),
                ("greatest", Json::Number(i64::from(field.greatest))),
                ("default", default.map_or(Json::Null, |value| Json::Number(i64::from(value)))),
                ("choices", Json::Array(field.values.iter().map(|choice| Json::Text((*choice).to_owned())).collect())),
            ])
        })
        .collect();
    let kind = if matches!(entry.device, Device::Effect(_)) { "effect" } else { "instrument" };
    Json::Object(vec![
        ("name", Json::Text(entry.name.to_owned())),
        ("kind", Json::Text(kind.to_owned())),
        ("summary", Json::Text(entry.summary.to_owned())),
        ("sample_rate", Json::Number(i64::from(SAMPLE_RATE))),
        ("messages", Json::Text(devices::messages(entry.device).to_owned())),
        (
            "presets",
            Json::Array(devices::presets(entry.device).iter().map(|name| Json::Text((*name).to_owned())).collect()),
        ),
        ("settings", Json::Array(settings)),
    ])
}

/// What `describe` prints: the settings under their panel sections, in
/// the order the sections first appear in the device's table.
fn describe_text(entry: Entry) -> String {
    let fields = devices::parameters(entry.device);
    let mut text = format!(
        "{}: {}\n\n{}\n\nSettings (--set NAME=VALUE), by panel section:\n",
        entry.name,
        entry.summary,
        devices::messages(entry.device)
    );
    let width = fields.iter().map(|field| field.name.len()).max().unwrap_or(0);
    let mut groups: Vec<&str> = Vec::new();
    for field in fields {
        if !groups.contains(&field.group) {
            groups.push(field.group);
        }
    }
    for group in groups {
        let _ = writeln!(text, "\n  {group}");
        for (number, field) in (0_u16..).zip(fields).filter(|(_, field)| field.group == group) {
            let default = devices::default_value(entry.device, number).map_or_else(String::new, |value| {
                let shown = usize::try_from(value)
                    .ok()
                    .and_then(|place| field.values.get(place))
                    .map_or_else(|| value.to_string(), |choice| (*choice).to_owned());
                format!(", default {shown}")
            });
            let range = if field.values.is_empty() {
                format!("{} to {} ({})", field.least, field.greatest, field.unit.name())
            } else {
                field.values.join(" | ")
            };
            let _ = writeln!(text, "    {:width$}  {range}{default}", field.name);
        }
    }
    let presets = devices::presets(entry.device);
    if !presets.is_empty() {
        text.push_str("\nPresets (--preset NAME):\n");
        for name in presets {
            let _ = writeln!(text, "  {name}");
        }
    }
    text.push_str(UNITS_NOTE);
    text
}

/// What the units `describe` shows mean.
const UNITS_NOTE: &str = "
A position is a knob's or slider's place along its travel; what it does
along the way is the device's own curve. A panel number is the number the
real instrument shows for the control.
";

/// Reads a whole file, or standard input for `-`, refusing more than the
/// command's readers take.
fn read_input(path: &str) -> Result<Vec<u8>, Failure> {
    let reader: Box<dyn Read> = if path == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(File::open(path).map_err(|error| format!("{path}: {error}"))?)
    };
    let mut bytes = Vec::new();
    let limit = u64::try_from(MOST_INPUT_BYTES).unwrap_or(u64::MAX).saturating_add(1);
    reader.take(limit).read_to_end(&mut bytes).map_err(|error| format!("{path}: {error}"))?;
    if bytes.len() > MOST_INPUT_BYTES {
        return Err(format!("{path}: longer than the {MOST_INPUT_BYTES} bytes this command reads"));
    }
    Ok(bytes)
}

/// Writes a WAV file at `path`, or to standard output for `-`, from what
/// `produce` hands its writer.
fn write_wav<T>(
    path: &str,
    produce: impl FnOnce(&mut dyn FnMut(&[i16]) -> io::Result<()>) -> Result<T, render::RenderError>,
) -> Result<T, Failure> {
    let fail = |error: &dyn std::fmt::Display| format!("{path}: {error}");
    if path == "-" {
        let mut writer = WavWriter::new(BufWriter::new(io::stdout().lock()), SAMPLE_RATE).map_err(|e| fail(&e))?;
        let result = produce(&mut |samples| writer.write(samples)).map_err(|e| fail(&e))?;
        writer.finish().map_err(|e| fail(&e))?;
        return Ok(result);
    }
    // A failed render leaves no file behind that looks finished.
    let partial = PathBuf::from(format!("{path}.partial"));
    let file = File::create(&partial).map_err(|e| fail(&e))?;
    let mut writer = WavWriter::new(BufWriter::new(file), SAMPLE_RATE).map_err(|e| fail(&e))?;
    let result = produce(&mut |samples| writer.write(samples));
    let finished = result.map_err(|e| fail(&e)).and_then(|result| {
        let file = writer.finish_seekable(SAMPLE_RATE).map_err(|e| fail(&e))?;
        file.into_inner().map_err(|e| fail(&e.into_error()))?.sync_all().map_err(|e| fail(&e))?;
        std::fs::rename(&partial, path).map_err(|e| fail(&e))?;
        Ok(result)
    });
    if finished.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    finished
}

/// The patch file's bytes for a device: a `.syx` file is checked as one
/// before its device reads it.
fn patch_bytes(options: &Options) -> Result<Option<Vec<u8>>, Failure> {
    let Some(path) = &options.patch else { return Ok(None) };
    let bytes = read_input(path)?;
    if bytes.first() == Some(&SYSTEM_EXCLUSIVE_START) {
        syx::read(&bytes).map_err(|error| format!("{path}: {error}"))?;
    }
    Ok(Some(bytes))
}

/// The byte a system exclusive message starts with.
const SYSTEM_EXCLUSIVE_START: u8 = 0xF0;

fn report(path: &str, report: &Report) {
    let rate = u64::from(SAMPLE_RATE);
    let seconds = report.samples.checked_div(rate).unwrap_or(0);
    let tenths = report.samples.checked_rem(rate).unwrap_or(0).saturating_mul(TENTHS).checked_div(rate).unwrap_or(0);
    let _ = writeln!(
        io::stderr(),
        "{path}: {seconds}.{tenths} s, {} messages applied, {} passed over, {} patches refused",
        report.applied,
        report.passed_over,
        report.refused
    );
}

/// Tenths in a second, for the report's length.
const TENTHS: u64 = 10;

fn render_command(rest: &[String]) -> Result<(), Failure> {
    let mut options = options(rest)?;
    let entry = device_of(&mut options, "render")?;
    if matches!(entry.device, Device::Effect(_)) {
        return Err(format!("{} is an effect: use `neottx-audio effect {} IN.wav -o OUT.wav`", entry.name, entry.name));
    }
    let settings = devices::resolve(entry.device, &options.settings).map_err(|e| e.to_string())?;
    let patch = patch_bytes(&options)?;
    let tail = options.tail.unwrap_or(DEFAULT_TAIL_SAMPLES);
    let jobs: Vec<(String, String)> = match (&options.inputs[..], &options.output, &options.out_dir) {
        ([], _, _) => return Err("render needs a MIDI file".to_owned()),
        ([input], Some(output), None) => vec![(input.clone(), output.clone())],
        (inputs, None, Some(folder)) => inputs
            .iter()
            .map(|input| {
                let stem = Path::new(input).file_stem().map_or_else(|| "out".into(), |stem| stem.to_string_lossy());
                (input.clone(), Path::new(folder).join(format!("{stem}.wav")).to_string_lossy().into_owned())
            })
            .collect(),
        ([_], None, None) => return Err("render needs -o OUT.wav".to_owned()),
        _ => return Err("several MIDI files need --out-dir FOLDER, not -o".to_owned()),
    };
    for (input, output) in jobs {
        let bytes = read_input(&input)?;
        let song = smf::read(&bytes).map_err(|error| format!("{input}: {error}"))?;
        let choice = Choice {
            patch: patch.as_deref(),
            settings: settings.clone(),
            program: options.program,
            preset: options.preset.clone(),
        };
        let mut ready = devices::prepare(entry.device, &choice).map_err(|e| e.to_string())?;
        let done = write_wav(&output, |write| render::render_midi(&mut ready, &song, tail, write))?;
        report(&output, &done);
    }
    Ok(())
}

fn effect_command(rest: &[String]) -> Result<(), Failure> {
    let mut options = options(rest)?;
    let entry = device_of(&mut options, "effect")?;
    let Device::Effect(kind) = entry.device else {
        return Err(format!(
            "{} is an instrument: use `neottx-audio render {} SONG.mid -o OUT.wav`",
            entry.name, entry.name
        ));
    };
    if options.patch.is_some() || options.program.is_some() || options.preset.is_some() {
        return Err(
            DeviceError::NotDone("an effect has no patch, program or preset: give its settings with --set").to_string()
        );
    }
    // The recording is heard at full level unless input_0 is set.
    let mut named = options.settings.clone();
    if !named.iter().any(|(name, _)| name == SOURCE_LEVEL) {
        named.insert(0, (SOURCE_LEVEL.to_owned(), SOURCE_LEVEL_DEFAULT.to_string()));
    }
    let settings = devices::resolve(entry.device, &named).map_err(|e| e.to_string())?;
    let ([input], Some(output)) = (&options.inputs[..], &options.output) else {
        return Err("effect needs one recording and -o OUT.wav".to_owned());
    };
    let reader: Box<dyn Read> = if input == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(BufReader::new(File::open(input).map_err(|error| format!("{input}: {error}"))?))
    };
    let mut wav = WavReader::new(reader).map_err(|error| format!("{input}: {error}"))?;
    if wav.format().rate != SAMPLE_RATE {
        return Err(format!("{input}: {}", neoteletext_audio_cli::wav::WavError::Rate(wav.format().rate)));
    }
    let tail = options.tail.unwrap_or(DEFAULT_TAIL_SAMPLES);
    let done =
        write_wav(output, |write| render::render_effect(kind, &settings, tail, |block| wav.read_mono(block), write))?;
    report(output, &done);
    Ok(())
}

/// The setting that is the recording's level into the effect.
const SOURCE_LEVEL: &str = "input_0";
/// Its value unless set: full.
const SOURCE_LEVEL_DEFAULT: u8 = 127;

fn patch_command(rest: &[String]) -> Result<(), Failure> {
    let mut options = options(rest)?;
    let entry = device_of(&mut options, "patch")?;
    let settings = devices::resolve(entry.device, &options.settings).map_err(|e| e.to_string())?;
    let Some(output) = &options.output else { return Err("patch needs -o OUT".to_owned()) };
    if let Some(extra) = options.inputs.first() {
        return Err(format!("patch reads its patch with --patch, not {extra}"));
    }
    let patch = patch_bytes(&options)?;
    let choice = Choice { patch: patch.as_deref(), settings, program: None, preset: options.preset.clone() };
    let bytes = devices::patch_file(entry.device, &choice).map_err(|e| e.to_string())?;
    if output == "-" {
        io::stdout().write_all(&bytes).map_err(|error| format!("standard output: {error}"))
    } else {
        std::fs::write(output, &bytes).map_err(|error| format!("{output}: {error}"))
    }
}
