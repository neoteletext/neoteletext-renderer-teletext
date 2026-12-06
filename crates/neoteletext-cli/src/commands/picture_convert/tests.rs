#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    reason = "a test reports a failure by panicking, so it unwraps and indexes what it expects to be there, does arithmetic on small values it chose, and rules out calls it does not expect"
)]

use super::{Crop, convert_t42, naplps_outcome, regis_outcome};
use crate::picture::{Fonts, Language, pictures_in_t42};
use neoteletext_core::consts::PACKET_BYTES;
use neoteletext_core::types::{PageAddress, SubCode};
use neoteletext_formats::picture_text::MAX_PICTURE_STREAM_BYTES;
use neoteletext_web::records::regis::{MAX_DATA, RegisRecord, read};
use neoteletext_web::records::{
    RETIRED_TYPE_NAPLPS, RETIRED_TYPE_NAPLPS_OBJECTS, RETIRED_TYPE_REGIS, TYPE_NAPLPS, TYPE_REGIS, write_packets,
};
use std::sync::Arc;

/// A ReGIS picture drawn for the VT340's 800 by 480 screen.
const REGIS_PICTURE: &[u8] = b"S(E)W(I2)P[10,10]F(V[700,10][700,400][10,400])";
/// SO, RECT FILLED from (0, 0) to (1/2, 1/2) of the unit screen: drawn on
/// PP3's view of it.
const NAPLPS_PICTURE: &[u8] = &[0x0E, 0x31, 0x50, 0x40, 0x40];
/// The audio service and first record id the old file's records are on.
const SERVICE: u8 = 3;
const FIRST_RECORD_ID: u8 = 7;

fn page() -> PageAddress {
    PageAddress::from_mpp(0x200).unwrap()
}

/// `stream` as records of the retired type `kind`, from `FIRST_RECORD_ID`,
/// written as the engine wrote them before DEC-7716 and DEC-7792: the
/// REGIS record's body, type 14 or 17.
fn retired_records(kind: u8, stream: &[u8], generation: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let mut offset = 0_u32;
    for (index, data) in (0_u8..).zip(stream.chunks(MAX_DATA)) {
        let record = RegisRecord { page: page(), subcode: SubCode::new(1), generation, offset, data };
        let mut body = Vec::new();
        body.extend_from_slice(&0x200_u16.to_be_bytes());
        body.extend_from_slice(&1_u16.to_be_bytes());
        body.extend_from_slice(&generation.to_be_bytes());
        body.extend_from_slice(&offset.to_be_bytes());
        body.extend_from_slice(data);
        assert_eq!(read(&body).unwrap(), record);
        write_packets(kind, &body, SERVICE, FIRST_RECORD_ID + index, &mut |packet| {
            out.extend_from_slice(&packet.bytes);
        })
        .unwrap();
        offset += u32::try_from(data.len()).unwrap();
    }
    out
}

/// A teletext packet that is not a record: a page header of magazine 2.
fn teletext_packet() -> [u8; PACKET_BYTES] {
    let header = neoteletext_core::packet::encode::header(
        neoteletext_core::types::Magazine::new(2).unwrap(),
        neoteletext_core::types::PageNumber(0),
        SubCode::new(1),
        neoteletext_core::types::ControlBits(0),
        &[0x20; 32],
    )
    .unwrap();
    header.bytes
}

/// The record type byte of each first fragment among `bytes`' packets.
fn record_types(bytes: &[u8]) -> Vec<u8> {
    bytes
        .as_chunks::<PACKET_BYTES>()
        .0
        .iter()
        .filter_map(|packet| neoteletext_audio::idl::fragment(&neoteletext_core::packet::Packet { bytes: *packet }))
        .map(Result::unwrap)
        .filter(|fragment| fragment.first)
        .map(|fragment| fragment.data[1])
        .collect()
}

// DEC-7792 items 5 and 6, TODO-7720 step 7: `regis-convert` gives the
// ReGIS renderer's own conversion, byte for byte, and the report
// `regis-render convert` writes, line for line.
#[test]
fn regis_convert_gives_the_renderers_conversion_and_its_report() {
    let outcome = regis_outcome(REGIS_PICTURE, "p.regis", MAX_PICTURE_STREAM_BYTES);
    let terminal = || {
        let mut terminal = regis::Terminal::new();
        terminal.set_font(regis::Font::parse(regis_fonts::VT340).unwrap());
        terminal
    };
    let renderers = regis::widen::convert(REGIS_PICTURE, MAX_PICTURE_STREAM_BYTES, &terminal).unwrap();
    assert_eq!(outcome.result.as_deref(), Ok(renderers.bytes.as_slice()));
    let lines: Vec<&str> = outcome.report.lines().collect();
    assert_eq!(lines[..2], ["input: p.regis", "result: converted"]);
    assert_eq!(lines[2], format!("bytes: {} to {}", REGIS_PICTURE.len(), renderers.bytes.len()));
    assert!(lines[3..].contains(&"band pixels not the band colour: 0"), "{lines:?}");
    // It draws on the 960 by 540 screen.
    let (raster, findings) = crate::picture::draw(Language::Regis, &renderers.bytes, &Fonts::default()).unwrap();
    assert_eq!((raster.width, raster.height, findings.refused), (960, 540, false));
    // A result over the bound is refused, as the channel's build reads it.
    let refused = regis_outcome(REGIS_PICTURE, "p.regis", 1);
    assert!(refused.report.contains("result: refused: "), "{}", refused.report);
    assert!(refused.result.is_err());
}

