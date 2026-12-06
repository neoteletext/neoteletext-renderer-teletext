//! WAV files: a streaming reader of integer PCM, and a writer of the
//! devices' output, 16-bit mono.
//!
//! The format is Microsoft's RIFF WAVE ("Multimedia Programming Interface
//! and Data Specifications 1.0", 1991, "WAVE Form Definition"; and
//! "Multiple Channel Audio Data and WAVE Files", 2001, for
//! `WAVE_FORMAT_EXTENSIBLE`), cited here as "RIFF". A file is the `RIFF`
//! header, then chunks, each a four-byte identifier, a four-byte length
//! and its data, padded to an even length; `fmt ` says how the samples are
//! stored and `data` holds them.
//!
//! The reader reads the samples a block at a time and never allocates by a
//! length the file declares: a chunk it skips is read and dropped in
//! pieces of a fixed size, and a `data` chunk that declares more bytes
//! than the file holds ends where the file ends, as streaming writers
//! leave it.

use core::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};

/// The bytes of the RIFF header: `RIFF`, the length, `WAVE`.
const RIFF_HEADER_BYTES: usize = 12;
/// The bytes of a chunk's identifier and length.
const CHUNK_HEADER_BYTES: usize = 8;
/// The least bytes of a `fmt ` chunk of PCM (RIFF, "WAVE Format
/// Categories": format tag, channels, samples a second, bytes a second,
/// block align, bits a sample).
const PCM_FORMAT_BYTES: usize = 16;
/// The bytes of a `fmt ` chunk of `WAVE_FORMAT_EXTENSIBLE`: the 16, a
/// two-byte extension size, and its 22 bytes ("Multiple Channel Audio
/// Data", `WAVEFORMATEXTENSIBLE`).
const EXTENSIBLE_FORMAT_BYTES: usize = 40;
/// The most bytes of a `fmt ` chunk this reader keeps; a longer one is a
/// fault.
const MOST_FORMAT_BYTES: usize = 64;
/// The format tag of integer PCM (`WAVE_FORMAT_PCM`).
const FORMAT_PCM: u16 = 1;
/// The format tag of `WAVE_FORMAT_EXTENSIBLE`, whose sub-format then names
/// the format.
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;
/// Where the sub-format's GUID begins in an extensible `fmt ` chunk, and
/// its first two bytes, the format tag it stands for
/// (`KSDATAFORMAT_SUBTYPE_PCM` begins `01 00`).
const SUBFORMAT_AT: usize = 24;
/// The most channels a file may have.
///
/// Source: `WAVE_FORMAT_EXTENSIBLE`'s channel mask names 18 speaker
/// positions; a file of more is no recording a person plays.
pub const MOST_CHANNELS: u16 = 18;
/// The bits of a sample this reader takes: 16 and 24.
const BITS_16: u16 = 16;
/// See [`BITS_16`].
const BITS_24: u16 = 24;
/// The bytes the reader drops at once while skipping a chunk.
const SKIP_PIECE_BYTES: usize = 4096;
/// The most bytes of one frame: [`MOST_CHANNELS`] samples of 24 bits.
const MOST_FRAME_BYTES: usize = MOST_CHANNELS as usize * 3;

/// Why a file is not a WAV file this reader takes.
#[derive(Debug)]
pub enum WavError {
    /// Reading the file failed.
    Io(io::Error),
    /// The file does not begin `RIFF` .. `WAVE`.
    NotWav,
    /// The file ends inside a chunk's header, or before its `data`.
    Truncated,
    /// No `fmt ` chunk before the `data` chunk.
    NoFormat,
    /// A `fmt ` chunk shorter than 16 bytes or longer than 64.
    FormatLength(usize),
    /// A format other than integer PCM: its tag.
    Format(u16),
    /// No channel, or more than [`MOST_CHANNELS`].
    Channels(u16),
    /// Bits a sample other than 16 and 24.
    Bits(u16),
    /// A block align that is not the channels times the bytes a sample.
    BlockAlign(u16),
    /// A rate other than the one asked for: the file's.
    Rate(u32),
}

