//! Albums: DTK grid of covers plus the album detail view.

use std::{collections::HashMap, rc::Rc, sync::Arc};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    AnyElement, Context, EventEmitter, Image, IntoElement, ParentElement,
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
        track_list::{MenuHandler, PlayHandler, TrackTable},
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
    pub fn new(_cx: &mut Context<Self>, services: Services) -> Self {
        Self {
            services,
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
                    }
                    Ok(Err(api_error)) => *error = Some(api_error.user_message()),
                    Err(join_error) => *error = Some(join_error.to_string()),
                }
                cx.notify();
            });
        }));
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
                .render_detail(&p, id, album, tracks, cover, loading, error)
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
        let meta = album.as_ref().map(|album| {
            let mut parts = Vec::new();
            if let Some(year) = album.release_year {
                parts.push(year.to_string());
            }
            parts.push(theme::format_summary(
                album.track_count.max(0) as usize,
                album.duration_ms,
            ));
            parts.join(" · ")
        });
        let origin = album.as_ref().map(|album| QueueOrigin::Album {
            id: album.id.clone(),
            name: album.name.clone(),
        });

        let track_count = tracks.len();
        let duration = tracks.iter().filter_map(|track| track.duration_ms).sum::<i64>();
        let play_tracks = tracks.clone();
        let play_all = {
            let playback = playback.clone();
            let tracks = tracks.clone();
            let origin = origin.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(tracks.clone(), 0, false, origin.clone(), cx)
                });
            }
        };
        let shuffle_all = {
            let playback = playback.clone();
            let origin = origin.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(play_tracks.clone(), 0, true, origin.clone(), cx)
                });
            }
        };

        let back = {
            let services = self.services.clone();
            let hover = theme::hover_background(p);
            div()
                .id("album-back")
                .size(px(32.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |button| button.bg(hover))
                .on_click(move |_, _, cx| services.go_back(cx))
                .child(crate::ui::icons::icon(
                    IconName::ArrowLeft,
                    18.,
                    theme::text(p),
                ))
        };

        let header = div()
            .flex()
            .items_end()
            .gap(px(20.))
            .child(cover::cover(artwork.as_ref(), 168., 10., p))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::muted(p))
                            .child(strings::album()),
                    )
                    .child(
                        div()
                            .text_size(px(30.))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(theme::title(p))
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(theme::text(p))
                            .child(artist),
                    )
                    .when_some(meta, |column, meta| {
                        column.child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::muted(p))
                                .child(meta),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .pt(px(4.))
                            .child(
                                dtk_gpui::widgets::PushButton::suggest(
                                    "album-play",
                                    tr("Play", "播放"),
                                )
                                .disabled(tracks.is_empty())
                                .on_click(play_all),
                            )
                            .child(widgets::text_button(
                                "album-shuffle",
                                tr("Shuffle", "随机播放"),
                                p,
                                shuffle_all,
                            )),
                    ),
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
            widgets::empty_state(p, IconName::Music, tr("No tracks on this album", "专辑中没有歌曲"))
                .into_any_element()
        } else {
            let table = TrackTable::new(
                &tracks,
                None,
                self.play_handler(tracks.clone()),
                self.menu_handler(),
            )
            .show_album(false)
            .render(p)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::separator(p));
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted(p))
                        .child(theme::format_summary(track_count, duration)),
                )
                .child(table)
                .into_any_element()
        };

        let _ = (id, services);
        div()
            .id("album-detail-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .p(px(theme::PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(22.))
                    .child(back)
                    .child(header)
                    .child(body),
            )
            .into_any_element()
    }
}
