//! The readers of outside files take what their formats allow and refuse,
//! with an error and without a panic, files that are cut short or that
//! declare lengths they do not hold.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "a test fails by panicking")]

use std::io::Cursor;

use neoteletext_audio_cli::smf::{self, Clock, Division, Kind, SmfError};
use neoteletext_audio_cli::syx::{self, SyxError};
use neoteletext_audio_cli::wav::{WavError, WavReader, WavWriter};

/// A format-0 file of one track holding `track`.
fn one_track(track: &[u8]) -> Vec<u8> {
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
    file.extend_from_slice(&u32::try_from(track.len()).unwrap().to_be_bytes());
    file.extend_from_slice(track);
    file
}

#[test]
fn a_track_with_running_status_tempo_and_split_sysex_is_read() {
    let file = one_track(&[
        0x00, 0x90, 60, 100, // note on
        0x10, 64, 90, // running status: another note on
        0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, // tempo 500,000
        0x08, 0xF0, 0x03, 0x43, 0x10, 0x01, // a system exclusive begun
        0x08, 0xF7, 0x02, 0x02, 0xF7, // and finished
        0x20, 0x80, 60, 0, // note off
        0x00, 0xFF, 0x2F, 0x00, // end of track
    ]);
    let song = smf::read(&file).unwrap();
    assert_eq!(song.division, Division::PerQuarter(96));
    assert_eq!(song.end, 0x40);
    let kinds: Vec<(u64, Kind)> = song.events.into_iter().map(|event| (event.tick, event.kind)).collect();
    assert_eq!(
        kinds,
        vec![
            (0, Kind::Channel { status: 0x90, data1: 60, data2: 100 }),
            (0x10, Kind::Channel { status: 0x90, data1: 64, data2: 90 }),
            (0x10, Kind::Tempo(500_000)),
            (0x20, Kind::SystemExclusive(vec![0x43, 0x10, 0x01, 0x02, 0xF7])),
            (0x40, Kind::Channel { status: 0x80, data1: 60, data2: 0 }),
        ]
    );
}

#[test]
fn tracks_of_a_format_1_file_are_merged_by_time() {
    let mut file = b"MThd\0\0\0\x06\0\x01\0\x02\0\x60".to_vec();
    for track in [&[0x00_u8, 0x90, 60, 100, 0x20, 0x80, 60, 0][..], &[0x10, 0x91, 62, 100][..]] {
        file.extend_from_slice(b"MTrk");
        file.extend_from_slice(&u32::try_from(track.len()).unwrap().to_be_bytes());
        file.extend_from_slice(track);
    }
    let ticks: Vec<u64> = smf::read(&file).unwrap().events.iter().map(|event| event.tick).collect();
    assert_eq!(ticks, vec![0, 0x10, 0x20]);
}

#[test]
fn a_cut_or_lying_midi_file_is_refused() {
    let good = one_track(&[0x00, 0x90, 60, 100, 0x00, 0xFF, 0x2F, 0x00]);
    // Every cut of a good file is refused, never a panic.
    for length in 0..good.len() {
        assert!(smf::read(good.get(..length).unwrap()).is_err(), "cut at {length}");
    }
    // A track chunk that declares more than the file holds.
    let mut lying = good.clone();
    lying.splice(18..22, 0x7FFF_FFFF_u32.to_be_bytes());
    assert_eq!(smf::read(&lying), Err(SmfError::Truncated(14)));
    // A meta event whose length runs past its track.
    let file = one_track(&[0x00, 0xFF, 0x01, 0x7F, b'a']);
    assert_eq!(smf::read(&file), Err(SmfError::EventTruncated(22)));
    // A variable-length quantity of five bytes.
    let file = one_track(&[0x81, 0x81, 0x81, 0x81, 0x01, 0x90, 60, 100]);
    assert_eq!(smf::read(&file), Err(SmfError::Quantity(22)));
    // A data byte with no status before it.
    assert_eq!(smf::read(&one_track(&[0x00, 60, 100])), Err(SmfError::RunningStatus(22)));
    // A tempo of zero, which would make time stand still.
    assert_eq!(smf::read(&one_track(&[0x00, 0xFF, 0x51, 0x03, 0, 0, 0])), Err(SmfError::Tempo(22)));
    // A header that names more tracks than follow.
    let mut more = good;
    more.splice(10..12, [0, 2]);
    assert_eq!(smf::read(&more), Err(SmfError::MissingTracks(1)));
}

