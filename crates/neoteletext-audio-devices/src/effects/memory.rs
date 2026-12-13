//! The bound on effect memory, enforced as a sum and sized from the
//! machine's memory (`neoteletext-common/docs/audio/effects.md`, EFX-10;
//! `script-api.md` section 10.6, `MOST_EFFECT_BYTES`, and section 3.5.13,
//! gap M8; DEC-7904 item 14).
//!
//! [`super::MOST_EFFECT_BYTES`] is the bound on oldvga, the reference
//! machine. A process that holds effects sizes its own bound from the
//! memory of the machine it runs on by the same rule
//! ([`most_effect_bytes`]) and keeps an [`EffectMemory`]: each effect's
//! storage ([`super::Storage::bytes`]) is admitted against what the others
//! already hold before anything is allocated, and given back when the effect
//! ends. A start that would pass the bound is refused, and its sources play
//! dry (EFX-10). Nothing here allocates.

use super::{EFFECT_MEMORY_PERCENT, MEBIBYTE, MOST_EFFECT_BYTES, PERCENT, REFERENCE_MEMORY_MEBIBYTES, Storage};

/// The most bytes the effects of one process may hold together on a
/// machine of `memory_bytes`: the largest power of two within
/// `EFFECT_MEMORY_PERCENT` (one per cent) of it, the rule that gives
/// [`MOST_EFFECT_BYTES`] on oldvga (DEC-7769 item 10). A machine too small
/// for even one byte of share gets 0, and holds no effect.
///
/// `memory_bytes` is a `usize` because the effects are held in the
/// process's own address space: a process whose machine has more memory
/// than a `usize` counts, such as a 32-bit process on a machine of more than
/// 4 GiB, passes `usize::MAX`, and holds 32 MiB on 32 bits (DEC-8103).
#[must_use]
pub const fn most_effect_bytes(memory_bytes: usize) -> usize {
    let Some(share) = memory_bytes.saturating_mul(EFFECT_MEMORY_PERCENT).checked_div(PERCENT) else { return 0 };
    if share == 0 {
        return 0;
    }
    // The highest set bit of the share: a power of two within it, and
    // more than half of it.
    let highest = usize::BITS.saturating_sub(1).saturating_sub(share.leading_zeros());
    match 1_usize.checked_shl(highest) {
        Some(bytes) => bytes,
        None => 0,
    }
}

// The rule gives the reference machine's bound exactly.
const _: () = assert!(most_effect_bytes(REFERENCE_MEMORY_MEBIBYTES * MEBIBYTE) == MOST_EFFECT_BYTES);

/// The bytes of memory the effects of one process hold, against the most
/// they may hold together (EFX-10): a sum, not a count of effects and not
/// a cap on any family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EffectMemory {
    /// The most the effects may hold together.
    most: usize,
    /// What the effects admitted and not yet released hold.
    held: usize,
}

impl EffectMemory {
    /// No effect held, against a bound of `most` bytes.
    #[must_use]
    pub const fn new(most: usize) -> Self {
        Self { most, held: 0 }
    }

    /// No effect held, against the bound of a machine of `memory_bytes`
    /// ([`most_effect_bytes`]).
    #[must_use]
    pub const fn for_machine(memory_bytes: usize) -> Self {
        Self::new(most_effect_bytes(memory_bytes))
    }

    /// Admits an effect of `storage` if the effects held and it fit the
    /// bound together, and answers its bytes, which the caller gives back
    /// with [`EffectMemory::release`] when the effect ends; `None`, holding
    /// nothing more, when they would not fit or its size passes a `usize`.
    /// Called before the storage is allocated, since a setup block that
    /// sizes it comes from a page's channel.
    pub fn admit(&mut self, storage: Storage) -> Option<usize> {
        let bytes = storage.bytes()?;
        let total = self.held.checked_add(bytes).filter(|&total| total <= self.most)?;
        self.held = total;
        Some(bytes)
    }

    /// Gives back the `bytes` an effect that ended was admitted with.
    pub const fn release(&mut self, bytes: usize) {
        self.held = self.held.saturating_sub(bytes);
    }

    /// What the effects held take.
    #[must_use]
    pub const fn held(&self) -> usize {
        self.held
    }

    /// The most they may take together.
    #[must_use]
    pub const fn most(&self) -> usize {
        self.most
    }
}
