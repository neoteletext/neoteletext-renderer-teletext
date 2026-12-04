//! A channel's scripts (neoteletext-common's DEC-7254 and DEC-7255;
//! DEC-7287 items 9 and 10): the table of its pages' scripts kept from its
//! `channel.ttx`, and each script fetched from the channel's own folder.
//!
//! A script is asked for three ways: the one the channel file names for a
//! page, when that page is asked for; the channel's own, with the
//! channel's first page; and one by its file name, when a page file names
//! it ([`Input::FetchScript`](super::Input::FetchScript)). Each is one
//! `GET` of the file of that name directly in the channel's folder, after
//! the page it goes with, so that a page is shown before its script
//! starts. Every rule on where a script may come from and what its file
//! must be is one function of [`crate::scripts`], asked here.

use neoteletext_core::types::{PageAddress, ScriptName, SubCode};

use super::{Event, Exchange, Failure, Method, Purpose, ScriptsIgnored, Sink, UserAgent, event};
use crate::consts::STATUS_OK;
use crate::descriptor::page_scripts;
use crate::http::ResponseHead;
use crate::port::RandomSource;
use crate::scripts::{self, ScriptLevel};
use crate::url::Url;

/// Scripts that may wait for the fetch connection at once: the channel's
/// own, a page's by the channel file and a page's by its page file, for
/// the page shown and for one asked for while it loads.
pub(super) const SCRIPT_QUEUE: usize = 4;

/// A script to fetch, and what it is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct ScriptWanted {
    pub(super) level: ScriptLevel,
    /// The page it is the script of; for the channel's own, the page it is
    /// fetched with.
    pub(super) page: PageAddress,
    pub(super) subcode: Option<SubCode>,
    pub(super) name: ScriptName,
}

/// What the agent holds of the open channel's scripts.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScriptState {
    /// The bytes of [`Buffers::scripts`](super::Buffers::scripts) that
    /// hold the open channel's table.
    table_len: usize,
    /// The channel's own script, until it is asked for.
    channel_due: Option<ScriptName>,
    waiting: [Option<ScriptWanted>; SCRIPT_QUEUE],
}

impl ScriptState {
    pub(super) const fn new() -> Self {
        Self { table_len: 0, channel_due: None, waiting: [None; SCRIPT_QUEUE] }
    }
}

