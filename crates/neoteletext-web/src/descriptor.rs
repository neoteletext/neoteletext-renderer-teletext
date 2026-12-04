//! The service descriptor (REQ-WEB-002) and the page address template
//! (REQ-WEB-003).
//!
//! The descriptor is a JSON object. REQUIREMENTS.md names its members but
//! not their spelling; this reader uses:
//!
//! ```json
//! {
//!   "name": "Example Teletext",
//!   "initial_page": "100",
//!   "page_template": "https://example.org/ttx/pages/{mpp}",
//!   "push": { "address": "wss://example.org/ttx/push" },
//!   "region": 0,
//!   "services": [
//!     { "name": "weather", "display_name": "Weather", "descriptor": "https://weather.example/ttx.json" }
//!   ]
//! }
//! ```
//!
//! `name`, `initial_page` and `page_template` are required. Addresses may be
//! relative to the descriptor's own address. A missing required member, a
//! duplicated or unknown member, an unknown template placeholder or a
//! malformed address rejects the whole descriptor (REQ-WEB-014: never partly
//! interpreted). A descriptor fetched over HTTPS that names a plain `http` or
//! `ws` address is rejected (REQ-SEC-007).
//!
//! A channel's `channel.ttx` (REQ-WEB-024, decision E.70) is read by
//! [`Descriptor::parse_channel`], with three differences: every member is
//! optional, `page_template` and `push.address` are refused because a
//! channel's names are fixed, and a linked service may be a channel, given
//! by its folder's address in a member `channel`. Its push address is always
//! its folder's `push` (neoteletext-common's REQ-1693 item 2). A channel's
//! file alone may have the member `scripts`, which names its scripts
//! (neoteletext-common's DEC-7254; the `scripts` module here).

mod links;
mod parse;
mod scripts;
mod template;

pub use scripts::{ChannelScripts, PageScript, page_scripts};
pub use template::expand_template;

use neoteletext_core::types::PageAddress;

use crate::bytes::TextBuf;
use crate::consts::{MAX_LINKED_SERVICES, MAX_SERVICE_NAME, MAX_SHORT_NAME, MAX_URL_LENGTH};
use crate::json::JsonError;
use crate::url::{Url, UrlError};

/// Room for the addresses of all linked services' descriptors together:
/// at least one of the longest address (REQ-1661).
const SERVICE_ADDRESS_BYTES: usize = MAX_URL_LENGTH;
/// Aliases a descriptor may declare (the web-native concept
/// section 5 item 4).
pub const MAX_ALIASES: usize = 16;
/// Room for every alias's target together.
const ALIAS_TARGET_BYTES: usize = 4096;
/// The shortest refresh interval a descriptor may ask for, in seconds:
/// more often would be a load a receiver need not place on a server.
pub const MIN_REFRESH_SECONDS: u32 = 5;
/// The longest refresh interval, a day.
pub const MAX_REFRESH_SECONDS: u32 = 24 * 60 * 60;
/// The initial page when none is given (REQ-SVC-004).
const DEFAULT_PAGE: PageAddress = match PageAddress::from_mpp(neoteletext_core::consts::DEFAULT_INITIAL_PAGE) {
    Some(page) => page,
    // Page 100 is always valid; this arm only keeps the constant total.
    None => PageAddress {
        magazine: neoteletext_core::types::Magazine::from_bits(1),
        page: neoteletext_core::types::PageNumber(0),
    },
};

/// The members of the descriptor, for diagnostics.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Member {
    /// The whole document.
    Document,
    /// `name`
    Name,
    /// `initial_page`
    InitialPage,
    /// `page_template`
    PageTemplate,
    /// `push`
    Push,
    /// `push.address`
    PushAddress,
    /// `region`
    Region,
    /// `services`
    Services,
    /// `services[].name`
    ServiceName,
    /// `services[].display_name`
    ServiceDisplayName,
    /// `services[].descriptor`
    ServiceDescriptor,
    /// `services[].channel`
    ServiceChannel,
    /// `aliases`
    Aliases,
    /// `refresh`
    Refresh,
    /// `scripts`
    Scripts,
    /// `scripts.channel`
    ScriptsChannel,
    /// `scripts.pages`
    ScriptsPages,
    /// An entry of `scripts.pages`: its key or its value.
    ScriptsPage,
}

/// Why a descriptor was rejected, with the member concerned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DescriptorError {
    /// Not valid JSON.
    Json(JsonError),
    /// A member has the wrong type or form.
    Invalid(Member),
    /// A required member is missing.
    Missing(Member),
    /// A member appears twice.
    Duplicate(Member),
    /// A member this version does not know.
    Unknown,
    /// The template has an unknown placeholder or stray brace.
    Placeholder,
    /// An address failed the strict parser.
    Address(Member, UrlError),
    /// A plain `http` or `ws` address in a descriptor fetched over HTTPS.
    Downgrade(Member),
    /// More entries than this build keeps.
    TooMany(Member),
    /// A member a channel's `channel.ttx` may not have (REQ-WEB-024).
    NotForChannels(Member),
}

