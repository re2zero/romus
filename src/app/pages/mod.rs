//! Page routing and shared page services.

pub mod albums;
pub mod artists;
pub mod home;
pub mod liked;
pub mod online;
pub mod playlists;
pub mod search;
pub mod settings;
pub mod songs;

use std::{cell::RefCell, rc::Rc};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Pixels,
    Point, Render, ScrollHandle, SharedString, Styled, WeakEntity, Window, div, prelude::*, px,
};

use crate::{
    app::ThemeMode,
    domain::{Page, PlayList},
    i18n::tr,
    services::{api::TrackResponse, library_api},
    state::{ArtworkCache, ImportEvent, ImportManager, PlaybackController, PlaylistStore},
    ui::{cover, feedback, icons::IconName, menu, strings, theme, widgets},
};

/// Handles shared by every page.
#[derive(Clone)]
pub struct Services {
    pub playback: Entity<PlaybackController>,
    pub playlists: Entity<PlaylistStore>,
    pub imports: Entity<ImportManager>,
    /// Thumbnails for the track-table cover column.
    pub artwork: Entity<ArtworkCache>,
    nav: Rc<RefCell<Option<WeakEntity<PageHost>>>>,
}

impl Services {
    fn new(
        playback: Entity<PlaybackController>,
        playlists: Entity<PlaylistStore>,
        imports: Entity<ImportManager>,
        artwork: Entity<ArtworkCache>,
    ) -> Self {
        Self {
            playback,
            playlists,
            imports,
            artwork,
            nav: Rc::new(RefCell::new(None)),
        }
    }

    pub fn attach_navigation(&self, nav: WeakEntity<PageHost>) {
        *self.nav.borrow_mut() = Some(nav);
    }

    pub fn navigate(&self, page: Page, cx: &mut App) {
        let nav = self.nav.borrow().clone();
        if let Some(host) = nav.and_then(|nav| nav.upgrade()) {
            host.update(cx, |host, cx| host.navigate(page, cx));
        }
    }

    pub fn go_back(&self, cx: &mut App) {
        let nav = self.nav.borrow().clone();
        if let Some(host) = nav.and_then(|nav| nav.upgrade()) {
            host.update(cx, |host, cx| host.go_back(cx));
        }
    }

    pub fn request(&self, event: PageEvent, cx: &mut App) {
        let nav = self.nav.borrow().clone();
        if let Some(host) = nav.and_then(|nav| nav.upgrade()) {
            host.update(cx, |host, cx| host.forward(event, cx));
        }
    }
}

#[derive(Clone)]
pub enum PageEvent {
    Navigate(Page),
    LibraryChanged,
    CreatePlaylist,
    RenamePlaylist(String),
    DeletePlaylist(String),
    ThemeChanged(ThemeMode),
    PlayerThemeChanged(crate::services::config::PlayerTheme),
    PlayerAppearanceChanged,
    LanguageChanged,
    OnlinePreferencesChanged,
    LoginRequested,
    LogoutRequested,
}

pub struct PageHost {
    selected: Page,
    history: Vec<Page>,
    pub services: Services,
    home: Entity<home::HomePage>,
    songs: Entity<songs::SongsPage>,
    albums: Entity<albums::AlbumsPage>,
    artists: Entity<artists::ArtistsPage>,
    liked: Entity<liked::LikedPage>,
    playlists_page: Entity<playlists::PlaylistsPage>,
    search: Entity<search::SearchPage>,
    settings: Entity<settings::SettingsPage>,
    online: Entity<online::OnlinePage>,
    playing: bool,
    lyrics_scroll: ScrollHandle,
    last_lyrics_index: Option<usize>,
}

impl EventEmitter<PageEvent> for PageHost {}

