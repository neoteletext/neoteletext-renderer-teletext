//! The agent's vocabulary: what the application gives it ([`Input`]),
//! what it answers with ([`Output`]), and the events and failures it
//! reports.

use neoteletext_core::types::{Instant, PageAddress, SubCode};

use crate::alt_svc::AltSvc;
use crate::descriptor::DescriptorError;
use crate::http::{HttpError, MediaType, Method};
use crate::port::{ConnectionId, NetInput, NetOutput, Security};
use crate::records::denied::DeniedRecord;
use crate::records::index::IndexRecord;
use crate::records::links::LinksRecord;
use crate::records::redirect::RedirectRecord;
use crate::records::state::{StateChallenge, StateEnd};
use crate::records::subpages::SubPagesRecord;
use crate::scripts::ScriptLevel;
use crate::subpages::PartNumber;
use crate::url::{IpAddress, UrlError};
use crate::ws::WsError;
use neoteletext_formats::log::LogLine;

/// Which pages the push connection should carry (REQ-WEB-005).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Subscription<'a> {
    /// The whole service.
    All,
    /// Only these pages.
    Pages(&'a [PageAddress]),
}

/// An input to the agent.
#[derive(Clone, Copy, Debug)]
pub enum Input<'a> {
    /// Time has passed: deadlines and the rate limit are checked.
    Tick,
    /// Something happened on a connection.
    Net(NetInput<'a>),
    /// Open the service whose descriptor is at this address.
    OpenService(&'a str),
    /// Open the channel whose folder, or one of whose files, is at this
    /// address (REQ-WEB-018): its `channel.ttx`, or the defaults when it
    /// has none (404 or 410); then its bundle `index.t42`; then pages from
    /// `NNN.tti` or `NNN.t42` in its folder.
    OpenChannel(&'a str),
    /// Fetch the open channel's `contents.txt` (REQ-WEB-025), answered by
    /// [`Event::Contents`], [`Event::ContentsMissing`] or
    /// [`Event::ContentsFailed`]. Interface for ports: a receiver with a
    /// contents view of a static channel asks for it (DEC-2377).
    FetchContents,
    /// Follow a link to a page of another service named in the current
    /// descriptor (Appendix E).
    FollowLink {
        /// The service's short name.
        service: &'a str,
        /// The page.
        page: PageAddress,
        /// The sub-page, if given.
        subcode: Option<SubCode>,
    },
    /// Fetch a page of the current service (REQ-WEB-003, REQ-WEB-007).
    /// On a channel, a sub-page of a page whose list last answered
    /// ([`Input::FetchSubPages`]) is fetched from its own file,
    /// `NNN/SSSS.t42` or `NNN/SSSS.tti`, and nothing else; any other request
    /// asks for the page's file, `NNN.tti` or `NNN.t42` (REQ-WEB-019), and so
    /// does sub-code 3F7F, "any sub-page".
    FetchPage {
        /// The page.
        page: PageAddress,
        /// The sub-page, if given.
        subcode: Option<SubCode>,
    },
    /// Fetch a part of the list of a page of the open channel, `NNN/P.sub`
    /// (REQ-1888), conditionally when its validators are held, answered by
    /// [`Event::SubPages`], [`Event::SubPagesCurrent`],
    /// [`Event::SubPagesMissing`] or [`Event::SubPagesFailed`]. A reader asks
    /// for the parts its rows fall in, [`crate::subpages::parts_of_rows`], and
    /// part 0 says whether the page has a folder.
    FetchSubPages {
        /// The page.
        page: PageAddress,
        /// The part.
        part: PartNumber,
    },
    /// Change the push subscription.
    Subscribe(Subscription<'a>),
    /// One message of the input profile (area INT, decision E.90), sent as
    /// a binary WebSocket message on the push connection: only while it is
    /// open and on the descriptor's own origin
    /// ([`crate::descriptor::Descriptor::push_takes_messages`]), and only up
    /// to [`crate::consts::INPUT_MESSAGE_MAX`] bytes. Anything else is
    /// dropped, with [`Event::InputDropped`]: what it sends never changes
    /// what is fetched.
    Send(InputMessage<'a>),
    /// Fetch one resource outside any channel, in the role given
    /// (REQ-2476, REQ-123): one `GET` with no `Referer`, redirected at most
    /// [`crate::consts::MAX_REDIRECTS`] times to any origin, each address
    /// checked for the local network and a fall from `https` to `http`,
    /// and the connection closed when it ends. Answered by the role's
    /// events and [`Event::ResourceFailed`].
    FetchResource {
        /// What the resource is for.
        role: ResourceRole,
        /// Its `http` or `https` address.
        address: &'a str,
    },
    /// Fetch a script of the open channel by its file name, for the page a
    /// page file's `JS` line or `SCRIPT_REF` record names it for
    /// (neoteletext-common's DEC-7255; DEC-7287 item 10): a script name by
    /// the one rule ([`crate::scripts::ScriptName`]), never an address,
    /// fetched from the file of that name directly in the channel's folder
    /// ([`crate::scripts::script_url`]). Answered by [`Event::Script`] or
    /// [`Event::ScriptFailed`]. The scripts a channel's `channel.ttx`
    /// names need no asking: each follows its page, a page's only when its
    /// page file names no script of its own (script-api.md section 12.6),
    /// so a port asks here for the one a page file names and receives no
    /// second script for that page.
    FetchScript {
        /// The page whose script it is.
        page: PageAddress,
        /// Its sub-page, when the script is a sub-page's.
        subcode: Option<SubCode>,
        /// The script's file name, as the page file gave it.
        name: &'a str,
    },
    /// Fetch a sound file of the open channel by its file name, for a
    /// script's load (neoteletext-common's DEC-7649 item 1): a sound file's
    /// name by the one rule ([`crate::sounds::SoundName`]), never an
    /// address, fetched from the file of that name directly in the
    /// channel's folder ([`crate::sounds::sound_url`]). Answered by
    /// [`Event::Sound`] or [`Event::SoundFailed`]. A live channel and a
    /// snapshot load none.
    FetchSound {
        /// The load the script made, which the answer names again.
        load: u16,
        /// The sound file's name, as the script gave it.
        name: &'a str,
    },
    /// Measure the push connection's round trip, by a WebSocket ping at
    /// most once in [`crate::consts::ROUND_TRIP_EVERY_US`], answered by
    /// [`Event::RoundTrip`] (REQ-RCH-016): on while keys go to the channel,
    /// off otherwise.
    MeasureRoundTrip(bool),
    /// Whether the port can present the push connection as an opened
    /// stream (REQ-6984): off in a new agent. On, the push connection is
    /// asked for with [`Output::OpenPushStream`] in place of
    /// [`Output::Connect`] where its address is secure and the answer that
    /// brought the open service's descriptor named HTTP/3 on that address's
    /// own port, for as long as it said (REQ-6983); the port answers with
    /// [`Input::PushStream`].
    PushOverStream(bool),
    /// The port's answer to [`Output::OpenPushStream`] (REQ-6984).
    PushStream(PushStream<'a>),
}

/// What came of a push stream the agent asked its port to open
/// (REQ-6984).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PushStream<'a> {
    /// The server answered the extended CONNECT (RFC 9220 section 3). The
    /// stream is the push WebSocket only when the agent accepts the
    /// answer: a status of 200 with the push subprotocol.
    Answered {
        /// The address the connection carrying the stream reached, held
        /// to the rule of a TCP peer (REQ-SEC-006).
        peer: IpAddress,
        /// The answer's `:status`.
        status: u16,
        /// The answer's one `sec-websocket-protocol`, if it had one.
        subprotocol: Option<&'a [u8]>,
    },
    /// No stream could be opened: the agent opens the push connection
    /// over HTTP/1.1 at once, and asks for no stream again until told to
    /// with [`Input::PushOverStream`].
    Unavailable,
}

/// One message of the input profile for the push WebSocket
/// ([`Input::Send`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InputMessage<'a> {
    /// The encoded message: one event, or a run of text.
    pub bytes: &'a [u8],
    /// The contact whose move it is, alone (0 the mouse's, 1 to 9 TOUCH's),
    /// below [`crate::consts::PUSH_MOVE_SLOTS`]; `None` for any other
    /// message. A move is written only while the push socket's unsent
    /// bytes are under [`crate::consts::PUSH_UNSENT_BOUND`], and otherwise
    /// held, the contact's latest replacing it, until they fall under it
    /// or any other message is sent, which writes the held moves first
    /// (REQ-RCH-035).
    pub move_of: Option<u8>,
    /// More messages, waiting at the same moment, are given at once after
    /// this one: they are written together, as one send, when the last
    /// comes (REQ-RCH-010). Nothing is ever held back for one that does
    /// not come: whatever input is handled next writes what waits.
    pub more: bool,
}

impl<'a> InputMessage<'a> {
    /// A message alone, written at once: not a move, nothing more waiting.
    #[must_use]
    pub const fn alone(bytes: &'a [u8]) -> Self {
        Self { bytes, move_of: None, more: false }
    }
}

/// Where page bytes came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// A page fetch.
    Page {
        /// The page asked for.
        page: PageAddress,
        /// The sub-page asked for.
        subcode: Option<SubCode>,
    },
    /// The push connection.
    Push,
    /// A channel's bundle, `index.t42`: it may hold any number of the
    /// channel's pages (REQ-WEB-019).
    FrontDoor,
}

/// Page bytes for the format readers (TTI or T42), with what is known
/// about them. The caller decides the format from `media`, detecting it
/// for `text/plain` and `application/octet-stream` (REQ-INP-005).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PageBytes<'a> {
    /// Where they came from.
    pub source: Source,
    /// The declared media type.
    pub media: MediaType,
    /// The address they came from, after redirects, and so their origin.
    pub url: &'a str,
    /// True when they came over an encrypted connection; false means the
    /// security indicator must show (REQ-SEC-008).
    pub secure: bool,
    /// The bytes.
    pub bytes: &'a [u8],
}

/// Why a request failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    /// The connection could not be made or broke.
    Network,
    /// A time limit passed (REQ-SEC-011).
    Timeout,
    /// The response broke the HTTP profile.
    Http(HttpError),
    /// An unexpected status code.
    Status(u16),
    /// More than five redirects (REQ-WEB-003).
    TooManyRedirects,
    /// A redirect that leaves the channel, refused under
    /// [`Config::redirects_within_channel`](super::Config::redirects_within_channel).
    RedirectToOtherChannel,
    /// A channel's file did not pass the check for the format its name
    /// says (REQ-WEB-027).
    Content,
    /// A redirect without a usable `Location`.
    BadRedirect,
    /// An address failed the strict parser.
    Address(UrlError),
    /// An address given as a channel's breaks a rule of a channel's
    /// address, named here (REQ-WEB-023, REQ-1693).
    ChannelAddress(crate::map::MapError),
    /// A media type outside the profile (REQ-WEB-014), or one the file
    /// asked for may not have (REQ-WEB-027): the type the response gave,
    /// named so that a diagnostic says which.
    MediaType(MediaType),
    /// A blocked local-network address (REQ-SEC-006).
    Blocked,
    /// A downgrade from HTTPS to plain HTTP (REQ-SEC-007).
    Downgrade,
    /// An HTTPS address, and the port offers no TLS (REQ-WEB-008).
    TlsUnavailable,
    /// No service is open.
    NoService,
    /// Too many page requests are waiting.
    QueueFull,
    /// The request did not fit in the request buffer.
    RequestTooLarge,
    /// A script was asked for by a name that is not a script name
    /// ([`crate::scripts::ScriptName`]).
    ScriptName,
    /// A script's request was answered from, or redirected to, anywhere
    /// but the file of its name directly in its channel's folder
    /// ([`crate::scripts::may_load`]).
    ScriptOutsideChannel,
    /// A sound file was asked for by a name that is not a sound file's
    /// name ([`crate::sounds::SoundName`]).
    SoundName,
    /// A sound file's request was answered from, or redirected to,
    /// anywhere but the file of its name directly in its channel's folder
    /// ([`crate::sounds::may_load`]).
    SoundOutsideChannel,
}

