//! `neottx render`, `check` and `write-text --picture` of ReGIS and NAPLPS
//! pictures (renderer parity PAR-7, PAR-10, REQ-6763), run as a user runs
//! them. The tests that carry a picture in a channel's folder need the
//! `live` feature, without which the program reads no channel, and are
//! compiled only with it.

mod common;

use common::neottx;
use neoteletext_app::exit::CHECK_ERRORS;
use neoteletext_formats::picture_text::MAX_PICTURE_STREAM_BYTES;
use std::fs;

/// The PNG signature and the width and height of its IHDR chunk.
fn png_size(bytes: &[u8]) -> (u32, u32) {
    assert_eq!(bytes.get(..8), Some(&b"\x89PNG\r\n\x1a\n"[..]));
    let field = |at: usize| u32::from_be_bytes(bytes.get(at..at + 4).unwrap().try_into().unwrap());
    (field(16), field(20))
}

/// The width, height and RGB bytes of a binary PPM (`P6`, maxval 255).
#[cfg(feature = "live")]
fn ppm_pixels(bytes: &[u8]) -> (usize, usize, &[u8]) {
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        let start = at;
        while !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        fields.push(std::str::from_utf8(&bytes[start..at]).unwrap().to_owned());
        at += 1;
    }
    assert_eq!((fields[0].as_str(), fields[3].as_str()), ("P6", "255"));
    (fields[1].parse().unwrap(), fields[2].parse().unwrap(), &bytes[at..])
}

// PAR-7: one file of each language renders, at its own size.
#[test]
fn a_picture_file_of_each_language_renders_at_its_size() {
    let folder = common::folder("pictures-render");
    for (name, bytes, size) in [
        ("p.regis", &b"S(E)W(I2)P[10,10]F(V[100,10][100,100][10,100])"[..], (960, 540)),
        ("p.naplps", &[0x0E, 0x31, 0x50, 0x40, 0x40][..], (960, 540)),
    ] {
        let (input, output) = (folder.join(name), folder.join(format!("{name}.png")));
        fs::write(&input, bytes).unwrap();
        let ran = neottx(&["render", input.to_str().unwrap(), "100", "-o", output.to_str().unwrap()]);
        assert!(ran.status.success(), "{name}: {}", String::from_utf8_lossy(&ran.stderr));
        assert_eq!(png_size(&fs::read(&output).unwrap()), size, "{name}");
    }
}

// PAR-7: `check` exits non-zero on a NAPLPS stream past
// MAX_PICTURE_STREAM_BYTES, refused as it is read, and zero on a clean
// one; the renderer's own refusal of a stream past its work allowance is
// the picture module's unit test.
#[test]
fn check_refuses_a_naplps_stream_past_the_stream_bound() {
    let folder = common::folder("pictures-check");
    let (clean, long) = (folder.join("clean.nap"), folder.join("long.nap"));
    fs::write(&clean, [0x0E, 0x31, 0x50, 0x40, 0x40]).unwrap();
    fs::write(&long, vec![0_u8; MAX_PICTURE_STREAM_BYTES + 1]).unwrap();
    assert!(neottx(&["check", clean.to_str().unwrap()]).status.success());
    let refused = neottx(&["check", long.to_str().unwrap()]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("larger than"));
    // A stream the renderer refuses within the file bound: a PDI longer
    // than the renderer holds (MAX_PDI_BYTES), an operand byte after
    // operand byte.
    let pdi = folder.join("pdi.nap");
    let mut bytes = vec![0x0E, 0x34];
    bytes.extend(std::iter::repeat_n(0x40_u8, naplps::limits::MAX_PDI_BYTES + 1));
    fs::write(&pdi, bytes).unwrap();
    let refused = neottx(&["check", pdi.to_str().unwrap()]);
    let printed = String::from_utf8_lossy(&refused.stdout);
    assert_eq!(refused.status.code(), Some(i32::from(CHECK_ERRORS)), "{printed}");
    assert!(printed.contains("refused"), "{printed}");
}

