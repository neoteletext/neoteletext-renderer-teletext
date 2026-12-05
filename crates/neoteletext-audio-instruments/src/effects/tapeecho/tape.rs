//! The tape: a ring of 16-bit cells written one a sample at the record
//! head, a 32-bit tape coordinate for every 64 cells, and the playback
//! heads, each of which follows the coordinate it must read by the tape
//! equation (design section 3; Zavalishin and Parker, DAFx-18, sections 2
//! and 3, with section 3.8's sparse storage).
//!
//! A playback head at a distance `d` downstream of the record head plays
//! what was recorded when the tape stood `d` further back: the cell whose
//! coordinate is the record head's now, less `d`. So the read position
//! follows the speed's integral, not the time: when the speed changes,
//! what is already on the tape is played at the new speed, its pitch bent
//! by the ratio of the speeds, until the tape recorded at the new speed
//! arrives (their equations 3, 6 and 8).
//!
//! # Coordinates
//!
//! The speed is constant within a block of [`BLOCK_CELLS`] (it changes at
//! the control rate only, design section 5), so a block's first cell's
//! coordinate is all that is stored: a cell's is its block's plus the
//! block's advance times its place in the block over [`BLOCK_CELLS`], the
//! advance being the difference of two consecutive stored coordinates.
//! Coordinates are 32-bit and wrap; head 4 is 2³⁰ behind the record head
//! and none further, so a wrapping difference read as a signed number is
//! always the true one (design section 3).

use super::super::signal_of;
use crate::analog::chorus::catmull_rom;
use crate::analog::fixed::{mul_high_unsigned, reciprocal};

/// Cells of a block, as a shift: 64 (design section 3, "for every 64
/// cells").
pub const BLOCK_SHIFT: u32 = 6;
/// Cells of a block, between two stored coordinates, and samples between
/// two settings of the speed.
pub const BLOCK_CELLS: usize = 1 << BLOCK_SHIFT;
/// The mask of a cell's place in its block.
const PLACE_MASK: usize = BLOCK_CELLS - 1;

/// The left shift of a place in a block that makes [`mul_high_unsigned`]
/// of a block's advance and it the advance times the place over
/// [`BLOCK_CELLS`].
const PLACE_SHIFT: u32 = u32::BITS - BLOCK_SHIFT;

/// The playback heads.
///
/// Source: design section 1 ("four playback heads, the playback heads at
/// one, two, three and four quarters of the tape path").
pub const HEADS: usize = 4;

/// Head `k`'s distance from the record head is `k` of these: head 4's is
/// 2³⁰ coordinate units.
///
/// Source: design section 3 ("head 4's distance from the record head
/// `2^30`, and head `k`'s `k × 2^28`").
pub const DISTANCE_UNIT: u32 = 1 << 28;
// Head 4 is 2³⁰ behind: a quarter of the coordinate's circle, so a
// signed difference of any two coordinates in use is the true one.
const _: () = assert!(DISTANCE_UNIT as u64 * HEADS as u64 == 1 << 30);

/// Each head's distance from the record head, in coordinate units.
pub const DISTANCES: [u32; HEADS] = [DISTANCE_UNIT, 2 * DISTANCE_UNIT, 3 * DISTANCE_UNIT, 4 * DISTANCE_UNIT];

/// Cells a head steps one at a time before it searches: beyond them it
/// is behind by more than a steady speed ever puts it, which happens only
/// in a fast glide, and it doubles its steps then halves them.
///
/// Source: design section 3 ("the search by doubling then halving ... is
/// used when a head is more than 8 cells behind its target"); Zavalishin
/// and Parker section 3.6.
const LINEAR_STEPS: usize = 8;

/// Cells newer than the one a head reads from that its cubic needs: the
/// next two (design section 3, "Catmull-Rom on four cells").
const NEWER_NEEDED: usize = 2;

/// Cells the cubic reads: the head's, one before and the newer it needs.
const CUBIC_CELLS: usize = NEWER_NEEDED + 2;

/// Cells, counted back from the newest written, that a head never comes
/// closer than: its cubic's two newer cells must have been written.
const NEAREST_AGE: usize = NEWER_NEEDED;

