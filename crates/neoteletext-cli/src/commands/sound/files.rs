//! `neottx sound pack`, `stream` and `check` (neoteletext-common's DEC-7649
//! items 1 and 2): the `.ttau` files a JavaScript page loads and streams
//! by name, written with the publishing encoder and checked with the same
//! rules a browser reads them by (`neoteletext_audio::sound_file`).

use super::PackOptions;
use super::run::ogg_refusal;
use crate::commands::{io_failure, sandbox_closed};
use neoteletext_app::bounded_file::read_bounded;
use neoteletext_app::{Failure, exit};
use neoteletext_audio::encode::{Sound, sound_file, stream_file};
use neoteletext_audio::ogg::{read_ogg_opus, read_ogg_opus_stream};
use neoteletext_audio::sound_file::{Found, MAX_SOUND_FILE_BYTES, Refusal, Stream, check_sounds, check_stream};
use neoteletext_audio::{Codec, OPUS_FRAME_SAMPLES, OPUS_RATE};
use std::io::Write as _;
use std::path::Path;

/// The largest file read: an Ogg Opus file, a bank image, a setup or a
/// `.ttau` file. 32 MiB holds a stream of about four and a half hours at
/// 16 kilobits a second, and is far more than a sound file's bound.
const INPUT_MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
/// The store a sound file is checked in: four times a sound file's bound,
/// room for every sound's tables beside its bytes, as a browser's decoder
/// gives one.
const CHECK_ARENA_BYTES: usize = 4 * MAX_SOUND_FILE_BYTES;
/// The handle and generation a packed or streamed sound is written with,
/// counting up from here in a sound file: a browser gives every loaded
/// sound a handle and generation of its own (DEC-7649 item 5), so these
/// only tell a file's sounds apart.
const FIRST_HANDLE: u8 = 1;
/// See [`FIRST_HANDLE`].
const GENERATION: u16 = 1;

/// The families a bank and a local sound may be of: those with banks
/// (MIDI-55, RULE-60), by the names their documents give them, each with
/// the variant of the family a sound of that name plays (MIDI-48, tag 5):
/// synth60 is synth106's second variant, and synth52 and synth51 synth53's.
/// A bank is for its family whatever the variant (MIDI-55: a bank names a
/// family's codec), so a variant's name gives its family's bank. The
/// effects follow, which are local sounds only and name no bank
/// (effects.md section 4, DEC-7769 item 4).
const FAMILIES: [(&str, Codec, Option<u8>); 15] = [
    ("synth7", Codec::synth7, None),
    ("synth106", Codec::synth106, None),
    ("synth60", Codec::synth106, Some(neoteletext_audio::record::VARIANT_synth60)),
    ("synthd", Codec::synthd, None),
    ("synth53", Codec::synth53, None),
    ("synth52", Codec::synth53, Some(neoteletext_audio::record::VARIANT_synth52)),
    ("synth51", Codec::synth53, Some(neoteletext_audio::record::VARIANT_synth51)),
    ("synth8", Codec::synth8, None),
    ("synth80", Codec::synth80, None),
    ("synth303", Codec::synth303, None),
    ("synth808", Codec::synth808, None),
    ("tapeecho", Codec::tapeecho, None),
    ("hallreverb", Codec::hallreverb, None),
    ("bandvocoder", Codec::bandvocoder, None),
    ("graphicequaliser", Codec::graphicequaliser, None),
];

