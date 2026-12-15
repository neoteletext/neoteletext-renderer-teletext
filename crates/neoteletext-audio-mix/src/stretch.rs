//! A stream's playback rate with its pitch kept (DEC-8301 item 1.5): a
//! time stretcher by waveform-similarity overlap-add (WSOLA; W. Verhelst
//! and M. Roelands, "An overlap-add technique based on waveform similarity
//! (WSOLA) for high quality time-scale modification of speech", ICASSP
//! 1993), written for this project.
//!
//! The output is made of frames of the input, two hops long, overlapped by
//! half under a raised-cosine window ([`tables::CROSSFADE`]): each hop of
//! output fades the second half of the frame before out and the first
//! half of the next frame in. The next frame is taken from the input near
//! its nominal place, which moves on by the analysis hop, the synthesis
//! hop times the rate, while the output moves on by the synthesis hop; so
//! the output is the input's length divided by the rate, and since each
//! frame is a piece of the input played at its own speed, the pitch is the
//! input's. Of the places within [`SEARCH_MS`] of the nominal one, the
//! frame is taken where its first half best matches the natural
//! continuation of the frame before (the input that followed it), so that
//! the two halves faded into each other are alike and the waveform runs
//! on without a break (Verhelst and Roelands, section 3).
//!
//! It is integer-only (REQ-GEN-016), allocates only when it is made, and is
//! pure: no clock and no thread. At the rate [`STRETCH_RATE_UNIT`] it is
//! bypassed, and its output is its input, sample for sample, with no delay.

use alloc::boxed::Box;
use alloc::vec;

mod tables;

use tables::{CROSSFADE, CROSSFADE_POINTS};

/// The rate that plays the input as it is, in the rate's unit, hundredths
/// (DEC-8301 item 1.1: `STREAM_RATE_UNIT`). At it the stretcher is bypassed.
pub const STRETCH_RATE_UNIT: u16 = 100;
/// The slowest rate, half speed (DEC-8301 item 1.1: `MIN_STREAM_RATE`).
pub const STRETCH_RATE_LEAST: u16 = 50;
/// The fastest rate, double speed (DEC-8301 item 1.1: `MAX_STREAM_RATE`).
pub const STRETCH_RATE_MOST: u16 = 200;
/// The lowest sample rate a stretcher is made for, in hertz: a lower one
/// is taken as this. The audio profile's lowest codec rate is 8 kHz
/// (IMA ADPCM), and it bounds how small a hop can be.
pub const STRETCH_LEAST_SAMPLE_RATE_HZ: u32 = 8_000;
/// The highest sample rate a stretcher is made for, in hertz: a higher one
/// is taken as this, so that what it allocates is bounded (at most 36 KiB,
/// [`Stretch::new`]). Four times the 48 kHz of the engine's streams.
pub const STRETCH_MOST_SAMPLE_RATE_HZ: u32 = 192_000;

/// A frame's length, two hops, in milliseconds. Measured on 15 December
/// 2026 by the ignored test `frame_and_search_measured` (its table is
/// there), on sines of 55 to 1,000 hertz and a voice-like mixture at the
/// rates 0.5, 1.5 and 2.0 with a search of 10 milliseconds: frames of 20,
/// 25 and 40 milliseconds left no step between samples more than 0.8 %
/// above the input's largest, where 15 left 28.8 % and 30 left 10.2 %;
/// 25 is the middle of the good range, two periods of 80 hertz.
const FRAME_MS: u32 = 25;
/// How far either side of its nominal place a frame may be taken, in
/// milliseconds: half a period of 50 hertz each way, so that the whole
/// period of any pitch down to there is searched. Measured with
/// [`FRAME_MS`]: at 5 milliseconds a 55 hertz sine came out up to 16.6 %
/// off its pitch, at 10 and 15 within the measure's own 0.15 %; 15 cost
/// 120 to 160 nanoseconds a sample against 10's 80.
const SEARCH_MS: u32 = 10;
/// Milliseconds in a second.
const MILLISECONDS_PER_SECOND: u32 = 1_000;
/// The match is first measured on every fourth sample, at every second
/// place, then on every sample at the three places around the best: a
/// sixteenth of the products of measuring every sample at every place.
/// Every fourth sample at 48 kHz is 12 kHz, which keeps whatever of a
/// voice or an instrument decides where its waveform lines up.
const COARSE_SAMPLE_STEP: usize = 4;
/// Places measured in the first pass: every second one.
const COARSE_PLACE_STEP: usize = 2;
/// Unity of the crossfade's weights, Q15: the curve's last point.
const CROSSFADE_UNITY: i32 = 1 << CROSSFADE_SHIFT;
/// The shift of a weighted sum back to a sample.
const CROSSFADE_SHIFT: u32 = 15;
const _: () = assert!(CROSSFADE[CROSSFADE_POINTS] as i32 == CROSSFADE_UNITY, "the curve ends at unity");
const _: () = assert!(CROSSFADE[0] == 0, "the curve starts at nothing");

