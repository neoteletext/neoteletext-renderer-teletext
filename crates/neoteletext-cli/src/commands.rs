//! The `neottx` commands (REQ-CLI-001).

use crate::ansi::MosaicStyle;
use crate::args::{GraphicsChoice, RasterArgs};
use crate::command_line::Choice;
use crate::image::Scale;
use crate::terminal::{self, Display, TextArea};
pub use neoteletext_app::Failure;
use neoteletext_app::exit;
use neoteletext_app::sandbox::{self, Policy};
use neoteletext_app::session::Session;
use neoteletext_core::fsm::PageKey;
use neoteletext_core::level1::Grid;
use neoteletext_core::policy::is_safe_file_name_byte;
use neoteletext_core::types::{PageAddress, SubCode};
use neoteletext_web::map::Place;
use std::path::Path;

mod check;
mod contents;
mod convert;
mod fetch;
mod font;
mod html;
#[cfg(feature = "keyboard")]
mod keyboard;
mod list;
mod picture;
mod picture_convert;
mod probe;
#[cfg(feature = "keyboard")]
mod qr;
mod render;
mod rules_run;
mod sequence;
mod service_info;
mod services;
mod show;
mod slice;
mod sound;
mod text;
mod view;
mod write_text;

pub use check::check;
pub use contents::contents;
pub use convert::convert;
pub use fetch::fetch;
pub use font::{convert_font, font_library, font_sets};
pub use html::html;
#[cfg(feature = "keyboard")]
pub use keyboard::{KeyboardOptions, keyboard};
pub use list::list;
pub use picture::write_picture;
pub(crate) use picture_convert::MAX_REGIS_SOURCE_BYTES;
pub use picture_convert::{Crop, naplps_convert, regis_convert};
pub use probe::probe;
#[cfg(feature = "keyboard")]
pub use qr::qr;
pub use render::render;
pub use rules_run::{Picture, rules_run};
pub use sequence::MAX_SEQUENCE_TICKS;
pub use service_info::service_info;
pub use services::services;
pub use show::show;
pub use slice::{SliceGeometry, first_lines, slice, used_lines};
#[cfg(feature = "sound")]
pub use sound::sound_event_blocks;
pub use sound::{PLAYER_PACKETS_PER_SECOND, PackOptions, SoundOptions, sound, sound_check, sound_pack, sound_stream};
pub use text::text;
pub use view::view;
pub use write_text::{TextChoice, write_text};

/// The picture language of `write-text --picture` (renderer parity PAR-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureChoice {
    /// ReGIS.
    Regis,
    /// NAPLPS.
    Naplps,
}

/// Image file formats (REQ-RND-007).
#[derive(Clone, Copy, Debug)]
pub enum ImageFormat {
    /// Portable Network Graphics with alpha.
    Png,
    /// Binary Portable Pixmap.
    Ppm,
}

/// Conversion targets (REQ-CLI-001 `convert`).
#[derive(Clone, Copy, Debug)]
pub enum ConvertTarget {
    /// T42 packets.
    T42,
    /// TTI page files.
    Tti,
    /// edit.tf page addresses, one page a line (REQ-INP-016).
    Edittf,
    /// A static channel's folder: page files, sub-pages' files and their
    /// lists, and the bundle (DEC-2413).
    Channel,
}

impl PictureChoice {
    /// Every language, in the order of [`Self::CHOICES`].
    pub(crate) const ALL: [Self; 2] = [Self::Regis, Self::Naplps];
    /// Their names on the command line, and what they mean.
    pub(crate) const CHOICES: [Choice; 2] = [Choice::new("regis", "ReGIS"), Choice::new("naplps", "NAPLPS")];
}

impl ImageFormat {
    /// Every format, in the order of [`Self::CHOICES`].
    pub(crate) const ALL: [Self; 2] = [Self::Png, Self::Ppm];
    /// Their names on the command line, and what they mean.
    pub(crate) const CHOICES: [Choice; 2] =
        [Choice::new("png", "Portable Network Graphics with alpha"), Choice::new("ppm", "Binary Portable Pixmap")];
}

impl ConvertTarget {
    /// Every target, in the order of [`Self::CHOICES`].
    pub(crate) const ALL: [Self; 4] = [Self::T42, Self::Tti, Self::Edittf, Self::Channel];
    /// Their names on the command line, and what they mean.
    pub(crate) const CHOICES: [Choice; 4] = [
        Choice::new("t42", "T42 packets"),
        Choice::new("tti", "TTI page files"),
        Choice::new("edittf", "edit.tf page addresses, one page a line (REQ-INP-016)"),
        Choice::new(
            "channel",
            "A static channel's folder: page files, sub-pages' files and their lists, and the bundle (DEC-2413)",
        ),
    ];
}

/// What a page argument selects (REQ-CLI-003).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Selection {
    /// Every stored page.
    All,
    /// One page, optionally one sub-page.
    Page(PageAddress, SubCode),
}

impl Selection {
    /// The page, and the sub-page when one is named, to ask a live source
    /// for (DEC-7682 item 4): a sub-page named is fetched as the browser's
    /// agent fetches it, from its own file where its page has a folder.
    #[must_use]
    pub const fn page(self) -> Option<(PageAddress, SubCode)> {
        match self {
            Self::All => None,
            Self::Page(address, subcode) => Some((address, subcode)),
        }
    }
}

