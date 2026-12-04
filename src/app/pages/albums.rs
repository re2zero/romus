//! Albums: DTK grid of covers plus the album detail view.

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
        api::{AlbumResponse, BrowseQuery, PageQuery, TrackResponse},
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
enum AlbumsView {
    Grid,
    Detail {
        id: String,
        album: Option<AlbumResponse>,
        tracks: Vec<TrackResponse>,
        cover: Option<Arc<Image>>,
        loading: bool,
        error: Option<String>,
    },
}

pub struct AlbumsPage {
    services: Services,
    filter_input: Entity<InputState>,
    filter: String,
    columns: TrackColumns,
    /// Mirrors `queue.shuffle` so the header mode selector stays in sync with
    /// the transport controls without re-rendering on every timeline tick.
    shuffle_mode: bool,
    albums: Vec<AlbumResponse>,
    covers: HashMap<String, Arc<Image>>,
    view: AlbumsView,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
    cover_task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for AlbumsPage {}

impl AlbumsPage {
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
            albums: Vec::new(),
            covers: HashMap::new(),
            view: AlbumsView::Grid,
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
        self.loaded = false;
        self.loading = false;
        self.task = None;
        self.cover_task = None;
        self.albums.clear();
        self.covers.clear();
        self.error = None;
        self.view = AlbumsView::Grid;
        self.load(cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.albums.clear();
        self.covers.clear();
        self.loading = false;
        self.loaded = false;
        self.error = None;
        self.task = None;
        self.cover_task = None;
        self.view = AlbumsView::Grid;
        cx.notify();
    }

    pub fn show_grid(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.view, AlbumsView::Grid) {
            self.view = AlbumsView::Grid;
            cx.notify();
        }
    }

