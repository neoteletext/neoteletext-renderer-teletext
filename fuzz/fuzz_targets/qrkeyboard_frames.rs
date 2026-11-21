//! The screen's frame opener, fed arbitrary frames after pairing (REQ-416,
//! REQ-SEC-003; REQ-TST-040; DEC-7168 item 1): a hostile relay sends what it
//! likes as a sealed frame, so every frame is opened or refused without a
//! panic, a frame opened gives exactly its plaintext, and a frame the
//! phone's sealer made opens to what was sealed. The bytes are split into
//! frames by one length byte each, so one input can try a sequence of
//! counters.
#![no_main]

use libfuzzer_sys::fuzz_target;
use neoteletext_qrkeyboard::crypto::{Role, SALT_BYTES, SEALED_OVERHEAD, SECRET_BYTES, directional_keys};

/// The most frames one input feeds, so that one input stays quick.
const MAX_FRAMES: usize = 16;

fuzz_target!(|data: &[u8]| {
    let secret = [7; SECRET_BYTES];
    let salt = [9; 2 * SALT_BYTES];
    let Some((_, mut device_open)) = directional_keys(&secret, Role::Device, &salt) else { return };
    let Some((mut phone_seal, _)) = directional_keys(&secret, Role::Phone, &salt) else { return };
    let mut input = data;
    for _ in 0..MAX_FRAMES {
        let Some((&length, tail)) = input.split_first() else { break };
        let (frame, tail) = tail.split_at(usize::from(length).min(tail.len()));
        if let Some(plaintext) = device_open.open(frame) {
            assert_eq!(plaintext.len() + SEALED_OVERHEAD, frame.len(), "a frame opens to exactly its plaintext");
        }
        input = tail;
    }
    // What the phone seals opens, to what it sealed, at a fresh opener.
    let Some(sealed) = phone_seal.seal(data) else { return };
    let Some((_, mut fresh)) = directional_keys(&secret, Role::Device, &salt) else { return };
    assert_eq!(fresh.open(&sealed).as_deref(), Some(data));
});
