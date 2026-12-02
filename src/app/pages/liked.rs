//! Liked songs (local favorites).

use std::rc::Rc;

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    AnyElement, Context, EventEmitter, IntoElement, ParentElement, Render,
    Styled, Task, Window, div, prelude::*, px,
};

use crate::{
    app::pages::{self, PageEvent, Services},
    i18n::tr,
    runtime::Tokio,
    services::{api::PageQuery, library_api},
    state::QueueOrigin,
    ui::{
        icons::IconName,
        strings,
        theme,
        track_list::{MenuHandler, PlayHandler, TrackTable},
        widgets,
    },
};

pub struct LikedPage {
    services: Services,
    tracks: Vec<crate::services::api::TrackResponse>,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for LikedPage {}

impl LikedPage {
    pub fn new(_cx: &mut Context<Self>, services: Services) -> Self {
        Self {
            services,
            tracks: Vec::new(),
            loading: false,
            loaded: false,
            error: None,
            generation: 0,
            task: None,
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
        self.error = None;
        self.task = None;
        self.tracks.clear();
        self.load(cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.tracks.clear();
        self.loading = false;
        self.loaded = false;
        self.error = None;
        self.task = None;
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
            api.favorites(&PageQuery {
                limit: Some(1000),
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
                        page.tracks = response.items;
                        page.loaded = true;
                        page.error = None;
                    }
                    Ok(Err(api_error)) => page.error = Some(api_error.user_message()),
                    Err(join_error) => page.error = Some(join_error.to_string()),
                }
                cx.notify();
            });
        }));
    }

    fn play_handler(&self) -> PlayHandler {
        let tracks = self.tracks.clone();
        let playback = self.services.playback.clone();
        Rc::new(move |track, _, cx| {
            let index = tracks
                .iter()
                .position(|candidate| candidate.id == track.id)
                .unwrap_or(0);
            playback.update(cx, |playback, cx| {
                playback.play_from(
                    tracks.clone(),
                    index,
                    false,
                    Some(QueueOrigin::Playlist {
                        id: "liked".to_owned(),
                        name: strings::like().to_owned(),
                    }),
                    cx,
                )
            });
        })
    }

    fn menu_handler(&self) -> MenuHandler {
        let services = self.services.clone();
        Rc::new(move |track, position, _, cx| {
            pages::track_menu(&track, position, &services, cx)
        })
    }
}

impl Render for LikedPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        let services = self.services.clone();
        let playback = self.services.playback.clone();
        let duration = self
            .tracks
            .iter()
            .filter_map(|track| track.duration_ms)
            .sum::<i64>();
        let summary = theme::format_summary(self.tracks.len(), duration);

        let play_tracks = self.tracks.clone();
        let play_all = {
            let playback = playback.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(
                        play_tracks.clone(),
                        0,
                        false,
                        Some(QueueOrigin::Playlist {
                            id: "liked".to_owned(),
                            name: strings::like().to_owned(),
                        }),
                        cx,
                    )
                });
            }
        };
        let shuffle_tracks = self.tracks.clone();
        let shuffle_all = {
            let playback = playback.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(
                        shuffle_tracks.clone(),
                        0,
                        true,
                        Some(QueueOrigin::Playlist {
                            id: "liked".to_owned(),
                            name: strings::like().to_owned(),
                        }),
                        cx,
                    )
                });
            }
        };

        let header = div()
            .flex()
            .items_end()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .size(px(64.))
                                    .rounded_full()
                                    .bg(theme::accent(&p))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::ui::icons::icon(
                                        IconName::Heart,
                                        28.,
                                        theme::on_accent(&p),
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(widgets::page_title(&p, strings::like()))
                                    .child(widgets::page_subtitle(&p, summary)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        dtk_gpui::widgets::PushButton::suggest("liked-play", tr("Play", "播放"))
                            .disabled(self.tracks.is_empty())
                            .on_click(play_all),
                    )
                    .child(widgets::text_button(
                        "liked-shuffle",
                        tr("Shuffle", "随机播放"),
                        &p,
                        shuffle_all,
                    )),
            );

        let body: AnyElement = if self.loading && self.tracks.is_empty() {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(&p))
                .child(strings::loading_liked())
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(&p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if self.tracks.is_empty() {
            widgets::empty_state(&p, IconName::Heart, strings::liked_empty()).into_any_element()
        } else {
            TrackTable::new(&self.tracks, None, self.play_handler(), self.menu_handler())
                .show_album(true)
                .render(&p)
                .rounded(px(8.))
                .border_1()
                .border_color(theme::separator(&p))
                .into_any_element()
        };

        let _ = services;
        div()
            .id("liked-scroll")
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
}
