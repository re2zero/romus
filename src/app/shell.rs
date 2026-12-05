//! Main window layout: DTK title bar, sidebar, page area, player bar.

use std::{cell::Cell, collections::HashSet, rc::Rc, time::Duration};

use dtk_gpui::theme::{ActiveDtkTheme, DtkTheme, DtkThemeFontExt};
use dtk_gpui::widgets::{
    self as dtk_widgets, AboutDialog, Slider as DtkSlider, Titlebar, TitlebarMenuItem,
    default_window_buttons, measure_text_width, menu_width_for_items_for, titlebar_height_for,
    titlebar_right_width, titlebar_sidebar_strip_color, window_button_size_for,
    window_is_screen_filled,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::SliderState;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AnyWindowHandle, App, AppContext, Bounds, Context,
    Entity, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Render, Rgba, SharedString, Stateful, Styled, Task, Window, WindowBounds, div,
    prelude::*, px,
};

use crate::{
    app::{
        ThemeMode,
        pages::{PageEvent, PageHost},
        player_area::PlayerArea,
    },
    domain::Page,
    i18n::tr,
    runtime::Tokio,
    services::{
        api::{PlaylistResponse, PlaylistWriteRequest},
        online::{self, QrStatus},
        playlists_api,
    },
    state::{ImportManager, PlaybackController, PlaylistStore},
    ui::{feedback, icons::IconName, lyrics_panel, menu, queue_panel, strings, theme, widgets},
};

const ACTION_LIGHT: usize = 10;
const ACTION_DARK: usize = 11;
const ACTION_SYSTEM: usize = 12;
const ACTION_SETTINGS: usize = 20;
const ACTION_ABOUT: usize = 21;
const ACTION_QUIT: usize = 22;
const SUBMENU_THEME: usize = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    None,
    Queue,
    Lyrics,
}

pub struct Shell {
    pub playback: Entity<PlaybackController>,
    pub content: Entity<PageHost>,
    pub playlists: Entity<PlaylistStore>,
    pub imports: Entity<ImportManager>,
    pub theme_mode: ThemeMode,
    player_area: Entity<PlayerArea>,
    sidebar_visible: bool,
    panel: Panel,
    menu_open: bool,
    menu_submenu: Option<usize>,
    search: Entity<InputState>,
    progress: Entity<SliderState>,
    volume: Entity<SliderState>,
    volume_open: bool,
    volume_sync: f32,
    progress_sync: f32,
    seek_task: Option<Task<()>>,
    /// Bottom player height, adjustable by dragging the top edge.
    player_height: f32,
    player_resize: Option<(f32, f32)>,
    /// Persistent animation clock for the classic L/R meters.
    classic_vu_clock: Rc<Cell<f32>>,
    mini_window: Option<AnyWindowHandle>,
    main_bounds: WindowBounds,
    windowed_bounds: Bounds<Pixels>,
    bounds_save_task: Option<Task<()>>,
    about_open: bool,
    name_dialog: Option<NameDialogKind>,
    name_input: Option<Entity<InputState>>,
    name_dialog_fresh: bool,
    confirm: Option<ConfirmDialog>,
    last_playback_error: Option<SharedString>,
    login_open: bool,
    login_key: Option<String>,
    login_status: Option<QrStatus>,
    login_task: Option<Task<()>>,
}

#[derive(Clone)]
enum NameDialogKind {
    CreatePlaylist,
    RenamePlaylist(String),
}

struct ConfirmDialog {
    title: SharedString,
    message: SharedString,
    action: Rc<dyn Fn(&mut Window, &mut App)>,
}

