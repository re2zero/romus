//! Search across the local library (tracks, albums, artists).

use std::rc::Rc;

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    AnyElement, Context, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Task, Window, div, prelude::*, px,
};

use crate::{
    app::pages::{self, PageEvent, Services},
    domain::Page,
    i18n::tr,
    runtime::Tokio,
    services::{
        api::{AlbumResponse, ArtistResponse, BrowseQuery, TrackQuery, TrackResponse},
        library_api,
    },
    state::QueueOrigin,
    ui::{
        icons::IconName,
        strings,
        theme,
        track_list::{MenuHandler, PlayHandler, TrackTable},
        widgets,
    },
};

pub struct SearchPage {
    services: Services,
    query: String,
    tracks: Vec<TrackResponse>,
    albums: Vec<AlbumResponse>,
    artists: Vec<ArtistResponse>,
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
        self.load(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Ok(api) = library_api(cx) else {
            self.error = Some(tr("Library unavailable", "曲库不可用").to_owned());
            cx.notify();
            return;
        };
        let query = self.query.trim().to_owned();
        if query.is_empty() {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.loading = true;
        self.error = None;
        cx.notify();
        let request = Tokio::spawn(cx, async move {
            let tracks = api
                .tracks(&TrackQuery {
                    q: Some(query.clone()),
                    limit: Some(100),
                    ..Default::default()
                })
                .await?;
            let albums = api
                .albums(&BrowseQuery {
                    q: Some(query.clone()),
                    limit: Some(30),
                    ..Default::default()
                })
                .await?;
            let artists = api
                .artists(&BrowseQuery {
                    q: Some(query),
                    limit: Some(30),
                    ..Default::default()
                })
                .await?;
            Ok::<_, crate::services::api::ApiError>((tracks, albums, artists))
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
                match result {
                    Ok(Ok((tracks, albums, artists))) => {
                        page.tracks = tracks.items;
                        page.albums = albums.items;
                        page.artists = artists.items;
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
                        id: "search".to_owned(),
                        name: strings::search().to_owned(),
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
                    tr("Search your library", "搜索你的曲库").to_owned()
                } else {
                    format!("{}", query)
                },
            ));

        let content: AnyElement = if query.is_empty() {
            widgets::empty_state(&p, IconName::Search, tr(
                "Type in the search box to find songs, albums and artists",
                "在搜索框中输入以查找歌曲、专辑和艺术家",
            ))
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
        } else if self.tracks.is_empty() && self.albums.is_empty() && self.artists.is_empty() {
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
                                services.navigate(
                                    Page::Artist(SharedString::from(id.clone())),
                                    cx,
                                );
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
                                services.navigate(
                                    Page::Album(SharedString::from(id.clone())),
                                    cx,
                                );
                            })
                            .child(crate::ui::cover::placeholder(138., 6., &p))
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
                    self.play_handler(),
                    self.menu_handler(),
                )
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
