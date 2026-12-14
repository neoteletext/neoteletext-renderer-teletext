//! The voice sink: what a port supplies to play sound (REQ-AUD-018). The
//! receiver tells it which sounds exist, gives it their samples as 16-bit
//! PCM, and starts, stops and ramps voices on numbered channels. The sink
//! mixes and plays; it decides nothing.

/// A sound as the sink knows it: its handle and generation. A newer
/// generation of a handle is a different sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct SoundId {
    /// The handle of the OBJECT record.
    pub handle: u8,
    /// Its generation.
    pub generation: u16,
}

/// A level of music (DEC-6924 as the owner ruled on 20 November 2026): a
/// live sound armed for the whole channel or for one of its magazines.
/// Page sounds are the third and most specific level and need no label,
/// being every sound that is neither. Where levels overlap the most
/// specific is heard alone: a page's sound in place of its magazine's
/// music, and a magazine's music in place of the channel's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Music {
    /// The channel's music: heard on every page of the channel.
    Channel,
    /// The music of this magazine, 1 to 8: heard on that magazine's pages.
    Magazine(u8),
}

/// A sound's shape: what the sink needs to hold its samples.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SoundFormat {
    /// Samples a second: one of [`crate::SAMPLE_RATES`].
    pub rate_hz: u32,
    /// Samples in the whole sound.
    pub samples: u32,
}

/// Starting a sound on a channel (REQ-AUD-011, REQ-AUD-015).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Start {
    /// The sound.
    pub sound: SoundId,
    /// 0 to 100 per cent.
    pub gain: u8,
    /// The ramp in and, for the sound it replaces, out; at least
    /// [`crate::MIN_FADE_MS`].
    pub fade_ms: u16,
    /// Repeat until stopped.
    pub looped: bool,
    /// While this sound plays, every other channel plays at this per cent of
    /// its gain: one of [`crate::DUCK_PERCENT`].
    pub duck_percent: u8,
    /// Wait for the channel's current sound to end instead of replacing it.
    /// A channel holds one such waiting sound; a newer one replaces it.
    pub after_current: bool,
    /// The level of music this sound is (REQ-6925 item 6), or `None` for a
    /// page's sound or a sound played once for the whole service. A host
    /// that plays several views of one service, as a browser's tabs are,
    /// tells a channel's and a magazine's music from the rest by it.
    pub music: Option<Music>,
}

/// One IMA ADPCM block given undecoded to a sink that decodes IMA ADPCM
/// itself, such as tellyboy's driver (REQ-AUD-018, DEC-2449). Its header
/// has been checked; its codes are as received.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImaBlock<'a> {
    /// The block: the WAVE IMA ADPCM header, then two codes a byte.
    pub bytes: &'a [u8],
    /// The samples of it the sound keeps: the final block's last code may
    /// be padding.
    pub samples: u32,
    /// Fade the first 5 ms in: the block before it has not arrived
    /// (REQ-AUD-013).
    pub fade_in: bool,
    /// Fade the last 5 ms out: the block after it has not arrived.
    pub fade_out: bool,
}

