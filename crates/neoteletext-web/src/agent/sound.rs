//! A channel's sound files (neoteletext-common's DEC-7649 items 1 and 5):
//! each loaded by its file name from the channel's own folder, as a script
//! asked for by name is ([`super::script`]).
//!
//! A port asks for one with [`Input::FetchSound`](super::Input::FetchSound),
//! naming it by the load its script made. It is one `GET` of the file of
//! that name directly in the channel's folder, after any script waiting,
//! and is answered with the file's bytes unread
//! ([`Event::Sound`](super::Event::Sound)), for the decoder to check with
//! the audio profile's own readers. Every rule on where a sound file may
//! come from and what its answer must be is one function of
//! [`crate::sounds`], asked here.

use neoteletext_core::types::SoundName;

use super::{Event, Exchange, Failure, Method, Purpose, Sink, UserAgent, event};
use crate::consts::STATUS_OK;
use crate::http::ResponseHead;
use crate::port::RandomSource;
use crate::scripts;
use crate::sounds;
use crate::url::Url;

/// Sound files that may wait for the fetch connection at once: the loads a
/// script may have in flight (the design of DEC-7649, section 3.4,
/// `MAX_SOUND_LOADS_IN_FLIGHT`, a first value to be measured). The decoder
/// and the core count loads before they reach the agent; this bounds what
/// the agent holds whatever they send.
pub(super) const SOUND_QUEUE: usize = 2;

/// A sound file to fetch, and the load it is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct SoundWanted {
    /// The load, as the port named it: the agent only gives it back.
    pub(super) load: u16,
    pub(super) name: SoundName,
}

/// The sound files waiting for the fetch connection.
#[derive(Clone, Copy, Debug)]
pub(super) struct SoundState {
    waiting: [Option<SoundWanted>; SOUND_QUEUE],
}

impl SoundState {
    pub(super) const fn new() -> Self {
        Self { waiting: [None; SOUND_QUEUE] }
    }
}

impl<R: RandomSource> UserAgent<'_, R> {
    /// Forgets the sound files of the channel that was open, as its
    /// scripts are forgotten: a load waiting was its channel's, and is
    /// never fetched from another channel's folder. The script that asked
    /// for it ended with its channel.
    pub(super) fn forget_sounds(&mut self) {
        self.sounds = SoundState::new();
    }

    /// A port asks for a sound file by the name a script gave (DEC-7649
    /// item 1): a sound file's name by the one rule, never an address,
    /// fetched from the open channel's folder. A channel that runs no
    /// script loads none: a live one (DEC-7282 item 10) and a snapshot.
    pub(super) fn request_sound(&mut self, load: u16, name: &str, sink: &mut Sink<'_>) {
        let failed = |failure| Event::SoundFailed { load, name, failure };
        let Some(sound) = SoundName::parse(name.as_bytes()) else {
            event(sink, failed(Failure::SoundName));
            return;
        };
        let runs = self.descriptor.as_ref().is_some_and(|d| scripts::channel_may_run_scripts(d.push().is_some()));
        if self.channel.is_none() || !runs || self.config.snapshot.is_some() {
            event(sink, failed(Failure::NoService));
            return;
        }
        let wanted = SoundWanted { load, name: sound };
        match self.sounds.waiting.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => *slot = Some(wanted),
            None => Self::sound_failed(wanted, Failure::QueueFull, sink),
        }
    }

    pub(super) fn sound_failed(wanted: SoundWanted, failure: Failure, sink: &mut Sink<'_>) {
        event(sink, Event::SoundFailed { load: wanted.load, name: wanted.name.as_str(), failure });
    }

    /// The next sound file waiting, as a request: its address is made by
    /// the one function that makes a sound file's (`sounds::sound_url`).
    /// `None` when none waits; one whose address fails is reported and the
    /// next taken.
    pub(super) fn sound_request(&mut self, sink: &mut Sink<'_>) -> Option<(Purpose, Url, Method)> {
        loop {
            let wanted = self.sounds.waiting.first_mut()?.take()?;
            self.sounds.waiting.rotate_left(1);
            let Some(folder) = self.channel else {
                Self::sound_failed(wanted, Failure::NoService, sink);
                continue;
            };
            match sounds::sound_url(&folder, wanted.name) {
                Ok(url) => return Some((Purpose::Sound(wanted), url, Method::Get)),
                Err(error) => Self::sound_failed(wanted, Failure::Address(error), sink),
            }
        }
    }

    /// Whether a sound file's request may be redirected to `next`
    /// (`sounds::may_load`): asked for every sound file, whatever the
    /// configuration says of redirects.
    pub(super) fn sound_may_load(&self, wanted: SoundWanted, next: &Url) -> bool {
        self.channel.is_some_and(|folder| sounds::may_load(&folder, wanted.name, next))
    }

    /// A sound file's answer is complete and was not a redirect.
    pub(super) fn complete_sound(
        &self,
        exchange: &Exchange,
        head: &ResponseHead,
        wanted: SoundWanted,
        sink: &mut Sink<'_>,
    ) {
        // The answer's own address is held to the rule again: nothing but
        // the file of this name in the channel's folder is a sound file.
        if !self.sound_may_load(wanted, &exchange.url) {
            Self::sound_failed(wanted, Failure::SoundOutsideChannel, sink);
        } else if head.status != STATUS_OK {
            Self::sound_failed(wanted, Failure::Status(head.status), sink);
        } else if !sounds::media_accepted(head.media) {
            Self::sound_failed(wanted, Failure::MediaType(head.media), sink);
        } else {
            let bytes = self.buffers.body.get(..self.fetch.body_len).unwrap_or(&[]);
            event(sink, Event::Sound { load: wanted.load, name: wanted.name.as_str(), bytes });
        }
    }
}
