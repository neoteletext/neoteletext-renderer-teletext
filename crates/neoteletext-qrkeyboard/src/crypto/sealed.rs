//! Sealed frames: AES-256-GCM with a counter nonce, each counter taken once
//! and in order (NIST SP 800-38D section 8.2.1).

use super::SECRET_BYTES;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};

/// AES-GCM's nonce: 96 bits (NIST SP 800-38D section 8.2).
pub const NONCE_BYTES: usize = 12;
/// AES-GCM's full-length tag (NIST SP 800-38D section 5.2.1.2).
pub const TAG_BYTES: usize = 16;
/// Where the counter starts in the nonce: after four zero bytes.
const COUNTER_OFFSET: usize = NONCE_BYTES - 8;
/// The sealed frame's tag (`TAG_SEALED`).
pub const TAG_SEALED: u8 = 0xE1;
/// A sealed frame's bytes beyond its plaintext.
pub const SEALED_OVERHEAD: usize = 1 + NONCE_BYTES + TAG_BYTES;

// ring's AES-256-GCM takes the key, the nonce and the tag this module
// names.
const _: () = assert!(NONCE_BYTES == ring::aead::NONCE_LEN && TAG_BYTES == ring::aead::MAX_TAG_LEN);

/// The AES-256-GCM key of one direction. ring's `LessSafeKey` leaves the
/// nonce to its caller: `Sealer` gives each counter once, and `Opener`
/// takes each once and in order. `None` only if ring refuses the key's
/// length, which it does not for `SECRET_BYTES`.
fn cipher(key: &[u8; SECRET_BYTES]) -> Option<LessSafeKey> {
    UnboundKey::new(&AES_256_GCM, key).ok().map(LessSafeKey::new)
}

fn nonce(counter: u64) -> [u8; NONCE_BYTES] {
    let mut nonce = [0_u8; NONCE_BYTES];
    for (target, source) in nonce.iter_mut().skip(COUNTER_OFFSET).zip(counter.to_be_bytes()) {
        *target = source;
    }
    nonce
}

/// Seals this side's frames with counter nonces (`FrameSealer`).
pub struct Sealer {
    cipher: LessSafeKey,
    counter: Option<u64>,
}

impl Sealer {
    pub(super) fn new(key: &[u8; SECRET_BYTES]) -> Option<Self> {
        Some(Self { cipher: cipher(key)?, counter: Some(0) })
    }

    /// One sealed frame, or `None` once the 2⁶⁴ counters are spent.
    pub fn seal(&mut self, plaintext: &[u8]) -> Option<Vec<u8>> {
        let counter = self.counter?;
        self.counter = counter.checked_add(1);
        let nonce = nonce(counter);
        let mut sealed = Vec::with_capacity(plaintext.len().saturating_add(TAG_BYTES));
        sealed.extend_from_slice(plaintext);
        // No additional data, as `crypto.ts` gives WebCrypto none.
        self.cipher.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::empty(), &mut sealed).ok()?;
        let mut frame = Vec::with_capacity(sealed.len().saturating_add(1 + NONCE_BYTES));
        frame.push(TAG_SEALED);
        frame.extend_from_slice(&nonce);
        frame.extend_from_slice(&sealed);
        Some(frame)
    }
}

/// Opens the peer's frames, each counter once and only in increasing
/// order (`FrameOpener`).
pub struct Opener {
    cipher: LessSafeKey,
    last: Option<u64>,
}

impl Opener {
    pub(super) fn new(key: &[u8; SECRET_BYTES]) -> Option<Self> {
        Some(Self { cipher: cipher(key)?, last: None })
    }

    /// The plaintext, or `None` for a frame that is not sealed, is forged,
    /// or repeats or goes back on a counter.
    pub fn open(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        let (&tag, rest) = frame.split_first()?;
        if tag != TAG_SEALED || rest.len() < NONCE_BYTES {
            return None;
        }
        let (nonce, sealed) = rest.split_at(NONCE_BYTES);
        let (zeros, counter) = nonce.split_at(COUNTER_OFFSET);
        if zeros.iter().any(|&byte| byte != 0) {
            return None;
        }
        let counter = u64::from_be_bytes(counter.try_into().ok()?);
        if self.last.is_some_and(|last| counter <= last) {
            return None;
        }
        let mut opened = sealed.to_vec();
        // ring checks the tag before it gives any plaintext, and refuses a
        // frame shorter than a tag.
        let length = self
            .cipher
            .open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, Aad::empty(), &mut opened)
            .ok()?
            .len();
        opened.truncate(length);
        // Advanced only after authentication, so a forged frame cannot
        // spend a counter.
        self.last = Some(counter);
        Some(opened)
    }
}
