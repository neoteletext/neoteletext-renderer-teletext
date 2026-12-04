//! The end of a live sound (neoteletext-common's DEC-7649 item 2): a port
//! that streams a file as a live sound knows where it ends, which the
//! audio profile cannot say, since a live sound has no length and a sender
//! simply stops. Told the last block, the receiver plays every block to it,
//! then ends each stream of it at the sink, which plays out what it holds
//! and ends its voice exactly there, rather than fading it out two seconds
//! later as a stalled sound ([`crate::LIVE_STALL_MS`]).

use super::music::music_changed;
use super::play::Heard;
use super::{Receiver, stream_bits};
use crate::CHANNELS;
use crate::port::{SoundId, VoiceSink};

impl<const OBJECTS: usize, const SLOTS: usize> Receiver<'_, OBJECTS, SLOTS> {
    /// The live sound `sound` ends at block `last_block` (DEC-7649 item 2).
    /// Every block up to it is played, a block before it still missing once
    /// it has come being concealed, as a lost one is (REQ-AUD-013), and
    /// none after it. Once the last is given to the sink, each stream of
    /// the sound ends ([`VoiceSink::end_stream`]): the sink plays what it
    /// holds and ends the voice, starting a sound that waits after it. The
    /// channels that played it are then free, its decoder is freed, and it
    /// does not play again: a port plays it again as a new generation, as a
    /// live sound joined late is.
    ///
    /// Returns whether the receiver holds that live sound. A live sound of
    /// an event codec, whose playing is a synthesizer's stream rendered as
    /// it plays, is not ended here, and is answered `false`.
    pub fn end_live(&mut self, sound: SoundId, last_block: u16, sink: &mut dyn VoiceSink) -> bool {
        let Some(entry) = self.store.entries().find(|entry| entry.sound == sound && entry.live).copied() else {
            return false;
        };
        if entry.codec.is_event() {
            return false;
        }
        self.store.set_live_last(sound, last_block);
        if entry.at_sink {
            // Sends what the end lets go (a block still missing before the
            // last is concealed now), then ends the streams.
            self.send_live(sound, sink);
        }
        true
    }

    /// Ends each stream of the live sound `sound` once its last block has
    /// been given to the sink (`Receiver::end_live`).
    pub(super) fn finish_live(&mut self, sound: SoundId, sink: &mut dyn VoiceSink) {
        let Some(entry) = self.store.entries().find(|entry| entry.sound == sound && entry.live).copied() else {
            return;
        };
        if !entry.at_sink || !entry.past_last(entry.next) {
            return;
        }
        for channel in (0..CHANNELS).filter(|&channel| stream_bits(entry.streams, channel)) {
            sink.end_stream(channel, sound);
        }
        // Nothing of it is at the sink any longer, so it neither stalls nor
        // is sent again.
        self.store.set_at_sink(sound, false);
        #[cfg(feature = "opus")]
        self.opus.release(sound);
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
                if let Some(heard) = self.heard.get_mut(usize::from(index)) {
                    *heard = Heard::Idle;
                }
                self.end_progress(index);
                music_changed(index, was, None, sink);
            }
        }
        self.unlabel(sound);
    }
}
