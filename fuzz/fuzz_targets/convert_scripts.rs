//! `neottx convert`'s reader and writer of scripts (neoteletext-common's
//! DEC-7255; DEC-7287 item 10; TODO-7329, TODO-7343, TODO-7354, TODO-7436;
//! REQ-TST-040): a TTI file names a sub-page's script by a `JS` line and a
//! T42 file by a `SCRIPT_REF` record, and the command reads them through a
//! `Tap` beside the decoder, puts them on its page files and writes them
//! back as records. The input is the fuzzer's, given to the tap in pieces
//! whose sizes it also chooses. Of every run the target holds:
//!
//! - nothing panics;
//! - the tap finds exactly what the same readers find in the whole input
//!   at once, the later of two names for one sub-page kept: the pieces an
//!   input arrives in change nothing;
//! - no name is kept for sub-code 3F7F, which no record can carry
//!   (TODO-7436);
//! - `apply` gives each page file the script named for its page and
//!   sub-code and no other, and none to a page file the input named none
//!   for;
//! - `write_records` writes one record for each page file with a script,
//!   which reads back as that page, sub-code and name, in order.
#![no_main]

use std::collections::BTreeMap;
use std::io::Read;

use libfuzzer_sys::fuzz_target;
use neoteletext_app::convert::scripts::{MAX_SCRIPTS_KEPT, Scripts, Tap, write_records};
use neoteletext_core::consts::PACKET_BYTES;
use neoteletext_core::packet::Packet;
use neoteletext_core::types::{PageAddress, ScriptName, SubCode};
use neoteletext_formats::detect::{AutoConfig, AutoReader};
use neoteletext_formats::item::{Item, Reader};
use neoteletext_formats::page::PageFile;
use neoteletext_web::records::{ChannelRecord, Read as RecordRead, RecordReader};

/// A sub-page as the scripts are keyed: page number with magazine, and
/// sub-code.
type Key = (u16, u16);

/// The sub-code that means any sub-page, which no `SCRIPT_REF` record
/// names (EN 300 706 clause 9.3.1.3; the engine's `SubCode::ANY`).
const ANY_SUBCODE: u16 = 0x3F7F;
/// The page of a page file the input names nothing for, when it does not.
const UNNAMED_PAGE: u16 = 0x8FF;

/// The format readers as the command builds the tap's: page files as pages.
fn reader() -> Box<AutoReader> {
    Box::new(AutoReader::new(AutoConfig { encode_pages: false, ..AutoConfig::default() }))
}

/// What the readers find in the whole input at once: the oracle.
fn named_at_once(data: &[u8]) -> (BTreeMap<Key, ScriptName>, bool) {
    let mut found = BTreeMap::new();
    let mut over = false;
    let mut records = Box::new(RecordReader::new());
    let mut keep = |key: Key, name: ScriptName| {
        if found.len() >= MAX_SCRIPTS_KEPT && !found.contains_key(&key) {
            over = true;
        } else {
            found.insert(key, name);
        }
    };
    let mut note = |item: Item<'_>| match item {
        Item::Page(page) => {
            if let Some(name) = page.script {
                keep((page.address.mpp(), page.subcode.value()), name);
            }
        }
        Item::Packet { packet, .. } => {
            if let RecordRead::Record(ChannelRecord::ScriptRef(record)) = records.push(&packet) {
                keep((record.page.mpp(), record.subcode.value()), record.name);
            }
        }
        _ => {}
    };
    let mut auto = reader();
    auto.feed(data, &mut note);
    auto.finish(&mut note);
    (found, over)
}

/// The input in pieces of the sizes the fuzzer chose, as a file or a pipe
/// gives it.
struct Pieces<'a> {
    data: &'a [u8],
    sizes: &'a [u8],
    at: usize,
}

impl Read for Pieces<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let size =
            self.sizes.get(self.at % self.sizes.len().max(1)).map_or(self.data.len(), |&size| usize::from(size) + 1);
        self.at = self.at.wrapping_add(1);
        let count = size.min(buffer.len()).min(self.data.len());
        let (head, rest) = self.data.split_at(count);
        buffer[..count].copy_from_slice(head);
        self.data = rest;
        Ok(count)
    }
}

/// A page file at `key`, as the decoder's page model gives the command one.
fn page_file(key: Key) -> Option<PageFile> {
    Some(PageFile { address: PageAddress::from_mpp(key.0)?, subcode: SubCode::new(key.1), ..PageFile::default() })
}

fuzz_target!(|data: &[u8]| {
    // The first byte says how many sizes of pieces follow; the rest is
    // the input.
    let Some((&count, rest)) = data.split_first() else { return };
    let (sizes, input) = rest.split_at(usize::from(count & 0x0F).min(rest.len()));

    let mut scripts = Scripts::new();
    let mut pieces = Pieces { data: input, sizes, at: 0 };
    {
        let mut tap = Tap::new(&mut pieces, reader(), &mut scripts);
        std::io::copy(&mut tap, &mut std::io::sink()).expect("reading bytes in memory does not fail");
    }
    let (expected, over) = named_at_once(input);
    let named: BTreeMap<Key, ScriptName> =
        scripts.named().map(|(page, subcode, name)| ((page, subcode), name)).collect();
    assert_eq!(named, expected, "the pieces the input came in changed what was found");
    assert_eq!(scripts.is_over(), over);
    for (&(page, subcode), name) in &named {
        assert_ne!(subcode, ANY_SUBCODE, "page {page:03X} keeps a script for any sub-page");
        assert_eq!(ScriptName::parse(name.as_str().as_bytes()), Some(*name));
    }

    // The command's page files: one for each sub-page named, and one the
    // input named nothing for.
    let mut pages: Vec<PageFile> = named.keys().filter_map(|&key| page_file(key)).collect();
    if !named.contains_key(&(UNNAMED_PAGE, 0)) {
        pages.extend(page_file((UNNAMED_PAGE, 0)));
    }
    if scripts.apply(&mut pages).is_err() {
        assert!(over, "apply refused an input that was not over the bound");
        return;
    }
    assert!(!over, "apply took an input over the bound");
    for page in &pages {
        let key = (page.address.mpp(), page.subcode.value());
        assert_eq!(page.script, named.get(&key).copied(), "page file {key:04X?}");
    }

    let mut written = Vec::new();
    write_records(&pages, &mut written).expect("every script kept can be written as a record");
    let mut records = RecordReader::new();
    let mut back = Vec::new();
    for &bytes in written.as_chunks::<PACKET_BYTES>().0 {
        if let RecordRead::Record(ChannelRecord::ScriptRef(record)) = records.push(&Packet { bytes }) {
            back.push(((record.page.mpp(), record.subcode.value()), record.name));
        }
    }
    let wanted: Vec<(Key, ScriptName)> = pages
        .iter()
        .filter_map(|page| page.script.map(|name| ((page.address.mpp(), page.subcode.value()), name)))
        .collect();
    assert_eq!(back, wanted, "the records written read back as the page files' scripts");
});