/// Starting a local sound on a channel (page-rules.md, RULE-60): what the
/// sink needs to make the family's instrument in its sound output stage.
/// The sound's banks came just before it, through
/// [`VoiceSink::local_bank`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LocalStart<'a> {
    /// The sound.
    pub sound: SoundId,
    /// The family: the code of its codec, 12 to 18, 20 or 21, or an
    /// effect's, 22 to 24 ([`crate::Codec::code`];
    /// `neoteletext-common/docs/audio/effects.md`), which has no banks and
    /// makes its samples from the audio channels numbered below `channel`.
    pub family: u8,
    /// The variant of the family the sound plays
    /// ([`crate::record::TAG_VARIANT`]): 0, or 1 for synth60 and synth52,
    /// 2 for synth51; for the synth6581 family its chip, 0 for synth6581
    /// and 1 for synth8580 ([`crate::record::synth6581_CHIP_8580`] read as
    /// a number).
    pub variant: u8,
    /// The family's option byte: synth8's key mode
    /// ([`crate::record::synth8_KEYS_WHOLE`],
    /// [`crate::record::synth8_KEYS_DUAL`] or
    /// [`crate::record::synth8_KEYS_SPLIT`]); the synth6581 family's clock,
    /// 0 for PAL and 1 for NTSC ([`crate::record::synth6581_CLOCK_NTSC`]
    /// read as a number, `synth6581-synth8580.md` S6581-39); 0 for every
    /// other family.
    pub option: u8,
    /// synth8's split point, a MIDI key ([`crate::record::TAG_synth8_KEYS`]'
    /// second byte); 0 for every other family.
    pub split: u8,
    /// 0 to 100 per cent.
    pub gain: u8,
    /// The ramp in and, for the sound it replaces, out; at least
    /// [`crate::MIN_FADE_MS`].
    pub fade_ms: u16,
    /// While this sound plays, every other channel plays at this per cent
    /// of its gain: one of [`crate::DUCK_PERCENT`].
    pub duck_percent: u8,
    /// The setup block: an event list (MIDI-23) with every event at tick 0,
    /// at most [`crate::MOST_EVENT_BLOCK_BYTES`] bytes, which the sink
    /// applies in order to the new instrument before any other message.
    pub setup: &'a [u8],
}

/// What a port supplies to play sound.
pub trait VoiceSink {
    /// How many channels the sink plays, at most [`crate::CHANNELS`]. The
    /// receiver plays the lowest-numbered channels and ignores the rest
    /// (REQ-AUD-016).
    fn channels(&self) -> u8 {
        crate::CHANNELS
    }

    /// A sound exists: the sink makes room for its samples, silent until
    /// they arrive.
    fn define(&mut self, sound: SoundId, format: SoundFormat);

    /// Samples of a sound, starting at sample `first`.
    fn samples(&mut self, sound: SoundId, first: u32, pcm: &[i16]);

    /// The sound is gone. A voice already playing it plays to its end; every
    /// stream of it, on any audio channel, ends as [`VoiceSink::end_stream`]
    /// ends one.
    fn forget(&mut self, sound: SoundId);

    /// A stream begins on audio channel `channel` (REQ-AUD-014; INT-33,
    /// INT-37): samples of `sound` that come in order through
    /// [`VoiceSink::stream_samples`], with no length known ahead, until
    /// [`VoiceSink::end_stream`] or [`VoiceSink::forget`]. A stream is named
    /// by its audio channel and its sound together, so one sound may stream
    /// on two audio channels at once, each its own playing; a stream begun
    /// under a name the sink still holds replaces the one before it. A live
    /// sound streams on each audio channel that plays it; each playing of a
    /// synthesizer's sound, stored or live, is a stream of its own, rendered
    /// as it plays. The sink buffers a stream's samples, at most two seconds
    /// of them ([`crate::STREAM_HELD_MS`]), starts its voice once enough
    /// are held, and follows the sender's clock.
    fn stream(&mut self, channel: u8, sound: SoundId, rate_hz: u32);

    /// The next samples of the stream of `sound` on audio channel `channel`,
    /// in order.
    fn stream_samples(&mut self, channel: u8, sound: SoundId, pcm: &[i16]);

