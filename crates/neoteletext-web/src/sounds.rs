//! A channel's sound files: where a sound file may come from and what its
//! answer must be (neoteletext-common's DEC-7649 items 1 and 2).
//!
//! A JavaScript page loads a sound file, or streams a long one, by its
//! file name ([`SoundName`]), never by an address: the script names it,
//! and only the fetcher turns the name into an address, by
//! [`sound_url`]. The file is the audio profile's `.ttau` carriage
//! (REQ-AUD-008), every byte of which is checked by the audio crate's
//! readers, so its content is never sniffed here.
//!
//! **Each rule on sound files is decided in one function here**, as
//! [`crate::scripts`] decides each rule on scripts:
//!
//! | Rule | Function |
//! |---|---|
//! | A sound file comes only from its channel's own folder (DEC-7649 items 1 and 5) | [`sound_url`], [`may_load`] |
//! | A sound file is served as `application/x-teletext-audio` or `application/octet-stream` (DEC-7649 choice (a)) | [`media_accepted`] |

pub use neoteletext_core::consts::{
    MAX_SOUND_FILE_BYTES, MAX_SOUND_NAME, MAX_SOUND_STEM, MAX_SOUNDS_PER_FILE, MIN_SOUND_NAME, MIN_SOUND_STEM,
    SOUND_EXTENSION,
};
pub use neoteletext_core::types::SoundName;

use crate::channel::{self, ChannelFile};
use crate::http::MediaType;
use crate::url::{Url, UrlError};

/// The address of the sound file `name` of the channel at `folder`: the
/// file of that name directly in the folder, and nothing else. No other
/// code makes a sound file's address.
///
/// # Errors
/// [`UrlError`] when the folder's address with the name is longer than an
/// address may be.
pub fn sound_url(folder: &Url, name: SoundName) -> Result<Url, UrlError> {
    channel::file_url(folder, ChannelFile::Sound(name))
}

/// Whether the sound file `name` of the channel at `folder` may be loaded
/// from `url`: by the rule a script's file is held to
/// ([`crate::scripts::may_load`]), only from the file of that name directly
/// in the channel's folder, over `http` or `https`, inside the channel by
/// the engine's one rule, with no query or fragment; the one other address
/// that passes is the same file after an upgrade from `http` to `https`
/// on the same host between the default ports (REQ-WEB-021). A folder
/// inside a channel is another channel, so a sound file is never taken
/// from one.
///
/// The agent asks this of every address a sound file's request is
/// redirected to, whatever its configuration says of redirects, and of the
/// address that answered.
#[must_use]
pub fn may_load(folder: &Url, name: SoundName, url: &Url) -> bool {
    crate::scripts::may_load_file(folder, ChannelFile::Sound(name), url)
}

/// Whether a response of this media type may be a sound file (DEC-7649
/// choice (a)): the project's own type, `application/x-teletext-audio`, or
/// `application/octet-stream`, the type a static host gives an extension
/// it does not know. Every byte of the file is checked by the audio
/// profile's readers, so the content is never examined to decide it.
#[must_use]
pub const fn media_accepted(media: MediaType) -> bool {
    matches!(media, MediaType::TeletextAudio | MediaType::OctetStream)
}

#[cfg(test)]
mod tests;