impl PageHost {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        playback: Entity<PlaybackController>,
        playlists: Entity<PlaylistStore>,
        imports: Entity<ImportManager>,
    ) -> Self {
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        let artwork = cx.new(|_| ArtworkCache::default());
        let services = Services::new(playback, playlists.clone(), imports.clone(), artwork);
        let home_services = services.clone();
        let home = cx.new(|cx| home::HomePage::new(cx, home_services));
        let songs_services = services.clone();
        let songs = cx.new(|cx| songs::SongsPage::new(window, cx, songs_services));
        let albums_services = services.clone();
        let albums = cx.new(|cx| albums::AlbumsPage::new(window, cx, albums_services));
        let artists_services = services.clone();
        let artists = cx.new(|cx| artists::ArtistsPage::new(window, cx, artists_services));
        let liked_services = services.clone();
        let liked = cx.new(|cx| liked::LikedPage::new(window, cx, liked_services));
        let playlists_services = services.clone();
        let playlists_page =
            cx.new(|cx| playlists::PlaylistsPage::new(window, cx, playlists_services));
        let search_services = services.clone();
        let search = cx.new(|cx| search::SearchPage::new(cx, search_services));
        let settings_services = services.clone();
        let settings = cx.new(|cx| settings::SettingsPage::new(cx, settings_services));
        let online_services = services.clone();
        let online = cx.new(|cx| online::OnlinePage::new(window, cx, online_services));

        cx.subscribe(&home, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&songs, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&albums, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&artists, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&liked, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&playlists_page, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&search, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&settings, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&online, |host, _, event: &PageEvent, cx| {
            host.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&imports, |host, _, event: &ImportEvent, cx| {
            if matches!(event, ImportEvent::LibraryChanged) {
                host.refresh_library(cx);
            }
        })
        .detach();

        let host = Self {
            selected: Page::Home,
            history: Vec::new(),
            services,
            home,
            songs,
            albums,
            artists,
            liked,
            playlists_page,
            search,
            settings,
            online,
            playing: false,
            lyrics_scroll: ScrollHandle::new(),
            last_lyrics_index: None,
        };
        host.home.update(cx, |page, cx| page.ensure_loaded(cx));
        host
    }

    /// Called by the shell once the page host entity exists.
    pub fn attach_navigation(&mut self, nav: WeakEntity<Self>) {
        self.services.attach_navigation(nav);
    }

    pub fn selected_page(&self) -> &Page {
        &self.selected
    }

    pub fn is_playing_visible(&self) -> bool {
        self.playing
    }

    pub fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        self.playing = !self.playing;
        cx.notify();
    }

    pub fn show_playing(&mut self, show: bool, cx: &mut Context<Self>) {
        if self.playing != show {
            self.playing = show;
            cx.notify();
        }
    }

    pub fn select_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.selected = page.clone();
        self.playing = false;
        self.ensure_page(page, cx);
        cx.notify();
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if page != self.selected {
            self.history.push(self.selected.clone());
            if self.history.len() > 64 {
                self.history.remove(0);
            }
        }
        self.selected = page.clone();
        self.playing = false;
        self.ensure_page(page, cx);
        cx.emit(PageEvent::Navigate(self.selected.clone()));
        cx.notify();
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        self.playing = false;
        let Some(previous) = self.history.pop() else {
            // Nothing to pop (e.g. a page opened before any navigation):
            // fall back to Home so the control is never a dead end.
            if self.selected != Page::Home {
                self.selected = Page::Home;
                self.ensure_page(Page::Home, cx);
                cx.emit(PageEvent::Navigate(Page::Home));
            }
            cx.notify();
            return;
        };
        self.selected = previous.clone();
        self.ensure_page(previous, cx);
        cx.emit(PageEvent::Navigate(self.selected.clone()));
        cx.notify();
    }

    fn ensure_page(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::Home | Page::RecentlyAdded => {
                self.home.update(cx, |page, cx| page.ensure_loaded(cx))
            }
            Page::Songs => self.songs.update(cx, |page, cx| page.ensure_loaded(cx)),
            Page::Albums => self.albums.update(cx, |page, cx| {
                page.show_grid(cx);
                page.ensure_loaded(cx);
            }),
            Page::Album(id) => self
                .albums
                .update(cx, |page, cx| page.show_album(id.to_string(), cx)),
            Page::Artists => self.artists.update(cx, |page, cx| {
                page.show_list(cx);
                page.ensure_loaded(cx);
            }),
            Page::Artist(id) => self
                .artists
                .update(cx, |page, cx| page.show_artist(id.to_string(), cx)),
            Page::PlayLists(PlayList::Like) => self.liked.update(cx, |page, cx| {
                page.refresh(cx);
            }),
            Page::PlayLists(PlayList::All) => self.playlists_page.update(cx, |page, cx| {
                page.show_all(cx);
            }),
            Page::PlayLists(PlayList::Custom(id)) => self
                .playlists_page
                .update(cx, |page, cx| page.show_playlist(id.to_string(), cx)),
            Page::Online => self.online.update(cx, |page, cx| page.show_discover(cx)),
            Page::OnlinePlaylist(id) => {
                if let Ok(id) = id.parse::<i64>() {
                    self.online
                        .update(cx, |page, cx| page.show_playlist(id, cx));
                }
            }
            Page::OnlineSaved => self.online.update(cx, |page, cx| page.show_saved(cx)),
            Page::OnlineLiked => self.online.update(cx, |page, cx| page.show_liked(cx)),
            _ => {}
        }
    }

    pub fn refresh_library(&mut self, cx: &mut Context<Self>) {
        self.services
            .playlists
            .update(cx, |store, cx| store.refresh(cx));
        match self.selected {
            Page::Home | Page::RecentlyAdded => self.home.update(cx, |page, cx| page.refresh(cx)),
            Page::Songs => self.songs.update(cx, |page, cx| page.refresh(cx)),
            Page::Albums | Page::Album(_) => self.albums.update(cx, |page, cx| page.refresh(cx)),
            Page::Artists | Page::Artist(_) => self.artists.update(cx, |page, cx| page.refresh(cx)),
            Page::PlayLists(_) => {
                self.liked.update(cx, |page, cx| page.refresh(cx));
                self.playlists_page.update(cx, |page, cx| page.refresh(cx));
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn refresh_online(&mut self, cx: &mut Context<Self>) {
        self.online.update(cx, |page, cx| page.refresh_current(cx));
        cx.notify();
    }

    pub fn signed_in(&mut self, cx: &mut Context<Self>) {
        self.home.update(cx, |page, cx| {
            page.reset(cx);
            page.ensure_loaded(cx);
        });
        self.songs.update(cx, |page, cx| {
            page.reset(cx);
            page.ensure_loaded(cx);
        });
        self.albums.update(cx, |page, cx| {
            page.reset(cx);
            page.ensure_loaded(cx);
        });
        self.artists.update(cx, |page, cx| {
            page.reset(cx);
            page.ensure_loaded(cx);
        });
        self.liked.update(cx, |page, cx| {
            page.reset(cx);
            page.ensure_loaded(cx);
        });
        self.online.update(cx, |page, cx| page.signed_in(cx));
        self.services
            .playlists
            .update(cx, |store, cx| store.reload(cx));
    }

    pub fn signed_out(&mut self, cx: &mut Context<Self>) {
        self.home.update(cx, |page, cx| page.reset(cx));
        self.songs.update(cx, |page, cx| page.reset(cx));
        self.albums.update(cx, |page, cx| page.reset(cx));
        self.artists.update(cx, |page, cx| page.reset(cx));
        self.liked.update(cx, |page, cx| page.reset(cx));
        self.playlists_page.update(cx, |page, cx| page.reset(cx));
        self.online.update(cx, |page, cx| page.signed_out(cx));
    }

    pub fn set_search_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into();
        self.search
            .update(cx, |page, cx| page.set_query(query.clone(), cx));
        if !query.trim().is_empty() && self.selected != Page::Search {
            self.navigate(Page::Search, cx);
        } else if self.selected == Page::Search {
            cx.notify();
        }
    }

    /// Runs the search immediately, even when the query text did not change.
    pub fn submit_search(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into();
        if query.trim().is_empty() {
            self.set_search_query(query, cx);
            return;
        }
        self.search
            .update(cx, |page, cx| page.search_now(query, cx));
        if self.selected != Page::Search {
            self.navigate(Page::Search, cx);
        } else {
            self.playing = false;
            cx.notify();
        }
    }

    fn on_page_event(&mut self, event: PageEvent, cx: &mut Context<Self>) {
        match event {
            PageEvent::Navigate(page) => self.navigate(page, cx),
            PageEvent::LibraryChanged => {
                self.refresh_library(cx);
                cx.emit(PageEvent::LibraryChanged);
            }
            other => self.forward(other, cx),
        }
    }

    pub fn forward(&mut self, event: PageEvent, cx: &mut Context<Self>) {
        cx.emit(event);
        cx.notify();
    }
}

impl Render for PageHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        if self.playing {
            return self.render_now_playing(window, &p, cx).into_any_element();
        }
        match self.selected.clone() {
            Page::Home | Page::RecentlyAdded => self.home.clone().into_any_element(),
            Page::Songs => self.songs.clone().into_any_element(),
            Page::Albums | Page::Album(_) => self.albums.clone().into_any_element(),
            Page::Artists | Page::Artist(_) => self.artists.clone().into_any_element(),
            Page::PlayLists(PlayList::All) => self.playlists_page.clone().into_any_element(),
            Page::PlayLists(PlayList::Like) => self.liked.clone().into_any_element(),
            Page::PlayLists(_) => self.playlists_page.clone().into_any_element(),
            Page::Search => self.search.clone().into_any_element(),
            Page::Settings => self.settings.clone().into_any_element(),
            Page::Online | Page::OnlinePlaylist(_) | Page::OnlineSaved | Page::OnlineLiked => {
                self.online.clone().into_any_element()
            }
        }
    }
}