    /// A cue mark (page-rules.md RULE-109; REQ-6614 item 3): the event
    /// reader of the synthesizer that renders the stream of `sound` on
    /// audio channel `channel` passed cue `number`, a MIDI data byte, which
    /// stands at sample `position` of the stream, counted from the
    /// stream's first sample at the stream's rate. It comes before the samples of the
    /// block that holds it, through [`VoiceSink::stream_samples`], so the
    /// position is at or past the samples the sink has been given.
    ///
    /// The receiver renders ahead of what is heard, so this is not the
    /// moment of the cue: a sink keeps the mark with the stream and reports
    /// the cue when the sample at `position` is heard
    /// (`neoteletext-audio-mix`'s `Mixer::stream_cue` and
    /// `Mixer::take_heard_cues`). A stream begun again under the same name
    /// counts from 0 again. Across a loop of a stored sound, which plays on
    /// in one stream (MIDI-105), the positions go on rising and each pass
    /// marks its cues again. No mark comes for a block played through as
    /// lost, for a stream fading out of a stop, or for a local sound, which
    /// has no timeline. The provided method ignores it.
    fn stream_cue(&mut self, _channel: u8, _sound: SoundId, _position: u64, _number: u8) {}

    /// The stream of `sound` on audio channel `channel` ends (INT-36): no
    /// more samples come. A voice playing it plays what it holds, then ends,
    /// and a sound waiting after it on the channel starts.
    fn end_stream(&mut self, channel: u8, sound: SoundId);

    /// Starts a sound on a channel, ramping out what the channel played.
    fn start(&mut self, channel: u8, start: Start);

    /// Ramps the channel to silence and stops it, dropping any sound waiting
    /// to follow.
    fn stop(&mut self, channel: u8, fade_ms: u16);

    /// Ramps the channel to a new gain.
    fn gain(&mut self, channel: u8, gain: u8, fade_ms: u16);

    /// The stream of `sound` on audio channel `channel` is from here on
    /// music of level `music`, or with `None` no music (REQ-6925 item 6):
    /// every sample given for that stream through
    /// [`VoiceSink::stream_samples`] or [`VoiceSink::ima_stream`] after
    /// this call carries that label, until the stream ends or is labelled
    /// again. It comes after [`VoiceSink::stream`] began the stream and
    /// before the first sample it labels; a stream never labelled is no
    /// music. The label says what the sender armed the sound for, not that
    /// the receiver's view shows that magazine now: a host that plays
    /// several views checks it against the view's own page. The provided
    /// method ignores it, as a sink with one view may.
    fn stream_music(&mut self, _channel: u8, _sound: SoundId, _music: Option<Music>) {}

    /// Whether the music of level `music`, armed on audio channel
    /// `channel`, is heard on the page now open (REQ-6926 item 6): `true`
    /// when its voice starts, `false` when it stops for any reason, a more
    /// specific level taking its place among them. It is told at each
    /// change, so that a host knows which level sounds. The provided method
    /// ignores it.
    fn music_heard(&mut self, _channel: u8, _music: Music, _heard: bool) {}

    /// The `concealed` report (REQ-AUD-013): block `block` of a sound, of
    /// `samples` samples, was given as silence, or concealed by its decoder,
    /// because it had not arrived when it was due. It is for diagnostics; a
    /// sink plays nothing differently for it, and may ignore it.
    fn concealed(&mut self, _sound: SoundId, _block: u16, _samples: u32) {}

    /// Where the voice on `channel` has got to in the stored sound it plays:
    /// the sample of that sound it plays next, as near as the sink knows to
    /// what is being heard (`design/audio.md` section 10.1; tellyboy's
    /// `tb_audio_voice_position`; DEC-2470). `None` when the sink does not
    /// know, the voice plays a live sound or nothing, or the sound has not
    /// started; the provided answer is `None`.
    ///
    /// When it answers, the receiver judges a stored sound's blocks late by
    /// it rather than by its own clock, so a sink's output latency, or a port
    /// that ticks late, does not report a block concealed that arrives
    /// before the voice reaches it (REQ-AUD-013); and an Opus sound's
    /// samples decoded after a gap the voice has already entered are faded
    /// in from where the voice is.
    fn position(&self, _channel: u8) -> Option<u32> {
        None
    }

