//! The problems and warnings a reader records on a page, for the page
//! checker (REQ-CLI-006) and the viewer.

/// Problems recorded on one page for the page checker.
pub const PAGE_ISSUES: usize = 16;

/// Problems a reader records on a page, for the page checker
/// (REQ-CLI-006) and the viewer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum IssueKind {
    /// More than four coloured `LN` links; the page has no links
    /// (Appendix E.2 rule 1).
    TooManyLinks,
    /// A key used twice; the page has no links (Appendix E.2 rule 1).
    RepeatedKey,
    /// An `LN` target that could not be read.
    BadLinkTarget,
    /// The withdrawn `TF` line, which named a page's font (decision E.111).
    WithdrawnCommand,
    /// A `CU` line that could not be read (REQ-INT-006).
    BadCursorLine,
    /// An `LG` line that was refused (REQ-INP-026).
    BadLogLine(crate::log::LogRefused),
    /// More `LG` lines than a page may carry (REQ-INP-026).
    TooManyLogLines,
    /// An `OL` row longer than the page; it was cut at the last column.
    RowTooLong,
    /// A `JS` line whose script name is not one (DEC-7287 items 9 and 10);
    /// the line names no script.
    BadScriptName,
    /// A `JS` line after the first of its page, which alone counts
    /// (DEC-7287 item 10).
    SecondScriptLine,
    /// A `JS` line on a page whose sub-code is 3F7F, which names no
    /// particular sub-page (EN 300 706 clause 9.6.1): a script belongs to
    /// one sub-page, and a `SCRIPT_REF` record names one by a sub-code of
    /// 0000 to 3F7E, so the line names no script (TODO-7436).
    ScriptWithoutSubPage,
}

/// The warnings, which a page may mark as considered with
/// `CK,considered,<name>` (REQ-CLI-006).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Warning {
    /// A same-service link whose page number is not in the page text
    /// (Appendix E.2 rule 5).
    PageNumberNotShown,
    /// A link to another service with no other route given (Appendix E.2
    /// rule 6).
    NoOtherRoute,
    /// Content in row 24 of a page with links, which the receiver replaces
    /// (REQ-NAV-011).
    HiddenContent,
}

impl Warning {
    /// Every warning.
    pub const ALL: [Self; 3] = [Self::PageNumberNotShown, Self::NoOtherRoute, Self::HiddenContent];

    /// The name used in `CK` lines and reports.
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::PageNumberNotShown => b"page-number-not-shown",
            Self::NoOtherRoute => b"no-other-route",
            Self::HiddenContent => b"hidden-content",
        }
    }

    /// The warning with a name, ignoring case.
    #[must_use]
    pub fn from_name(name: &[u8]) -> Option<Self> {
        Self::ALL.into_iter().find(|warning| warning.name().eq_ignore_ascii_case(name))
    }

    /// The warning's bit in [`PageFile::considered`](super::PageFile::considered).
    #[must_use]
    pub const fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// A problem and the line it was found on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct PageIssue {
    /// What was wrong.
    pub kind: IssueKind,
    /// The line of the file.
    pub line: u32,
}