impl PageHost {
    fn render_now_playing(
        &mut self,
        window: &Window,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bounds = window.bounds().size;
        let compact = bounds.width.as_f32() < 1100. || bounds.height.as_f32() < 720.;
        let show_lyrics = bounds.width.as_f32() >= 1000.;
        let cover_size = if compact { 180. } else { 300. };
        let info_width = if compact { 280. } else { 340. };
        let column_gap = if compact { 24. } else { 36. };
        let snapshot = self.services.playback.read(cx).snapshot.clone();
        let playback = self.services.playback.clone();
        let queue = self.services.playback.read(cx).queue.clone();
        let current = queue.current().cloned();
        let duration = snapshot.timeline.duration();
        let position = snapshot.timeline.position();
        let playing = snapshot.is_playing();
        let lyrics = snapshot.track.lyrics.clone();
        let active = lyrics.active_index(position);
        if active != self.last_lyrics_index {
            self.last_lyrics_index = active;
            if let Some(index) = active {
                self.lyrics_scroll.scroll_to_item(index);
            }
        }

        let artwork = snapshot
            .track
            .artwork
            .as_ref()
            .map(|artwork| artwork.image.clone());
        let title: SharedString = snapshot.track.title.clone();
        let artist: SharedString = snapshot.track.artist.clone();
        let album: Option<SharedString> = snapshot.track.album.clone();
        let liked = current.as_ref().is_some_and(|track| track.favorite);
        let trial = snapshot.trial;
        let like_button = {
            let playback = playback.clone();
            let current = current.clone();
            let accent = theme::accent(p);
            let muted = theme::muted(p);
            let hover = theme::hover_background(p);
            div()
                .id("now-playing-like")
                .size(px(if compact { 30. } else { 34. }))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |button| button.bg(hover))
                .on_click(
                    move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                        let Some(track) = current.clone() else {
                            return;
                        };
                        let favorite = track.favorite;
                        let id = track.id.clone();
                        let Ok(api) = crate::services::library_api(cx) else {
                            return;
                        };
                        let task = crate::runtime::Tokio::spawn(cx, async move {
                            if favorite {
                                api.unfavorite(&id).await
                            } else {
                                api.favorite(&id).await
                            }
                        });
                        task.detach();
                        playback.update(cx, |playback, cx| {
                            if let Some(mut track) = playback.queue.current().cloned() {
                                track.favorite = !favorite;
                                playback.update_current_track(track, cx);
                            }
                        });
                    },
                )
                .child(crate::ui::icons::icon(
                    IconName::Heart,
                    18.,
                    if liked { accent } else { muted },
                ))
        };

        let action_button = |id: &'static str,
                             icon: IconName,
                             action: Rc<dyn Fn(&mut App)>,
                             p: &dtk_gpui::theme::Palette|
         -> AnyElement {
            let hover = theme::hover_background(p);
            div()
                .id(id)
                .size(px(if compact { 34. } else { 38. }))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |button| button.bg(hover))
                .on_click(move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| action(cx))
                .child(crate::ui::icons::icon(icon, 18., theme::text(p)))
                .into_any_element()
        };

        let prev = {
            let playback = playback.clone();
            action_button(
                "now-playing-prev",
                IconName::SkipBack,
                Rc::new(move |cx| {
                    playback.update(cx, |playback, cx| playback.skip_previous(cx));
                }),
                p,
            )
        };
        let next = {
            let playback = playback.clone();
            action_button(
                "now-playing-next",
                IconName::SkipForward,
                Rc::new(move |cx| {
                    playback.update(cx, |playback, cx| playback.skip_next(cx));
                }),
                p,
            )
        };
        let shuffle = {
            let playback = playback.clone();
            action_button(
                "now-playing-shuffle",
                IconName::Shuffle,
                Rc::new(move |cx| {
                    playback.update(cx, |playback, cx| playback.toggle_shuffle(cx));
                }),
                p,
            )
        };
        let repeat = {
            let playback = playback.clone();
            action_button(
                "now-playing-repeat",
                IconName::Repeat,
                Rc::new(move |cx| {
                    playback.update(cx, |playback, cx| playback.cycle_repeat(cx));
                }),
                p,
            )
        };
        let toggle = {
            let playback = playback.clone();
            widgets::transport_button(
                "now-playing-toggle",
                if playing {
                    IconName::Pause
                } else {
                    IconName::Play
                },
                if compact { 46. } else { 54. },
                p,
                move |_, _, cx| {
                    playback.update(cx, |playback, cx| playback.toggle_playback(cx));
                },
            )
            .into_any_element()
        };

        let progress = div()
            .flex()
            .items_center()
            .gap(px(if compact { 6. } else { 10. }))
            .w_full()
            .child(
                div()
                    .text_size(px(if compact { 10. } else { 11. }))
                    .text_color(theme::muted(p))
                    .child(theme::format_duration(position)),
            )
            .child(
                div()
                    .flex_1()
                    .h(px(if compact { 3. } else { 4. }))
                    .rounded_full()
                    .bg(theme::overlay(p, 0.14))
                    .child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(gpui_kit::relative(
                                duration
                                    .filter(|duration| !duration.is_zero())
                                    .map(|duration| {
                                        (position.as_secs_f32() / duration.as_secs_f32())
                                            .clamp(0., 1.)
                                    })
                                    .unwrap_or(0.),
                            ))
                            .bg(theme::accent(p)),
                    ),
            )
            .child(
                div()
                    .text_size(px(if compact { 10. } else { 11. }))
                    .text_color(theme::muted(p))
                    .child(theme::format_duration(duration.unwrap_or_default())),
            );

        let info = div()
            .w(px(info_width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(if compact { 8. } else { 14. }))
            .child(cover::cover(
                artwork.as_ref(),
                cover_size,
                if compact { 10. } else { 12. },
                p,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(if compact { 20. } else { 22. }))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(theme::title(p))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(if compact { 13. } else { 14. }))
                                    .text_color(theme::text(p))
                                    .child(artist),
                            )
                            .when_some(album, |column, album| {
                                column.child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.))
                                        .text_color(theme::muted(p))
                                        .child(album),
                                )
                            })
                            .when(trial, |column| {
                                column.child(
                                    div().pt(px(4.)).child(widgets::badge(strings::trial(), p)),
                                )
                            }),
                    )
                    .child(like_button),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(if compact { 8. } else { 14. }))
                    .child(shuffle)
                    .child(prev)
                    .child(toggle)
                    .child(next)
                    .child(repeat),
            )
            .child(progress);

        let lines = lyrics
            .lines
            .iter()
            .enumerate()
            .map(|(index, line)| {
                let selected = active == Some(index);
                let text = line.text.clone();
                let translation = line.translation.clone();
                let start = line.start;
                let playback = playback.clone();
                div()
                    .id(("now-lyric", index))
                    .px(px(if compact { 6. } else { 10. }))
                    .py(px(if compact { 4. } else { 7. }))
                    .rounded(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .when(selected, |row| row.bg(theme::overlay(p, 0.07)))
                    .when_some(start, |row, start| {
                        row.cursor_pointer().on_click(
                            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                                playback.update(cx, |playback, cx| playback.seek_to(start, cx));
                            },
                        )
                    })
                    .child(
                        div()
                            .text_size(px(if selected {
                                if compact { 16. } else { 18. }
                            } else if compact {
                                13.
                            } else {
                                15.
                            }))
                            .text_color(if selected {
                                theme::accent(p)
                            } else {
                                theme::muted(p)
                            })
                            .child(text),
                    )
                    .when_some(translation, |row, translation| {
                        row.child(
                            div()
                                .text_size(px(if compact { 11. } else { 12. }))
                                .text_color(theme::muted(p))
                                .child(translation),
                        )
                    })
                    .into_any_element()
            })
            .collect::<Vec<_>>();

        let lyrics_body: AnyElement = if lines.is_empty() {
            widgets::empty_state(
                p,
                IconName::MicVocal,
                tr("No lyrics for this track", "当前歌曲没有歌词"),
            )
            .into_any_element()
        } else {
            div()
                .id("now-lyrics")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.lyrics_scroll)
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(lines)
                .into_any_element()
        };

        let lyrics_column = div()
            .flex_1()
            .min_w(px(200.))
            .max_w(px(460.))
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(if compact { 6. } else { 10. }))
            .child(widgets::section_title(p, tr("Lyrics", "歌词")))
            .child(lyrics_body);

        let header = div().flex().items_center().justify_between().child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id("now-playing-back")
                        .size(px(32.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover({
                            let hover = theme::hover_background(p);
                            move |button| button.bg(hover)
                        })
                        .on_click(cx.listener(|host, _, _, cx| host.go_back(cx)))
                        .child(crate::ui::icons::icon(
                            IconName::ArrowLeft,
                            18.,
                            theme::text(p),
                        )),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::muted(p))
                        .child(tr("Now playing", "正在播放")),
                ),
        );

        div()
            .id("now-playing-page")
            .size_full()
            .p(px(if compact { 16. } else { theme::PAGE_PAD }))
            .flex()
            .flex_col()
            .gap(px(if compact { 10. } else { 18. }))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_start()
                    .justify_center()
                    .gap(px(column_gap))
                    .child(info)
                    .when(show_lyrics, |body| body.child(lyrics_column)),
            )
            .into_any_element()
    }
}