/// A playback head: the cell it reads from, and what it keeps of that
/// cell's block, read once as it enters the block: the block's first
/// coordinate, its advance and the advance's reciprocal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Head {
    /// The cell whose coordinate is the last not beyond the head's target,
    /// and that coordinate.
    cell: usize,
    here: u32,
    /// The next cell's coordinate, kept while it is the head's block's:
    /// the one a head that moves on compares next.
    ahead: u32,
    /// The block the rest is of.
    block: usize,
    start: u32,
    advance: u32,
    /// The left shift that brings the advance to the top of a word, and
    /// the reciprocal of the advance so shifted.
    shift: u32,
    reciprocal: u32,
}

impl Default for Head {
    fn default() -> Self {
        Self::at(0)
    }
}

impl Head {
    /// A head at `cell`, with no block's reciprocal yet.
    const fn at(cell: usize) -> Self {
        Self { cell, here: 0, ahead: 0, block: usize::MAX, start: 0, advance: 0, shift: 0, reciprocal: 0 }
    }
}

/// The tape's state beside its cells and coordinates, which its caller
/// keeps (`effects::Kernel`'s storage).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tape {
    /// Cells in the ring, a whole number of blocks.
    length: usize,
    /// The cell written next.
    write: usize,
    /// The coordinate of the first cell of the block being written.
    start: u32,
    /// The block's advance: its coordinate units over [`BLOCK_CELLS`]
    /// cells, [`BLOCK_CELLS`] times the speed.
    advance: u32,
}

/// Whether `coordinate` is not beyond `target`: their wrapping
/// difference, read as signed, is not negative.
#[inline]
const fn reached(coordinate: u32, target: u32) -> bool {
    target.wrapping_sub(coordinate).cast_signed() >= 0
}

impl Tape {
    /// A tape of `length` cells, a whole number of blocks.
    pub const fn new(length: usize) -> Self {
        Self { length, write: 0, start: 0, advance: 0 }
    }

    /// `cell` moved on by `cells`, round the ring; `cells` is below its
    /// length.
    #[inline]
    fn on(&self, cell: usize, cells: usize) -> usize {
        let moved = cell.wrapping_add(cells);
        if moved >= self.length { moved.wrapping_sub(self.length) } else { moved }
    }

    /// How many cells `cell` was written before the newest.
    #[inline]
    fn age(&self, cell: usize) -> usize {
        let newest = self.on(self.write, self.length.saturating_sub(1));
        if newest >= cell { newest.wrapping_sub(cell) } else { newest.wrapping_add(self.length).wrapping_sub(cell) }
    }

    /// Lays the tape out as if it had run at `advance` for ever, its
    /// cells' sound unchanged (silence, where this is used), and starts
    /// writing at its first cell. Every head then finds its place by
    /// search ([`Tape::unplaced`]).
    pub fn restart(&mut self, words: &mut [i32], advance: u32) {
        self.write = 0;
        self.start = 0;
        self.advance = advance;
        // Block 0 is the one written next; the others are older the
        // nearer they are to it going forward round the ring.
        let mut coordinate = 0u32;
        for word in words.iter_mut().skip(1).rev() {
            coordinate = coordinate.wrapping_sub(advance);
            *word = coordinate.cast_signed();
        }
        if let Some(first) = words.first_mut() {
            *first = 0;
        }
    }

    /// A head with no place yet, which searches from [`Tape::farthest`].
    pub fn unplaced(&self) -> Head {
        Head::at(self.farthest())
    }

    /// The cell a head searches from when it has no place: the oldest
    /// whose coordinate holds ([`Tape::oldest`]), or, when that is further
    /// back, the one 2³¹ coordinate units back at the block's speed. A
    /// head's target is never more than 2³⁰ back, but a short time on a
    /// long tape leaves cells many times further back, whose coordinates
    /// have wrapped and would read as ahead of it.
    fn farthest(&self) -> usize {
        /// Coordinate units behind the record head that a wrapping
        /// difference still reads truly, times the block's cells.
        const REACH: u64 = 1 << (u32::BITS - 1 + BLOCK_SHIFT);
        let oldest = self.oldest();
        let reach =
            usize::try_from(REACH.checked_div(u64::from(self.advance)).unwrap_or(u64::MAX)).unwrap_or(usize::MAX);
        if self.age(oldest) <= reach {
            return oldest;
        }
        // The cell `reach` before the newest.
        let newest = self.on(self.write, self.length.saturating_sub(1));
        self.on(newest, self.length.saturating_sub(reach))
    }

