//! Tests of the Foundation types: addresses, sub-codes, control bits,
//! colours, font glyphs and the fixed-capacity vector.
#![allow(
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good"
)]

// The module is compiled for tests only (see the parent file); the
// attribute also marks this file as test code for `cargo xtask check-layers`.
#[cfg(test)]
use super::*;

#[test]
fn magazine_zero_is_eight() {
    assert_eq!(Magazine::from_bits(0).number(), 8);
    assert_eq!(Magazine::from_bits(3).number(), 3);
    assert_eq!(Magazine::new(8).unwrap().bits(), 0);
    assert!(Magazine::new(0).is_none());
    assert!(Magazine::new(9).is_none());
}

#[test]
fn page_addresses_round_trip() {
    let address = PageAddress::from_mpp(0x8FF).unwrap();
    assert_eq!(address.mpp(), 0x8FF);
    assert_eq!(&address.ascii(), b"8FF");
    assert!(!address.page.is_decimal());
    assert!(PageAddress::from_mpp(0x100).unwrap().page.is_decimal());
    assert!(PageAddress::from_mpp(0x900).is_none());
    assert!(PageAddress::from_mpp(0x0A0).is_none());
}

#[test]
fn national_index_follows_e21() {
    // France 2 page 888: C12=1, C13=0, C14=0 gives index 4 (French).
    assert_eq!(ControlBits(1 << 12).national_index(), 4);
    // Italian subtitles: C12=0, C13=1, C14=1 gives index 3.
    assert_eq!(ControlBits((1 << 13) | (1 << 14)).national_index(), 3);
}

#[test]
fn fixed_vec_basics() {
    let mut vec: FixedVec<u8, 3> = FixedVec::new(0);
    assert!(vec.push(1) && vec.push(2) && vec.push(3));
    assert!(!vec.push(4));
    assert_eq!(vec.remove(0), Some(1));
    assert_eq!(vec.as_slice(), &[2, 3]);
    assert_eq!(vec.pop(), Some(3));
    assert_eq!(vec.len(), 1);
}

/// REQ-GEN-002: two vectors are equal when their items are, whatever the
/// unused slots hold; an emptied vector is empty again.
#[test]
fn fixed_vec_equality_ignores_unused_slots() {
    let mut zeros: FixedVec<u8, 3> = FixedVec::new(0);
    let mut nines: FixedVec<u8, 3> = FixedVec::new(9);
    assert!(zeros.is_empty());
    assert_eq!(zeros, nines);
    assert!(zeros.push(1) && nines.push(1));
    assert_eq!(zeros, nines);
    assert!(nines.push(2));
    assert_ne!(zeros, nines);
    nines.clear();
    assert!(nines.is_empty() && !zeros.is_empty());
}

// DEC-7287 item 9: a script name is 1 to 64 letters, digits, hyphens and
// underscores, then `.js`.
#[test]
fn a_script_name_is_a_file_name_in_the_one_form() {
    use crate::consts::{MAX_SCRIPT_NAME, MAX_SCRIPT_STEM, MIN_SCRIPT_NAME};
    for good in ["a.js", "channel.js", "101.js", "tides-2.js", "Boat_9.js", "-.js", "_.js"] {
        let name = ScriptName::parse(good.as_bytes()).unwrap();
        assert_eq!(name.as_str(), good);
        assert_eq!(name.as_bytes(), good.as_bytes());
    }
    let longest = [&[b'a'; MAX_SCRIPT_STEM][..], b".js"].concat();
    assert_eq!(longest.len(), MAX_SCRIPT_NAME);
    assert_eq!(ScriptName::parse(&longest).unwrap().as_bytes(), &longest[..]);
    let too_long = [&[b'a'; MAX_SCRIPT_STEM + 1][..], b".js"].concat();
    assert!(ScriptName::parse(&too_long).is_none());
    assert_eq!(MIN_SCRIPT_NAME, 4);
    assert_eq!(MAX_SCRIPT_NAME, 67);
    for bad in [
        "",
        ".js",
        "js",
        "a",
        "a.JS",
        "a.Js",
        "a.js ",
        " a.js",
        "a.js\n",
        "a.mjs",
        "a.json",
        "a.js.js",
        "a..js",
        "caf\u{e9}.js",
        "a b.js",
        "a\0.js",
        "a+b.js",
        "a~b.js",
        "a,b.js",
        "a=b.js",
        "a&b.js",
        "a@b.js",
    ] {
        assert!(ScriptName::parse(bad.as_bytes()).is_none(), "{bad:?}");
    }
}

// DEC-7264 item 5: a script name can never resolve outside the channel's
// folder, since nothing that could leave it is in the grammar.
#[test]
fn a_script_name_holds_nothing_that_could_leave_its_folder() {
    for bad in [
        "../a.js",
        "a/b.js",
        "/a.js",
        "a\\b.js",
        "..js",
        "...js",
        "./a.js",
        "a%2Fb.js",
        "a%2fb.js",
        "%2E%2E.js",
        "a%5Cb.js",
        "a.js?x",
        "a.js?x.js",
        "a.js#x",
        "a.js#x.js",
        "a;b.js",
        "a.js;x.js",
        "http://h/a.js",
        "//h/a.js",
        "a:b.js",
        "h:a.js",
    ] {
        assert!(ScriptName::parse(bad.as_bytes()).is_none(), "{bad:?}");
    }
    // Every byte but the grammar's own is refused, wherever it stands.
    for byte in 0..=u8::MAX {
        let allowed = byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
        for text in [[byte, b'a'], [b'a', byte]] {
            let name = [&text[..], b".js"].concat();
            assert_eq!(ScriptName::parse(&name).is_some(), allowed, "{name:?}");
        }
    }
}