impl<R: RandomSource> UserAgent<'_, R> {
    /// Forgets the scripts of the channel that was open.
    pub(super) fn forget_scripts(&mut self) {
        self.scripts = ScriptState::new();
    }

    /// The script the open channel's `channel.ttx` names for exactly this
    /// page and sub-code (DEC-7287 item 9): nothing is inherited, so a
    /// sub-page with no entry of its own has none whatever its page has.
    /// Interface for ports: a receiver that shows a sub-page it already
    /// holds, with no fetch, asks here and then for the script by its name
    /// ([`Input::FetchScript`](super::Input::FetchScript)).
    #[must_use]
    pub fn page_script(&self, page: PageAddress, subcode: Option<SubCode>) -> Option<ScriptName> {
        let table = self.buffers.scripts.get(..self.scripts.table_len)?;
        scripts::table_find(table, page, subcode)
    }

    /// The open channel's own script, when its `channel.ttx` names one and
    /// the channel may run scripts.
    #[must_use]
    pub fn channel_script(&self) -> Option<ScriptName> {
        self.channel.and(self.descriptor.as_ref()).and_then(|descriptor| descriptor.scripts().channel)
    }

    /// A channel's `channel.ttx`, whose bytes are still in the body buffer,
    /// was accepted and is open: keeps the table of its pages' scripts.
    /// A live channel runs none (DEC-7282 item 10), which is said; and a
    /// table that does not fit the port's buffer is not kept in part.
    pub(super) fn keep_scripts(&mut self, sink: &mut Sink<'_>) {
        self.forget_scripts();
        let Some(descriptor) = &self.descriptor else { return };
        if descriptor.scripts_ignored() {
            event(sink, Event::ScriptsIgnored(ScriptsIgnored::LiveChannel));
            return;
        }
        let named = descriptor.scripts();
        // A snapshot is a picture of a page as its file gives it (REQ-6880):
        // it runs nothing, so it fetches no script.
        if named.is_empty() || self.config.snapshot.is_some() {
            return;
        }
        let body = self.buffers.body.get(..self.fetch.body_len).unwrap_or(&[]);
        let table = &mut *self.buffers.scripts;
        let mut used = 0_usize;
        let mut fits = true;
        let read =
            page_scripts(body, &mut |page, subcode, name| match scripts::table_add(table, used, page, subcode, name) {
                Ok(end) => used = end,
                Err(_) => fits = false,
            });
        if read.is_err() || !fits {
            // Nothing of a table is kept unless all of it is, so that which
            // pages have a script never depends on a buffer's size.
            event(sink, Event::ScriptsIgnored(ScriptsIgnored::NoRoom));
            return;
        }
        self.scripts.table_len = used;
        self.scripts.channel_due = named.channel;
    }

    /// A page of the open channel is being asked for: its scripts follow
    /// it. The channel's own goes with the channel's first page, and the
    /// one the channel file names for exactly this page and sub-code with
    /// every request for it.
    pub(super) fn scripts_with_page(&mut self, page: PageAddress, subcode: Option<SubCode>, sink: &mut Sink<'_>) {
        if self.channel.is_none() || self.live {
            return;
        }
        if let Some(name) = self.scripts.channel_due.take() {
            self.want_script(ScriptWanted { level: ScriptLevel::Channel, page, subcode, name }, sink);
        }
        // 3F7F names no particular sub-page (EN 300 706 clause 9.6.1): the
        // page is asked for as with no sub-code.
        let key = subcode.filter(|subcode| !subcode.is_any());
        if let Some(name) = self.page_script(page, key) {
            self.want_script(ScriptWanted { level: ScriptLevel::Page, page, subcode: key, name }, sink);
        }
    }

    /// The channel's bundle brought its pages, the first among them: the
    /// channel's own script follows, if no page was asked for yet.
    pub(super) fn scripts_with_bundle(&mut self, sink: &mut Sink<'_>) {
        let Some(page) = self.descriptor.as_ref().map(|descriptor| descriptor.initial_page) else { return };
        if let Some(name) = self.scripts.channel_due.take() {
            self.want_script(ScriptWanted { level: ScriptLevel::Channel, page, subcode: None, name }, sink);
        }
    }

    /// A port asks for a page's script by the name its page file gave
    /// (DEC-7255): a script name by the one rule, never an address, fetched
    /// from the open channel's folder.
    pub(super) fn request_script(
        &mut self,
        page: PageAddress,
        subcode: Option<SubCode>,
        name: &str,
        sink: &mut Sink<'_>,
    ) {
        let level = ScriptLevel::Page;
        let failed = |failure| Event::ScriptFailed { level, page, subcode, name, failure };
        let Some(script) = ScriptName::parse(name.as_bytes()) else {
            event(sink, failed(Failure::ScriptName));
            return;
        };
        let runs = self.descriptor.as_ref().is_some_and(|d| scripts::channel_may_run_scripts(d.push().is_some()));
        if self.channel.is_none() || !runs || self.config.snapshot.is_some() {
            event(sink, failed(Failure::NoService));
            return;
        }
        self.want_script(ScriptWanted { level, page, subcode, name: script }, sink);
    }

    fn want_script(&mut self, wanted: ScriptWanted, sink: &mut Sink<'_>) {
        if self.scripts.waiting.iter().flatten().any(|&waiting| waiting == wanted) {
            return;
        }
        match self.scripts.waiting.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => *slot = Some(wanted),
            None => Self::script_failed(wanted, Failure::QueueFull, sink),
        }
    }

    pub(super) fn script_failed(wanted: ScriptWanted, failure: Failure, sink: &mut Sink<'_>) {
        let ScriptWanted { level, page, subcode, name } = wanted;
        event(sink, Event::ScriptFailed { level, page, subcode, name: name.as_str(), failure });
    }

    /// The next script waiting, as a request: its address is made by the
    /// one function that makes a script's (`scripts::script_url`). `None`
    /// when none waits; a script whose address fails is reported and the
    /// next taken.
    pub(super) fn script_request(&mut self, sink: &mut Sink<'_>) -> Option<(Purpose, Url, Method)> {
        loop {
            let wanted = self.scripts.waiting.first_mut()?.take()?;
            self.scripts.waiting.rotate_left(1);
            let Some(folder) = self.channel else {
                Self::script_failed(wanted, Failure::NoService, sink);
                continue;
            };
            match scripts::script_url(&folder, wanted.name) {
                Ok(url) => return Some((Purpose::Script(wanted), url, Method::Get)),
                Err(error) => Self::script_failed(wanted, Failure::Address(error), sink),
            }
        }
    }

    /// Whether a script's request may be redirected to `next`
    /// (`scripts::may_load`): asked for every script, whatever the
    /// configuration says of redirects.
    pub(super) fn script_may_load(&self, wanted: ScriptWanted, next: &Url) -> bool {
        self.channel.is_some_and(|folder| scripts::may_load(&folder, wanted.name, next))
    }

    /// A script's answer is complete and was not a redirect.
    pub(super) fn complete_script(
        &self,
        exchange: &Exchange,
        head: &ResponseHead,
        wanted: ScriptWanted,
        sink: &mut Sink<'_>,
    ) {
        // The answer's own address is held to the rule again: nothing but
        // the file of this name in the channel's folder is a script.
        if !self.script_may_load(wanted, &exchange.url) {
            Self::script_failed(wanted, Failure::ScriptOutsideChannel, sink);
        } else if head.status != STATUS_OK {
            Self::script_failed(wanted, Failure::Status(head.status), sink);
        } else if !scripts::media_accepted(head.media) {
            Self::script_failed(wanted, Failure::MediaType(head.media), sink);
        } else {
            let ScriptWanted { level, page, subcode, name } = wanted;
            let bytes = self.buffers.body.get(..self.fetch.body_len).unwrap_or(&[]);
            event(sink, Event::Script { level, page, subcode, name: name.as_str(), bytes });
        }
    }
}