/// Plays a mono stream at a rate from [`STRETCH_RATE_LEAST`] to
/// [`STRETCH_RATE_MOST`] hundredths with its pitch kept: samples go in as
/// the decoder gives them, in pieces of any length, and stretched samples
/// come out ([`Stretch::process`]).
///
/// Whatever the pieces' lengths, the same input at the same rate gives the
/// same output. A rate change takes effect at the next hop (12.5
/// milliseconds), the frames on either side faded into each other as
/// every frame is, so it does not click.
#[derive(Clone, Debug)]
pub struct Stretch {
    /// The synthesis hop: half a frame, in samples.
    hop: usize,
    /// How far either side of its nominal place a frame may be taken.
    search: usize,
    /// The rate, in hundredths.
    rate: u16,
    /// How much of the next frame each output sample of a hop takes,
    /// [`CROSSFADE_UNITY`] being all; the frame before takes the rest.
    fade_in: Box<[u16]>,
    /// The input held, from input sample `base` on.
    buffer: Box<[i16]>,
    held: usize,
    base: u64,
    /// Where in the input the output runs on from: the input sample after
    /// the last one the output took whole, the natural continuation of the
    /// frame before.
    continuation: u64,
    /// The nominal place of the next frame, whole samples and hundredths.
    nominal: u64,
    nominal_hundredths: u32,
    /// Whether frames are being overlapped, rather than the input passed.
    stretching: bool,
    /// The hop made last, and how much of it has been taken.
    hop_out: Box<[i16]>,
    hop_taken: usize,
    hop_made: usize,
    /// The stream time of the hop made last's first sample, whole samples
    /// and hundredths, and the rate it was made at.
    hop_origin: u64,
    hop_origin_hundredths: u32,
    hop_rate: u16,
    /// Input samples taken in all since the stretcher was made or reset.
    taken: u64,
    /// No more input will come: what is held plays out to its end.
    ended: bool,
}

impl Stretch {
    /// A stretcher for a stream of `rate_hz` samples a second, held to
    /// [`STRETCH_LEAST_SAMPLE_RATE_HZ`] to [`STRETCH_MOST_SAMPLE_RATE_HZ`],
    /// at the rate [`STRETCH_RATE_UNIT`]. It allocates its buffers here:
    /// at 48 kHz 2.3 KiB of crossfade and hop and 6.6 KiB of input, and at
    /// most four times those.
    #[must_use]
    pub fn new(rate_hz: u32) -> Self {
        let rate_hz = rate_hz.clamp(STRETCH_LEAST_SAMPLE_RATE_HZ, STRETCH_MOST_SAMPLE_RATE_HZ);
        let samples = |milliseconds: u32| {
            usize::try_from(rate_hz.saturating_mul(milliseconds) / MILLISECONDS_PER_SECOND).unwrap_or(1).max(1)
        };
        Self::with_sizes(samples(FRAME_MS) / 2, samples(SEARCH_MS))
    }

