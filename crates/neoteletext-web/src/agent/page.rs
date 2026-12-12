//! Pages (REQ-WEB-003, REQ-WEB-004): the queue of requests, the cache and
//! its validators, a page response, and a part of a page's list of sub-pages
//! and its sub-pages' files (REQ-WEB-019, REQ-WEB-034).

use neoteletext_core::types::{Instant, PageAddress, SubCode};

use super::service::channel_file_media;
use super::{
    CacheEntry, Cached, Event, Exchange, FIRST_PAGE, Failure, Output, PAGE_SLOTS, PageBytes, PageFile, Queued, Sink,
    Source, UserAgent, WORD_BITS, Want, event,
};
use crate::consts::{MICROSECONDS_PER_SECOND, STATUS_GONE, STATUS_NOT_FOUND, STATUS_NOT_MODIFIED, STATUS_OK};
use crate::http::{MediaType, ResponseHead};
use crate::port::RandomSource;
use crate::subpages::PartNumber;

/// The file a page request's validators belong to.
pub(super) const fn cached_as(file: PageFile) -> Cached {
    match file {
        PageFile::SubPage { .. } => Cached::SubPage,
        PageFile::Template | PageFile::Channel { .. } => Cached::Page,
    }
}

impl<R: RandomSource> UserAgent<'_, R> {
    pub(super) fn enqueue(&mut self, page: PageAddress, subcode: Option<SubCode>, want: Want, sink: &mut Sink<'_>) {
        let wanted = Queued { page, subcode, want };
        if self.queue.iter().flatten().any(|&queued| queued == wanted) {
            return;
        }
        match self.queue.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => *slot = Some(wanted),
            None => match want {
                Want::Page => event(sink, Event::FetchFailed { page, subcode, failure: Failure::QueueFull }),
                Want::SubPages(part) => event(sink, Event::SubPagesFailed { page, part, failure: Failure::QueueFull }),
            },
        }
    }

    pub(super) fn take_queued(&mut self) -> Option<Queued> {
        let first = self.queue.first_mut()?.take()?;
        self.queue.rotate_left(1);
        Some(first)
    }

    pub(super) fn cache_entry(&self, page: PageAddress, subcode: Option<SubCode>, file: Cached) -> Option<&CacheEntry> {
        self.cache.iter().flatten().find(|entry| entry.page == page && entry.subcode == subcode && entry.file == file)
    }

    /// The word and bit of a page in the set of catalogued pages.
    fn catalogue_slot(page: PageAddress) -> (usize, u32) {
        let index = usize::from(page.mpp().saturating_sub(FIRST_PAGE));
        (index / WORD_BITS, 1u32 << (index % WORD_BITS))
    }

    /// True when the page's list last answered, so its sub-pages are
    /// files of their own: a port need not ask for part 0 of the list again
    /// before it asks for one of them (REQ-1887).
    #[must_use]
    pub fn is_catalogued(&self, page: PageAddress) -> bool {
        let (word, bit) = Self::catalogue_slot(page);
        self.catalogued.get(word).is_some_and(|slot| slot & bit != 0)
    }

    pub(super) fn set_catalogued(&mut self, page: PageAddress, catalogued: bool) {
        let (word, bit) = Self::catalogue_slot(page);
        if let Some(slot) = self.catalogued.get_mut(word) {
            if catalogued {
                *slot |= bit;
            } else {
                *slot &= !bit;
            }
        }
    }

    /// Forgets every page's catalogue, as another service opens.
    pub(super) fn forget_catalogues(&mut self) {
        self.catalogued = [0; PAGE_SLOTS / WORD_BITS];
    }

    /// A page request is complete: the page's bytes, unchanged, missing
    /// (then, for a channel, its other file), or refused (REQ-WEB-019,
    /// REQ-WEB-027).
    pub(super) fn complete_page(
        &mut self,
        now: Instant,
        exchange: &Exchange,
        head: &ResponseHead,
        (page, subcode, file): (PageAddress, Option<SubCode>, PageFile),
        sink: &mut Sink<'_>,
    ) {
        let status = head.status;
        let body = self.buffers.body.get(..self.fetch.body_len).unwrap_or(&[]);
        let secure = exchange.url.is_secure();
        let t42 = matches!(file, PageFile::Channel { t42: true, .. } | PageFile::SubPage { t42: true, .. });
        let key = (page, subcode, cached_as(file));
        let missing = status == STATUS_NOT_FOUND || (file != PageFile::Template && status == STATUS_GONE);
        if status == STATUS_NOT_MODIFIED {
            // The file is as when it was last read: what it named then, it
            // names now.
            let own = self.cache_entry(page, subcode, cached_as(file)).is_some_and(|entry| entry.own_script);
            self.update_cache(now, key, head, t42, None);
            event(sink, Event::PageCurrent { page, subcode });
            self.release_page_script(own, sink);
        } else if missing {
            match file {
                // REQ-WEB-019: `NNN.tti`, then `NNN.t42`, or the
                // other way round.
                PageFile::Channel { t42, second: false } => {
                    self.second_try = Some((page, subcode, PageFile::Channel { t42: !t42, second: true }));
                }
                // REQ-1887: a sub-page's two files, in the same way.
                PageFile::SubPage { t42, second: false } => {
                    self.second_try = Some((page, subcode, PageFile::SubPage { t42: !t42, second: true }));
                }
                // A snapshot of a sub-page whose own files are both missing
                // asks for the page's file, once: the channel gives no
                // sub-page files (REQ-6880 item 3).
                PageFile::SubPage { second: true, .. } if self.snapshot_page_file(sink) => {}
                // A sub-page that has gone from its page is not looked
                // for in the page's own file, which holds the first
                // sub-page only (REQ-1887).
                _ => event(sink, Event::PageNotInService { page, subcode }),
            }
            // Both files missing, the page names no script of its own: a
            // JavaScript page (script-api.md section 12.3) has its
            // channel-file script fetched. With its other file still to be
            // tried, the script waits for that answer.
            if self.second_try.is_none() {
                self.release_page_script(false, sink);
            }
        } else if status != STATUS_OK {
            event(sink, Event::FetchFailed { page, subcode, failure: Failure::Status(status) });
            self.release_page_script(false, sink);
        } else {
            let checked = match file {
                PageFile::Template => {
                    if head.media.is_page() {
                        Ok(head.media)
                    } else {
                        Err(Failure::MediaType(head.media))
                    }
                }
                // REQ-1904: a sub-page's teletext packets are within their
                // bound, whatever picture records follow them (PAR-8).
                PageFile::SubPage { t42: true, .. }
                    if crate::subpages::teletext_bytes(body) > crate::subpages::MAX_SUBPAGE_FILE =>
                {
                    Err(Failure::Content)
                }
                PageFile::Channel { t42, .. } | PageFile::SubPage { t42, .. } => {
                    channel_file_media(t42, head.media, body)
                }
            };
            match checked {
                Ok(media) => {
                    sink(Output::PageBytes(PageBytes {
                        source: Source::Page { page, subcode },
                        media,
                        url: exchange.url.as_str(),
                        secure,
                        bytes: body,
                    }));
                    // Read after the page's bytes are given, and only when
                    // the channel file names a script for the page.
                    let own = self.scripts.page_file_names_own(body, t42);
                    match file {
                        PageFile::Channel { .. } => self.t42_first = t42,
                        PageFile::SubPage { .. } => self.sub_page_t42_first = t42,
                        PageFile::Template => {}
                    }
                    self.update_cache(now, key, head, t42, Some(own));
                    self.release_page_script(own, sink);
                }
                Err(failure) => {
                    event(sink, Event::FetchFailed { page, subcode, failure });
                    self.release_page_script(false, sink);
                }
            }
        }
    }

    /// A request for a part of a page's list is complete (REQ-1888): its
    /// bytes, unchanged, missing, or refused. A part that answers makes the
    /// page's sub-pages files of their own. Part 0 missing means the page has
    /// no folder, so its sub-pages are its page file's again; a later part
    /// missing says nothing of the folder.
    pub(super) fn complete_subpages(
        &mut self,
        now: Instant,
        head: &ResponseHead,
        page: PageAddress,
        part: PartNumber,
        sink: &mut Sink<'_>,
    ) {
        let status = head.status;
        let key = (page, None, Cached::SubPages(part));
        if status == STATUS_NOT_MODIFIED {
            self.set_catalogued(page, true);
            self.update_cache(now, key, head, false, None);
            event(sink, Event::SubPagesCurrent { page, part });
        } else if status == STATUS_NOT_FOUND || status == STATUS_GONE {
            if part == PartNumber::FIRST {
                self.set_catalogued(page, false);
            }
            self.drop_cache(key);
            event(sink, Event::SubPagesMissing { page, part });
        } else if status != STATUS_OK {
            event(sink, Event::SubPagesFailed { page, part, failure: Failure::Status(status) });
        } else if !matches!(head.media, MediaType::TextPlain | MediaType::OctetStream) {
            // REQ-1903: a part of a list is text, as `contents.txt` is.
            event(sink, Event::SubPagesFailed { page, part, failure: Failure::MediaType(head.media) });
        } else {
            self.set_catalogued(page, true);
            self.update_cache(now, key, head, false, None);
            let body = self.buffers.body.get(..self.fetch.body_len).unwrap_or(&[]);
            event(sink, Event::SubPages { page, part, bytes: body });
        }
    }

    fn drop_cache(&mut self, (page, subcode, file): (PageAddress, Option<SubCode>, Cached)) {
        for slot in &mut self.cache {
            if slot.is_some_and(|entry| entry.page == page && entry.subcode == subcode && entry.file == file) {
                *slot = None;
            }
        }
    }

    /// Keeps a response's validators. `own_script` is what the file read
    /// named of its own script (`CacheEntry::own_script`), `None` when no
    /// file was read and what was known is kept.
    fn update_cache(
        &mut self,
        now: Instant,
        (page, subcode, file): (PageAddress, Option<SubCode>, Cached),
        head: &ResponseHead,
        t42: bool,
        own_script: Option<bool>,
    ) {
        let index = self
            .cache
            .iter()
            .position(|slot| slot.is_some_and(|e| e.page == page && e.subcode == subcode && e.file == file));
        if head.no_store {
            if let Some(slot) = index.and_then(|i| self.cache.get_mut(i)) {
                *slot = None;
            }
            return;
        }
        self.cache_tick = self.cache_tick.wrapping_add(1);
        let fresh_until = match head.max_age {
            Some(seconds) if !head.no_cache => {
                Some(Instant(now.0.saturating_add(u64::from(seconds).saturating_mul(MICROSECONDS_PER_SECOND))))
            }
            _ => None,
        };
        let previous = index.and_then(|i| self.cache.get(i).copied().flatten());
        let entry = CacheEntry {
            page,
            subcode,
            // A 304 may omit validators; keep the ones held.
            etag: head.etag.or(previous.and_then(|p| p.etag)),
            last_modified: head.last_modified.or(previous.and_then(|p| p.last_modified)),
            fresh_until,
            used: self.cache_tick,
            t42,
            file,
            own_script: own_script.unwrap_or(previous.is_some_and(|p| p.own_script)),
        };
        let slot = index.or_else(|| self.cache.iter().position(Option::is_none)).or_else(|| {
            self.cache.iter().enumerate().min_by_key(|(_, slot)| slot.map_or(0, |e| e.used)).map(|(i, _)| i)
        });
        if let Some(slot) = slot.and_then(|i| self.cache.get_mut(i)) {
            *slot = Some(entry);
        }
    }
}