/// `neottx sound pack`.
pub fn sound_pack(options: &PackOptions, output: &Path, no_sandbox: bool) -> Result<(), Failure> {
    if options.opus.is_empty() && options.bank.is_empty() && options.local.is_empty() && options.events.is_empty() {
        return Err((exit::USAGE, "nothing to pack: give at least one --opus, --bank, --local or --events".to_owned()));
    }
    let banks: Vec<(String, Codec, Vec<u8>)> = options
        .bank
        .iter()
        .map(|given| {
            let (label, rest) = labelled(given)?;
            let (family, file) = rest.split_once(',').ok_or_else(|| usage(given, "LABEL=FAMILY,FILE"))?;
            let codec = family_of(family)?.codec;
            if codec.is_effect() {
                return Err(refused(&label, &format!("{family} is an effect, which has no bank")));
            }
            Ok((label, codec, read_bounded(Path::new(file), INPUT_MAX_FILE_BYTES)?))
        })
        .collect::<Result<_, Failure>>()?;
    let locals: Vec<Instrumental> =
        options.local.iter().map(|given| instrumental(given)).collect::<Result<_, Failure>>()?;
    let events: Vec<Instrumental> =
        options.events.iter().map(|given| instrumental(given)).collect::<Result<_, Failure>>()?;
    if let Some(effect) = events.iter().find(|stored| stored.kind.codec.is_effect()) {
        return Err(refused(&effect.label, "an effect is a local sound only, never an event sound"));
    }
    let opus: Vec<(String, String, Vec<u8>)> = options
        .opus
        .iter()
        .map(|given| {
            let (label, file) = labelled(given)?;
            let bytes = read_bounded(Path::new(&file), INPUT_MAX_FILE_BYTES)?;
            Ok((label, file, bytes))
        })
        .collect::<Result<_, Failure>>()?;
    let mut out = std::fs::File::create(output).map_err(|error| io_failure(output, error))?;
    // Every file is open (REQ-SEC-017).
    sandbox_closed(no_sandbox)?;

    let mut sounds: Vec<Sound> = Vec::new();
    let mut handle = FIRST_HANDLE;
    let mut next_handle = || -> Result<u8, Failure> {
        let given = handle;
        handle = handle.checked_add(1).ok_or((exit::USAGE, "more sounds than a file has handles".to_owned()))?;
        Ok(given)
    };
    for (label, family, image) in banks {
        let mut sound = Sound::bank(next_handle()?, GENERATION, family, &image)
            .map_err(|error| refused(&label, &format!("the bank is refused: {error:?}")))?;
        sound.label = Some(label.into_bytes());
        sounds.push(sound);
    }
    for local in locals {
        let mut sound = Sound::local(next_handle()?, GENERATION, local.kind.codec, &local.bytes)
            .map_err(|error| refused(&local.label, &format!("the setup is refused: {error:?}")))?;
        name_banks(&mut sound, &sounds, &local)?;
        sounds.push(sound);
    }
    for stored in events {
        let blocks = super::events::blocks_of(&stored.bytes).map_err(|why| refused(&stored.label, &why))?;
        let mut sound = Sound::events(next_handle()?, GENERATION, stored.kind.codec, &blocks)
            .map_err(|error| refused(&stored.label, &format!("the events are refused: {error:?}")))?;
        name_banks(&mut sound, &sounds, &stored)?;
        sounds.push(sound);
    }
    for (label, file, bytes) in opus {
        let read = read_ogg_opus(&bytes).map_err(|error| (exit::INPUT, format!("{file}: {}", ogg_refusal(error))))?;
        let mut sound = Sound::opus(next_handle()?, GENERATION, read.packet_bytes, &read.packets, read.samples())
            .map_err(|error| refused(&label, &format!("{error:?}")))?;
        sound.label = Some(label.into_bytes());
        sounds.push(sound);
    }
    let file = sound_file(&sounds).map_err(|error| (exit::INPUT, format!("{error:?}")))?;
    // Checked before it is written, as a browser will read it.
    let mut arena = vec![0; CHECK_ARENA_BYTES];
    let mut lines = Vec::new();
    check_sounds(&file, &mut arena, &mut |found| lines.push(found_line(&found)))
        .map_err(|refusal| (exit::INPUT, format!("{}: {}", output.display(), refusal_words(refusal))))?;
    out.write_all(&file).and_then(|()| out.flush()).map_err(|error| io_failure(output, error))?;
    for line in &lines {
        eprintln!("{}: {line}", output.display());
    }
    eprintln!("{}: {} sounds, {} bytes", output.display(), lines.len(), file.len());
    Ok(())
}

