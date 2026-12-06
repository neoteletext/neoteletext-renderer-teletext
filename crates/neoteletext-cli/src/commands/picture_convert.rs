//! `neottx regis-convert` and `neottx naplps-convert` (TODO-7720 step 7):
//! a picture drawn for the old screens converted to the 960 by 540 picture
//! by the renderers' own conversions, the ReGIS renderer's `regis::widen`
//! (DEC-7792 items 1 to 6) and the NAPLPS renderer's `naplps::widen`
//! (DEC-7716 item 15).
//!
//! Each reads a bare stream, or a `.t42` file whose records of the retired
//! type (14 for ReGIS, 17 for NAPLPS) it converts into records of the new
//! type (40, 38) of the same sub-page, generation, audio service and record
//! ids, in the place of the first, every other packet copied unchanged.
//! The report, one `name: value` line each, says what was converted or
//! refused and gives the verification figures. A refused picture writes no
//! output, and the command fails with the reason.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;

use super::picture::{MAX_PICTURED_PAGE_FILE, output_folder, read_bounded};
use super::{io_failure, sandbox_writable};
use crate::picture::{Fonts, Language};
use neoteletext_app::{Failure, exit};
use neoteletext_core::consts::PACKET_BYTES;
use neoteletext_core::packet::Packet;
use neoteletext_core::types::{PageAddress, SubCode};
use neoteletext_formats::picture_text::MAX_PICTURE_STREAM_BYTES;
use neoteletext_web::records::{Read, RecordReader, RetiredPicture, regis as stream_record};

/// The largest ReGIS source read, and the largest result, as
/// `regis-render convert` bounds them (REQ-7743 item 2: sixteen megabytes,
/// a hundred times the largest ReGIS picture of the renderer's own test
/// data). A bare result is not held to the picture stream bound unless
/// `--max-bytes` says so: a channel's build converts a picture too large
/// for that bound without it, and draws the result into a raster that fits
/// (DEC-7792 item 7, DEC-7895). A `.t42` file's records are always held to
/// the stream bound, past which every reader refuses them.
pub(crate) const MAX_REGIS_SOURCE_BYTES: usize = 16 * 1024 * 1024;

/// The largest NAPLPS source read, as `naplps-render` reads a page file
/// (REQ-7743 item 2: a megabyte, far beyond the largest page known, 40,876
/// bytes).
const MAX_NAPLPS_SOURCE_BYTES: usize = 1024 * 1024;

/// What converting one stream gave: its report's lines, and the converted
/// bytes or the reason it was refused.
struct Outcome {
    report: String,
    result: Result<Vec<u8>, String>,
}

/// Where `naplps-convert --crop` paints the side bands (DEC-7716 item 15):
/// nowhere, in the page's background, or in a colour-map entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crop {
    /// The bands are left as the converted picture draws them.
    None,
    /// Painted in the page's background after everything the picture draws.
    Background,
    /// Painted in this colour-map entry.
    Entry(u8),
}

/// `neottx regis-convert`: `input`, a ReGIS picture or a `.t42` file,
/// converted to the 960 by 540 screen into `output`, the result at most
/// `max_bytes` (at most, and by default, [`MAX_REGIS_SOURCE_BYTES`]), and
/// a `.t42` file's at most [`MAX_PICTURE_STREAM_BYTES`] as well.
///
/// # Errors
///
/// A file that cannot be read or written, a bound out of range, and a
/// refused picture.
pub fn regis_convert(
    input: &Path,
    output: &Path,
    max_bytes: Option<usize>,
    report: Option<&Path>,
    no_sandbox: bool,
) -> Result<(), Failure> {
    let bound = match max_bytes {
        None => MAX_REGIS_SOURCE_BYTES,
        Some(bytes) if (1..=MAX_REGIS_SOURCE_BYTES).contains(&bytes) => bytes,
        Some(bytes) => {
            return Err((exit::USAGE, format!("--max-bytes {bytes}: 1 to {MAX_REGIS_SOURCE_BYTES}")));
        }
    };
    let bound = if is_t42(input) { bound.min(MAX_PICTURE_STREAM_BYTES) } else { bound };
    let convert = |stream: &[u8], name: &str| regis_outcome(stream, name, bound);
    run(Language::Regis, MAX_REGIS_SOURCE_BYTES, input, output, report, no_sandbox, &convert)
}

