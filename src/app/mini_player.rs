//! Compact floating player window.
//!
//! The mini player and the main window are mutually exclusive: entering the
//! mini player closes the main window while the `Shell` entity stays alive so
//! playback and page state survive, and the cover restores the main window.

use std::time::Duration;

use dtk_gpui::theme::{ActiveDtkTheme, Palette};
use dtk_gpui::widgets::Slider as DtkSlider;
use gpui_kit::component::slider::SliderState;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, ClickEvent, Context, Entity, IntoElement,
    MouseButton, ParentElement, Pixels, Render, SharedString, Stateful, Styled, Task, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, bounds,
    div, point, prelude::*, px, size,
};

use crate::{
    i18n::tr,
    services::config::LoadedClientConfig,
    state::PlaybackController,
    ui::{cover, icons::IconName, strings, theme, widgets},
};

use super::shell::Shell;

pub const MINI_WIDTH: f32 = 460.;
pub const MINI_HEIGHT: f32 = 112.;

pub struct MiniPlayer {
    shell: Entity<Shell>,
    playback: Entity<PlaybackController>,
    progress: Entity<SliderState>,
    progress_sync: f32,
    seek_task: Option<Task<()>>,
    pinned: bool,
    pin_applied: bool,
    cover_hovered: bool,
    pending_bounds: Bounds<Pixels>,
    bounds_save_task: Option<Task<()>>,
}

impl Render for MiniPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.pin_applied {
            self.pin_applied = true;
            set_always_on_top(window, self.pinned);
        }
        let p = cx.dtk_palette().clone();
        let snapshot = self.playback.read(cx).snapshot.clone();
        let duration = snapshot.timeline.duration();
        let position = snapshot.timeline.position();
        let ratio = duration
            .filter(|duration| !duration.is_zero())
            .map(|duration| (position.as_secs_f64() / duration.as_secs_f64()) as f32)
            .unwrap_or(0.);
        if self.seek_task.is_none()
            && (self.progress.read(cx).value().start() - ratio).abs() > 0.0005
        {
            self.progress_sync = ratio;
            self.progress.update(cx, |slider, cx| {
                slider.set_value(ratio, window, cx);
            });
        }
        let preview = self
            .seek_task
            .is_some()
            .then(|| {
                duration.map(|duration| {
                    duration.mul_f64(self.progress.read(cx).value().start().clamp(0., 1.) as f64)
                })
            })
            .flatten();
        let shown_position = preview.unwrap_or(position);
        let title: SharedString = if snapshot.track.title.trim().is_empty() {
            strings::not_playing().into()
        } else {
            snapshot.track.title.clone()
        };
        let subtitle: SharedString = snapshot
            .track
            .lyrics
            .active_index(shown_position)
            .and_then(|index| snapshot.track.lyrics.lines.get(index))
            .map(|line| line.text.clone())
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| snapshot.track.artist.clone());
        let artwork = snapshot
            .track
            .artwork
            .as_ref()
            .map(|artwork| artwork.image.clone());
        let playing = snapshot.is_playing();
        let elapsed = theme::format_duration(shown_position);
        let remaining = theme::format_duration(
            duration
                .map(|duration| duration.saturating_sub(shown_position))
                .unwrap_or_default(),
        );
        let opacity = cx
            .try_global::<LoadedClientConfig>()
            .map(|config| config.config.mini_player.opacity)
            .unwrap_or(0.7)
            .clamp(0.4, 1.0);

        let cover_element = div()
            .id("mini-cover")
            .relative()
            .size(px(74.))
            .flex_none()
            .rounded(px(10.))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.start_window_move();
                cx.stop_propagation();
            })
            .on_hover(cx.listener(|player, hovered, _, cx| {
                if player.cover_hovered != *hovered {
                    player.cover_hovered = *hovered;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|player, _, window, cx| player.restore(window, cx)))
            .child(cover::cover(artwork.as_ref(), 74., 10., &p))
            .when(self.cover_hovered, |cover_element| {
                cover_element.child(
                    div()
                        .id("mini-cover-overlay")
                        .absolute()
                        .inset_0()
                        .rounded(px(10.))
                        .bg(gpui_kit::rgba(0x00000080))
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.start_window_move();
                            cx.stop_propagation();
                        })
                        .child(
                            div()
                                .id("mini-cover-restore")
                                .size(px(36.))
                                .rounded_full()
                                .bg(gpui_kit::rgba(0x00000066))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(
                                    cx.listener(|player, _, window, cx| player.restore(window, cx)),
                                )
                                .child(crate::ui::icons::icon(
                                    IconName::Maximize2,
                                    20.,
                                    gpui_kit::rgba(0xffffffff).into(),
                                )),
                        ),
                )
            });

        let progress_row = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .w(px(30.))
                    .flex_none()
                    .text_size(px(10.))
                    .text_color(theme::muted(&p))
                    .child(elapsed),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(DtkSlider::new(&self.progress).length(128.)),
            )
            .child(
                div()
                    .w(px(30.))
                    .flex_none()
                    .text_size(px(10.))
                    .text_color(theme::muted(&p))
                    .text_align(gpui_kit::TextAlign::Right)
                    .child(remaining),
            );

        let meta = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(theme::title(&p))
                    .child(title),
            )
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(px(11.))
                    .text_color(theme::muted(&p))
                    .child(subtitle),
            )
            .child(progress_row);

        let playback = self.playback.clone();
        let hover = theme::hover_background(&p);
        let pin_button = div()
            .id("mini-pin")
            .size(px(30.))
            .flex_none()
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |button| button.bg(hover))
            .on_click(cx.listener(|player, _, window, cx| player.toggle_pin(window, cx)))
            .child(crate::ui::icons::icon(
                if self.pinned {
                    IconName::Pin
                } else {
                    IconName::PinOff
                },
                15.,
                if self.pinned {
                    theme::accent(&p)
                } else {
                    theme::muted(&p)
                },
            ));
        let transport = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(mini_icon_button(
                "mini-prev",
                IconName::SkipBack,
                true,
                &p,
                {
                    let playback = playback.clone();
                    move |_, _, cx| {
                        playback.update(cx, |playback, cx| playback.skip_previous(cx));
                    }
                },
            ))
            .child(widgets::transport_button(
                "mini-toggle",
                if playing {
                    IconName::Pause
                } else {
                    IconName::Play
                },
                40.,
                &p,
                move |_, _, cx| {
                    playback.update(cx, |playback, cx| playback.toggle_playback(cx));
                },
            ))
            .child(mini_icon_button(
                "mini-next",
                IconName::SkipForward,
                true,
                &p,
                {
                    let playback = self.playback.clone();
                    move |_, _, cx| {
                        playback.update(cx, |playback, cx| playback.skip_next(cx));
                    }
                },
            ))
            .child(pin_button);

        let mut background = p.window().to_hsla();
        background.a = opacity;

        div()
            .size_full()
            .p(px(8.))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(
                div()
                    .id("mini-card")
                    .size_full()
                    .rounded(px(14.))
                    .border_1()
                    .border_color(theme::separator(&p))
                    .bg(background)
                    .overflow_hidden()
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.start_window_move();
                        cx.stop_propagation();
                    })
                    .child(cover_element)
                    .child(meta)
                    .child(transport),
            )
    }
}

