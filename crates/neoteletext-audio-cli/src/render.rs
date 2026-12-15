//! Rendering: a Standard MIDI File through an instrument, and a recording
//! through an effect, to samples.

use std::io;

use neoteletext_audio_devices::effects::interface::{self as effect_interface, Kind};
use neoteletext_audio_devices::effects::{AnyEffect, CHANNELS, Family, PULLED_BLOCK_SAMPLES};
use neoteletext_audio_devices::midi::{Banks, ChannelMessage, MOST_SYSTEM_EXCLUSIVE_BYTES, Message, Outcome};

use crate::SAMPLE_RATE;
use crate::devices::{Ready, StartMessage};
use crate::smf::{Clock, Kind as EventKind, Smf};

/// Samples rendered at once between events: a tenth of a second, so that a
/// long gap between events costs a buffer of this, not of the gap.
const RENDER_BLOCK_SAMPLES: usize = SAMPLE_RATE as usize / 10;

/// The most samples one render makes: an hour.
///
/// Source: own choice, a bound on work and output. A MIDI file's ticks may
/// name a time days long in a few bytes; a render that long is a fault,
/// not music, and is refused before it starts.
pub const MOST_RENDER_SAMPLES: u64 = SAMPLE_RATE as u64 * 60 * 60;

/// What a render did, for its report.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Report {
    /// Samples written.
    pub samples: u64,
    /// Messages the instrument applied.
    pub applied: u64,
    /// Messages it passed over: not its own, or meaning nothing to it.
    pub passed_over: u64,
    /// Patches it refused, its start's included.
    pub refused: u64,
}

impl Report {
    fn count(&mut self, outcome: Outcome) {
        let counter = match outcome {
            Outcome::Applied => &mut self.applied,
            Outcome::PassedOver => &mut self.passed_over,
            Outcome::PatchRefused => &mut self.refused,
        };
        *counter = counter.saturating_add(1);
    }
}