    pub fn show_album(&mut self, id: String, cx: &mut Context<Self>) {
        let needs_load = !matches!(
            &self.view,
            AlbumsView::Detail { id: current, album: None, .. } if current == &id
        );
        self.view = AlbumsView::Detail {
            id: id.clone(),
            album: None,
            tracks: Vec::new(),
            cover: None,
            loading: true,
            error: None,
        };
        if needs_load {
            self.load_detail(id, cx);
        }
        cx.notify();
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        match self.view.clone() {
            AlbumsView::Grid => self.refresh(cx),
            AlbumsView::Detail { id, .. } => self.load_detail(id, cx),
        }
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
            api.albums(&BrowseQuery {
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
                        page.albums = response.items;
                        page.loaded = true;
                        page.error = None;
                        page.load_covers(cx);
                    }
                    Ok(Err(error)) => page.error = Some(error.user_message()),
                    Err(error) => page.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn load_covers(&mut self, cx: &mut Context<Self>) {
        let ids = self
            .albums
            .iter()
            .map(|album| album.id.clone())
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
            let album = api.album(&request_id).await?;
            let tracks = api
                .album_tracks(&request_id, &PageQuery {
                    limit: Some(500),
                    ..Default::default()
                })
                .await?;
            let artwork = api.album_artwork(&request_id, None).await.ok();
            Ok::<_, crate::services::api::ApiError>((album, tracks.items, artwork))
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
                let AlbumsView::Detail {
                    id: current,
                    album,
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
                match result {
                    Ok(Ok((response, items, artwork))) => {
                        *album = Some(response);
                        *tracks = items;
                        if let Some(artwork) = artwork {
                            *art = cover::from_bytes(
                                artwork.bytes,
                                &artwork.metadata.content_type,
                                &id,
                            );
                        }
                        *error = None;
                        let tracks = tracks.clone();
                        page.services
                            .artwork
                            .update(cx, |cache, cx| cache.prefetch(&tracks, cx));
                    }
                    Ok(Err(api_error)) => *error = Some(api_error.user_message()),
                    Err(join_error) => *error = Some(join_error.to_string()),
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

impl Render for AlbumsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        match self.view.clone() {
            AlbumsView::Grid => self.render_grid(&p, cx).into_any_element(),
            AlbumsView::Detail {
                id,
                album,
                tracks,
                cover,
                loading,
                error,
            } => self
                .render_detail(&p, cx, id, album, tracks, cover, loading, error)
                .into_any_element(),
        }
    }
}

impl AlbumsPage {
    fn render_grid(
        &self,
        p: &dtk_gpui::theme::Palette,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let cards = self
            .albums
            .iter()
            .enumerate()
            .map(|(index, album)| {
                let services = self.services.clone();
                let id = album.id.clone();
                let name: SharedString = album.name.clone().into();
                let artist: SharedString = album.album_artist_name.clone().into();
                let image = self.covers.get(&album.id).cloned();
                let hover = theme::hover_background(p);
                div()
                    .id(("album-card", index))
                    .w(px(164.))
                    .p(px(6.))
                    .rounded(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .cursor_pointer()
                    .hover(move |card| card.bg(hover))
                    .on_click(move |_, _, cx| {
                        services.navigate(Page::Album(SharedString::from(id.clone())), cx);
                    })
                    .child(cover::cover(image.as_ref(), 152., 6., p))
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(theme::text(p))
                            .child(name),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(theme::muted(p))
                            .child(artist),
                    )
            })
            .collect::<Vec<_>>();

        let count = self.albums.len();
        let count_label = if crate::i18n::is_simplified_chinese() {
            format!("{count} 张专辑")
        } else if count == 1 {
            "1 album".to_owned()
        } else {
            format!("{count} albums")
        };
        let toolbar = div()
            .flex()
            .items_end()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(widgets::page_title(p, strings::albums()))
                    .child(widgets::page_subtitle(p, count_label)),
            );

        let body: AnyElement = if self.loading && self.albums.is_empty() {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(p))
                .child(strings::loading_albums())
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if self.albums.is_empty() {
            widgets::empty_state(p, IconName::DiscAlbum, strings::albums_empty())
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_wrap()
                .gap(px(14.))
                .children(cards)
                .into_any_element()
        };

        div()
            .id("albums-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .p(px(theme::PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(toolbar)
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
        album: Option<AlbumResponse>,
        tracks: Vec<TrackResponse>,
        artwork: Option<Arc<Image>>,
        loading: bool,
        error: Option<String>,
    ) -> AnyElement {
        let services = self.services.clone();
        let playback = self.services.playback.clone();
        let title: SharedString = album
            .as_ref()
            .map(|album| album.name.clone())
            .unwrap_or_else(|| strings::album().to_owned())
            .into();
        let artist: SharedString = album
            .as_ref()
            .map(|album| album.album_artist_name.clone())
            .unwrap_or_default()
            .into();
        let all_tracks = tracks.clone();
        let tracks = filter_tracks(&all_tracks, &self.filter);
        let mut stats = album
            .as_ref()
            .and_then(|album| album.release_year)
            .map(|year| vec![year.to_string()])
            .unwrap_or_default();
        stats.extend(playlist_stat_labels(&all_tracks));
        let meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(stats.into_iter().map(|label| widgets::stat_pill(label, p)))
            .into_any_element();
        let origin = album.as_ref().map(|album| QueueOrigin::Album {
            id: album.id.clone(),
            name: album.name.clone(),
        });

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

        let back = {
            let services = services.clone();
            widgets::back_button("album-back", p, move |_, _, cx| services.go_back(cx))
                .into_any_element()
        };

        let mode_button = crate::ui::play_controls::play_mode_button(
            "album-play-mode",
            &playback,
            self.shuffle_mode,
            p,
        )
        .into_any_element();
        let columns_button = {
            let page = cx.entity().downgrade();
            crate::ui::play_controls::columns_button(
                "album-columns",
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
            cover::cover(artwork.as_ref(), 168., 10., p).into_any_element(),
            title,
            (!artist.is_empty()).then_some(artist),
            None,
            Some(meta),
            vec![
                dtk_gpui::widgets::PushButton::suggest("album-play", tr("Play", "播放"))
                    .disabled(tracks.is_empty())
                    .on_click(play_all)
                    .into_any_element(),
                mode_button,
                columns_button,
            ],
        );

        let body: AnyElement = if loading {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(p))
                .child(strings::loading_album())
                .into_any_element()
        } else if let Some(error) = error {
            widgets::empty_state(p, IconName::TriangleAlert, error).into_any_element()
        } else if tracks.is_empty() {
            let (icon, label) = if all_tracks.is_empty() {
                (
                    IconName::Music,
                    tr("No tracks on this album", "专辑中没有歌曲"),
                )
            } else {
                (IconName::Search, tr("No matching tracks", "没有匹配的曲目"))
            };
            widgets::empty_state(p, icon, label).into_any_element()
        } else {
            TrackTable::new(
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
            .border_color(theme::separator(p))
            .into_any_element()
        };

        let _ = id;
        widgets::detail_page_with_trailing(
            "album-detail-scroll",
            p,
            back,
            Some(strings::album().into()),
            Some(self.filter_edit(cx)),
            vec![header.into_any_element(), body],
        )
    }
}