    /// A stretcher whose hop and search are `hop` and `search` samples, the
    /// hop at least one: [`Stretch::new`]'s, and the measurement's.
    pub(crate) fn with_sizes(hop: usize, search: usize) -> Self {
        let hop = hop.max(1);
        // A frame's nominal place moves on by at most twice the hop, and
        // what one hop needs spans at most two hops and the search either
        // side (`Stretch::step`): this holds that and the next hop's input.
        let capacity = hop.saturating_mul(4).saturating_add(search.saturating_mul(2));
        Self {
            hop,
            search,
            rate: STRETCH_RATE_UNIT,
            fade_in: crossfade(hop),
            buffer: vec![0; capacity].into_boxed_slice(),
            held: 0,
            base: 0,
            continuation: 0,
            nominal: 0,
            nominal_hundredths: 0,
            stretching: false,
            hop_out: vec![0; hop].into_boxed_slice(),
            hop_taken: 0,
            hop_made: 0,
            hop_origin: 0,
            hop_origin_hundredths: 0,
            hop_rate: STRETCH_RATE_UNIT,
            taken: 0,
            ended: false,
        }
    }

    /// Sets the rate, in hundredths, held to [`STRETCH_RATE_LEAST`] to
    /// [`STRETCH_RATE_MOST`]. It takes effect at the next hop.
    pub fn set_rate(&mut self, hundredths: u16) {
        self.rate = hundredths.clamp(STRETCH_RATE_LEAST, STRETCH_RATE_MOST);
    }

    /// The rate, in hundredths.
    #[must_use]
    pub fn rate(&self) -> u16 {
        self.rate
    }

    /// Forgets the stream, for a seek or a new one: nothing is held, the
    /// stream time is 0 and more input may come. The rate is kept.
    pub fn reset(&mut self) {
        let rate = self.rate;
        *self = Self::with_sizes(self.hop, self.search);
        self.rate = rate;
    }

    /// Says no more input will come until [`Stretch::reset`]: what is held
    /// plays out to its last sample, and input offered afterwards is not
    /// taken.
    pub fn finish(&mut self) {
        self.ended = true;
    }

    /// Input samples taken since the stretcher was made or reset.
    #[must_use]
    pub fn taken(&self) -> u64 {
        self.taken
    }

    /// The stream time of the next output sample, in input samples since
    /// the stretcher was made or reset: what the output has played so far.
    /// At the rate [`STRETCH_RATE_UNIT`] with nothing held it is
    /// [`Stretch::taken`]. While stretching it moves on by the rate for
    /// every output sample; on a return to [`STRETCH_RATE_UNIT`] it moves
    /// to the place the output runs on from, within [`SEARCH_MS`] and a
    /// hop of where it was.
    #[must_use]
    pub fn position(&self) -> u64 {
        if self.hop_taken < self.hop_made {
            let moved = u64::try_from(self.hop_taken)
                .unwrap_or(u64::MAX)
                .saturating_mul(u64::from(self.hop_rate))
                .saturating_add(u64::from(self.hop_origin_hundredths));
            return self.hop_origin.saturating_add(moved.checked_div(u64::from(STRETCH_RATE_UNIT)).unwrap_or(0));
        }
        if self.stretching { self.nominal } else { self.continuation }
    }

