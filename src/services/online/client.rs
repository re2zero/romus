use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use reqwest::header::{COOKIE, SET_COOKIE};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::crypto::{self, XeapiKey};
use super::model::{
    OnlineAccount, OnlinePlaylist, OnlineSong, QrStatus, Quality, SearchPlaylists, SearchSongs,
    StreamTicket,
};
use super::{Error, Result};

const ANDROID_UA: &str = "NeteaseMusic/9.5.61.260802021928(9005061);Dalvik/2.1.0 (Linux; U; Android 12; HBN-AL00 Build/cd737a2.0)";
const WEAPI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Edg/124.0.0.0";
const EAPI_UA: &str = "NeteaseMusic 9.0.90/5038 (iPhone; iOS 16.2; zh_CN)";
const DESKTOP_APPVER: &str = "3.1.17.204416";
const DESKTOP_OSVER: &str = "Microsoft-Windows-10-Professional-build-19045-64bit";
const SONG_BATCH: usize = 300;

#[derive(Clone, Copy)]
enum Protocol {
    Weapi,
    Eapi,
    Xeapi,
}

#[derive(Clone, Copy)]
struct Endpoint<'a> {
    path: &'a str,
    protocol: Protocol,
    read_only: bool,
}

impl<'a> Endpoint<'a> {
    const fn read(path: &'a str, protocol: Protocol) -> Self {
        Self {
            path,
            protocol,
            read_only: true,
        }
    }

    const fn write(path: &'a str, protocol: Protocol) -> Self {
        Self {
            path,
            protocol,
            read_only: false,
        }
    }
}

use Protocol::{Eapi, Weapi, Xeapi};

const QR_KEY: Endpoint<'static> = Endpoint::read("/api/login/qrcode/unikey", Eapi);
const QR_CHECK: Endpoint<'static> = Endpoint::read("/api/login/qrcode/client/login", Eapi);
const REGISTER_ANONYMOUS: Endpoint<'static> = Endpoint::write("/api/register/anonimous", Xeapi);
const ACCOUNT: Endpoint<'static> = Endpoint::read("/api/nuser/account/get", Weapi);
const LOGOUT: Endpoint<'static> = Endpoint::write("/api/logout", Weapi);
const DISCOVER: Endpoint<'static> = Endpoint::read("/api/personalized/playlist", Weapi);
const PLAYLIST_CATALOGUE: Endpoint<'static> = Endpoint::read("/api/playlist/catalogue", Weapi);
const TOP_PLAYLISTS: Endpoint<'static> = Endpoint::read("/api/playlist/list", Weapi);
const TOPLIST: Endpoint<'static> = Endpoint::read("/api/toplist", Eapi);
const SEARCH: Endpoint<'static> = Endpoint::read("/api/cloudsearch/pc", Eapi);
const PLAYLIST: Endpoint<'static> = Endpoint::read("/api/v6/playlist/detail", Eapi);
const SONGS: Endpoint<'static> = Endpoint::read("/api/v3/song/detail", Weapi);
const STREAM: Endpoint<'static> = Endpoint::read("/api/song/enhance/player/url", Weapi);
const LYRIC: Endpoint<'static> = Endpoint::read("/api/song/lyric", Eapi);
const USER_PLAYLISTS: Endpoint<'static> = Endpoint::read("/api/user/playlist", Weapi);
const LIKED: Endpoint<'static> = Endpoint::read("/api/song/like/get", Weapi);
const LIKE: Endpoint<'static> = Endpoint::write("/api/radio/like", Weapi);

fn request_profile(
    protocol: Protocol,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match protocol {
        Protocol::Weapi => ("pc", DESKTOP_APPVER, DESKTOP_OSVER, "netease", WEAPI_UA),
        Protocol::Eapi => ("pc", DESKTOP_APPVER, DESKTOP_OSVER, "netease", EAPI_UA),
        Protocol::Xeapi => ("android", "9.5.61", "12", "netease", ANDROID_UA),
    }
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    cookies: Arc<std::sync::RwLock<BTreeMap<String, String>>>,
    xeapi_key: Arc<Mutex<Option<XeapiKey>>>,
    epoch: Arc<AtomicU64>,
    device_id: String,
    wnmcid: String,
    guest_initialized: Arc<AtomicBool>,
}

impl Client {
    pub fn new(http: reqwest::Client) -> Self {
        Self::from_parts(http, crypto::hex(&rand::random::<[u8; 26]>(), true))
    }

