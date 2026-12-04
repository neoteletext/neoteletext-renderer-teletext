//! The screen's frame opener, fed arbitrary frames after pairing (REQ-416,
//! REQ-SEC-003; REQ-TST-040; DEC-7168 item 1): a hostile relay sends what it
//! likes as a sealed frame, so every frame is opened or refused without a
//! panic, and the opener accepts exactly the frames the phone sealed whose
//! counter is above the last one it accepted, each to what was sealed.
//!
//! The bytes are a sequence of steps, each a choice byte and its operands,
//! so that one input mixes what a relay can do: send any bytes, deliver a
//! frame the phone has just sealed, seal one and hold it back, deliver again
//! (replay) or out of order a frame sealed earlier, or alter one. The relay
//! cannot forge a frame under a key it does not have, so without the sealed
//! frames only the refusals would be reached (TODO-7170 finding I3).
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_qrkeyboard::crypto::{Role, SALT_BYTES, SECRET_BYTES, directional_keys};

/// The most steps one input takes, so that one input stays quick.
const MAX_STEPS: usize = 32;

/// How many kinds of step there are: a step's first byte modulo this
/// chooses one.
const STEPS: u8 = 5;

/// Bits in a byte, for choosing the bit of a frame to change.
const BYTE_BITS: u8 = 8;

/// One frame the phone sealed: its counter, what it sealed, and the frame.
struct Sealed {
    counter: u64,
    plaintext: Vec<u8>,
    frame: Vec<u8>,
}

/// The next length-prefixed field of `input`, and what follows it.
fn field(input: &[u8]) -> (&[u8], &[u8]) {
    let Some((&length, tail)) = input.split_first() else { return (&[], &[]) };
    tail.split_at(usize::from(length).min(tail.len()))
}

fuzz_target!(|data: &[u8]| {
    let secret = [7; SECRET_BYTES];
    let salt = [9; 2 * SALT_BYTES];
    let Some((_, mut device_open)) = directional_keys(&secret, Role::Device, &salt) else { return };
    let Some((mut phone_seal, _)) = directional_keys(&secret, Role::Phone, &salt) else { return };
    let mut sealed: Vec<Sealed> = Vec::new();
    // The counter the phone's sealer gives next: it starts at 0.
    let mut next_counter: u64 = 0;
    // The counter of the last frame the opener accepted.
    let mut last: Option<u64> = None;
    let mut input = data;
    for _ in 0..MAX_STEPS {
        let Some((&choice, tail)) = input.split_first() else { break };
        input = tail;
        match choice % STEPS {
            // Any bytes: only a frame sealed under the key opens, and the
            // relay has no key, so a frame that opens is one the phone
            // sealed, with a counter not yet passed.
            0 => {
                let (frame, tail) = field(input);
                input = tail;
                if let Some(plaintext) = device_open.open(frame) {
                    let known = sealed.iter().find(|one| one.frame == frame).expect("only a sealed frame opens");
                    assert_eq!(plaintext, known.plaintext);
                    assert!(last.is_none_or(|last| known.counter > last), "a counter opens once, in order");
                    last = Some(known.counter);
                }
            }
            // Sealed now, then delivered now (1) or held back (2).
            choice @ (1 | 2) => {
                let (plaintext, tail) = field(input);
                input = tail;
                let frame = phone_seal.seal(plaintext).expect("far fewer than 2^64 frames");
                let counter = next_counter;
                next_counter += 1;
                if choice == 1 {
                    assert_eq!(device_open.open(&frame).as_deref(), Some(plaintext), "a frame just sealed opens");
                    last = Some(counter);
                }
                sealed.push(Sealed { counter, plaintext: plaintext.to_vec(), frame });
            }
            // A frame sealed earlier, delivered again or out of order: it
            // opens exactly when its counter is above the last accepted.
            3 => {
                let Some((&which, tail)) = input.split_first() else { break };
                input = tail;
                let Some(one) = sealed.get(usize::from(which) % sealed.len().max(1)) else { continue };
                let opened = device_open.open(&one.frame);
                if last.is_none_or(|last| one.counter > last) {
                    assert_eq!(opened.as_deref(), Some(one.plaintext.as_slice()), "a counter not yet passed opens");
                    last = Some(one.counter);
                } else {
                    assert_eq!(opened, None, "a counter already passed is refused");
                }
            }
            // A frame sealed earlier with one bit changed: refused, and it
            // spends no counter, which the later steps check.
            _ => {
                let Some((&which, tail)) = input.split_first() else { break };
                let Some((&bit, tail)) = tail.split_first() else { break };
                input = tail;
                let Some(one) = sealed.get(usize::from(which) % sealed.len().max(1)) else { continue };
                let mut altered = one.frame.clone();
                let at = usize::from(bit / BYTE_BITS) % altered.len();
                altered[at] ^= 1 << (bit % BYTE_BITS);
                assert_eq!(device_open.open(&altered), None, "an altered frame is refused");
            }
        }
    }
});