// DEC-7895: `regis-convert` reads and bounds a source as `regis-render
// convert` does, past the stream bound. A picture too large for the bound
// `--max-bytes` names is refused with the report's "N bytes, over the
// bound" and no output; without `--max-bytes` it converts, as the ReGIS
// demonstration channel's build converts it before drawing it as a raster.
#[test]
fn regis_convert_reads_a_source_past_the_stream_bound_and_refuses_the_result_over_it() {
    let folder = common::folder("pictures-regis-source");
    let (source, converted, report) =
        (folder.join("long.regis"), folder.join("converted.regis"), folder.join("report.txt"));
    let position = b"P[10,10]";
    let mut picture = b"S(E)".to_vec();
    picture.extend(position.repeat(MAX_PICTURE_STREAM_BYTES / position.len() + 1));
    assert!(picture.len() > MAX_PICTURE_STREAM_BYTES);
    fs::write(&source, &picture).unwrap();
    let bound = MAX_PICTURE_STREAM_BYTES.to_string();
    let ran = neottx(&[
        "regis-convert",
        "--max-bytes",
        &bound,
        "--report",
        report.to_str().unwrap(),
        source.to_str().unwrap(),
        converted.to_str().unwrap(),
    ]);
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(!ran.status.success(), "{said}");
    assert!(said.contains("not converted"), "{said}");
    let report = fs::read_to_string(&report).unwrap();
    let result = report.lines().find_map(|line| line.strip_prefix("result: refused: ")).unwrap_or_default();
    let bytes = result.strip_suffix(" bytes, over the bound").unwrap_or_default();
    assert!(bytes.parse::<usize>().is_ok_and(|bytes| bytes > MAX_PICTURE_STREAM_BYTES), "{report}");
    assert!(!converted.exists());
    let ran = neottx(&["regis-convert", source.to_str().unwrap(), converted.to_str().unwrap()]);
    let printed = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success(), "{printed}{}", String::from_utf8_lossy(&ran.stderr));
    assert!(printed.lines().any(|line| line == "result: converted"), "{printed}");
    assert!(fs::metadata(&converted).unwrap().len() > u64::try_from(MAX_PICTURE_STREAM_BYTES).unwrap());
}

/// A sub-page's picture as read back: its stream, its links and its cursor.
#[cfg(feature = "live")]
type ReadBack = (Vec<u8>, Vec<(u16, Vec<u8>)>, Option<u16>);

/// Every REGIS or NAPLPS record's bytes in a file of packets, joined, and
/// the links and cursor records, read by the engine's record reader.
#[cfg(feature = "live")]
fn records_of(file: &[u8]) -> ReadBack {
    use neoteletext_web::records::{ChannelRecord, Read, RecordReader};
    let mut reader = RecordReader::new();
    let (mut stream, mut links, mut cursor) = (Vec::new(), Vec::new(), None);
    for bytes in file.as_chunks::<{ neoteletext_core::consts::PACKET_BYTES }>().0 {
        match reader.push(&neoteletext_core::packet::Packet { bytes: *bytes }) {
            Read::Record(ChannelRecord::Regis(record) | ChannelRecord::Naplps(record)) => {
                assert_eq!(usize::try_from(record.offset).unwrap(), stream.len());
                stream.extend_from_slice(record.data);
            }
            Read::Record(ChannelRecord::DrawingLinks(record)) => {
                links.extend(record.links().map(|link| (link.drawing, link.target.to_vec())));
            }
            Read::Record(ChannelRecord::RegisCursor(record)) => cursor = Some(record.drawing),
            _ => {}
        }
    }
    (stream, links, cursor)
}