// Independent review of work package C1 (TODO-7290): names that look like
// a script name, or that a server's file system might read as one, are
// refused byte for byte. Unicode look-alikes of the slash, the dot and the
// letters; a NUL wherever it stands; trailing dots and spaces, which some
// file systems drop; and the encoded forms at two levels.
#[test]
fn a_script_name_refuses_look_alikes_and_what_file_systems_drop() {
    for bad in [
        "a\u{2215}b.js", // division slash
        "a\u{2044}b.js", // fraction slash
        "a\u{ff0f}b.js", // fullwidth solidus
        "a\u{ff3c}b.js", // fullwidth reverse solidus
        "a\u{2024}js",   // one dot leader in place of the dot
        "a\u{ff0e}js",   // fullwidth full stop in place of the dot
        "a.j\u{455}",    // Cyrillic dze for s
        "\u{430}.js",    // Cyrillic a
        "a.\u{ff4a}s",   // fullwidth j
        "a\u{200b}.js",  // zero-width space
        "\u{feff}a.js",  // byte order mark
        "a\u{0}.js",
        "a.js\u{0}",
        "\u{0}a.js",
        "a.js\u{0}.js",
        "a.js.",
        "a.js..",
        "a.js ",
        "a.js. ",
        "a .js",
        "a.js\t",
        "a.js\r",
        "a%252Fb.js",
        "%252e%252e.js",
        "a.js%00",
        "a%00.js",
        "a.js::$DATA",
        "a.js:x",
        "A.JS",
    ] {
        assert!(ScriptName::parse(bad.as_bytes()).is_none(), "{bad:?}");
    }
    // Case is kept exactly, and two names that differ only in case are two
    // names: neither is the other.
    let (upper, lower) = (ScriptName::parse(b"Boat.js").unwrap(), ScriptName::parse(b"boat.js").unwrap());
    assert_ne!(upper, lower);
    assert_eq!(upper.as_str(), "Boat.js");
}

// A name of every length from the shortest to the longest is read, and its
// bytes are exactly the bytes given; one longer and one shorter are not.
#[test]
fn a_script_name_is_read_at_every_length_and_no_other() {
    use crate::consts::{MAX_SCRIPT_STEM, MIN_SCRIPT_STEM};
    for stem in MIN_SCRIPT_STEM..=MAX_SCRIPT_STEM {
        let text = [&std::vec![b'z'; stem][..], b".js"].concat();
        assert_eq!(ScriptName::parse(&text).map(|name| name.as_bytes().to_vec()), Some(text.clone()), "{stem}");
    }
    for stem in [0, MAX_SCRIPT_STEM + 1, MAX_SCRIPT_STEM + 2, 255, 256, 1024] {
        let text = [&std::vec![b'z'; stem][..], b".js"].concat();
        assert!(ScriptName::parse(&text).is_none(), "{stem}");
    }
}

// DEC-7649 item 1: a sound file's name is a script name's grammar with
// `.ttau` in place of `.js`: 1 to 64 letters, digits, hyphens and
// underscores, then `.ttau`, and nothing that could leave the folder.
#[test]
fn a_sound_name_is_a_script_names_grammar_with_ttau() {
    use crate::consts::{MAX_SOUND_NAME, MAX_SOUND_STEM, MIN_SOUND_NAME};
    for good in ["a.ttau", "sounds.ttau", "0265-05.ttau", "Boat_9.ttau", "-.ttau", "_.ttau"] {
        let name = SoundName::parse(good.as_bytes()).unwrap();
        assert_eq!(name.as_str(), good);
        assert_eq!(name.as_bytes(), good.as_bytes());
    }
    let longest = [&[b'a'; MAX_SOUND_STEM][..], b".ttau"].concat();
    assert_eq!(longest.len(), MAX_SOUND_NAME);
    assert_eq!(SoundName::parse(&longest).unwrap().as_bytes(), &longest[..]);
    let too_long = [&[b'a'; MAX_SOUND_STEM + 1][..], b".ttau"].concat();
    assert!(SoundName::parse(&too_long).is_none());
    assert_eq!((MIN_SOUND_NAME, MAX_SOUND_NAME), (6, 69));
    for bad in [
        "",
        ".ttau",
        "ttau",
        "a",
        "a.js",
        "a.TTAU",
        "a.Ttau",
        "a.ttau ",
        " a.ttau",
        "a.ttau\n",
        "a.tta",
        "a.ttaux",
        "a.ttau.ttau",
        "a..ttau",
        "../a.ttau",
        "a/b.ttau",
        "/a.ttau",
        "a\\b.ttau",
        "a%2Fb.ttau",
        "a.ttau?x",
        "a.ttau#x",
        "a;b.ttau",
        "a:b.ttau",
        "http://h/a.ttau",
        "caf\u{e9}.ttau",
        "a\u{2215}b.ttau",
        "a\u{0}.ttau",
    ] {
        assert!(SoundName::parse(bad.as_bytes()).is_none(), "{bad:?}");
    }
    for byte in 0..=u8::MAX {
        let allowed = byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
        for text in [[byte, b'a'], [b'a', byte]] {
            let name = [&text[..], b".ttau"].concat();
            assert_eq!(SoundName::parse(&name).is_some(), allowed, "{name:?}");
        }
    }
    // A script's name is never a sound file's, nor the other way round.
    assert!(SoundName::parse(b"a.js").is_none() && ScriptName::parse(b"a.ttau").is_none());
}
