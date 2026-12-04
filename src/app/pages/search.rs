//! Search across the local library and NetEase Cloud Music.

use std::{collections::HashMap, rc::Rc, sync::Arc, time::Duration};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    AnyElement, Context, EventEmitter, Image, IntoElement, ParentElement, Render, SharedString,
    Styled, Task, Window, div, prelude::*, px,
};

use crate::{
    app::pages::{self, PageEvent, Services},
    domain::Page,
    i18n::tr,
    runtime::Tokio,
    services::{
        api::{AlbumResponse, ArtistResponse, BrowseQuery, TrackQuery, TrackResponse},
        library_api,
        online::{self, OnlinePlaylist, sized_cover_url, track_for_song},
    },
    state::QueueOrigin,
    ui::{
        cover,
        icons::IconName,
        strings, theme,
        track_list::{MenuHandler, PlayHandler, TrackColumns, TrackTable},
        widgets,
    },
};

/// Delay before a keystroke starts a search; the remote search endpoint is
/// rate limited, so typing a word must not fire one request per character.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(260);
const ONLINE_PLAYLIST_COVERS: usize = 8;

pub struct SearchPage {
    services: Services,
    query: String,
    tracks: Vec<TrackResponse>,
    albums: Vec<AlbumResponse>,
    artists: Vec<ArtistResponse>,
    online_tracks: Vec<TrackResponse>,
    online_playlists: Vec<OnlinePlaylist>,
    online_covers: HashMap<String, Arc<Image>>,
    online_error: Option<String>,
    loading: bool,
    searched: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for SearchPage {}

impl SearchPage {
    pub fn new(_cx: &mut Context<Self>, services: Services) -> Self {
        Self {
            services,
            query: String::new(),
            tracks: Vec::new(),
            albums: Vec::new(),
            artists: Vec::new(),
            online_tracks: Vec::new(),
            online_playlists: Vec::new(),
            online_covers: HashMap::new(),
            online_error: None,
            loading: false,
            searched: false,
            error: None,
            generation: 0,
            task: None,
        }
    }

    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into();
        if query.trim().is_empty() {
            self.generation = self.generation.wrapping_add(1);
            self.query = query;
            self.tracks.clear();
            self.albums.clear();
            self.artists.clear();
            self.online_tracks.clear();
            self.online_playlists.clear();
            self.online_covers.clear();
            self.online_error = None;
            self.loading = false;
            self.searched = false;
            self.error = None;
            self.task = None;
            cx.notify();
            return;
        }
        if self.query == query && self.searched {
            return;
        }
        self.query = query;
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.loading = true;
        self.error = None;
        self.online_error = None;
        self.task = None;
        cx.notify();
        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |page, cx| {
                if page.generation == generation {
                    page.load(generation, cx);
                }
            });
        }));
    }

    /// Re-runs the search immediately, bypassing the debounce and the
    /// "same query" short-circuit used while typing.
    pub fn search_now(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into();
        if query.trim().is_empty() {
            self.set_query(query, cx);
            return;
        }
        self.query = query;
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.task = None;
        // An explicit submit shows the loading state again, so pressing
        // Enter is visibly acknowledged even when the query is unchanged.
        self.searched = false;
        self.load(generation, cx);
    }

    fn load(&mut self, generation: u64, cx: &mut Context<Self>) {
        let Ok(api) = library_api(cx) else {
            self.loading = false;
            self.searched = true;
            self.error = Some(tr("Library unavailable", "曲库不可用").to_owned());
            cx.notify();
            return;
        };
        let query = self.query.trim().to_owned();
        if query.is_empty() {
            return;
        }
        let service = online::shared();
        let hide_unplayable_vip = cx
            .try_global::<crate::services::config::LoadedClientConfig>()
            .is_some_and(|config| config.hide_unplayable_vip())
            && !service.is_vip_account();
        self.loading = true;
        self.error = None;
        self.online_error = None;
        cx.notify();

        let request = Tokio::spawn(cx, async move {
            let local_query = query.clone();
            let local = async move {
                let tracks = api
                    .tracks(&TrackQuery {
                        q: Some(local_query.clone()),
                        limit: Some(100),
                        ..Default::default()
                    })
                    .await?;
                let albums = api
                    .albums(&BrowseQuery {
                        q: Some(local_query.clone()),
                        limit: Some(30),
                        ..Default::default()
                    })
                    .await?;
                let artists = api
                    .artists(&BrowseQuery {
                        q: Some(local_query),
                        limit: Some(30),
                        ..Default::default()
                    })
                    .await?;
                Ok::<_, crate::services::api::ApiError>((tracks, albums, artists))
            };
            let online_query = query.clone();
            let remote = async move {
                let songs = service.search_songs(&online_query, 0).await?;
                let playlists = service.search_playlists(&online_query, 0).await?;
                let mut songs = songs.songs;
                if hide_unplayable_vip {
                    songs.retain(|song| service.song_playable(song));
                }
                let tracks = songs
                    .iter()
                    .map(|song| track_for_song(song, false, service.is_liked(song.id)))
                    .collect::<Vec<_>>();
                let covers = fetch_playlist_covers(service, &playlists.playlists).await;
                Ok::<_, online::Error>((tracks, playlists.playlists, covers))
            };
            tokio::join!(local, remote)
        });

        self.task = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |page, cx| {
                if page.generation != generation {
                    return;
                }
                page.loading = false;
                page.searched = true;
                let (local, remote) = match result {
                    Ok(result) => result,
                    Err(join_error) => {
                        page.error = Some(join_error.to_string());
                        cx.notify();
                        return;
                    }
                };
                match local {
                    Ok((tracks, albums, artists)) => {
                        page.tracks = tracks.items;
                        page.albums = albums.items;
                        page.artists = artists.items;
                        page.error = None;
                    }
                    Err(api_error) => page.error = Some(api_error.user_message()),
                }
                match remote {
                    Ok((tracks, playlists, covers)) => {
                        page.online_tracks = tracks;
                        page.online_playlists = playlists;
                        for (url, content_type, bytes) in covers {
                            if let Some(image) = cover::from_bytes(bytes, &content_type, &url) {
                                page.online_covers.insert(url, image);
                            }
                        }
                        page.online_error = None;
                    }
                    Err(error) => page.online_error = Some(error.user_message()),
                }
                cx.notify();
            });
        }));
    }

    fn play_handler(&self, tracks: Vec<TrackResponse>, origin: QueueOrigin) -> PlayHandler {
        let playback = self.services.playback.clone();
        Rc::new(move |track, _, cx| {
            let index = tracks
                .iter()
                .position(|candidate| candidate.id == track.id)
                .unwrap_or(0);
            playback.update(cx, |playback, cx| {
                playback.play_from(tracks.clone(), index, false, Some(origin.clone()), cx)
            });
        })
    }

    fn menu_handler(&self) -> MenuHandler {
        let services = self.services.clone();
        Rc::new(move |track, position, _, cx| pages::track_menu(&track, position, &services, cx))
    }
}