impl From<JsonError> for DescriptorError {
    fn from(error: JsonError) -> Self {
        Self::Json(error)
    }
}

/// Another service that links may lead to (Appendix E).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LinkedService {
    /// The short name used in `LN` targets.
    pub short_name: TextBuf<MAX_SHORT_NAME>,
    /// The name shown to the viewer.
    pub display_name: TextBuf<MAX_SERVICE_NAME>,
    /// The address is a channel's folder (REQ-WEB-024); otherwise it is a
    /// descriptor's.
    pub channel: bool,
    address_start: u16,
    address_end: u16,
}

/// A parsed, checked service descriptor.
#[derive(Clone, Debug)]
pub struct Descriptor {
    /// The service name.
    pub name: TextBuf<MAX_SERVICE_NAME>,
    /// The initial page.
    pub initial_page: PageAddress,
    template: TextBuf<MAX_URL_LENGTH>,
    base: Url,
    push: Option<Url>,
    /// The push address is on the descriptor's own origin (finding F-90).
    push_same_origin: bool,
    /// The default character set region (decision E.4), 0 to 15.
    pub region: Option<u8>,
    services: [Option<LinkedService>; MAX_LINKED_SERVICES],
    service_addresses: TextBuf<SERVICE_ADDRESS_BYTES>,
    aliases: [Option<Alias>; MAX_ALIASES],
    alias_targets: TextBuf<ALIAS_TARGET_BYTES>,
    /// How often, in seconds, a page on screen is asked for again when the
    /// service has no push (concept decision 13).
    pub refresh_seconds: Option<u32>,
    /// This is a channel's `channel.ttx`, or a channel's defaults.
    channel: bool,
    /// What a channel's file says of its scripts, as written.
    scripts: ChannelScripts,
}

/// A page number that leads to another site on every page of this one
/// (concept section 5 item 4): to a named service's page, `name:mpp`, or
/// to an address, resolved against the descriptor's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Alias {
    /// The page number.
    pub page: PageAddress,
    target_start: u16,
    target_end: u16,
}

impl Descriptor {
    /// Parses a descriptor fetched from `base` (its final address, after
    /// redirects).
    ///
    /// # Errors
    /// The first fault found, which refuses the whole descriptor:
    /// - [`DescriptorError::Json`] when the text is not valid JSON or breaks
    ///   the JSON reader's bounds;
    /// - [`DescriptorError::Invalid`] when the document is not an object, or
    ///   a member has the wrong type or form, such as a page number that is
    ///   not one, a region or refresh interval out of range, a push address
    ///   that is not a WebSocket, or keys sent to another origin;
    /// - [`DescriptorError::Missing`] when `name`, `initial_page`,
    ///   `page_template`, or a linked service's or push object's required
    ///   member is missing;
    /// - [`DescriptorError::Duplicate`] when a member appears twice;
    /// - [`DescriptorError::Unknown`] for a member this version does not
    ///   know;
    /// - [`DescriptorError::Placeholder`] when the page template has an
    ///   unknown placeholder, a stray brace, or a placeholder before its
    ///   path;
    /// - [`DescriptorError::Address`] when an address, resolved against
    ///   `base`, fails the strict parser, carrying the member and the
    ///   [`UrlError`];
    /// - [`DescriptorError::Downgrade`] for a plain `http` or `ws` address
    ///   when `base` is secure;
    /// - [`DescriptorError::TooMany`] for more than
    ///   [`MAX_LINKED_SERVICES`] linked services or [`MAX_ALIASES`] aliases.
    pub fn parse(json: &[u8], base: &Url) -> Result<Self, DescriptorError> {
        Self::parse_with(json, base, false)
    }

    /// Parses a channel's `channel.ttx`, fetched from `base` (REQ-WEB-024).
    ///
    /// # Errors
    /// The errors of [`Descriptor::parse`], except that no member is
    /// required, with one more:
    /// [`DescriptorError::NotForChannels`] for a `page_template`, which a
    /// channel's files do not use. Its member `scripts` is read by the
    /// rules of the `scripts` module: [`DescriptorError::Invalid`] for a
    /// key or a script name that is not one, [`DescriptorError::Duplicate`]
    /// for a page named twice, and [`DescriptorError::TooMany`] for more
    /// than [`crate::scripts::MAX_SCRIPT_PAGES`] entries. A push object's `address` is
    /// [`DescriptorError::Unknown`] here, since a channel's live connection
    /// is always at its folder's [`crate::channel::PUSH_NAME`];
    /// [`DescriptorError::Address`] also arises when that address, or the
    /// channel's folder taken from `base`, is longer than
    /// [`MAX_URL_LENGTH`].
    pub fn parse_channel(json: &[u8], base: &Url) -> Result<Self, DescriptorError> {
        Self::parse_with(json, base, true)
    }