/// `neottx naplps-convert`: `input`, a NAPLPS picture or a `.t42` file,
/// converted to the 960 by 540 raster into `output`, its bands cropped as
/// `crop` says.
///
/// # Errors
///
/// A file that cannot be read or written, and a refused picture.
pub fn naplps_convert(
    input: &Path,
    output: &Path,
    crop: Crop,
    report: Option<&Path>,
    no_sandbox: bool,
) -> Result<(), Failure> {
    let font = naplps::StrokeFont::parse(naplps_fonts::NEOTELETEXT)
        .map(Arc::new)
        .map_err(|error| (exit::INPUT, format!("the NAPLPS font: {error:?}")))?;
    let sets: Vec<Arc<naplps::BitmapSet>> =
        crate::picture::naplps_sets().map_err(|why| (exit::INPUT, why))?.into_iter().map(Arc::new).collect();
    let convert = |stream: &[u8], name: &str| naplps_outcome(stream, name, &font, &sets, crop);
    run(Language::Naplps, MAX_NAPLPS_SOURCE_BYTES, input, output, report, no_sandbox, &convert)
}

/// Whether `input` is read as a `.t42` file of packets, by its extension.
fn is_t42(input: &Path) -> bool {
    input.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("t42"))
}

/// Reads `input`, a source of at most `max_source` bytes or a `.t42`
/// file, converts it with `convert`, and writes `output` and the report.
fn run(
    language: Language,
    max_source: usize,
    input: &Path,
    output: &Path,
    report_path: Option<&Path>,
    no_sandbox: bool,
    convert: &dyn Fn(&[u8], &str) -> Outcome,
) -> Result<(), Failure> {
    let is_t42 = is_t42(input);
    let bytes = read_bounded(input, if is_t42 { MAX_PICTURED_PAGE_FILE } else { max_source })?;
    // The report is opened before the sandbox closes, as it may lie outside
    // the output's folder; the output is written only when converted.
    let mut report_file =
        report_path.map(|path| std::fs::File::create(path).map_err(|error| io_failure(path, error))).transpose()?;
    sandbox_writable(Some(&output_folder(output)), no_sandbox)?;
    let name = input.display().to_string();
    let (report, result) = if is_t42 {
        convert_t42(language, &bytes, &name, convert)
    } else {
        let outcome = convert(&bytes, &name);
        (outcome.report, outcome.result)
    };
    if let (Some(file), Some(path)) = (report_file.as_mut(), report_path) {
        file.write_all(report.as_bytes()).and_then(|()| file.flush()).map_err(|error| io_failure(path, error))?;
    } else {
        print!("{report}");
    }
    let converted = result.map_err(|why| (exit::INPUT, format!("{name}: not converted: {why}")))?;
    std::fs::write(output, converted).map_err(|error| io_failure(output, error))
}

