//! A reader of `.syx` files: system exclusive messages back to back, as
//! every librarian saves them, each `F0`, data bytes, `F7` (MIDI 1.0
//! Specification, "System Exclusive Messages").
//!
//! Nothing may stand between the messages, every byte inside one must be a
//! data byte, and the last message must end with `F7`. What a message
//! means is its device's to say: this reader only frames them.

use core::fmt;

/// The most bytes of a `.syx` file this reader takes.
///
/// Source: own choice, a bound on memory. The largest dumps of the devices
/// here are kilobytes (the DX7's 32-voice bank is 4,104 bytes, a Prophet-5
/// group of 40 programs 6,480); sixteen mebibytes is thousands of banks,
/// more than any librarian's file of them.
pub const MOST_FILE_BYTES: usize = 16 * 1024 * 1024;

/// The start of a system exclusive message.
const START: u8 = 0xF0;
/// Its end.
const END: u8 = 0xF7;
/// The status bit: set on every byte that is not a data byte.
const STATUS_BIT: u8 = 0x80;

/// Why a file is not a `.syx` file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyxError {
    /// The file is longer than [`MOST_FILE_BYTES`].
    TooLong,
    /// The file holds no message.
    Empty,
    /// A byte outside a message, at this offset.
    Outside(usize),
    /// A byte inside a message that is not a data byte, at this offset.
    NotData(usize),
    /// The last message has no `F7`: its offset.
    Unfinished(usize),
}

impl fmt::Display for SyxError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TooLong => write!(out, "the file is longer than {MOST_FILE_BYTES} bytes"),
            Self::Empty => write!(out, "the file holds no system exclusive message"),
            Self::Outside(at) => write!(out, "byte {at} stands outside any message: not F0 ... F7"),
            Self::NotData(at) => write!(out, "byte {at} inside a message is above 127"),
            Self::Unfinished(at) => write!(out, "the message at byte {at} has no F7 at its end"),
        }
    }
}

impl std::error::Error for SyxError {}

/// The messages of a `.syx` file, each whole, `F0` to `F7`, in order.
///
/// # Errors
/// A [`SyxError`] saying what breaks the framing and where.
pub fn read(file: &[u8]) -> Result<Vec<&[u8]>, SyxError> {
    if file.len() > MOST_FILE_BYTES {
        return Err(SyxError::TooLong);
    }
    let mut messages = Vec::new();
    let mut start: Option<usize> = None;
    for (at, &byte) in file.iter().enumerate() {
        match (start, byte) {
            (None, START) => start = Some(at),
            (None, _) => return Err(SyxError::Outside(at)),
            (Some(begun), END) => {
                messages.push(file.get(begun..=at).ok_or(SyxError::Unfinished(begun))?);
                start = None;
            }
            (Some(_), byte) if byte & STATUS_BIT != 0 => return Err(SyxError::NotData(at)),
            (Some(_), _) => {}
        }
    }
    if let Some(begun) = start {
        return Err(SyxError::Unfinished(begun));
    }
    if messages.is_empty() {
        return Err(SyxError::Empty);
    }
    Ok(messages)
}
