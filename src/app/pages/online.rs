//! NetEase online pages: discover, playlist detail, saved playlists, liked songs.

use std::{collections::HashMap, rc::Rc, sync::Arc};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, Image, IntoElement, ParentElement,
    Point, Pixels, Render, SharedString, Styled, Task, WeakEntity, Window, div, prelude::*, px,
};

use crate::{
    app::pages::{PageEvent, Services},
    domain::Page,
    i18n::tr,
    runtime::Tokio,
    services::online::{
        self, OnlineAccount, OnlinePlaylist,
        sized_cover_url, track_for_song,
    },
    state::QueueOrigin,
    ui::{
        cover,
        feedback,
        icons::IconName,
        menu,
        theme,
        track_list::{
            CoverLookup, MenuHandler, PlayHandler, TrackColumn, TrackColumns, TrackTable,
            filter_tracks, playlist_stat_labels,
        },
        widgets,
    },
};

#[derive(Clone)]
enum OnlineView {
    Discover,
    Playlist { id: i64 },
    Saved,
    Liked,
}

pub struct OnlinePage {
    services: Services,
    filter_input: Entity<InputState>,
    filter: String,
    columns: TrackColumns,
    view: OnlineView,
    account: Option<OnlineAccount>,
    playlists: Vec<OnlinePlaylist>,
    charts: Vec<OnlinePlaylist>,
    saved: Vec<OnlinePlaylist>,
    playlist: Option<OnlinePlaylist>,
    playlist_tracks: Vec<crate::services::api::TrackResponse>,
    liked_tracks: Vec<crate::services::api::TrackResponse>,
    covers: HashMap<String, Arc<Image>>,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for OnlinePage {}

impl OnlinePage {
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
        cx.observe(&services.playback, |page, _, cx| {
            // Keep like icons in sync with the account state changed elsewhere.
            page.account = online::shared().current_account();
            cx.notify();
        })
        .detach();
        cx.observe(&services.artwork, |_, _, cx| cx.notify()).detach();
        Self {
            services,
            filter_input,
            filter: String::new(),
            columns: TrackColumns::default(),
            view: OnlineView::Discover,
            account: online::shared().current_account(),
            playlists: Vec::new(),
            charts: Vec::new(),
            saved: Vec::new(),
            playlist: None,
            playlist_tracks: Vec::new(),
            liked_tracks: Vec::new(),
            covers: HashMap::new(),
            loading: false,
            loaded: false,
            error: None,
            generation: 0,
            task: None,
        }
    }

    pub fn show_discover(&mut self, cx: &mut Context<Self>) {
        self.view = OnlineView::Discover;
        if !self.loaded && !self.loading {
            self.load_discover(cx);
        } else {
            cx.notify();
        }
    }

    pub fn show_playlist(&mut self, id: i64, cx: &mut Context<Self>) {
        self.view = OnlineView::Playlist { id };
        self.playlist = None;
        self.playlist_tracks.clear();
        self.load_playlist(id, cx);
        cx.notify();
    }

    pub fn show_saved(&mut self, cx: &mut Context<Self>) {
        self.view = OnlineView::Saved;
        self.account = online::shared().current_account();
        if self.account.is_some() {
            self.load_saved(cx);
        } else {
            cx.notify();
        }
    }

    pub fn show_liked(&mut self, cx: &mut Context<Self>) {
        self.view = OnlineView::Liked;
        self.account = online::shared().current_account();
        if self.account.is_some() {
            self.load_liked(cx);
        } else {
            cx.notify();
        }
    }

    pub fn refresh_current(&mut self, cx: &mut Context<Self>) {
        self.account = online::shared().current_account();
        match self.view.clone() {
            OnlineView::Discover => {
                self.loaded = false;
                self.load_discover(cx);
            }
            OnlineView::Playlist { id } => self.load_playlist(id, cx),
            OnlineView::Saved => {
                if self.account.is_some() {
                    self.load_saved(cx)
                } else {
                    cx.notify()
                }
            }
            OnlineView::Liked => {
                if self.account.is_some() {
                    self.load_liked(cx)
                } else {
                    cx.notify()
                }
            }
        }
    }

