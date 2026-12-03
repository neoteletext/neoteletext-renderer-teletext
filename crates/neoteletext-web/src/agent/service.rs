//! Opening a service or a channel (REQ-WEB-002, REQ-WEB-018 to
//! REQ-WEB-027): its descriptor or settings, its bundle and contents, the
//! links to other services, and the checks of a channel's files.

use neoteletext_core::types::{Instant, PageAddress, SubCode};

use super::{
    Event, Exchange, Failure, Output, PageBytes, Purpose, PushPhase, Queued, Sink, Source, UserAgent, Want, event,
};
use crate::channel::{self, ChannelFile};
use crate::consts::{CACHE_ENTRIES, PAGE_QUEUE, PUSH_RETRY_FIRST_US, STATUS_GONE, STATUS_NOT_FOUND, STATUS_OK};
use crate::descriptor::Descriptor;
use crate::http::{MediaType, ResponseHead};
use crate::port::RandomSource;
use crate::url::Url;

/// Checks a channel's page file or bundle (REQ-WEB-027): a media type
/// accepted for its extension, and content of the format its name says.
/// Returns the format, which the caller need not detect again.
pub(super) fn channel_file_media(t42: bool, media: MediaType, body: &[u8]) -> Result<MediaType, Failure> {
    let (accepted, content, format) = if t42 {
        (
            matches!(media, MediaType::T42 | MediaType::OctetStream | MediaType::TextPlain),
            channel::is_t42(body),
            MediaType::T42,
        )
    } else {
        (
            matches!(media, MediaType::Tti | MediaType::TextPlain | MediaType::OctetStream),
            channel::is_tti(body),
            MediaType::Tti,
        )
    };
    if !accepted {
        return Err(Failure::MediaType(media));
    }
    if !content {
        return Err(Failure::Content);
    }
    Ok(format)
}

