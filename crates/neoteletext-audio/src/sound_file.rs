//! Sound files and stream files (neoteletext-common's DEC-7649 items 1 and
//! 2): the two kinds of `.ttau` file (REQ-AUD-008) a JavaScript page loads
//! from its channel's own folder, and the one rule of each that a
//! publisher's tool and a browser both hold a file to.
//!
//! A **sound file** holds only the OBJECT and DATA records of stored
//! sounds, each sound labelled so that a script can name it: Opus sounds,
//! synthesizer event sounds (local or not) and banks, every bank a sound
//! names in the same file before it, each sound's blocks after its OBJECT
//! in order and each once, at most [`MAX_SOUNDS_PER_FILE`] sounds and
//! [`MAX_SOUND_FILE_BYTES`] bytes. It plays nothing by itself.
//! [`check_sounds`] reads one with the receiver's own reader.
//!
//! A **stream file** is one long live Opus sound: an OBJECT of a live sound
//! carrying a label and [`crate::record::TAG_STREAM_BLOCKS`], then DATA records of
//! [`Stream::per_record`] blocks each, only the last short, numbered from
//! block 0 (modulo 2¹⁶, as a live sound's blocks are). Its records are all
//! one length, so the record holding any block is found by arithmetic
//! ([`Stream::record_offset`]) and a reader seeks with a ranged request.
//! [`Stream::read`] reads its OBJECT, [`Stream::data`] checks each record
//! in place, and [`check_stream`] a whole file.
//!
//! Both readers allocate nothing: a file is untrusted input, bounded by its
//! caller.

pub use neoteletext_core::consts::{MAX_SOUND_FILE_BYTES, MAX_SOUNDS_PER_FILE};

use crate::Codec;
use crate::port::{SoundFormat, SoundId, Start, VoiceSink};
use crate::receiver::Receiver;
use crate::record::{DATA_FIXED, Object, Record, parse, split};
use crate::ttau::{End, records};
use crate::{MAX_BODY, RECORD_CRC, RECORD_HEADER};

/// The serial numbers a live sound's blocks are counted in (REQ-AUD-014):
/// a stream file's DATA records number its blocks modulo 2¹⁶.
const BLOCK_NUMBERS: u32 = 1 << u16::BITS;
/// The broadcast reassembly slots of the receiver [`check_sounds`] reads a
/// file with: a file never uses them, and a receiver has at least one.
const FILE_SLOTS: usize = 1;

/// Why a sound file or a stream file is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// More than [`MAX_SOUND_FILE_BYTES`] bytes: a sound file only.
    TooLarge,
    /// The file ends inside a record.
    Truncated,
    /// A record's length breaks the bound, so nothing after it is read.
    BadLength,
    /// No sound at all.
    Empty,
    /// The record, counted from 0, fails its frame, its CRC-32 or its
    /// fields.
    Damaged(usize),
    /// The record is neither an OBJECT nor a DATA record: a sound file
    /// plays nothing by itself, and a channel's records are no sound.
    NotSound(usize),
    /// The record announces a live sound in a sound file, a stored one in
    /// a stream file, or a codec this build does not know.
    WrongKind(usize),
    /// The record's sound has no label, so no script could name it.
    NoLabel(usize),
    /// The record's sound has a label an earlier sound of the file has.
    LabelTwice(usize),
    /// The record's handle is an earlier sound's of the file.
    HandleTwice(usize),
    /// More than [`MAX_SOUNDS_PER_FILE`] sounds.
    TooManySounds,
    /// The record's sound names a bank no earlier OBJECT of the file is.
    BankMissing(usize),
    /// The DATA record is of no sound announced before it, or its blocks
    /// are not the next of that sound's, in order.
    OutOfPlace(usize),
    /// A sound of the file, by its handle, is not whole at the file's end.
    Incomplete(u8),
    /// The receiver would not hold the file's sounds: a store of the
    /// caller's size has no room for them, or it refused a block.
    Unplayable,
    /// A stream file's records hold fewer blocks than its OBJECT says.
    Short,
    /// A stream file has a record after its last block.
    Extra(usize),
}