/// `neottx sound stream`.
pub fn sound_stream(label: &str, input: &Path, output: &Path, no_sandbox: bool) -> Result<(), Failure> {
    let bytes = read_bounded(input, INPUT_MAX_FILE_BYTES)?;
    let mut out = std::fs::File::create(output).map_err(|error| io_failure(output, error))?;
    // Every file is open (REQ-SEC-017).
    sandbox_closed(no_sandbox)?;
    let read = read_ogg_opus_stream(&bytes)
        .map_err(|error| (exit::INPUT, format!("{}: {}", input.display(), ogg_refusal(error))))?;
    let file = stream_file(FIRST_HANDLE, GENERATION, label.as_bytes(), read.packet_bytes, &read.packets)
        .map_err(|error| refused(label, &format!("{error:?}")))?;
    let stream = check_stream(&file)
        .map_err(|refusal| (exit::INPUT, format!("{}: {}", output.display(), refusal_words(refusal))))?;
    out.write_all(&file).and_then(|()| out.flush()).map_err(|error| io_failure(output, error))?;
    eprintln!("{}: {}, {} bytes", output.display(), stream_line(&stream), file.len());
    Ok(())
}

/// `neottx sound check`: each sound of a sound file, or a stream file's
/// one, on standard output.
pub fn sound_check(path: &Path, no_sandbox: bool) -> Result<(), Failure> {
    let file = read_bounded(path, INPUT_MAX_FILE_BYTES)?;
    sandbox_closed(no_sandbox)?;
    let refused = |refusal| (exit::INPUT, format!("{}: {}", path.display(), refusal_words(refusal)));
    let mut lines = Vec::new();
    // A stream file is known by its first record: a live Opus sound with
    // its length.
    if let Err(Refusal::WrongKind(0)) = Stream::read(&file) {
        let mut arena = vec![0; CHECK_ARENA_BYTES];
        check_sounds(&file, &mut arena, &mut |found| lines.push(found_line(&found))).map_err(refused)?;
        lines.push(format!("a sound file of {} sounds, {} bytes", lines.len(), file.len()));
    } else {
        let stream = check_stream(&file).map_err(refused)?;
        lines.push(format!("a stream file: {}, {} bytes", stream_line(&stream), file.len()));
    }
    let mut out = std::io::stdout().lock();
    for line in &lines {
        writeln!(out, "{line}").map_err(|error| (exit::INPUT, format!("standard output: {error}")))?;
    }
    Ok(())
}

/// A family with banks, or a variant of one, as a sound names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Kind {
    /// The family's codec.
    codec: Codec,
    /// The variant tag 5 names, where the name is a variant's.
    variant: Option<u8>,
}

/// A sound of a family with banks as the command line gives it:
/// `LABEL=FAMILY,BANK[+BANK...],FILE` or `LABEL=EFFECT,FILE`, the file
/// read.
struct Instrumental {
    label: String,
    kind: Kind,
    banks: Vec<String>,
    bytes: Vec<u8>,
}

/// Reads `LABEL=FAMILY,BANK[+BANK...],FILE`, or for an effect, which
/// names no bank, `LABEL=EFFECT,FILE`, and its file.
fn instrumental(given: &str) -> Result<Instrumental, Failure> {
    let (label, rest) = labelled(given)?;
    let form = "LABEL=FAMILY,BANK[+BANK...],FILE or LABEL=EFFECT,FILE";
    let (family, rest) = rest.split_once(',').ok_or_else(|| usage(given, form))?;
    let kind = family_of(family)?;
    let (banks, file) = if kind.codec.is_effect() {
        (Vec::new(), rest)
    } else {
        let (named, file) = rest.split_once(',').ok_or_else(|| usage(given, form))?;
        (named.split('+').map(str::to_owned).collect(), file)
    };
    Ok(Instrumental { label, kind, banks, bytes: read_bounded(Path::new(file), INPUT_MAX_FILE_BYTES)? })
}