/// Parses `100`, `100/0003`, `8FF` or `all` (REQ-CLI-003): a page in the
/// URL map's own spelling (REQ-1693), read by the map.
pub fn parse_selection(text: &str) -> Result<Selection, Failure> {
    if text.eq_ignore_ascii_case("all") {
        return Ok(Selection::All);
    }
    match Place::read(text) {
        Some(Place::Page { page, subcode, parameters: None }) => {
            Ok(Selection::Page(page, subcode.unwrap_or(SubCode::ANY)))
        }
        _ => Err((exit::USAGE, format!("not a page number: {text:?} (expected e.g. 100 or 100/0003)"))),
    }
}

/// The pages a selection names, by key, so that building their grids may
/// update the session's statistics.
fn selected(session: &Session, selection: Selection) -> Result<Vec<PageKey>, Failure> {
    match selection {
        Selection::All => Ok(session
            .pages()
            .into_iter()
            .filter(|page| page.key.address.page.is_decimal())
            .map(|page| page.key)
            .collect()),
        Selection::Page(address, subcode) => session
            .page(address, subcode)
            .map(|page| vec![page.key])
            .ok_or_else(|| (exit::NOT_FOUND, format!("page {} not found", String::from_utf8_lossy(&address.ascii())))),
    }
}

/// The grid of a page that `selected` named.
fn grid_of(session: &mut Session, key: PageKey) -> Result<Grid, Failure> {
    session
        .grid(key, None)
        .ok_or_else(|| (exit::NOT_FOUND, format!("page {} not found", String::from_utf8_lossy(&key.address.ascii()))))
}

/// Applies the sandbox (REQ-SEC-017) with `writable` the one directory the
/// command may still write in; `no_sandbox` is `--no-sandbox`.
fn sandbox_writable(writable: Option<&Path>, no_sandbox: bool) -> Result<(), Failure> {
    sandbox::apply(Policy { writable_directory: writable, network: false, readable: &[] }, no_sandbox)
        .map_err(|error| (exit::INPUT, error.to_string()))
}

/// Applies the sandbox with nothing left to write and no network: every
/// file the command needs is already open (REQ-SEC-017).
pub(crate) fn sandbox_closed(no_sandbox: bool) -> Result<(), Failure> {
    sandbox_writable(None, no_sandbox)
}

fn mosaic_style(legacy: bool) -> MosaicStyle {
    if legacy { MosaicStyle::Legacy } else { MosaicStyle::Unicode16 }
}

fn display(choice: GraphicsChoice) -> Option<Display> {
    match choice {
        GraphicsChoice::Auto => None,
        GraphicsChoice::Kitty => Some(Display::Kitty),
        GraphicsChoice::Sixel => Some(Display::Sixel),
        GraphicsChoice::Iterm2 => Some(Display::Iterm2),
        GraphicsChoice::Text => Some(Display::Text),
    }
}

/// The scale: the one asked for, or the largest that fits `area` for a page
/// of `width` by `height` pixels, or 1.
fn scale_for(raster_args: &RasterArgs, area: Option<TextArea>, (width, height): (usize, usize)) -> Scale {
    let factor = if raster_args.scale > 0 {
        raster_args.scale
    } else {
        terminal::fit_scale(area, width, height, raster_args.aspect)
    };
    Scale { x: factor, y: factor, aspect: raster_args.aspect }
}

/// The failure to read or write `path`: the input exit status and the
/// path with the error, as every command words it (REQ-CLI-005).
pub(crate) fn io_failure(path: &Path, error: impl std::fmt::Display) -> Failure {
    (exit::INPUT, format!("{}: {error}", path.display()))
}

/// A file name for a page, from validated parts only (REQ-SEC-010).
fn page_file_name(key: PageKey, extension: &str) -> String {
    let name = format!("P{}-{:04X}.{extension}", String::from_utf8_lossy(&key.address.ascii()), key.subcode.value());
    name.bytes().filter(|&byte| is_safe_file_name_byte(byte)).map(char::from).collect()
}

/// A page number 100 to 8FF, as `--page` gives it to the commands that
/// write a page or its sound.
#[cfg(any(feature = "keyboard", feature = "sound", feature = "write-text"))]
fn page_number(text: &str) -> Result<u16, Failure> {
    match Place::read(text) {
        Some(Place::Page { page, subcode: None, parameters: None }) => Ok(page.mpp()),
        _ => Err((exit::USAGE, format!("{text}: not a page number 100 to 8FF"))),
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    reason = "a test reports a failure by panicking, so it uses `unwrap` on results it expects to be good"
)]
mod tests {
    use super::*;

    #[test]
    fn page_selection() {
        assert_eq!(parse_selection("all"), Ok(Selection::All));
        assert_eq!(parse_selection("100"), Ok(Selection::Page(PageAddress::from_mpp(0x100).unwrap(), SubCode::ANY)));
        assert_eq!(
            parse_selection("8FF/0003"),
            Ok(Selection::Page(PageAddress::from_mpp(0x8FF).unwrap(), SubCode::new(3)))
        );
        assert!(parse_selection("900").is_err());
        assert!(parse_selection("10").is_err());
        assert!(parse_selection("1g0").is_err());
        assert!(parse_selection("8FF:0003").is_err(), "not the map's spelling");
        assert!(parse_selection("100?a=1").is_err(), "parameters are an address's");
    }
}
