use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::client::Client;
use super::model::{
    OnlineAccount, OnlinePlaylist, OnlineSong, QrStatus, Quality, SearchPlaylists, SearchSongs,
    StreamTicket,
};
use super::{Error, Result};
use crate::services::api::{OnlineTrackInfo, TrackCredit, TrackResponse};
use crate::services::local::LocalStore;

const SESSION_VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, Serialize)]
struct StoredSession {
    version: u32,
    device_id: String,
    #[serde(default)]
    cookie: String,
    #[serde(default)]
    account: Option<OnlineAccount>,
}

/// A playable file resolved from the online cache or local library, plus
/// whether NetEase only served a limited preview for this session.
#[derive(Clone, Debug)]
pub struct CachedTrack {
    pub path: PathBuf,
    pub trial: bool,
}

pub struct OnlineService {
    client: Client,
    http: reqwest::Client,
    account: RwLock<Option<OnlineAccount>>,
    liked_ids: RwLock<HashSet<i64>>,
    saved_playlist_ids: RwLock<HashSet<i64>>,
    session_path: PathBuf,
    cache_dir: PathBuf,
    library_dir: PathBuf,
    initialized: AtomicBool,
    init_lock: tokio::sync::Mutex<()>,
    quality: RwLock<Quality>,
}

static SERVICE: OnceLock<OnlineService> = OnceLock::new();

pub fn shared() -> &'static OnlineService {
    SERVICE.get_or_init(OnlineService::load_default)
}