    /// Takes samples from `input` and writes stretched samples to `output`,
    /// as many as it can: it stops when `output` is full, or when it needs
    /// input that `input` no longer has. It returns how many of `input` it
    /// took and how many of `output` it wrote; what it did not take is
    /// offered again in the next call. It never allocates.
    pub fn process(&mut self, input: &[i16], output: &mut [i16]) -> (usize, usize) {
        let (mut consumed, mut produced) = (0, 0);
        while let Some(out) = output.get_mut(produced..).filter(|out| !out.is_empty()) {
            if self.hop_taken < self.hop_made {
                produced = produced.saturating_add(self.take_hop(out));
                continue;
            }
            if self.rate == STRETCH_RATE_UNIT {
                // What is held plays out from where the output runs on,
                // then the input passes as it is.
                self.stretching = false;
                let drained = self.drain(out);
                if drained > 0 {
                    produced = produced.saturating_add(drained);
                    continue;
                }
                let rest = if self.ended { &[][..] } else { input.get(consumed..).unwrap_or_default() };
                let passed = rest.len().min(out.len());
                let (Some(from), Some(to)) = (rest.get(..passed), out.get_mut(..passed)) else { break };
                if passed == 0 {
                    break;
                }
                to.copy_from_slice(from);
                let moved = u64::try_from(passed).unwrap_or(0);
                self.taken = self.taken.saturating_add(moved);
                self.continuation = self.taken;
                self.base = self.taken;
                self.held = 0;
                consumed = consumed.saturating_add(passed);
                produced = produced.saturating_add(passed);
                continue;
            }
            if !self.stretching {
                // The first frame is wanted where the output runs on from:
                // its first half then matches the continuation exactly.
                self.stretching = true;
                self.nominal = self.continuation;
                self.nominal_hundredths = 0;
            }
            if self.ready() {
                if !self.step() {
                    break;
                }
                continue;
            }
            if self.ended {
                if self.nominal < self.taken {
                    // Past the end the input is silence.
                    if !self.pad() {
                        break;
                    }
                    continue;
                }
                let drained = self.drain(out);
                if drained == 0 {
                    break;
                }
                produced = produced.saturating_add(drained);
                continue;
            }
            let rest = input.get(consumed..).unwrap_or_default();
            let filled = self.fill(rest);
            if filled == 0 {
                break;
            }
            consumed = consumed.saturating_add(filled);
        }
        (consumed, produced)
    }

    /// Copies what is left of the hop made last into `out`.
    fn take_hop(&mut self, out: &mut [i16]) -> usize {
        let left = self.hop_out.get(self.hop_taken..self.hop_made).unwrap_or_default();
        let count = left.len().min(out.len());
        if let (Some(from), Some(to)) = (left.get(..count), out.get_mut(..count)) {
            to.copy_from_slice(from);
        }
        self.hop_taken = self.hop_taken.saturating_add(count);
        count
    }

    /// Copies the input held from the continuation on into `out`, up to the
    /// input's end once it has ended, and moves the continuation on.
    fn drain(&mut self, out: &mut [i16]) -> usize {
        let held_end = self.base.saturating_add(u64::try_from(self.held).unwrap_or(0));
        let limit = if self.ended { held_end.min(self.taken) } else { held_end };
        let (Some(start), Some(end)) = (self.offset(self.continuation), self.offset(limit)) else { return 0 };
        let left = self.buffer.get(start..end).unwrap_or_default();
        let count = left.len().min(out.len());
        if let (Some(from), Some(to)) = (left.get(..count), out.get_mut(..count)) {
            to.copy_from_slice(from);
        }
        self.continuation = self.continuation.saturating_add(u64::try_from(count).unwrap_or(0));
        count
    }

    /// Takes as much of `rest` as the buffer has room for.
    fn fill(&mut self, rest: &[i16]) -> usize {
        let room = self.buffer.len().saturating_sub(self.held);
        let count = room.min(rest.len());
        let end = self.held.saturating_add(count);
        if let (Some(from), Some(to)) = (rest.get(..count), self.buffer.get_mut(self.held..end)) {
            to.copy_from_slice(from);
            self.held = end;
            self.taken = self.taken.saturating_add(u64::try_from(count).unwrap_or(0));
            return count;
        }
        0
    }

    /// Holds silence after the input's end, as much as the next hop needs
    /// and the buffer has room for. False when there is no room.
    fn pad(&mut self) -> bool {
        let wanted = self.offset(self.needed_end()).unwrap_or(self.buffer.len()).min(self.buffer.len());
        let Some(silence) = self.buffer.get_mut(self.held..wanted).filter(|silence| !silence.is_empty()) else {
            return false;
        };
        silence.fill(0);
        self.held = wanted;
        true
    }

    /// Where input sample `at` is in the buffer, if it is not before it.
    fn offset(&self, at: u64) -> Option<usize> {
        usize::try_from(at.checked_sub(self.base)?).ok()
    }