/// What went wrong on the push connection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PushProblem {
    /// The connection or its set-up failed.
    Failure(Failure),
    /// A WebSocket rule was broken.
    WebSocket(WsError),
    /// Pushed packets were not valid base64.
    Base64,
}

/// Why the push connection ended for good (DOC-1920): trying
/// again would meet the same fault.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PushStop {
    /// The channel closed it with this stop code.
    Closed(u16),
    /// The server refused the upgrade with this HTTP status.
    Refused(u16),
    /// The upgrade was accepted without the push subprotocol: another
    /// server, or another version of this protocol.
    WrongProtocol,
}

/// How a snapshot ended (REQ-6880): the last thing an agent in snapshot
/// mode says, after which it has closed every connection and does nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SnapshotEnd {
    /// The page arrived: on a live channel, its packets were given on and
    /// the server closed normally after a page header; on a static channel,
    /// its file was given on.
    Answered,
    /// The live channel's server answered with a DENIED record of this
    /// status (DOC-1961), also given as [`Event::Denied`].
    Denied(u16),
    /// The live channel's WELCOME did not agree SNAPSHOT: the connection
    /// was closed at once with a normal close, and nothing after WELCOME was
    /// given on (REQ-6879 item 4).
    NotOffered,
    /// Anything else: the connection or a request failed, the time limit
    /// passed ([`Failure::Timeout`]), the page is missing
    /// ([`Failure::Status`] 404), or the server broke the snapshot's
    /// protocol ([`Failure::Content`]: packets before WELCOME, or a
    /// viewer-state record).
    Failed(Failure),
}

