//! The live feed: which inputs are live, and how a live source is opened
//! and collected for a session (REQ-CLI-002, REQ-SEC-018).

use super::{Options, config, load};
use crate::Failure;
use crate::session::Session;
use crate::source::{Finished, Source};
use neoteletext_core::consts::LINK_SCHEME;
use neoteletext_core::fsm::PageState;
use neoteletext_core::types::{PageAddress, SubCode};

/// The schemes a link may wrap (REQ-1672 item 2).
const LINK_TARGETS: [&str; 2] = ["http://", "https://"];

/// Whether `text` starts with `prefix`, whatever the letters' case, as a
/// URI's scheme may (RFC 3986 section 3.1); and what follows it.
fn after_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let start = text.get(..prefix.len())?;
    start.eq_ignore_ascii_case(prefix).then(|| text.get(prefix.len()..)).flatten()
}

/// Why an input cannot be opened as an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpeningError {
    /// A link (`neottx:`, the core's `LINK_SCHEME`) that wraps no `http`
    /// or `https` address (REQ-1672 item 2).
    LinkWrapsNoWebAddress,
    /// A channel's address that the map refuses (REQ-1693 item 4): the
    /// address, which the message repeats.
    NotAChannelAddress(String),
}

impl core::fmt::Display for OpeningError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::LinkWrapsNoWebAddress => write!(
                formatter,
                "{LINK_SCHEME} wraps an http or https address, as in {LINK_SCHEME}https://example.org/channel/"
            ),
            Self::NotAChannelAddress(address) => write!(formatter, "{address:?} is not an address of a channel"),
        }
    }
}

impl std::error::Error for OpeningError {}

/// The address to open for `input`: a link's wrapped
/// address, which then goes as a plain address does, and any other input
/// as it is (REQ-1672, TODO-1679).
///
/// # Errors
/// [`OpeningError::LinkWrapsNoWebAddress`] for a link that wraps no `http`
/// or `https` address.
pub fn link_address(input: &str) -> Result<&str, OpeningError> {
    let Some(wrapped) = after_prefix(input, LINK_SCHEME) else { return Ok(input) };
    if LINK_TARGETS.iter().any(|scheme| after_prefix(wrapped, scheme).is_some()) {
        Ok(wrapped)
    } else {
        Err(OpeningError::LinkWrapsNoWebAddress)
    }
}

/// Where an address goes inside its channel (REQ-1693), for a viewer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Opening {
    /// The page and sub-code it names; `None` arrives at the channel's
    /// initial page, as `contents` and `wall` do in a viewer that shows
    /// neither.
    pub page: Option<(PageAddress, SubCode)>,
    /// The page parameters that go with that selection, as written.
    pub parameters: String,
}

/// Where `input` goes inside its channel. A channel's address follows the
/// map, normalised as it says; anything else that opens names no place.
///
/// # Errors
/// [`OpeningError::NotAChannelAddress`] for a channel's address the map
/// refuses (REQ-1693 item 4), [`OpeningError::LinkWrapsNoWebAddress`] for
/// a link that wraps no `http` or `https` address.
#[cfg(feature = "live")]
pub fn opening(input: &str) -> Result<Opening, OpeningError> {
    use neoteletext_web::channel::is_channel_address;
    use neoteletext_web::map::{MapAddress, Place};
    let address = link_address(input)?;
    if !is_channel_address(address) {
        return Ok(Opening::default());
    }
    let read = MapAddress::read_opened(address).map_err(|_| OpeningError::NotAChannelAddress(address.to_owned()))?;
    Ok(match read.place {
        Some(Place::Page { page, subcode, parameters }) => Opening {
            page: Some((page, subcode.unwrap_or(SubCode::ANY))),
            parameters: parameters.unwrap_or_default().to_owned(),
        },
        // DEC-1730: an address's query goes with the selection it arrives at.
        None => Opening { page: None, parameters: read.query.unwrap_or_default().to_owned() },
        Some(Place::Contents | Place::Wall) => Opening::default(),
    })
}