    /// The oldest cell whose coordinate holds: the first of the block after
    /// the one being written. The rest of the block being written is older
    /// still, but its coordinates are the new pass's, which it has not yet
    /// reached, so no head stands there.
    fn oldest(&self) -> usize {
        self.on(self.write & !PLACE_MASK, BLOCK_CELLS.min(self.length.saturating_sub(1)))
    }

    /// Whether the next cell begins a block, before which the speed is
    /// set again ([`Tape::begin_block`]).
    #[inline]
    pub const fn at_block_start(&self) -> bool {
        self.write & PLACE_MASK == 0
    }

    /// Begins a block at `advance`: its first coordinate is stored.
    #[inline]
    pub fn begin_block(&mut self, words: &mut [i32], advance: u32) {
        if let Some(word) = words.get_mut(self.write >> BLOCK_SHIFT) {
            *word = self.start.cast_signed();
        }
        self.advance = advance;
    }

    /// The record head's coordinate: the cell written next.
    #[inline]
    pub fn now(&self) -> u32 {
        self.start.wrapping_add(mul_high_unsigned(self.advance, ((self.write & PLACE_MASK) as u32) << PLACE_SHIFT))
    }

    /// Writes `cell` at the record head, which moves on.
    #[inline]
    pub fn write(&mut self, cells: &mut [i16], cell: i16) {
        if let Some(place) = cells.get_mut(self.write) {
            *place = cell;
        }
        self.write = self.on(self.write, 1);
        if self.at_block_start() {
            self.start = self.start.wrapping_add(self.advance);
        }
    }

    /// The first coordinate of `block`, and its advance: the difference to
    /// the next block's first, or the record head's own while it writes
    /// the block.
    #[inline]
    fn block(&self, words: &[i32], block: usize) -> (u32, u32) {
        let start = words.get(block).map_or(0, |&word| word.cast_unsigned());
        if block == self.write >> BLOCK_SHIFT {
            return (start, self.advance);
        }
        let next = block.wrapping_add(1);
        let next = if next >= words.len() { 0 } else { next };
        let end = words.get(next).map_or(0, |&word| word.cast_unsigned());
        (start, end.wrapping_sub(start))
    }

    /// `cell`'s coordinate.
    #[inline]
    fn coordinate(&self, words: &[i32], cell: usize) -> u32 {
        let (start, advance) = self.block(words, cell >> BLOCK_SHIFT);
        start.wrapping_add(mul_high_unsigned(advance, ((cell & PLACE_MASK) as u32) << PLACE_SHIFT))
    }

    /// Reads what `head` keeps of its cell's block.
    fn enter(&self, words: &[i32], head: &mut Head) {
        let block = head.cell >> BLOCK_SHIFT;
        let (start, advance) = self.block(words, block);
        head.block = block;
        head.start = start;
        head.advance = advance;
        head.shift = advance.leading_zeros();
        head.reciprocal = if advance == 0 { 0 } else { reciprocal(advance << head.shift) };
        head.here = Self::within(head, head.cell & PLACE_MASK);
        head.ahead = Self::within(head, (head.cell & PLACE_MASK).wrapping_add(1));
    }

    /// The coordinate of the cell at `place` in `head`'s block, or just
    /// after it at [`BLOCK_CELLS`].
    #[inline]
    fn within(head: &Head, place: usize) -> u32 {
        head.start.wrapping_add(mul_high_unsigned(head.advance, (place as u32) << PLACE_SHIFT))
    }

    /// Starts `head` again from [`Tape::farthest`] if the record head has
    /// come round to it (the time stood beyond what the tape holds); once
    /// a block, at its start, is enough, since no head stands in the block
    /// the record head then writes.
    pub fn guard(&self, head: &mut Head) {
        if self.age(head.cell) > self.age(self.oldest()) {
            *head = self.unplaced();
        }
    }