impl<R: RandomSource> UserAgent<'_, R> {
    /// Forgets the open channel: what follows is a service opened by its
    /// descriptor.
    pub(super) fn leave_channel(&mut self) {
        self.channel = None;
        self.service_folder = None;
        self.front_door = None;
        self.contents = None;
        self.second_try = None;
        self.live = false;
        self.connecting = false;
        // What the last service's answer named is not the next one's
        // (REQ-6983).
        self.push.http3 = None;
        self.index = crate::records::index::Progress::new();
        self.forget_catalogues();
        self.forget_scripts();
        self.forget_sounds();
    }

    /// Whether the open channel is live (REQ-WEB-018): its pages and its
    /// contents come on its push connection, and none is fetched, so a port
    /// asks for no file of it.
    #[must_use]
    pub const fn is_live(&self) -> bool {
        self.live
    }

    /// Starts opening a channel: its settings first (REQ-WEB-018).
    pub(super) fn open_channel(&mut self, folder: &Url) {
        self.leave_channel();
        self.t42_first = false;
        self.sub_page_t42_first = true;
        // The folder is checked, so its settings' address always joins.
        if let Ok(settings) = channel::file_url(folder, ChannelFile::Settings) {
            self.pending_descriptor = Some((settings, true));
        }
        self.channel = Some(*folder);
    }

    /// The open service's identity, with its origin (REQ-507): a channel's
    /// folder, or the folder holding a service's descriptor, from the moment
    /// the descriptor is asked for. A redirect out of it leaves the
    /// service.
    pub(super) const fn identity(&self) -> Option<&Url> {
        match &self.channel {
            Some(folder) => Some(folder),
            None => self.service_folder.as_ref(),
        }
    }

    /// A service is opened by the descriptor at `url`: its identity is the
    /// folder that holds the descriptor (REQ-507).
    pub(super) fn open_by_descriptor(&mut self, url: &Url) {
        self.leave_channel();
        self.service_folder = url.join(".").ok();
        self.pending_descriptor = Some((*url, false));
    }

    /// The open service's folder: its channel's, or the folder holding its
    /// descriptor (REQ-WEB-018).
    fn folder(&self) -> Option<Url> {
        self.channel.or_else(|| self.descriptor.as_ref().and_then(|d| d.address().join(".").ok()))
    }

    pub(super) fn fetch_contents(&mut self, sink: &mut Sink<'_>) {
        match self.folder().map(|folder| channel::file_url(&folder, ChannelFile::Contents)) {
            Some(Ok(url)) => self.contents = Some(url),
            Some(Err(error)) => event(sink, Event::ContentsFailed(Failure::Address(error))),
            None => event(sink, Event::ContentsFailed(Failure::NoService)),
        }
    }

    pub(super) fn follow_link(
        &mut self,
        service: &str,
        page: PageAddress,
        subcode: Option<SubCode>,
        sink: &mut Sink<'_>,
    ) {
        let linked =
            self.descriptor.as_ref().and_then(|d| d.service(service).map(|s| (d.service_address(s), s.channel)));
        let address = linked.map(|(address, _)| address);
        let to_channel = linked.is_some_and(|(_, channel)| channel);
        match address.map(Url::parse) {
            Some(Ok(url)) => {
                if to_channel {
                    self.open_channel(&url);
                } else {
                    self.open_by_descriptor(&url);
                }
                self.queue = [None; PAGE_QUEUE];
                if let Some(slot) = self.queue.first_mut() {
                    *slot = Some(Queued { page, subcode, want: Want::Page });
                }
            }
            _ => event(sink, Event::LinkUnknown),
        }
    }

    /// The responses that belong to a channel (REQ-WEB-018): settings that
    /// are missing mean the defaults, the bundle's pages are delivered,
    /// and the contents are passed on. Returns true when the response was
    /// one of these.
    pub(super) fn complete_channel(
        &mut self,
        now: Instant,
        exchange: &Exchange,
        head: &ResponseHead,
        sink: &mut Sink<'_>,
    ) -> bool {
        let status = head.status;
        let missing = status == STATUS_NOT_FOUND || status == STATUS_GONE;
        let body = self.buffers.body.get(..self.fetch.body_len).unwrap_or(&[]);
        match exchange.purpose {
            Purpose::Descriptor { channel: true } if missing => {
                let Some(folder) = self.channel else { return true };
                event(sink, Event::ChannelDefaults);
                self.http3_named(now, None);
                self.open_descriptor(now, Descriptor::channel_defaults(&folder), sink);
                // REQ-6880 item 3: a snapshot fetches no bundle.
                if self.config.snapshot.is_none() {
                    self.front_door = channel::file_url(&folder, ChannelFile::Bundle).ok();
                }
                true
            }
            Purpose::FrontDoor => {
                // A channel without a bundle is still a channel: its pages
                // are fetched one by one.
                if missing {
                } else if status != STATUS_OK {
                    event(sink, Event::BundleFailed(Failure::Status(status)));
                } else {
                    match channel_file_media(true, head.media, body) {
                        Ok(media) => {
                            sink(Output::PageBytes(PageBytes {
                                source: Source::FrontDoor,
                                media,
                                url: exchange.url.as_str(),
                                secure: exchange.url.is_secure(),
                                bytes: body,
                            }));
                            // The bundle brought the channel's first page.
                            self.scripts_with_bundle(sink);
                        }
                        Err(failure) => event(sink, Event::BundleFailed(failure)),
                    }
                }
                true
            }
            Purpose::Contents => {
                if missing {
                    event(sink, Event::ContentsMissing);
                } else if status != STATUS_OK {
                    event(sink, Event::ContentsFailed(Failure::Status(status)));
                } else if !matches!(head.media, MediaType::TextPlain | MediaType::OctetStream) {
                    event(sink, Event::ContentsFailed(Failure::MediaType(head.media)));
                } else {
                    event(sink, Event::Contents(body));
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn open_descriptor(&mut self, now: Instant, descriptor: Descriptor, sink: &mut Sink<'_>) {
        self.cache = [None; CACHE_ENTRIES];
        self.forget_catalogues();
        self.forget_scripts();
        self.forget_sounds();
        if !matches!(self.push.phase, PushPhase::Idle | PushPhase::Stopped) {
            self.close_push(sink);
        }
        self.forget_push_writes();
        self.push.phase = PushPhase::Idle;
        self.push.delay_us = PUSH_RETRY_FIRST_US;
        self.push.url = descriptor.push().copied();
        let descriptor = self.descriptor.insert(descriptor);
        event(
            sink,
            Event::ServiceReady {
                name: descriptor.name.as_str(),
                initial_page: descriptor.initial_page,
                region: descriptor.region,
                secure: descriptor.address().is_secure(),
            },
        );
        if self.push.url.is_some() {
            if cfg!(feature = "push") {
                self.push_connect(now, sink);
            } else {
                event(sink, Event::PushNotCompiledIn);
            }
        } else if let Some(target) = self.config.snapshot {
            self.enqueue_snapshot(target, sink);
        }
    }
}