/// One sound of a sound file, as [`check_sounds`] found it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found<'a> {
    /// Its handle in the file.
    pub handle: u8,
    /// Its generation in the file.
    pub generation: u16,
    /// Its codec.
    pub codec: Codec,
    /// Its label, as written.
    pub label: &'a [u8],
    /// Its samples; a bank's are its image's bytes.
    pub samples: u32,
    /// Its blocks.
    pub blocks: u16,
    /// The bytes its DATA records carry after their fixed fields.
    pub bytes: usize,
    /// A local sound (RULE-60).
    pub local: bool,
    /// The variant of its family it plays, as a page's rules and a local
    /// start number it ([`crate::store::Entry::variant`]): the value of
    /// [`crate::record::TAG_VARIANT`], 0 where the OBJECT carries no tag;
    /// for the synth6581 family its chip, 0 for synth6581 and 1 for
    /// synth8580. With [`Found::codec`] it names the sound's kind
    /// (`neoteletext-common/docs/script-api.md` section 3.5.3).
    pub variant: u8,
}

/// Checks `file` as a sound file, reading its records with the receiver's
/// own reader into a store of `arena`, the size of the store that will
/// hold them, and gives each sound to `found` in the file's order. Returns
/// the number of sounds.
///
/// # Errors
/// The first rule of a sound file the file breaks.
pub fn check_sounds<'a>(file: &'a [u8], arena: &mut [u8], found: &mut dyn FnMut(Found<'a>)) -> Result<usize, Refusal> {
    if file.len() > MAX_SOUND_FILE_BYTES {
        return Err(Refusal::TooLarge);
    }
    // Each sound, the blocks read of it so far and their bytes, in the
    // order announced.
    let mut sounds: [Option<(SoundId, u16, usize)>; MAX_SOUNDS_PER_FILE] = [None; MAX_SOUNDS_PER_FILE];
    let mut count = 0_usize;
    let mut reader = records(file);
    for (index, record) in reader.by_ref().enumerate() {
        match parse(record) {
            Ok(Record::Object(object)) => {
                let Some(codec) = object.codec else { return Err(Refusal::WrongKind(index)) };
                if object.samples == 0 && !codec.is_bank() {
                    return Err(Refusal::WrongKind(index));
                }
                let label = object.label.filter(|label| !label.is_empty()).ok_or(Refusal::NoLabel(index))?;
                let held = || sounds.iter().take(count).flatten();
                if held().any(|(sound, _, _)| sound.handle == object.handle) {
                    return Err(Refusal::HandleTwice(index));
                }
                if !object.banks().iter().all(|&bank| held().any(|(sound, _, _)| sound.handle == bank)) {
                    return Err(Refusal::BankMissing(index));
                }
                if labels(file, index).any(|earlier| earlier == label) {
                    return Err(Refusal::LabelTwice(index));
                }
                let slot = sounds.get_mut(count).ok_or(Refusal::TooManySounds)?;
                *slot = Some((SoundId { handle: object.handle, generation: object.generation }, 0, 0));
                count = count.saturating_add(1);
            }
            Ok(Record::Data(data)) => {
                let (sound, next, bytes) = sounds
                    .iter_mut()
                    .take(count)
                    .flatten()
                    .find(|(sound, _, _)| sound.handle == data.handle && sound.generation == data.generation)
                    .ok_or(Refusal::OutOfPlace(index))?;
                if data.first_block != *next {
                    return Err(Refusal::OutOfPlace(index));
                }
                let object = object_of(file, *sound).ok_or(Refusal::OutOfPlace(index))?;
                let blocks = blocks_in(&object, data.blocks).ok_or(Refusal::Damaged(index))?;
                *next =
                    next.checked_add(blocks).filter(|&next| next <= object.blocks).ok_or(Refusal::OutOfPlace(index))?;
                *bytes = bytes.saturating_add(data.blocks.len());
            }
            Ok(Record::Control(_) | Record::PageMusic(_)) => return Err(Refusal::NotSound(index)),
            Err(_) if split(record).is_ok_and(|(kind, _)| crate::record::is_channel_type(kind)) => {
                return Err(Refusal::NotSound(index));
            }
            Err(_) => return Err(Refusal::Damaged(index)),
        }
    }
    ended(reader.end())?;
    if count == 0 {
        return Err(Refusal::Empty);
    }
    // The receiver's own reading: what it stores is what a browser plays.
    let mut receiver = Receiver::<MAX_SOUNDS_PER_FILE, FILE_SLOTS>::new(arena);
    let mut sink = Silent;
    receiver.push_file(file, &mut sink);
    let statistics = receiver.statistics();
    if statistics.records_refused != 0
        || statistics.conflicts != 0
        || statistics.resource_limits != 0
        || statistics.unsupported != 0
    {
        return Err(Refusal::Unplayable);
    }
    for (sound, _, bytes) in sounds.iter().flatten() {
        let entry = receiver.store().entry(sound.handle).filter(|entry| entry.sound == *sound);
        let entry = entry.filter(|entry| entry.complete()).ok_or(Refusal::Incomplete(sound.handle))?;
        let object = object_of(file, *sound).ok_or(Refusal::Incomplete(sound.handle))?;
        found(Found {
            handle: sound.handle,
            generation: sound.generation,
            codec: entry.codec,
            label: object.label.unwrap_or_default(),
            samples: object.samples,
            blocks: object.blocks,
            bytes: *bytes,
            local: object.local,
            variant: entry.variant(),
        });
    }
    Ok(count)
}

