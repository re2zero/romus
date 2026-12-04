//! Artists: library list and artist detail (albums + top tracks).

use std::{collections::HashMap, rc::Rc, sync::Arc};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, Image, IntoElement, ParentElement,
    Render, SharedString, Styled, Task, Window, div, prelude::*, px,
};

use crate::{
    app::pages::{self, PageEvent, Services},
    domain::Page,
    i18n::tr,
    runtime::Tokio,
    services::{
        api::{AlbumResponse, ArtistResponse, BrowseQuery, PageQuery, TrackResponse},
        library_api,
    },
    state::QueueOrigin,
    ui::{
        cover,
        icons::IconName,
        strings,
        theme,
        track_list::{
            CoverLookup, MenuHandler, PlayHandler, TrackColumn, TrackColumns, TrackTable,
            filter_tracks, playlist_stat_labels,
        },
        widgets,
    },
};

#[derive(Clone)]
enum ArtistsView {
    List,
    Detail {
        id: String,
        artist: Option<ArtistResponse>,
        albums: Vec<AlbumResponse>,
        tracks: Vec<TrackResponse>,
        cover: Option<Arc<Image>>,
        loading: bool,
        error: Option<String>,
    },
}

pub struct ArtistsPage {
    services: Services,
    filter_input: Entity<InputState>,
    filter: String,
    columns: TrackColumns,
    /// Mirrors `queue.shuffle` so the header mode selector stays in sync with
    /// the transport controls without re-rendering on every timeline tick.
    shuffle_mode: bool,
    artists: Vec<ArtistResponse>,
    covers: HashMap<String, Arc<Image>>,
    album_covers: HashMap<String, Arc<Image>>,
    view: ArtistsView,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
    cover_task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for ArtistsPage {}

impl ArtistsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, services: Services) -> Self {
        let filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Filter tracks…", "筛选曲目…")));
        cx.subscribe(&filter_input, |page, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.filter = input.read(cx).value().to_string();
                cx.notify();
            }
        })
        .detach();
        let shuffle_mode = services.playback.read(cx).queue.shuffle;
        let playback = services.playback.clone();
        cx.observe(&playback, |page, playback, cx| {
            let shuffle = playback.read(cx).queue.shuffle;
            if page.shuffle_mode != shuffle {
                page.shuffle_mode = shuffle;
                cx.notify();
            }
        })
        .detach();
        cx.observe(&services.artwork, |_, _, cx| cx.notify()).detach();
        Self {
            services,
            filter_input,
            filter: String::new(),
            columns: TrackColumns::default(),
            shuffle_mode,
            artists: Vec::new(),
            covers: HashMap::new(),
            album_covers: HashMap::new(),
            view: ArtistsView::List,
            loading: false,
            loaded: false,
            error: None,
            generation: 0,
            task: None,
            cover_task: None,
        }
    }

    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.loaded && !self.loading {
            self.load(cx);
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.artists.clear();
        self.covers.clear();
        self.album_covers.clear();
        self.loaded = false;
        self.loading = false;
        self.error = None;
        self.task = None;
        self.cover_task = None;
        self.view = ArtistsView::List;
        self.load(cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.artists.clear();
        self.covers.clear();
        self.album_covers.clear();
        self.loading = false;
        self.loaded = false;
        self.error = None;
        self.task = None;
        self.cover_task = None;
        self.view = ArtistsView::List;
        cx.notify();
    }

    pub fn show_list(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.view, ArtistsView::List) {
            self.view = ArtistsView::List;
            cx.notify();
        }
    }

    pub fn show_artist(&mut self, id: String, cx: &mut Context<Self>) {
        self.album_covers.clear();
        self.view = ArtistsView::Detail {
            id: id.clone(),
            artist: None,
            albums: Vec::new(),
            tracks: Vec::new(),
            cover: None,
            loading: true,
            error: None,
        };
        self.load_detail(id, cx);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Ok(api) = library_api(cx) else {
            self.error = Some(tr("Library unavailable", "曲库不可用").to_owned());
            cx.notify();
            return;
        };
        self.loading = true;
        self.error = None;
        cx.notify();
        let generation = self.generation;
        let request = Tokio::spawn(cx, async move {
            api.artists(&BrowseQuery {
                limit: Some(500),
                ..Default::default()
            })
            .await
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
                match result {
                    Ok(Ok(response)) => {
                        page.artists = response.items;
                        page.loaded = true;
                        page.error = None;
                        page.load_covers(cx);
                    }
                    Ok(Err(api_error)) => page.error = Some(api_error.user_message()),
                    Err(join_error) => page.error = Some(join_error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn load_covers(&mut self, cx: &mut Context<Self>) {
        let ids = self
            .artists
            .iter()
            .map(|artist| artist.id.clone())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return;
        }
        let Ok(api) = library_api(cx) else {
            return;
        };
        let generation = self.generation;
        let request = Tokio::spawn(cx, async move {
            let mut covers = Vec::new();
            for id in ids {
                if let Ok(response) = api.artist_artwork(&id, None).await {
                    covers.push((id, response.metadata.content_type, response.bytes));
                }
            }
            covers
        });
        self.cover_task = Some(cx.spawn(async move |this, cx| {
            let covers = request.await;
            let Ok(covers) = covers else {
                return;
            };
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |page, cx| {
                if page.generation != generation {
                    return;
                }
                for (id, content_type, bytes) in covers {
                    if let Some(image) = cover::from_bytes(bytes, &content_type, &id) {
                        page.covers.insert(id, image);
                    }
                }
                cx.notify();
            });
        }));
    }

    fn load_detail(&mut self, id: String, cx: &mut Context<Self>) {
        let Ok(api) = library_api(cx) else {
            return;
        };
        let generation = self.generation;
        let request_id = id.clone();
        let request = Tokio::spawn(cx, async move {
            let artist = api.artist(&request_id).await?;
            let albums = api
                .artist_albums(&request_id, &PageQuery {
                    limit: Some(100),
                    ..Default::default()
                })
                .await?;
            let tracks = api
                .artist_tracks(&request_id, &PageQuery {
                    limit: Some(200),
                    ..Default::default()
                })
                .await?;
            let artwork = api.artist_artwork(&request_id, None).await.ok();
            Ok::<_, crate::services::api::ApiError>((artist, albums.items, tracks.items, artwork))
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
                let ArtistsView::Detail {
                    id: current,
                    artist,
                    albums,
                    tracks,
                    cover: art,
                    loading,
                    error,
                } = &mut page.view
                else {
                    return;
                };
                if current != &id {
                    return;
                }
                *loading = false;
                let mut album_covers_ready = false;
                let mut prefetch_tracks = Vec::new();
                match result {
                    Ok(Ok((response, album_items, track_items, artwork))) => {
                        *artist = Some(response);
                        *albums = album_items;
                        *tracks = track_items;
                        album_covers_ready = true;
                        prefetch_tracks = tracks.clone();
                        if let Some(artwork) = artwork {
                            *art = cover::from_bytes(
                                artwork.bytes,
                                &artwork.metadata.content_type,
                                &id,
                            );
                        }
                        *error = None;
                    }
                    Ok(Err(api_error)) => *error = Some(api_error.user_message()),
                    Err(join_error) => *error = Some(join_error.to_string()),
                }
                cx.notify();
                if !prefetch_tracks.is_empty() {
                    page.services
                        .artwork
                        .update(cx, |cache, cx| cache.prefetch(&prefetch_tracks, cx));
                }
                if album_covers_ready {
                    page.load_album_covers(cx);
                }
            });
        }));
    }

    fn load_album_covers(&mut self, cx: &mut Context<Self>) {
        let ids = match &self.view {
            ArtistsView::Detail { albums, .. } => albums
                .iter()
                .map(|album| album.id.clone())
                .collect::<Vec<_>>(),
            ArtistsView::List => return,
        };
        if ids.is_empty() {
            return;
        }
        let Ok(api) = library_api(cx) else {
            return;
        };
        let generation = self.generation;
        let request = Tokio::spawn(cx, async move {
            let mut covers = Vec::new();
            for id in ids {
                if let Ok(response) = api.album_artwork(&id, None).await {
                    covers.push((id, response.metadata.content_type, response.bytes));
                }
            }
            covers
        });
        self.cover_task = Some(cx.spawn(async move |this, cx| {
            let covers = request.await;
            let Ok(covers) = covers else {
                return;
            };
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |page, cx| {
                if page.generation != generation {
                    return;
                }
                for (id, content_type, bytes) in covers {
                    if let Some(image) = cover::from_bytes(bytes, &content_type, &id) {
                        page.album_covers.insert(id, image);
                    }
                }
                cx.notify();
            });
        }));
    }

    fn toggle_column(&mut self, column: TrackColumn, cx: &mut Context<Self>) {
        self.columns.toggle(column);
        cx.notify();
    }

    fn filter_edit(&self, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::play_controls::filter_edit(&self.filter_input, cx)
    }

    fn play_handler(&self, tracks: Vec<TrackResponse>) -> PlayHandler {
        let playback = self.services.playback.clone();
        Rc::new(move |track, _, cx| {
            let index = tracks
                .iter()
                .position(|candidate| candidate.id == track.id)
                .unwrap_or(0);
            playback.update(cx, |playback, cx| {
                playback.play_from(tracks.clone(), index, false, None, cx)
            });
        })
    }

    fn menu_handler(&self) -> MenuHandler {
        let services = self.services.clone();
        Rc::new(move |track, position, _, cx| {
            pages::track_menu(&track, position, &services, cx);
        })
    }
}

