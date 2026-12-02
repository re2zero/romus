//! Minimal symphonia + CPAL audio engine used by the player.
//!
//! The UI-independent engine mirrors the surface the player previously
//! consumed from `gpui_media` (states, timeline, seek, volume) without the
//! video and streaming layers. Output/queue logic is adapted from the
//! MIT-licensed `gpui_media` crate (cradiy/gpui-fusion).

mod error;
mod output;
mod player;
mod source;
mod timeline;
mod worker;

pub use error::{MediaError, MediaErrorKind, MediaRecovery, MediaResult};
pub use player::{AudioInfo, AudioPlayer, AudioPlayerEvent, AudioPlayerOptions};
pub use source::AudioSource;
pub use timeline::PlaybackTimeline;

/// Playback state shared with the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    Loading,
    Playing,
    Paused,
    Seeking,
    Ended,
    Error(std::sync::Arc<MediaError>),
}

/// Tradeoff between seek precision and latency (kept for API compatibility).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SeekMode {
    Accurate,
    Interactive,
    #[default]
    KeyFrame,
}