// PAR-8: a ReGIS and a NAPLPS picture converted into a channel's sub-page
// read back as the same bytes, links and cursor, and the sub-page renders
// as the picture file does (PAR-7).
#[cfg(feature = "live")]
#[test]
fn a_picture_carried_in_a_channel_reads_back_and_renders_as_its_file() {
    let folder = common::folder("pictures-channel");
    let page = folder.join("page.tti");
    fs::write(&page, "PN,20000\nSC,0001\nOL,1,Hello\n").unwrap();
    let links = folder.join("links.json");
    fs::write(&links, r#"[{"drawing": 3, "target": "300"}]"#).unwrap();
    let pictures: [(&str, &str, Vec<u8>); 2] = [
        ("regis", "p.regis", b"S(E)W(I2)P[10,10]F(V[300,10][300,200][10,200])".to_vec()),
        ("naplps", "p.nap", vec![0x0E, 0x31, 0x50, 0x40, 0x40]),
    ];
    for (flag, name, bytes) in pictures {
        let picture = folder.join(name);
        fs::write(&picture, &bytes).unwrap();
        let channel = folder.join(format!("channel-{flag}"));
        let ran = neottx(&[
            "convert",
            page.to_str().unwrap(),
            "--to",
            "channel",
            "-o",
            channel.to_str().unwrap(),
            "--page",
            "200/0001",
            &format!("--{flag}"),
            picture.to_str().unwrap(),
            "--links",
            links.to_str().unwrap(),
            "--cursor",
            "3",
        ]);
        assert!(ran.status.success(), "{flag}: {}", String::from_utf8_lossy(&ran.stderr));
        let file = channel.join("200.t42");
        let (stream, read_links, cursor) = records_of(&fs::read(&file).unwrap());
        assert_eq!(stream, bytes, "{flag}");
        assert_eq!(read_links, [(3, b"300".to_vec())]);
        assert_eq!(cursor, Some(3));
        let (from_channel, from_file) =
            (folder.join(format!("{flag}-channel.ppm")), folder.join(format!("{flag}-file.ppm")));
        let rendered = neottx(&[
            "render",
            file.to_str().unwrap(),
            "200/0001",
            "--image",
            "ppm",
            "-o",
            from_channel.to_str().unwrap(),
        ]);
        assert!(rendered.status.success(), "{flag}: {}", String::from_utf8_lossy(&rendered.stderr));
        let arguments =
            ["render", picture.to_str().unwrap(), "100", "--image", "ppm", "-o", from_file.to_str().unwrap()];
        assert!(neottx(&arguments).status.success());
        let (channel_image, file_image) = (fs::read(&from_channel).unwrap(), fs::read(&from_file).unwrap());
        assert_eq!(ppm_pixels(&channel_image).0, ppm_pixels(&file_image).0, "{flag}");
        assert_eq!(ppm_pixels(&channel_image).2, ppm_pixels(&file_image).2, "{flag}");
    }
    // A picture larger than MAX_PICTURE_STREAM_BYTES is refused.
    let large = folder.join("large.regis");
    fs::write(&large, vec![b' '; MAX_PICTURE_STREAM_BYTES + 1]).unwrap();
    let out = folder.join("channel-large");
    let refused = neottx(&[
        "convert",
        page.to_str().unwrap(),
        "--to",
        "channel",
        "-o",
        out.to_str().unwrap(),
        "--page",
        "200/0001",
        "--regis",
        large.to_str().unwrap(),
    ]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("MAX_PICTURE_STREAM_BYTES"));
}

// PAR-10: write-text --picture writes a picture that draws.
#[test]
fn write_text_writes_a_picture_in_each_language() {
    let folder = common::folder("pictures-write-text");
    let text = folder.join("text.txt");
    fs::write(&text, "Καλημέρα κόσμε\nδεύτερη γραμμή\n").unwrap();
    for language in ["regis", "naplps"] {
        let out = folder.join(format!("text.{language}"));
        let ran = neottx(&[
            "write-text",
            "--language",
            "el",
            "--page",
            "100",
            "--picture",
            language,
            text.to_str().unwrap(),
            out.to_str().unwrap(),
        ]);
        assert!(ran.status.success(), "{language}: {}", String::from_utf8_lossy(&ran.stderr));
        let checked = neottx(&["check", out.to_str().unwrap()]);
        assert!(checked.status.success(), "{language}: {}", String::from_utf8_lossy(&checked.stdout));
    }
}

/// Writes a channel's entry file into `folder`, so that `neottx html` and
/// the readers take it as a static channel.
#[cfg(feature = "live")]
fn entry_file(folder: &std::path::Path) {
    fs::write(folder.join("channel.ttx"), r#"{"name":"Pictures","initial_page":"200"}"#).unwrap();
}

/// Converts `page` with a picture into a channel folder `channel`, with the
/// extra arguments given, and gives the sub-page's file.
#[cfg(feature = "live")]
fn convert_picture(page: &std::path::Path, channel: &std::path::Path, extra: &[&str]) -> std::path::PathBuf {
    let mut arguments = vec![
        "convert",
        page.to_str().unwrap(),
        "--to",
        "channel",
        "-o",
        channel.to_str().unwrap(),
        "--page",
        "200/0001",
    ];
    arguments.extend_from_slice(extra);
    let ran = neottx(&arguments);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    entry_file(channel);
    channel.join("200.t42")
}

/// The objects file of PAR-8: one region, hidden, so its cover fills it.
#[cfg(feature = "live")]
const OBJECTS: &str = r#"{"objects": [{"number": 7, "kind": "region", "shown": false, "detectable": true,
    "layer": 1, "order": 0, "x": 0, "y": 0, "width": 200, "height": 200, "origin_x": 0, "origin_y": 0,
    "frames": [], "cover": 3, "label": "A door"}], "title": "The harbour"}"#;

