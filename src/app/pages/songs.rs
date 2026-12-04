//! Songs: the full local library as a DTK list.

use std::rc::Rc;

use dtk_gpui::theme::ActiveDtkTheme;
use dtk_gpui::widgets::search_edit;
use gpui_kit::{
    AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled, Task,
    Window, div, prelude::*, px,
};

use gpui_kit::component::input::{InputEvent, InputState};

use crate::{
    app::pages::{self, PageEvent, Services},
    i18n::tr,
    runtime::Tokio,
    services::{
        api::{TrackQuery, TrackResponse},
        library_api,
    },
    ui::{
        icons::IconName, strings, theme,
        track_list::{MenuHandler, PlayHandler, TrackColumns, TrackTable},
        widgets,
    },
};

pub struct SongsPage {
    services: Services,
    input: Entity<InputState>,
    tracks: Vec<TrackResponse>,
    query: String,
    title_descending: bool,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for SongsPage {}

impl SongsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>, services: Services) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(strings::find_in_songs()));
        cx.subscribe(&input, |page, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.query = input.read(cx).value().to_string();
                page.reload(cx);
            }
        })
        .detach();
        Self {
            services,
            input,
            tracks: Vec::new(),
            query: String::new(),
            title_descending: false,
            loading: false,
            loaded: false,
            error: None,
            generation: 0,
            task: None,
        }
    }

    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.loaded && !self.loading {
            self.reload(cx);
        }
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.loaded = false;
        self.reload(cx);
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

    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        self.query = query.into();
        self.reload(cx);
    }

    pub fn toggle_title_sort(&mut self, cx: &mut Context<Self>) {
        self.title_descending = !self.title_descending;
        self.sort_tracks();
        cx.notify();
    }

    pub fn summary_text(&self) -> String {
        let duration = self
            .tracks
            .iter()
            .filter_map(|track| track.duration_ms)
            .sum::<i64>();
        theme::format_summary(self.tracks.len(), duration)
    }

    fn sort_tracks(&mut self) {
        let descending = self.title_descending;
        self.tracks.sort_by(|a, b| {
            let left = a.title.as_deref().unwrap_or("").to_lowercase();
            let right = b.title.as_deref().unwrap_or("").to_lowercase();
            if descending {
                right.cmp(&left)
            } else {
                left.cmp(&right)
            }
        });
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let Ok(api) = library_api(cx) else {
            self.error = Some(tr("Library unavailable", "曲库不可用").to_owned());
            cx.notify();
            return;
        };
        let query = TrackQuery {
            q: (!self.query.trim().is_empty()).then(|| self.query.trim().to_owned()),
            ..Default::default()
        };
        self.loading = true;
        self.error = None;
        cx.notify();
        let request = Tokio::spawn(cx, async move { api.tracks(&query).await });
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
                        page.sort_tracks();
                        page.loaded = true;
                        page.error = None;
                    }
                    Ok(Err(error)) => page.error = Some(error.user_message()),
                    Err(error) => page.error = Some(error.to_string()),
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

impl Render for SongsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        let services = self.services.clone();
        let sort_icon = if self.title_descending {
            IconName::ArrowDownAZ
        } else {
            IconName::ArrowUpAZ
        };
        let hover = theme::hover_background(&p);

        let toolbar = div()
            .flex()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(widgets::page_title(&p, strings::songs()))
                    .child(widgets::page_subtitle(&p, self.summary_text())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().w(px(220.)).child(search_edit(&self.input, cx)))
                    .child(widgets::text_button(
                        "songs-import",
                        tr("Import", "导入"),
                        &p,
                        move |_, _, cx| {
                            let imports = services.imports.clone();
                            imports.update(cx, |imports, cx| imports.select_files(cx));
                        },
                    ))
                    .child(
                        div()
                            .id("songs-sort")
                            .size(px(32.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |button| button.bg(hover))
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.toggle_title_sort(cx);
                            }))
                            .child(crate::ui::icons::icon(
                                sort_icon,
                                16.,
                                theme::muted(&p),
                            )),
                    ),
            );

        let body = if self.loading && self.tracks.is_empty() {
            div()
                .py(px(48.))
                .flex()
                .justify_center()
                .text_color(theme::muted(&p))
                .child(tr("Loading songs…", "正在加载歌曲…"))
                .into_any_element()
        } else if let Some(error) = &self.error {
            widgets::empty_state(&p, IconName::TriangleAlert, error.clone()).into_any_element()
        } else if self.tracks.is_empty() {
            widgets::empty_state(&p, IconName::Music, strings::songs_empty()).into_any_element()
        } else {
            let table = TrackTable::new(
                &self.tracks,
                None,
                self.play_handler(),
                self.menu_handler(),
            )
            .columns(TrackColumns::compact())
            .render(&p)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::separator(&p));
            table.into_any_element()
        };

        div()
            .id("songs-scroll")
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
}
