//! Handles reserved for the port's own sounds (neoteletext-common's
//! DEC-7649 item 5): a browser's decoder loads a JavaScript page's sound
//! files and streams into the same receiver as every other sound, under
//! handles of its own. Reserving them keeps the two apart: no page file,
//! bundle, broadcast packet or push message can define, fill or play a
//! reserved handle, and the port's own records can touch nothing else.

use core::ops::RangeInclusive;

use super::Receiver;
use super::music::music_changed;
use crate::CHANNELS;
use crate::port::{SoundId, VoiceSink};
use crate::record::{Operation, Record};

/// Whose records a receiver reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Carriage {
    /// A sender's, by any carriage (REQ-AUD-007, REQ-AUD-008): broadcast
    /// packets, a push connection's messages, a file.
    Sender,
    /// The port's own, among the handles it reserved
    /// ([`Receiver::push_reserved_record`]).
    Port,
}

impl<const OBJECTS: usize, const SLOTS: usize> Receiver<'_, OBJECTS, SLOTS> {
    /// Reserves `handles` for the port's own sounds, in place of any range
    /// reserved before; `None`, or an empty range, reserves none (DEC-7649
    /// item 5).
    /// From now on a record of any carriage but
    /// [`Receiver::push_reserved_record`] that defines or fills a reserved
    /// handle, names a reserved bank, or plays a reserved handle is refused
    /// and counted ([`super::Statistics::reserved_refused`]); and a sender's
    /// sound never evicts one of the port's own from the store. A sound a
    /// sender had already put under a handle now reserved is forgotten, and
    /// a channel playing it is stopped, so that a reserved handle only ever
    /// holds what the port put there. A page's rule
    /// ([`Receiver::rule_command`]) may still play any handle: the port
    /// plays its own sounds that way.
    pub fn reserve(&mut self, handles: Option<RangeInclusive<u8>>, sink: &mut dyn VoiceSink) {
        self.reserved = handles.filter(|range| !range.is_empty());
        let mut held = [None; OBJECTS];
        for (slot, entry) in held.iter_mut().zip(self.store.entries()) {
            if self.is_reserved(entry.sound.handle) {
                *slot = Some(entry.sound);
            }
        }
        for sound in held.into_iter().flatten() {
            self.drop_sound(sound, sink);
        }
    }

    /// The handles reserved for the port's own sounds; `None` while none
    /// are.
    #[must_use]
    pub fn reserved(&self) -> Option<RangeInclusive<u8>> {
        self.reserved.clone()
    }

    /// Whether `handle` is reserved for the port's own sounds.
    pub(super) fn is_reserved(&self, handle: u8) -> bool {
        self.reserved.as_ref().is_some_and(|range| range.contains(&handle))
    }

    /// Whether `record`, read whole, may be acted on as one of `carriage`.
    pub(super) fn admits(&self, record: &Record<'_>, carriage: Carriage) -> bool {
        let reserved = |handle: u8| self.is_reserved(handle);
        match (record, carriage) {
            (Record::Object(object), Carriage::Sender) => {
                !reserved(object.handle) && !object.banks().iter().any(|&bank| reserved(bank))
            }
            (Record::Object(object), Carriage::Port) => {
                reserved(object.handle) && object.banks().iter().all(|&bank| reserved(bank))
            }
            (Record::Data(data), Carriage::Sender) => !reserved(data.handle),
            (Record::Data(data), Carriage::Port) => reserved(data.handle),
            // A stop or a gain names a channel, never a sound, so only a play
            // can reach a reserved handle.
            (Record::Control(control), Carriage::Sender) => {
                !(control.operation == Operation::Play && reserved(control.handle))
            }
            // The port plays its own sounds with a rule's command, which no
            // sender's sequence orders; a page's music switches are the
            // sender's.
            (Record::Control(_) | Record::PageMusic(_), Carriage::Port) => false,
            (Record::PageMusic(_), Carriage::Sender) => true,
        }
    }

    /// Forgets `sound` from the store and the sink, and stops every channel
    /// that plays it: what a channel had armed or waiting for it is given
    /// up.
    fn drop_sound(&mut self, sound: SoundId, sink: &mut dyn VoiceSink) {
        for index in 0..CHANNELS {
            let Some(channel) = self.channels.get_mut(usize::from(index)) else { continue };
            if channel.armed.is_some_and(|play| play.sound == sound) {
                channel.armed = None;
            }
            if channel.waiting.is_some_and(|play| play.sound == sound) {
                channel.waiting = None;
            }
            if channel.playing.is_some_and(|play| play.sound == sound) {
                let was = channel.playing.take();
                channel.playing_page = None;
                sink.stop(index, crate::MIN_FADE_MS);
                self.stop_streams(index, crate::MIN_FADE_MS, sink);
                self.end_progress(index);
                self.end_local(index);
                music_changed(index, was, None, sink);
            }
        }
        if self.store.remove(sound.handle).is_some_and(|entry| entry.at_sink) {
            sink.forget(sound);
        }
        self.unlabel(sound);
        #[cfg(feature = "opus")]
        self.opus.release(sound);
        #[cfg(any(
            feature = "synth6581",
            feature = "synth7",
            feature = "synth106",
            feature = "synthd",
            feature = "synth53",
            feature = "synth8",
            feature = "synth80",
            feature = "synth303",
            feature = "synth808"
        ))]
        self.instruments.release(sound);
    }
}