impl MiniPlayer {
    fn schedule_bounds_save(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.pending_bounds == bounds {
            return;
        }
        self.pending_bounds = bounds;
        // Dragging produces a stream of bounds; persist once it settles.
        self.bounds_save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.update(cx, |player, cx| {
                player.bounds_save_task = None;
                let bounds = player.pending_bounds;
                player.persist_bounds(bounds, cx);
            });
        }));
    }

    fn persist_bounds(&self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if !cx.has_global::<LoadedClientConfig>() {
            return;
        }
        let config = cx.global_mut::<LoadedClientConfig>();
        if let Err(error) = config.save_mini_player_position(
            bounds.origin.x.as_f32(),
            bounds.origin.y.as_f32(),
        ) {
            log::warn!("unable to save the mini player position: {error:#}");
        }
    }

    fn toggle_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        set_always_on_top(window, self.pinned);
        if let Some(mut loaded) = cx.try_global::<LoadedClientConfig>().cloned() {
            loaded.config.mini_player.pinned = self.pinned;
            if let Err(error) =
                loaded.save_mini_player_preferences(self.pinned, loaded.config.mini_player.opacity)
            {
                log::warn!("unable to save the mini player preferences: {error:#}");
            }
            cx.set_global(loaded);
        }
        cx.notify();
    }

    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist_bounds(window.window_bounds().get_bounds(), cx);
        let shell = self.shell.clone();
        let window_bounds = shell.read(cx).main_bounds();
        match super::open_main_window(shell.clone(), window_bounds, cx) {
            Ok(handle) => {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
                let _ = shell.update(cx, |shell, cx| {
                    shell.clear_mini_window();
                    cx.notify();
                });
                window.remove_window();
            }
            Err(error) => {
                log::error!("unable to restore the main window: {error:#}");
                crate::ui::feedback::error(
                    tr("Unable to open the main window", "无法打开主窗口"),
                    cx,
                );
            }
        }
    }
}

