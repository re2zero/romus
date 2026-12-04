//! Liked songs (local favorites).

use std::rc::Rc;

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled, Task,
    Window, div, prelude::*, px,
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
        track_list::{
            CoverLookup, MenuHandler, PlayHandler, TrackColumn, TrackColumns, TrackTable,
            filter_tracks, playlist_stat_labels,
        },
        widgets,
    },
};

pub struct LikedPage {
    services: Services,
    filter_input: Entity<InputState>,
    filter: String,
    columns: TrackColumns,
    /// Mirrors `queue.shuffle` so the header mode selector stays in sync with
    /// the transport controls without re-rendering on every timeline tick.
    shuffle_mode: bool,
    tracks: Vec<crate::services::api::TrackResponse>,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for LikedPage {}

impl LikedPage {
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
                        let tracks = page.tracks.clone();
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

    fn toggle_column(&mut self, column: TrackColumn, cx: &mut Context<Self>) {
        self.columns.toggle(column);
        cx.notify();
    }

    fn filter_edit(&self, cx: &mut Context<Self>) -> AnyElement {
        crate::ui::play_controls::filter_edit(&self.filter_input, cx)
    }

    fn play_handler(&self, tracks: Vec<crate::services::api::TrackResponse>) -> PlayHandler {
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
        let all_tracks = self.tracks.clone();
        let tracks = filter_tracks(&all_tracks, &self.filter);
        let stats = playlist_stat_labels(&all_tracks);
        let meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(stats.into_iter().map(|label| widgets::stat_pill(label, &p)))
            .into_any_element();
        let origin = || QueueOrigin::Playlist {
            id: "liked".to_owned(),
            name: strings::like().to_owned(),
        };

        let play_tracks = tracks.clone();
        let play_all = {
            let playback = playback.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                playback.update(cx, |playback, cx| {
                    playback.play_from(play_tracks.clone(), 0, false, Some(origin()), cx)
                });
            }
        };

        let back = widgets::back_button("liked-back", &p, move |_, _, cx| {
            services.go_back(cx)
        })
        .into_any_element();

        let mode_button =
            crate::ui::play_controls::play_mode_button("liked-play-mode", &playback, self.shuffle_mode, &p)
                .into_any_element();
        let columns_button = {
            let page = cx.entity().downgrade();
            crate::ui::play_controls::columns_button(
                "liked-columns",
                self.columns,
                &p,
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
        let hero_artwork = all_tracks
            .first()
            .and_then(|track| self.services.artwork.read(cx).image(track));

        let header = widgets::detail_header_with_meta(
            &p,
            hero_artwork,
            div()
                .size(px(168.))
                .flex_none()
                .rounded(px(10.))
                .bg(theme::accent(&p))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::icons::icon(
                    IconName::Heart,
                    64.,
                    theme::on_accent(&p),
                ))
                .into_any_element(),
            strings::like(),
            None,
            Some(strings::liked_description().into()),
            Some(meta),
            vec![
                dtk_gpui::widgets::PushButton::suggest("liked-play", tr("Play", "播放"))
                    .disabled(tracks.is_empty())
                    .on_click(play_all)
                    .into_any_element(),
                mode_button,
                columns_button,
            ],
        );

        let body: AnyElement = if self.loading && all_tracks.is_empty() {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(&p))
                .child(strings::loading_liked())
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(&p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if tracks.is_empty() {
            let (icon, label) = if all_tracks.is_empty() {
                (IconName::Heart, strings::liked_empty())
            } else {
                (IconName::Search, tr("No matching tracks", "没有匹配的曲目"))
            };
            widgets::empty_state(&p, icon, label).into_any_element()
        } else {
            TrackTable::new(
                &tracks,
                None,
                self.play_handler(tracks.clone()),
                self.menu_handler(),
            )
            .columns(self.columns)
            .cover_lookup(cover_lookup)
            .render(&p)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::separator(&p))
            .into_any_element()
        };

        widgets::detail_page_with_trailing(
            "liked-scroll",
            &p,
            back,
            Some(strings::playlist().into()),
            Some(self.filter_edit(cx)),
            vec![header.into_any_element(), body],
        )
    }
}