/// An event for the viewer and the application.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event<'a> {
    /// The descriptor was read and checked; the service is open.
    ServiceReady {
        /// The service name.
        name: &'a str,
        /// Its initial page.
        initial_page: PageAddress,
        /// The default character set region, if given (decision E.4).
        region: Option<u8>,
        /// The descriptor came over HTTPS.
        secure: bool,
    },
    /// The answer that brought the descriptor or a channel's settings
    /// carried an `Alt-Svc` field, and this is what it named (REQ-6983);
    /// given before [`Event::ServiceReady`]. The agent keeps it for one
    /// thing: whether a push stream may be asked for (REQ-6984).
    AlternativeService(AltSvc),
    /// The descriptor was fetched but is not valid (REQ-WEB-002).
    DescriptorRejected(DescriptorError),
    /// The descriptor could not be fetched.
    DescriptorFailed(Failure),
    /// A page is unchanged (304), or still fresh by its cache lifetime
    /// (REQ-WEB-004): the stored copy is current.
    PageCurrent {
        /// The page.
        page: PageAddress,
        /// The sub-page asked for.
        subcode: Option<SubCode>,
    },
    /// The server has no such page (404, REQ-WEB-003).
    PageNotInService {
        /// The page.
        page: PageAddress,
        /// The sub-page asked for.
        subcode: Option<SubCode>,
    },
    /// A page fetch failed; stored pages are not disturbed (REQ-WEB-003).
    FetchFailed {
        /// The page.
        page: PageAddress,
        /// The sub-page asked for.
        subcode: Option<SubCode>,
        /// Why.
        failure: Failure,
    },
    /// A connection was made without encryption (REQ-WEB-008).
    Unencrypted {
        /// Which connection.
        connection: ConnectionId,
        /// The host.
        host: &'a str,
    },
    /// A connection was refused because of where it led (REQ-SEC-006).
    Blocked {
        /// Which connection.
        connection: ConnectionId,
        /// The host asked for.
        host: &'a str,
    },
    /// A downgrade to plain HTTP was refused (REQ-SEC-007).
    DowngradeRefused {
        /// The host.
        host: &'a str,
    },
    /// The push connection is about to be reported open, and speaks this
    /// version of the input protocol (DEC-6953 items 1 and 2): the one its
    /// WebSocket subprotocol named, `neoteletext_input::OLDEST_VERSION` to
    /// `neoteletext_input::VERSION`. It comes just before
    /// [`Event::PushConnected`]; the port tells its input session
    /// (`SessionOf::set_version`) before the session writes HELLO, and
    /// signs a viewer-state proof under it.
    PushVersion(u32),
    /// The push connection is open.
    PushConnected,
    /// A request on the fetch connection was answered (REQ-WEB-033): for a
    /// developer's view of the channel's network activity, each hop of a
    /// redirect its own.
    Exchanged {
        /// The request's method.
        method: Method,
        /// The address asked for.
        url: &'a str,
        /// The response's status code.
        status: u16,
        /// The body's bytes.
        bytes: usize,
        /// Microseconds from the request to the end of its response.
        elapsed_us: u64,
    },
    /// An [`Input::Send`] was not sent: no push WebSocket is open, the
    /// channel does not take input, or the message is too long.
    InputDropped,
    /// The push WebSocket's round trip, from a ping to its pong
    /// (REQ-RCH-016), while [`Input::MeasureRoundTrip`] is on.
    RoundTrip {
        /// Microseconds.
        microseconds: u64,
    },
    /// The descriptor names a push address, but this build has no push
    /// (the `push` feature, decision E.61): pages are fetched on request
    /// only.
    PushNotCompiledIn,
    /// Packets the push connection carried that were invalid
    /// (neoteletext-common's REQ-1462): a packet whose address does not
    /// decode or whose kind the stream may not carry
    /// ([`neoteletext_core::packet::is_valid_stream_packet`]), a binary
    /// message that is not whole packets (counted as its length divided by
    /// 42, rounded up), a text message (counted as one), or a channel
    /// record that breaks its layout (each of its packets). Each was
    /// discarded with nothing of it applied, and the connection kept.
    /// Given each time the count rises: the port reports it at most once
    /// in [`crate::consts::INVALID_PACKET_REPORT_SECONDS`].
    InvalidPackets {
        /// The count since the push connection opened.
        total: u64,
    },
    /// A log line for the channel's author from a LOG record on the push
    /// connection (DOC-1956, REQ-INP-026): the same line a
    /// TTI `LG` line gives as `Item::Log`, shown only in a developer's
    /// view. At most `MAX_LOG_LINES_PER_PAGE` for each page frame, and as
    /// many before the first.
    Log {
        /// The level and the checked text.
        line: LogLine<'a>,
        /// The page it concerns, if any.
        page: Option<PageAddress>,
    },
    /// A part of a live channel's index (DOC-1955): its
    /// pages are shown at once, added or replacing what was there;
    /// [`IndexRecord::entries`] gives them as `contents.txt`'s entries
    /// and [`IndexRecord::pages`] with their sub-page counts. Nothing is
    /// removed until [`Event::IndexComplete`].
    Index(IndexRecord<'a>),
    /// Every part of an index sending has arrived: the pages and
    /// magazines it listed are the whole index, and every other is
    /// removed (DOC-1955).
    IndexComplete {
        /// The sending's generation.
        generation: u16,
    },
    /// A sub-page's TTI Link Extension links from a LINKS record on the
    /// push connection (DOC-1958, REQ-1494), given as a TTI
    /// file's `LN`, `LK` and `LT` lines give them
    /// ([`LinksRecord::key_links`], [`LinksRecord::number_links`],
    /// [`LinksRecord::text_links`]), for the same store. Part 0 replaces
    /// the links held for that page and sub-code; later parts add to
    /// them. A sub-page sent again without one has no such links.
    Links(LinksRecord<'a>),
    /// A LINKS record broke its sending (DOC-1958): a part out of turn, or
    /// links past a total over the sending's parts. The port drops every
    /// Link Extension link it held for the sub-page, as for any LINKS
    /// record refused (DOC-1952); the packets are counted in
    /// [`Event::InvalidPackets`].
    LinksRefused {
        /// The sub-page's page.
        page: PageAddress,
        /// Its sub-code.
        subcode: SubCode,
    },
    /// A part of a page's list of sub-pages from a SUBPAGES record on the
    /// push connection (DOC-1959, REQ-1503), for the
    /// sub-page list, its count, the view's place and stepping; never the
    /// sub-pages themselves. A record of another `version` of the page
    /// begins a new list; a list is whole when every part has arrived,
    /// and a partial one removes nothing.
    SubPageList(SubPagesRecord<'a>),
    /// Every part of a SUBPAGES sending has arrived, its entries number
    /// its count and ascend over the whole list (DOC-1959): the parts
    /// given as [`Event::SubPageList`] since its part 0 are the page's
    /// whole list, and replace the list held.
    SubPageListComplete {
        /// The page.
        page: PageAddress,
        /// The list's version.
        version: u16,
    },
    /// A SUBPAGES record broke its sending (DOC-1959): the parts of that
    /// version given so far are discarded, and the page keeps the list it
    /// had; the packets are counted in [`Event::InvalidPackets`].
    SubPageListRefused {
        /// The page.
        page: PageAddress,
        /// The version refused.
        version: u16,
    },
    /// The channel's program sent the viewer elsewhere with a REDIRECT
    /// record (DOC-1960, REQ-1688), to a page of the channel
    /// or to an address. The application moves the viewer: it alone can
    /// judge an address by its own rules. Nothing else moves a viewer.
    Redirect(RedirectRecord<'a>),
    /// A selection was refused, or the channel's program is not answering
    /// (DOC-1961, REQ-1481).
    Denied(DeniedRecord<'a>),
    /// The channel's server challenges the viewer's key for this channel
    /// (VS-202, VS-204, VS-205). The port answers exactly once, before it
    /// sends SELECT on a new connection, with a `STATE_PROOF` or a
    /// `STATE_NONE` written by [`neoteletext_input::event::write`] and sent
    /// with [`Input::Send`]; it builds the bytes it signs with
    /// [`crate::viewer_state::signed_bytes`] from its own channel, never
    /// from anything the server sent. A port that keeps no state answers
    /// `STATE_NONE` with [`crate::viewer_state::NoneReason::Stateless`]
    /// (VS-501, VS-504).
    StateChallenge(StateChallenge),
    /// The channel's server ended the viewer's state: the port deletes its
    /// key for this channel only when that key's identifier
    /// ([`crate::viewer_state::key_id`]) is this one (VS-204).
    StateEnd(StateEnd),
    /// The channel suggests that the viewer have the browser remember them
    /// (VS-208): only the browser's own interface may act on it.
    StateKeepOffer,
    /// A live channel (its `channel.ttx` names a push connection,
    /// REQ-WEB-018) is opening its connection: it asks for no bundle, page
    /// file or `contents.txt`, and is connecting, never a page not found,
    /// until [`Event::ChannelLive`].
    ChannelConnecting,
    /// A live channel's first page arrived on its connection.
    ChannelLive,
    /// The push connection was lost; it is retried after this delay.
    PushLost {
        /// Microseconds until the next attempt.
        retry_in_us: u64,
        /// What went wrong, if known.
        problem: Option<PushProblem>,
    },
    /// The push connection ended for good: it is not tried again.
    PushStopped(PushStop),
    /// A link named a service the descriptor does not list: the link is
    /// null (Appendix E.2 rule 2).
    LinkUnknown,
    /// A request was redirected out of the channel and, under
    /// [`Config::redirects_within_channel`](super::Config::redirects_within_channel), not followed. The viewer
    /// confirms the new channel before going there.
    RedirectToOtherChannel {
        /// The address the redirect leads to.
        location: &'a str,
    },
    /// The channel has no `channel.ttx`: the defaults apply
    /// (REQ-WEB-018).
    ChannelDefaults,
    /// The channel's `index.t42` could not be used: it answered with
    /// something other than 200, 404 or 410, or failed its checks. The
    /// channel works without it (REQ-WEB-018).
    BundleFailed(Failure),
    /// The channel's `contents.txt`, unchecked: the caller reads it with
    /// [`crate::contents::read`].
    Contents(&'a [u8]),
    /// The channel has no `contents.txt` (404 or 410).
    ContentsMissing,
    /// The channel's `contents.txt` could not be fetched or used.
    ContentsFailed(Failure),
    /// A part of a page's list of sub-pages, `NNN/P.sub`, unchecked: the
    /// caller reads it with [`crate::subpages::read`]. From now on the page's
    /// sub-pages are fetched from their own files (REQ-1887).
    SubPages {
        /// The page.
        page: PageAddress,
        /// The part.
        part: PartNumber,
        /// The part's bytes.
        bytes: &'a [u8],
    },
    /// A part of a page's list is unchanged (304), or still fresh by its
    /// cache lifetime: the copy the caller holds is current.
    SubPagesCurrent {
        /// The page.
        page: PageAddress,
        /// The part.
        part: PartNumber,
    },
    /// A part of a page's list does not exist (404 or 410). For part 0 the
    /// page has no folder: its sub-pages, if any, are in its page file, which
    /// is where they are fetched from (DOC-2038).
    SubPagesMissing {
        /// The page.
        page: PageAddress,
        /// The part.
        part: PartNumber,
    },
    /// A part of a page's list could not be fetched or used.
    SubPagesFailed {
        /// The page.
        page: PageAddress,
        /// The part.
        part: PartNumber,
        /// Why.
        failure: Failure,
    },
    /// A pointer found by discovery ([`ResourceRole::Discovery`],
    /// REQ-2476), checked and resolved against the final address by
    /// [`crate::discovery::resolve`]; the `Link` header fields' pointers come
    /// first, then the `<link>` elements', each in the order written.
    Pointer {
        /// The target.
        target: &'a str,
        /// What it says it leads to.
        media: crate::discovery::PointerMedia,
        /// Where it was found.
        found: crate::discovery::Found,
    },
    /// Discovery has read the page at `answered`, the final address after
    /// redirects, and reported every pointer it accepted; `refused`
    /// pointers failed [`crate::discovery::resolve`]'s checks.
    DiscoveryDone {
        /// The final address.
        answered: &'a str,
        /// How many pointers were refused.
        refused: usize,
    },
    /// A font file ([`ResourceRole::Font`], REQ-123), unchecked: the port
    /// checks its SHA-256 with [`crate::font_library::check_font`] and
    /// gives it to the process that draws, which reads it strictly.
    Font {
        /// The final address after redirects.
        address: &'a str,
        /// The file's bytes, at most the core's
        /// [`FONT_MAX_FILE_BYTES`](neoteletext_core::consts::FONT_MAX_FILE_BYTES).
        bytes: &'a [u8],
    },
    /// A snapshot ended (REQ-6880): given once, last, by an agent in
    /// snapshot mode ([`Config::snapshot`](super::Config::snapshot)).
    SnapshotEnded(SnapshotEnd),
    /// A resource could not be fetched, or its answer was not one its role
    /// takes.
    ResourceFailed {
        /// The role it was fetched in.
        role: ResourceRole,
        /// Why.
        failure: Failure,
    },
    /// A script of the open channel (neoteletext-common's DEC-7254 and
    /// DEC-7255), unread: fetched from the file of its name directly in the
    /// channel's folder, served with a JavaScript media type, and at most
    /// [`crate::scripts::MAX_SCRIPT_BYTES`] and the body buffer long. It
    /// comes after the page it was fetched with. The port gives it, unread,
    /// to the process that runs scripts.
    Script {
        /// The channel's own script, or a page's.
        level: ScriptLevel,
        /// The page whose script it is; for the channel's own, the page it
        /// was fetched with.
        page: PageAddress,
        /// The sub-page, when the script is a sub-page's.
        subcode: Option<SubCode>,
        /// The script's file name.
        name: &'a str,
        /// The file's bytes.
        bytes: &'a [u8],
    },
    /// A script could not be fetched, or its answer was not a script's:
    /// its page shows as it does with no script.
    ScriptFailed {
        /// The channel's own script, or a page's.
        level: ScriptLevel,
        /// The page, as in [`Event::Script`].
        page: PageAddress,
        /// The sub-page, as in [`Event::Script`].
        subcode: Option<SubCode>,
        /// The script's file name; for a request by a name that is not a
        /// script name ([`Failure::ScriptName`]), the text asked for.
        name: &'a str,
        /// Why.
        failure: Failure,
    },
    /// The open channel's `channel.ttx` names scripts that are not used,
    /// and why: for a developer's log.
    ScriptsIgnored(ScriptsIgnored),
    /// A sound file of the open channel (neoteletext-common's DEC-7649
    /// item 1), unread: fetched from the file of its name directly in the
    /// channel's folder, served as `application/x-teletext-audio` or
    /// `application/octet-stream`, and at most
    /// [`crate::sounds::MAX_SOUND_FILE_BYTES`] and the body buffer long. The
    /// port gives it, unread, to the decoder, which checks every byte with
    /// the audio profile's readers.
    Sound {
        /// The load it answers ([`Input::FetchSound`]).
        load: u16,
        /// The sound file's name.
        name: &'a str,
        /// The file's bytes.
        bytes: &'a [u8],
    },
    /// A sound file could not be fetched, or its answer was not a sound
    /// file's.
    SoundFailed {
        /// The load it answers.
        load: u16,
        /// The sound file's name; for a request by a name that is not a
        /// sound file's ([`Failure::SoundName`]), the text asked for.
        name: &'a str,
        /// Why.
        failure: Failure,
    },
}

/// Why the scripts a channel's `channel.ttx` names are not used.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScriptsIgnored {
    /// The channel is live: a channel whose pages come on a push
    /// connection runs no script (DEC-7282 item 10).
    LiveChannel,
    /// The table of its pages' scripts does not fit the port's buffer
    /// ([`Buffers::scripts`](super::Buffers::scripts)), so none of it is
    /// kept.
    NoRoom,
}

/// What a resource fetched outside any channel is for ([`Input::FetchResource`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResourceRole {
    /// The page at an address the viewer typed, read for the pointers to
    /// its channel (REQ-2476): asked for with `Accept: text/html`; only an
    /// answer of 200 with `text/html` is read, and of its body only the
    /// first [`crate::discovery::DISCOVERY_BODY_BYTES`], after which the
    /// connection is closed.
    Discovery,
    /// A font file the user named by its address (REQ-123): accepted only
    /// with status 200 and the media type `application/x-font-bdf` or
    /// `application/octet-stream`, and at most the core's
    /// [`FONT_MAX_FILE_BYTES`](neoteletext_core::consts::FONT_MAX_FILE_BYTES).
    Font,
}

/// An output of the agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Output<'a> {
    /// Open a connection.
    Connect {
        /// Which connection.
        connection: ConnectionId,
        /// The host, without brackets.
        host: &'a str,
        /// The port.
        port: u16,
        /// Plain or TLS.
        security: Security,
    },
    /// Send bytes.
    Send {
        /// Which connection.
        connection: ConnectionId,
        /// The bytes.
        bytes: &'a [u8],
    },
    /// Close a connection.
    Close {
        /// Which connection.
        connection: ConnectionId,
    },
    /// Open the push WebSocket as a stream (REQ-6984): the port sends an
    /// extended CONNECT with these on a connection of its own (RFC 9220
    /// section 3), and answers with [`Input::PushStream`]. From an
    /// accepted answer the stream is [`ConnectionId::Push`]: its content
    /// is what [`Output::Send`] gives and `NetInput::Received` takes.
    OpenPushStream {
        /// The host, without brackets: the name the certificate is
        /// checked against.
        host: &'a str,
        /// The push address's port.
        port: u16,
        /// The push address's authority, for `:authority`.
        authority: &'a [u8],
        /// Its path and query, for `:path`.
        path: &'a str,
        /// The subprotocol to offer.
        subprotocol: &'a str,
        /// What the agent names itself as, for `user-agent`.
        user_agent: &'a [u8],
    },
    /// The next time the agent needs an [`Input::Tick`].
    Timer {
        /// When.
        at: Instant,
    },
    /// Page bytes for the format readers.
    PageBytes(PageBytes<'a>),
    /// An event.
    Event(Event<'a>),
}

impl<'a> Output<'a> {
    /// The output as a network action for [`crate::port::Pump`], if it is
    /// one.
    #[must_use]
    pub const fn net(&self) -> Option<NetOutput<'a>> {
        match *self {
            Self::Connect { connection, host, port, security } => {
                Some(NetOutput::Connect { connection, host, port, security })
            }
            Self::Send { connection, bytes } => Some(NetOutput::Send(connection, bytes)),
            Self::Close { connection } => Some(NetOutput::Close(connection)),
            _ => None,
        }
    }
}

/// The output sink.
pub type Sink<'s> = dyn FnMut(Output<'_>) + 's;
