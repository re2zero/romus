use std::path::{Path, PathBuf};

use super::{MediaError, MediaErrorKind, MediaRecovery, MediaResult};

/// The encoded input consumed by [`super::AudioPlayer`].
#[derive(Clone, Debug)]
pub struct AudioSource {
    path: PathBuf,
}

impl AudioSource {
    pub fn from_path(path: impl AsRef<Path>) -> MediaResult<Self> {
        let path = path.as_ref().to_path_buf();
        if !path.is_file() {
            return Err(MediaError::new(
                MediaErrorKind::SourceNotFound,
                format!("audio file does not exist: {}", path.display()),
                MediaRecovery::None,
            ));
        }
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}