impl OnlineService {
    fn load_default() -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_default();
        let session_path = session_path();
        let stored = read_session(&session_path);
        let client = stored
            .as_ref()
            .and_then(|session| {
                Client::with_device_id(http.clone(), session.device_id.clone()).ok()
            })
            .unwrap_or_else(|| Client::new(http.clone()));
        if let Some(session) = &stored {
            client.restore_cookie(&session.cookie);
        }
        let account = stored.as_ref().and_then(|session| session.account.clone());
        // v2 separates preview fragments from full tracks. Older caches stored
        // both under the same name and could mistake a 30-second trial for a
        // complete song after the user signed in.
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("romus/online/v2");
        let library_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("romus/online");
        Self {
            client,
            http,
            account: RwLock::new(account),
            liked_ids: RwLock::new(HashSet::new()),
            saved_playlist_ids: RwLock::new(HashSet::new()),
            session_path,
            cache_dir,
            library_dir,
            initialized: AtomicBool::new(false),
            init_lock: tokio::sync::Mutex::new(()),
            quality: RwLock::new(Quality::Exhigh),
        }
    }

    pub fn current_account(&self) -> Option<OnlineAccount> {
        self.account
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn is_logged_in(&self) -> bool {
        self.current_account().is_some() && self.client.has_login_cookie()
    }

    /// Membership currently grants full playback of `fee = 1` tracks.
    pub fn is_vip_account(&self) -> bool {
        self.current_account()
            .and_then(|account| account.vip_type)
            .is_some_and(|vip_type| vip_type > 0)
    }

    /// Whether this account can stream the whole track. NetEase marks
    /// membership-only songs with `fee = 1`; guests and regular accounts only
    /// receive a 30-second preview for them.
    pub fn song_playable(&self, song: &OnlineSong) -> bool {
        song.fee != 1 || self.is_vip_account()
    }

    pub fn quality(&self) -> Quality {
        *self
            .quality
            .read()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub fn set_quality(&self, quality: Quality) {
        *self
            .quality
            .write()
            .unwrap_or_else(|error| error.into_inner()) = quality;
    }

    /// Directory that holds cached stream fragments.
    pub fn cache_directory(&self) -> &Path {
        &self.cache_dir
    }

    /// Total size of the cached stream fragments, in bytes.
    pub fn cache_size(&self) -> u64 {
        let Ok(entries) = std::fs::read_dir(&self.cache_dir) else {
            return 0;
        };
        entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| entry.metadata().ok())
            .filter(|metadata| metadata.is_file())
            .map(|metadata| metadata.len())
            .sum()
    }

    /// Removes every cached stream fragment. Currently playing files keep
    /// working because their handles are already open.
    pub async fn clear_cache(&self) -> Result<()> {
        match tokio::fs::remove_dir_all(&self.cache_dir).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(Error::Transport),
        }
    }

    pub fn liked_ids(&self) -> HashSet<i64> {
        self.liked_ids
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    pub fn is_liked(&self, song_id: i64) -> bool {
        self.liked_ids
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .contains(&song_id)
    }

    pub fn is_saved_playlist(&self, playlist_id: i64) -> bool {
        self.saved_playlist_ids
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .contains(&playlist_id)
    }

    /// Restores a saved login once per process. Network failures keep the
    /// stored account visible; an explicit rejection clears it.
    pub async fn initialize(&self) {
        let _guard = self.init_lock.lock().await;
        if self.initialized.load(Ordering::Acquire) {
            return;
        }
        if self.client.has_login_cookie() {
            match self.client.account().await {
                Ok(account) => {
                    log::info!("NetEase account vip_type={:?}", account.vip_type);
                    self.set_account(Some(account));
                }
                Err(Error::Authentication) => {
                    self.client.clear_session();
                    self.set_account(None);
                    self.remove_session();
                }
                Err(error) => {
                    log::warn!("unable to verify the NetEase session: {error}");
                }
            }
        } else if self.current_account().is_some() {
            self.set_account(None);
        }
        self.initialized.store(true, Ordering::Release);
    }

    pub async fn ensure_guest(&self) -> Result<()> {
        self.initialize().await;
        // Registering an anonymous device over a signed-in session would
        // replace the account context; the stored MUSIC_U is already enough.
        if self.client.has_login_cookie() || self.client.guest_initialized() {
            return Ok(());
        }
        let _guard = self.init_lock.lock().await;
        if self.client.guest_initialized() {
            return Ok(());
        }
        self.client.initialize_guest().await?;
        self.save_session();
        Ok(())
    }

    pub async fn begin_qr_login(&self) -> Result<String> {
        self.client.clear_session();
        self.set_account(None);
        self.liked_ids
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
        self.saved_playlist_ids
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
        let key = self.client.qr_key().await?;
        self.save_session();
        Ok(key)
    }

    pub async fn check_qr_login(&self, key: &str) -> Result<QrStatus> {
        let status = self.client.qr_check(key).await?;
        if status == QrStatus::Authorized {
            let account = self.client.account().await?;
            self.set_account(Some(account));
        }
        Ok(status)
    }

    pub async fn logout(&self) -> Result<()> {
        let result = self.client.logout().await;
        self.set_account(None);
        self.liked_ids
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
        self.saved_playlist_ids
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .clear();
        self.remove_session();
        result
    }

    pub async fn discover(&self) -> Result<Vec<OnlinePlaylist>> {
        self.ensure_guest().await?;
        self.client.discover().await
    }

    pub async fn charts(&self) -> Result<Vec<OnlinePlaylist>> {
        self.ensure_guest().await?;
        self.client.charts().await
    }

    pub async fn playlist_categories(&self) -> Result<Vec<String>> {
        self.ensure_guest().await?;
        self.client.playlist_catalogue().await
    }

    pub async fn category_playlists(
        &self,
        category: &str,
        offset: u64,
    ) -> Result<(Vec<OnlinePlaylist>, bool)> {
        self.ensure_guest().await?;
        self.client.top_playlists(category, offset).await
    }

    pub async fn search_songs(&self, keywords: &str, offset: u64) -> Result<SearchSongs> {
        self.ensure_guest().await?;
        self.client.search_songs(keywords, offset).await
    }

    pub async fn search_playlists(&self, keywords: &str, offset: u64) -> Result<SearchPlaylists> {
        self.ensure_guest().await?;
        self.client.search_playlists(keywords, offset).await
    }

    pub async fn playlist(&self, id: i64) -> Result<(OnlinePlaylist, Vec<OnlineSong>)> {
        self.ensure_guest().await?;
        self.client.playlist(id).await
    }

    pub async fn stream_ticket(&self, id: i64) -> Result<StreamTicket> {
        self.ensure_guest().await?;
        self.client.stream(id, self.quality()).await
    }

    pub async fn lyrics(&self, id: i64) -> Result<String> {
        self.ensure_guest().await?;
        self.client.lyrics(id).await
    }

    pub async fn refresh_liked_ids(&self) -> Result<HashSet<i64>> {
        let account = self.require_account()?;
        self.ensure_guest().await?;
        let ids = self.client.liked_ids(account.id).await?;
        let set = ids.into_iter().collect::<HashSet<_>>();
        *self
            .liked_ids
            .write()
            .unwrap_or_else(|error| error.into_inner()) = set.clone();
        Ok(set)
    }

    pub async fn liked_songs(&self) -> Result<Vec<OnlineSong>> {
        let account = self.require_account()?;
        self.refresh_liked_ids().await?;
        self.client.liked_songs(account.id).await
    }

    pub async fn saved_playlists(&self) -> Result<Vec<OnlinePlaylist>> {
        let account = self.require_account()?;
        self.ensure_guest().await?;
        let playlists = self.client.saved_playlists(account.id).await?;
        *self
            .saved_playlist_ids
            .write()
            .unwrap_or_else(|error| error.into_inner()) =
            playlists.iter().map(|playlist| playlist.id).collect();
        Ok(playlists)
    }

    pub async fn like(&self, song_id: i64, liked: bool) -> Result<()> {
        self.require_account()?;
        self.ensure_guest().await?;
        self.client.like(song_id, liked).await?;
        let mut ids = self
            .liked_ids
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if liked {
            ids.insert(song_id);
        } else {
            ids.remove(&song_id);
        }
        Ok(())
    }

    pub async fn subscribe_playlist(&self, id: i64, subscribed: bool) -> Result<()> {
        self.require_account()?;
        self.ensure_guest().await?;
        self.client.subscribe_playlist(id, subscribed).await?;
        let mut ids = self
            .saved_playlist_ids
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if subscribed {
            ids.insert(id);
        } else {
            ids.remove(&id);
        }
        Ok(())
    }

    pub async fn ensure_cached(&self, info: &OnlineTrackInfo) -> Result<CachedTrack> {
        // A persisted track already lives in the local library; prefer it over
        // the disposable preview cache so clearing the cache never forces a
        // download of music the user already owns a copy of.
        if info.persist
            && let Ok(store) = LocalStore::shared()
            && let Some(local) = store.online_track(info.song_id)
            && let Ok(path) = store.track_path(&local.id)
            && path.is_file()
        {
            return Ok(CachedTrack { path, trial: false });
        }
        if let Some(path) = self.cached_path(info.song_id) {
            return Ok(CachedTrack { path, trial: false });
        }
        let trial_cached = self.trial_cached_path(info.song_id);
        // A guest cannot unlock a full stream by asking again. Reuse the
        // fragment instead of re-downloading it on every play.
        if !self.is_logged_in()
            && let Some(path) = trial_cached
        {
            return Ok(CachedTrack { path, trial: true });
        }
        let ticket = self.stream_ticket(info.song_id).await?;
        let extension = normalized_format(&ticket.format);
        let directory = self.cache_dir.clone();
        tokio::fs::create_dir_all(&directory)
            .await
            .map_err(|_| Error::Transport)?;
        let (path, part) = if ticket.trial {
            log::info!("NetEase returned a trial stream for song {}", info.song_id);
            if let Some(path) = trial_cached {
                return Ok(CachedTrack { path, trial: true });
            }
            (
                directory.join(format!("{}.trial.{}", info.song_id, extension)),
                directory.join(format!("{}.trial.{}.part", info.song_id, extension)),
            )
        } else {
            (
                directory.join(format!("{}.{}", info.song_id, extension)),
                directory.join(format!("{}.{}.part", info.song_id, extension)),
            )
        };
        self.download_to_file(&ticket.url, &part).await?;
        tokio::fs::rename(&part, &path)
            .await
            .map_err(|_| Error::Transport)?;
        Ok(CachedTrack {
            path,
            trial: ticket.trial,
        })
    }

    /// Copies a downloaded online track into the managed local library and
    /// registers it. Cover art and lyrics are best-effort.
    pub async fn persist_cached(
        &self,
        info: &OnlineTrackInfo,
        cached_path: &Path,
        favorite: bool,
    ) -> Result<TrackResponse> {
        let store = LocalStore::shared().map_err(|_| Error::InvalidResponse)?;
        if let Some(existing) = store.online_track(info.song_id) {
            if favorite && !existing.favorite {
                return store
                    .set_favorite(&existing.id, true)
                    .map_err(|_| Error::InvalidResponse);
            }
            return Ok(existing);
        }
        let directory = self.library_dir.clone();
        tokio::fs::create_dir_all(&directory)
            .await
            .map_err(|_| Error::Transport)?;
        let extension = cached_path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("mp3")
            .to_owned();
        let file_name = library_file_name(info, &extension);
        let destination = directory.join(file_name);
        if !destination.is_file() {
            tokio::fs::copy(cached_path, &destination)
                .await
                .map_err(|_| Error::Transport)?;
        }
        let lyrics = self
            .lyrics(info.song_id)
            .await
            .ok()
            .filter(|text| !text.trim().is_empty());
        let artwork = match info.cover_url.as_deref() {
            // Persisted covers are only ever drawn at player/card sizes.
            // Keeping the original 1000–2000 px image doubles the on-disk
            // library size and makes every later local decode expensive.
            Some(url) => self
                .fetch_cover_bytes(&super::sized_cover_url(url, 600))
                .await
                .ok(),
            None => None,
        };
        store
            .import_online_track(destination, info, favorite, lyrics, artwork)
            .map_err(|_| Error::InvalidResponse)
    }

    pub async fn fetch_cover_bytes(&self, url: &str) -> Result<(String, Vec<u8>)> {
        let response = self
            .http
            .get(url)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    Error::Timeout
                } else {
                    Error::Transport
                }
            })?;
        if !response.status().is_success() {
            return Err(Error::Transport);
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("image/jpeg")
            .to_owned();
        let bytes = response
            .bytes()
            .await
            .map_err(|_| Error::Transport)?
            .to_vec();
        Ok((sniff_image_type(&content_type, &bytes), bytes))
    }

    /// Streams the encoded track straight to disk. Buffering a whole song in
    /// memory added 10–50 MiB per play, and the freed buffers tended to stay
    /// resident in allocator arenas after a skip.
    async fn download_to_file(&self, url: &str, path: &Path) -> Result<()> {
        use tokio::io::AsyncWriteExt;

        let mut response = self
            .http
            .get(url)
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    Error::Timeout
                } else {
                    Error::Transport
                }
            })?;
        if !response.status().is_success() {
            return Err(Error::Unavailable);
        }
        let mut file = tokio::fs::File::create(path)
            .await
            .map_err(|_| Error::Transport)?;
        while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
            file.write_all(&chunk).await.map_err(|_| Error::Transport)?;
        }
        file.flush().await.map_err(|_| Error::Transport)
    }

    fn cached_path(&self, song_id: i64) -> Option<PathBuf> {
        let prefix = format!("{song_id}.");
        std::fs::read_dir(&self.cache_dir)
            .ok()?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.starts_with(&prefix)
                            && !name.contains(".trial.")
                            && !name.ends_with(".part")
                    })
            })
    }

    fn trial_cached_path(&self, song_id: i64) -> Option<PathBuf> {
        let prefix = format!("{song_id}.trial.");
        std::fs::read_dir(&self.cache_dir)
            .ok()?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(&prefix) && !name.ends_with(".part"))
            })
    }

    fn require_account(&self) -> Result<OnlineAccount> {
        self.current_account().ok_or(Error::Authentication)
    }

    fn set_account(&self, account: Option<OnlineAccount>) {
        *self
            .account
            .write()
            .unwrap_or_else(|error| error.into_inner()) = account.clone();
        if account.is_some() {
            self.save_session();
        }
    }

    fn save_session(&self) {
        let session = StoredSession {
            version: SESSION_VERSION,
            device_id: self.client.device_id().to_owned(),
            cookie: self.client.cookie_for_storage(),
            account: self.current_account(),
        };
        let Ok(contents) = toml::to_string_pretty(&session) else {
            return;
        };
        if let Some(parent) = self.session_path.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            log::warn!("unable to create the NetEase session directory: {error}");
            return;
        }
        let result = write_private_file(&self.session_path, contents.as_bytes());
        if let Err(error) = result {
            log::warn!("unable to save the NetEase session: {error}");
        }
    }

    fn remove_session(&self) {
        match std::fs::remove_file(&self.session_path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => log::warn!("unable to remove the NetEase session: {error}"),
        }
    }
}