// DEC-7716 item 15: `naplps-convert` gives the NAPLPS renderer's
// conversion with the verification figures, and `--crop` crops it.
#[test]
fn naplps_convert_gives_the_renderers_conversion_and_its_figures() {
    let font = Arc::new(naplps::StrokeFont::parse(naplps_fonts::NEOTELETEXT).unwrap());
    let sets: Vec<Arc<naplps::BitmapSet>> = crate::picture::naplps_sets().unwrap().into_iter().map(Arc::new).collect();
    let outcome = naplps_outcome(NAPLPS_PICTURE, "p.nap", &font, &sets, Crop::None);
    let renderers = naplps::widen::widen(NAPLPS_PICTURE, Some(&font)).unwrap();
    assert_eq!(outcome.result.as_deref(), Ok(renderers.stream.as_slice()));
    let lines: Vec<&str> = outcome.report.lines().collect();
    assert_eq!(lines[..2], ["input: p.nap", "result: converted"]);
    // The figures of the comparison, with nothing drawn in the bands by a
    // rectangle within the old screen.
    assert!(lines[6].starts_with("differing: ") && lines[6].ends_with(" %"), "{lines:?}");
    assert!(lines[7].starts_with("mean square error: "), "{lines:?}");
    assert_eq!(lines[8], "band pixels not the background: 0", "{lines:?}");
    let cropped = naplps_outcome(NAPLPS_PICTURE, "p.nap", &font, &sets, Crop::Background);
    assert!(cropped.report.contains("cropped: the side bands painted in the page's background"));
    let expected = naplps::widen::crop_bands(&renderers.stream, Some(&font), None).unwrap();
    assert_eq!(cropped.result.unwrap(), expected);
}

// DEC-7716 item 8, DEC-7792 item 8, TODO-7720's acceptance: a `.t42` file
// carrying a stream in records of a retired type is refused by the
// reader with the message naming the command; the command converts the
// records into the new type, of the same sub-page and generation, in the
// first one's place, every other packet kept, and the result reads.
#[test]
fn a_t42_files_retired_records_convert_into_the_new_type() {
    // A stream of two records, so the ids and offsets carry on.
    let long: Vec<u8> = REGIS_PICTURE.iter().copied().chain(b";".repeat(MAX_DATA)).collect();
    for (language, old, new, stream) in [
        (Language::Regis, RETIRED_TYPE_REGIS, TYPE_REGIS, long.as_slice()),
        (Language::Naplps, RETIRED_TYPE_NAPLPS, TYPE_NAPLPS, NAPLPS_PICTURE),
    ] {
        let teletext = teletext_packet();
        let mut file = teletext.to_vec();
        file.extend(retired_records(old, stream, 4));
        file.extend_from_slice(&teletext);
        let refused = pictures_in_t42(&file).unwrap_err();
        let command = match language {
            Language::Regis => "neottx regis-convert",
            Language::Naplps => "neottx naplps-convert",
        };
        assert!(refused.contains(command), "{refused}");
        let convert = |bytes: &[u8], name: &str| match language {
            Language::Regis => regis_outcome(bytes, name, MAX_PICTURE_STREAM_BYTES),
            Language::Naplps => {
                let font = Arc::new(naplps::StrokeFont::parse(naplps_fonts::NEOTELETEXT).unwrap());
                naplps_outcome(bytes, name, &font, &[], Crop::None)
            }
        };
        let (report, result) = convert_t42(language, &file, "p.t42", &convert);
        let converted = result.unwrap();
        assert!(report.contains("p.t42 200/0001 generation 4"), "{report}");
        // The teletext packets are kept, first and last.
        assert_eq!(converted[..PACKET_BYTES], teletext);
        assert_eq!(converted[converted.len() - PACKET_BYTES..], teletext);
        let types = record_types(&converted);
        assert!(!types.is_empty() && types.iter().all(|&kind| kind == new), "{types:?}");
        let pictures = pictures_in_t42(&converted).unwrap();
        let picture = &pictures[&(page(), 1)];
        assert_eq!(picture.language, Some(language));
        assert_eq!(picture.stream, convert(stream, "").result.unwrap());
    }
}

// DEC-7716 item 8: objects placed on the old raster (type 25) have no exact
// place on the new one, and a file carrying them is refused with the
// message saying to give them again.
#[test]
fn a_t42_file_with_retired_objects_is_refused() {
    let mut file = retired_records(RETIRED_TYPE_NAPLPS, NAPLPS_PICTURE, 1);
    write_packets(RETIRED_TYPE_NAPLPS_OBJECTS, &[0x02, 0x00, 0x00, 0x01, 0x00, 0x01], SERVICE, 0, &mut |packet| {
        file.extend_from_slice(&packet.bytes);
    })
    .unwrap();
    let convert = |_: &[u8], _: &str| unreachable!("nothing converted");
    let (report, result) = convert_t42(Language::Naplps, &file, "p.t42", &convert);
    let why = result.unwrap_err();
    assert!(why.contains("type 25") && why.contains("960 by 540"), "{why}");
    assert!(report.contains("result: refused: "), "{report}");
}

// A file that is not whole packets is refused, not read short.
#[test]
fn a_t42_file_of_part_packets_is_refused() {
    let convert = |_: &[u8], _: &str| unreachable!("nothing converted");
    let (_, result) = convert_t42(Language::Regis, &[0; PACKET_BYTES + 1], "p.t42", &convert);
    assert!(result.unwrap_err().contains("not whole packets"));
}