/// The labels of the OBJECT records of `file` before record `before`.
fn labels(file: &[u8], before: usize) -> impl Iterator<Item = &[u8]> {
    records(file).take(before).filter_map(|record| match parse(record) {
        Ok(Record::Object(object)) => object.label,
        _ => None,
    })
}

/// The OBJECT of `sound` in `file`.
fn object_of(file: &[u8], sound: SoundId) -> Option<Object<'_>> {
    records(file).find_map(|record| match parse(record) {
        Ok(Record::Object(object)) if object.handle == sound.handle && object.generation == sound.generation => {
            Some(object)
        }
        _ => None,
    })
}

/// The whole blocks a DATA record's `blocks` hold of the sound `object`
/// announces: an event codec's are each length-prefixed (MIDI-42); every
/// other codec's are its block size, the sound's last perhaps shorter.
fn blocks_in(object: &Object<'_>, blocks: &[u8]) -> Option<u16> {
    let codec = object.codec?;
    if codec.is_event() {
        let (_, events) = crate::record::event_blocks(blocks)?;
        return u16::try_from(events.count()).ok();
    }
    let size = usize::from(object.block_bytes);
    u16::try_from(blocks.len().div_ceil(size)).ok().filter(|_| size > 0)
}

/// Why the records ended, as a refusal unless the file was whole.
fn ended(end: Option<End>) -> Result<(), Refusal> {
    match end {
        Some(End::Complete) => Ok(()),
        Some(End::BadLength) => Err(Refusal::BadLength),
        Some(End::Truncated) | None => Err(Refusal::Truncated),
    }
}

/// A sink that plays nothing: a sound file read for checking is never
/// played, and a local sound is one this reader holds (RULE-60).
struct Silent;

impl VoiceSink for Silent {
    fn define(&mut self, _: SoundId, _: SoundFormat) {}
    fn samples(&mut self, _: SoundId, _: u32, _: &[i16]) {}
    fn forget(&mut self, _: SoundId) {}
    fn stream(&mut self, _: u8, _: SoundId, _: u32) {}
    fn stream_samples(&mut self, _: u8, _: SoundId, _: &[i16]) {}
    fn end_stream(&mut self, _: u8, _: SoundId) {}
    fn start(&mut self, _: u8, _: Start) {}
    fn stop(&mut self, _: u8, _: u16) {}
    fn gain(&mut self, _: u8, _: u8, _: u16) {}
    fn plays_local(&self) -> bool {
        true
    }
}

/// A stream file's OBJECT, as [`Stream::read`] found it: everything a
/// reader needs to check and seek its records.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stream<'a> {
    /// Its handle in the file.
    pub handle: u8,
    /// Its generation in the file.
    pub generation: u16,
    /// Its label, as written.
    pub label: &'a [u8],
    /// The bytes of each Opus packet, one a block (decision E.124).
    pub packet_bytes: u16,
    /// The blocks the file holds after its OBJECT ([`crate::record::TAG_STREAM_BLOCKS`]).
    pub blocks: u32,
    /// The bytes of the OBJECT record, where the first DATA record starts.
    pub header_bytes: usize,
}