/// Why a render did not finish.
#[derive(Debug)]
pub enum RenderError {
    /// Writing the samples failed.
    Io(io::Error),
    /// The render would be longer than [`MOST_RENDER_SAMPLES`]: its length.
    TooLong(u64),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(out, "{error}"),
            Self::TooLong(samples) => write!(
                out,
                "the render would be {} seconds long, more than the {} allowed",
                samples.checked_div(u64::from(SAMPLE_RATE)).unwrap_or(0),
                MOST_RENDER_SAMPLES.checked_div(u64::from(SAMPLE_RATE)).unwrap_or(0)
            ),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<io::Error> for RenderError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Gives the instrument samples up to `until`, from `done`, in blocks.
fn render_to(
    ready: &mut Ready,
    buffer: &mut [i16],
    done: &mut u64,
    until: u64,
    write: &mut impl FnMut(&[i16]) -> io::Result<()>,
) -> io::Result<()> {
    while *done < until {
        let count = usize::try_from(until.saturating_sub(*done)).unwrap_or(usize::MAX).min(buffer.len());
        let Some(block) = buffer.get_mut(..count) else { break };
        ready.instrument.render(block);
        write(block)?;
        *done = done.saturating_add(count as u64);
    }
    Ok(())
}

/// Plays `smf` on the instrument of `ready` and hands each block of
/// samples to `write`: from the start, its banks and its start messages,
/// every event at its sample, and then `tail` samples after the file's end.
///
/// # Errors
/// [`RenderError::TooLong`] before anything is rendered, and `write`'s
/// errors.
pub fn render_midi(
    ready: &mut Ready,
    smf: &Smf,
    tail: u64,
    mut write: impl FnMut(&[i16]) -> io::Result<()>,
) -> Result<Report, RenderError> {
    // The length first: the end's sample at the tempo changes before it.
    let mut clock = Clock::new(smf.division, SAMPLE_RATE);
    for event in &smf.events {
        if let EventKind::Tempo(tempo) = event.kind {
            clock.set_tempo(event.tick, tempo);
        }
    }
    let length = clock.sample(smf.end).saturating_add(tail);
    if length > MOST_RENDER_SAMPLES {
        return Err(RenderError::TooLong(length));
    }

    let mut report = Report::default();
    let images = std::mem::take(&mut ready.images);
    let views: Vec<&[u8]> = images.iter().map(Vec::as_slice).collect();
    let banks = Banks::new(&views);
    report.count(ready.instrument.start(&banks));
    for message in std::mem::take(&mut ready.start) {
        let outcome = match &message {
            StartMessage::Channel(message) => ready.instrument.midi(&Message::Channel(*message), &banks),
            StartMessage::SystemExclusive(bytes) => ready.instrument.midi(&Message::SystemExclusive(bytes), &banks),
        };
        report.count(outcome);
    }

    let mut clock = Clock::new(smf.division, SAMPLE_RATE);
    let mut buffer = vec![0_i16; RENDER_BLOCK_SAMPLES];
    let mut done: u64 = 0;
    for event in &smf.events {
        let at = clock.sample(event.tick).min(length);
        render_to(ready, &mut buffer, &mut done, at, &mut write)?;
        match &event.kind {
            EventKind::Tempo(tempo) => clock.set_tempo(event.tick, *tempo),
            &EventKind::Channel { status, data1, data2 } => {
                let message = Message::Channel(ChannelMessage { status, data1, data2 });
                report.count(ready.instrument.midi(&message, &banks));
            }
            EventKind::SystemExclusive(bytes) => {
                // A message longer than any device's is no device's.
                let outcome = if bytes.len() > MOST_SYSTEM_EXCLUSIVE_BYTES {
                    Outcome::PassedOver
                } else {
                    ready.instrument.midi(&Message::SystemExclusive(bytes), &banks)
                };
                report.count(outcome);
            }
        }
    }
    render_to(ready, &mut buffer, &mut done, length, &mut write)?;
    report.samples = done;
    Ok(report)
}

/// The input of an effect the recording is played into.
const SOURCE_INPUT: usize = 0;

/// Plays a recording through effect `kind`: the recording is input 1, and
/// is heard beside the effect's return as on a mixing desk's send, unless
/// the effect's take mask takes it (setting `take`, bit 0), when the
/// effect's own mix decides dry and wet. The effect hears each block of
/// the recording one pulled block late, as a player that mixes the
/// effect with its inputs gives it them.
///
/// `read` fills a block of the recording and answers how many samples, 0
/// at its end; `settings` are the effect's, by number, given at its start.
///
/// # Errors
/// [`RenderError::TooLong`], and `read`'s and `write`'s errors.
pub fn render_effect(
    kind: Kind,
    settings: &[(u16, i32)],
    tail: u64,
    mut read: impl FnMut(&mut [i16]) -> io::Result<usize>,
    mut write: impl FnMut(&[i16]) -> io::Result<()>,
) -> Result<Report, RenderError> {
    let mut setup = Vec::new();
    for &(number, value) in settings {
        let (messages, count) = effect_interface::set_messages(kind, number, value)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a setting the effect does not take"))?;
        setup.extend(messages.into_iter().take(count));
    }
    let family = family_of(kind);
    let storage = family.storage(&setup);
    let mut effect = AnyEffect::new(family, &setup, vec![0_i16; storage.cells], vec![0_i32; storage.words])
        .ok_or_else(|| io::Error::other("the effect refused the storage it asked for"))?;
    let mut report = Report::default();
    for message in &setup {
        report.count(effect.midi(&Message::Channel(*message)));
    }

    let mut heard: Vec<i16> = Vec::new();
    let mut played = [0_i16; PULLED_BLOCK_SAMPLES];
    let mut wet = [0_i16; PULLED_BLOCK_SAMPLES];
    let mut mixed = [0_i16; PULLED_BLOCK_SAMPLES];
    let mut tail_left = tail;
    let mut done: u64 = 0;
    loop {
        let mut count = read(&mut played)?;
        if count < PULLED_BLOCK_SAMPLES {
            // The recording ends here; the tail follows it in silence.
            let silence =
                usize::try_from(tail_left).unwrap_or(usize::MAX).min(PULLED_BLOCK_SAMPLES.saturating_sub(count));
            for sample in played.iter_mut().skip(count).take(silence) {
                *sample = 0;
            }
            count = count.saturating_add(silence);
            tail_left = tail_left.saturating_sub(silence as u64);
        }
        if count == 0 {
            break;
        }
        done = done.saturating_add(count as u64);
        if done > MOST_RENDER_SAMPLES {
            return Err(RenderError::TooLong(done));
        }
        let mut taps: [&[i16]; CHANNELS] = [&[]; CHANNELS];
        if let Some(tap) = taps.get_mut(SOURCE_INPUT) {
            *tap = &heard;
        }
        let (Some(wet), Some(played), Some(mixed)) =
            (wet.get_mut(..count), played.get(..count), mixed.get_mut(..count))
        else {
            break;
        };
        effect.render(&taps, wet);
        let direct = (effect.take() >> SOURCE_INPUT) & 1 == 0;
        for ((out, &dry), &wet) in mixed.iter_mut().zip(played).zip(wet.iter()) {
            let dry = if direct { i32::from(dry) } else { 0 };
            let sum = dry.saturating_add(i32::from(wet));
            *out = i16::try_from(sum).unwrap_or(if sum < 0 { i16::MIN } else { i16::MAX });
        }
        write(mixed)?;
        heard.clear();
        heard.extend_from_slice(played);
    }
    report.samples = done;
    Ok(report)
}

/// The effect family of `kind`.
const fn family_of(kind: Kind) -> Family {
    match kind {
        Kind::tapeecho => Family::tapeecho,
        Kind::hallreverb => Family::hallreverb,
        Kind::bandvocoder => Family::bandvocoder,
        Kind::graphicequaliser => Family::graphicequaliser,
    }
}

/// A number of seconds, given as a decimal (`1`, `0.25`), as samples at
/// the rendering rate, rounded to the nearest; `None` for anything else or
/// more than [`MOST_RENDER_SAMPLES`].
#[must_use]
pub fn seconds_to_samples(text: &str) -> Option<u64> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && fraction.is_empty()
        || !whole.bytes().chain(fraction.bytes()).all(|byte| byte.is_ascii_digit())
        || fraction.len() > MOST_FRACTION_DIGITS
    {
        return None;
    }
    let whole: u64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let scale = 10_u64.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    let fraction: u64 = if fraction.is_empty() { 0 } else { fraction.parse().ok()? };
    let rate = u64::from(SAMPLE_RATE);
    let samples = whole
        .checked_mul(rate)?
        .checked_add(fraction.checked_mul(rate)?.checked_add(scale / 2)?.checked_div(scale)?)?;
    (samples <= MOST_RENDER_SAMPLES).then_some(samples)
}

/// The most digits after a decimal point a number of seconds may have:
/// nine, a nanosecond, far finer than a sample.
const MOST_FRACTION_DIGITS: usize = 9;