/// Builds the standard track context menu used across pages.
pub fn track_menu(
    track: &TrackResponse,
    position: Point<Pixels>,
    services: &Services,
    cx: &mut App,
) {
    track_menu_with(track, position, services, Vec::new(), cx);
}

/// Like [`track_menu`], with page-specific entries appended at the end.
pub fn track_menu_with(
    track: &TrackResponse,
    position: Point<Pixels>,
    services: &Services,
    extra: Vec<menu::MenuItem>,
    cx: &mut App,
) {
    if let Some(info) = track.online.clone() {
        online_track_menu(track, &info, position, services, extra, cx);
        return;
    }
    let playback = services.playback.clone();
    let playback_for_next = services.playback.clone();
    let playback_for_enqueue = services.playback.clone();
    let play_track = track.clone();
    let next_track = track.clone();
    let queue_track = track.clone();
    let like_track = track.clone();
    let album_target = track
        .album_id
        .clone()
        .map(|id| Page::Album(SharedString::from(id)));
    let artist_target = track
        .artist_id
        .clone()
        .map(|id| Page::Artist(SharedString::from(id)));
    let services_owned = services.clone();
    let services_for_album = services_owned.clone();
    let services_for_artist = services_owned.clone();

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
            .on_select(move |_, cx| {
                let playback = playback_for_next.clone();
                playback.update(cx, |playback, cx| {
                    playback.play_next(next_track.clone(), cx)
                });
            }),
        menu::MenuItem::new(tr("Add to queue", "添加到播放队列"))
            .icon(IconName::ListPlus)
            .on_select(move |_, cx| {
                let playback = playback_for_enqueue.clone();
                playback.update(cx, |playback, cx| playback.enqueue(queue_track.clone(), cx));
            }),
    ];

    let favorite = track.favorite;
    items.push(
        menu::MenuItem::new(if favorite {
            tr("Remove from favorites", "取消喜欢")
        } else {
            tr("Add to favorites", "喜欢")
        })
        .icon(IconName::Heart)
        .on_select(move |_, cx| {
            let id = like_track.id.clone();
            let Ok(api) = library_api(cx) else {
                return;
            };
            let task = crate::runtime::Tokio::spawn(cx, async move {
                if favorite {
                    api.unfavorite(&id).await
                } else {
                    api.favorite(&id).await
                }
            });
            task.detach();
            feedback::success(
                if favorite {
                    tr("Removed from favorites", "已取消喜欢")
                } else {
                    tr("Added to favorites", "已喜欢")
                },
                cx,
            );
        }),
    );

    if let Some(page) = album_target {
        items.push(
            menu::MenuItem::new(tr("Go to album", "查看专辑"))
                .icon(IconName::DiscAlbum)
                .separator_before()
                .on_select(move |_, cx| {
                    services_for_album.navigate(page.clone(), cx);
                }),
        );
    }
    if let Some(page) = artist_target {
        items.push(
            menu::MenuItem::new(tr("Go to artist", "查看艺术家"))
                .icon(IconName::MicVocal)
                .on_select(move |_, cx| {
                    services_for_artist.navigate(page.clone(), cx);
                }),
        );
    }

    items.extend(extra.into_iter().map(|item| item.separator_before()));
    menu::open(position, items, cx);
}

