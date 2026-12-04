//! Tests of the security policy decisions (area SEC).

// The module is compiled for tests only (see the parent file); the
// attribute also marks this file as test code for `cargo xtask check-layers`.
#[cfg(test)]
use super::*;

#[test]
fn origins() {
    let page = OriginParts { secure: true, host: "example.org", port: 443 };
    let same = OriginParts { secure: true, host: "EXAMPLE.org", port: 443 };
    let plain = OriginParts { secure: false, host: "example.org", port: 80 };
    let other = OriginParts { secure: true, host: "other.example", port: 443 };
    assert!(same_origin(page, same));
    assert!(!same_origin(page, plain));
    assert!(!same_origin(page, other));
    assert!(is_downgrade(true, plain, "example.org"));
}

/// REQ-423: the allow-list keeps printable characters out of the strip list, and a file name byte is never a
/// path separator.
#[test]
fn output_sanitising() {
    assert!(is_safe_output_char('A') && is_safe_output_char('\u{1FB00}'));
    for unsafe_char in ['\u{1B}', '\u{7F}', '\u{9B}', '\u{202E}', '\u{2066}', '\n'] {
        assert!(!is_safe_output_char(unsafe_char));
    }
    assert!(!is_safe_file_name_byte(b'/') && !is_safe_file_name_byte(b'\\'));
}

/// REQ-SEC-005: row 0 columns 0 to 7 belong to the receiver alone; no
/// other row's columns do.
#[test]
fn receiver_columns_are_row_0_columns_0_to_7() {
    for column in 0..8 {
        assert!(is_receiver_column(0, column), "column {column}");
        assert!(!is_receiver_column(1, column), "row 1 column {column}");
    }
    assert!(!is_receiver_column(0, 8));
    assert!(!is_receiver_column(24, 0));
}

/// REQ-423: every C0 and C1 control character, DEL and every Unicode
/// bidirectional control the requirement names is refused, and the
/// characters beside each range are kept.
#[test]
fn every_character_the_requirement_strips_is_refused() {
    let stripped =
        (0x00..=0x1F).chain(0x7F..=0x9F).chain([0x061C, 0x200E, 0x200F]).chain(0x202A..=0x202E).chain(0x2066..=0x2069);
    for value in stripped {
        assert!(char::from_u32(value).is_some_and(|c| !is_safe_output_char(c)), "U+{value:04X}");
    }
    for value in [0x20, 0x7E, 0xA0, 0x061B, 0x061D, 0x200D, 0x2010, 0x2029, 0x202F, 0x2065, 0x206A] {
        assert!(char::from_u32(value).is_some_and(is_safe_output_char), "U+{value:04X}");
    }
}

/// REQ-423: a file name derived from received content is reduced to letters,
/// digits, hyphen, underscore and full stop, so it holds no path separator.
#[test]
fn a_safe_file_name_is_exactly_the_allow_list() {
    for byte in 0..=u8::MAX {
        let allowed = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.');
        assert_eq!(is_safe_file_name_byte(byte), allowed, "{byte:#04x}");
    }
}
