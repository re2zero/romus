//! Compact floating player window.
//!
//! Closing this window returns focus to the main window; the main window is
//! never destroyed, so playback continues without interruption.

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
    state::PlaybackController,
    ui::{cover, icons::IconName, strings, theme, widgets},
};

pub const MINI_WIDTH: f32 = 460.;
pub const MINI_HEIGHT: f32 = 112.;

pub struct MiniPlayer {
    playback: Entity<PlaybackController>,
    progress: Entity<SliderState>,
    progress_sync: f32,
    seek_task: Option<Task<()>>,
    main: AnyWindowHandle,
}

impl Render for MiniPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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

        let cover_element = div()
            .id("mini-cover")
            .relative()
            .size(px(74.))
            .flex_none()
            .rounded(px(10.))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|player, _, window, cx| player.restore(window, cx)))
            .child(cover::cover(artwork.as_ref(), 74., 10., &p));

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
            .child(mini_icon_button(
                "mini-restore",
                IconName::Maximize2,
                true,
                &p,
                cx.listener(|player, _, window, cx| player.restore(window, cx)),
            ));

        div().size_full().p(px(8.)).child(
            div()
                .id("mini-card")
                .size_full()
                .rounded(px(14.))
                .border_1()
                .border_color(theme::separator(&p))
                .bg(p.window().to_hsla())
                .overflow_hidden()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(10.))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                .child(cover_element)
                .child(meta)
                .child(transport),
        )
    }
}

impl MiniPlayer {
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = self
            .main
            .update(cx, |_, window, _| window.activate_window());
        window.remove_window();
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

/// Opens the floating player next to the bottom edge of the current display.
pub fn open(
    playback: Entity<PlaybackController>,
    window: &mut Window,
    cx: &mut App,
) -> anyhow::Result<AnyWindowHandle> {
    let main = window.window_handle();
    let window_bounds = mini_bounds(window, cx);
    let progress = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(window_bounds)),
            titlebar: None,
            focus: true,
            show: true,
            kind: WindowKind::Floating,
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
            let main_for_close = main;
            window.on_window_should_close(cx, move |_, cx| {
                let _ = main_for_close.update(cx, |_, window, _| window.activate_window());
                true
            });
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
                MiniPlayer {
                    playback,
                    progress,
                    progress_sync: 0.,
                    seek_task: None,
                    main,
                }
            })
        },
    )?;
    Ok(handle.into())
}

fn mini_bounds(window: &Window, cx: &App) -> Bounds<Pixels> {
    let window_size = size(px(MINI_WIDTH), px(MINI_HEIGHT));
    let Some(display) = window.display(cx).or_else(|| cx.primary_display()) else {
        return Bounds::centered(None, window_size, cx);
    };
    let screen = display.bounds();
    bounds(
        point(
            screen.origin.x + (screen.size.width - window_size.width) / 2.,
            screen.origin.y + screen.size.height - window_size.height - px(64.),
        ),
        window_size,
    )
}
