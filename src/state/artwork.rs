//! Shared thumbnail cache for the track-table cover column.
//!
//! Local rows resolve album/track artwork through [`LibraryApi`]; online rows
//! fetch the CDN thumbnail. Fetches are serialized so a long playlist does not
//! flood the network or the decoder, and results arrive incrementally so rows
//! fill in as covers come back.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui_kit::{Context, Image};

use crate::{
    runtime::Tokio,
    services::{
        api::{LibraryApi, TrackResponse},
        library_api,
        online::{self, sized_cover_url},
    },
    ui::cover,
};

/// Covers kept per prefetch call; enough for a normal playlist without
/// downloading an entire online chart.
const MAX_COVERS: usize = 160;

/// Decoded edge for table thumbnails.
const THUMBNAIL_EDGE: u32 = 96;

#[derive(Default)]
pub struct ArtworkCache {
    images: HashMap<String, Arc<Image>>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    /// Dropping a [`Tokio::spawn`] task aborts the underlying fetch, so the
    /// loader keeps its tasks alive for the lifetime of the cache.
    fetch_tasks: Vec<gpui_kit::Task<Result<(), tokio::task::JoinError>>>,
}

impl ArtworkCache {
    /// The cached thumbnail for `track`, if it has arrived.
    pub fn image(&self, track: &TrackResponse) -> Option<Arc<Image>> {
        self.images.get(&cover_key(track)?).cloned()
    }

    /// Thumbnails already available for `tracks`, keyed by track id.
    pub fn covers_for(&self, tracks: &[TrackResponse]) -> HashMap<String, Arc<Image>> {
        tracks
            .iter()
            .filter_map(|track| Some((track.id.clone(), self.image(track)?)))
            .collect()
    }

    /// Starts loading missing covers for `tracks`, newest rows first.
    pub fn prefetch(&mut self, tracks: &[TrackResponse], cx: &mut Context<Self>) {
        let mut queue = Vec::new();
        for track in tracks {
            let Some(key) = cover_key(track) else {
                continue;
            };
            if self.images.contains_key(&key)
                || self.pending.contains(&key)
                || self.failed.contains(&key)
            {
                continue;
            }
            self.pending.insert(key.clone());
            queue.push((key, track.clone()));
            if queue.len() >= MAX_COVERS {
                break;
            }
        }
        if queue.is_empty() {
            return;
        }
        let Ok(api) = library_api(cx) else {
            for (key, _) in queue {
                self.pending.remove(&key);
            }
            return;
        };

        let (results_tx, results_rx) = async_channel::unbounded();
        let loader = Tokio::spawn(cx, async move {
            for (key, track) in queue {
                let loaded = fetch(&api, &track).await;
                if results_tx.send((key, loaded)).await.is_err() {
                    break;
                }
            }
        });
        self.fetch_tasks.push(loader);

        cx.spawn(async move |this, cx| {
            while let Ok((key, loaded)) = results_rx.recv().await {
                let Some(this) = this.upgrade() else {
                    return;
                };
                this.update(cx, |cache, cx| {
                    cache.pending.remove(&key);
                    match loaded.and_then(|(content_type, bytes)| {
                        cover::thumbnail(bytes, &content_type, THUMBNAIL_EDGE)
                    }) {
                        Some(image) => {
                            cache.failed.remove(&key);
                            cache.images.insert(key, image);
                            cx.notify();
                        }
                        None => {
                            cache.failed.insert(key);
                        }
                    }
                });
            }
        })
        .detach();
    }
}

/// Stable cache identity: online covers by URL, local rows by album first and
/// embedded track artwork second.
fn cover_key(track: &TrackResponse) -> Option<String> {
    if let Some(url) = track
        .online
        .as_ref()
        .and_then(|online| online.cover_url.as_deref())
        .map(str::trim)
        .filter(|url| !url.is_empty())
    {
        return Some(format!("url:{url}"));
    }
    if let Some(album_id) = track
        .album_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        return Some(format!("album:{album_id}"));
    }
    track.has_artwork.then(|| format!("track:{}", track.id))
}

async fn fetch(api: &LibraryApi, track: &TrackResponse) -> Option<(String, Vec<u8>)> {
    if let Some(url) = track
        .online
        .as_ref()
        .and_then(|online| online.cover_url.as_deref())
        .map(str::trim)
        .filter(|url| !url.is_empty())
    {
        return online::shared()
            .fetch_cover_bytes(&sized_cover_url(url, 160))
            .await
            .ok();
    }
    if let Some(album_id) = track
        .album_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        && let Ok(response) = api.album_artwork(album_id, None).await
    {
        return Some((response.metadata.content_type, response.bytes));
    }
    if track.has_artwork
        && let Ok(response) = api.artwork(&track.id, None).await
    {
        return Some((response.metadata.content_type, response.bytes));
    }
    None
}