impl fmt::Display for WavError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(out, "{error}"),
            Self::NotWav => write!(out, "not a WAV file: it does not begin RIFF .... WAVE"),
            Self::Truncated => write!(out, "the file ends before its samples"),
            Self::NoFormat => write!(out, "no fmt chunk before the data chunk"),
            Self::FormatLength(length) => write!(out, "a fmt chunk of {length} bytes"),
            Self::Format(tag) => write!(out, "format {tag:#06x}: only integer PCM is read"),
            Self::Channels(channels) => write!(out, "{channels} channels: 1 to {MOST_CHANNELS} are read"),
            Self::Bits(bits) => write!(out, "{bits} bits a sample: 16 and 24 are read"),
            Self::BlockAlign(align) => write!(out, "a block align of {align}, not channels times sample bytes"),
            Self::Rate(rate) => write!(out, "{rate} samples a second: this version reads 48000 only"),
        }
    }
}

impl std::error::Error for WavError {}

impl From<io::Error> for WavError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// How a file's samples are stored.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Format {
    /// Channels, 1 to [`MOST_CHANNELS`].
    pub channels: u16,
    /// Samples a second.
    pub rate: u32,
    /// Bits a sample: 16 or 24.
    pub bits: u16,
}

impl Format {
    /// Bytes of one frame: a sample of every channel.
    fn frame_bytes(self) -> usize {
        usize::from(self.channels).saturating_mul(usize::from(self.bits / 8))
    }
}