    /// A channel's settings when it has no `channel.ttx` (REQ-WEB-018):
    /// initial page 100 and nothing else, named by its host and folder.
    /// `folder` is the channel's address, ending in `/`.
    #[must_use]
    pub fn channel_defaults(folder: &Url) -> Self {
        let mut name = TextBuf::new();
        let path = folder.path().trim_end_matches('/');
        for part in [folder.host_text(), path] {
            for &byte in part.as_bytes() {
                // A long name is cut: it is only a title.
                if name.push(&[byte]).is_err() {
                    break;
                }
            }
        }
        Self::empty(folder, true, name)
    }

    fn empty(base: &Url, channel: bool, name: TextBuf<MAX_SERVICE_NAME>) -> Self {
        Self {
            name,
            initial_page: DEFAULT_PAGE,
            template: TextBuf::new(),
            base: *base,
            push: None,
            push_same_origin: false,
            region: None,
            services: [None; MAX_LINKED_SERVICES],
            service_addresses: TextBuf::new(),
            aliases: [None; MAX_ALIASES],
            alias_targets: TextBuf::new(),
            refresh_seconds: None,
            channel,
            scripts: ChannelScripts::NONE,
        }
    }

    /// The channel's scripts (neoteletext-common's DEC-7254): its own
    /// script and how many pages its file names one for. None for a live
    /// channel, which runs no script
    /// ([`crate::scripts::channel_may_run_scripts`]), and none for a
    /// service's descriptor, which cannot name any.
    #[must_use]
    pub const fn scripts(&self) -> ChannelScripts {
        if crate::scripts::channel_may_run_scripts(self.is_live_channel()) {
            self.scripts
        } else {
            ChannelScripts::NONE
        }
    }

    /// Whether the file names scripts that are ignored because the channel
    /// is live, for a developer's log.
    #[must_use]
    pub const fn scripts_ignored(&self) -> bool {
        !self.scripts.is_empty() && !crate::scripts::channel_may_run_scripts(self.is_live_channel())
    }

    /// A channel whose file has the member `push` (REQ-WEB-018).
    const fn is_live_channel(&self) -> bool {
        self.channel && self.push.is_some()
    }

    /// The alias for a page number, if the descriptor declares one.
    #[must_use]
    pub fn alias(&self, page: PageAddress) -> Option<&Alias> {
        self.aliases.iter().flatten().find(|alias| alias.page == page)
    }

    /// Every alias.
    pub fn aliases(&self) -> impl Iterator<Item = &Alias> {
        self.aliases.iter().flatten()
    }

    /// An alias's target: `name:mpp`, or an absolute address.
    #[must_use]
    pub fn alias_target(&self, alias: &Alias) -> &str {
        self.alias_targets.as_str().get(usize::from(alias.target_start)..usize::from(alias.target_end)).unwrap_or("")
    }

    /// The descriptor's own address: the service's origin (REQ-WEB-015).
    #[must_use]
    pub const fn address(&self) -> &Url {
        &self.base
    }

    /// This is a channel's settings (REQ-WEB-024).
    #[must_use]
    pub const fn is_channel(&self) -> bool {
        self.channel
    }

    /// The page address template as written.
    #[must_use]
    pub fn template(&self) -> &str {
        self.template.as_str()
    }

    /// The push address, if the service pushes.
    #[must_use]
    pub const fn push(&self) -> Option<&Url> {
        self.push.as_ref()
    }

    /// Whether the input session's messages may go back on the push
    /// WebSocket (area INT): HELLO, SELECT and the `RULE_EVENT`s a page's
    /// rule table asks for go only to a push address on the descriptor's
    /// own origin (finding F-90, DOC-1865), which a channel's always is.
    /// Never without a WebSocket.
    ///
    /// The members `push.input` and `push.wheel`, which once asked for the
    /// viewer's input for a whole channel, are withdrawn by push protocol 9
    /// (neoteletext-common's page-rules.md RULE-49, REQ-6523): they are
    /// read past and mean nothing, and a page's rule table is the only
    /// thing that asks for input.
    #[must_use]
    pub const fn push_takes_messages(&self) -> bool {
        self.push.is_some() && self.push_same_origin
    }

    /// A linked service by its short name (Appendix E.2 rule 2: an unknown
    /// name makes the link null).
    #[must_use]
    pub fn service(&self, short_name: &str) -> Option<&LinkedService> {
        self.services.iter().flatten().find(|service| service.short_name.as_str() == short_name)
    }

    /// The descriptor address of a linked service.
    #[must_use]
    pub fn service_address(&self, service: &LinkedService) -> &str {
        self.service_addresses
            .as_str()
            .get(usize::from(service.address_start)..usize::from(service.address_end))
            .unwrap_or("")
    }

    /// Every linked service.
    pub fn services(&self) -> impl Iterator<Item = &LinkedService> {
        self.services.iter().flatten()
    }
}

#[cfg(test)]
mod tests;