    /// The input sample after the last one the next hop reads: the
    /// continuation's hop, and a hop after the furthest place searched.
    fn needed_end(&self) -> u64 {
        let hop = u64::try_from(self.hop).unwrap_or(u64::MAX);
        let search = u64::try_from(self.search).unwrap_or(u64::MAX);
        self.continuation.saturating_add(hop).max(self.nominal.saturating_add(search).saturating_add(hop))
    }

    /// Whether the input the next hop reads is held.
    fn ready(&self) -> bool {
        self.offset(self.needed_end()).is_some_and(|end| end <= self.held)
    }

    /// Makes the next hop: finds the next frame's place, fades the frame
    /// before's continuation into it, and moves on. False if what it reads
    /// is not held, which [`Stretch::ready`] rules out.
    fn step(&mut self) -> bool {
        let hop = self.hop;
        let search = u64::try_from(self.search).unwrap_or(0);
        let lowest = self.nominal.saturating_sub(search).max(self.base);
        let highest = self.nominal.saturating_add(search).max(lowest);
        let (Some(reference_at), Some(lowest_at), Some(highest_at)) =
            (self.offset(self.continuation), self.offset(lowest), self.offset(highest))
        else {
            return false;
        };
        let nominal_at = self.offset(self.nominal).unwrap_or(lowest_at).clamp(lowest_at, highest_at);
        let Some(reference) = self.buffer.get(reference_at..reference_at.saturating_add(hop)) else { return false };
        let place = best_place(&self.buffer, reference, lowest_at, highest_at, nominal_at);
        let (Some(reference), Some(frame)) = (
            self.buffer.get(reference_at..reference_at.saturating_add(hop)),
            self.buffer.get(place..place.saturating_add(hop)),
        ) else {
            return false;
        };
        for (((out, &before), &next), &weight) in self.hop_out.iter_mut().zip(reference).zip(frame).zip(&self.fade_in) {
            let weight = i32::from(weight);
            let mixed = i32::from(before)
                .wrapping_mul(CROSSFADE_UNITY.wrapping_sub(weight))
                .wrapping_add(i32::from(next).wrapping_mul(weight))
                .wrapping_add(CROSSFADE_UNITY >> 1)
                >> CROSSFADE_SHIFT;
            // The weights sum to unity, so the sum is within the two
            // samples it fades between.
            *out = i16::try_from(mixed).unwrap_or_default();
        }
        self.hop_taken = 0;
        self.hop_made = hop;
        self.hop_origin = self.nominal;
        self.hop_origin_hundredths = self.nominal_hundredths;
        self.hop_rate = self.rate;
        let hop_samples = u64::try_from(hop).unwrap_or(0);
        self.continuation = self.base.saturating_add(u64::try_from(place).unwrap_or(0)).saturating_add(hop_samples);
        // The analysis hop, the synthesis hop times the rate, its
        // hundredths carried so that the long-run ratio is exact.
        let moved = u64::try_from(hop)
            .unwrap_or(0)
            .saturating_mul(u64::from(self.rate))
            .saturating_add(u64::from(self.nominal_hundredths));
        let unit = u64::from(STRETCH_RATE_UNIT);
        self.nominal = self.nominal.saturating_add(moved.checked_div(unit).unwrap_or(0));
        self.nominal_hundredths = u32::try_from(moved.checked_rem(unit).unwrap_or(0)).unwrap_or(0);
        self.discard();
        true
    }

    /// Lets go of the input no later hop reads: before both the
    /// continuation and the lowest place the next frame may be taken.
    fn discard(&mut self) {
        let search = u64::try_from(self.search).unwrap_or(0);
        let keep = self.continuation.min(self.nominal.saturating_sub(search));
        let Some(gone) = self.offset(keep).map(|gone| gone.min(self.held)) else { return };
        if gone == 0 {
            return;
        }
        self.buffer.copy_within(gone..self.held, 0);
        self.held = self.held.saturating_sub(gone);
        self.base = self.base.saturating_add(u64::try_from(gone).unwrap_or(0));
    }
}