pub fn track_for_song(song: &OnlineSong, persist: bool, liked: bool) -> TrackResponse {
    let artist = song.artist_names();
    let title = if song.name.trim().is_empty() {
        "Untitled".to_owned()
    } else {
        song.name.clone()
    };
    let now = now_millis();
    let mut credits = song
        .artists
        .iter()
        .filter(|artist| !artist.name.trim().is_empty())
        .enumerate()
        .map(|(position, artist)| TrackCredit {
            artist_id: format!("online-artist-{}", artist.id),
            name: artist.name.clone(),
            role: "primary".to_owned(),
            position: i64::try_from(position).unwrap_or(i64::MAX),
        })
        .collect::<Vec<_>>();
    if credits.is_empty() {
        credits.push(TrackCredit {
            artist_id: "online-artist-unknown".to_owned(),
            name: artist.clone(),
            role: "primary".to_owned(),
            position: 0,
        });
    }
    TrackResponse {
        id: format!("online-{}", song.id),
        title: Some(title.clone()),
        artist_id: song
            .artists
            .first()
            .filter(|artist| artist.id > 0)
            .map(|artist| format!("online-artist-{}", artist.id)),
        album_id: (song.album.id > 0).then(|| format!("online-album-{}", song.album.id)),
        album_artist_id: song
            .artists
            .first()
            .filter(|artist| artist.id > 0)
            .map(|artist| format!("online-artist-{}", artist.id)),
        artist: Some(artist.clone()),
        album_artist: Some(artist),
        album: song.album_name().map(str::to_owned),
        genre: None,
        composer: None,
        track_number: None,
        disc_number: None,
        release_year: None,
        content_type: "audio/mpeg".to_owned(),
        container: "online".to_owned(),
        codec: "online".to_owned(),
        size_bytes: 0,
        duration_ms: song.duration_millis(),
        sample_rate: None,
        channel_count: None,
        bit_depth: None,
        created_at: now,
        updated_at: now,
        favorite: liked,
        has_artwork: song.cover_url().is_some(),
        credits,
        online: Some(OnlineTrackInfo {
            song_id: song.id,
            album_id: (song.album.id > 0).then_some(song.album.id),
            title: Some(title),
            artist: Some(song.artist_names()),
            album: song.album_name().map(str::to_owned),
            duration_ms: song.duration_millis(),
            cover_url: song.cover_url().map(str::to_owned),
            persist,
        }),
    }
}

