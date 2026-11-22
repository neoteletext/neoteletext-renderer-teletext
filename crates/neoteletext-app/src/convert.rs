//! Converting between formats (REQ-INP-014, REQ-INP-018), and stored
//! pages back to page files for `neottx convert --to tti`: display pages with
//! their packets 26 to 28, enhancement pages coded by their page coding,
//! and each magazine's packets M/29 on its page mFF (REQ-INP-023).

use crate::input::{self, Options};
use crate::{Failure, exit};
use neoteletext_core::types::{PageAddress, SubCode};
use neoteletext_formats::Item;
use neoteletext_formats::page::PageFile;
use std::fs::File;
use std::io::Write;
use std::path::Path;

#[cfg(feature = "live")]
mod channel;
mod pages;
pub mod scripts;

pub use pages::{enhancement_page_file, magazine_page_file, page_file, session_page_files};

/// Conversion targets (REQ-CLI-001 `convert`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// T42 packets.
    T42,
    /// TTI page files.
    Tti,
    /// edit.tf page addresses (REQ-INP-016), one page a line, each a web
    /// address whose fragment holds the page, as the editor opens it.
    Edittf,
    /// A static channel's folder (DEC-2413): page files, page folders of
    /// sub-page files with their lists in parts, and the bundle. The output
    /// names the folder.
    Channel,
}

/// The web address an edit.tf page address follows: the editor reads the
/// page from the fragment (REQ-INP-016), and the reader ignores what
/// comes before the `#`.
pub const EDITTF_ADDRESS_PREFIX: &[u8] = b"https://edit.tf/#";

