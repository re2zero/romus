//! Custom playlists: all playlists and one playlist's tracks.

use std::{rc::Rc, sync::Arc};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, Image, IntoElement, ParentElement, Render,
    SharedString, Styled, Task, WeakEntity, Window, div, prelude::*, px,
};

use crate::{
    app::pages::{self, PageEvent, Services},
    domain::Page,
    i18n::tr,
    runtime::Tokio,
    services::{
        api::{PlaylistDetailResponse, PlaylistItemSort, TrackResponse},
        local::LocalStore,
        playlists_api,
    },
    state::QueueOrigin,
    ui::{
        icons::IconName,
        menu, strings, theme,
        track_list::{
            CoverLookup, MenuHandler, PlayHandler, TrackColumn, TrackColumns, TrackTable,
            filter_tracks, playlist_stat_labels,
        },
        widgets,
    },
};

pub struct PlaylistsPage {
    services: Services,
    filter_input: Entity<InputState>,
    filter: String,
    columns: TrackColumns,
    /// Mirrors `queue.shuffle` so the header mode selector stays in sync with
    /// the transport controls without re-rendering on every timeline tick.
    shuffle_mode: bool,
    detail: Option<PlaylistDetailResponse>,
    cover: Option<Arc<Image>>,
    selected_id: Option<String>,
    loading: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for PlaylistsPage {}

impl PlaylistsPage {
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
        cx.observe(&services.playlists, |page, _, cx| {
            if page.selected_id.is_some() {
                page.reload(cx);
            } else {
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
            detail: None,
            cover: None,
            selected_id: None,
            loading: false,
            error: None,
            generation: 0,
            task: None,
        }
    }

    pub fn show_all(&mut self, cx: &mut Context<Self>) {
        if self.selected_id.take().is_some() {
            self.detail = None;
            self.cover = None;
            self.task = None;
            cx.notify();
        }
    }

    pub fn show_playlist(&mut self, id: String, cx: &mut Context<Self>) {
        if self.selected_id.as_deref() == Some(id.as_str()) && self.detail.is_some() {
            return;
        }
        self.selected_id = Some(id.clone());
        self.detail = None;
        self.cover = None;
        self.loading = true;
        self.error = None;
        self.reload(cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.selected_id.is_some() {
            self.reload(cx);
        } else {
            cx.notify();
        }
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.selected_id = None;
        self.detail = None;
        self.cover = None;
        self.loading = false;
        self.error = None;
        self.task = None;
        cx.notify();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_id.clone() else {
            return;
        };
        let Ok(api) = playlists_api(cx) else {
            self.error = Some(tr("Playlists unavailable", "播放列表不可用").to_owned());
            cx.notify();
            return;
        };
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.loading = self.detail.is_none();
        cx.notify();
        let request = Tokio::spawn(cx, async move {
            let detail = api.get(&id, PlaylistItemSort::Custom).await?;
            let cover = match detail.playlist.cover_url.as_deref() {
                Some(url) => api.cover(url).await.ok(),
                None => None,
            };
            Ok::<_, crate::services::api::ApiError>((detail, cover))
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
                    Ok(Ok((detail, cover))) => {
                        let tracks = detail
                            .items
                            .iter()
                            .map(|item| item.track.clone())
                            .collect::<Vec<_>>();
                        if let Some((content_type, bytes)) = cover
                            && let Some(image) =
                                crate::ui::cover::from_bytes(bytes, &content_type, &detail.playlist.id)
                        {
                            page.cover = Some(image);
                        }
                        page.detail = Some(detail);
                        page.error = None;
                        page.services
                            .artwork
                            .update(cx, |cache, cx| cache.prefetch(&tracks, cx));
                    }
                    Ok(Err(api_error)) => page.error = Some(api_error.user_message()),
                    Err(join_error) => page.error = Some(join_error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    /// The currently visible rows, filtered by the toolbar search.
    fn visible_tracks(&self) -> Vec<TrackResponse> {
        let Some(detail) = self.detail.as_ref() else {
            return Vec::new();
        };
        let tracks = detail
            .items
            .iter()
            .map(|item| item.track.clone())
            .collect::<Vec<_>>();
        filter_tracks(&tracks, &self.filter)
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
        let origin = self.selected_origin();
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

    fn selected_origin(&self) -> Option<QueueOrigin> {
        self.detail.as_ref().map(|detail| QueueOrigin::Playlist {
            id: detail.playlist.id.clone(),
            name: detail.playlist.name.clone(),
        })
    }

    fn menu_handler(&self, cx: &mut Context<Self>) -> MenuHandler {
        let services = self.services.clone();
        let playlist_id = self.selected_id.clone().unwrap_or_default();
        let page = cx.entity().downgrade();
        Rc::new(move |track, position, _, cx| {
            let remove = remove_item(playlist_id.clone(), track.id.clone(), page.clone());
            pages::track_menu_with(&track, position, &services, vec![remove], cx);
        })
    }
}

fn remove_item(
    playlist_id: String,
    track_id: String,
    page: WeakEntity<PlaylistsPage>,
) -> menu::MenuItem {
    menu::MenuItem::new(tr("Remove from playlist", "从播放列表移除"))
        .icon(IconName::Trash)
        .danger()
        .on_select(move |_, cx| {
            let removed = LocalStore::shared()
                .and_then(|store| store.remove_playlist_item(&playlist_id, &track_id))
                .is_ok();
            if removed {
                if let Some(page) = page.upgrade() {
                    page.update(cx, |page, cx| page.reload(cx));
                }
                crate::ui::feedback::success(tr("Removed from playlist", "已从播放列表移除"), cx);
            }
        })
}

impl Render for PlaylistsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        if self.selected_id.is_some() {
            return self.render_detail(&p, cx).into_any_element();
        }
        self.render_list(&p, cx).into_any_element()
    }
}

impl PlaylistsPage {
    fn render_list(
        &self,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let services = self.services.clone();
        let playlists = self.services.playlists.read(cx).playlists().to_vec();
        let cards = playlists
            .iter()
            .enumerate()
            .map(|(index, playlist)| {
                let services = services.clone();
                let id = playlist.id.clone();
                let name: SharedString = playlist.name.clone().into();
                let count = if crate::i18n::is_simplified_chinese() {
                    format!("{} 首歌曲", playlist.track_count)
                } else {
                    format!("{} songs", playlist.track_count)
                };
                let hover = theme::hover_background(p);
                div()
                    .id(("playlist-card", index))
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
                            Page::PlayLists(crate::domain::PlayList::Custom(
                                SharedString::from(id.clone()),
                            )),
                            cx,
                        );
                    })
                    .child(
                        div()
                            .size(px(152.))
                            .rounded(px(6.))
                            .bg(theme::overlay(p, 0.08))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(crate::ui::icons::icon(
                                IconName::ListMusic,
                                40.,
                                theme::muted(p),
                            )),
                    )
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
                            .text_size(px(12.))
                            .text_color(theme::muted(p))
                            .child(count),
                    )
            })
            .collect::<Vec<_>>();

        let create_services = services.clone();
        let empty = playlists.is_empty();
        let body: AnyElement = if empty {
            div()
                .flex()
                .flex_col()
                .items_center()
                .py(px(56.))
                .gap(px(12.))
                .child(widgets::empty_state(
                    p,
                    IconName::ListMusic,
                    tr("No playlists yet", "还没有播放列表"),
                ))
                .child(widgets::text_button(
                    "playlists-create",
                    tr("New playlist", "新建播放列表"),
                    p,
                    move |_, _, cx| {
                        create_services.request(PageEvent::CreatePlaylist, cx);
                    },
                ))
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
            .id("playlists-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .p(px(theme::PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .child(widgets::page_title(p, strings::playlists()))
                                    .child(widgets::page_subtitle(
                                        p,
                                        strings::all_playlists(),
                                    )),
                            )
                            .child(widgets::text_button(
                                "playlists-create-top",
                                tr("New playlist", "新建播放列表"),
                                p,
                                move |_, _, cx| {
                                    services.request(PageEvent::CreatePlaylist, cx);
                                },
                            )),
                    )
                    .child(body),
            )
            .into_any_element()
    }

