//! Home: recently added albums, recent tracks and favorites.

use std::{collections::HashMap, rc::Rc, sync::Arc};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    Context, EventEmitter, Image, IntoElement, ParentElement, Render,
    SharedString, Styled, Task, Window, div, prelude::*, px,
};

use crate::{
    app::pages::{self, PageEvent, Services},
    domain::Page,
    i18n::tr,
    runtime::Tokio,
    services::{
        api::{AlbumResponse, BrowseQuery, PageQuery, TrackQuery, TrackResponse},
        library_api,
    },
    ui::{
        cover,
        icons::IconName,
        strings,
        theme,
        track_list::{MenuHandler, PlayHandler, TrackColumns, TrackTable},
        widgets,
    },
};

pub struct HomePage {
    services: Services,
    albums: Vec<AlbumResponse>,
    recent: Vec<TrackResponse>,
    favorites: Vec<TrackResponse>,
    covers: HashMap<String, Arc<Image>>,
    loading: bool,
    loaded: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
    cover_task: Option<Task<()>>,
}

impl EventEmitter<PageEvent> for HomePage {}

impl HomePage {
    pub fn new(_cx: &mut Context<Self>, services: Services) -> Self {
        Self {
            services,
            albums: Vec::new(),
            recent: Vec::new(),
            favorites: Vec::new(),
            covers: HashMap::new(),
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
        self.albums.clear();
        self.recent.clear();
        self.favorites.clear();
        self.covers.clear();
        self.cover_task = None;
        self.error = None;
        self.load(cx);
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.albums.clear();
        self.recent.clear();
        self.favorites.clear();
        self.covers.clear();
        self.loading = false;
        self.loaded = false;
        self.error = None;
        self.task = None;
        self.cover_task = None;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let api = match library_api(cx) {
            Ok(api) => api,
            Err(error) => {
                self.error = Some(error.user_message());
                cx.notify();
                return;
            }
        };
        let request_api = api.clone();
        self.loading = true;
        self.error = None;
        cx.notify();
        let request = Tokio::spawn(cx, async move {
            let albums = request_api
                .albums(&BrowseQuery {
                    limit: Some(8),
                    ..Default::default()
                })
                .await?;
            let recent = request_api
                .tracks(&TrackQuery {
                    limit: Some(12),
                    ..Default::default()
                })
                .await?;
            let favorites = request_api
                .favorites(&PageQuery {
                    limit: Some(10),
                    ..Default::default()
                })
                .await?;
            Ok::<_, crate::services::api::ApiError>((albums, recent, favorites))
        });
        let generation = self.generation;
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
                    Ok(Ok((albums, recent, favorites))) => {
                        page.albums = albums.items;
                        page.recent = recent.items;
                        page.favorites = favorites.items;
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

impl Render for HomePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        if self.loading && !self.loaded {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::muted(&p))
                .child(tr("Loading your library…", "正在加载曲库…"))
                .into_any_element();
        }
        if let Some(error) = &self.error
            && !self.loaded
        {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme::muted(&p))
                .child(error.clone())
                .into_any_element();
        }

        let mut content = div()
            .w_full()
            .p(px(theme::PAGE_PAD))
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(self.header(&p, cx));

        content = content.child(self.albums_section(&p));
        content = content.child(self.recent_section(&p));
        content = content.child(self.favorites_section(&p));

        div()
            .id("home-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(content)
            .into_any_element()
    }
}

impl HomePage {
    fn header(&self, p: &dtk_gpui::theme::Palette, _cx: &mut Context<Self>) -> impl IntoElement {
        let services = self.services.clone();
        div()
            .flex()
            .items_end()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(widgets::page_title(p, tr("Home", "首页")))
                    .child(widgets::page_subtitle(
                        p,
                        tr("Pick up where you left off", "重拾你的音乐收藏"),
                    )),
            )
            .child(
                widgets::text_button(
                    "home-import",
                    tr("Import music", "导入音乐"),
                    p,
                    move |_, _, cx| {
                        let imports = services.imports.clone();
                        imports.update(cx, |imports, cx| imports.select_files(cx));
                    },
                )
            )
    }

    fn section_header(
        &self,
        p: &dtk_gpui::theme::Palette,
        title: &'static str,
        page: Option<Page>,
    ) -> impl IntoElement {
        let services = self.services.clone();
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(widgets::section_title(p, title))
            .when_some(page, |row, page| {
                row.child(
                    widgets::text_button("show-all", tr("View all", "查看全部"), p, move |_, _, cx| {
                        services.navigate(page.clone(), cx);
                    })
                    .text_size(px(12.)),
                )
            })
    }

    fn albums_section(&self, p: &dtk_gpui::theme::Palette) -> impl IntoElement {
        let services = self.services.clone();
        let cards = self
            .albums
            .iter()
            .enumerate()
            .map(|(index, album)| {
                let services = services.clone();
                let id = album.id.clone();
                let name: SharedString = album.name.clone().into();
                let artist: SharedString = album.album_artist_name.clone().into();
                let image = self.covers.get(&album.id).cloned();
                let hover = theme::hover_background(p);
                div()
                    .id(("home-album", index))
                    .w(px(150.))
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
                    .child(cover::cover(image.as_ref(), 138., 6., p))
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
        let empty = self.albums.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(self.section_header(p, tr("Recently added", "最近添加"), Some(Page::Albums)))
            .when(empty, |section| {
                section.child(widgets::empty_state(
                    p,
                    IconName::DiscAlbum,
                    tr("No albums yet", "还没有专辑"),
                ))
            })
            .when(!empty, |section| {
                section.child(div().flex().flex_wrap().gap(px(14.)).children(cards))
            })
    }

    fn recent_section(&self, p: &dtk_gpui::theme::Palette) -> impl IntoElement {
        let empty = self.recent.is_empty();
        let tracks = self.recent.clone();
        let table = TrackTable::new(
            &self.recent,
            None,
            self.play_handler(tracks),
            self.menu_handler(),
        )
        .columns(TrackColumns::compact())
        .render(p)
        .rounded(px(8.))
        .border_1()
        .border_color(theme::separator(p));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(self.section_header(
                p,
                tr("Recently played", "最近播放"),
                Some(Page::Songs),
            ))
            .when(empty, |section| {
                section.child(widgets::empty_state(
                    p,
                    IconName::Music,
                    tr("Nothing played yet", "还没有播放记录"),
                ))
            })
            .when(!empty, |section| section.child(table))
    }

    fn favorites_section(&self, p: &dtk_gpui::theme::Palette) -> impl IntoElement {
        let empty = self.favorites.is_empty();
        let tracks = self.favorites.clone();
        let table = TrackTable::new(
            &self.favorites,
            None,
            self.play_handler(tracks),
            self.menu_handler(),
        )
        .columns(TrackColumns::compact())
        .render(p)
        .rounded(px(8.))
        .border_1()
        .border_color(theme::separator(p));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(self.section_header(
                p,
                tr("Favorites", "我喜欢的音乐"),
                Some(Page::PlayLists(crate::domain::PlayList::Like)),
            ))
            .when(empty, |section| {
                section.child(widgets::empty_state(
                    p,
                    IconName::Heart,
                    strings::liked_empty(),
                ))
            })
            .when(!empty, |section| section.child(table))
    }
}