/// One ReGIS stream converted, with the report `regis-render convert`
/// writes, line for line, so that a channel's build reads either (DEC-7795).
fn regis_outcome(stream: &[u8], name: &str, max_bytes: usize) -> Outcome {
    let fonts = Fonts::default();
    let terminal = || crate::picture::regis_terminal(&fonts).unwrap_or_else(|_| regis::Terminal::new());
    // The provided sets are the engine's own, which the renderer accepts:
    // checked once here, so the closure above never falls back.
    if let Err(why) = crate::picture::regis_terminal(&fonts) {
        return Outcome { report: format!("input: {name}\nresult: refused: {why}\n"), result: Err(why) };
    }
    let converted = regis::widen::convert(stream, max_bytes, &terminal);
    let mut report = String::new();
    let _ = writeln!(report, "input: {name}");
    match converted {
        Ok(widened) => {
            let erase =
                if widened.erased { "the last erase's background" } else { "colour 0, the picture never erases" };
            let _ = writeln!(report, "result: converted");
            let _ = writeln!(report, "bytes: {} to {}", stream.len(), widened.bytes.len());
            let _ = writeln!(report, "addressing commands composed: {}", widened.addressing_rewritten);
            let _ = writeln!(report, "band colour: {} ({erase})", widened.band_colour);
            // `regis::widen::convert` draws the result and refuses it unless
            // every band pixel is the band colour (DEC-7792 item 6).
            let _ = writeln!(report, "band pixels not the band colour: 0");
            let _ = writeln!(report, "work units: {}", widened.work);
            Outcome { report, result: Ok(widened.bytes) }
        }
        Err(refusal) => {
            let _ = writeln!(report, "result: refused: {refusal}");
            let _ = writeln!(report, "bytes: {}", stream.len());
            Outcome { report, result: Err(refusal.to_string()) }
        }
    }
}

/// One NAPLPS stream converted and verified by drawing (DEC-7716 item 15).
fn naplps_outcome(
    stream: &[u8],
    name: &str,
    font: &Arc<naplps::StrokeFont>,
    sets: &[Arc<naplps::BitmapSet>],
    crop: Crop,
) -> Outcome {
    let mut report = String::new();
    let _ = writeln!(report, "input: {name}");
    let widened =
        naplps::widen::widen(stream, Some(font)).map_err(|refused| refused.to_string()).and_then(|mut widened| {
            let entry = match crop {
                Crop::None => return Ok(widened),
                Crop::Background => None,
                Crop::Entry(entry) => Some(entry),
            };
            widened.stream = naplps::widen::crop_bands(&widened.stream, Some(font), entry)
                .ok_or("the side bands cannot be cropped where the stream ends, or in that entry")?;
            Ok(widened)
        });
    match widened {
        Ok(widened) => {
            let _ = writeln!(report, "result: converted");
            let _ = writeln!(report, "bytes: {} to {}", stream.len(), widened.stream.len());
            let done = &widened.report;
            let _ = writeln!(report, "operands mapped: {}; colours written again: {}", done.operands, done.colours);
            let _ = writeln!(
                report,
                "made explicit: {} positions, {} text fields, {} domains, {} textures, {} fields; inexact: {}",
                done.positions, done.text_fields, done.domains, done.textures, done.fields, done.inexact
            );
            let _ = writeln!(
                report,
                "macros: {} in place, {} expanded at {} calls, {} DEFP unwrapped",
                done.macros_in_place, done.macros_expanded, done.calls_expanded, done.defp_unwrapped
            );
            match crop {
                Crop::None => {}
                Crop::Background => {
                    let _ = writeln!(report, "cropped: the side bands painted in the page's background at the end");
                }
                Crop::Entry(entry) => {
                    let _ = writeln!(report, "cropped: the side bands painted in colour-map entry {entry} at the end");
                }
            }
            let band_entry = match crop {
                Crop::Entry(entry) => Some(entry),
                Crop::None | Crop::Background => None,
            };
            match verification::verify(stream, &widened.stream, font, sets, band_entry) {
                Ok(lines) => report.push_str(&lines),
                Err(why) => {
                    let _ = writeln!(report, "verification: not drawn: {why}");
                    return Outcome { report, result: Err(why) };
                }
            }
            Outcome { report, result: Ok(widened.stream) }
        }
        Err(why) => {
            let _ = writeln!(report, "result: refused: {why}");
            let _ = writeln!(report, "bytes: {}", stream.len());
            Outcome { report, result: Err(why) }
        }
    }
}

mod verification;

