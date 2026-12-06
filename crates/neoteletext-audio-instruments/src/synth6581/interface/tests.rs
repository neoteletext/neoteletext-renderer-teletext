//! A block's budget and the restatement of synth6581's tracker (S6581-42,
//! S6581-46).

#![allow(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    reason = "a test reports a failure by panicking, on data it built to a known size"
)]

use std::vec::Vec;

use super::{Asid, BlockBudget, MOST_MESSAGE_BYTES, MOST_REGISTER_DATA_A_BLOCK, RegisterData, Tracker, read};
use crate::midi::Message;

/// The message `data` is, from its `0xF0`.
fn midi(data: &RegisterData) -> Vec<u8> {
    let mut out = [0; MOST_MESSAGE_BYTES];
    let length = data.write_midi(&mut out);
    out[..length].to_vec()
}

// Verifies S6581-42: twenty register data messages, one start and one stop
// a block.
#[test]
fn s6581_42_the_block_budget() {
    let mut budget = BlockBudget::new();
    let data = Asid::RegisterData(RegisterData::empty());
    for _ in 0..MOST_REGISTER_DATA_A_BLOCK {
        assert!(budget.admit(&data));
    }
    assert!(!budget.admit(&data));
    assert!(budget.admit(&Asid::Start));
    assert!(!budget.admit(&Asid::Start));
    assert!(budget.admit(&Asid::Stop));
    assert!(!budget.admit(&Asid::Stop));
    assert_eq!(budget.register_data(), MOST_REGISTER_DATA_A_BLOCK);
}

// Verifies S6581-46 and MIDI-93: the tracker's restatement is a full
// register update of every register's latest value, the second control
// write the one kept.
#[test]
fn s6581_46_the_restatement_carries_the_registers() {
    let mut tracker = Tracker::new();
    assert!(!tracker.opened());
    tracker.take(&Asid::RegisterData(RegisterData::full(&core::array::from_fn(|id| id as u8))));
    assert!(tracker.opened());
    let mut later = RegisterData::empty();
    later.set(19, 0xC0);
    later.set(22, 0x40);
    later.set(25, 0x41);
    tracker.take(&Asid::RegisterData(later));
    tracker.take(&Asid::Stop);
    let restatement = tracker.restatement();
    assert!(restatement.is_full_update());
    assert_eq!(restatement.get(19), Some(0xC0));
    assert_eq!(restatement.get(22), Some(0x41));
    assert_eq!(restatement.get(0), Some(0));
    assert_eq!(restatement.get(21), Some(21));
    let mut written = Vec::new();
    tracker.restate(&mut |message| {
        if let Message::SystemExclusive(bytes) = message {
            written.extend_from_slice(bytes);
        }
    });
    assert_eq!(written, midi(&restatement)[1..]);
    assert_eq!(read(&written), Ok(Asid::RegisterData(restatement)));
}