fn mini_icon_button(
    id: &'static str,
    icon: IconName,
    enabled: bool,
    p: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<gpui_kit::Div> {
    let hover = theme::hover_background(p);
    div()
        .id(id)
        .size(px(30.))
        .flex_none()
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(move |button| button.bg(hover))
                .on_click(on_click)
        })
        .child(crate::ui::icons::icon(
            icon,
            15.,
            if enabled {
                theme::text(p)
            } else {
                theme::muted(p)
            },
        ))
}

/// Toggles the X11 `_NET_WM_STATE_ABOVE` hint.
///
/// GPUI has no portable always-on-top API, so the floating player talks to the
/// window manager directly. Other backends keep the button state but cannot
/// raise the window.
#[cfg(target_os = "linux")]
fn set_always_on_top(window: &mut Window, pinned: bool) {
    use anyhow::Context as _;
    use raw_window_handle::RawWindowHandle;
    use xcb::{Xid, XidNew, x};

    let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Xcb(handle) = handle.as_raw() else {
        return;
    };
    let window_id = handle.window.get();

    let result: anyhow::Result<()> = (|| {
        let (connection, screen_index) = xcb::Connection::connect(None)?;
        let screen = connection
            .get_setup()
            .roots()
            .nth(screen_index as usize)
            .context("the X11 display has no screen")?;
        let state_cookie = connection.send_request(&x::InternAtom {
            only_if_exists: false,
            name: b"_NET_WM_STATE",
        });
        let above_cookie = connection.send_request(&x::InternAtom {
            only_if_exists: false,
            name: b"_NET_WM_STATE_ABOVE",
        });
        let state = connection.wait_for_reply(state_cookie)?.atom();
        let above = connection.wait_for_reply(above_cookie)?.atom();
        let event = x::ClientMessageEvent::new(
            x::Window::new(window_id),
            state,
            x::ClientMessageData::Data32([
                u32::from(pinned),
                above.resource_id(),
                0,
                // Normal application source, as defined by EWMH.
                1,
                0,
            ]),
        );
        let cookie = connection.send_request_checked(&x::SendEvent {
            propagate: false,
            destination: x::SendEventDest::Window(screen.root()),
            event_mask: x::EventMask::SUBSTRUCTURE_REDIRECT | x::EventMask::SUBSTRUCTURE_NOTIFY,
            event: &event,
        });
        connection.check_request(cookie)?;
        Ok(())
    })();
    if let Err(error) = result {
        log::warn!("unable to update the mini player always-on-top state: {error:#}");
    }
}

#[cfg(not(target_os = "linux"))]
fn set_always_on_top(_window: &mut Window, _pinned: bool) {}

