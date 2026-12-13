//! The bound on effect memory as a sum, sized from the machine's memory
//! (effects.md EFX-10; `neoteletext-common/docs/script-api.md` section
//! 10.6, `MOST_EFFECT_BYTES`, and section 3.5.13, gap M8; DEC-7904 item
//! 14). Before it the engine published only oldvga's figure, and every
//! process that held effects kept its own sum.

#![cfg(feature = "effects")]

use neoteletext_audio_devices::effects::{EffectMemory, MOST_EFFECT_BYTES, Storage, most_effect_bytes};

/// Bytes in a mebibyte.
const MEBIBYTE: usize = 1 << 20;
/// oldvga's memory, the reference machine (DEC-7769 item 10).
const OLDVGA: usize = 3_290 * MEBIBYTE;
/// A desktop of 32 GiB. Only a 64-bit process can be given it: the effects
/// a process holds are in its own address space, so a 32-bit process's
/// machine memory is at most `usize::MAX` (DEC-8103).
#[cfg(target_pointer_width = "64")]
const DESKTOP: usize = 32 * 1024 * MEBIBYTE;

// Verifies gap M8: the bound follows the machine, by the rule that gives
// MOST_EFFECT_BYTES on oldvga (the largest power of two within one per
// cent); a machine with no share holds none, and a machine past what a
// usize counts holds a power of two.
#[test]
fn the_bound_is_sized_from_the_machines_memory() {
    assert_eq!(most_effect_bytes(OLDVGA), MOST_EFFECT_BYTES);
    assert_eq!(most_effect_bytes(99), 0);
    assert_eq!(most_effect_bytes(100), 1);
    assert_eq!(most_effect_bytes(usize::MAX).count_ones(), 1);
}

// Verifies gap M8 on a 64-bit machine: a desktop of 32 GiB holds 256 MiB of
// effects.
#[cfg(target_pointer_width = "64")]
#[test]
fn a_desktop_of_32_gibibytes_holds_256_mebibytes() {
    assert_eq!(most_effect_bytes(DESKTOP), 256 * MEBIBYTE);
}

// Verifies gap M8 in a 32-bit process (DEC-8103): its port passes a machine
// of more than 4 GiB as `usize::MAX`, and one per cent of the 4 GiB it can
// address, to a power of two, is 32 MiB, oldvga's bound.
#[cfg(target_pointer_width = "32")]
#[test]
fn a_32_bit_process_on_a_larger_machine_holds_32_mebibytes() {
    assert_eq!(most_effect_bytes(usize::MAX), 32 * MEBIBYTE);
}

// Verifies EFX-10 enforced as a sum (gap M8): effects are admitted while
// together they fit, the one that would pass the bound is refused and
// holds nothing, and what an ended effect gave back admits another.
#[test]
fn effects_are_admitted_while_their_sum_fits() {
    let mut memory = EffectMemory::new(1_000);
    // 100 cells of 2 bytes and 50 words of 4: 400 bytes.
    let echo = Storage { cells: 100, words: 50 };
    assert_eq!(memory.admit(echo), Some(400));
    assert_eq!(memory.admit(echo), Some(400));
    assert_eq!(memory.held(), 800);
    assert_eq!(memory.admit(echo), None, "1,200 bytes would pass the bound");
    assert_eq!(memory.held(), 800, "a refused effect holds nothing");
    assert_eq!(memory.admit(Storage { cells: 100, words: 0 }), Some(200), "exactly the bound fits");
    memory.release(400);
    assert_eq!(memory.admit(echo), Some(400));
    assert_eq!(memory.admit(Storage { cells: usize::MAX, words: 0 }), None, "a size past a usize");
    assert_eq!(EffectMemory::for_machine(OLDVGA).most(), MOST_EFFECT_BYTES);
}