    /// Whether the sink decodes IMA ADPCM itself (REQ-AUD-018, DEC-2449).
    /// When it does, an IMA ADPCM sound's blocks come to
    /// [`VoiceSink::ima_samples`] and [`VoiceSink::ima_stream`] undecoded,
    /// and never as samples. The provided answer is no.
    fn decodes_ima(&self) -> bool {
        false
    }

    /// A stored IMA ADPCM sound's block, starting at sample `first`, for a
    /// sink that decodes it itself, fading either edge as the block says.
    fn ima_samples(&mut self, _sound: SoundId, _first: u32, _block: ImaBlock<'_>) {}

    /// A live IMA ADPCM sound's next block, in order, for the stream of it
    /// on audio channel `channel` (INT-37), for a sink that decodes it
    /// itself. Nothing of it is held back: before a block given as silence,
    /// which comes through [`VoiceSink::stream_samples`] after a
    /// [`VoiceSink::concealed`] report, the sink fades out the last 5 ms it
    /// holds (REQ-AUD-013).
    fn ima_stream(&mut self, _channel: u8, _sound: SoundId, _block: ImaBlock<'_>) {}

    /// Whether the sink plays local sounds (page-rules.md, RULE-60): it has
    /// a sound output stage that holds a family's instrument and renders it
    /// as it mixes. Where it does not, the receiver ignores a local sound's
    /// OBJECT, as it ignores a codec it does not have. The provided answer
    /// is no.
    fn plays_local(&self) -> bool {
        false
    }

    /// One bank of the local sound about to start on audio channel
    /// `channel` (RULE-60): bank index `index`, 0 to
    /// [`crate::MOST_BANKS`] − 1, and its whole image, at most
    /// [`crate::MOST_BANK_BYTES`] bytes, which the sink copies. The banks
    /// of a start come in index order, each before
    /// [`VoiceSink::local`], which starts the instrument with the banks
    /// given for that channel and sound since the last start.
    fn local_bank(&mut self, _channel: u8, _sound: SoundId, _index: u8, _image: &[u8]) {}

    /// Starts a local sound on audio channel `channel`, ramping out what
    /// the channel played (RULE-60): the sink makes the family's
    /// instrument, starts it with the banks given, applies the setup, and
    /// from then on gives it the MIDI messages the page's rules send to the
    /// channel. No stream begins and no samples come from the receiver.
    /// [`VoiceSink::stop`] and [`VoiceSink::gain`] act on the channel as on
    /// any sound; a stop releases every note and ends the instrument, and
    /// the receiver stops the channel when the sound's page is no longer
    /// open.
    fn local(&mut self, _channel: u8, _start: LocalStart<'_>) {}

    /// One bank of the further device `device`, from 1, about to start on
    /// audio channel `channel` beside the channel's own local sound
    /// (`script-api.md` section 3.5.2, gap M6;
    /// `Receiver::start_device`): as [`VoiceSink::local_bank`], for that
    /// device.
    fn local_device_bank(&mut self, _channel: u8, _device: u16, _index: u8, _image: &[u8]) {}

    /// Starts the further device `device`, from 1, on audio channel
    /// `channel` (`script-api.md` section 3.5.2, gap M6): the sink makes the
    /// family's instrument or effect as for [`VoiceSink::local`], with the
    /// banks given for that device since its last start, and sums it into
    /// the channel's strip beside whatever the channel plays, so that the
    /// channel's gain, fade and ducking act on the sum and an effect on a
    /// higher channel hears them as one source. It replaces only a device of
    /// the same number on the channel. [`VoiceSink::stop`] and a play act on
    /// the channel's own sound; a further device ends by
    /// [`VoiceSink::end_local_device`].
    fn local_device(&mut self, _channel: u8, _device: u16, _start: LocalStart<'_>) {}

    /// Ends the further device `device` on audio channel `channel`: its
    /// notes are released, it fades out over `fade_ms` and leaves the
    /// channel's strip (RULE-60's end of a local sound, for that device).
    fn end_local_device(&mut self, _channel: u8, _device: u16, _fade_ms: u16) {}
}