impl Shell {
    pub fn new(window: &mut Window, theme_mode: ThemeMode, cx: &mut Context<Self>) -> Self {
        let playback = cx.new(PlaybackController::new);
        let playlists = cx.new(PlaylistStore::new);
        let imports = cx.new(ImportManager::new);
        let content = {
            let playback = playback.clone();
            let playlists = playlists.clone();
            let imports = imports.clone();
            cx.new(|cx| PageHost::new(window, cx, playback, playlists, imports))
        };
        content.update(cx, |host, cx| {
            host.attach_navigation(cx.entity().downgrade())
        });

        let search = cx
            .new(|cx| InputState::new(window, cx).placeholder(strings::search_music().to_owned()));
        let content_for_search = content.clone();
        let search_for_events = search.clone();
        cx.subscribe(&search, move |_, _, event: &InputEvent, cx| {
            let query = match event {
                InputEvent::Change => {
                    let query = search_for_events.read(cx).value().to_string();
                    content_for_search
                        .update(cx, |host, cx| host.set_search_query(query.clone(), cx));
                    return;
                }
                InputEvent::PressEnter { .. } => search_for_events.read(cx).value().to_string(),
                _ => return,
            };
            content_for_search.update(cx, |host, cx| host.submit_search(query, cx));
        })
        .detach();

        let progress = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        let volume = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        // DTK sliders write into the shared state and do not emit SliderEvent,
        // so user-driven changes are detected by observing the state itself.
        cx.observe(&progress, |shell, _, cx| {
            let value = shell.progress.read(cx).value().start().clamp(0., 1.);
            if (value - shell.progress_sync).abs() <= 0.0006 {
                return;
            }
            shell.progress_sync = value;
            // Seeking on every mouse-move is expensive on the decoder, so wait
            // for the user to settle on a position.
            shell.seek_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let Some(this) = this.upgrade() else {
                    return;
                };
                this.update(cx, |shell, cx| {
                    shell.seek_task = None;
                    let value = shell.progress.read(cx).value().start().clamp(0., 1.);
                    let snapshot = shell.playback.read(cx).snapshot.clone();
                    if let Some(duration) = snapshot.timeline.duration() {
                        let seconds = value as f64 * duration.as_secs_f64();
                        shell.playback.update(cx, |playback, cx| {
                            playback.seek_to(Duration::from_secs_f64(seconds), cx)
                        });
                    }
                });
            }));
        })
        .detach();
        cx.observe(&volume, |shell, _, cx| {
            let value = shell.volume.read(cx).value().start().clamp(0., 1.);
            if (value - shell.volume_sync).abs() <= 0.0006 {
                return;
            }
            shell.volume_sync = value;
            shell
                .playback
                .update(cx, |playback, cx| playback.set_volume(f64::from(value), cx));
        })
        .detach();

        cx.subscribe(&content, |shell, _, event: &PageEvent, cx| {
            shell.on_page_event(event.clone(), cx)
        })
        .detach();
        cx.subscribe(&imports, |_, _, _: &crate::state::ImportEvent, cx| {
            cx.notify()
        })
        .detach();
        cx.observe(&playback, |shell, _, cx| {
            let error = shell.playback.read(cx).snapshot.error.clone();
            if error != shell.last_playback_error {
                shell.last_playback_error = error.clone();
                match error {
                    Some(error) => feedback::error(error.to_string(), cx),
                    None => feedback::clear_error(cx),
                }
            }
            cx.notify();
        })
        .detach();
        cx.observe(&playlists, |_, _, cx| cx.notify()).detach();
        cx.observe(&content, |_, _, cx| cx.notify()).detach();
        // The classic VU meters use a repeating element animation; stop
        // scheduling frames when the window is not active.
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();

        let service = online::shared();
        if let Some(config) = cx.try_global::<crate::services::config::LoadedClientConfig>() {
            service.set_quality(config.config.online.quality);
        }
        let initialize_service = service;
        let initialize = Tokio::spawn(cx, async move {
            initialize_service.initialize().await;
        });
        cx.spawn(async move |this, cx| {
            let _ = initialize.await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell
                    .content
                    .update(cx, |content, cx| content.refresh_online(cx));
                cx.notify();
            });
        })
        .detach();

        // The themed player area paints itself every frame; keep it in its own
        // entity so the shell (sidebar, pages, panels) is not re-rendered.
        let shell_weak = cx.entity().downgrade();
        let player_area = cx.new(|cx| PlayerArea::new(window, cx, playback.clone(), shell_weak));
        let player_height = cx
            .try_global::<crate::services::config::LoadedClientConfig>()
            .map(|config| config.config.player_height)
            .unwrap_or(theme::PLAYER_BAR_HEIGHT)
            .clamp(
                crate::services::config::MIN_PLAYER_HEIGHT,
                crate::services::config::MAX_PLAYER_HEIGHT,
            );

        let shell = Self {
            playback,
            content,
            playlists,
            imports,
            theme_mode,
            player_area,
            sidebar_visible: true,
            panel: Panel::None,
            menu_open: false,
            menu_submenu: None,
            search,
            progress,
            volume,
            volume_open: false,
            volume_sync: 1.,
            progress_sync: 0.,
            seek_task: None,
            player_height,
            player_resize: None,
            classic_vu_clock: Rc::new(Cell::new(0.)),
            mini_window: None,
            main_bounds: window.window_bounds(),
            windowed_bounds: window.bounds(),
            bounds_save_task: None,
            about_open: false,
            name_dialog: None,
            name_input: None,
            name_dialog_fresh: false,
            confirm: None,
            last_playback_error: None,
            login_open: false,
            login_key: None,
            login_status: None,
            login_task: None,
        };
        shell
            .playback
            .update(cx, |playback, cx| playback.restore(cx));
        shell
            .content
            .update(cx, |content, cx| content.signed_in(cx));
        shell
    }

    /// Bounds to restore the main window with after the mini player closes.
    pub(crate) fn main_bounds(&self) -> WindowBounds {
        self.main_bounds
    }

    /// Watches the main window's geometry so moves and resizes can be
    /// persisted and restored on the next launch.
    pub(crate) fn attach_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.main_bounds = window.window_bounds();
        self.windowed_bounds = window.bounds();
        cx.observe_window_bounds(window, |shell, window, cx| {
            let bounds = window.window_bounds();
            if shell.main_bounds == bounds {
                return;
            }
            shell.main_bounds = bounds;
            if let WindowBounds::Windowed(bounds) = bounds {
                shell.windowed_bounds = bounds;
            }
            shell.schedule_bounds_save(bounds, cx);
        })
        .detach();
    }

    fn schedule_bounds_save(&mut self, bounds: WindowBounds, cx: &mut Context<Self>) {
        let maximized = matches!(bounds, WindowBounds::Maximized(_));
        let windowed = self.windowed_bounds;
        // Window moves arrive continuously while dragging; only write the
        // config once the user settles on a position.
        self.bounds_save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.bounds_save_task = None;
                if !cx.has_global::<crate::services::config::LoadedClientConfig>() {
                    return;
                }
                let config = cx.global_mut::<crate::services::config::LoadedClientConfig>();
                if let Err(error) = config.save_window_bounds(
                    windowed.origin.x.as_f32(),
                    windowed.origin.y.as_f32(),
                    windowed.size.width.as_f32(),
                    windowed.size.height.as_f32(),
                    maximized,
                ) {
                    log::warn!("unable to save the main window bounds: {error:#}");
                }
            });
        }));
    }

    /// Forgets the mini player without reopening the main window.
    pub(crate) fn clear_mini_window(&mut self) {
        self.mini_window = None;
    }

    /// Forgets the mini player, reporting whether one was still tracked.
    pub(crate) fn take_mini_window(&mut self) -> Option<AnyWindowHandle> {
        self.mini_window.take()
    }

    /// Whether the mini player is still the current floating window.
    pub(crate) fn has_mini_window(&self) -> bool {
        self.mini_window.is_some()
    }

    /// Tracks a mini player window that survived a failed restore.
    pub(crate) fn track_mini_window(&mut self, handle: AnyWindowHandle) {
        self.mini_window = Some(handle);
    }

    fn on_page_event(&mut self, event: PageEvent, cx: &mut Context<Self>) {
        match event {
            PageEvent::Navigate(_) => cx.notify(),
            PageEvent::LibraryChanged => {
                self.playlists.update(cx, |store, cx| store.refresh(cx));
                cx.notify();
            }
            PageEvent::CreatePlaylist => self.open_create_playlist(cx),
            PageEvent::RenamePlaylist(id) => self.open_rename_playlist(id, cx),
            PageEvent::DeletePlaylist(id) => self.confirm_delete_playlist(id, cx),
            PageEvent::ThemeChanged(mode) => self.apply_theme_mode(mode, cx),
            PageEvent::PlayerThemeChanged(_) => {
                self.volume_open = false;
                self.player_area.update(cx, |_, cx| cx.notify());
                cx.refresh_windows();
                cx.notify();
            }
            PageEvent::PlayerAppearanceChanged => {
                self.player_area.update(cx, |_, cx| cx.notify());
                cx.refresh_windows();
                cx.notify();
            }
            PageEvent::LanguageChanged => cx.refresh_windows(),
            PageEvent::OnlinePreferencesChanged => {
                self.content
                    .update(cx, |content, cx| content.refresh_online(cx));
                cx.notify();
            }
            PageEvent::LoginRequested => self.open_login(cx),
            PageEvent::LogoutRequested => self.logout(cx),
        }
    }

    fn apply_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.theme_mode = mode;
        DtkTheme::set_color_type(cx, mode.color_type());
        if let Some(config) = cx.try_global::<crate::services::config::LoadedClientConfig>()
            && let Err(error) = config.save_theme(mode.preference())
        {
            log::warn!("unable to save theme preference: {error:#}");
        }
        cx.notify();
    }

    fn open_login(&mut self, cx: &mut Context<Self>) {
        if self.login_open {
            return;
        }
        self.login_open = true;
        self.login_key = None;
        self.login_status = None;
        cx.notify();
        let service = online::shared();
        let begin_service = service;
        let begin = Tokio::spawn(cx, async move { begin_service.begin_qr_login().await });
        let task = cx.spawn(async move |this, cx| {
            let key = match begin.await {
                Ok(Ok(key)) => key,
                Ok(Err(error)) => {
                    let message = error.to_string();
                    let _ = this.update(cx, |shell, cx| {
                        shell.login_open = false;
                        feedback::error(message, cx);
                        cx.notify();
                    });
                    return;
                }
                Err(error) => {
                    let message = error.to_string();
                    let _ = this.update(cx, |shell, cx| {
                        shell.login_open = false;
                        feedback::error(message, cx);
                        cx.notify();
                    });
                    return;
                }
            };
            let Ok(()) = this.update(cx, |shell, cx| {
                shell.login_key = Some(key.clone());
                shell.login_status = Some(QrStatus::Waiting);
                cx.notify();
            }) else {
                return;
            };
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let check_service = service;
                let key_for_check = key.clone();
                let request = Tokio::spawn(cx, async move {
                    check_service.check_qr_login(&key_for_check).await
                });
                let status = match request.await {
                    Ok(Ok(status)) => status,
                    Ok(Err(error)) => {
                        let message = error.to_string();
                        let _ = this.update(cx, |shell, cx| {
                            shell.login_open = false;
                            feedback::error(message, cx);
                            cx.notify();
                        });
                        return;
                    }
                    Err(error) => {
                        let message = error.to_string();
                        let _ = this.update(cx, |shell, cx| {
                            shell.login_open = false;
                            feedback::error(message, cx);
                            cx.notify();
                        });
                        return;
                    }
                };
                let _ = this.update(cx, |shell, cx| {
                    shell.login_status = Some(status);
                    cx.notify();
                });
                match status {
                    QrStatus::Authorized => {
                        let _ = this.update(cx, |shell, cx| {
                            shell.login_open = false;
                            shell.login_key = None;
                            shell.login_status = None;
                            let content = shell.content.clone();
                            content.update(cx, |content, cx| content.signed_in(cx));
                            let content = shell.content.clone();
                            content.update(cx, |content, cx| content.refresh_online(cx));
                            feedback::success(tr("Signed in", "登录成功"), cx);
                            cx.notify();
                        });
                        break;
                    }
                    QrStatus::Expired => {
                        let _ = this.update(cx, |shell, cx| {
                            shell.login_status = Some(QrStatus::Expired);
                            feedback::error(
                                tr("The login QR code expired", "登录二维码已过期"),
                                cx,
                            );
                            cx.notify();
                        });
                        break;
                    }
                    _ => {}
                }
            }
        });
        self.login_task = Some(task);
    }

    fn close_login(&mut self, cx: &mut Context<Self>) {
        self.login_open = false;
        self.login_key = None;
        self.login_status = None;
        self.login_task = None;
        cx.notify();
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        self.close_login(cx);
        let service = online::shared();
        let logout = Tokio::spawn(cx, async move { service.logout().await });
        let task = cx.spawn(async move |this, cx| {
            let _ = logout.await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell
                    .content
                    .update(cx, |content, cx| content.signed_out(cx));
                shell
                    .playback
                    .update(cx, |playback, cx| playback.stop_playback(cx));
                feedback::success(tr("Signed out", "已退出登录"), cx);
                cx.notify();
            });
        });
        task.detach();
    }

    pub(crate) fn toggle_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.panel = if self.panel == panel {
            Panel::None
        } else {
            panel
        };
        cx.notify();
    }

    /// Opens or closes the vertical volume popover above the player area.
    pub(crate) fn toggle_volume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.volume_open = !self.volume_open;
        if self.volume_open {
            let volume = self.playback.read(cx).snapshot.volume as f32;
            if (self.volume.read(cx).value().start() - volume).abs() > 0.0005 {
                self.volume_sync = volume;
                self.volume.update(cx, |slider, cx| {
                    slider.set_value(volume, window, cx);
                });
            }
        }
        cx.notify();
    }

    /// Updates the live player height and mirrors it into the global config so
    /// the themed player entity (which reads the config) re-renders too.
    fn set_player_height(&mut self, height: f32, cx: &mut Context<Self>) {
        let height = height
            .clamp(
                crate::services::config::MIN_PLAYER_HEIGHT,
                crate::services::config::MAX_PLAYER_HEIGHT,
            )
            .round();
        if (height - self.player_height).abs() < 0.25 {
            return;
        }
        self.player_height = height;
        if cx.has_global::<crate::services::config::LoadedClientConfig>() {
            cx.global_mut::<crate::services::config::LoadedClientConfig>()
                .config
                .player_height = height;
        }
        self.player_area.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn save_player_height(&self, cx: &mut Context<Self>) {
        if !cx.has_global::<crate::services::config::LoadedClientConfig>() {
            return;
        }
        let config = cx.global::<crate::services::config::LoadedClientConfig>();
        if let Err(error) = config.save_player_height(self.player_height) {
            log::warn!("unable to save the player height: {error:#}");
        }
    }

    pub(crate) fn enter_mini_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.mini_window {
            if handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
            // The user closed the floating window with the window manager.
            self.mini_window = None;
        }
        self.main_bounds = window.window_bounds();
        let shell = cx.entity();
        match crate::app::mini_player::open(shell, self.playback.clone(), window, cx) {
            Ok(handle) => {
                self.mini_window = Some(handle);
                self.volume_open = false;
                self.menu_open = false;
                self.menu_submenu = None;
                // The main window and the mini player are mutually exclusive.
                window.remove_window();
            }
            Err(error) => {
                log::error!("unable to open the mini player: {error:#}");
                feedback::error(
                    tr("Unable to open the mini player", "无法打开迷你播放器"),
                    cx,
                );
            }
        }
    }

    fn render_volume_popover(&self, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.dtk_palette().clone();
        let snapshot = self.playback.read(cx).snapshot.clone();
        let percent = (snapshot.volume.clamp(0., 1.) * 100.).round() as i32;
        let muted = snapshot.muted || snapshot.volume <= 0.001;
        let volume_icon = if muted {
            IconName::VolumeX
        } else {
            IconName::Volume2
        };
        let hover = theme::hover_background(&p);
        let dismiss = cx.entity().downgrade();
        // Both player styles use the same bar height now, so the popover anchor
        // is shared.
        let (popover_right, popover_bottom) = (25., self.player_height + 10.);
        div()
            .id("romus-volume-layer")
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("romus-volume-backdrop")
                    .absolute()
                    .inset_0()
                    .on_click(move |_, _, cx| {
                        let _ = dismiss.update(cx, |shell, cx| {
                            shell.volume_open = false;
                            cx.notify();
                        });
                    }),
            )
            .child(
                div()
                    .absolute()
                    .right(px(popover_right))
                    .bottom(px(popover_bottom))
                    .w(px(56.))
                    .p(px(8.))
                    .rounded(px(10.))
                    .bg(p.window().to_hsla())
                    .border_1()
                    .border_color(theme::separator(&p))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    // Keep clicks on the panel from reaching the dismiss layer
                    // painted underneath (hit testing visits both hitboxes).
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme::muted(&p))
                            .child(format!("{percent}%")),
                    )
                    .child(
                        div()
                            .h(px(126.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(DtkSlider::new(&self.volume).vertical().length(116.)),
                    )
                    .child(
                        div()
                            .id("volume-popup-mute")
                            .size(px(28.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |button| button.bg(hover))
                            .on_click(cx.listener(|shell, _, _, cx| {
                                shell
                                    .playback
                                    .update(cx, |playback, cx| playback.toggle_muted(cx));
                                cx.notify();
                            }))
                            .child(crate::ui::icons::icon(volume_icon, 16., theme::text(&p))),
                    ),
            )
            .into_any_element()
    }

    fn open_create_playlist(&mut self, cx: &mut Context<Self>) {
        self.name_dialog = Some(NameDialogKind::CreatePlaylist);
        self.name_dialog_fresh = true;
        cx.notify();
    }

    /// Name used when a new playlist is created with an empty name field:
    /// "播放列表1", "播放列表2", … (or "Playlist 1", "Playlist 2", …).
    fn default_playlist_name(&self, cx: &mut Context<Self>) -> String {
        let base = strings::playlist();
        let playlists = self.playlists.read(cx);
        let mut used = HashSet::new();
        let mut highest = 0u32;
        for playlist in playlists.playlists() {
            used.insert(playlist.name.clone());
            if let Some(suffix) = playlist.name.strip_prefix(base)
                && let Ok(number) = suffix.trim().parse::<u32>()
            {
                highest = highest.max(number);
            }
        }
        let mut number = highest + 1;
        loop {
            let candidate = if crate::i18n::is_simplified_chinese() {
                format!("{base}{number}")
            } else {
                format!("{base} {number}")
            };
            if !used.contains(&candidate) {
                return candidate;
            }
            number += 1;
        }
    }

    fn open_rename_playlist(&mut self, id: String, cx: &mut Context<Self>) {
        self.name_dialog = Some(NameDialogKind::RenamePlaylist(id));
        self.name_dialog_fresh = true;
        cx.notify();
    }

    fn confirm_delete_playlist(&mut self, id: String, cx: &mut Context<Self>) {
        let playlists = self.playlists.clone();
        let task = cx.spawn(async move |this, cx| {
            let api = cx.update(|cx| playlists_api(cx))?;
            api.delete(&id).await?;
            playlists.update(cx, |store, cx| store.reload(cx));
            let Some(this) = this.upgrade() else {
                return Ok::<(), anyhow::Error>(());
            };
            this.update(cx, |shell, cx| {
                if matches!(
                    shell.content.read(cx).selected_page(),
                    Page::PlayLists(crate::domain::PlayList::Custom(_))
                ) {
                    shell
                        .content
                        .update(cx, |content, cx| content.navigate(Page::Home, cx));
                }
                feedback::success(tr("Playlist deleted", "已删除播放列表"), cx);
                cx.notify();
            });
            Ok(())
        });
        task.detach();
    }

    fn submit_name_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.name_dialog.take() else {
            return;
        };
        let Some(input) = self.name_input.take() else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        let name = if name.is_empty() {
            if matches!(kind, NameDialogKind::CreatePlaylist) {
                self.default_playlist_name(cx)
            } else {
                self.name_dialog = Some(kind);
                self.name_input = Some(input);
                feedback::error(tr("The name cannot be empty", "名称不能为空"), cx);
                cx.notify();
                return;
            }
        } else {
            name
        };
        match kind {
            NameDialogKind::CreatePlaylist => {
                let playlists = self.playlists.clone();
                let content = self.content.clone();
                let task = cx.spawn(async move |this, cx| {
                    let api = cx.update(|cx| playlists_api(cx))?;
                    let created = api
                        .create(&PlaylistWriteRequest {
                            name: name.clone(),
                            description: None,
                        })
                        .await?;
                    playlists.update(cx, |store, cx| store.reload(cx));
                    let id = created.id;
                    content.update(cx, |content, cx| {
                        content.navigate(
                            Page::PlayLists(crate::domain::PlayList::Custom(SharedString::from(
                                id,
                            ))),
                            cx,
                        )
                    });
                    let Some(this) = this.upgrade() else {
                        return Ok::<(), anyhow::Error>(());
                    };
                    this.update(cx, |_, cx| {
                        feedback::success(tr("Playlist created", "已创建播放列表"), cx);
                        cx.notify();
                    });
                    Ok(())
                });
                task.detach();
            }
            NameDialogKind::RenamePlaylist(id) => {
                let playlists = self.playlists.clone();
                let task = cx.spawn(async move |_, cx| {
                    let api = cx.update(|cx| playlists_api(cx))?;
                    let detail = api.get(&id, Default::default()).await?;
                    api.replace(
                        &id,
                        &PlaylistWriteRequest {
                            name: name.clone(),
                            description: detail.playlist.description.clone(),
                        },
                    )
                    .await?;
                    playlists.update(cx, |store, cx| store.reload(cx));
                    cx.update(|cx| {
                        feedback::success(tr("Playlist renamed", "已重命名播放列表"), cx)
                    });
                    Ok::<(), anyhow::Error>(())
                });
                task.detach();
            }
        }
        cx.notify();
    }

    fn render_titlebar(&self, window: &mut Window, cx: &mut Context<Self>) -> Titlebar {
        let _p = cx.dtk_palette().clone();
        let size_mode = cx.dtk_theme().size_mode();
        let maximized = window_is_screen_filled(window, cx);
        let shell = cx.entity().downgrade();
        // The search edit lives in the middle of the title bar so it stays
        // reachable when the sidebar is collapsed.
        let search_width = (window.bounds().size.width.as_f32() * 0.34).clamp(220., 420.) as f64;
        let search = div()
            .id("titlebar-search")
            .w_full()
            // Keep clicks and drags on the input from starting a window move.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .child(dtk_gpui::widgets::search_edit(&self.search, cx));
        Titlebar::new("romus-titlebar")
            .icon(crate::ui::icons::logo(
                dtk_widgets::titlebar_icon_size_for(size_mode) as f32,
            ))
            .center(search_width, search)
            .sidebar_toggle(true)
            .on_sidebar_toggle({
                let shell = shell.clone();
                move |_, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        shell.sidebar_visible = !shell.sidebar_visible;
                        cx.notify();
                    });
                }
            })
            .buttons(default_window_buttons(true))
            .maximized(maximized)
            .separator_visible(true)
            .sidebar_strip(self.sidebar_visible.then_some(theme::SIDEBAR_WIDTH as f64))
            .on_menu({
                let shell = shell.clone();
                move |_, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if !shell.menu_open {
                            let id: gpui_kit::ElementId = "romus-titlebar-menu".into();
                            dtk_widgets::TitlebarMenu::reset_hover_flags(
                                &id,
                                &shell_menu_items(shell.theme_mode),
                                cx,
                            );
                        }
                        shell.menu_open = !shell.menu_open;
                        shell.menu_submenu = None;
                        cx.notify();
                    });
                }
            })
            .on_min(|window, _| window.minimize_window())
            .on_max(|window, _| window.zoom_window())
            .on_close(|window, _| window.remove_window())
            .on_double_click(|window, _| window.zoom_window())
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.dtk_palette().clone();
        let selected = self.content.read(cx).selected_page().clone();
        let playing = self.content.read(cx).is_playing_visible();
        let account = online::shared().current_account();
        let nav = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(8.))
            .child(self.nav_item(
                "nav-home",
                tr("Home", "首页"),
                IconName::House,
                Page::Home,
                !playing && selected == Page::Home,
                &p,
                cx,
            ))
            .child(self.nav_item(
                "nav-songs",
                strings::songs(),
                IconName::Music,
                Page::Songs,
                !playing && selected == Page::Songs,
                &p,
                cx,
            ))
            .child(self.nav_item(
                "nav-albums",
                strings::albums(),
                IconName::DiscAlbum,
                Page::Albums,
                !playing && matches!(selected, Page::Albums | Page::Album(_)),
                &p,
                cx,
            ))
            .child(self.nav_item(
                "nav-artists",
                strings::artists(),
                IconName::MicVocal,
                Page::Artists,
                !playing && matches!(selected, Page::Artists | Page::Artist(_)),
                &p,
                cx,
            ))
            .child(self.nav_item(
                "nav-liked",
                strings::like(),
                IconName::Heart,
                Page::PlayLists(crate::domain::PlayList::Like),
                !playing && selected == Page::PlayLists(crate::domain::PlayList::Like),
                &p,
                cx,
            ))
            .child(self.nav_item(
                "nav-online",
                tr("Discover", "发现音乐"),
                IconName::Compass,
                Page::Online,
                !playing && matches!(selected, Page::Online | Page::OnlinePlaylist(_)),
                &p,
                cx,
            ))
            .when(account.is_some(), |nav| {
                nav.child(self.nav_item(
                    "nav-online-saved",
                    tr("Saved playlists", "收藏的歌单"),
                    IconName::FolderHeart,
                    Page::OnlineSaved,
                    !playing && selected == Page::OnlineSaved,
                    &p,
                    cx,
                ))
                .child(self.nav_item(
                    "nav-online-liked",
                    tr("Liked on NetEase", "网易云喜欢"),
                    IconName::Heart,
                    Page::OnlineLiked,
                    !playing && selected == Page::OnlineLiked,
                    &p,
                    cx,
                ))
            });

        let mut playlist_rows = Vec::new();
        let playlist_list = self.playlists.read(cx).playlists().to_vec();
        for playlist in &playlist_list {
            let is_selected = matches!(
                &selected,
                Page::PlayLists(crate::domain::PlayList::Custom(id)) if id.as_ref() == playlist.id
            );
            playlist_rows.push(
                self.playlist_item(playlist, is_selected, &p, cx)
                    .into_any_element(),
            );
        }

        let sidebar_hover = theme::hover_background(&p);
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(16.))
            .pt(px(14.))
            .pb(px(4.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme::muted(&p))
                    .child(strings::playlists()),
            )
            .child(
                div()
                    .id("new-playlist")
                    .size(px(22.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |button| button.bg(sidebar_hover))
                    .on_click(cx.listener(|shell, _, _, cx| {
                        shell.open_create_playlist(cx);
                    }))
                    .child(crate::ui::icons::icon(
                        IconName::Plus,
                        14.,
                        theme::muted(&p),
                    )),
            );

        let account_row = match &account {
            Some(account) => div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(12.))
                .h(px(44.))
                .child(
                    div()
                        .size(px(26.))
                        .rounded_full()
                        .bg(theme::accent(&p))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .text_color(theme::on_accent(&p))
                        .child(account.initial()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .text_color(theme::text(&p))
                        .child(account.nickname.clone()),
                )
                .child(
                    div()
                        .id("sidebar-logout")
                        .size(px(24.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |button| button.bg(sidebar_hover))
                        .on_click(cx.listener(|shell, _, _, cx| shell.logout(cx)))
                        .child(crate::ui::icons::icon(
                            IconName::LogOut,
                            14.,
                            theme::muted(&p),
                        )),
                )
                .into_any_element(),
            None => div()
                .id("sidebar-login")
                .flex()
                .items_center()
                .gap(px(8.))
                .mx(px(8.))
                .px(px(8.))
                .h(px(36.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(move |row| row.bg(sidebar_hover))
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.content.update(cx, |content, cx| {
                        content.forward(PageEvent::LoginRequested, cx)
                    });
                }))
                .child(crate::ui::icons::icon(
                    IconName::ScanQrCode,
                    15.,
                    theme::muted(&p),
                ))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text(&p))
                        .child(tr("Sign in to NetEase", "登录网易云音乐")),
                )
                .into_any_element(),
        };

        div()
            .id("romus-sidebar")
            .w(px(theme::SIDEBAR_WIDTH))
            .flex_shrink_0()
            .h_full()
            .relative()
            .flex()
            .flex_col()
            .pt(px(10.))
            .bg(titlebar_sidebar_strip_color(&p).to_hsla())
            .child(nav)
            .child(header)
            .child(
                div()
                    .id("sidebar-playlists")
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px(px(8.))
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .children(playlist_rows),
            )
            .child(div().flex_1())
            .child(div().px(px(8.)).pb(px(6.)).child(account_row))
            .into_any_element()
    }

    fn nav_item(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        icon: IconName,
        page: Page,
        selected: bool,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui_kit::Div> {
        let hover = theme::hover_background(p);
        let content = self.content.clone();
        div()
            .id(id)
            .h(px(34.))
            .px(px(10.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .bg(if selected {
                theme::accent(p)
            } else {
                gpui_kit::transparent_black()
            })
            .text_color(if selected {
                theme::on_accent(p)
            } else {
                theme::text(p)
            })
            .when(!selected, move |row| row.hover(move |row| row.bg(hover)))
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell
                    .content
                    .update(cx, |content, cx| content.navigate(page.clone(), cx));
            }))
            .child(crate::ui::icons::icon(
                icon,
                15.,
                if selected {
                    theme::on_accent(p)
                } else {
                    theme::muted(p)
                },
            ))
            .child(div().truncate().child(label.into()))
            .child({
                let _ = &content;
                div()
            })
    }

    fn playlist_item(
        &self,
        playlist: &PlaylistResponse,
        selected: bool,
        p: &dtk_gpui::theme::Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui_kit::Div> {
        let hover = theme::hover_background(p);
        let id = playlist.id.clone();
        let name: SharedString = playlist.name.clone().into();
        let content = self.content.clone();
        let shell = cx.entity().downgrade();
        let id_for_menu = playlist.id.clone();
        let name_for_menu = playlist.name.clone();
        div()
            .id(SharedString::from(format!("playlist-{id}")))
            .h(px(32.))
            .px(px(10.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .text_size(px(13.))
            .bg(if selected {
                theme::accent(p)
            } else {
                gpui_kit::transparent_black()
            })
            .text_color(if selected {
                theme::on_accent(p)
            } else {
                theme::text(p)
            })
            .when(!selected, move |row| row.hover(move |row| row.bg(hover)))
            .on_click(cx.listener(move |shell, _, _, cx| {
                let page = Page::PlayLists(crate::domain::PlayList::Custom(SharedString::from(
                    id.clone(),
                )));
                shell
                    .content
                    .update(cx, |content, cx| content.navigate(page, cx));
            }))
            .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                let position = event.position;
                let shell = shell.clone();
                let id = id_for_menu.clone();
                let name = name_for_menu.clone();
                menu::open(
                    position,
                    vec![
                        menu::MenuItem::new(tr("Rename", "重命名"))
                            .icon(IconName::Pencil)
                            .on_select({
                                let shell = shell.clone();
                                let id = id.clone();
                                move |_, cx| {
                                    let _ = shell.update(cx, |shell, cx| {
                                        shell.open_rename_playlist(id.clone(), cx)
                                    });
                                }
                            }),
                        menu::MenuItem::new(tr("Delete", "删除"))
                            .icon(IconName::Trash)
                            .danger()
                            .on_select(move |_, cx| {
                                let id = id.clone();
                                let name = name.clone();
                                let _ = shell.update(cx, |shell, cx| {
                                    let nav = cx.entity().downgrade();
                                    let action_id = id.clone();
                                    shell.confirm = Some(ConfirmDialog {
                                        title: tr("Delete playlist", "删除播放列表").into(),
                                        message: format!("{} {}?", tr("Delete", "确定删除"), name)
                                            .into(),
                                        action: Rc::new(move |_, cx| {
                                            if let Some(shell) = nav.upgrade() {
                                                let id = action_id.clone();
                                                let _ = shell.update(cx, |shell, cx| {
                                                    shell.confirm_delete_playlist(id, cx)
                                                });
                                            }
                                        }),
                                    });
                                    cx.notify();
                                });
                            }),
                    ],
                    cx,
                );
            })
            .child(div().truncate().child(name))
            .child({
                let _ = &content;
                div()
            })
    }

    fn render_player_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.dtk_palette().clone();
        let snapshot = self.playback.read(cx).snapshot.clone();
        let queue = self.playback.read(cx).queue.clone();
        let duration = snapshot.timeline.duration();
        let position = snapshot.timeline.position();
        let ratio = duration
            .filter(|duration| !duration.is_zero())
            .map(|duration| (position.as_secs_f64() / duration.as_secs_f64()) as f32)
            .unwrap_or(0.);
        // While the user is dragging, the slider owns the position; otherwise
        // follow the decoder.
        let preview_position = if self.seek_task.is_some() {
            duration.map(|duration| {
                duration.mul_f64(self.progress.read(cx).value().start().clamp(0., 1.) as f64)
            })
        } else {
            None
        };
        if preview_position.is_none()
            && (self.progress.read(cx).value().start() - ratio).abs() > 0.0005
        {
            self.progress_sync = ratio;
            self.progress.update(cx, |slider, cx| {
                slider.set_value(ratio, window, cx);
            });
        }
        let volume = snapshot.volume as f32;
        if (self.volume.read(cx).value().start() - volume).abs() > 0.0005 {
            self.volume_sync = volume;
            self.volume.update(cx, |slider, cx| {
                slider.set_value(volume, window, cx);
            });
        }

        let current_track = queue.current().cloned();
        let artwork = snapshot
            .track
            .artwork
            .as_ref()
            .map(|artwork| artwork.image.clone());
        let title: SharedString = snapshot.track.title.clone();
        let artist: SharedString = snapshot.track.artist.clone();
        let playing = snapshot.is_playing();
        let duration_label = theme::format_duration(duration.unwrap_or_default());
        let position_label = theme::format_duration(preview_position.unwrap_or(position));
        let shuffle = queue.shuffle;
        let repeat = queue.repeat;
        let repeat_icon = match repeat {
            crate::state::RepeatMode::One => IconName::Repeat1,
            _ => IconName::Repeat,
        };
        let repeat_active = repeat != crate::state::RepeatMode::Off;
        let liked = current_track.as_ref().is_some_and(|track| track.favorite);
        let can_play = queue.current().is_some();
        let volume_icon = if snapshot.muted || snapshot.volume <= 0.001 {
            IconName::VolumeX
        } else {
            IconName::Volume2
        };

        let window_width = window.bounds().size.width.as_f32();
        let center_width = (window_width
            - crate::ui::player_theme::PLAYER_EDGE_PADDING * 2.
            - crate::ui::player_theme::PLAYER_CONTENT_GAP * 2.
            - crate::ui::player_theme::PLAYER_LEFT_WIDTH
            - crate::ui::player_theme::PLAYER_RIGHT_WIDTH)
            .max(160.);
        let slider_length = (center_width - 36. * 2. - 6. * 2.).max(80.) as f64;

        let shell = cx.entity().downgrade();
        let playback = self.playback.clone();
        let hover = theme::hover_background(&p);
        let accent = theme::accent(&p);

        // Left: cover + metadata + like.
        let like_button = div()
            .id("player-like")
            .size(px(28.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |button| button.bg(hover))
            .on_click({
                let playback = playback.clone();
                let current = current_track.clone();
                move |_, _, cx| {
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
                }
            })
            .child(crate::ui::icons::icon(
                IconName::Heart,
                16.,
                if liked { accent } else { theme::muted(&p) },
            ));

        let content = self.content.clone();
        let cover = div()
            .id("player-cover")
            .cursor_pointer()
            .on_click({
                let content = content.clone();
                move |_, _, cx| {
                    content.update(cx, |content, cx| content.toggle_playing(cx));
                }
            })
            .child(crate::ui::cover::cover(artwork.as_ref(), 56., 6., &p));

        let trial = snapshot.trial;
        let metadata = div()
            .flex_1()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .max_w(px(180.))
                    .child(
                        div()
                            .id("player-title")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.))
                            .text_color(theme::text(&p))
                            .cursor_pointer()
                            .on_click({
                                let content = content.clone();
                                move |_, _, cx| {
                                    content.update(cx, |content, cx| content.toggle_playing(cx));
                                }
                            })
                            .child(title),
                    )
                    .when(trial, |row| {
                        row.child(
                            div()
                                .flex_none()
                                .child(widgets::badge(strings::trial(), &p)),
                        )
                    }),
            )
            .child(
                div()
                    .max_w(px(180.))
                    .truncate()
                    .text_size(px(12.))
                    .text_color(theme::muted(&p))
                    .child(artist),
            );

        let left = div()
            .w(px(crate::ui::player_theme::PLAYER_LEFT_WIDTH))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(cover)
            .child(metadata)
            .child(like_button);

        // Center: transport + progress.
        let shuffle_action = {
            let playback = playback.clone();
            Rc::new(move |cx: &mut App| {
                playback.update(cx, |playback, cx| playback.toggle_shuffle(cx));
            })
        };
        let prev_action = {
            let playback = playback.clone();
            Rc::new(move |cx: &mut App| {
                playback.update(cx, |playback, cx| playback.skip_previous(cx));
            })
        };
        let next_action = {
            let playback = playback.clone();
            Rc::new(move |cx: &mut App| {
                playback.update(cx, |playback, cx| playback.skip_next(cx));
            })
        };
        let repeat_action = {
            let playback = playback.clone();
            Rc::new(move |cx: &mut App| {
                playback.update(cx, |playback, cx| playback.cycle_repeat(cx));
            })
        };
        let toggle_action = {
            let playback = playback.clone();
            Rc::new(move |cx: &mut App| {
                playback.update(cx, |playback, cx| playback.toggle_playback(cx));
            })
        };

        let transport = div()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(player_icon_button(
                "player-shuffle",
                IconName::Shuffle,
                shuffle,
                shuffle_action,
                &p,
            ))
            .child(player_icon_button(
                "player-prev",
                IconName::SkipBack,
                false,
                prev_action,
                &p,
            ))
            .child(widgets::transport_button(
                "player-toggle",
                if playing {
                    IconName::Pause
                } else {
                    IconName::Play
                },
                38.,
                &p,
                move |_, _, cx| toggle_action(cx),
            ))
            .child(player_icon_button(
                "player-next",
                IconName::SkipForward,
                false,
                next_action,
                &p,
            ))
            .child(player_icon_button(
                "player-repeat",
                repeat_icon,
                repeat_active,
                repeat_action,
                &p,
            ));

        let progress_row = div()
            .w_full()
            .h(px(crate::ui::player_theme::PROGRESS_HEIGHT))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .w(px(36.))
                    .flex_none()
                    .text_size(px(11.))
                    .text_color(theme::muted(&p))
                    .text_align(gpui_kit::TextAlign::Right)
                    .child(position_label),
            )
            .child(
                DtkSlider::new(&self.progress)
                    .length(slider_length)
                    .disabled(!can_play),
            )
            .child(
                div()
                    .w(px(36.))
                    .flex_none()
                    .text_size(px(11.))
                    .text_color(theme::muted(&p))
                    .child(duration_label),
            );

        let center = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_start()
            .pt(px(crate::ui::player_theme::player_content_top(
                self.player_height,
            )))
            .gap(px(2.))
            .child(progress_row)
            .child(transport);

        // Right: panels, volume, more.
        let queue_action = {
            let shell = shell.clone();
            Rc::new(move |cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| shell.toggle_panel(Panel::Queue, cx));
            })
        };
        let lyrics_action = {
            let shell = shell.clone();
            Rc::new(move |cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| shell.toggle_panel(Panel::Lyrics, cx));
            })
        };

        let volume_button = {
            let muted = snapshot.muted;
            let accent = theme::accent(&p);
            let muted_color = theme::muted(&p);
            let hover = theme::hover_background(&p);
            div()
                .id("player-volume")
                .size(px(32.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(self.volume_open, |button| button.bg(hover))
                .hover(move |button| button.bg(hover))
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.volume_open = !shell.volume_open;
                    cx.notify();
                }))
                .child(crate::ui::icons::icon(
                    volume_icon,
                    16.,
                    if self.volume_open || muted {
                        accent
                    } else {
                        muted_color
                    },
                ))
        };

        let vu_bottom = Rgba::from(theme::accent(&p));
        let vu_top = Rgba {
            r: vu_bottom.r + (1. - vu_bottom.r) * 0.45,
            g: vu_bottom.g + (1. - vu_bottom.g) * 0.45,
            b: vu_bottom.b + (1. - vu_bottom.b) * 0.45,
            a: 1.,
        };
        let vu_label = Rgba::from(theme::muted(&p));
        let vu_height = self.player_height;
        let vu = if playing && window.is_window_active() && !cx.reduce_motion() {
            let clock = self.classic_vu_clock.clone();
            crate::app::player_area::stereo_vu_element(
                0.,
                true,
                vu_height,
                vu_bottom,
                vu_top,
                vu_label,
                false,
            )
            .with_animation(
                "classic-vu",
                Animation::new(Duration::from_millis(16)).repeat(),
                move |_, delta| {
                    clock.set(clock.get() + delta * 0.016);
                    crate::app::player_area::stereo_vu_element(
                        clock.get(),
                        true,
                        vu_height,
                        vu_bottom,
                        vu_top,
                        vu_label,
                        false,
                    )
                },
            )
            .into_any_element()
        } else {
            crate::app::player_area::stereo_vu_element(
                2.4,
                playing,
                vu_height,
                vu_bottom,
                vu_top,
                vu_label,
                false,
            )
            .into_any_element()
        };

        let right = div()
            .w(px(crate::ui::player_theme::PLAYER_RIGHT_WIDTH))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(4.))
            .child(vu)
            .child({
                let hover = theme::hover_background(&p);
                div()
                    .id("player-mini")
                    .size(px(32.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |button| button.bg(hover))
                    .on_click(
                        cx.listener(|shell, _, window, cx| shell.enter_mini_player(window, cx)),
                    )
                    .child(crate::ui::icons::icon(
                        IconName::PictureInPicture2,
                        16.,
                        theme::muted(&p),
                    ))
            })
            .child(player_icon_button(
                "player-queue",
                IconName::ListMusic,
                self.panel == Panel::Queue,
                queue_action,
                &p,
            ))
            .child(player_icon_button(
                "player-lyrics",
                IconName::MicVocal,
                self.panel == Panel::Lyrics,
                lyrics_action,
                &p,
            ))
            .child(volume_button);

        div()
            .h(px(self.player_height))
            .flex_shrink_0()
            .w_full()
            .relative()
            .bg(p.window().to_hsla())
            .child(
                // Inner rounded frame shared by the classic layout; themed
                // layouts paint an equivalent frame in their stage art.
                div()
                    .absolute()
                    .top(px(6.))
                    .bottom(px(6.))
                    .left(px(10.))
                    .right(px(10.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(theme::separator(&p)),
            )
            .child(
                div()
                    .size_full()
                    .px(px(crate::ui::player_theme::PLAYER_EDGE_PADDING))
                    .flex()
                    .items_center()
                    .gap(px(crate::ui::player_theme::PLAYER_CONTENT_GAP))
                    .child(left)
                    .child(center)
                    .child(right),
            )
            .into_any_element()
    }

    fn render_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.menu_open {
            return None;
        }
        let _p = cx.dtk_palette().clone();
        let size_mode = cx.dtk_theme().size_mode();
        let tb_h = titlebar_height_for(size_mode);
        let items = shell_menu_items(self.theme_mode);
        let font_family = cx.dtk_font().effective_family();
        let menu_width = menu_width_for_items_for(
            size_mode,
            items
                .iter()
                .map(|item| (item.label().as_ref(), item.is_submenu())),
            |text| measure_text_width(window, text, &font_family, dtk_widgets::MENU_FONT_SIZE),
        );
        let right_width = titlebar_right_width(
            default_window_buttons(true).len(),
            window_button_size_for(size_mode),
            0.0,
        );
        let shell = cx.entity().downgrade();
        let dismiss = shell.clone();
        let hover_shell = shell.clone();
        let close_shell = shell.clone();
        let select_shell = shell.clone();
        let menu = dtk_widgets::TitlebarMenu::new("romus-titlebar-menu")
            .items(items)
            .open_submenu(self.menu_submenu)
            .submenu_left(true)
            .on_hover_item(move |index, _, cx| {
                let next = (index == SUBMENU_THEME).then_some(SUBMENU_THEME);
                let _ = hover_shell.update(cx, |shell, cx| {
                    if shell.menu_submenu != next {
                        shell.menu_submenu = next;
                        cx.notify();
                    }
                });
            })
            .on_close_submenu(move |_, cx| {
                let _ = close_shell.update(cx, |shell, cx| {
                    if shell.menu_submenu.take().is_some() {
                        cx.notify();
                    }
                });
            })
            .on_item(move |action, _, cx| {
                let _ = select_shell.update(cx, |shell, cx| {
                    shell.menu_open = false;
                    shell.menu_submenu = None;
                    match action {
                        ACTION_LIGHT => shell.apply_theme_mode(ThemeMode::Light, cx),
                        ACTION_DARK => shell.apply_theme_mode(ThemeMode::Dark, cx),
                        ACTION_SYSTEM => shell.apply_theme_mode(ThemeMode::System, cx),
                        ACTION_SETTINGS => {
                            shell
                                .content
                                .update(cx, |content, cx| content.navigate(Page::Settings, cx));
                        }
                        ACTION_ABOUT => shell.about_open = true,
                        ACTION_QUIT => cx.quit(),
                        _ => {}
                    }
                    cx.notify();
                });
            });
        Some(
            div()
                .id("romus-menu-dismiss")
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("romus-menu-dismiss-backdrop")
                        .absolute()
                        .inset_0()
                        .on_click(move |_, _, cx| {
                            let _ = dismiss.update(cx, |shell, cx| {
                                shell.menu_open = false;
                                shell.menu_submenu = None;
                                cx.notify();
                            });
                        }),
                )
                .child(
                    div()
                        .absolute()
                        .top(px((tb_h - 1.0) as f32))
                        .right(px((right_width - menu_width) as f32))
                        .child(menu),
                )
                .into_any_element(),
        )
    }

    fn render_about(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.about_open {
            return None;
        }
        let shell = cx.entity().downgrade();
        let dialog = AboutDialog::new("romus-about")
            .title(tr("About Romus", "关于 Romus"))
            .product_icon(crate::ui::icons::logo(96.))
            .product_name("Romus")
            .version(env!("CARGO_PKG_VERSION"))
            .description(tr(
                "A local and online music player built with GPUI and the DTK widget library.",
                "基于 GPUI 与 DTK 控件库的本地/在线音乐播放器。",
            ))
            .website_name("github.com/re2zero/romus")
            .website_link("https://github.com/re2zero/romus")
            .license(tr(
                "This program is released under the MIT license.",
                "本程序遵循 MIT 许可协议发布。",
            ))
            .on_close(move |_, _, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    shell.about_open = false;
                    cx.notify();
                });
            });
        Some(
            div()
                .id("romus-about-overlay")
                .absolute()
                .inset_0()
                .bg(gpui_kit::rgba(0x0000004d))
                .flex()
                .items_center()
                .justify_center()
                .child(dialog)
                .into_any_element(),
        )
    }

    fn render_name_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let kind = self.name_dialog.as_ref()?.clone();
        let title = match &kind {
            NameDialogKind::CreatePlaylist => tr("New playlist", "新建播放列表"),
            NameDialogKind::RenamePlaylist(_) => tr("Rename playlist", "重命名播放列表"),
        };
        if self.name_input.is_none() || self.name_dialog_fresh {
            self.name_dialog_fresh = false;
            let initial = match &kind {
                NameDialogKind::CreatePlaylist => String::new(),
                NameDialogKind::RenamePlaylist(id) => self
                    .playlists
                    .read(cx)
                    .playlists()
                    .iter()
                    .find(|playlist| &playlist.id == id)
                    .map(|playlist| playlist.name.clone())
                    .unwrap_or_default(),
            };
            let placeholder: SharedString = match &kind {
                NameDialogKind::CreatePlaylist => self.default_playlist_name(cx).into(),
                NameDialogKind::RenamePlaylist(_) => tr("Playlist name", "播放列表名称").into(),
            };
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(initial)
            });
            input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
            cx.subscribe(&input, |shell, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    shell.submit_name_dialog(cx);
                }
            })
            .detach();
            self.name_input = Some(input);
        }
        let input = self.name_input.clone()?;
        let p = cx.dtk_palette().clone();
        Some(
            div()
                .id("romus-name-dialog")
                .absolute()
                .inset_0()
                .bg(gpui_kit::rgba(0x0000004d))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(380.))
                        .p(px(20.))
                        .rounded(px(12.))
                        .bg(p.window().to_hsla())
                        .border_1()
                        .border_color(theme::separator(&p))
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme::title(&p))
                                .child(title),
                        )
                        .child(dtk_gpui::widgets::line_edit(&input, cx))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(
                                    dtk_gpui::widgets::PushButton::new(
                                        "name-cancel",
                                        tr("Cancel", "取消"),
                                    )
                                    .on_click(cx.listener(
                                        |shell, _, _, cx| {
                                            shell.name_dialog = None;
                                            shell.name_input = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    dtk_gpui::widgets::PushButton::suggest(
                                        "name-ok",
                                        tr("OK", "确定"),
                                    )
                                    .on_click(cx.listener(
                                        |shell, _, _window, cx| shell.submit_name_dialog(cx),
                                    )),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}

fn qr_element(data: &str, size: f32) -> AnyElement {
    let Ok(code) = qrcode::QrCode::new(data.as_bytes()) else {
        return div().into_any_element();
    };
    let width = code.width();
    let colors = code.to_colors();
    let quiet = 4usize;
    let cell = size / (width + quiet * 2) as f32;
    let mut grid = div().flex().flex_col();
    for row in 0..width {
        let mut line = div().flex().flex_row();
        for column in 0..width {
            let dark = colors[row * width + column] == qrcode::types::Color::Dark;
            line = line.child(
                div()
                    .size(px(cell))
                    .when(dark, |cell| cell.bg(gpui_kit::rgba(0x111111ff))),
            );
        }
        grid = grid.child(line);
    }
    div()
        .p(px(cell * quiet as f32))
        .rounded(px(8.))
        .bg(gpui_kit::rgba(0xffffffff))
        .child(grid)
        .into_any_element()
}

fn player_icon_button(
    id: &'static str,
    icon: IconName,
    active: bool,
    action: Rc<dyn Fn(&mut App)>,
    p: &dtk_gpui::theme::Palette,
) -> Stateful<gpui_kit::Div> {
    let hover = theme::hover_background(p);
    let color = if active {
        theme::accent(p)
    } else {
        theme::text(p)
    };
    div()
        .id(id)
        .size(px(32.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |button| button.bg(hover))
        .on_click(move |_, _, cx| action(cx))
        .child(crate::ui::icons::icon(icon, 16., color))
}

fn shell_menu_items(mode: ThemeMode) -> Vec<TitlebarMenuItem> {
    vec![
        TitlebarMenuItem::new(tr("Theme", "主题")).children(vec![
            TitlebarMenuItem::new(tr("Light", "浅色"))
                .action(ACTION_LIGHT)
                .checked(mode == ThemeMode::Light),
            TitlebarMenuItem::new(tr("Dark", "深色"))
                .action(ACTION_DARK)
                .checked(mode == ThemeMode::Dark),
            TitlebarMenuItem::new(tr("Follow system", "跟随系统"))
                .action(ACTION_SYSTEM)
                .checked(mode == ThemeMode::System),
        ]),
        TitlebarMenuItem::new(tr("Settings", "设置"))
            .separator_before()
            .action(ACTION_SETTINGS),
        TitlebarMenuItem::new(tr("About", "关于"))
            .separator_before()
            .action(ACTION_ABOUT),
        TitlebarMenuItem::new(tr("Quit", "退出"))
            .separator_before()
            .action(ACTION_QUIT),
    ]
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        let titlebar = self.render_titlebar(window, cx);
        let sidebar = self.render_sidebar(cx);
        let player_theme = cx
            .try_global::<crate::services::config::LoadedClientConfig>()
            .map(|config| config.config.player_theme)
            .unwrap_or_default();
        let player: AnyElement = if player_theme.is_themed() {
            self.player_area.clone().into_any_element()
        } else {
            self.render_player_bar(window, cx)
        };
        let resize_grip = div()
            .absolute()
            .top(px(1.))
            .left(px(0.))
            .right(px(0.))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(44.))
                    .h(px(2.))
                    .rounded(px(1.))
                    .bg(theme::separator(&p)),
            );
        let resize_handle = div()
            .id("player-resize")
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .right(px(0.))
            .h(px(6.))
            .cursor_ns_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|shell, event: &MouseDownEvent, _, cx| {
                    shell.player_resize =
                        Some((f32::from(event.position.y), shell.player_height));
                    shell
                        .player_area
                        .update(cx, |area, _| area.set_resizing(true));
                    cx.stop_propagation();
                }),
            )
            .child(resize_grip);
        let player = div()
            .relative()
            .flex_shrink_0()
            .child(player)
            .child(resize_handle);
        let content = self.content.clone();
        let queue = self.render_queue_panel(cx);
        let lyrics = self.render_lyrics_panel(cx);

        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .when(self.sidebar_visible, |row| {
                        row.child(sidebar).child(widgets::vertical_divider(&p))
                    })
                    .child(div().flex_1().min_w_0().min_h_0().child(content))
                    .when(self.panel == Panel::Queue, |row| {
                        row.child(widgets::vertical_divider(&p)).child(queue)
                    })
                    .when(self.panel == Panel::Lyrics, |row| {
                        row.child(widgets::vertical_divider(&p)).child(lyrics)
                    }),
            )
            .child(player);

        let mut root = div()
            .id("romus-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(p.window().to_hsla())
            .text_color(theme::text(&p))
            .font_family("Noto Sans CJK SC")
            // Browser-style mouse back button (X11 buttons 8/9, Wayland
            // BTN_BACK/BTN_SIDE). Capture at the root so it also works over
            // inputs and other controls that stop mouse propagation.
            .capture_any_mouse_down(cx.listener(
                |shell, event: &gpui_kit::MouseDownEvent, _, cx| {
                    if event.button == MouseButton::Navigate(gpui_kit::NavigationDirection::Back) {
                        shell.content.update(cx, |content, cx| content.go_back(cx));
                        cx.stop_propagation();
                    }
                },
            ))
            // The resize handle only receives mouse-down; movement and release
            // are tracked on the root so dragging keeps working over the page.
            .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, _, cx| {
                if let Some((start_y, start_height)) = shell.player_resize {
                    let y = f32::from(event.position.y);
                    shell.set_player_height(start_height + start_y - y, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, cx| {
                    if shell.player_resize.take().is_some() {
                        shell
                            .player_area
                            .update(cx, |area, _| area.set_resizing(false));
                        shell.save_player_height(cx);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseUpEvent, _, cx| {
                    if shell.player_resize.take().is_some() {
                        shell
                            .player_area
                            .update(cx, |area, _| area.set_resizing(false));
                        shell.save_player_height(cx);
                    }
                }),
            )
            .child(titlebar)
            .child(body)
            .child(feedback::layer(cx));

        if let Some(menu) = self.render_menu(window, cx) {
            root = root.child(menu);
        }
        if let Some(about) = self.render_about(cx) {
            root = root.child(about);
        }
        if let Some(dialog) = self.render_name_dialog(window, cx) {
            root = root.child(dialog);
        }
        if let Some(confirm) = self.render_confirm_dialog(cx) {
            root = root.child(confirm);
        }
        if let Some(login) = self.render_login_dialog(cx) {
            root = root.child(login);
        }
        if self.volume_open {
            root = root.child(self.render_volume_popover(window, cx));
        }
        root.child(menu::layer(cx))
    }
}

impl Shell {
    fn render_queue_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.dtk_palette().clone();
        queue_panel::render(&self.playback, &p, cx)
    }

    fn render_lyrics_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.dtk_palette().clone();
        let snapshot = self.playback.read(cx).snapshot.clone();
        lyrics_panel::render(&snapshot, &self.playback, &p)
    }

    fn render_login_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.login_open {
            return None;
        }
        let p = cx.dtk_palette().clone();
        let status = self.login_status;
        let status_text: SharedString = match status {
            None => tr("Requesting a login QR code…", "正在获取登录二维码…").into(),
            Some(QrStatus::Waiting) => tr(
                "Scan with the NetEase Cloud Music app",
                "请使用网易云音乐 App 扫码登录",
            )
            .into(),
            Some(QrStatus::Confirming) => {
                tr("Confirm the login on your phone", "请在手机上确认登录").into()
            }
            Some(QrStatus::Expired) => tr("The QR code expired", "二维码已过期").into(),
            Some(QrStatus::Authorized) => tr("Signed in", "登录成功").into(),
        };
        let qr: AnyElement = match &self.login_key {
            Some(key) => qr_element(&format!("https://music.163.com/login?codekey={key}"), 232.),
            None => div()
                .size(px(232.))
                .flex()
                .items_center()
                .justify_center()
                .child(dtk_gpui::widgets::Spinner::new("login-spinner"))
                .into_any_element(),
        };

        let shell = cx.entity().downgrade();
        let retry = shell.clone();
        Some(
            div()
                .id("romus-login-overlay")
                .absolute()
                .inset_0()
                .bg(gpui_kit::rgba(0x0000004d))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(360.))
                        .p(px(22.))
                        .rounded(px(12.))
                        .bg(p.window().to_hsla())
                        .border_1()
                        .border_color(theme::separator(&p))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(14.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme::title(&p))
                                .child(tr("Sign in to NetEase Music", "登录网易云音乐")),
                        )
                        .child(qr)
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::muted(&p))
                                .child(status_text),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .when(status == Some(QrStatus::Expired), |row| {
                                    row.child(
                                        dtk_gpui::widgets::PushButton::suggest(
                                            "login-retry",
                                            tr("Refresh code", "刷新二维码"),
                                        )
                                        .on_click(
                                            move |_, _, cx| {
                                                let _ = retry.update(cx, |shell, cx| {
                                                    shell.close_login(cx);
                                                    shell.open_login(cx);
                                                });
                                            },
                                        ),
                                    )
                                })
                                .child(
                                    dtk_gpui::widgets::PushButton::new(
                                        "login-cancel",
                                        tr("Cancel", "取消"),
                                    )
                                    .on_click(
                                        move |_, _, cx| {
                                            let _ =
                                                shell.update(cx, |shell, cx| shell.close_login(cx));
                                        },
                                    ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_confirm_dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let confirm = self.confirm.as_ref()?;
        let p = cx.dtk_palette().clone();
        let title = confirm.title.clone();
        let message = confirm.message.clone();
        let action = confirm.action.clone();
        let shell = cx.entity().downgrade();
        Some(
            div()
                .id("romus-confirm")
                .absolute()
                .inset_0()
                .bg(gpui_kit::rgba(0x0000004d))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(400.))
                        .p(px(20.))
                        .rounded(px(12.))
                        .bg(p.window().to_hsla())
                        .border_1()
                        .border_color(theme::separator(&p))
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(theme::title(&p))
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text(&p))
                                .child(message),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(
                                    dtk_gpui::widgets::PushButton::new(
                                        "confirm-cancel",
                                        tr("Cancel", "取消"),
                                    )
                                    .on_click({
                                        let shell = shell.clone();
                                        move |_, _, cx| {
                                            let _ = shell.update(cx, |shell, cx| {
                                                shell.confirm = None;
                                                cx.notify();
                                            });
                                        }
                                    }),
                                )
                                .child(
                                    dtk_gpui::widgets::PushButton::warning(
                                        "confirm-ok",
                                        tr("Delete", "删除"),
                                    )
                                    .on_click({
                                        let shell = shell.clone();
                                        move |_, window, cx| {
                                            let _ = shell.update(cx, |shell, cx| {
                                                shell.confirm = None;
                                                cx.notify();
                                            });
                                            action(window, cx);
                                        }
                                    }),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }
}