/// One retired stream of a `.t42` file: where its first packet was, its
/// audio service and record ids, and its bytes by offset.
struct Stream {
    first_packet: usize,
    service: u8,
    record_ids: Vec<u8>,
    chunks: BTreeMap<u32, Vec<u8>>,
}

/// A stream's place: page, sub-code and generation.
type Place = (PageAddress, u16, u16);

/// The retired records of `language` in the T42 packets `bytes`, converted
/// by `convert`, the other packets kept. Gives the report and the file.
fn convert_t42(
    language: Language,
    bytes: &[u8],
    name: &str,
    convert: &dyn Fn(&[u8], &str) -> Outcome,
) -> (String, Result<Vec<u8>, String>) {
    let (packets, rest) = bytes.as_chunks::<PACKET_BYTES>();
    if !rest.is_empty() {
        let why = format!("{} bytes, not whole packets of {PACKET_BYTES}", bytes.len());
        return (format!("input: {name}\nresult: refused: {why}\n"), Err(why));
    }
    let found = match retired_streams(language, packets) {
        Ok(found) => found,
        Err(why) => return (format!("input: {name}\nresult: refused: {why}\n"), Err(why)),
    };
    let mut report = String::new();
    let mut converted: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    let mut refusals = Vec::new();
    for (&(page, subcode, generation), stream) in &found.streams {
        let label = format!("{name} {:03X}/{subcode:04X} generation {generation}", page.mpp());
        let bytes = match joined(&stream.chunks) {
            Ok(bytes) => bytes,
            Err(why) => {
                let _ = writeln!(report, "input: {label}\nresult: refused: {why}");
                refusals.push(why);
                continue;
            }
        };
        let outcome = convert(&bytes, &label);
        report.push_str(&outcome.report);
        match outcome.result.and_then(|bytes| records(language, (page, subcode, generation), stream, &bytes)) {
            Ok(packets) => {
                converted.insert(stream.first_packet, packets);
            }
            Err(why) => refusals.push(why),
        }
    }
    let (old, new) = match language {
        Language::Regis => (neoteletext_web::records::RETIRED_TYPE_REGIS, neoteletext_web::records::TYPE_REGIS),
        Language::Naplps => (neoteletext_web::records::RETIRED_TYPE_NAPLPS, neoteletext_web::records::TYPE_NAPLPS),
    };
    let _ = writeln!(
        report,
        "records: {} of type {old} in {} streams converted to type {new}",
        found.streams.values().map(|stream| stream.record_ids.len()).sum::<usize>(),
        found.streams.len()
    );
    if let Some(first) = refusals.first() {
        let others = refusals.len().saturating_sub(1);
        let why = if others == 0 { first.clone() } else { format!("{first}, and {others} more") };
        return (report, Err(why));
    }
    let mut out = Vec::with_capacity(bytes.len());
    for (index, packet) in packets.iter().enumerate() {
        if let Some(records) = converted.get(&index) {
            out.extend_from_slice(records);
        }
        if !found.dropped.contains(&index) {
            out.extend_from_slice(packet);
        }
    }
    (report, Ok(out))
}

/// The retired streams of one language found in a file, and the packets
/// their records took.
struct Found {
    streams: BTreeMap<Place, Stream>,
    dropped: std::collections::BTreeSet<usize>,
}