    fn render_detail(
        &self,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let back = {
            let services = self.services.clone();
            widgets::back_button("playlist-back", p, move |_, _, cx| services.go_back(cx))
                .into_any_element()
        };
        let Some(detail) = self.detail.as_ref() else {
            let body: AnyElement = if let Some(error) = &self.error {
                widgets::empty_state(p, IconName::TriangleAlert, error.clone()).into_any_element()
            } else {
                div()
                    .py(px(56.))
                    .flex()
                    .justify_center()
                    .text_color(theme::muted(p))
                    .child(tr("Loading playlist…", "正在加载播放列表…"))
                    .into_any_element()
            };
            return widgets::detail_page_with_trailing(
                "playlist-detail-scroll",
                p,
                back,
                Some(strings::playlist().into()),
                Some(self.filter_edit(cx)),
                vec![body],
            );
        };

        let playlist = &detail.playlist;
        let all_tracks = detail
            .items
            .iter()
            .map(|item| item.track.clone())
            .collect::<Vec<_>>();
        let tracks = self.visible_tracks();
        let name: SharedString = playlist.name.clone().into();
        let description = playlist.description.clone();
        let stats = playlist_stat_labels(&all_tracks);
        let meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(stats.into_iter().map(|label| widgets::stat_pill(label, p)))
            .into_any_element();
        let play_tracks = tracks.clone();
        let playback = self.services.playback.clone();
        let origin = self.selected_origin();
        let play_all = {
            let playback = playback.clone();
            let origin = origin.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(play_tracks.clone(), 0, false, origin.clone(), cx)
                });
            }
        };

        let mode_button =
            crate::ui::play_controls::play_mode_button(
                "playlist-play-mode",
                &playback,
                self.shuffle_mode,
                p,
            )
            .into_any_element();

        let columns_button = {
            let page = cx.entity().downgrade();
            crate::ui::play_controls::columns_button(
                "playlist-columns",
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
        let hero_artwork = self.cover.clone().or_else(|| {
            all_tracks
                .first()
                .and_then(|track| self.services.artwork.read(cx).image(track))
        });

        let header = widgets::detail_header_with_meta(
            p,
            hero_artwork,
            crate::ui::cover::cover(self.cover.as_ref(), 168., 10., p),
            name,
            None,
            description.map(SharedString::from),
            Some(meta),
            vec![
                dtk_gpui::widgets::PushButton::suggest("playlist-play", tr("Play", "播放"))
                    .disabled(tracks.is_empty())
                    .on_click(play_all)
                    .into_any_element(),
                mode_button.into_any_element(),
                columns_button.into_any_element(),
            ],
        );

        let table = TrackTable::new(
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
        .border_color(theme::separator(p));

        let body: AnyElement = if self.loading {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(p))
                .child(tr("Loading playlist…", "正在加载播放列表…"))
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if tracks.is_empty() {
            let (icon, label) = if all_tracks.is_empty() {
                (
                    IconName::ListMusic,
                    tr("This playlist is empty", "这个播放列表还是空的"),
                )
            } else {
                (
                    IconName::Search,
                    tr("No matching tracks", "没有匹配的曲目"),
                )
            };
            widgets::empty_state(p, icon, label).into_any_element()
        } else {
            table.into_any_element()
        };

        widgets::detail_page_with_trailing(
            "playlist-detail-scroll",
            p,
            back,
            Some(strings::playlist().into()),
            Some(self.filter_edit(cx)),
            vec![header.into_any_element(), body],
        )
    }
}