/// Reads exactly `out.len()` bytes, or answers how many it read before the
/// stream ended.
fn read_up_to<R: Read>(input: &mut R, out: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < out.len() {
        let Some(rest) = out.get_mut(filled..) else { break };
        match input.read(rest) {
            Ok(0) => break,
            Ok(count) => filled = filled.saturating_add(count),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

/// Reads and drops `count` bytes, in pieces; answers whether the stream
/// held them all.
fn skip<R: Read>(input: &mut R, count: u64) -> io::Result<bool> {
    let mut piece = [0_u8; SKIP_PIECE_BYTES];
    let mut left = count;
    while left > 0 {
        let length = usize::try_from(left.min(SKIP_PIECE_BYTES as u64)).unwrap_or(SKIP_PIECE_BYTES);
        let Some(part) = piece.get_mut(..length) else { break };
        let read = read_up_to(input, part)?;
        if read == 0 {
            return Ok(false);
        }
        left = left.saturating_sub(read as u64);
    }
    Ok(true)
}

/// A little-endian u16 at `at` of `bytes`, or 0 past them.
fn u16_at(bytes: &[u8], at: usize) -> u16 {
    match bytes.get(at..at.saturating_add(2)) {
        Some(&[low, high]) => u16::from_le_bytes([low, high]),
        _ => 0,
    }
}

/// A little-endian u32 at `at` of `bytes`, or 0 past them.
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    match bytes.get(at..at.saturating_add(4)) {
        Some(&[a, b, c, d]) => u32::from_le_bytes([a, b, c, d]),
        _ => 0,
    }
}

/// Reads a `fmt ` chunk's data (RIFF, "WAVE Format Categories").
fn read_format(data: &[u8]) -> Result<Format, WavError> {
    let mut tag = u16_at(data, 0);
    if tag == FORMAT_EXTENSIBLE {
        if data.len() < EXTENSIBLE_FORMAT_BYTES {
            return Err(WavError::FormatLength(data.len()));
        }
        tag = u16_at(data, SUBFORMAT_AT);
    }
    if tag != FORMAT_PCM {
        return Err(WavError::Format(tag));
    }
    let channels = u16_at(data, 2);
    if channels == 0 || channels > MOST_CHANNELS {
        return Err(WavError::Channels(channels));
    }
    let rate = u32_at(data, 4);
    let align = u16_at(data, 12);
    let bits = u16_at(data, 14);
    if bits != BITS_16 && bits != BITS_24 {
        return Err(WavError::Bits(bits));
    }
    let format = Format { channels, rate, bits };
    if usize::from(align) != format.frame_bytes() {
        return Err(WavError::BlockAlign(align));
    }
    Ok(format)
}

/// A WAV file's samples, read a block at a time.
pub struct WavReader<R> {
    input: R,
    format: Format,
    /// Bytes of the `data` chunk not yet read, as it declares them.
    left: u64,
}

impl<R: Read> WavReader<R> {
    /// Reads the file's header up to its samples.
    ///
    /// # Errors
    /// A [`WavError`] for a stream that is not a WAV file of integer PCM
    /// of 16 or 24 bits, or that fails.
    pub fn new(mut input: R) -> Result<Self, WavError> {
        let mut header = [0_u8; RIFF_HEADER_BYTES];
        if read_up_to(&mut input, &mut header)? < RIFF_HEADER_BYTES
            || header.get(..4) != Some(b"RIFF")
            || header.get(8..) != Some(b"WAVE")
        {
            return Err(WavError::NotWav);
        }
        let mut format: Option<Format> = None;
        loop {
            let mut chunk = [0_u8; CHUNK_HEADER_BYTES];
            if read_up_to(&mut input, &mut chunk)? < CHUNK_HEADER_BYTES {
                return Err(if format.is_some() { WavError::Truncated } else { WavError::NoFormat });
            }
            let length = u64::from(u32_at(&chunk, 4));
            // RIFF: a chunk's data is padded to an even length.
            let padded = length.saturating_add(length & 1);
            match chunk.get(..4) {
                Some(b"fmt ") => {
                    let size = usize::try_from(length).unwrap_or(usize::MAX);
                    if !(PCM_FORMAT_BYTES..=MOST_FORMAT_BYTES).contains(&size) {
                        return Err(WavError::FormatLength(size));
                    }
                    let mut data = [0_u8; MOST_FORMAT_BYTES];
                    let data = data.get_mut(..size).ok_or(WavError::FormatLength(size))?;
                    if read_up_to(&mut input, data)? < size {
                        return Err(WavError::Truncated);
                    }
                    format = Some(read_format(data)?);
                    if !skip(&mut input, padded.saturating_sub(length))? {
                        return Err(WavError::Truncated);
                    }
                }
                Some(b"data") => {
                    let format = format.ok_or(WavError::NoFormat)?;
                    return Ok(Self { input, format, left: length });
                }
                _ => {
                    if !skip(&mut input, padded)? {
                        return Err(WavError::Truncated);
                    }
                }
            }
        }
    }

    /// How the samples are stored.
    #[must_use]
    pub const fn format(&self) -> Format {
        self.format
    }

    /// Reads up to `out.len()` frames as 16-bit mono, every channel's
    /// samples averaged and 24-bit samples rounded to 16 bits; answers how
    /// many, 0 at the end of the samples. A partial frame at the end is
    /// dropped.
    ///
    /// # Errors
    /// The stream's own errors.
    pub fn read_mono(&mut self, out: &mut [i16]) -> io::Result<usize> {
        let frame_bytes = self.format.frame_bytes();
        let channels = i32::from(self.format.channels);
        let mut frame = [0_u8; MOST_FRAME_BYTES];
        let Some(frame) = frame.get_mut(..frame_bytes) else { return Ok(0) };
        let mut count: usize = 0;
        for place in out.iter_mut() {
            if self.left < frame_bytes as u64 {
                break;
            }
            if read_up_to(&mut self.input, frame)? < frame_bytes {
                self.left = 0;
                break;
            }
            self.left = self.left.saturating_sub(frame_bytes as u64);
            let sum: i32 = if self.format.bits == BITS_16 {
                frame.as_chunks::<2>().0.iter().map(|&pair| i32::from(i16::from_le_bytes(pair))).sum()
            } else {
                // A 24-bit sample, to 16 bits with rounding to nearest,
                // held to the largest 16-bit sample.
                frame
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|&[low, middle, high]| {
                        let wide = i32::from_le_bytes([0, low, middle, high]) >> 8;
                        (wide.saturating_add(1 << 7) >> 8).min(i32::from(i16::MAX))
                    })
                    .sum()
            };
            let mean = sum.checked_div(channels).unwrap_or(0);
            *place = i16::try_from(mean).unwrap_or(if mean < 0 { i16::MIN } else { i16::MAX });
            count = count.saturating_add(1);
        }
        Ok(count)
    }
}

/// Bytes of a WAV header as [`WavWriter`] writes it: the RIFF header, a
/// `fmt ` chunk of PCM and the `data` chunk's header.
pub const WRITTEN_HEADER_BYTES: usize = RIFF_HEADER_BYTES + CHUNK_HEADER_BYTES + PCM_FORMAT_BYTES + CHUNK_HEADER_BYTES;
/// Bytes of one written sample: 16 bits.
const WRITTEN_SAMPLE_BYTES: u32 = 2;
/// The most samples a WAV file holds: its `RIFF` length is 32 bits, and
/// counts every byte after itself.
///
/// Source: RIFF, "Chunks": a chunk's size is a 32-bit unsigned value.
pub const MOST_WRITTEN_SAMPLES: u64 =
    (u32::MAX as u64 - (WRITTEN_HEADER_BYTES as u64 - CHUNK_HEADER_BYTES as u64)) / WRITTEN_SAMPLE_BYTES as u64;
/// The lengths a header written before its samples are known carries:
/// the largest, as streaming writers do.
const UNKNOWN_LENGTH: u32 = u32::MAX;

/// Writes 16-bit mono samples at a rate as a WAV file.
pub struct WavWriter<W: Write> {
    out: W,
    samples: u64,
}

/// The header of a 16-bit mono file at `rate` whose data is `data_bytes`
/// long, or of unknown length.
fn header(rate: u32, data_bytes: Option<u32>) -> [u8; WRITTEN_HEADER_BYTES] {
    let channels: u16 = 1;
    let bits = u16::try_from(WRITTEN_SAMPLE_BYTES * 8).unwrap_or(BITS_16);
    let riff = data_bytes.map_or(UNKNOWN_LENGTH, |bytes| {
        bytes.saturating_add(u32::try_from(WRITTEN_HEADER_BYTES - CHUNK_HEADER_BYTES).unwrap_or(0))
    });
    let mut header = [0_u8; WRITTEN_HEADER_BYTES];
    let parts: [&[u8]; 13] = [
        b"RIFF",
        &riff.to_le_bytes(),
        b"WAVEfmt ",
        &u32::try_from(PCM_FORMAT_BYTES).unwrap_or(0).to_le_bytes(),
        &FORMAT_PCM.to_le_bytes(),
        &channels.to_le_bytes(),
        &rate.to_le_bytes(),
        &rate.saturating_mul(WRITTEN_SAMPLE_BYTES).to_le_bytes(),
        &u16::try_from(WRITTEN_SAMPLE_BYTES).unwrap_or(0).to_le_bytes(),
        &bits.to_le_bytes(),
        b"data",
        &data_bytes.unwrap_or(UNKNOWN_LENGTH).to_le_bytes(),
        &[],
    ];
    let mut at = 0;
    for part in parts {
        for &byte in part {
            if let Some(place) = header.get_mut(at) {
                *place = byte;
            }
            at = at.saturating_add(1);
        }
    }
    header
}

impl<W: Write> WavWriter<W> {
    /// Begins a file at `rate`, its lengths unknown until
    /// [`WavWriter::finish_seekable`] writes them, or left at their largest
    /// for a stream that cannot seek.
    ///
    /// # Errors
    /// The stream's own errors.
    pub fn new(mut out: W, rate: u32) -> io::Result<Self> {
        out.write_all(&header(rate, None))?;
        Ok(Self { out, samples: 0 })
    }

    /// Writes samples.
    ///
    /// # Errors
    /// The stream's own errors, and [`io::ErrorKind::FileTooLarge`] past
    /// [`MOST_WRITTEN_SAMPLES`].
    pub fn write(&mut self, samples: &[i16]) -> io::Result<()> {
        let total = self.samples.saturating_add(samples.len() as u64);
        if total > MOST_WRITTEN_SAMPLES {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!("a WAV file holds at most {MOST_WRITTEN_SAMPLES} samples of 16 bits"),
            ));
        }
        let mut bytes = Vec::with_capacity(samples.len().saturating_mul(2));
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        self.out.write_all(&bytes)?;
        self.samples = total;
        Ok(())
    }

    /// Samples written so far.
    #[must_use]
    pub const fn samples(&self) -> u64 {
        self.samples
    }

    /// Ends a stream that cannot seek: its lengths stay at their largest.
    ///
    /// # Errors
    /// The stream's own errors.
    pub fn finish(mut self) -> io::Result<W> {
        self.out.flush()?;
        Ok(self.out)
    }
}

impl<W: Write + Seek> WavWriter<W> {
    /// Ends a file: writes its lengths into its header.
    ///
    /// # Errors
    /// The stream's own errors.
    pub fn finish_seekable(mut self, rate: u32) -> io::Result<W> {
        let bytes = u32::try_from(self.samples.saturating_mul(u64::from(WRITTEN_SAMPLE_BYTES)))
            .map_err(|_| io::Error::new(io::ErrorKind::FileTooLarge, "too many samples for a WAV file"))?;
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header(rate, Some(bytes)))?;
        self.out.seek(SeekFrom::End(0))?;
        self.out.flush()?;
        Ok(self.out)
    }
}