/// Context menu for a row that streams from NetEase: likes are stored on the
/// online account rather than in the local library.
fn online_track_menu(
    track: &TrackResponse,
    info: &crate::services::api::OnlineTrackInfo,
    position: Point<Pixels>,
    services: &Services,
    extra: Vec<menu::MenuItem>,
    cx: &mut App,
) {
    let playback = services.playback.clone();
    let play_track = track.clone();
    let next_track = track.clone();
    let queue_track = track.clone();
    let song_id = info.song_id;
    let liked = crate::services::online::shared().is_liked(song_id);
    let like_track = track.clone();
    let like_playback = services.playback.clone();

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
                    playback.update(cx, |playback, cx| playback.enqueue(queue_track.clone(), cx));
                }
            }),
        menu::MenuItem::new(if liked {
            tr("Remove from favorites", "取消喜欢")
        } else {
            tr("Add to favorites", "喜欢")
        })
        .icon(IconName::Heart)
        .separator_before()
        .on_select(move |_, cx| {
            let service = crate::services::online::shared();
            let playback = like_playback.clone();
            let track = like_track.clone();
            let task = cx.spawn(async move |cx: &mut gpui_kit::AsyncApp| {
                match service.like(song_id, !liked).await {
                    Ok(()) => {
                        playback.update(cx, |playback, cx| {
                            if let Some(mut current) = playback.queue.current().cloned()
                                && current.id == track.id
                            {
                                current.favorite = !liked;
                                playback.update_current_track(current, cx);
                            }
                        });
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
                        cx.update(|cx| feedback::error(error.user_message(), cx));
                    }
                }
            });
            task.detach();
        }),
    ];

    items.extend(extra.into_iter().map(|item| item.separator_before()));
    menu::open(position, items, cx);
}

/// Helper for page headers with an accent "play all" action.
pub fn play_all(
    services: &Services,
    tracks: &[TrackResponse],
    shuffle: bool,
    origin: Option<crate::state::QueueOrigin>,
    cx: &mut App,
) {
    let tracks = tracks.to_vec();
    services.playback.update(cx, |playback, cx| {
        playback.play_from(tracks, 0, shuffle, origin, cx)
    });
}