/// A build without the `live` feature opens no address.
///
/// # Errors
/// Never.
#[cfg(not(feature = "live"))]
pub fn opening(_input: &str) -> Result<Opening, OpeningError> {
    Ok(Opening::default())
}

/// True for inputs that are live feeds or web services.
#[must_use]
pub fn is_live(input: &str) -> bool {
    input.starts_with("zxnet:")
        || after_prefix(input, LINK_SCHEME).is_some()
        || input.starts_with("wss://")
        || input.starts_with("http://")
        || input.starts_with("https://")
}

/// Starts the fetcher process for a live input (REQ-SEC-018).
#[cfg(feature = "live")]
fn live_source(options: &Options) -> Result<Box<dyn Source>, Failure> {
    crate::live::open(
        &options.input,
        options.no_sandbox,
        options.allow_local.as_ref(),
        options.proxy.as_deref(),
        options.region.is_some(),
        options.walk,
    )
}

/// A build without the `live` feature has no web module to fetch with.
#[cfg(not(feature = "live"))]
fn live_source(_options: &Options) -> Result<Box<dyn Source>, Failure> {
    Err(crate::not_in_build("live feeds and web services", "live"))
}

/// Collects a live source for `--duration` seconds, or until `wanted` is
/// stored and complete (REQ-CLI-002). On a live channel the page wanted, or
/// none, is selected on its push connection (DEC-2445).
pub(super) fn load_live(options: &Options, wanted: Option<(PageAddress, SubCode)>) -> Result<Session, Failure> {
    let config = config(options)?;
    let mut session = Session::new(config, options.pages);
    let mut source = live_source(options)?;
    #[cfg(feature = "live")]
    let mut selecting = {
        session.keep(neoteletext_input::is_input_packet);
        super::select::Selecting::new(wanted)
    };
    let start = std::time::Instant::now();
    let limit = std::time::Duration::from_secs(options.duration);
    // A sub-page named is asked for itself, so that a channel's fetcher
    // reads its page's list and then its own file, as the browser's agent
    // does (REQ-1887, REQ-1888; DEC-7682 item 4).
    if let Some((page, subcode)) = wanted {
        source.request(page, subcode);
    }
    let mut asked_initial = wanted.is_some();
    while start.elapsed() < limit {
        let now = neoteletext_core::types::Instant(u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX));
        let alive = source.poll(&mut session, now);
        for notice in source.notices() {
            #[cfg(feature = "live")]
            selecting.notice(&notice, source.as_mut());
            match notice {
                crate::pipe::Notice::InitialPage(mpp) if !asked_initial => {
                    if let Some(page) = PageAddress::from_mpp(mpp) {
                        source.request(page, SubCode::ANY);
                        asked_initial = true;
                    }
                }
                crate::pipe::Notice::Message(text) => eprintln!("neottx: {text}"),
                _ => {}
            }
        }
        #[cfg(feature = "live")]
        selecting.turn(&mut session, source.as_mut());
        let done = wanted
            .and_then(|(page, subcode)| session.page(page, subcode))
            .is_some_and(|page| page.state == PageState::Complete);
        if done || !alive {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    session.channel_index = source.index();
    // Asked before `finish`, whose own headers count as packets.
    let nothing_arrived = session.packets_received() == 0;
    session.finish();
    if nothing_arrived {
        return Err((crate::exit::INPUT, format!("{}: nothing arrived", options.input)));
    }
    Ok(session)
}

/// Opens an input for a viewer: a file read whole, or a live feed.
///
/// # Errors
/// A [`Failure`]: the exit status and the message for the user (DEC-2451),
/// when the file cannot be read, or the live feed's fetcher cannot be
/// started.
pub fn open_live(options: &Options) -> Result<(Session, Box<dyn Source>), Failure> {
    if is_live(&options.input) {
        let config = config(options)?;
        let session = Session::new(config, options.pages);
        let source = live_source(options)?;
        return Ok((session, source));
    }
    Ok((load(options)?, Box::new(Finished)))
}