// PAR-8: `--objects` writes the NAPLPS_OBJECTS record after the stream's
// and before the links, read back by the engine's reader; the sub-page
// renders with the objects composed (ANIM-11), unlike the bare file.
#[cfg(feature = "live")]
#[test]
fn naplps_objects_are_carried_and_composed() {
    use neoteletext_web::records::{ChannelRecord, Read, RecordReader};
    let folder = common::folder("pictures-objects");
    let page = folder.join("page.tti");
    fs::write(&page, "PN,20000\nSC,0001\nOL,1,Hello\n").unwrap();
    let (picture, objects, links) = (folder.join("p.nap"), folder.join("objects.json"), folder.join("links.json"));
    fs::write(&picture, [0x0E, 0x31, 0x50, 0x40, 0x40]).unwrap();
    fs::write(&objects, OBJECTS).unwrap();
    fs::write(&links, r#"[{"object": 7, "target": "300"}]"#).unwrap();
    let channel = folder.join("channel");
    let file = convert_picture(
        &page,
        &channel,
        &[
            "--naplps",
            picture.to_str().unwrap(),
            "--objects",
            objects.to_str().unwrap(),
            "--links",
            links.to_str().unwrap(),
        ],
    );
    let bytes = fs::read(&file).unwrap();
    let mut reader = RecordReader::new();
    let mut kinds = Vec::new();
    for packet in bytes.as_chunks::<{ neoteletext_core::consts::PACKET_BYTES }>().0 {
        match reader.push(&neoteletext_core::packet::Packet { bytes: *packet }) {
            Read::Record(ChannelRecord::Naplps(_)) => kinds.push("naplps"),
            Read::Record(ChannelRecord::NaplpsObjects(record)) => {
                assert_eq!((record.generation, record.title), (1, Some("The harbour")));
                let objects: Vec<_> =
                    record.labelled_objects().map(|object| (object.object.number, object.label)).collect();
                assert_eq!(objects, [(7, "A door")]);
                kinds.push("objects");
            }
            Read::Record(ChannelRecord::DrawingLinks(_)) => kinds.push("links"),
            _ => {}
        }
    }
    assert_eq!(kinds, ["naplps", "objects", "links"]);
    let (composed, bare) = (folder.join("composed.png"), folder.join("bare.png"));
    assert!(neottx(&["render", file.to_str().unwrap(), "200/0001", "-o", composed.to_str().unwrap()]).status.success());
    assert!(neottx(&["render", picture.to_str().unwrap(), "100", "-o", bare.to_str().unwrap()]).status.success());
    assert_ne!(fs::read(&composed).unwrap(), fs::read(&bare).unwrap(), "the hidden region's cover is drawn");
    // An objects file the record's reader would refuse is refused.
    fs::write(&objects, OBJECTS.replace("\"layer\": 1", "\"layer\": 9")).unwrap();
    let refused = neottx(&[
        "convert",
        page.to_str().unwrap(),
        "--to",
        "channel",
        "-o",
        folder.join("refused").to_str().unwrap(),
        "--page",
        "200/0001",
        "--naplps",
        picture.to_str().unwrap(),
        "--objects",
        objects.to_str().unwrap(),
    ]);
    assert!(!refused.status.success());
}

// PAR-8: `neottx html` on a channel whose sub-page carries a picture
// writes the picture's PNG beside the page's HTML, equal to `neottx
// render`'s, with the picture's title as the `alt` text.
#[cfg(feature = "live")]
#[test]
fn html_draws_a_picture_sub_page_as_render_does() {
    let folder = common::folder("pictures-html");
    let page = folder.join("page.tti");
    fs::write(&page, "PN,20000\nSC,0001\nDE,A picture\nOL,1,Hello\n").unwrap();
    let (regis, naplps, objects) = (folder.join("p.regis"), folder.join("p.nap"), folder.join("objects.json"));
    fs::write(&regis, b"S(E)W(I2)P[10,10]F(V[300,10][300,200][10,200])D(T'The harbour',C)").unwrap();
    fs::write(&naplps, [0x0E, 0x31, 0x50, 0x40, 0x40]).unwrap();
    fs::write(&objects, OBJECTS).unwrap();
    for (name, extra) in [
        ("regis", vec!["--regis", regis.to_str().unwrap()]),
        ("naplps", vec!["--naplps", naplps.to_str().unwrap(), "--objects", objects.to_str().unwrap()]),
    ] {
        let channel = folder.join(format!("channel-{name}"));
        let file = convert_picture(&page, &channel, &extra);
        let ran = neottx(&["html", channel.to_str().unwrap(), "--address", "https://h.example/p/", "--public", "200"]);
        assert!(ran.status.success(), "{name}: {}", String::from_utf8_lossy(&ran.stderr));
        let rendered = folder.join(format!("{name}.png"));
        assert!(
            neottx(&["render", file.to_str().unwrap(), "200/0001", "-o", rendered.to_str().unwrap()]).status.success()
        );
        assert_eq!(fs::read(channel.join("200/picture.png")).unwrap(), fs::read(&rendered).unwrap(), "{name}");
        let html = fs::read_to_string(channel.join("200/index.html")).unwrap();
        assert!(html.contains("alt=\"The harbour\""), "{name}: {html}");
    }
    // A page that is not public shows nothing of itself: no picture file.
    let channel = folder.join("channel-private");
    convert_picture(&page, &channel, &["--regis", regis.to_str().unwrap()]);
    assert!(neottx(&["html", channel.to_str().unwrap(), "--address", "https://h.example/p/"]).status.success());
    assert!(!channel.join("200/picture.png").exists());
}

// PAR-7: `check` reports a ReGIS commit that fails, with its code and
// drawing, and exits non-zero (PAR-23): drawing 5 names a parent, 99,
// that does not exist, code 5 of `docs/regis-v2.md`'s failed commits.
#[test]
fn check_reports_a_failed_regis_commit() {
    let folder = common::folder("pictures-check-commit");
    let (failing, clean) = (folder.join("failing.regis"), folder.join("clean.regis"));
    fs::write(&failing, b"D(B5)P[0,0]V[20,20]D(E)D(S5(P99),C)").unwrap();
    fs::write(&clean, b"D(B5)P[0,0]V[20,20]D(E)D(C)").unwrap();
    let refused = neottx(&["check", failing.to_str().unwrap()]);
    let printed = String::from_utf8_lossy(&refused.stdout);
    assert_eq!(refused.status.code(), Some(i32::from(CHECK_ERRORS)), "{printed}");
    assert!(printed.contains("a commit failed: code 5, drawing 5"), "{printed}");
    let passed = neottx(&["check", clean.to_str().unwrap()]);
    assert!(passed.status.success(), "{}", String::from_utf8_lossy(&passed.stdout));
}

// PAR-7, DEC-7716 item 9, DEC-7792 item 10: `render` of a sub-page that
// carries a picture gives the bare 960 by 540 picture of either language,
// the same image as the picture file's, with none of its teletext page's
// rows, prompts and all.
#[cfg(feature = "live")]
#[test]
fn a_sub_pages_picture_renders_bare() {
    let folder = common::folder("pictures-bare");
    let page = folder.join("page.tti");
    // Its four coloured links, which a framed picture would draw as row
    // 24's prompts in their keys' colours (REQ-NAV-011).
    let links = "LN,R,101,News\nLN,G,140,Sport\nLN,Y,300,Weather\nLN,C,190,TV\n";
    fs::write(&page, format!("PN,20000\nSC,0001\nOL,1,Hello\n{links}")).unwrap();
    for (flag, name, bytes) in [
        ("--naplps", "p.nap", &[0x0E, 0x31, 0x50, 0x40, 0x40][..]),
        ("--regis", "p.regis", &b"S(E)W(I2)P[10,10]F(V[100,10][100,100][10,100])"[..]),
    ] {
        let picture = folder.join(name);
        fs::write(&picture, bytes).unwrap();
        let file = convert_picture(&page, &folder.join(format!("channel{flag}")), &[flag, picture.to_str().unwrap()]);
        let (framed, alone) = (folder.join(format!("{name}-sub-page.ppm")), folder.join(format!("{name}.ppm")));
        let ran =
            neottx(&["render", file.to_str().unwrap(), "200/0001", "--image", "ppm", "-o", framed.to_str().unwrap()]);
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        let ran =
            neottx(&["render", picture.to_str().unwrap(), "100", "--image", "ppm", "-o", alone.to_str().unwrap()]);
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        let (sub_page, file_image) = (fs::read(&framed).unwrap(), fs::read(&alone).unwrap());
        let (width, height, pixels) = ppm_pixels(&sub_page);
        assert_eq!((width, height), (960, 540), "{flag}");
        assert_eq!(pixels, ppm_pixels(&file_image).2, "{flag}");
        let colours: std::collections::BTreeSet<&[u8]> = pixels.chunks(3).collect();
        for colour in [&[0, 255, 0][..], &[255, 255, 0], &[0, 255, 255]] {
            assert!(!colours.contains(colour), "{flag}: no prompt drawn in {colour:?}");
        }
    }
}

/// `stream` as one record of the retired type `kind` (14 or 17) for
/// 200/0001, generation 1, as the engine wrote pictures before DEC-7716
/// and DEC-7792: the REGIS record's body.
#[cfg(feature = "live")]
fn retired_record(kind: u8, stream: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for field in [0x200_u16, 1, 1, 0, 0] {
        body.extend_from_slice(&field.to_be_bytes());
    }
    body.extend_from_slice(stream);
    let mut out = Vec::new();
    neoteletext_web::records::write_packets(kind, &body, 0, 0, &mut |packet| out.extend_from_slice(&packet.bytes))
        .unwrap();
    out
}

// TODO-7720's acceptance (DEC-7716 item 8, DEC-7792 item 8): a sub-page
// whose picture is in a record of a retired type, 14 or 17, is refused by
// `render` with the message naming the convert command; the command turns
// the file into one with type 40 or 38 that renders the picture as the
// command converts the picture file, at 960 by 540.
#[cfg(feature = "live")]
#[test]
fn a_retired_picture_record_is_refused_and_converts() {
    use neoteletext_core::consts::PACKET_BYTES;
    let folder = common::folder("pictures-retired");
    let page = folder.join("page.tti");
    fs::write(&page, "PN,20000\nSC,0001\nOL,1,Hello\n").unwrap();
    for (command, kind, name, picture) in [
        ("regis-convert", 14, "p.regis", &b"S(E)W(I2)P[10,10]F(V[700,10][700,400][10,400])"[..]),
        ("naplps-convert", 17, "p.nap", &[0x0E, 0x31, 0x50, 0x40, 0x40][..]),
    ] {
        let channel = folder.join(command);
        let teletext = convert_picture(&page, &channel, &[]);
        // The page's teletext packets, then the picture in the old record.
        let mut old = fs::read(&teletext).unwrap();
        assert!(old.as_chunks::<PACKET_BYTES>().0.iter().all(|packet| {
            neoteletext_audio::idl::fragment(&neoteletext_core::packet::Packet { bytes: *packet }).is_none()
        }));
        old.extend(retired_record(kind, picture));
        let old_file = folder.join(format!("{command}-old.t42"));
        fs::write(&old_file, &old).unwrap();
        let image = folder.join(format!("{command}.ppm"));
        let refused = neottx(&[
            "render",
            old_file.to_str().unwrap(),
            "200/0001",
            "--image",
            "ppm",
            "-o",
            image.to_str().unwrap(),
        ]);
        let said = String::from_utf8_lossy(&refused.stderr);
        assert!(!refused.status.success() && said.contains(&format!("neottx {command}")), "{command}: {said}");
        // Converted, the sub-page renders as the converted picture file does.
        let new_file = channel.join("200.t42");
        let report = folder.join(format!("{command}-report.txt"));
        let ran = neottx(&[
            command,
            "--report",
            report.to_str().unwrap(),
            old_file.to_str().unwrap(),
            new_file.to_str().unwrap(),
        ]);
        assert!(ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
        assert!(fs::read_to_string(&report).unwrap().contains("result: converted"));
        let (picture_file, converted_file) = (folder.join(name), folder.join(format!("converted-{name}")));
        fs::write(&picture_file, picture).unwrap();
        let ran = neottx(&[command, picture_file.to_str().unwrap(), converted_file.to_str().unwrap()]);
        assert!(ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
        let alone = folder.join(format!("{command}-alone.ppm"));
        let arguments =
            ["render", converted_file.to_str().unwrap(), "100", "--image", "ppm", "-o", alone.to_str().unwrap()];
        assert!(neottx(&arguments).status.success());
        let arguments =
            ["render", new_file.to_str().unwrap(), "200/0001", "--image", "ppm", "-o", image.to_str().unwrap()];
        let ran = neottx(&arguments);
        assert!(ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
        let (sub_page, file_image) = (fs::read(&image).unwrap(), fs::read(&alone).unwrap());
        let (width, height, pixels) = ppm_pixels(&sub_page);
        assert_eq!((width, height), (960, 540), "{command}");
        assert_eq!(pixels, ppm_pixels(&file_image).2, "{command}");
    }
}

/// Raise when what a picture draws changes on purpose, and regenerate the
/// golden images with `NEOTELETEXT_UPDATE_GOLDEN=1` (DEVELOPMENT.md
/// section 8).
#[cfg(feature = "live")]
const PICTURE_FORMAT_VERSION: u32 = 6;

// PAR-7: one file of each language, and a `.t42` carrying each record
// kind, render to the golden images.
#[cfg(feature = "live")]
#[test]
fn pictures_render_to_the_golden_images() {
    let folder = common::folder("pictures-golden");
    let page = folder.join("page.tti");
    fs::write(&page, "PN,20000\nSC,0001\nOL,1,Hello\n").unwrap();
    let (regis, naplps) = (folder.join("p.regis"), folder.join("p.nap"));
    // Two colours, a line, a filled polygon, text in a provided set, and a
    // line to the 960 by 540 screen's last pixel (DEC-7789).
    fs::write(
        &regis,
        "S(E)W(I2)P[10,10]F(V[300,10][300,200][10,200])W(I5)P[400,300]V[700,450]P[20,400]T(A101)\"Hello\"T(A0)\
        P[800,480]V[959,539]",
    )
    .unwrap();
    // A filled rectangle.
    fs::write(&naplps, [0x0E, 0x31, 0x50, 0x40, 0x40]).unwrap();
    let (objects, links) = (folder.join("objects.json"), folder.join("links.json"));
    fs::write(&objects, OBJECTS).unwrap();
    fs::write(&links, r#"[{"drawing": 7, "target": "300"}]"#).unwrap();
    let regis_t42 = convert_picture(
        &page,
        &folder.join("channel-regis"),
        &["--regis", regis.to_str().unwrap(), "--links", links.to_str().unwrap(), "--cursor", "7"],
    );
    let naplps_t42 = convert_picture(
        &page,
        &folder.join("channel-naplps"),
        &[
            "--naplps",
            naplps.to_str().unwrap(),
            "--objects",
            objects.to_str().unwrap(),
            "--links",
            links.to_str().unwrap(),
            "--cursor",
            "7",
        ],
    );
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/pictures");
    let update = std::env::var_os("NEOTELETEXT_UPDATE_GOLDEN").is_some();
    let mut names = format!("format {PICTURE_FORMAT_VERSION}\n");
    for (name, input, page) in [
        ("regis.png", &regis, "100"),
        ("naplps.png", &naplps, "100"),
        ("regis-t42.png", &regis_t42, "200/0001"),
        ("naplps-t42.png", &naplps_t42, "200/0001"),
    ] {
        let output = folder.join(name);
        let ran = neottx(&["render", input.to_str().unwrap(), page, "-o", output.to_str().unwrap()]);
        assert!(ran.status.success(), "{name}: {}", String::from_utf8_lossy(&ran.stderr));
        let drawn = fs::read(&output).unwrap();
        names.push_str(name);
        names.push('\n');
        if update {
            fs::create_dir_all(&golden).unwrap();
            fs::write(golden.join(name), &drawn).unwrap();
        } else {
            let expected =
                fs::read(golden.join(name)).expect("tests/golden/pictures; generate with NEOTELETEXT_UPDATE_GOLDEN=1");
            assert!(drawn == expected, "{name} changed: if deliberate, raise PICTURE_FORMAT_VERSION and regenerate");
        }
    }
    let index = golden.join("format.txt");
    if update {
        fs::write(&index, &names).unwrap();
    } else {
        assert_eq!(fs::read_to_string(&index).unwrap(), names, "raise PICTURE_FORMAT_VERSION and regenerate");
    }
}

// PAR-10, PAR-8: write-text --picture --to channel writes a static
// channel's sub-page that carries the picture, which renders as the
// picture file of the same text does.
#[cfg(feature = "live")]
#[test]
fn write_text_writes_a_picture_into_a_channel() {
    let folder = common::folder("pictures-write-channel");
    let text = folder.join("text.txt");
    fs::write(&text, "Καλημέρα κόσμε\n").unwrap();
    for language in ["regis", "naplps"] {
        let (file, channel) = (folder.join(format!("text.{language}")), folder.join(format!("channel-{language}")));
        let write = |extra: &[&str], output: &std::path::Path| {
            let mut arguments = vec!["write-text", "--language", "el", "--page", "200/0001", "--picture", language];
            arguments.extend_from_slice(extra);
            arguments.extend([text.to_str().unwrap(), output.to_str().unwrap()]);
            let ran = neottx(&arguments);
            assert!(ran.status.success(), "{language}: {}", String::from_utf8_lossy(&ran.stderr));
        };
        write(&[], &file);
        write(&["--to", "channel"], &channel);
        let sub_page = channel.join("200.t42");
        let (from_channel, from_file) =
            (folder.join(format!("{language}-channel.ppm")), folder.join(format!("{language}-file.ppm")));
        let channel_arguments =
            ["render", sub_page.to_str().unwrap(), "200/0001", "--image", "ppm", "-o", from_channel.to_str().unwrap()];
        let ran = neottx(&channel_arguments);
        assert!(ran.status.success(), "{language}: {}", String::from_utf8_lossy(&ran.stderr));
        let file_arguments =
            ["render", file.to_str().unwrap(), "100", "--image", "ppm", "-o", from_file.to_str().unwrap()];
        assert!(neottx(&file_arguments).status.success());
        let (channel_image, file_image) = (fs::read(&from_channel).unwrap(), fs::read(&from_file).unwrap());
        assert_eq!(ppm_pixels(&channel_image).2, ppm_pixels(&file_image).2, "{language}");
    }
}

// PAR-8, TODO-6808: a picture converted into a sub-page of a page of two
// sub-pages goes into that sub-page's own file in the page's folder, the
// page kept whole (before, the page was cut down to the one sub-page), and
// into the page's file, which holds the first sub-page too; its records
// take more than MAX_SUBPAGE_FILE, and the channel reader of `neottx
// contents` reads the sub-page's file (before, it skipped it) and it
// renders from its `NNN/SSSS.t42` as its picture file does.
#[cfg(feature = "live")]
#[test]
fn a_picture_in_a_sub_page_folder_is_read_past_the_pages_bound() {
    let folder = common::folder("pictures-sub-page-folder");
    let page = folder.join("page.tti");
    fs::write(&page, "PN,20000\nSC,0001\nOL,1,First\nPN,20000\nSC,0002\nOL,1,Second\n").unwrap();
    // A long ReGIS stream: the same short line drawn many times.
    let regis = folder.join("p.regis");
    let bytes = b"S(E)W(I2)".iter().copied().chain(b"P[10,10]V[300,200]".repeat(400)).collect::<Vec<u8>>();
    fs::write(&regis, &bytes).unwrap();
    let channel = folder.join("channel");
    convert_picture(&page, &channel, &["--regis", regis.to_str().unwrap()]);
    // The page keeps both its sub-pages, so its folder, and the picture is
    // in its first sub-page's own file there.
    let file = channel.join("200").join("0001.t42");
    assert!(channel.join("200").join("0002.t42").is_file(), "the page keeps its other sub-page");
    assert_eq!(records_of(&fs::read(channel.join("200").join("0002.t42")).unwrap()).0, b"");
    let written = fs::read(&file).unwrap();
    assert!(written.len() > neoteletext_web::subpages::MAX_SUBPAGE_FILE, "{}", written.len());
    assert_eq!(records_of(&written).0, bytes);
    // The page's file holds its first sub-page too, so it carries the
    // picture as well.
    assert_eq!(records_of(&fs::read(channel.join("200.t42")).unwrap()).0, bytes);
    // Without the page's file the reader reads the sub-page's own.
    fs::remove_file(channel.join("200.t42")).unwrap();
    let contents = neottx(&["contents", channel.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&contents.stderr);
    assert!(contents.status.success(), "{stderr}");
    assert!(!stderr.contains("skipped"), "{stderr}");
    let (from_channel, from_file) = (folder.join("channel.png"), folder.join("file.png"));
    let rendered = neottx(&["render", file.to_str().unwrap(), "200/0001", "-o", from_channel.to_str().unwrap()]);
    assert!(rendered.status.success(), "{}", String::from_utf8_lossy(&rendered.stderr));
    assert!(neottx(&["render", regis.to_str().unwrap(), "100", "-o", from_file.to_str().unwrap()]).status.success());
    assert_eq!(fs::read(&from_channel).unwrap(), fs::read(&from_file).unwrap());
}