pub async fn ensure_cached(info: &OnlineTrackInfo) -> Result<CachedTrack> {
    shared().ensure_cached(info).await
}

pub async fn fetch_cover(url: &str) -> Result<(String, Vec<u8>)> {
    shared().fetch_cover_bytes(url).await
}

pub async fn fetch_lyrics(song_id: i64) -> Result<String> {
    shared().lyrics(song_id).await
}

/// The CDN occasionally labels PNG bytes as `image/jpeg`, which makes the
/// decoder reject otherwise valid artwork. Trust the magic bytes.
fn sniff_image_type(declared: &str, bytes: &[u8]) -> String {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        "image/png".to_owned()
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "image/jpeg".to_owned()
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif".to_owned()
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp".to_owned()
    } else {
        declared.to_owned()
    }
}

fn session_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("romus/online.toml")
}

fn read_session(path: &Path) -> Option<StoredSession> {
    let contents = std::fs::read_to_string(path).ok()?;
    let session: StoredSession = toml::from_str(&contents).ok()?;
    (session.version == SESSION_VERSION && valid_device_id(&session.device_id)).then_some(session)
}

fn valid_device_id(value: &str) -> bool {
    value.len() == 52
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte))
}

fn write_private_file(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(contents)?;
    file.sync_all()
}

