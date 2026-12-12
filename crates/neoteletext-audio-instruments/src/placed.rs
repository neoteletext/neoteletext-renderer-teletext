//! Messages placed at their sample inside one rendered call: the engine's
//! side of a message's time `at` (`neoteletext-common/docs/script-api.md`
//! section 3.5.3 and section 3.5.13, gap M2).
//!
//! A page's script gives each message a time `at`, in tenths of a
//! millisecond from its step's anchor, up to [`MOST_AT`]. The browser's
//! sound helper anchors each step to its own audio time and asks a local
//! sound for its next pull with every message that falls inside it, each at
//! the sample it falls on. [`place`] renders such a pull in segments: up to
//! each message's sample, then the message, so a note placed at sample 480
//! of a pull of 960 is heard from sample 480 and not from the pull's first.
//! [`samples_of_at`] turns a time into samples at the sound's rate.
//!
//! Nothing here allocates or waits; it runs on the audio thread.

use core::ops::Range;

/// The units of a message's time `at` in a second: tenths of a millisecond
/// (`script-api.md` section 3.5.3: "a time `at` in tenths of a
/// millisecond"; the wire's 0.1 millisecond resolution, DEC-7904).
pub const AT_UNITS_PER_SECOND: u32 = 10_000;

/// The latest `at` a message may carry: one second, the schedule's horizon
/// (`script-api.md` section 10.6, `SCHEDULE_HORIZON_MS` of 1,000
/// milliseconds; the browser's `MOST_AT`), in tenths of a millisecond.
pub const MOST_AT: u32 = SCHEDULE_HORIZON_MS * AT_UNITS_PER_MILLISECOND;

/// The schedule's horizon in milliseconds (`script-api.md` section 10.6,
/// `SCHEDULE_HORIZON_MS`, starred there until measured on oldvga).
const SCHEDULE_HORIZON_MS: u32 = 1_000;
/// Tenths of a millisecond in a millisecond.
const AT_UNITS_PER_MILLISECOND: u32 = 10;
const _: () = assert!(MOST_AT == AT_UNITS_PER_SECOND, "the horizon is one second");

/// The sample, counted from the anchor, that a message at time `at` falls
/// on for a sound rendered at `rate_hz`: `floor(at × rate_hz ÷ 10,000)`,
/// so that two messages a tenth of a millisecond apart at 48 kHz are 4 or
/// 5 samples apart and never reordered. The product is taken in 64 bits,
/// which holds any `u32` time at any `u32` rate.
#[must_use]
pub fn samples_of_at(at: u32, rate_hz: u32) -> u64 {
    u64::from(at).saturating_mul(u64::from(rate_hz)).checked_div(u64::from(AT_UNITS_PER_SECOND)).unwrap_or(0)
}

/// Renders a pull of `length` samples of `target` with the messages
/// `placed` given each at its sample, and answers how many of `placed`
/// were given.
///
/// `offset_of` gives a message's sample from the pull's first. The pull is
/// rendered in segments by `segment` (each a range of the pull, in order,
/// together covering `0..length` exactly once), and each message is given
/// by `give` between the segment that ends at its sample and the one that
/// begins there. Messages are taken in the order given: one whose sample is
/// before a message already given is given at once, after it, so order is
/// never broken and nothing is rendered twice. The first message whose
/// sample is at or past `length` belongs to a later pull: it and every
/// message after it are left ungiven, and the count says where they begin.
pub fn place<T: ?Sized, P>(
    target: &mut T,
    length: usize,
    placed: &[P],
    offset_of: impl Fn(&P) -> usize,
    mut segment: impl FnMut(&mut T, Range<usize>),
    mut give: impl FnMut(&mut T, &P),
) -> usize {
    let mut rendered = 0_usize;
    let mut given = 0_usize;
    for message in placed {
        let offset = offset_of(message);
        if offset >= length {
            break;
        }
        if offset > rendered {
            segment(target, rendered..offset);
            rendered = offset;
        }
        give(target, message);
        given = given.saturating_add(1);
    }
    if length > rendered {
        segment(target, rendered..length);
    }
    given
}

/// The part of a tap aligned with `range` of a pull of `length` samples,
/// the tap's samples aligned at their end with the pull's
/// (`effects::Effect::render`): a tap longer than the pull holds earlier
/// samples before it, and one shorter covers only the pull's end, so a
/// segment before the tap begins gets the empty part and the effect hears
/// silence there.
#[must_use]
pub fn tap_part(tap: &[i16], length: usize, range: Range<usize>) -> &[i16] {
    if let Some(before) = tap.len().checked_sub(length) {
        tap.get(before.saturating_add(range.start)..before.saturating_add(range.end)).unwrap_or_default()
    } else {
        let lead = length.saturating_sub(tap.len());
        tap.get(range.start.saturating_sub(lead)..range.end.saturating_sub(lead)).unwrap_or_default()
    }
}
