//! NetEase Cloud Music integration.
//!
//! The protocol client is implemented independently from the public wire
//! description; it does not depend on a Node sidecar or another application's
//! source tree.

pub mod client;
pub mod crypto;
pub mod model;
mod service;

pub use client::Client;
pub use model::{
    OnlineAccount, OnlineAlbum, OnlineArtist, OnlineCreator, OnlinePlaylist, OnlineSong, QrStatus,
    Quality, SearchPlaylists, SearchSongs, StreamTicket,
};
pub use service::{
    CachedTrack, OnlineService, ensure_cached, fetch_cover, fetch_lyrics, shared, track_for_song,
};

use crate::services::api::ApiError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("NetEase request timed out; please try again")]
    Timeout,
    #[error("Unable to reach NetEase Cloud Music; check the network")]
    Transport,
    #[error("The NetEase session has expired; sign in again")]
    Authentication,
    #[error("This content requires a NetEase login or membership")]
    Permission,
    #[error("NetEase requires additional verification; sign in with a QR code")]
    Restricted,
    #[error("NetEase is receiving too many requests; please wait a moment and try again")]
    RateLimited,
    #[error("The account or password is incorrect")]
    Credentials,
    #[error("This song is temporarily unavailable or has no copyright")]
    Unavailable,
    #[error("NetEase returned data that could not be recognized")]
    InvalidResponse,
    #[error("The NetEase device identifier is invalid")]
    InvalidDeviceId,
    #[error("The NetEase request was cancelled")]
    Cancelled,
    #[error("NetEase is temporarily unavailable (status {0})")]
    Service(i64),
}

impl Error {
    pub fn user_message(&self) -> String {
        self.to_string()
    }
}

impl From<Error> for ApiError {
    fn from(error: Error) -> Self {
        match error {
            Error::Authentication => {
                ApiError::Network("Sign in to NetEase to use this feature".to_owned())
            }
            Error::Permission | Error::Restricted => ApiError::Network(error.to_string()),
            other => ApiError::Network(other.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Asks the NetEase CDN for a downscaled copy of an artwork URL.
///
/// Full-size covers are commonly 1000–2000 px square. Decoding one costs
/// 4–16 MiB of RGBA memory and GPUI keeps the decoded image in its asset
/// cache, so artwork should always be requested at the size it is drawn at.
pub fn sized_cover_url(url: &str, size: u32) -> String {
    if url.contains("param=") {
        return url.to_owned();
    }
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}param={size}y{size}")
}