#[test]
fn ticks_become_samples_exactly_across_a_tempo_change() {
    let mut clock = Clock::new(Division::PerQuarter(96), 48_000);
    // 96 ticks at 120 beats a minute: half a second.
    assert_eq!(clock.sample(96), 24_000);
    clock.set_tempo(96, 400_000);
    // 48 more ticks at 150: a fifth of a second more.
    assert_eq!(clock.sample(144), 24_000 + 9_600);
    // 30 frames a second, 4 ticks a frame: 120 ticks a second.
    let clock = Clock::new(Division::PerSecond { numerator: 120, denominator: 1 }, 48_000);
    assert_eq!(clock.sample(120), 48_000);
}

#[test]
fn syx_files_are_framed_and_refused_when_broken() {
    let two = [0xF0, 0x43, 0x00, 0xF7, 0xF0, 0x01, 0xF7];
    assert_eq!(syx::read(&two).unwrap(), vec![&two[..4], &two[4..]]);
    assert_eq!(syx::read(&[]), Err(SyxError::Empty));
    assert_eq!(syx::read(&[0xF0, 0x43, 0x00]), Err(SyxError::Unfinished(0)));
    assert_eq!(syx::read(&[0xF0, 0x43, 0xF7, 0x00]), Err(SyxError::Outside(3)));
    assert_eq!(syx::read(&[0xF0, 0x43, 0x90, 0xF7]), Err(SyxError::NotData(2)));
}

/// A WAV file of `samples` at 48,000 Hz, 16-bit mono, as the writer makes
/// it.
fn written(samples: &[i16]) -> Vec<u8> {
    let mut writer = WavWriter::new(Cursor::new(Vec::new()), 48_000).unwrap();
    writer.write(samples).unwrap();
    writer.finish_seekable(48_000).unwrap().into_inner()
}

#[test]
fn a_written_wav_file_reads_back() {
    let samples = [0, 1, -1, i16::MAX, i16::MIN];
    let file = written(&samples);
    let mut reader = WavReader::new(file.as_slice()).unwrap();
    let mut read = [0_i16; 8];
    assert_eq!(reader.read_mono(&mut read).unwrap(), samples.len());
    assert_eq!(read.get(..samples.len()).unwrap(), &samples);
}

#[test]
fn a_cut_or_lying_wav_file_is_refused_or_ends_where_it_ends() {
    let file = written(&[100, 200, 300]);
    // Every cut inside the header is refused.
    for length in 0..44 {
        assert!(WavReader::new(file.get(..length).unwrap()).is_err(), "cut at {length}");
    }
    // A data chunk that declares more than the file holds ends with it.
    let mut lying = file.clone();
    lying.splice(40..44, u32::MAX.to_le_bytes());
    let mut reader = WavReader::new(lying.as_slice()).unwrap();
    let mut read = [0_i16; 8];
    assert_eq!(reader.read_mono(&mut read).unwrap(), 3);
    assert_eq!(reader.read_mono(&mut read).unwrap(), 0);
    // A chunk before the data that declares four gigabytes is skipped, not
    // allocated, and the file then ends.
    let mut skipped = file.get(..12).unwrap().to_vec();
    skipped.extend_from_slice(b"junk");
    skipped.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(WavReader::new(skipped.as_slice()), Err(WavError::Truncated)));
    // A format the reader does not take: 32-bit float.
    let mut float = file;
    float.splice(20..22, 3_u16.to_le_bytes());
    assert!(matches!(WavReader::new(float.as_slice()), Err(WavError::Format(3))));
}

#[test]
fn stereo_and_24_bit_are_mixed_to_16_bit_mono() {
    // Two channels of 24 bits: (0x010000, 0x030000) is 256 and 768, mean 512.
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\0\0\0\x06\0\x18\0data\x06\0\0\0".to_vec();
    file.extend_from_slice(&[0x00, 0x00, 0x01, 0x00, 0x00, 0x03]);
    let mut reader = WavReader::new(file.as_slice()).unwrap();
    let mut read = [0_i16; 2];
    assert_eq!(reader.read_mono(&mut read).unwrap(), 1);
    assert_eq!(read.first(), Some(&512));
}
