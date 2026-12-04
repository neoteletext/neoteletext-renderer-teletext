//! Security policy: every security decision as a pure function, asked by
//! the layers that need it (ARCHITECTURE.md section 8 rule 4, REQ-SEC-001).
//! No other module reimplements these decisions.

use crate::consts::{RECEIVER_COLUMNS, STATUS_COLUMNS};

/// True when a row-0 column belongs to the receiver alone (REQ-SEC-005):
/// columns 0 to 7, where a header carries its 8 control bytes and no
/// display data (EN 300 706 clause 12.1, Table 25), and where the receiver
/// writes its status (decision E.10).
#[must_use]
pub const fn is_receiver_column(row: usize, column: usize) -> bool {
    row == 0 && column < RECEIVER_COLUMNS
}

/// Columns of the security indicator: the receiver status area.
pub const INDICATOR_COLUMNS: usize = STATUS_COLUMNS;

/// The parts of an origin the policy compares (REQ-WEB-015). Hosts are
/// already normalised to lower case by the address parser.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OriginParts<'a> {
    /// The connection is encrypted (https or wss).
    pub secure: bool,
    /// The host.
    pub host: &'a str,
    /// The port, with the scheme's default filled in.
    pub port: u16,
}

/// True when two origins are the same (REQ-WEB-015): scheme security, host
/// and port all equal; ws and wss count as http and https.
#[must_use]
pub fn same_origin(a: OriginParts<'_>, b: OriginParts<'_>) -> bool {
    a.secure == b.secure && a.port == b.port && a.host.eq_ignore_ascii_case(b.host)
}

/// True when moving from `from` to `to` would downgrade a service first
/// reached over encryption (REQ-SEC-007). The rule applies to the host
/// whatever the scheme.
#[must_use]
pub fn is_downgrade(from_secure: bool, to: OriginParts<'_>, host: &str) -> bool {
    from_secure && !to.secure && to.host.eq_ignore_ascii_case(host)
}

/// True when a character may be written to a terminal or text file
/// (REQ-SEC-010): no C0 or C1 control, no DEL, no bidirectional control.
#[must_use]
pub const fn is_safe_output_char(c: char) -> bool {
    let value = c as u32;
    !(value < 0x20
        || value == 0x7F
        || (value >= 0x80 && value <= 0x9F)
        || value == 0x061C
        || value == 0x200E
        || value == 0x200F
        || (value >= 0x202A && value <= 0x202E)
        || (value >= 0x2066 && value <= 0x2069))
}

/// True when a byte may appear in a file name derived from received
/// content (REQ-SEC-010): letters, digits, hyphen, underscore and full stop
/// only, so no path separator can appear.
#[must_use]
pub const fn is_safe_file_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b'.'
}

#[cfg(test)]
mod tests;
