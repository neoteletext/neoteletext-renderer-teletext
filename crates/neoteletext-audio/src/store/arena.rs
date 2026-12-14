//! The arena: defining a sound in the space the port gave, evicting the
//! oldest sounds nothing needs to make room (REQ-AUD-009).

use super::{Defined, Entry, Store};
use crate::port::SoundId;
use crate::record::Object;

impl<const OBJECTS: usize> Store<'_, OBJECTS> {
    /// Adds or refreshes a sound's definition. `busy` says whether the
    /// receiver still needs a sound, which protects it from eviction.
    pub fn define(&mut self, object: &Object<'_>, busy: &dyn Fn(SoundId) -> bool) -> Defined<OBJECTS> {
        let Some(codec) = object.codec else { return Defined::Ignored };
        let live = object.samples == 0;
        let sound = SoundId { handle: object.handle, generation: object.generation };
        let fresh = Entry {
            sound,
            id: object.id,
            codec,
            rate_hz: object.rate_hz,
            block_bytes: object.block_bytes,
            samples: object.samples,
            blocks: if live { crate::LIVE_RING_BLOCKS } else { object.blocks },
            setting: object.chip.or(object.variant).or(object.family).unwrap_or(0),
            // S8-18: without the tag, the whole keyboard and key 60.
            keys: object.keys.unwrap_or([crate::record::synth8_KEYS_WHOLE, crate::record::synth8_SPLIT_DEFAULT]),
            banks: object.banks,
            bank_count: object.bank_count,
            total: object.total.unwrap_or(0),
            local: object.local,
            received: 0,
            conflict: false,
            at_sink: false,
            streams: 0,
            live,
            newest: None,
            next: 0,
            arrived_ms: 0,
            edge: super::LiveEdge::Joined,
            last: None,
            offset: 0,
            stamp: 0,
        };
        let mut replaced = None;
        let mut leaving = [false; OBJECTS];
        if let Some(index) =
            self.entries.iter().position(|entry| entry.is_some_and(|entry| entry.sound.handle == object.handle))
        {
            let existing = self.entries.get(index).copied().flatten();
            if let Some(existing) = existing {
                if existing.sound.generation == object.generation {
                    let same = existing.id == fresh.id
                        && existing.codec == fresh.codec
                        && existing.rate_hz == fresh.rate_hz
                        && existing.block_bytes == fresh.block_bytes
                        && existing.samples == fresh.samples
                        && existing.setting == fresh.setting
                        && existing.keys == fresh.keys
                        && existing.banks() == fresh.banks()
                        && existing.total == fresh.total
                        && existing.local == fresh.local;
                    return if same { Defined::Repeat } else { Defined::Conflict };
                }
                if !crate::serial_newer(object.generation, existing.sound.generation) {
                    return Defined::Conflict;
                }
                replaced = Some(existing);
                if let Some(flag) = leaving.get_mut(index) {
                    *flag = true;
                }
            }
        }
        // Nothing leaves until the sound is known to fit: a sound refused
        // costs neither an older generation nor anything evicted (DEC-2113).
        let Some(offset) = self.make_space(fresh.size(), busy, &mut leaving) else { return Defined::ResourceLimit };
        let mut evicted = [None; OBJECTS];
        for ((place, &leaves), out) in self.entries.iter_mut().zip(&leaving).zip(&mut evicted) {
            if leaves {
                let gone = place.take().filter(|entry| entry.at_sink).map(|entry| entry.sound);
                *out = gone.filter(|&sound| replaced.is_none_or(|old: Entry| old.sound != sound));
            }
        }
        let Some(slot) = self.entries.iter().position(Option::is_none) else { return Defined::ResourceLimit };
        self.clock = self.clock.wrapping_add(1);
        let entry = Entry { offset, stamp: self.clock, ..fresh };
        // A clear bitmap: no block received.
        let bitmap = entry.bitmap_at();
        if let Some(bits) = self.arena.get_mut(bitmap..bitmap.saturating_add(entry.bitmap_bytes())) {
            bits.fill(0);
        }
        // A stored event sound knows no block's offset but the first's
        // (MIDI-43): the bytes of an unknown offset are all ones.
        let offsets = entry.offsets_at();
        if let Some(table) = self.arena.get_mut(offsets..offsets.saturating_add(entry.offsets_bytes())) {
            table.fill(u8::MAX);
        }
        if entry.offsets_bytes() > 0 {
            self.set_event_offset(&entry, 0, 0);
        }
        if let Some(place) = self.entries.get_mut(slot) {
            *place = Some(entry);
        }
        Defined::New { replaced, evicted }
    }

    /// Finds a free entry and `size` free bytes, marking in `leaving` the
    /// oldest sounds nothing needs until they are found. Returns the bytes'
    /// offset, or `None` when every sound left is needed. The entries
    /// themselves are not touched.
    fn make_space(&self, size: usize, busy: &dyn Fn(SoundId) -> bool, leaving: &mut [bool; OBJECTS]) -> Option<usize> {
        loop {
            let entry_free = self.entries.iter().zip(leaving.iter()).any(|(entry, &leaves)| entry.is_none() || leaves);
            if entry_free && let Some(offset) = self.find_space(size, leaving) {
                return Some(offset);
            }
            // Evict the oldest sound nothing needs.
            let victim = self
                .entries
                .iter()
                .zip(leaving.iter())
                .enumerate()
                .filter(|&(_, (_, &leaves))| !leaves)
                .filter_map(|(index, (entry, _))| {
                    entry.filter(|entry| !busy(entry.sound)).map(|entry| (index, entry.stamp))
                })
                .min_by_key(|&(_, stamp)| stamp)
                .map(|(index, _)| index)?;
            *leaving.get_mut(victim)? = true;
        }
    }

    /// First fit: the lowest offset where `size` bytes are free.
    fn find_space(&self, size: usize, leaving: &[bool; OBJECTS]) -> Option<usize> {
        let mut taken: [(usize, usize); OBJECTS] = [(0, 0); OBJECTS];
        let mut count = 0;
        let staying = self.entries.iter().zip(leaving).filter(|&(_, &leaves)| !leaves);
        for entry in staying.filter_map(|(entry, _)| entry.as_ref()) {
            if let Some(place) = taken.get_mut(count) {
                *place = (entry.offset, entry.offset.saturating_add(entry.size()));
                count = count.saturating_add(1);
            }
        }
        let taken = taken.get_mut(..count)?;
        // An insertion sort, not the library's: its sort keeps a panic path
        // for an inconsistent order, which the linked receiver must not hold
        // (REQ-GEN-019). The store holds few sounds, and this runs only when
        // one is defined.
        for sorted in 1..taken.len() {
            let mut at = sorted;
            while let Some(before) = at.checked_sub(1)
                && taken.get(before) > taken.get(at)
            {
                taken.swap(before, at);
                at = before;
            }
        }
        let mut start = 0;
        for &(from, to) in taken.iter() {
            if from.saturating_sub(start) >= size {
                return Some(start);
            }
            start = start.max(to);
        }
        (self.arena.len().saturating_sub(start) >= size).then_some(start)
    }
}