    pub fn with_device_id(http: reqwest::Client, device_id: impl Into<String>) -> Result<Self> {
        let device_id = device_id.into();
        if !valid_device_id(&device_id) {
            return Err(Error::InvalidDeviceId);
        }
        Ok(Self::from_parts(http, device_id))
    }

    fn from_parts(http: reqwest::Client, device_id: String) -> Self {
        let suffix = rand::random::<[u8; 6]>()
            .map(|byte| char::from(b'a' + byte % 26))
            .into_iter()
            .collect::<String>();
        Self {
            http,
            cookies: Arc::new(std::sync::RwLock::new(BTreeMap::new())),
            xeapi_key: Arc::new(Mutex::new(None)),
            epoch: Arc::new(AtomicU64::new(0)),
            device_id,
            wnmcid: format!("{suffix}.{}.01.0", now_millis()),
            guest_initialized: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn generation(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    pub fn guest_initialized(&self) -> bool {
        self.guest_initialized.load(Ordering::Acquire)
    }

    pub fn clear_session(&self) {
        let mut cookies = self
            .cookies
            .write()
            .unwrap_or_else(|error| error.into_inner());
        self.epoch.fetch_add(1, Ordering::AcqRel);
        cookies.clear();
        self.guest_initialized.store(false, Ordering::Release);
    }

    pub fn restore_cookie(&self, cookie: &str) {
        self.clear_session();
        let mut cookies = self
            .cookies
            .write()
            .unwrap_or_else(|error| error.into_inner());
        for pair in cookie.split(';') {
            if let Some((name, value)) = pair.trim().split_once('=')
                && valid_cookie_pair(name, value)
            {
                cookies.insert(name.to_owned(), value.to_owned());
            }
        }
        if cookies.get("MUSIC_A").is_some() {
            self.guest_initialized.store(true, Ordering::Release);
        }
    }

    pub fn cookie_for_storage(&self) -> String {
        self.cookies
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    pub fn has_login_cookie(&self) -> bool {
        self.cookies
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get("MUSIC_U")
            .is_some_and(|value| !value.is_empty())
    }

    async fn prepare_request(
        &self,
        endpoint: Endpoint<'_>,
        mut data: Value,
        cookies: &BTreeMap<String, String>,
    ) -> Result<reqwest::RequestBuilder> {
        let csrf = cookies.get("__csrf").cloned().unwrap_or_default();
        data["e_r"] = json!(false);
        let now = now_millis();
        let (cookie_header, headers, user_agent) =
            self.request_context(endpoint, cookies, &csrf, now);
        let (base, route, payload) = match endpoint.protocol {
            Protocol::Weapi => {
                data["csrf_token"] = json!(csrf);
                (
                    "https://music.163.com",
                    endpoint.path.replacen("/api/", "/weapi/", 1),
                    crypto::weapi(&data)?,
                )
            }
            Protocol::Eapi => {
                data["header"] = headers;
                (
                    "https://interfacepc.music.163.com",
                    endpoint.path.replacen("/api/", "/eapi/", 1),
                    crypto::eapi(endpoint.path, &data)?,
                )
            }
            Protocol::Xeapi => {
                let key = self.bootstrap_xeapi().await?;
                (
                    "https://interface3.music.163.com",
                    endpoint.path.replacen("/api/", "/xeapi/", 1),
                    crypto::xeapi(&data, &key)?,
                )
            }
        };
        let mut request = self
            .http
            .post(format!("{base}{route}"))
            .timeout(Duration::from_secs(20))
            .header("User-Agent", user_agent)
            .header(COOKIE, cookie_header)
            .form(&payload);
        if matches!(endpoint.protocol, Protocol::Weapi) {
            request = request.header("Referer", "https://music.163.com/");
        }
        if matches!(endpoint.protocol, Protocol::Xeapi) {
            request = request
                .header("X-Client-Enc-State", "ENCRYPTED")
                .header("x-aeapi", "true")
                .header("x-deviceid", &self.device_id)
                .header("x-os", "android")
                .header("x-osver", "12")
                .header("x-appver", "9.5.61")
                .header("x-sdeviceid", &self.device_id)
                .header("x-buildver", (now / 1000).to_string());
            if let Some(cookie) = cookies.get("MUSIC_U") {
                request = request.header("x-music-u", cookie);
            }
        }
        Ok(request)
    }

    fn request_context(
        &self,
        endpoint: Endpoint<'_>,
        cookies: &BTreeMap<String, String>,
        csrf: &str,
        now: u128,
    ) -> (String, Value, &'static str) {
        let (os, appver, osver, channel, user_agent) = request_profile(endpoint.protocol);
        let build_version = (now / 1000).to_string();
        let mut request_cookies = cookies.clone();
        for (name, value) in [
            ("os", os),
            ("appver", appver),
            ("osver", osver),
            ("channel", channel),
            ("versioncode", "140"),
            ("mobilename", ""),
            ("resolution", "1920x1080"),
            ("__remember_me", "true"),
            ("ntes_kaola_ad", "1"),
            ("WEVNSM", "1.0.0"),
        ] {
            request_cookies.insert(name.to_owned(), value.to_owned());
        }
        request_cookies.insert("deviceId".to_owned(), self.device_id.clone());
        request_cookies.insert("buildver".to_owned(), build_version.clone());
        request_cookies.insert("__csrf".to_owned(), csrf.to_owned());
        let nuid = crypto::hex(&rand::random::<[u8; 32]>(), false);
        request_cookies.insert("_ntes_nuid".to_owned(), nuid.clone());
        request_cookies.insert("_ntes_nnid".to_owned(), format!("{nuid},{now}"));
        request_cookies.insert("WNMCID".to_owned(), self.wnmcid.clone());
        if !request_cookies.contains_key("MUSIC_U") {
            request_cookies.entry("MUSIC_A".to_owned()).or_default();
        }
        let cookie_header = request_cookies
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("; ");

        let mut headers = json!({
            "os": os, "appver": appver, "osver": osver, "deviceId": self.device_id,
            "channel": channel, "__csrf": csrf, "versioncode": "140", "mobilename": "",
            "buildver": build_version, "resolution": "1920x1080",
            "requestId": format!("{}_{}", now, rand::random::<u16>() % 1000)
        });
        if let Some(value) = request_cookies
            .get("MUSIC_U")
            .filter(|value| !value.is_empty())
        {
            headers["MUSIC_U"] = json!(value);
        }
        if let Some(value) = request_cookies
            .get("MUSIC_A")
            .filter(|value| !value.is_empty())
        {
            headers["MUSIC_A"] = json!(value);
        }
        (cookie_header, headers, user_agent)
    }

    async fn request(&self, endpoint: Endpoint<'_>, data: Value) -> Result<Value> {
        let cookies = self
            .cookies
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let prepared = self.prepare_request(endpoint, data, &cookies).await?;
        let attempts = if endpoint.read_only { 2 } else { 1 };
        for attempt in 0..attempts {
            let request = prepared.try_clone().ok_or(Error::InvalidResponse)?;
            let response = match request.send().await {
                Ok(response) => response,
                Err(error) => {
                    if attempt + 1 < attempts {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        continue;
                    }
                    return Err(if error.is_timeout() {
                        Error::Timeout
                    } else {
                        Error::Transport
                    });
                }
            };
            let status = response.status();
            if status.is_server_error() && attempt + 1 < attempts {
                tokio::time::sleep(Duration::from_millis(300)).await;
                continue;
            }
            let set_cookie = response
                .headers()
                .get_all(SET_COOKIE)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let bytes = response.bytes().await.map_err(|_| Error::Transport)?;
            let body = match serde_json::from_slice::<Value>(&bytes) {
                Ok(body) => body,
                Err(_) => serde_json::from_slice(&crypto::decrypt_response(&bytes)?)
                    .map_err(|_| Error::InvalidResponse)?,
            };
            if !status.is_success() {
                return Err(classify(
                    body["code"].as_i64().unwrap_or(i64::from(status.as_u16())),
                ));
            }
            let code = body["code"].as_i64().ok_or(Error::InvalidResponse)?;
            if code != 200 && !(800..=803).contains(&code) {
                log::warn!("NetEase {} returned code {code}", endpoint.path);
                return Err(classify(code));
            }
            let mut stored = self
                .cookies
                .write()
                .unwrap_or_else(|error| error.into_inner());
            for header in set_cookie {
                merge_set_cookie(&mut stored, &header);
            }
            return Ok(body);
        }
        Err(Error::Transport)
    }

    async fn bootstrap_xeapi(&self) -> Result<XeapiKey> {
        let mut key = self.xeapi_key.lock().await;
        if let Some(key) = key.as_ref() {
            return Ok(key.clone());
        }
        let nonce = rand::random::<[u8; 16]>()
            .iter()
            .map(|byte| char::from(b'0' + byte % 10))
            .collect::<String>();
        let timestamp = now_millis().to_string();
        let signature = crypto::xeapi_signature(&timestamp, &nonce)?;
        let response = self
            .http
            .post("https://interface.music.163.com/api/bsr/sk/get")
            .header("User-Agent", ANDROID_UA)
            .timeout(Duration::from_secs(20))
            .form(&[
                ("appVersion", "9.5.61"),
                ("currentKeyVersion", ""),
                ("deviceId", self.device_id.as_str()),
                ("nonce", nonce.as_str()),
                ("os", "android"),
                ("requestType", "active"),
                ("signature", signature.as_str()),
                ("t1", ""),
                ("t2", ""),
                ("timestamp", timestamp.as_str()),
                ("uid", ""),
            ])
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    Error::Timeout
                } else {
                    Error::Transport
                }
            })?;
        let bytes = response.bytes().await.map_err(|_| Error::Transport)?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        if value["code"] != 200 {
            return Err(Error::InvalidResponse);
        }
        let response_time = value["data"]["timestamp"]
            .as_str()
            .map_or_else(|| value["data"]["timestamp"].to_string(), str::to_owned);
        crypto::verify_xeapi_signature(
            &response_time,
            &nonce,
            value["data"]["signature"]
                .as_str()
                .ok_or(Error::InvalidResponse)?,
        )?;
        let state = crypto::decrypt_public_key(
            value["data"]["encryptedData"]
                .as_str()
                .ok_or(Error::InvalidResponse)?,
        )?;
        *key = Some(state.clone());
        Ok(state)
    }

    pub async fn initialize_guest(&self) -> Result<()> {
        self.request(
            REGISTER_ANONYMOUS,
            json!({"username": crypto::anonymous_username(&self.device_id)}),
        )
        .await?;
        self.guest_initialized.store(true, Ordering::Release);
        Ok(())
    }

    pub async fn account(&self) -> Result<OnlineAccount> {
        let body = self.request(ACCOUNT, json!({})).await?;
        decode(
            body.get("profile")
                .cloned()
                .filter(|value| !value.is_null())
                .ok_or(Error::Authentication)?,
        )
    }

    pub async fn qr_key(&self) -> Result<String> {
        let body = self.request(QR_KEY, json!({"type": 3})).await?;
        body["unikey"]
            .as_str()
            .map(str::to_owned)
            .ok_or(Error::InvalidResponse)
    }

    pub async fn qr_check(&self, key: &str) -> Result<QrStatus> {
        let body = self
            .request(QR_CHECK, json!({"key": key, "type": 3}))
            .await?;
        match body["code"].as_i64() {
            Some(800) => Ok(QrStatus::Expired),
            Some(801) => Ok(QrStatus::Waiting),
            Some(802) => Ok(QrStatus::Confirming),
            Some(803) => Ok(QrStatus::Authorized),
            _ => Err(Error::InvalidResponse),
        }
    }

    pub async fn logout(&self) -> Result<()> {
        let result = self.request(LOGOUT, json!({})).await;
        self.clear_session();
        result.map(|_| ())
    }

    pub async fn discover(&self) -> Result<Vec<OnlinePlaylist>> {
        let body = self
            .request(DISCOVER, json!({"limit": 30, "total": true, "n": 1000}))
            .await?;
        decode(body.get("result").cloned().ok_or(Error::InvalidResponse)?)
    }

    pub async fn charts(&self) -> Result<Vec<OnlinePlaylist>> {
        let body = self.request(TOPLIST, json!({})).await?;
        decode(body.get("list").cloned().ok_or(Error::InvalidResponse)?)
    }

    /// Playlist-square category names in the order the server lists them.
    pub async fn playlist_catalogue(&self) -> Result<Vec<String>> {
        let body = self.request(PLAYLIST_CATALOGUE, json!({})).await?;
        let categories = body["sub"]
            .as_array()
            .map(|subs| {
                subs.iter()
                    .filter_map(|sub| sub["name"].as_str())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if categories.is_empty() {
            return Err(Error::InvalidResponse);
        }
        Ok(categories)
    }

    /// One page of the playlist square. `category` is a name from
    /// [`Self::playlist_catalogue`], or `全部` for the unfiltered list.
    pub async fn top_playlists(
        &self,
        category: &str,
        offset: u64,
    ) -> Result<(Vec<OnlinePlaylist>, bool)> {
        let body = self
            .request(
                TOP_PLAYLISTS,
                json!({
                    "cat": category,
                    "order": "hot",
                    "limit": 30,
                    "offset": offset,
                    "total": true,
                }),
            )
            .await?;
        let playlists: Vec<OnlinePlaylist> = serde_json::from_value(body["playlists"].clone())
            .map_err(|error| {
                log::warn!("NetEase playlist square decode failed: {error}");
                Error::InvalidResponse
            })?;
        let more = body["more"].as_bool().unwrap_or(playlists.len() >= 30);
        Ok((playlists, more))
    }

    pub async fn search_songs(&self, keywords: &str, offset: u64) -> Result<SearchSongs> {
        let body = self
            .request(
                SEARCH,
                json!({"s": keywords, "type": 1, "limit": 30, "offset": offset, "total": true}),
            )
            .await?;
        decode(body["result"].clone())
    }

    pub async fn search_playlists(&self, keywords: &str, offset: u64) -> Result<SearchPlaylists> {
        let body = self
            .request(
                SEARCH,
                json!({"s": keywords, "type": 1000, "limit": 30, "offset": offset, "total": true}),
            )
            .await?;
        decode(body["result"].clone())
    }

    pub async fn playlist(&self, id: i64) -> Result<(OnlinePlaylist, Vec<OnlineSong>)> {
        let body = self
            .request(PLAYLIST, json!({"id": id, "n": 0, "s": 0}))
            .await?;
        let mut playlist: OnlinePlaylist = decode(
            body["playlist"]
                .as_object()
                .cloned()
                .map(Value::Object)
                .ok_or(Error::InvalidResponse)?,
        )?;
        let ids = body["playlist"]["trackIds"]
            .as_array()
            .ok_or(Error::InvalidResponse)?
            .iter()
            .filter_map(|entry| entry["id"].as_i64())
            .collect::<Vec<_>>();
        // `/api/v6/playlist/detail` normally embeds the songs. Reuse them
        // instead of spending another round trip on `/api/v3/song/detail`.
        let embedded = std::mem::take(&mut playlist.tracks);
        let songs = if !embedded.is_empty() && embedded.len() >= ids.len() {
            let by_id = embedded
                .into_iter()
                .map(|song| (song.id, song))
                .collect::<BTreeMap<_, _>>();
            let ordered = if ids.is_empty() {
                by_id.into_values().collect::<Vec<_>>()
            } else {
                ids.iter()
                    .filter_map(|id| by_id.get(id).cloned())
                    .collect::<Vec<_>>()
            };
            if ids.is_empty() || ordered.len() == ids.len() {
                ordered
            } else {
                self.songs(&ids).await?
            }
        } else {
            self.songs(&ids).await?
        };
        Ok((playlist, songs))
    }

    pub async fn songs(&self, ids: &[i64]) -> Result<Vec<OnlineSong>> {
        let mut songs = Vec::with_capacity(ids.len());
        for batch in ids.chunks(SONG_BATCH) {
            let c = batch.iter().map(|id| json!({"id": id})).collect::<Vec<_>>();
            let body = self
                .request(
                    SONGS,
                    json!({"c": serde_json::to_string(&c).map_err(|_| Error::InvalidResponse)?}),
                )
                .await?;
            let batch_songs: Vec<OnlineSong> = decode(
                body["songs"]
                    .as_array()
                    .cloned()
                    .map(Value::Array)
                    .ok_or(Error::InvalidResponse)?,
            )?;
            songs.extend(batch_songs);
        }
        let by_id = songs
            .into_iter()
            .map(|song| (song.id, song))
            .collect::<BTreeMap<_, _>>();
        Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
    }

    pub async fn stream(&self, id: i64, quality: Quality) -> Result<StreamTicket> {
        let body = self
            .request(
                STREAM,
                json!({"ids": format!("[{id}]"), "br": quality.bitrate()}),
            )
            .await?;
        ticket_from_response(&body, id)
    }

    pub async fn lyrics(&self, id: i64) -> Result<String> {
        let body = self
            .request(
                LYRIC,
                json!({"id": id, "tv": -1, "lv": -1, "rv": -1, "kv": -1, "_nmclfl": 1}),
            )
            .await?;
        Ok(body["lrc"]["lyric"].as_str().unwrap_or_default().to_owned())
    }

    pub async fn saved_playlists(&self, uid: i64) -> Result<Vec<OnlinePlaylist>> {
        let body = self
            .request(
                USER_PLAYLISTS,
                json!({"uid": uid, "offset": 0, "limit": 100, "includeVideo": false}),
            )
            .await?;
        let mut playlists: Vec<OnlinePlaylist> = decode(
            body["playlist"]
                .as_array()
                .cloned()
                .map(Value::Array)
                .ok_or(Error::InvalidResponse)?,
        )?;
        playlists.retain(|playlist| playlist.user_id != uid && playlist.creator.id != uid);
        for playlist in &mut playlists {
            playlist.subscribed = true;
        }
        Ok(playlists)
    }

    pub async fn liked_ids(&self, uid: i64) -> Result<Vec<i64>> {
        let body = self.request(LIKED, json!({"uid": uid})).await?;
        Ok(body["ids"]
            .as_array()
            .map(|ids| ids.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default())
    }

    pub async fn liked_songs(&self, uid: i64) -> Result<Vec<OnlineSong>> {
        let ids = self.liked_ids(uid).await?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.songs(&ids).await
    }

    pub async fn like(&self, id: i64, liked: bool) -> Result<()> {
        self.request(
            LIKE,
            json!({"alg": "itembased", "trackId": id, "like": liked, "time": "3"}),
        )
        .await?;
        Ok(())
    }

    pub async fn subscribe_playlist(&self, id: i64, subscribe: bool) -> Result<()> {
        let path = if subscribe {
            "/api/playlist/subscribe"
        } else {
            "/api/playlist/unsubscribe"
        };
        self.request(Endpoint::write(path, Eapi), json!({"id": id}))
            .await?;
        Ok(())
    }
}

fn decode<T: DeserializeOwned>(body: Value) -> Result<T> {
    serde_json::from_value(body).map_err(|_| Error::InvalidResponse)
}

fn classify(code: i64) -> Error {
    match code {
        301 | 401 => Error::Authentication,
        403 => Error::Permission,
        406 | 509 => Error::RateLimited,
        -462 => Error::Restricted,
        502 => Error::Credentials,
        _ => Error::Service(code),
    }
}

fn valid_device_id(value: &str) -> bool {
    value.len() == 52
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte))
}

fn valid_cookie_pair(name: &str, value: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && !value
            .bytes()
            .any(|byte| byte == b'\r' || byte == b'\n' || byte == b';')
}

fn merge_set_cookie(cookies: &mut BTreeMap<String, String>, header: &str) {
    let Some((name, value)) = header
        .split(';')
        .next()
        .and_then(|value| value.trim().split_once('='))
    else {
        return;
    };
    if !valid_cookie_pair(name, value) {
        return;
    }
    if value.is_empty()
        || header
            .split(';')
            .any(|part| part.trim().eq_ignore_ascii_case("max-age=0"))
    {
        cookies.remove(name);
    } else {
        cookies.insert(name.to_owned(), value.to_owned());
    }
}

fn now_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn ticket_from_response(body: &serde_json::Value, id: i64) -> Result<StreamTicket> {
    let row = body["data"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"].as_i64() == Some(id)))
        .ok_or(Error::Unavailable)?;
    let url = row["url"]
        .as_str()
        .filter(|url| !url.is_empty())
        .ok_or_else(|| {
            log::warn!(
                "NetEase stream row {id}: code={}, fee={}, trial={}",
                row["code"].as_i64().unwrap_or_default(),
                row["fee"].as_i64().unwrap_or_default(),
                row.get("freeTrialInfo")
                    .is_some_and(|value| !value.is_null()),
            );
            Error::Unavailable
        })?;
    Ok(StreamTicket {
        song_id: id,
        url: url.to_owned(),
        format: row["type"].as_str().unwrap_or("mp3").to_owned(),
        expires_after_seconds: row["expi"].as_u64().unwrap_or(600),
        trial: row
            .get("freeTrialInfo")
            .is_some_and(|value| !value.is_null()),
        size: row["size"].as_u64(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limits_are_not_reported_as_verification() {
        assert!(matches!(classify(509), Error::RateLimited));
        assert!(matches!(classify(406), Error::RateLimited));
        assert!(matches!(classify(-462), Error::Restricted));
        assert!(matches!(classify(301), Error::Authentication));
    }
}
