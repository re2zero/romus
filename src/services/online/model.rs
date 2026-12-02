use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct OnlineArtist {
    pub id: i64,
    #[serde(default, deserialize_with = "nullable_name")]
    pub name: String,
    #[serde(default, rename = "picUrl")]
    pub cover_url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct OnlineAlbum {
    pub id: i64,
    #[serde(default, deserialize_with = "nullable_name")]
    pub name: String,
    #[serde(default, rename = "picUrl")]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub artists: Vec<OnlineArtist>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct OnlineSong {
    pub id: i64,
    #[serde(default, deserialize_with = "nullable_name")]
    pub name: String,
    #[serde(default, rename = "ar", alias = "artists")]
    pub artists: Vec<OnlineArtist>,
    #[serde(default, rename = "al", alias = "album")]
    pub album: OnlineAlbum,
    #[serde(default, rename = "dt", alias = "duration")]
    pub duration_ms: u64,
    #[serde(default)]
    pub fee: i32,
}

impl OnlineSong {
    pub fn artist_names(&self) -> String {
        let names = self
            .artists
            .iter()
            .map(|artist| artist.name.trim())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>();
        if names.is_empty() {
            "Unknown Artist".to_owned()
        } else {
            names.join(" / ")
        }
    }

    pub fn album_name(&self) -> Option<&str> {
        Some(self.album.name.as_str()).filter(|name| !name.trim().is_empty())
    }

    pub fn cover_url(&self) -> Option<&str> {
        self.album.cover_url.as_deref()
    }

    pub fn duration_millis(&self) -> Option<i64> {
        (self.duration_ms > 0).then(|| i64::try_from(self.duration_ms).unwrap_or(i64::MAX))
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct OnlineCreator {
    #[serde(default, rename = "userId")]
    pub id: i64,
    #[serde(default, deserialize_with = "nullable_name")]
    pub nickname: String,
    #[serde(default, rename = "avatarUrl")]
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct OnlinePlaylist {
    pub id: i64,
    #[serde(default, deserialize_with = "nullable_name")]
    pub name: String,
    #[serde(default, rename = "coverImgUrl", alias = "picUrl")]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, rename = "trackCount", deserialize_with = "lenient_u64")]
    pub track_count: u64,
    #[serde(default, rename = "playCount", deserialize_with = "lenient_u64")]
    pub play_count: u64,
    #[serde(default, deserialize_with = "nullable_creator")]
    pub creator: OnlineCreator,
    /// Present on `/api/user/playlist` rows and on detail responses.
    #[serde(default, deserialize_with = "nullable_bool")]
    pub subscribed: bool,
    #[serde(default, rename = "userId")]
    pub user_id: i64,
    /// Song objects returned inline by the playlist detail endpoint. Square
    /// rows send `null` here, so accept both shapes.
    #[serde(
        default,
        deserialize_with = "nullable_vec",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub tracks: Vec<OnlineSong>,
}

impl OnlinePlaylist {
    pub fn creator_name(&self) -> &str {
        self.creator.nickname.as_str()
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct OnlineAccount {
    #[serde(rename = "userId")]
    pub id: i64,
    #[serde(default, deserialize_with = "nullable_name")]
    pub nickname: String,
    #[serde(default, rename = "avatarUrl")]
    pub avatar_url: Option<String>,
    /// NetEase returns 0 for a regular account and a non-zero value for members.
    #[serde(default, rename = "vipType")]
    pub vip_type: Option<i64>,
}

impl OnlineAccount {
    pub fn initial(&self) -> String {
        self.nickname
            .chars()
            .next()
            .unwrap_or('N')
            .to_uppercase()
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Standard,
    Higher,
    #[default]
    Exhigh,
    Lossless,
    Hires,
}

impl Quality {
    pub const fn level(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Higher => "higher",
            Self::Exhigh => "exhigh",
            Self::Lossless => "lossless",
            Self::Hires => "hires",
        }
    }

    pub const fn bitrate(self) -> u32 {
        match self {
            Self::Standard => 128_000,
            Self::Higher => 192_000,
            Self::Exhigh => 320_000,
            Self::Lossless => 350_000,
            Self::Hires => 999_000,
        }
    }

    pub fn from_level(level: &str) -> Self {
        match level {
            "standard" => Self::Standard,
            "higher" => Self::Higher,
            "lossless" => Self::Lossless,
            "hires" => Self::Hires,
            _ => Self::Exhigh,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SearchSongs {
    #[serde(default)]
    pub songs: Vec<OnlineSong>,
    #[serde(default, rename = "songCount")]
    pub total: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SearchPlaylists {
    #[serde(default)]
    pub playlists: Vec<OnlinePlaylist>,
    #[serde(default, rename = "playlistCount")]
    pub total: u64,
}

/// Transient CDN ticket. Never persisted: the URL expires quickly.
#[derive(Clone)]
pub struct StreamTicket {
    pub song_id: i64,
    pub url: String,
    pub format: String,
    pub expires_after_seconds: u64,
    pub trial: bool,
    pub size: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QrStatus {
    Expired,
    Waiting,
    Confirming,
    Authorized,
}

fn nullable_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Option::<String>::deserialize(deserializer).map(Option::unwrap_or_default)
}

/// NetEase mixes integers and floats for counters (`playCount` arrives as
/// `80319.0` on personalized rows but as an integer elsewhere).
fn lenient_u64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Number(number) => number
            .as_u64()
            .or_else(|| number.as_f64().map(|value| value.max(0.0) as u64))
            .unwrap_or(0),
        serde_json::Value::String(text) => text.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

fn nullable_creator<'de, D: Deserializer<'de>>(deserializer: D) -> Result<OnlineCreator, D::Error> {
    Option::<OnlineCreator>::deserialize(deserializer).map(Option::unwrap_or_default)
}

fn nullable_bool<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or_default())
}

fn nullable_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn personalized_playlist_accepts_float_counters() {
        let playlist: OnlinePlaylist = serde_json::from_value(json!({
            "id": 14059525576i64,
            "name": "游戏超燃BGM",
            "trackCount": 20,
            "playCount": 80319.0,
        }))
        .expect("personalized playlist");
        assert_eq!(playlist.play_count, 80319);
        assert_eq!(playlist.track_count, 20);
    }

    #[test]
    fn chart_playlist_accepts_null_creator_and_subscribe_state() {
        let playlist: OnlinePlaylist = serde_json::from_value(json!({
            "id": 19723756i64,
            "name": "飙升榜",
            "creator": null,
            "subscribed": null,
        }))
        .expect("chart playlist");
        assert!(!playlist.subscribed);
        assert_eq!(playlist.creator_name(), "");
    }

    #[test]
    fn playlist_square_accepts_null_tracks() {
        let playlist: OnlinePlaylist = serde_json::from_value(json!({
            "id": 8668604222i64,
            "name": "听·颜人中热门精选|晚安",
            "playCount": null,
            "tracks": null,
        }))
        .expect("square playlist");
        assert!(playlist.tracks.is_empty());
        assert_eq!(playlist.play_count, 0);
    }
}