impl Render for ArtistsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        match self.view.clone() {
            ArtistsView::List => self.render_list(&p).into_any_element(),
            ArtistsView::Detail {
                id,
                artist,
                albums,
                tracks,
                cover,
                loading,
                error,
            } => self
                .render_detail(&p, cx, id, artist, albums, tracks, cover, loading, error)
                .into_any_element(),
        }
    }
}

impl ArtistsPage {
    fn render_list(&self, p: &dtk_gpui::theme::Palette) -> AnyElement {
        let rows = self
            .artists
            .iter()
            .enumerate()
            .map(|(index, artist)| {
                let services = self.services.clone();
                let id = artist.id.clone();
                let name: SharedString = artist.name.clone().into();
                let image = self.covers.get(&artist.id).cloned();
                let meta = if crate::i18n::is_simplified_chinese() {
                    format!("{} 张专辑 · {} 首歌曲", artist.album_count, artist.track_count)
                } else {
                    format!(
                        "{} albums · {} songs",
                        artist.album_count, artist.track_count
                    )
                };
                let hover = theme::hover_background(p);
                div()
                    .id(("artist-row", index))
                    .h(px(64.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(move |row| row.bg(hover))
                    .on_click(move |_, _, cx| {
                        services.navigate(Page::Artist(SharedString::from(id.clone())), cx);
                    })
                    .child(cover::cover(image.as_ref(), 44., 22., p))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .text_color(theme::text(p))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(theme::muted(p))
                                    .child(meta),
                            ),
                    )
            })
            .collect::<Vec<_>>();

        let count = self.artists.len();
        let count_label = if crate::i18n::is_simplified_chinese() {
            format!("{count} 位艺术家")
        } else if count == 1 {
            "1 artist".to_owned()
        } else {
            format!("{count} artists")
        };

        let body: AnyElement = if self.loading && self.artists.is_empty() {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(p))
                .child(strings::loading_artists())
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if self.artists.is_empty() {
            widgets::empty_state(p, IconName::MicVocal, strings::artists_empty())
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .children(rows)
                .into_any_element()
        };

        div()
            .id("artists-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .p(px(theme::PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(widgets::page_title(p, strings::artists()))
                            .child(widgets::page_subtitle(p, count_label)),
                    )
                    .child(body),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_detail(
        &self,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
        id: String,
        artist: Option<ArtistResponse>,
        albums: Vec<AlbumResponse>,
        tracks: Vec<TrackResponse>,
        artwork: Option<Arc<Image>>,
        loading: bool,
        error: Option<String>,
    ) -> AnyElement {
        let services = self.services.clone();
        let playback = self.services.playback.clone();
        let back = {
            let services = services.clone();
            widgets::back_button("artist-back", p, move |_, _, cx| services.go_back(cx))
                .into_any_element()
        };
        let name: SharedString = artist
            .as_ref()
            .map(|artist| artist.name.clone())
            .unwrap_or_else(|| strings::artist().to_owned())
            .into();
        let origin = artist.as_ref().map(|artist| QueueOrigin::Playlist {
            id: artist.id.clone(),
            name: artist.name.clone(),
        });
        let all_tracks = tracks.clone();
        let tracks = filter_tracks(&all_tracks, &self.filter);
        let stats = playlist_stat_labels(&all_tracks);
        let meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(stats.into_iter().map(|label| widgets::stat_pill(label, p)))
            .into_any_element();

        let play_tracks = tracks.clone();
        let play_all = {
            let playback = playback.clone();
            let origin = origin.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(play_tracks.clone(), 0, false, origin.clone(), cx)
                });
            }
        };

        let album_cards = albums
            .iter()
            .enumerate()
            .map(|(index, album)| {
                let services = services.clone();
                let id = album.id.clone();
                let title: SharedString = album.name.clone().into();
                let album_cover = self.album_covers.get(&album.id).cloned();
                let hover = theme::hover_background(p);
                div()
                    .id(("artist-album", index))
                    .w(px(140.))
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
                    .child(cover::cover(album_cover.as_ref(), 128., 6., p))
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(theme::text(p))
                            .child(title),
                    )
            })
            .collect::<Vec<_>>();

        let mode_button = crate::ui::play_controls::play_mode_button(
            "artist-play-mode",
            &playback,
            self.shuffle_mode,
            p,
        )
        .into_any_element();
        let columns_button = {
            let page = cx.entity().downgrade();
            crate::ui::play_controls::columns_button(
                "artist-columns",
                self.columns,
                p,
                move |column, cx| {
                    if let Some(page) = page.upgrade() {
                        page.update(cx, |page, cx| page.toggle_column(column, cx));
                    }
                },
            )
            .into_any_element()
        };
        let cover_lookup: CoverLookup = {
            let covers = self.services.artwork.read(cx).covers_for(&tracks);
            Rc::new(move |track| covers.get(&track.id).cloned())
        };

        let header = widgets::detail_header_with_meta(
            p,
            artwork.clone(),
            cover::cover(artwork.as_ref(), 132., 66., p).into_any_element(),
            name,
            None,
            None,
            Some(meta),
            vec![
                dtk_gpui::widgets::PushButton::suggest("artist-play", tr("Play", "播放"))
                    .disabled(tracks.is_empty())
                    .on_click(play_all)
                    .into_any_element(),
                mode_button,
                columns_button,
            ],
        );

        let albums_section = if albums.is_empty() {
            div().into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(widgets::section_title(p, strings::albums()))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(12.))
                        .children(album_cards),
                )
                .into_any_element()
        };

        let body: AnyElement = if loading {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(p))
                .child(strings::loading_artist())
                .into_any_element()
        } else if let Some(error) = error {
            widgets::empty_state(p, IconName::TriangleAlert, error).into_any_element()
        } else if tracks.is_empty() {
            let (icon, label) = if all_tracks.is_empty() {
                (IconName::Music, strings::artists_empty())
            } else {
                (IconName::Search, tr("No matching tracks", "没有匹配的曲目"))
            };
            widgets::empty_state(p, icon, label).into_any_element()
        } else {
            let table = TrackTable::new(
                &tracks,
                None,
                self.play_handler(tracks.clone()),
                self.menu_handler(),
            )
            .columns(self.columns)
            .cover_lookup(cover_lookup)
            .render(p)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::separator(p));
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(widgets::section_title(p, strings::songs()))
                .child(table)
                .into_any_element()
        };

        let _ = id;
        widgets::detail_page_with_trailing(
            "artist-detail-scroll",
            p,
            back,
            Some(strings::artist().into()),
            Some(self.filter_edit(cx)),
            vec![header.into_any_element(), albums_section, body],
        )
    }
}