/// Opens the floating player next to the bottom edge of the current display.
pub fn open(
    shell: Entity<Shell>,
    playback: Entity<PlaybackController>,
    window: &mut Window,
    cx: &mut App,
) -> anyhow::Result<AnyWindowHandle> {
    let window_bounds = mini_bounds(window, cx);
    let progress = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
    let pinned = cx
        .try_global::<LoadedClientConfig>()
        .map(|config| config.config.mini_player.pinned)
        .unwrap_or(true);
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(window_bounds)),
            titlebar: None,
            focus: true,
            show: true,
            // A normal window keeps the mini player alive after the main
            // window is destroyed; a transient would follow its parent.
            kind: WindowKind::Normal,
            is_movable: true,
            app_owns_titlebar_drag: true,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            app_id: Some("romus".to_owned()),
            window_min_size: Some(size(px(MINI_WIDTH), px(MINI_HEIGHT))),
            window_decorations: Some(WindowDecorations::Client),
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title("Romus");
            let shell_for_close = shell.clone();
            window.on_window_should_close(cx, move |_, cx| {
                // The restore path clears the handle before removing the
                // window; only a window-manager close reopens the main window.
                if !shell_for_close.update(cx, |shell, _| shell.has_mini_window()) {
                    return true;
                }
                // Opening a window from inside the close callback races with
                // the platform destroying this one, so veto the close and
                // reopen from an app-level task instead.
                let shell = shell_for_close.clone();
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                    cx.update(move |cx| {
                        let Some(mini) = shell.update(cx, |shell, _| shell.take_mini_window())
                        else {
                            // The cover restored the main window first.
                            return;
                        };
                        let bounds = shell.read(cx).main_bounds();
                        match super::open_main_window(shell.clone(), bounds, cx) {
                            Ok(handle) => {
                                let _ = handle.update(cx, |_, window, _| window.activate_window());
                                let _ = mini.update(cx, |_, window, _| window.remove_window());
                            }
                            Err(error) => {
                                log::error!("unable to reopen the main window: {error:#}");
                                let _ = shell.update(cx, |shell, _| shell.track_mini_window(mini));
                            }
                        }
                    });
                })
                .detach();
                false
            });
            let shell_for_player = shell.clone();
            cx.new(move |cx: &mut Context<MiniPlayer>| {
                cx.observe(&playback, |_, _, cx| cx.notify()).detach();
                cx.observe(&progress, |player, _, cx| {
                    let value = player.progress.read(cx).value().start().clamp(0., 1.);
                    if (value - player.progress_sync).abs() <= 0.0006 {
                        return;
                    }
                    player.progress_sync = value;
                    player.seek_task = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(120))
                            .await;
                        let Some(this) = this.upgrade() else {
                            return;
                        };
                        this.update(cx, |player, cx| {
                            player.seek_task = None;
                            let value = player.progress.read(cx).value().start().clamp(0., 1.);
                            let snapshot = player.playback.read(cx).snapshot.clone();
                            if let Some(duration) = snapshot.timeline.duration() {
                                let seconds = value as f64 * duration.as_secs_f64();
                                player.playback.update(cx, |controller, cx| {
                                    controller.seek_to(Duration::from_secs_f64(seconds), cx)
                                });
                            }
                        });
                    }));
                })
                .detach();
                let player = MiniPlayer {
                    shell: shell_for_player,
                    playback,
                    progress,
                    progress_sync: 0.,
                    seek_task: None,
                    pinned,
                    pin_applied: false,
                    cover_hovered: false,
                    pending_bounds: window.window_bounds().get_bounds(),
                    bounds_save_task: None,
                };
                cx.observe_window_bounds(window, |player, window, cx| {
                    player.schedule_bounds_save(window.window_bounds().get_bounds(), cx);
                })
                .detach();
                player
            })
        },
    )?;
    if let Ok(scale_factor) = handle.update(cx, |_, window, _| window.scale_factor()) {
        crate::platform::ensure_window_origin("Romus", window_bounds, scale_factor);
    }
    Ok(handle.into())
}

fn mini_bounds(window: &Window, cx: &App) -> Bounds<Pixels> {
    let window_size = size(px(MINI_WIDTH), px(MINI_HEIGHT));
    if let Some(config) = cx.try_global::<LoadedClientConfig>()
        && let (Some(x), Some(y)) = (config.config.mini_player.x, config.config.mini_player.y)
        && let Some(restored) = clamp_mini_bounds(bounds(point(px(x), px(y)), window_size), cx)
    {
        return restored;
    }
    let Some(display) = window.display(cx).or_else(|| cx.primary_display()) else {
        return Bounds::centered(None, window_size, cx);
    };
    let screen = display.visible_bounds();
    bounds(
        point(
            screen.origin.x + (screen.size.width - window_size.width) / 2.,
            screen.origin.y + screen.size.height - window_size.height - px(64.),
        ),
        window_size,
    )
}

/// Keeps a saved floating-player position on a connected display, or returns
/// `None` when that display is gone so the default placement is used.
fn clamp_mini_bounds(candidate: Bounds<Pixels>, cx: &App) -> Option<Bounds<Pixels>> {
    let size = candidate.size;
    for display in cx.displays() {
        let visible = display.visible_bounds();
        let min_x = visible.origin.x.as_f32();
        let min_y = visible.origin.y.as_f32();
        let max_x = (visible.origin.x + visible.size.width - size.width).as_f32();
        let max_y = (visible.origin.y + visible.size.height - size.height).as_f32();
        let x = candidate.origin.x.as_f32();
        let y = candidate.origin.y.as_f32();
        let overlaps = x + size.width.as_f32() > min_x
            && x < visible.origin.x.as_f32() + visible.size.width.as_f32()
            && y + size.height.as_f32() > min_y
            && y < visible.origin.y.as_f32() + visible.size.height.as_f32();
        if !overlaps {
            continue;
        }
        return Some(bounds(
            point(
                px(if max_x >= min_x { x.clamp(min_x, max_x) } else { min_x }),
                px(if max_y >= min_y { y.clamp(min_y, max_y) } else { min_y }),
            ),
            size,
        ));
    }
    None
}