/// Gives `sound` the variant, the banks and the label `given` names: each
/// bank one packed before it, of its family (MIDI-57).
fn name_banks(sound: &mut Sound, packed: &[Sound], given: &Instrumental) -> Result<(), Failure> {
    sound.variant = given.kind.variant;
    for bank in &given.banks {
        let held = packed
            .iter()
            .find(|sound| sound.codec == Codec::Bank && sound.label.as_deref() == Some(bank.as_bytes()))
            .ok_or_else(|| refused(&given.label, &format!("no bank is labelled {bank:?}")))?;
        if held.family != Some(given.kind.codec) {
            return Err(refused(&given.label, &format!("the bank {bank:?} is of another family")));
        }
        sound.banks.push(held.handle);
    }
    sound.label = Some(given.label.clone().into_bytes());
    Ok(())
}

/// `LABEL=REST` split, the label checked to be one a sound may carry.
fn labelled(given: &str) -> Result<(String, String), Failure> {
    let (label, rest) = given.split_once('=').ok_or_else(|| usage(given, "LABEL=..."))?;
    if label.is_empty() || label.len() > neoteletext_audio::record::MAX_LABEL {
        return Err((exit::USAGE, format!("{given}: a label is 1 to {} bytes", neoteletext_audio::record::MAX_LABEL)));
    }
    Ok((label.to_owned(), rest.to_owned()))
}

/// The family named `name`, and the variant of it the name plays.
fn family_of(name: &str) -> Result<Kind, Failure> {
    FAMILIES.iter().find(|(known, ..)| *known == name).map(|&(_, codec, variant)| Kind { codec, variant }).ok_or_else(
        || {
            let names: Vec<&str> = FAMILIES.iter().map(|(known, ..)| *known).collect();
            (exit::USAGE, format!("{name}: the family is one of {}", names.join(", ")))
        },
    )
}

/// A value not in the form its option takes.
fn usage(given: &str, form: &str) -> Failure {
    (exit::USAGE, format!("{given}: give it as {form}"))
}

/// The sound labelled `label` refused, and why.
fn refused(label: &str, why: &str) -> Failure {
    (exit::INPUT, format!("{label}: {why}"))
}

/// One line of what a check found of one sound.
fn found_line(found: &Found<'_>) -> String {
    let label = String::from_utf8_lossy(found.label);
    let length = match found.codec {
        Codec::Opus => format!(", {}", seconds(u64::from(found.samples))),
        Codec::Bank => String::new(),
        _ if found.local => ", local".to_owned(),
        _ => format!(", {} blocks", found.blocks),
    };
    format!("{}: {}{length}, {} bytes", label.escape_debug(), sound_name(found.codec, found.variant), found.bytes)
}

/// One line of a stream file's OBJECT.
fn stream_line(stream: &Stream<'_>) -> String {
    // A stream may hold more blocks than a sound (DEC-7652 item 7): in 64
    // bits no count of blocks of 32 bits overflows.
    let samples = u64::from(stream.blocks).saturating_mul(u64::from(OPUS_FRAME_SAMPLES));
    format!(
        "{}: opus stream, {}, {} blocks of {} bytes in {} records of {}",
        String::from_utf8_lossy(stream.label).escape_debug(),
        seconds(samples),
        stream.blocks,
        stream.packet_bytes,
        stream.records(),
        stream.per_record()
    )
}

/// `samples` of Opus at 48 kHz as seconds to the hundredth, worked in 64
/// bits: in 32, a hundred times the samples of a stream longer than
/// 894.78 seconds saturated, and every longer stream was shown as that.
fn seconds(samples: u64) -> String {
    /// Hundredths in a second.
    const HUNDREDTHS: u64 = 100;
    let hundredths = samples.saturating_mul(HUNDREDTHS).checked_div(u64::from(OPUS_RATE)).unwrap_or(0);
    format!("{}.{:02} s", hundredths / HUNDREDTHS, hundredths % HUNDREDTHS)
}