/// Converts the input to `to`, written to `output`; with a filter, only
/// that page, and with a sub-code other than `SubCode::ANY` only that
/// sub-page (REQ-INP-014, REQ-INP-018). The output and the input are
/// opened, then the sandbox is applied, before the input is parsed
/// (REQ-SEC-017). For [`Target::Channel`], `output` is the channel's
/// folder.
///
/// # Errors
/// A [`Failure`]: the exit status and the message for the user (DEC-2451),
/// when an input or output cannot be opened, the sandbox cannot be applied,
/// the input holds no teletext, or the page asked for is not in it.
pub fn convert(
    options: &Options,
    output: &Path,
    to: Target,
    filter: Option<(PageAddress, SubCode)>,
) -> Result<(), Failure> {
    if to == Target::Channel {
        return to_channel(options, output, filter);
    }
    let file = File::create(output).map_err(|error| (exit::INPUT, format!("{}: {error}", output.display())))?;
    match to {
        Target::T42 => {
            let wanted = |page: &PageFile| {
                filter.is_none_or(|(address, subcode)| {
                    page.address == address && (subcode.is_any() || page.subcode == subcode)
                })
            };
            let filter = neoteletext_formats::write::PacketFilter {
                magazine: filter.map(|(address, _)| address.magazine),
                page: filter.map(|(address, _)| address.page),
                subcode: filter.map(|(_, subcode)| subcode).filter(|subcode| !subcode.is_any()),
            };
            let mut writer = neoteletext_formats::write::T42Writer::with_filter(std::io::BufWriter::new(file), filter);
            let mut input = input::open(options)?;
            // REQ-SEC-017: the input and the output are open; nothing else is.
            input::sandbox(options, None)?;
            // Page files come as pages, so that they can be sent in the
            // order of Annex B.7 (REQ-INP-024); packets keep the order they
            // arrived in, which is the broadcast's own.
            let mut reader = input::reader(options, false);
            let mut pages: Vec<PageFile> = Vec::new();
            let mut failure = None;
            let trace = options.verbose >= input::TRACE_VERBOSITY;
            input::pump(input.as_mut(), reader.as_mut(), &mut |item| match item {
                Item::Packet { packet, .. } => {
                    // REQ-CLI-002: the packet trace, with no session here.
                    if trace {
                        eprintln!("neottx: {}", crate::packet_trace::line(&packet));
                    }
                    if let Err(error) = writer.write_packet(&packet) {
                        failure = Some(error);
                    }
                }
                Item::Page(page) if wanted(page) => pages.push(page.clone()),
                _ => {}
            })?;
            if let Some(error) = failure {
                return Err((exit::INPUT, error.to_string()));
            }
            let references: Vec<&PageFile> = pages.iter().collect();
            writer.write_pages(&references).map_err(|error| (exit::INPUT, error.to_string()))?;
            // A page file's `JS` line becomes a SCRIPT_REF record after the
            // pages (DEC-7287 item 10); a record among a T42 input's packets
            // is one of the packets already written.
            let mut out = writer.into_inner();
            scripts::write_records(&pages, &mut out)?;
            out.flush().map_err(|error| (exit::INPUT, error.to_string()))
        }
        Target::Tti => {
            let mut named = scripts::Scripts::new();
            let session = if input::is_live(&options.input) {
                // A live channel runs no script (DEC-7282 item 10).
                input::load_sandboxed(options, None, || input::sandbox(options, None))?
            } else {
                let mut input = input::open(options)?;
                // REQ-SEC-017: the input and the output are open; nothing else is.
                input::sandbox(options, None)?;
                // The decoder's page model carries no script, so each is
                // read beside it as the input passes (TODO-7343, TODO-7329).
                let mut tap = scripts::Tap::new(input.as_mut(), input::reader(options, false), &mut named);
                input::load_from(options, &mut tap)?
            };
            let mut pages = session_page_files(&session, filter);
            named.apply(&mut pages)?;
            let references: Vec<&PageFile> = pages.iter().collect();
            let mut out = std::io::BufWriter::new(file);
            neoteletext_formats::write::write_tti(&references, &mut out)
                .map_err(|error| (exit::INPUT, error.to_string()))?;
            out.flush().map_err(|error| (exit::INPUT, error.to_string()))
        }
        Target::Edittf => {
            let session = input::load(options)?;
            let pages = session_page_files(&session, filter);
            let mut out = std::io::BufWriter::new(file);
            let mut failure = None;
            for page in &pages {
                let mut write = |bytes: &[u8]| {
                    if failure.is_none() {
                        failure = out.write_all(bytes).err();
                    }
                };
                write(EDITTF_ADDRESS_PREFIX);
                neoteletext_formats::edittf::write(page, &mut write);
                write(b"\n");
            }
            if let Some(error) = failure {
                return Err((exit::INPUT, error.to_string()));
            }
            out.flush().map_err(|error| (exit::INPUT, error.to_string()))
        }
        Target::Channel => to_channel(options, output, filter),
    }
}

/// A channel's folder, laid out by the web module (DEC-2413).
#[cfg(feature = "live")]
fn to_channel(options: &Options, folder: &Path, filter: Option<(PageAddress, SubCode)>) -> Result<(), Failure> {
    channel::convert(options, folder, filter)
}

/// Writes pages already made as a channel's folder at `folder`, laid out as
/// [`convert`] with [`Target::Channel`] lays the input's out, never writing
/// over a file that is there (renderer parity PAR-10).
///
/// # Errors
/// A page the layout refuses, or a file that cannot be written.
#[cfg(feature = "live")]
pub fn write_channel(folder: &Path, pages: &[PageFile]) -> Result<(), Failure> {
    channel::write_pages(folder, pages)
}

/// [`write_channel`] in a build without the `live` feature, which has no
/// web module to lay a channel out with (decision E.61).
///
/// # Errors
/// Always: the channel's folder is not in this build.
#[cfg(not(feature = "live"))]
pub fn write_channel(_folder: &Path, _pages: &[PageFile]) -> Result<(), Failure> {
    Err(crate::not_in_build("a channel's folder", "live"))
}

/// A build without the `live` feature has no web module to lay a channel
/// out with (decision E.61).
#[cfg(not(feature = "live"))]
fn to_channel(_options: &Options, _folder: &Path, _filter: Option<(PageAddress, SubCode)>) -> Result<(), Failure> {
    Err(crate::not_in_build("a channel's folder", "live"))
}

#[cfg(test)]
mod tests;