/// The records of `language`'s retired type among `packets`, read by the
/// engine's own record reader, by place.
fn retired_streams(language: Language, packets: &[[u8; PACKET_BYTES]]) -> Result<Found, String> {
    let wanted = match language {
        Language::Regis => RetiredPicture::Regis,
        Language::Naplps => RetiredPicture::Naplps,
    };
    let mut reader = RecordReader::new();
    // Each record's packets so far, by audio service and record id: the
    // reader follows a record by the two (DOC-1951).
    let mut taken: BTreeMap<(u8, u8), Vec<usize>> = BTreeMap::new();
    let mut found = Found { streams: BTreeMap::new(), dropped: std::collections::BTreeSet::new() };
    for (index, bytes) in packets.iter().enumerate() {
        let packet = Packet { bytes: *bytes };
        let key = match neoteletext_audio::idl::fragment(&packet) {
            Some(Ok(fragment)) => {
                let key = (fragment.service, fragment.record);
                if fragment.index == 0 {
                    taken.insert(key, Vec::new());
                }
                taken.entry(key).or_default().push(index);
                Some(key)
            }
            _ => None,
        };
        let Read::Retired { picture, body, .. } = reader.push(&packet) else { continue };
        if picture == RetiredPicture::NaplpsObjects {
            // Objects placed on the old raster have no exact place on the new
            // one: they are given again on 960 by 540 (DEC-7716 item 8).
            return Err(picture.message().to_owned());
        }
        if picture != wanted {
            continue;
        }
        let record = stream_record::read(body).map_err(|fault| format!("a record of type 14 or 17: {fault:?}"))?;
        let (Some(key), Some(record_packets)) = (key, key.and_then(|key| taken.remove(&key))) else { continue };
        let place = (record.page, record.subcode.value(), record.generation);
        let stream = found.streams.entry(place).or_insert_with(|| Stream {
            first_packet: record_packets.first().copied().unwrap_or(index),
            service: key.0,
            record_ids: Vec::new(),
            chunks: BTreeMap::new(),
        });
        // A carousel sends a stream again: the same bytes at the same offset.
        match stream.chunks.get(&record.offset) {
            Some(sent) if sent.as_slice() != record.data => {
                return Err(format!(
                    "{:03X}/{:04X}: two records at offset {} differ",
                    place.0.mpp(),
                    place.1,
                    record.offset
                ));
            }
            Some(_) => {}
            None => {
                stream.chunks.insert(record.offset, record.data.to_vec());
                stream.record_ids.push(key.1);
            }
        }
        found.dropped.extend(record_packets);
    }
    Ok(found)
}

/// A stream's chunks joined from offset 0, each beginning where the last
/// ended (the REGIS record's rule, DEC-6335).
fn joined(chunks: &BTreeMap<u32, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut stream = Vec::new();
    for (&offset, data) in chunks {
        if usize::try_from(offset).ok() != Some(stream.len()) {
            return Err(format!("the stream has no bytes from {} to {offset}", stream.len()));
        }
        if stream.len().saturating_add(data.len()) > MAX_PICTURE_STREAM_BYTES {
            return Err(format!("the stream is over {MAX_PICTURE_STREAM_BYTES} bytes"));
        }
        stream.extend_from_slice(data);
    }
    Ok(stream)
}

/// `bytes` as records of `language`'s new type at `place`, on the old
/// stream's audio service and record ids, then the ids after the last.
fn records(language: Language, place: Place, stream: &Stream, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let (page, subcode, generation) = place;
    let mut out = Vec::new();
    let mut offset = 0_u32;
    let mut next_id = stream.record_ids.last().map_or(0, |last| last.wrapping_add(1));
    for (index, data) in bytes.chunks(stream_record::MAX_DATA).enumerate() {
        let record_id = stream.record_ids.get(index).copied().unwrap_or_else(|| {
            let id = next_id;
            next_id = next_id.wrapping_add(1);
            id
        });
        let record = stream_record::RegisRecord { page, subcode: SubCode::new(subcode), generation, offset, data };
        let mut write = |packet: Packet| out.extend_from_slice(&packet.bytes);
        match language {
            Language::Regis => stream_record::encode(record, stream.service, record_id, &mut write),
            Language::Naplps => stream_record::encode_naplps(record, stream.service, record_id, &mut write),
        }
        .map_err(|fault| format!("{fault:?}"))?;
        offset = offset.saturating_add(u32::try_from(data.len()).map_err(|_| "a record passes 32 bits".to_owned())?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
