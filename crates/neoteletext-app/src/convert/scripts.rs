//! A sub-page's script through `neottx convert` (neoteletext-common's
//! DEC-7255; DEC-7287 item 10; TODO-7329, TODO-7343): a TTI file names it by
//! a `JS` line and a T42 file by a `SCRIPT_REF` record, and a conversion
//! keeps it in every direction.
//!
//! The page encoder and the decoder's page model carry no script, so the
//! command reads the names beside them: from the page files a TTI input
//! gives, and from the records among a T42 input's packets.
//!
//! The module is public so that this reader of outside input can be driven
//! without a file and without a decoder session, whose stores are leaked
//! for the life of the process and so cannot be made once for each input
//! of a fuzzer (TODO-7436). The command itself is its only other caller.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};

use neoteletext_core::types::ScriptName;
use neoteletext_formats::Item;
use neoteletext_formats::detect::AutoReader;
use neoteletext_formats::item::Reader;
use neoteletext_formats::page::PageFile;

use crate::{Failure, exit};

/// The most sub-pages whose script one conversion keeps: every sub-page a
/// channel's entry file may name a script for
/// (`neoteletext_web::scripts::MAX_SCRIPT_PAGES`, which a build without the
/// web module cannot name), sixteen times over, so that no input a person
/// writes meets it while a hostile one cannot fill memory with names.
pub const MAX_SCRIPTS_KEPT: usize = 16 * 800;

/// The audio service the record is written on, as a static channel's
/// records are (DOC-1951: packets 4/31 of service 0).
#[cfg(feature = "live")]
const RECORD_SERVICE: u8 = 0;

/// The scripts an input names, by page and sub-code.
pub struct Scripts {
    found: BTreeMap<(u16, u16), ScriptName>,
    /// More were named than are kept.
    over: bool,
    #[cfg(feature = "live")]
    records: Box<neoteletext_web::records::RecordReader>,
}

impl Default for Scripts {
    fn default() -> Self {
        Self::new()
    }
}

impl Scripts {
    /// No script yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            found: BTreeMap::new(),
            over: false,
            #[cfg(feature = "live")]
            records: Box::new(neoteletext_web::records::RecordReader::new()),
        }
    }

    fn keep(&mut self, key: (u16, u16), name: ScriptName) {
        if self.found.len() >= MAX_SCRIPTS_KEPT && !self.found.contains_key(&key) {
            self.over = true;
            return;
        }
        // The later of two for one sub-page is the one used (DEC-7287 item 10).
        self.found.insert(key, name);
    }

    /// Takes the script an item of the input names, if it names one.
    fn note(&mut self, item: &Item<'_>) {
        match item {
            Item::Page(page) => {
                if let Some(name) = page.script {
                    self.keep((page.address.mpp(), page.subcode.value()), name);
                }
            }
            #[cfg(feature = "live")]
            Item::Packet { packet, .. } => {
                use neoteletext_web::records::{ChannelRecord, Read};
                if let Read::Record(ChannelRecord::ScriptRef(record)) = self.records.push(packet) {
                    self.keep((record.page.mpp(), record.subcode.value()), record.name);
                }
            }
            _ => {}
        }
    }

    /// The scripts named so far: each page as its number, 0x100 to 0x8FF,
    /// its sub-code and the name last given for the two, in their order.
    pub fn named(&self) -> impl Iterator<Item = (u16, u16, ScriptName)> + '_ {
        self.found.iter().map(|(&(page, subcode), &name)| (page, subcode, name))
    }

    /// Whether the input named a script for more sub-pages than
    /// [`MAX_SCRIPTS_KEPT`], which [`Scripts::apply`] then refuses.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        self.over
    }

    /// Puts on each page the script the input named for it.
    ///
    /// # Errors
    /// When the input named more scripts than a conversion keeps: none is
    /// dropped silently.
    pub fn apply(&self, pages: &mut [PageFile]) -> Result<(), Failure> {
        if self.over {
            return Err((exit::INPUT, format!("the input names a script for more than {MAX_SCRIPTS_KEPT} sub-pages")));
        }
        for page in pages {
            if let Some(&name) = self.found.get(&(page.address.mpp(), page.subcode.value())) {
                page.script = Some(name);
            }
        }
        Ok(())
    }
}

/// The input as the session reads it, with every byte also given to a
/// reader of its own that looks only for scripts. The input is read once,
/// so standard input works, and nothing of it is held.
pub struct Tap<'a> {
    input: &'a mut dyn Read,
    reader: Box<AutoReader>,
    scripts: &'a mut Scripts,
    ended: bool,
}

impl<'a> Tap<'a> {
    /// A tap on `input` that notes in `scripts` each script `reader` finds.
    /// `reader` gives page files as pages, not as packets (`encode_pages`
    /// false). Read the tap to its end: the reader is told of the end by
    /// the read that returns 0.
    pub fn new(input: &'a mut dyn Read, reader: Box<AutoReader>, scripts: &'a mut Scripts) -> Self {
        Self { input, reader, scripts, ended: false }
    }
}

impl Read for Tap<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.input.read(buffer)?;
        let scripts = &mut *self.scripts;
        let mut out = |item: Item<'_>| scripts.note(&item);
        match buffer.get(..read) {
            Some(chunk) if read != 0 => self.reader.feed(chunk, &mut out),
            // The end of the input, said once to the reader.
            _ if !self.ended && !buffer.is_empty() => {
                self.ended = true;
                self.reader.finish(&mut out);
            }
            _ => {}
        }
        Ok(read)
    }
}

/// Writes a `SCRIPT_REF` record after the pages' packets for each page that
/// has a script.
///
/// # Errors
/// A record the reader would refuse, or the writer's error.
#[cfg(feature = "live")]
pub fn write_records(pages: &[PageFile], out: &mut dyn Write) -> Result<(), Failure> {
    use neoteletext_web::records::script_ref::{ScriptRefRecord, encode};
    let mut record_id = 0_u8;
    for page in pages {
        let Some(name) = page.script else { continue };
        let record = ScriptRefRecord { page: page.address, subcode: page.subcode, name };
        let mut failure = None;
        encode(record, RECORD_SERVICE, record_id, &mut |packet| {
            if failure.is_none() {
                failure = out.write_all(&packet.bytes).err();
            }
        })
        .map_err(|fault| {
            (exit::INPUT, format!("page {:03X}: its script cannot be written: {fault:?}", page.address.mpp()))
        })?;
        if let Some(error) = failure {
            return Err((exit::INPUT, error.to_string()));
        }
        record_id = record_id.wrapping_add(1);
    }
    Ok(())
}

/// [`write_records`] in a build without the `live` feature, which has no
/// channel records (decision E.61): a page's script is refused, not dropped.
///
/// # Errors
/// When a page has a script.
#[cfg(not(feature = "live"))]
pub fn write_records(pages: &[PageFile], _out: &mut dyn Write) -> Result<(), Failure> {
    if pages.iter().any(|page| page.script.is_some()) {
        return Err(crate::not_in_build("a page's script as a SCRIPT_REF record", "live"));
    }
    Ok(())
}