    pub fn signed_in(&mut self, cx: &mut Context<Self>) {
        self.account = online::shared().current_account();
        self.loaded = false;
        self.refresh_current(cx);
    }

    pub fn signed_out(&mut self, cx: &mut Context<Self>) {
        self.account = None;
        self.saved.clear();
        self.liked_tracks.clear();
        cx.notify();
    }

    fn begin_request(&mut self, cx: &mut Context<Self>) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        cx.notify();
        self.generation
    }

    fn load_discover(&mut self, cx: &mut Context<Self>) {
        let generation = self.begin_request(cx);
        let service = online::shared();
        let request = Tokio::spawn(cx, async move {
            let playlists = service.discover().await?;
            let charts = service.charts().await.unwrap_or_default();
            let mut covers = Vec::new();
            for playlist in playlists.iter().take(18).chain(charts.iter().take(6)) {
                if let Some(url) = &playlist.cover_url
                    && let Ok((content_type, bytes)) =
                        service.fetch_cover_bytes(&sized_cover_url(url, 360)).await
                {
                    covers.push((url.clone(), content_type, bytes));
                }
            }
            Ok::<_, anyhow::Error>((playlists, charts, covers))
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
                    Ok(Ok((playlists, charts, covers))) => {
                        page.playlists = playlists;
                        page.charts = charts;
                        for (url, content_type, bytes) in covers {
                            if let Some(image) = cover::from_bytes(bytes, &content_type, &url) {
                                page.covers.insert(url, image);
                            }
                        }
                        page.loaded = true;
                        page.error = None;
                    }
                    Ok(Err(error)) => page.error = Some(friendly_error(&error)),
                    Err(error) => page.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn load_playlist(&mut self, id: i64, cx: &mut Context<Self>) {
        let generation = self.begin_request(cx);
        let service = online::shared();
        let hide_unplayable_vip = cx
            .try_global::<crate::services::config::LoadedClientConfig>()
            .is_some_and(|config| config.hide_unplayable_vip())
            && !service.is_vip_account();
        let request = Tokio::spawn(cx, async move {
            let (playlist, mut songs) = service.playlist(id).await?;
            if hide_unplayable_vip {
                songs.retain(|song| service.song_playable(song));
            }
            let mut cover = None;
            if let Some(url) = &playlist.cover_url
                && let Ok((content_type, bytes)) =
                    service.fetch_cover_bytes(&sized_cover_url(url, 420)).await
            {
                cover = Some((url.clone(), content_type, bytes));
            }
            Ok::<_, anyhow::Error>((playlist, songs, cover))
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
                    Ok(Ok((playlist, songs, cover_bytes))) => {
                        if let Some((url, content_type, bytes)) = cover_bytes
                            && let Some(image) = cover::from_bytes(bytes, &content_type, &url)
                        {
                            page.covers.insert(url, image);
                        }
                        let service = online::shared();
                        let persist = playlist.subscribed
                            || service.is_saved_playlist(playlist.id);
                        page.playlist_tracks = songs
                            .iter()
                            .map(|song| {
                                track_for_song(song, persist, service.is_liked(song.id))
                            })
                            .collect();
                        page.playlist = Some(playlist);
                        page.error = None;
                        let tracks = page.playlist_tracks.clone();
                        page.services
                            .artwork
                            .update(cx, |cache, cx| cache.prefetch(&tracks, cx));
                    }
                    Ok(Err(error)) => page.error = Some(friendly_error(&error)),
                    Err(error) => page.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn load_saved(&mut self, cx: &mut Context<Self>) {
        let generation = self.begin_request(cx);
        let service = online::shared();
        let request = Tokio::spawn(cx, async move {
            let playlists = service.saved_playlists().await?;
            let mut covers = Vec::new();
            for playlist in playlists.iter().take(24) {
                if let Some(url) = &playlist.cover_url
                    && let Ok((content_type, bytes)) =
                        service.fetch_cover_bytes(&sized_cover_url(url, 360)).await
                {
                    covers.push((url.clone(), content_type, bytes));
                }
            }
            Ok::<_, anyhow::Error>((playlists, covers))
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
                    Ok(Ok((playlists, covers))) => {
                        page.saved = playlists;
                        for (url, content_type, bytes) in covers {
                            if let Some(image) = cover::from_bytes(bytes, &content_type, &url) {
                                page.covers.insert(url, image);
                            }
                        }
                        page.error = None;
                    }
                    Ok(Err(error)) => page.error = Some(friendly_error(&error)),
                    Err(error) => page.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn load_liked(&mut self, cx: &mut Context<Self>) {
        let generation = self.begin_request(cx);
        let service = online::shared();
        let hide_unplayable_vip = cx
            .try_global::<crate::services::config::LoadedClientConfig>()
            .is_some_and(|config| config.hide_unplayable_vip())
            && !service.is_vip_account();
        let request = Tokio::spawn(cx, async move {
            let mut songs = service.liked_songs().await?;
            if hide_unplayable_vip {
                songs.retain(|song| service.song_playable(song));
            }
            Ok::<_, anyhow::Error>(songs)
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
                    Ok(Ok(songs)) => {
                        let service = online::shared();
                        page.liked_tracks = songs
                            .iter()
                            .map(|song| track_for_song(song, true, service.is_liked(song.id)))
                            .collect();
                        page.error = None;
                        let tracks = page.liked_tracks.clone();
                        page.services
                            .artwork
                            .update(cx, |cache, cx| cache.prefetch(&tracks, cx));
                    }
                    Ok(Err(error)) => page.error = Some(friendly_error(&error)),
                    Err(error) => page.error = Some(error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    /// The currently visible playlist rows, filtered by the toolbar search.
    fn visible_playlist_tracks(&self) -> Vec<crate::services::api::TrackResponse> {
        filter_tracks(&self.playlist_tracks, &self.filter)
    }

    fn toggle_column(&mut self, column: TrackColumn, cx: &mut Context<Self>) {
        self.columns.toggle(column);
        cx.notify();
    }

    fn filter_edit(&self, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::play_controls::filter_edit(&self.filter_input, cx)
    }

    fn play_handler(&self, tracks: Vec<crate::services::api::TrackResponse>) -> PlayHandler {
        let playback = self.services.playback.clone();
        let origin = self.current_origin();
        Rc::new(move |track, _, cx| {
            let index = tracks
                .iter()
                .position(|candidate| candidate.id == track.id)
                .unwrap_or(0);
            playback.update(cx, |playback, cx| {
                playback.play_from(tracks.clone(), index, false, origin.clone(), cx)
            });
        })
    }

    fn current_origin(&self) -> Option<QueueOrigin> {
        match &self.view {
            OnlineView::Playlist { .. } => {
                self.playlist
                    .as_ref()
                    .map(|playlist| QueueOrigin::Playlist {
                        id: format!("online-{}", playlist.id),
                        name: playlist.name.clone(),
                    })
            }
            OnlineView::Liked => Some(QueueOrigin::Playlist {
                id: "online-liked".to_owned(),
                name: tr("Liked songs", "我喜欢的音乐").to_owned(),
            }),
            OnlineView::Discover | OnlineView::Saved => None,
        }
    }

    fn menu_handler(&self, cx: &mut Context<Self>) -> MenuHandler {
        let services = self.services.clone();
        let page = cx.entity().downgrade();
        Rc::new(move |track, position, _, cx| {
            online_track_menu(&track, position, &services, page.clone(), cx);
        })
    }
}

fn friendly_error(error: impl std::fmt::Display) -> String {
    let text = error.to_string();
    if text.contains("login") || text.contains("account") || text.contains("cookie") {
        tr(
            "Sign in to NetEase Music to use this page",
            "登录网易云音乐后即可使用此页面",
        )
        .to_owned()
    } else {
        text
    }
}

fn online_track_menu(
    track: &crate::services::api::TrackResponse,
    position: Point<Pixels>,
    services: &Services,
    page: WeakEntity<OnlinePage>,
    cx: &mut gpui_kit::App,
) {
    let playback = services.playback.clone();
    let play_track = track.clone();
    let next_track = track.clone();
    let queue_track = track.clone();
    let info = track.online.clone();
    let song_id = info.as_ref().map(|info| info.song_id);
    let liked = song_id.is_some_and(|id| online::shared().is_liked(id));
    let like_track = track.clone();

    let mut items = vec![
        menu::MenuItem::new(tr("Play", "播放"))
            .icon(IconName::Play)
            .on_select(move |_, cx| {
                playback.update(cx, |playback, cx| {
                    playback.play_track(play_track.clone(), cx)
                });
            }),
        menu::MenuItem::new(tr("Play next", "下一首播放"))
            .icon(IconName::ListEnd)
            .on_select({
                let playback = services.playback.clone();
                move |_, cx| {
                    playback.update(cx, |playback, cx| {
                        playback.play_next(next_track.clone(), cx)
                    });
                }
            }),
        menu::MenuItem::new(tr("Add to queue", "添加到播放队列"))
            .icon(IconName::ListPlus)
            .on_select({
                let playback = services.playback.clone();
                move |_, cx| {
                    playback.update(cx, |playback, cx| {
                        playback.enqueue(queue_track.clone(), cx)
                    });
                }
            }),
    ];

    if let Some(id) = song_id {
        items.push(
            menu::MenuItem::new(if liked {
                tr("Remove from favorites", "取消喜欢")
            } else {
                tr("Add to favorites", "喜欢")
            })
            .icon(IconName::Heart)
            .on_select(move |_, cx| {
                let service = online::shared();
                let page = page.clone();
                let track = like_track.clone();
                let task = cx.spawn(async move |cx: &mut gpui_kit::AsyncApp| {
                    match service.like(id, !liked).await {
                        Ok(()) => {
                            let _ = page.update(cx, |page, cx| {
                                page.refresh_current(cx);
                            });
                            let _ = track;
                            cx.update(|cx| {
                                feedback::success(
                                    if liked {
                                        tr("Removed from favorites", "已取消喜欢")
                                    } else {
                                        tr("Added to favorites", "已喜欢")
                                    },
                                    cx,
                                );
                            });
                        }
                        Err(error) => {
                            cx.update(|cx| feedback::error(friendly_error(&error), cx));
                        }
                    }
                });
                task.detach();
            }),
        );
    }

    menu::open(position, items, cx);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OnlineListKind {
    Discover,
    Saved,
}

impl Render for OnlinePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        let account = online::shared().current_account();
        self.account = account.clone();
        match self.view.clone() {
            OnlineView::Discover => self
                .render_list(&p, OnlineListKind::Discover, cx)
                .into_any_element(),
            OnlineView::Playlist { .. } => self.render_playlist(&p, cx).into_any_element(),
            OnlineView::Saved => self
                .render_list(&p, OnlineListKind::Saved, cx)
                .into_any_element(),
            OnlineView::Liked => self.render_liked_page(&p, cx).into_any_element(),
        }
    }
}

impl OnlinePage {
    fn render_list(
        &self,
        p: &dtk_gpui::theme::Palette,
        kind: OnlineListKind,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let services = self.services.clone();
        let account = self.account.clone();
        let title = match kind {
            OnlineListKind::Discover => tr("Discover", "发现音乐"),
            OnlineListKind::Saved => tr("Saved playlists", "收藏的歌单"),
        };

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(widgets::page_title(p, title))
                    .child(widgets::page_subtitle(
                        p,
                        match &account {
                            Some(account) => account.nickname.clone(),
                            None => tr("Not signed in", "未登录").to_owned(),
                        },
                    )),
            )
            .child({
                let services = services.clone();
                let label = tr("Refresh", "刷新");
                let id = match kind {
                    OnlineListKind::Discover => "online-refresh",
                    OnlineListKind::Saved => "online-saved-refresh",
                };
                widgets::text_button(id, label, p, move |_, _, cx| {
                    services.request(PageEvent::OnlinePreferencesChanged, cx);
                })
            });

        if !matches!(kind, OnlineListKind::Discover) && account.is_none() {
            let services = services.clone();
            return div()
                .w_full()
                .p(px(theme::PAGE_PAD))
                .flex()
                .flex_col()
                .gap(px(18.))
                .child(header)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .py(px(48.))
                        .gap(px(14.))
                        .child(widgets::empty_state(
                            p,
                            IconName::ScanQrCode,
                            tr("Sign in to NetEase Music", "登录网易云音乐"),
                        ))
                        .child(
                            dtk_gpui::widgets::PushButton::suggest(
                                "online-login",
                                tr("Sign in", "登录"),
                            )
                            .on_click(move |_, _, cx| {
                                services.request(PageEvent::LoginRequested, cx);
                            }),
                        ),
                )
                .into_any_element();
        }

        let body: AnyElement = {
            let playlists = match kind {
                OnlineListKind::Discover => &self.playlists,
                OnlineListKind::Saved => &self.saved,
            };
            let charts = &self.charts;
            let cards = playlists
                .iter()
                .enumerate()
                .map(|(index, playlist)| self.playlist_card(p, playlist, index, false))
                .collect::<Vec<_>>();
            let chart_rows = if matches!(kind, OnlineListKind::Discover) {
                charts
                    .iter()
                    .enumerate()
                    .map(|(index, playlist)| self.playlist_card(p, playlist, index, true))
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            if self.loading && playlists.is_empty() {
                widgets::empty_state(p, IconName::Compass, tr("Loading…", "正在加载…"))
                    .into_any_element()
            } else if let Some(error) = &self.error {
                widgets::empty_state(p, IconName::TriangleAlert, error.clone())
                    .into_any_element()
            } else if playlists.is_empty() && charts.is_empty() {
                widgets::empty_state(p, IconName::Compass, tr(
                    "Nothing to show right now",
                    "暂时没有内容",
                ))
                .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .when(!cards.is_empty(), |column| {
                        column.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.))
                                .child(widgets::section_title(
                                    p,
                                    if matches!(kind, OnlineListKind::Saved) {
                                        tr("Collected", "收藏的歌单")
                                    } else {
                                        tr("Recommended playlists", "推荐歌单")
                                    },
                                ))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(14.))
                                        .children(cards),
                                ),
                        )
                    })
                    .when(!chart_rows.is_empty(), |column| {
                        column.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(widgets::section_title(p, tr("Charts", "排行榜")))
                                .children(chart_rows),
                        )
                    })
                    .into_any_element()
            }
        };

        div()
            .id("online-scroll")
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
                    .child(body),
            )
            .into_any_element()
    }

    fn playlist_card(
        &self,
        p: &dtk_gpui::theme::Palette,
        playlist: &OnlinePlaylist,
        index: usize,
        compact: bool,
    ) -> AnyElement {
        let services = self.services.clone();
        let id = playlist.id;
        let name: SharedString = playlist.name.clone().into();
        let creator: SharedString = playlist.creator_name().to_owned().into();
        let image = playlist
            .cover_url
            .as_ref()
            .and_then(|url| self.covers.get(url))
            .cloned();
        let hover = theme::hover_background(p);

        if compact {
            return div()
                .id(("online-chart", index))
                .w_full()
                .h(px(60.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(move |row| row.bg(hover))
                .on_click(move |_, _, cx| {
                    services.navigate(
                        Page::OnlinePlaylist(SharedString::from(id.to_string())),
                        cx,
                    );
                })
                .child(cover::cover(image.as_ref(), 44., 4., p))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .text_color(theme::text(p))
                                .child(name),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(theme::muted(p))
                                .child(creator),
                        ),
                )
                .into_any_element();
        }

        div()
            .id(("online-playlist", index))
            .w(px(164.))
            .p(px(6.))
            .rounded(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .cursor_pointer()
            .hover(move |card| card.bg(hover))
            .on_click(move |_, _, cx| {
                services.navigate(
                    Page::OnlinePlaylist(SharedString::from(id.to_string())),
                    cx,
                );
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
                    .text_size(px(11.))
                    .text_color(theme::muted(p))
                    .child(creator),
            )
            .into_any_element()
    }

    fn render_playlist(
        &self,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let services = self.services.clone();
        let playback = self.services.playback.clone();
        let back = {
            let services = services.clone();
            widgets::back_button("online-playlist-back", p, move |_, _, cx| {
                services.go_back(cx)
            })
            .into_any_element()
        };
        let Some(playlist) = self.playlist.clone() else {
            let body = if let Some(error) = &self.error {
                widgets::empty_state(p, IconName::TriangleAlert, error.clone()).into_any_element()
            } else {
                widgets::empty_state(p, IconName::Compass, tr("Loading…", "正在加载…"))
                    .into_any_element()
            };
            return widgets::detail_page_with_trailing(
                "online-playlist-scroll",
                p,
                back,
                Some(tr("NetEase playlist", "网易云歌单").into()),
                Some(self.filter_edit(cx)),
                vec![body],
            );
        };
        let artwork = playlist
            .cover_url
            .as_ref()
            .and_then(|url| self.covers.get(url))
            .cloned();
        let title: SharedString = playlist.name.clone().into();
        let creator: SharedString = playlist.creator_name().to_owned().into();
        let description: Option<SharedString> = playlist.description.clone().map(Into::into);
        let all_tracks = self.playlist_tracks.clone();
        let tracks = self.visible_playlist_tracks();
        let stats = playlist_stat_labels(&all_tracks);
        let meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(stats.into_iter().map(|label| widgets::stat_pill(label, p)))
            .into_any_element();
        let play_tracks = tracks.clone();
        let origin = self.current_origin();
        let play_playback = playback.clone();
        let play_all = {
            let origin = origin.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                play_playback.update(cx, |playback, cx| {
                    playback.play_from(play_tracks.clone(), 0, false, origin.clone(), cx)
                });
            }
        };

        let shuffle_mode = self.services.playback.read(cx).queue.shuffle;
        let mode_button = crate::ui::play_controls::play_mode_button(
            "online-play-mode",
            &playback,
            shuffle_mode,
            p,
        )
        .into_any_element();

        let columns_button = {
            let page = cx.entity().downgrade();
            crate::ui::play_controls::columns_button(
                "online-playlist-columns",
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
            Some(creator),
            description,
            Some(meta),
            vec![
                dtk_gpui::widgets::PushButton::suggest("online-play", tr("Play", "播放"))
                    .disabled(tracks.is_empty())
                    .on_click(play_all)
                    .into_any_element(),
                mode_button.into_any_element(),
                columns_button.into_any_element(),
            ],
        );

        let body: AnyElement = if self.loading && all_tracks.is_empty() {
            widgets::empty_state(p, IconName::Compass, tr("Loading…", "正在加载…"))
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if tracks.is_empty() {
            let (icon, label) = if all_tracks.is_empty() {
                (
                    IconName::Music,
                    tr("This playlist has no tracks", "这个歌单没有歌曲"),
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
                self.menu_handler(cx),
            )
            .columns(self.columns)
            .cover_lookup(cover_lookup)
            .render(p)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::separator(p))
            .into_any_element()
        };

        widgets::detail_page_with_trailing(
            "online-playlist-scroll",
            p,
            back,
            Some(tr("NetEase playlist", "网易云歌单").into()),
            Some(self.filter_edit(cx)),
            vec![header.into_any_element(), body],
        )
    }

    fn render_liked_page(
        &self,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let services = self.services.clone();
        let playback = self.services.playback.clone();
        let account = self.account.clone();
        let title = tr("Liked songs", "我喜欢的音乐");
        let summary = theme::format_summary(
            self.liked_tracks.len(),
            self.liked_tracks
                .iter()
                .filter_map(|track| track.duration_ms)
                .sum(),
        );
        let origin = self.current_origin();
        let play_tracks = self.liked_tracks.clone();
        let play_all = {
            let playback = playback.clone();
            let origin = origin.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(play_tracks.clone(), 0, false, origin.clone(), cx)
                });
            }
        };
        let shuffle_tracks = self.liked_tracks.clone();
        let shuffle_all = {
            let origin = origin.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(shuffle_tracks.clone(), 0, true, origin.clone(), cx)
                });
            }
        };
        let back = {
            let services = services.clone();
            widgets::back_button("online-liked-back", p, move |_, _, cx| {
                services.go_back(cx)
            })
            .into_any_element()
        };
        let refresh = {
            let services = services.clone();
            widgets::text_button(
                "online-liked-refresh",
                tr("Refresh", "刷新"),
                p,
                move |_, _, cx| {
                    services.request(PageEvent::OnlinePreferencesChanged, cx);
                },
            )
        };
        let columns_button = {
            let page = cx.entity().downgrade();
            crate::ui::play_controls::columns_button(
                "online-liked-columns",
                self.columns,
                p,
                move |column, cx| {
                    if let Some(page) = page.upgrade() {
                        page.update(cx, |page, cx| page.toggle_column(column, cx));
                    }
                },
            )
        };
        let cover_lookup: CoverLookup = {
            let covers = self.services.artwork.read(cx).covers_for(&self.liked_tracks);
            Rc::new(move |track| covers.get(&track.id).cloned())
        };
        let hero_artwork = self
            .liked_tracks
            .first()
            .and_then(|track| self.services.artwork.read(cx).image(track));
        let header = widgets::detail_header_with_meta(
            p,
            hero_artwork,
            div()
                .size(px(168.))
                .flex_none()
                .rounded(px(10.))
                .bg(theme::accent(p))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::icons::icon(
                    IconName::Heart,
                    64.,
                    theme::on_accent(p),
                ))
                .into_any_element(),
            title,
            account.map(|account| SharedString::from(account.nickname)),
            Some(
                tr(
                    "Songs you liked on NetEase Cloud Music",
                    "你在网易云音乐喜欢的歌曲",
                )
                .into(),
            ),
            Some(
                div()
                    .text_size(px(12.))
                    .text_color(theme::muted(p))
                    .child(summary)
                    .into_any_element(),
            ),
            vec![
                dtk_gpui::widgets::PushButton::suggest(
                    "online-liked-play",
                    tr("Play", "播放"),
                )
                .disabled(self.liked_tracks.is_empty())
                .on_click(play_all)
                .into_any_element(),
                widgets::text_button(
                    "online-liked-shuffle",
                    tr("Shuffle", "随机播放"),
                    p,
                    shuffle_all,
                )
                .into_any_element(),
                refresh.into_any_element(),
                columns_button.into_any_element(),
            ],
        );

        let body: AnyElement = if self.loading && self.liked_tracks.is_empty() {
            widgets::empty_state(p, IconName::Heart, tr("Loading…", "正在加载…"))
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if self.liked_tracks.is_empty() {
            widgets::empty_state(p, IconName::Heart, tr(
                "No liked songs on NetEase",
                "网易云音乐中还没有喜欢的歌曲",
            ))
            .into_any_element()
        } else {
            TrackTable::new(
                &self.liked_tracks,
                None,
                self.play_handler(self.liked_tracks.clone()),
                self.menu_handler(cx),
            )
            .columns(self.columns)
            .cover_lookup(cover_lookup)
            .render(p)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::separator(p))
            .into_any_element()
        };

        widgets::detail_page(
            "online-liked-scroll",
            p,
            back,
            Some(tr("NetEase Music", "网易云音乐").into()),
            vec![header.into_any_element(), body],
        )
    }
}