fn normalized_format(format: &str) -> &'static str {
    match format.to_ascii_lowercase().as_str() {
        "flac" => "flac",
        "aac" => "aac",
        "m4a" | "mp4" => "m4a",
        "wav" => "wav",
        "ogg" | "opus" => "ogg",
        _ => "mp3",
    }
}

fn library_file_name(info: &OnlineTrackInfo, extension: &str) -> String {
    let title = info.title.as_deref().unwrap_or("Untitled");
    let artist = info.artist.as_deref().unwrap_or("Unknown Artist");
    let mut name = format!("{artist} - {title} [{}]", info.song_id);
    name = name
        .chars()
        .map(|character| {
            if character.is_control()
                || matches!(
                    character,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    if name.chars().count() > 120 {
        name = name.chars().take(120).collect();
    }
    format!("{name}.{extension}")
}

fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_type_follows_magic_bytes() {
        assert_eq!(
            sniff_image_type("image/jpeg", b"\x89PNG\r\n\x1a\nrest"),
            "image/png"
        );
        assert_eq!(
            sniff_image_type("image/png", b"\xff\xd8\xffrest"),
            "image/jpeg"
        );
        assert_eq!(
            sniff_image_type("image/jpeg", b"RIFF\0\0\0\0WEBPrest"),
            "image/webp"
        );
    }

    #[test]
    fn online_library_names_are_sanitized() {
        let info = OnlineTrackInfo {
            song_id: 42,
            title: Some("A/B: C?".into()),
            artist: Some("X\\Y".into()),
            ..OnlineTrackInfo::default()
        };
        assert_eq!(library_file_name(&info, "mp3"), "X_Y - A_B_ C_ [42].mp3");
    }
}