/// A sound's name: its variant's, where its family has more than one and it
/// plays another than the first, else its codec's.
fn sound_name(codec: Codec, variant: u8) -> &'static str {
    FAMILIES
        .iter()
        .find(|&&(_, family, named)| family == codec && named == Some(variant))
        .map_or_else(|| codec_name(codec), |&(name, ..)| name)
}

/// A codec's name.
fn codec_name(codec: Codec) -> &'static str {
    match codec {
        Codec::Pcm16 => "pcm",
        Codec::ImaAdpcm => "ima",
        Codec::Opus => "opus",
        Codec::synth6581 => "synth6581",
        Codec::synth7 => "synth7",
        Codec::synth106 => "synth106",
        Codec::synthd => "synthd",
        Codec::synth53 => "synth53",
        Codec::synth8 => "synth8",
        Codec::synth80 => "synth80",
        Codec::synth303 => "synth303",
        Codec::synth808 => "synth808",
        Codec::Bank => "bank",
        Codec::tapeecho => "tapeecho",
        Codec::hallreverb => "hallreverb",
        Codec::bandvocoder => "bandvocoder",
        Codec::graphicequaliser => "graphicequaliser",
    }
}

/// Why a file was refused, in words.
fn refusal_words(refusal: Refusal) -> String {
    match refusal {
        Refusal::TooLarge => format!("larger than a sound file's {MAX_SOUND_FILE_BYTES} bytes"),
        Refusal::Truncated => "the file ends inside a record".to_owned(),
        Refusal::BadLength => "a record's length breaks the bound".to_owned(),
        Refusal::Empty => "no sound".to_owned(),
        Refusal::Damaged(index) => format!("record {index} is damaged"),
        Refusal::NotSound(index) => format!("record {index} is neither an OBJECT nor a DATA record"),
        Refusal::WrongKind(index) => {
            format!("record {index} announces a live sound in a sound file, or a stored one in a stream file")
        }
        Refusal::NoLabel(index) => format!("record {index} announces a sound without a label"),
        Refusal::LabelTwice(index) => format!("record {index} repeats an earlier sound's label"),
        Refusal::HandleTwice(index) => format!("record {index} repeats an earlier sound's handle"),
        Refusal::TooManySounds => {
            format!("more than {} sounds", neoteletext_audio::sound_file::MAX_SOUNDS_PER_FILE)
        }
        Refusal::BankMissing(index) => format!("record {index} names a bank not earlier in the file"),
        Refusal::OutOfPlace(index) => format!("record {index} is not the next of its sound's records"),
        Refusal::Incomplete(handle) => format!("sound {handle} is not whole"),
        Refusal::Unplayable => "a receiver would not hold the file's sounds".to_owned(),
        Refusal::Short => "the records hold fewer blocks than the stream's length".to_owned(),
        Refusal::Extra(index) => format!("record {index} is past the stream's last block"),
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "a test works out its expected lengths from small figures")]
mod tests {
    use super::seconds;
    use neoteletext_audio::OPUS_RATE;

    // DEC-7652 item 8 (`sound check` lists each sound's length): a stream
    // of half an hour is shown as half an hour, not as the 894.78 seconds
    // a 32-bit product saturated at; and the most samples a stream file
    // can name are shown without overflow.
    #[test]
    fn a_long_streams_length_is_shown_whole() {
        let half_an_hour = u64::from(OPUS_RATE) * 1_800;
        assert_eq!(seconds(half_an_hour), "1800.00 s");
        assert_eq!(seconds(u64::from(OPUS_RATE) * 1_843 + u64::from(OPUS_RATE) / 2), "1843.50 s");
        // 4,294,967,295 blocks of 20 milliseconds.
        let most = u64::from(u32::MAX) * u64::from(neoteletext_audio::OPUS_FRAME_SAMPLES);
        assert_eq!(seconds(most), "85899345.90 s");
    }
}
