use std::{error::Error, fmt, io, sync::Arc};

/// A backend-independent category for media failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaErrorKind {
    InvalidInput,
    Io { kind: io::ErrorKind },
    SourceNotFound,
    UnsupportedContainer,
    UnsupportedCodec,
    UnsupportedOperation,
    Decode,
    AudioOutput,
    Backend,
}

/// The action a host can reasonably offer after a media failure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaRecovery {
    #[default]
    None,
    Retry,
}

/// A structured, presentation-independent media failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaError {
    pub kind: MediaErrorKind,
    pub message: Arc<str>,
    pub recovery: MediaRecovery,
}

impl MediaError {
    pub fn new(
        kind: MediaErrorKind,
        message: impl Into<Arc<str>>,
        recovery: MediaRecovery,
    ) -> Self {
        Self {
            kind,
            message: message.into(),
            recovery,
        }
    }

    pub fn backend(message: impl Into<Arc<str>>) -> Self {
        Self::new(MediaErrorKind::Backend, message, MediaRecovery::None)
    }

    pub fn invalid_input(message: impl Into<Arc<str>>) -> Self {
        Self::new(MediaErrorKind::InvalidInput, message, MediaRecovery::None)
    }

    pub fn io(context: impl fmt::Display, error: io::Error) -> Self {
        let kind = error.kind();
        Self::new(
            if kind == io::ErrorKind::NotFound {
                MediaErrorKind::SourceNotFound
            } else {
                MediaErrorKind::Io { kind }
            },
            format!("{context}: {error}"),
            if matches!(
                kind,
                io::ErrorKind::Interrupted
                    | io::ErrorKind::TimedOut
                    | io::ErrorKind::WouldBlock
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::ConnectionReset
            ) {
                MediaRecovery::Retry
            } else {
                MediaRecovery::None
            },
        )
    }

    pub fn from_error(
        kind: MediaErrorKind,
        recovery: MediaRecovery,
        context: impl fmt::Display,
        error: impl fmt::Display,
    ) -> Self {
        Self::new(kind, format!("{context}: {error}"), recovery)
    }

    pub fn unsupported(message: impl Into<Arc<str>>) -> Self {
        Self::new(
            MediaErrorKind::UnsupportedOperation,
            message,
            MediaRecovery::None,
        )
    }

    pub fn retryable(&self) -> bool {
        self.recovery != MediaRecovery::None
    }
}

impl fmt::Display for MediaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.message.fmt(formatter)
    }
}

impl Error for MediaError {}

pub type MediaResult<T> = Result<T, MediaError>;