impl<'a> Stream<'a> {
    /// Reads a stream file's first record, `file` holding at least that
    /// record.
    ///
    /// # Errors
    /// [`Refusal::Truncated`] while `file` does not hold the whole record;
    /// otherwise the rule of a stream file's OBJECT it breaks.
    pub fn read(file: &'a [u8]) -> Result<Self, Refusal> {
        let mut reader = records(file);
        let Some(record) = reader.next() else {
            return Err(match reader.end() {
                Some(End::BadLength) => Refusal::BadLength,
                Some(End::Complete) => Refusal::Empty,
                Some(End::Truncated) | None => Refusal::Truncated,
            });
        };
        let object = match parse(record) {
            Ok(Record::Object(object)) => object,
            Ok(_) => return Err(Refusal::WrongKind(0)),
            Err(_) => return Err(Refusal::Damaged(0)),
        };
        let blocks = object.stream_blocks.ok_or(Refusal::WrongKind(0))?;
        let label = object.label.filter(|label| !label.is_empty()).ok_or(Refusal::NoLabel(0))?;
        Ok(Self {
            handle: object.handle,
            generation: object.generation,
            label,
            packet_bytes: object.block_bytes,
            blocks,
            header_bytes: record.len(),
        })
    }

    /// The blocks in each DATA record: as many as fit a record's body after
    /// DATA's fixed fields, the cut the publishing encoder makes.
    #[must_use]
    pub fn per_record(&self) -> u32 {
        let per = MAX_BODY.saturating_sub(DATA_FIXED).checked_div(usize::from(self.packet_bytes)).unwrap_or(0);
        u32::try_from(per).unwrap_or(0).max(1)
    }

    /// The bytes of every DATA record but perhaps the last.
    #[must_use]
    pub fn record_bytes(&self) -> usize {
        let blocks = usize::try_from(self.per_record()).unwrap_or(usize::MAX);
        RECORD_HEADER
            .saturating_add(DATA_FIXED)
            .saturating_add(blocks.saturating_mul(usize::from(self.packet_bytes)))
            .saturating_add(RECORD_CRC)
    }

    /// The DATA records the file holds.
    #[must_use]
    pub fn records(&self) -> u32 {
        self.blocks.div_ceil(self.per_record())
    }

    /// The DATA record, counted from 0, that holds block `block`, counted
    /// from 0.
    #[must_use]
    pub fn record_of(&self, block: u32) -> u32 {
        block.checked_div(self.per_record()).unwrap_or(0)
    }

    /// Where DATA record `index` starts in the file.
    #[must_use]
    pub fn record_offset(&self, index: u32) -> usize {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        self.header_bytes.saturating_add(index.saturating_mul(self.record_bytes()))
    }

    /// The blocks DATA record `index` holds: [`Stream::per_record`], or
    /// what remains for the last; 0 past it.
    #[must_use]
    pub fn blocks_in(&self, index: u32) -> u32 {
        let first = index.saturating_mul(self.per_record());
        self.blocks.saturating_sub(first).min(self.per_record())
    }

    /// Checks `record` as DATA record `index` of the file, and gives its
    /// packets, [`Stream::packet_bytes`] each, back to back.
    ///
    /// # Errors
    /// [`Refusal::Extra`] past the last record; [`Refusal::Damaged`] for a
    /// record that does not read or is not DATA; [`Refusal::OutOfPlace`]
    /// for one of another sound, numbered for another place or holding
    /// another number of blocks.
    pub fn data<'r>(&self, index: u32, record: &'r [u8]) -> Result<&'r [u8], Refusal> {
        let place = usize::try_from(index).unwrap_or(usize::MAX).saturating_add(1);
        let expected = self.blocks_in(index);
        if expected == 0 {
            return Err(Refusal::Extra(place));
        }
        let Ok(Record::Data(data)) = parse(record) else { return Err(Refusal::Damaged(place)) };
        let first = index.saturating_mul(self.per_record()).checked_rem(BLOCK_NUMBERS).unwrap_or(0);
        let length = usize::try_from(expected).unwrap_or(usize::MAX).saturating_mul(usize::from(self.packet_bytes));
        if data.handle != self.handle
            || data.generation != self.generation
            || u32::from(data.first_block) != first
            || data.blocks.len() != length
        {
            return Err(Refusal::OutOfPlace(place));
        }
        Ok(data.blocks)
    }
}

/// Checks a whole stream file, and gives its OBJECT.
///
/// # Errors
/// The first rule of a stream file the file breaks.
pub fn check_stream(file: &[u8]) -> Result<Stream<'_>, Refusal> {
    let stream = Stream::read(file)?;
    let mut reader = records(file);
    let mut index = 0_u32;
    for record in reader.by_ref().skip(1) {
        stream.data(index, record)?;
        index = index.saturating_add(1);
    }
    ended(reader.end())?;
    if index < stream.records() {
        return Err(Refusal::Short);
    }
    Ok(stream)
}