/// The weights the next frame takes over a hop of `hop` samples: the
/// crossfade curve at the middle of each sample, t = (i + ½) ÷ hop, read
/// between the table's points by a straight line. Made once, when the
/// stretcher is made, so the hop's loop has no division.
fn crossfade(hop: usize) -> Box<[u16]> {
    let span = u64::try_from(hop).unwrap_or(1).saturating_mul(2).max(1);
    let points = u64::try_from(CROSSFADE_POINTS).unwrap_or(0);
    (0..hop)
        .map(|index| {
            // (2i + 1) ÷ 2 hops is t, in units of the table's intervals.
            let scaled = u64::try_from(index).unwrap_or(0).saturating_mul(2).saturating_add(1).saturating_mul(points);
            let (whole, part) = (scaled.checked_div(span).unwrap_or(0), scaled.checked_rem(span).unwrap_or(0));
            let at = |point: u64| {
                usize::try_from(point).ok().and_then(|point| CROSSFADE.get(point)).copied().map_or(0, u64::from)
            };
            let (low, high) = (at(whole), at(whole.saturating_add(1)));
            let value =
                low.saturating_add(high.saturating_sub(low).saturating_mul(part).checked_div(span).unwrap_or(0));
            u16::try_from(value).unwrap_or(u16::MAX)
        })
        .collect()
}

/// How well a frame at a place matches: the sum of its samples times the
/// reference's, and of its samples squared.
#[derive(Clone, Copy)]
struct Match {
    correlation: i64,
    energy: i64,
}

impl Match {
    /// The match of `frame` against `reference`, on every `step`th sample.
    fn of(reference: &[i16], frame: &[i16], step: usize) -> Self {
        let (mut correlation, mut energy) = (0_i64, 0_i64);
        for (&reference, &frame) in reference.iter().step_by(step).zip(frame.iter().step_by(step)) {
            let frame = i64::from(frame);
            correlation = correlation.wrapping_add(i64::from(reference).wrapping_mul(frame));
            energy = energy.wrapping_add(frame.wrapping_mul(frame));
        }
        Self { correlation, energy }
    }

    /// Whether this matches better than `other`: the larger normalised
    /// correlation c ÷ √e, compared as c² × e′ against c′² × e for
    /// positive c, with no division or root. A frame whose correlation is
    /// not positive never matches better. Each sum is below 2⁴² at the
    /// highest rate's hop, so each product is below 2¹²⁶.
    fn better_than(self, other: Self) -> bool {
        if self.correlation <= 0 {
            return false;
        }
        if other.correlation <= 0 {
            return true;
        }
        let square = |value: i64| i128::from(value).wrapping_mul(i128::from(value));
        square(self.correlation).wrapping_mul(i128::from(other.energy))
            > square(other.correlation).wrapping_mul(i128::from(self.energy))
    }
}

/// The place, from `lowest` to `highest` in `buffer`, of the frame whose
/// first hop best matches `reference`: measured on every fourth sample at
/// every second place, then on every sample at the best and either side
/// of it. Where nothing matches (silence), `nominal`.
fn best_place(buffer: &[i16], reference: &[i16], lowest: usize, highest: usize, nominal: usize) -> usize {
    let hop = reference.len();
    let frame_at = |place: usize| buffer.get(place..place.saturating_add(hop)).unwrap_or_default();
    let mut best = nominal;
    let mut best_match = Match::of(reference, frame_at(nominal), COARSE_SAMPLE_STEP);
    for place in (lowest..=highest).step_by(COARSE_PLACE_STEP) {
        let candidate = Match::of(reference, frame_at(place), COARSE_SAMPLE_STEP);
        if candidate.better_than(best_match) {
            best = place;
            best_match = candidate;
        }
    }
    let coarse = best;
    let mut best_match = Match::of(reference, frame_at(coarse), 1);
    for place in [coarse.saturating_sub(1), coarse.saturating_add(1)] {
        if place < lowest || place > highest {
            continue;
        }
        let candidate = Match::of(reference, frame_at(place), 1);
        if candidate.better_than(best_match) {
            best = place;
            best_match = candidate;
        }
    }
    best
}

#[cfg(test)]
mod tests;