/// Fetches the small cover thumbnails used by the online playlist cards.
async fn fetch_playlist_covers(
    service: &'static online::OnlineService,
    playlists: &[OnlinePlaylist],
) -> Vec<(String, String, Vec<u8>)> {
    let urls = playlists
        .iter()
        .take(ONLINE_PLAYLIST_COVERS)
        .filter_map(|playlist| playlist.cover_url.clone())
        .collect::<Vec<_>>();
    let mut set = tokio::task::JoinSet::new();
    for url in urls {
        let sized = sized_cover_url(&url, 280);
        set.spawn(async move {
            let result = service.fetch_cover_bytes(&sized).await;
            (url, result)
        });
    }
    let mut covers = Vec::new();
    while let Some(joined) = set.join_next().await {
        let Ok((url, Ok((content_type, bytes)))) = joined else {
            continue;
        };
        covers.push((url, content_type, bytes));
    }
    covers
}

impl Render for SearchPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        let query: SharedString = self.query.trim().to_owned().into();
        let services = self.services.clone();

        let header = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(widgets::page_title(&p, strings::search()))
            .child(widgets::page_subtitle(
                &p,
                if query.is_empty() {
                    tr(
                        "Search your library and NetEase Cloud Music",
                        "搜索本地曲库与网易云音乐",
                    )
                    .to_owned()
                } else {
                    format!("{}", query)
                },
            ));

        let empty = self.tracks.is_empty()
            && self.albums.is_empty()
            && self.artists.is_empty()
            && self.online_tracks.is_empty()
            && self.online_playlists.is_empty();
        let content: AnyElement = if query.is_empty() {
            widgets::empty_state(
                &p,
                IconName::Search,
                tr(
                    "Type in the search box to find songs, albums, artists and online music",
                    "在搜索框中输入以查找歌曲、专辑、艺术家和在线音乐",
                ),
            )
            .into_any_element()
        } else if self.loading && !self.searched {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(&p))
                .child(tr("Searching…", "正在搜索…"))
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(&p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if empty && self.online_error.is_none() {
            widgets::empty_state(&p, IconName::Search, tr("No results", "没有找到结果"))
                .into_any_element()
        } else {
            let mut column = div().flex().flex_col().gap(px(24.));

            if !self.artists.is_empty() {
                let rows = self
                    .artists
                    .iter()
                    .enumerate()
                    .map(|(index, artist)| {
                        let services = services.clone();
                        let id = artist.id.clone();
                        let name: SharedString = artist.name.clone().into();
                        let hover = theme::hover_background(&p);
                        div()
                            .id(("search-artist", index))
                            .h(px(52.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(move |row| row.bg(hover))
                            .on_click(move |_, _, cx| {
                                services.navigate(Page::Artist(SharedString::from(id.clone())), cx);
                            })
                            .child(crate::ui::icons::icon(
                                IconName::MicVocal,
                                18.,
                                theme::muted(&p),
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(theme::text(&p))
                                    .child(name),
                            )
                    })
                    .collect::<Vec<_>>();
                column = column.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(widgets::section_title(&p, strings::artists()))
                        .child(div().flex().flex_col().children(rows)),
                );
            }

            if !self.albums.is_empty() {
                let cards = self
                    .albums
                    .iter()
                    .enumerate()
                    .map(|(index, album)| {
                        let services = services.clone();
                        let id = album.id.clone();
                        let name: SharedString = album.name.clone().into();
                        let artist: SharedString = album.album_artist_name.clone().into();
                        let hover = theme::hover_background(&p);
                        div()
                            .id(("search-album", index))
                            .w(px(150.))
                            .p(px(6.))
                            .rounded(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .cursor_pointer()
                            .hover(move |card| card.bg(hover))
                            .on_click(move |_, _, cx| {
                                services.navigate(Page::Album(SharedString::from(id.clone())), cx);
                            })
                            .child(cover::placeholder(138., 6., &p))
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(theme::text(&p))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(theme::muted(&p))
                                    .child(artist),
                            )
                    })
                    .collect::<Vec<_>>();
                column = column.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(widgets::section_title(&p, strings::albums()))
                        .child(div().flex().flex_wrap().gap(px(12.)).children(cards)),
                );
            }

            if !self.tracks.is_empty() {
                let table = TrackTable::new(
                    &self.tracks,
                    None,
                    self.play_handler(
                        self.tracks.clone(),
                        QueueOrigin::Playlist {
                            id: "search".to_owned(),
                            name: strings::search().to_owned(),
                        },
                    ),
                    self.menu_handler(),
                )
                .columns(TrackColumns::compact())
                .render(&p)
                .rounded(px(8.))
                .border_1()
                .border_color(theme::separator(&p));
                column = column.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(widgets::section_title(&p, strings::songs()))
                        .child(table),
                );
            }

            if !self.online_tracks.is_empty() {
                let table = TrackTable::new(
                    &self.online_tracks,
                    None,
                    self.play_handler(
                        self.online_tracks.clone(),
                        QueueOrigin::Playlist {
                            id: "search-online".to_owned(),
                            name: tr("NetEase search", "网易云搜索").to_owned(),
                        },
                    ),
                    self.menu_handler(),
                )
                .columns(TrackColumns::compact())
                .id_prefix("search-online")
                .render(&p)
                .rounded(px(8.))
                .border_1()
                .border_color(theme::separator(&p));
                column = column.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(widgets::section_title(
                            &p,
                            tr("Songs on NetEase", "网易云歌曲"),
                        ))
                        .child(table),
                );
            }

            if !self.online_playlists.is_empty() {
                let cards = self
                    .online_playlists
                    .iter()
                    .take(8)
                    .enumerate()
                    .map(|(index, playlist)| {
                        let services = services.clone();
                        let id = playlist.id;
                        let name: SharedString = playlist.name.clone().into();
                        let creator: SharedString = playlist.creator_name().to_owned().into();
                        let image = playlist
                            .cover_url
                            .as_ref()
                            .and_then(|url| self.online_covers.get(url))
                            .cloned();
                        let hover = theme::hover_background(&p);
                        div()
                            .id(("search-online-playlist", index))
                            .w(px(150.))
                            .p(px(6.))
                            .rounded(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .cursor_pointer()
                            .hover(move |card| card.bg(hover))
                            .on_click(move |_, _, cx| {
                                services.navigate(
                                    Page::OnlinePlaylist(SharedString::from(id.to_string())),
                                    cx,
                                );
                            })
                            .child(cover::cover(image.as_ref(), 138., 6., &p))
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(theme::text(&p))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(theme::muted(&p))
                                    .child(creator),
                            )
                    })
                    .collect::<Vec<_>>();
                column = column.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(widgets::section_title(
                            &p,
                            tr("Playlists on NetEase", "网易云歌单"),
                        ))
                        .child(div().flex().flex_wrap().gap(px(12.)).children(cards)),
                );
            }

            if let Some(error) = &self.online_error {
                column = column.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(theme::muted(&p))
                        .child(tr("Online search is unavailable: ", "在线搜索不可用："))
                        .child(error.clone()),
                );
            }

            column.into_any_element()
        };

        div()
            .id("search-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .p(px(theme::PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(header)
                    .child(content),
            )
            .into_any_element()
    }
}
