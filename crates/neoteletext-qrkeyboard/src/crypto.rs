//! The endpoints' cryptography, as qrkeyboard's `crypto.ts` defines it.
//!
//! - **Directional keys.** HKDF-SHA-256 over the 32-byte pairing secret,
//!   salted with the device's and then the phone's fresh 16-byte salts,
//!   gives one AES-256-GCM key each way (`qrkb/p2d/v2`, `qrkb/d2p/v2`).
//! - **Sealed frames.** Tag `0xE1`, a 12-byte nonce of four zero bytes and
//!   a 64-bit counter (NIST SP 800-38D section 8.2.1), the ciphertext and
//!   its 16-byte tag. A receiver takes each counter once and in order.
//! - **SPAKE2** (RFC 9382) on P-256 for pairing with a PIN: the device is
//!   A and uses M, the phone is B and uses N; the transcript binds the
//!   join code and the configuration hash, and HKDF derives the secret and
//!   the confirmation key.

use ring::rand::SecureRandom;
use subtle::ConstantTimeEq;

use crate::Error;

mod sealed;
mod spake2;

pub use sealed::{NONCE_BYTES, Opener, SEALED_OVERHEAD, Sealer, TAG_BYTES, TAG_SEALED};
pub use spake2::{Spake2, Spake2Result, password_scalar, random_scalar};

/// The pairing secret's bytes (`SECRET_BYTES`).
pub const SECRET_BYTES: usize = 32;
/// Each endpoint's salt (`SALT_BYTES`).
pub const SALT_BYTES: usize = 16;
/// An uncompressed P-256 point: 0x04, then x and y.
pub const SHARE_BYTES: usize = 65;
/// A confirmation: HMAC-SHA-256.
pub const CONFIRM_BYTES: usize = 32;

/// Which end of the pairing this is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// The screen: RFC 9382's A.
    Device,
    /// The phone: RFC 9382's B.
    Phone,
}

/// SHA-256's digest (FIPS 180-4 section 6.2).
pub const SHA256_BYTES: usize = 32;

// Each derived key and each confirmation is one SHA-256 digest long, so
// ring's own output lengths are the ones this module names.
const _: () = assert!(SECRET_BYTES == SHA256_BYTES && CONFIRM_BYTES == SHA256_BYTES);

/// SHA-256 of `bytes` (`WebCrypto`'s `digest("SHA-256", …)`).
#[must_use]
pub fn sha256(bytes: &[u8]) -> [u8; SHA256_BYTES] {
    let mut out = [0_u8; SHA256_BYTES];
    // `ring::digest::SHA256` gives `SHA256_BYTES` bytes, so every byte of
    // `out` is written.
    for (target, source) in out.iter_mut().zip(ring::digest::digest(&ring::digest::SHA256, bytes).as_ref()) {
        *target = *source;
    }
    out
}

/// HKDF-SHA-256 (RFC 5869) to one 32-byte key: extract with `salt`, expand
/// with `info`, as `WebCrypto`'s `deriveBits` with `HKDF` does. `None` only
/// if ring refuses the length, which it does not for one digest's worth
/// (RFC 5869 section 2.3 allows 255 digests).
pub(super) fn hkdf(salt: &[u8], secret: &[u8], info: &str) -> Option<[u8; SECRET_BYTES]> {
    let mut out = [0_u8; SECRET_BYTES];
    // `HKDF_SHA256` as the key type asks for the digest's length, which the
    // assertion above shows is `SECRET_BYTES`.
    ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, salt)
        .extract(secret)
        .expand(&[info.as_bytes()], ring::hkdf::HKDF_SHA256)
        .and_then(|key| key.fill(&mut out))
        .ok()?;
    Some(out)
}

/// HMAC-SHA-256 (RFC 2104) of `message` under `key`.
pub(super) fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; CONFIRM_BYTES] {
    let mut out = [0_u8; CONFIRM_BYTES];
    let tag = ring::hmac::sign(&ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key), message);
    for (target, source) in out.iter_mut().zip(tag.as_ref()) {
        *target = *source;
    }
    out
}

/// The two keys of a connection: `salt` is the device's salt then the
/// phone's (`deriveDirectionalKeys`). `None` only if ring refuses a key,
/// which it does not for these lengths.
#[must_use]
pub fn directional_keys(
    secret: &[u8; SECRET_BYTES],
    role: Role,
    salt: &[u8; 2 * SALT_BYTES],
) -> Option<(Sealer, Opener)> {
    let phone_to_device = hkdf(salt, secret, "qrkb/p2d/v2")?;
    let device_to_phone = hkdf(salt, secret, "qrkb/d2p/v2")?;
    let (send, receive) = match role {
        Role::Device => (device_to_phone, phone_to_device),
        Role::Phone => (phone_to_device, device_to_phone),
    };
    Some((Sealer::new(&send)?, Opener::new(&receive)?))
}

/// Whether two byte strings are equal, in time that does not depend on
/// where they differ.
///
/// `subtle`'s `ConstantTimeEq` (decision E.116 item 4): the compiler promises
/// nothing about the time of a plain comparison or fold, and `subtle` keeps
/// its comparison from being turned into one that stops at the first
/// difference. Strings of different lengths are unequal at once, since
/// their lengths are not secret.
#[must_use]
pub fn constant_time_equal(left: &[u8], right: &[u8]) -> bool {
    bool::from(left.ct_eq(right))
}

/// Random bytes from the operating system, through ring's `SystemRandom`,
/// which asks the operating system's own generator for every call and
/// keeps no state of its own.
///
/// # Errors
/// When the operating system has none to give.
pub fn random(bytes: &mut [u8]) -> Result<(), Error> {
    ring::rand::SystemRandom::new().fill(bytes).map_err(|error| Error::Network(format!("no random numbers: {error}")))
}

#[cfg(test)]
mod tests;