    /// Moves `head` on to the last cell whose coordinate is not beyond
    /// `target`: one cell at a time for up to [`LINEAR_STEPS`], then by
    /// doubling the step until a cell beyond is found and halving between
    /// the two (Zavalishin and Parker section 3.6). A head never comes
    /// within [`NEAREST_AGE`] of the newest cell.
    #[inline]
    pub fn follow(&self, words: &[i32], head: &mut Head, target: u32) {
        if head.block != head.cell >> BLOCK_SHIFT {
            self.enter(words, head);
        }
        let room = self.age(head.cell).saturating_sub(NEAREST_AGE);
        let mut moved = 0;
        while moved < LINEAR_STEPS {
            if moved >= room {
                return;
            }
            let next = self.on(head.cell, 1);
            let place = next & PLACE_MASK;
            // A block's first cell's coordinate is the one stored, read
            // afresh: the block may have begun since; any other is the
            // head's block's, kept.
            let coordinate = if place == 0 {
                words.get(next >> BLOCK_SHIFT).map_or(0, |&word| word.cast_unsigned())
            } else {
                head.ahead
            };
            if !reached(coordinate, target) {
                return;
            }
            head.cell = next;
            if place == 0 {
                self.enter(words, head);
            } else {
                head.here = coordinate;
                head.ahead = Self::within(head, place.wrapping_add(1));
            }
            moved = moved.wrapping_add(1);
        }
        self.search(words, head, target, room.saturating_sub(moved));
    }

    /// The rest of [`Tape::follow`] for a head still behind after its
    /// single steps, with `room` cells it may still move: double the step
    /// until a cell beyond the target, or the nearest the head may come,
    /// is found, then halve between the last cell reached and the first
    /// beyond.
    fn search(&self, words: &[i32], head: &mut Head, target: u32, room: usize) {
        let reached_at = |cells: usize| reached(self.coordinate(words, self.on(head.cell, cells)), target);
        let mut low = 0usize;
        let mut step = 1usize;
        let high = loop {
            let probe = low.saturating_add(step).min(room);
            if probe == low {
                break low;
            }
            if !reached_at(probe) {
                break probe;
            }
            low = probe;
            step = step.saturating_mul(2);
        };
        let mut high = high;
        while high.wrapping_sub(low) > 1 {
            let middle = low.wrapping_add(high.wrapping_sub(low) >> 1);
            if reached_at(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        head.cell = self.on(head.cell, low);
        self.enter(words, head);
    }

    /// The tape at `target`, for a head that has followed it
    /// ([`Tape::follow`]): the cubic of `analog/chorus.rs` through the
    /// head's cell, the one before and the two after, at the fraction of
    /// the way to the next cell that the target stands (design section 3).
    #[inline]
    pub fn read(&self, cells: &[i16], head: &Head, target: u32) -> i32 {
        let remaining = target.wrapping_sub(head.here);
        // Short of the cell only if the target stepped back, which a
        // speed that is never negative does not do: the cell itself then.
        let remaining = if remaining.cast_signed() < 0 { 0 } else { remaining.min(head.advance.saturating_sub(1)) };
        // remaining ÷ advance in Q31, times the block's cells: the share of
        // a cell's span.
        let share = mul_high_unsigned(remaining << head.shift, head.reciprocal);
        let fraction =
            if share >= 1 << (u32::BITS - 1 - BLOCK_SHIFT) { i32::MAX } else { (share << BLOCK_SHIFT).cast_signed() };
        // The four cells in one run, unless the ring wraps among them.
        let first = head.cell.wrapping_sub(1);
        let [before, from, to, after] =
            if let Some(&[before, from, to, after]) = cells.get(first..first.wrapping_add(CUBIC_CELLS)) {
                [before, from, to, after]
            } else {
                let at = |cell: usize| cells.get(cell).copied().unwrap_or(0);
                [
                    at(self.on(head.cell, self.length.saturating_sub(1))),
                    at(head.cell),
                    at(self.on(head.cell, 1)),
                    at(self.on(head.cell, NEWER_NEEDED)),
                ]
            };
        catmull_rom(signal_of(before), signal_of(from), signal_of(to), signal_of(after), fraction)
    }
}
