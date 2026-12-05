//! Full-width themed player area used by the main window.
//!
//! The area is a separate entity so the 60 fps spectrum animation only
//! repaints this strip instead of the whole shell. All visual chrome is drawn
//! in `ui::player_theme`; this module composes the artwork, metadata and
//! transport controls on top of it.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use dtk_gpui::theme::{ActiveDtkTheme, Palette};
use gpui_kit::component::slider::SliderState;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Entity, FontWeight, Hsla, Image,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point, Render,
    Rgba, SharedString, Stateful, Styled, Task, Window, div, prelude::*, px,
};

/// `Rgba` has several `Into` targets in GPUI; pin the conversion used by the
/// style setters to `Hsla`.
trait RgbaExt {
    fn hsla(self) -> Hsla;
}

impl RgbaExt for Rgba {
    fn hsla(self) -> Hsla {
        self.into()
    }
}

use crate::{
    app::shell::{Panel, Shell},
    i18n::tr,
    runtime::Tokio,
    services::api::TrackResponse,
    services::{config::PlayerTheme, library_api},
    state::PlaybackController,
    state::RepeatMode,
    ui::{
        cover,
        icons::{self, IconName},
        player_theme::{self, PROGRESS_HEIGHT, ProgressVisual, STAGE_HEIGHT, Style},
        strings, theme, widgets,
    },
};

pub struct PlayerArea {
    playback: Entity<PlaybackController>,
    shell: gpui_kit::WeakEntity<Shell>,
    progress: Entity<SliderState>,
    progress_sync: f32,
    seek_task: Option<Task<()>>,
    started: Instant,
    last_tick: f32,
    visual: Rc<RefCell<ProgressVisual>>,
    progress_bounds: Rc<Cell<Bounds<Pixels>>>,
    hover_ratio: Rc<Cell<f32>>,
}

impl PlayerArea {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        playback: Entity<PlaybackController>,
        shell: gpui_kit::WeakEntity<Shell>,
    ) -> Self {
        let progress = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.001));
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        // Restart the animation loop when the window gains focus again.
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&progress, |area, _, cx| {
            let value = area.progress.read(cx).value().start().clamp(0., 1.);
            if (value - area.progress_sync).abs() <= 0.0006 {
                return;
            }
            area.progress_sync = value;
            area.seek_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let Some(this) = this.upgrade() else {
                    return;
                };
                this.update(cx, |area, cx| {
                    area.seek_task = None;
                    let value = area.progress.read(cx).value().start().clamp(0., 1.);
                    let snapshot = area.playback.read(cx).snapshot.clone();
                    if let Some(duration) = snapshot.timeline.duration() {
                        let seconds = value as f64 * duration.as_secs_f64();
                        area.playback.update(cx, |playback, cx| {
                            playback.seek_to(Duration::from_secs_f64(seconds), cx)
                        });
                    }
                });
            }));
        })
        .detach();

        let now = Instant::now();
        Self {
            playback,
            shell,
            progress,
            progress_sync: 0.,
            seek_task: None,
            started: now,
            last_tick: 0.,
            visual: Rc::new(RefCell::new(ProgressVisual::default())),
            progress_bounds: Rc::new(Cell::new(Bounds::default())),
            hover_ratio: Rc::new(Cell::new(-1.)),
        }
    }

    fn seek_at(&self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = self.progress_bounds.get();
        let width = bounds.size.width.as_f32();
        if width <= 1. {
            return;
        }
        let ratio = ((position.x - bounds.origin.x).as_f32() / width).clamp(0., 1.);
        self.hover_ratio.set(ratio);
        self.progress
            .update(cx, |slider, cx| slider.set_value(ratio, window, cx));
    }

    fn toggle_like(&self, track: Option<TrackResponse>, cx: &mut App) {
        let Some(track) = track else {
            return;
        };
        let favorite = track.favorite;
        let id = track.id.clone();
        let Ok(api) = library_api(cx) else {
            return;
        };
        let task = Tokio::spawn(cx, async move {
            if favorite {
                api.unfavorite(&id).await
            } else {
                api.favorite(&id).await
            }
        });
        task.detach();
        self.playback.update(cx, |playback, cx| {
            if let Some(mut track) = playback.queue.current().cloned() {
                track.favorite = !favorite;
                playback.update_current_track(track, cx);
            }
        });
    }
}

impl Render for PlayerArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_mode = cx
            .try_global::<crate::services::config::LoadedClientConfig>()
            .map(|config| config.config.player_theme)
            .unwrap_or_default();
        if !theme_mode.is_themed() {
            return div().into_any_element();
        }

        let now = self.started.elapsed();
        let elapsed = now.as_secs_f32();
        let dt = (elapsed - self.last_tick).clamp(0.001, 0.05);
        self.last_tick = elapsed;
        let reduce_motion = cx.reduce_motion();
        let time = if reduce_motion { 2.4 } else { elapsed };

        let p = cx.dtk_palette().clone();
        let style = player_theme::style(theme_mode);
        let snapshot = self.playback.read(cx).snapshot.clone();
        let queue = self.playback.read(cx).queue.clone();
        let current = queue.current().cloned();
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
        let shown_ratio = if self.seek_task.is_some() {
            self.progress.read(cx).value().start().clamp(0., 1.)
        } else {
            ratio
        };
        let shown_position = duration
            .map(|duration| duration.mul_f64(shown_ratio as f64))
            .unwrap_or(position);
        let playing = snapshot.is_playing();
        let artwork: Option<Arc<Image>> = snapshot
            .track
            .artwork
            .as_ref()
            .map(|artwork| artwork.image.clone());
        let title: SharedString = if snapshot.track.title.trim().is_empty() {
            strings::not_playing().into()
        } else {
            snapshot.track.title.clone()
        };
        let artist: SharedString = snapshot.track.artist.clone();
        let liked = current.as_ref().is_some_and(|track| track.favorite);
        let can_play = current.is_some();
        let trial = snapshot.trial;
        let shuffle = queue.shuffle;
        let repeat = queue.repeat;
        let repeat_active = repeat != RepeatMode::Off;
        let repeat_icon = match repeat {
            RepeatMode::One => IconName::Repeat1,
            _ => IconName::Repeat,
        };
        let width = window.bounds().size.width.as_f32();
        let compact = width < 950.;
        let font = player_theme::font_family(theme_mode);
        let mono = player_theme::mono_family();

        let playback = self.playback.clone();
        let shell = self.shell.clone();

        let cover_size = if compact { 108. } else { art_size(theme_mode) };
        let art = render_art(theme_mode, artwork.as_ref(), cover_size, &p, &style);

        let eyebrow_color = style.muted;
        let eyebrow = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(8.5))
            .text_color(eyebrow_color.hsla())
            .font_family(if matches!(theme_mode, PlayerTheme::Ink) {
                font
            } else {
                mono
            })
            .child(match theme_mode {
                PlayerTheme::Ink => tr("ROMUS · 听雨", "ROMUS · 听雨"),
                PlayerTheme::Cyber => "SYS.ROMUS // AUDIO STREAM",
                PlayerTheme::Dj => "CLUB ROMUS · LIVE SET",
                PlayerTheme::Vapor => "VHS · HI-FI STEREO",
                PlayerTheme::Classic => "ROMUS",
            })
            .when(playing, |row| {
                row.child(div().size(px(5.)).rounded_full().bg(style.accent.hsla()))
                    .child(
                        div()
                            .text_size(px(7.5))
                            .text_color(style.accent.hsla())
                            .child(tr("LIVE", "播放中")),
                    )
            });

        let title_size = match theme_mode {
            PlayerTheme::Ink => 25.,
            PlayerTheme::Cyber => 21.,
            PlayerTheme::Dj => 23.,
            PlayerTheme::Vapor => 23.,
            PlayerTheme::Classic => 20.,
        };
        let title_color: Rgba = style.title;
        let like_button = themed_icon_button(
            "themed-like",
            IconName::Heart,
            liked,
            theme_mode,
            style,
            28.,
            14.,
            {
                let area = cx.entity().downgrade();
                let track = current.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    let _ = area.update(cx, |area, cx| {
                        area.toggle_like(track.clone(), cx);
                    });
                }
            },
        );

        let queue_action = {
            let shell = shell.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| shell.toggle_panel(Panel::Queue, cx));
            }
        };
        let lyrics_action = {
            let shell = shell.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| shell.toggle_panel(Panel::Lyrics, cx));
            }
        };
        let mini_action = {
            let shell = shell.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| shell.enter_mini_player(window, cx));
            }
        };
        let volume_action = {
            let shell = shell.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| shell.toggle_volume(window, cx));
            }
        };

        let title_row = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                div()
                    .id("themed-title")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(title_size))
                    .font_family(font)
                    .font_weight(
                        if matches!(theme_mode, PlayerTheme::Ink | PlayerTheme::Vapor) {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::BOLD
                        },
                    )
                    .text_color(title_color.hsla())
                    .child(title),
            )
            .when(trial, |row| row.child(widgets::badge(strings::trial(), &p)))
            .child(like_button)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(themed_icon_button(
                        "themed-mini",
                        IconName::PictureInPicture2,
                        false,
                        theme_mode,
                        style,
                        26.,
                        13.,
                        mini_action,
                    ))
                    .child(themed_icon_button(
                        "themed-queue",
                        IconName::ListMusic,
                        false,
                        theme_mode,
                        style,
                        26.,
                        13.,
                        queue_action,
                    ))
                    .child(themed_icon_button(
                        "themed-lyrics",
                        IconName::MicVocal,
                        false,
                        theme_mode,
                        style,
                        26.,
                        13.,
                        lyrics_action,
                    ))
                    .child(themed_icon_button(
                        "themed-volume",
                        if snapshot.muted || snapshot.volume <= 0.001 {
                            IconName::VolumeX
                        } else {
                            IconName::Volume2
                        },
                        false,
                        theme_mode,
                        style,
                        26.,
                        13.,
                        volume_action,
                    )),
            );

        let artist_row = div()
            .text_size(px(if matches!(theme_mode, PlayerTheme::Ink) {
                11.5
            } else {
                9.5
            }))
            .font_family(if matches!(theme_mode, PlayerTheme::Ink) {
                font
            } else {
                mono
            })
            .text_color(style.muted.hsla())
            .truncate()
            .child(artist);

        let visual = self.visual.clone();
        let bounds_cell = self.progress_bounds.clone();
        let hover_cell = self.hover_ratio.clone();
        let progress_canvas = gpui_kit::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                bounds_cell.set(bounds);
                let hover = match hover_cell.get() {
                    value if value >= 0. => Some(value),
                    _ => None,
                };
                let mut visual = visual.borrow_mut();
                player_theme::paint_progress(
                    theme_mode,
                    window,
                    bounds,
                    &mut visual,
                    shown_ratio,
                    dt,
                    playing,
                    hover,
                );
            },
        )
        .size_full();

        let progress_surface = div()
            .id("themed-progress")
            .relative()
            .h(px(PROGRESS_HEIGHT))
            .w_full()
            .overflow_hidden()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|area, event: &MouseDownEvent, window, cx| {
                    area.seek_at(event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|area, event: &MouseMoveEvent, window, cx| {
                if event.dragging() {
                    area.seek_at(event.position, window, cx);
                } else {
                    let bounds = area.progress_bounds.get();
                    let width = bounds.size.width.as_f32();
                    if width > 1. {
                        let ratio =
                            ((event.position.x - bounds.origin.x).as_f32() / width).clamp(0., 1.);
                        area.hover_ratio.set(ratio);
                    }
                }
                cx.notify();
            }))
            .on_hover(cx.listener(|area, hovered: &bool, _, cx| {
                if !*hovered {
                    area.hover_ratio.set(-1.);
                    cx.notify();
                }
            }))
            .child(progress_canvas);

        let time_row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(9.))
            .font_family(mono)
            .text_color(style.muted.hsla())
            .child(
                div()
                    .w(px(36.))
                    .child(theme::format_duration(shown_position)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .w(px(36.))
                    .text_align(gpui_kit::TextAlign::Right)
                    .child(theme::format_duration(duration.unwrap_or_default())),
            );

        let shuffle_action = {
            let playback = playback.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                playback.update(cx, |playback, cx| playback.toggle_shuffle(cx))
            }
        };
        let previous_action = {
            let playback = playback.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                playback.update(cx, |playback, cx| playback.skip_previous(cx))
            }
        };
        let next_action = {
            let playback = playback.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                playback.update(cx, |playback, cx| playback.skip_next(cx))
            }
        };
        let repeat_action = {
            let playback = playback.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                playback.update(cx, |playback, cx| playback.cycle_repeat(cx))
            }
        };
        let toggle_action = {
            let playback = playback.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                playback.update(cx, |playback, cx| playback.toggle_playback(cx))
            }
        };

        let transport = div()
            .flex()
            .items_center()
            .gap(px(match theme_mode {
                PlayerTheme::Ink => 10.,
                PlayerTheme::Cyber => 6.,
                _ => 8.,
            }))
            .child(themed_icon_button(
                "themed-shuffle",
                IconName::Shuffle,
                shuffle,
                theme_mode,
                style,
                28.,
                14.,
                shuffle_action,
            ))
            .child(themed_icon_button(
                "themed-prev",
                IconName::SkipBack,
                false,
                theme_mode,
                style,
                30.,
                15.,
                previous_action,
            ))
            .child(play_button(
                "themed-toggle",
                theme_mode,
                style,
                playing,
                can_play,
                toggle_action,
            ))
            .child(themed_icon_button(
                "themed-next",
                IconName::SkipForward,
                false,
                theme_mode,
                style,
                30.,
                15.,
                next_action,
            ))
            .child(themed_icon_button(
                "themed-repeat",
                repeat_icon,
                repeat_active,
                theme_mode,
                style,
                28.,
                14.,
                repeat_action,
            ));

        let transport_row = div()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .when(matches!(theme_mode, PlayerTheme::Dj), |row| {
                row.justify_start()
            })
            .child(transport);

        let middle = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(1.))
            .child(eyebrow)
            .child(title_row)
            .child(artist_row)
            .child(div().h(px(4.)))
            .child(progress_surface)
            .child(time_row)
            .child(div().h(px(2.)))
            .child(transport_row);

        let extras: AnyElement = match theme_mode {
            PlayerTheme::Ink => ink_extras(&style).into_any_element(),
            PlayerTheme::Cyber => cyber_extras(time, playing, &style).into_any_element(),
            PlayerTheme::Dj => dj_extras(time, playing, &style).into_any_element(),
            PlayerTheme::Vapor => vapor_extras(time, playing, &style).into_any_element(),
            PlayerTheme::Classic => div().into_any_element(),
        };

        let hud = match theme_mode {
            PlayerTheme::Cyber => Some(("SYS // 04", style.accent)),
            PlayerTheme::Dj => Some(("DJ ROMUS // LIVE", style.accent)),
            PlayerTheme::Vapor => Some(("VHS // SP", style.accent)),
            _ => None,
        };

        let canvas = {
            let started = self.started;
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    player_theme::paint_stage(
                        theme_mode,
                        window,
                        bounds,
                        if reduce_motion {
                            2.4
                        } else {
                            started.elapsed().as_secs_f32()
                        },
                        playing,
                    );
                },
            )
            .size_full()
        };

        let root = div()
            .relative()
            .w_full()
            .h(px(STAGE_HEIGHT))
            .flex_shrink_0()
            .overflow_hidden()
            .font_family(font)
            .text_color(style.text.hsla())
            .child(div().absolute().inset_0().child(canvas))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(px(if compact { 16. } else { 22. }))
                    .px(px(if compact { 20. } else { 26. }))
                    .pt(px(22.))
                    .pb(px(10.))
                    .child(art)
                    .child(middle)
                    .when(!compact, |row| row.child(extras)),
            )
            .when_some(hud, |stage, (label, color)| {
                stage.child(
                    div()
                        .absolute()
                        .left(px(26.))
                        .top(px(13.))
                        .text_size(px(7.5))
                        .font_family(mono)
                        .text_color(color.hsla())
                        .child(label),
                )
            });

        if window.is_window_active() && !reduce_motion {
            window.request_animation_frame();
        }

        root.into_any_element()
    }
}

fn art_size(theme: PlayerTheme) -> f32 {
    match theme {
        PlayerTheme::Ink => 126.,
        PlayerTheme::Cyber => 124.,
        PlayerTheme::Dj => 152.,
        PlayerTheme::Vapor => 122.,
        PlayerTheme::Classic => 108.,
    }
}

fn render_art(
    theme: PlayerTheme,
    artwork: Option<&Arc<Image>>,
    size: f32,
    p: &Palette,
    style: &Style,
) -> AnyElement {
    match theme {
        PlayerTheme::Ink => ink_art(artwork, size, p, style),
        PlayerTheme::Cyber => cyber_art(artwork, size, p, style),
        PlayerTheme::Dj => dj_art(artwork, size, p, style),
        PlayerTheme::Vapor => vapor_art(artwork, size, p, style),
        PlayerTheme::Classic => cover::cover(artwork, size, 8., p),
    }
}

fn ink_art(artwork: Option<&Arc<Image>>, size: f32, p: &Palette, style: &Style) -> AnyElement {
    let gold = style.accent2;
    div()
        .relative()
        .flex_none()
        .size(px(size + 12.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .absolute()
                .size(px(size + 10.))
                .rounded_full()
                .border_1()
                .border_color(Rgba { a: 0.22, ..gold }.hsla()),
        )
        .child(
            div()
                .size(px(size + 4.))
                .rounded_full()
                .border_1()
                .border_color(Rgba { a: 0.45, ..gold }.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(cover::cover(artwork, size, size / 2., p)),
        )
        .child(
            div()
                .absolute()
                .right(px(0.))
                .bottom(px(0.))
                .size(px(32.))
                .rounded(px(4.))
                .border_1()
                .border_color(style.accent.hsla())
                .bg(style.accent.hsla())
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.))
                .text_color(player_theme::rgb(0xf6e9cf).hsla())
                .font_family("Noto Serif CJK SC")
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .line_height(px(10.))
                        .child("听")
                        .child("雨"),
                ),
        )
        .into_any_element()
}

fn cyber_art(artwork: Option<&Arc<Image>>, size: f32, p: &Palette, style: &Style) -> AnyElement {
    let cyan = style.accent;
    let mut city = div()
        .absolute()
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .flex()
        .items_end()
        .gap(px(2.));
    for height in [10., 22., 8., 28., 16., 24., 12., 19.] {
        city = city.child(
            div()
                .flex_1()
                .h(px(height))
                .bg(Rgba {
                    r: 0.02,
                    g: 0.05,
                    b: 0.09,
                    a: 0.62,
                }
                .hsla())
                .border_t_1()
                .border_color(Rgba { a: 0.5, ..cyan }.hsla()),
        );
    }
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .border_1()
        .border_color(Rgba { a: 0.52, ..cyan }.hsla())
        .child(cover::cover(artwork, size - 2., 0., p))
        .child(
            div()
                .absolute()
                .left(px(0.))
                .right(px(0.))
                .top(px(size * 0.36))
                .h(px(7.))
                .bg(Rgba {
                    a: 0.42,
                    ..style.accent2
                }
                .hsla()),
        )
        .child(city)
        .child(
            div()
                .absolute()
                .left(px(5.))
                .bottom(px(5.))
                .text_size(px(7.))
                .font_family(player_theme::mono_family())
                .text_color(
                    Rgba {
                        a: 0.75,
                        ..player_theme::rgb(0xdcffff)
                    }
                    .hsla(),
                )
                .child("CAM_04"),
        )
        .child(
            div()
                .absolute()
                .left(px(-3.))
                .top(px(-3.))
                .size(px(14.))
                .border_t_1()
                .border_l_1()
                .border_color(style.accent2.hsla()),
        )
        .child(
            div()
                .absolute()
                .right(px(-3.))
                .bottom(px(-3.))
                .size(px(14.))
                .border_b_1()
                .border_r_1()
                .border_color(style.accent2.hsla()),
        )
        .into_any_element()
}

fn dj_art(artwork: Option<&Arc<Image>>, size: f32, p: &Palette, style: &Style) -> AnyElement {
    let vinyl = size * 0.96;
    let label = size * 0.52;
    let ring = Rgba {
        r: 1.,
        g: 1.,
        b: 1.,
        a: 0.08,
    };
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .absolute()
                .left(px(0.))
                .top(px(size * 0.04))
                .size(px(vinyl))
                .rounded_full()
                .bg(Rgba {
                    r: 0.043,
                    g: 0.043,
                    b: 0.05,
                    a: 1.,
                }
                .hsla())
                .border_1()
                .border_color(ring.hsla())
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .size(px(vinyl * 0.82))
                        .rounded_full()
                        .border_1()
                        .border_color(
                            Rgba {
                                r: 1.,
                                g: 1.,
                                b: 1.,
                                a: 0.06,
                            }
                            .hsla(),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .size(px(vinyl * 0.68))
                        .rounded_full()
                        .border_1()
                        .border_color(
                            Rgba {
                                r: 1.,
                                g: 1.,
                                b: 1.,
                                a: 0.055,
                            }
                            .hsla(),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .size(px(vinyl * 0.56))
                        .rounded_full()
                        .border_1()
                        .border_color(
                            Rgba {
                                a: 0.30,
                                ..style.accent
                            }
                            .hsla(),
                        ),
                ),
        )
        .child(
            div()
                .absolute()
                .left(px((size - label) / 2.))
                .top(px((size - label) / 2. + size * 0.04))
                .size(px(label))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .child(cover::cover(artwork, label - 2., (label - 2.) / 2., p))
                .child(
                    div().absolute().size(px(5.)).rounded_full().bg(Rgba {
                        r: 0.043,
                        g: 0.043,
                        b: 0.05,
                        a: 1.,
                    }
                    .hsla()),
                ),
        )
        .child(
            div()
                .absolute()
                .left(px(2.))
                .bottom(px(0.))
                .text_size(px(7.))
                .font_family(player_theme::mono_family())
                .text_color(
                    Rgba {
                        r: 1.,
                        g: 1.,
                        b: 1.,
                        a: 0.3,
                    }
                    .hsla(),
                )
                .child("A"),
        )
        .child(
            div()
                .absolute()
                .right(px(2.))
                .bottom(px(0.))
                .text_size(px(7.))
                .font_family(player_theme::mono_family())
                .text_color(
                    Rgba {
                        r: 1.,
                        g: 1.,
                        b: 1.,
                        a: 0.3,
                    }
                    .hsla(),
                )
                .child("B"),
        )
        .into_any_element()
}

fn vapor_art(artwork: Option<&Arc<Image>>, size: f32, p: &Palette, style: &Style) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .size(px(size + 4.))
        .rounded(px(7.))
        .bg(style.accent.hsla())
        .p(px(3.))
        .child(cover::cover(artwork, size, 4., p))
        .child(
            div()
                .absolute()
                .left(px(8.))
                .top(px(7.))
                .text_size(px(6.5))
                .font_family(player_theme::mono_family())
                .text_color(player_theme::rgb(0xffb3cf).hsla())
                .child("PLAY ▶"),
        )
        .child(
            div()
                .absolute()
                .right(px(8.))
                .bottom(px(7.))
                .text_size(px(6.5))
                .font_family(player_theme::mono_family())
                .text_color(
                    Rgba {
                        r: 1.,
                        g: 1.,
                        b: 1.,
                        a: 0.8,
                    }
                    .hsla(),
                )
                .child("00:00"),
        )
        .into_any_element()
}

fn ink_extras(style: &Style) -> Div {
    div()
        .w(px(150.))
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(2.))
                .font_family("Noto Serif CJK SC")
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(style.text.hsla())
                        .child("雨打芭蕉"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(style.text.hsla())
                        .child("一任阶前"),
                )
                .child(
                    div()
                        .text_size(px(9.))
                        .text_color(
                            Rgba {
                                a: 0.7,
                                ..style.muted
                            }
                            .hsla(),
                        )
                        .child("点滴到天明"),
                ),
        )
        .child(
            div()
                .size(px(44.))
                .border_2()
                .border_color(style.accent.hsla())
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .font_family("Noto Serif CJK SC")
                .text_size(px(13.))
                .text_color(style.accent.hsla())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .line_height(px(15.))
                        .child("听")
                        .child("雨"),
                ),
        )
}

fn cyber_extras(time: f32, playing: bool, style: &Style) -> Div {
    let cyan = style.accent;
    let dim = Rgba { a: 0.22, ..cyan };
    let label = Rgba { a: 0.55, ..cyan };
    div()
        .w(px(150.))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .justify_center()
        .gap(px(9.))
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(8.))
                .child(meter(
                    "BASS",
                    player_theme::level(2, time, playing),
                    cyan,
                    dim,
                    label,
                ))
                .child(meter(
                    "LOW",
                    player_theme::level(6, time, playing),
                    cyan,
                    dim,
                    label,
                ))
                .child(meter(
                    "MID",
                    player_theme::level(11, time, playing),
                    style.accent2,
                    dim,
                    label,
                ))
                .child(meter(
                    "HIGH",
                    player_theme::level(16, time, playing),
                    style.accent2,
                    dim,
                    label,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(1.))
                .text_size(px(7.5))
                .font_family(player_theme::mono_family())
                .text_color(label.hsla())
                .child("48.0 kHz · STEREO")
                .child("NET · ONLINE")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .size(px(4.5))
                                .rounded_full()
                                .bg(player_theme::rgb(0xb6ff3b).hsla()),
                        )
                        .child("LINK ACTIVE"),
                ),
        )
}

fn dj_extras(time: f32, playing: bool, style: &Style) -> Div {
    let amber = style.accent;
    let dim = Rgba { a: 0.22, ..amber };
    let label = Rgba { a: 0.6, ..amber };
    div()
        .w(px(158.))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .justify_center()
        .gap(px(7.))
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(11.))
                .child(meter(
                    "LOW",
                    player_theme::level(3, time, playing),
                    amber,
                    dim,
                    label,
                ))
                .child(meter(
                    "MID",
                    player_theme::level(9, time, playing),
                    amber,
                    dim,
                    label,
                ))
                .child(meter(
                    "HI",
                    player_theme::level(15, time, playing),
                    style.accent2,
                    dim,
                    label,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(
                    div()
                        .text_size(px(19.))
                        .font_weight(FontWeight::BOLD)
                        .font_family(player_theme::mono_family())
                        .text_color(player_theme::rgb(0xffd7ad).hsla())
                        .child("124"),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .text_size(px(7.))
                        .font_family(player_theme::mono_family())
                        .text_color(
                            Rgba {
                                a: 0.45,
                                ..player_theme::rgb(0xffffff)
                            }
                            .hsla(),
                        )
                        .child("BPM")
                        .child("DEEP HOUSE"),
                ),
        )
        .child(
            div()
                .text_size(px(7.5))
                .font_family(player_theme::mono_family())
                .text_color(
                    Rgba {
                        a: 0.42,
                        ..player_theme::rgb(0xffffff)
                    }
                    .hsla(),
                )
                .child("KEY 8A · +3.2%"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(7.5))
                .font_family(player_theme::mono_family())
                .text_color(player_theme::rgb(0xff5b52).hsla())
                .child(
                    div()
                        .size(px(5.))
                        .rounded_full()
                        .bg(player_theme::rgb(0xff5b52).hsla()),
                )
                .child("ON AIR"),
        )
}

fn vapor_extras(time: f32, _playing: bool, style: &Style) -> Div {
    let chrome = Rgba {
        r: 1.,
        g: 0.96,
        b: 0.92,
        a: 0.85,
    };
    let tick = time * 1.5;
    let render_reel = |offset: f32| {
        let angle = tick + offset;
        div()
            .relative()
            .size(px(22.))
            .rounded_full()
            .border_2()
            .border_color(
                Rgba {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 0.55,
                }
                .hsla(),
            )
            .bg(Rgba {
                r: 0.16,
                g: 0.08,
                b: 0.24,
                a: 0.55,
            }
            .hsla())
            .child(
                div()
                    .absolute()
                    .left(px(8. + angle.cos() * 6.))
                    .top(px(8. + angle.sin() * 6.))
                    .size(px(3.))
                    .rounded_full()
                    .bg(style.accent.hsla()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(8. + (angle + 2.1).cos() * 6.))
                    .top(px(8. + (angle + 2.1).sin() * 6.))
                    .size(px(3.))
                    .rounded_full()
                    .bg(style.accent2.hsla()),
            )
    };
    div()
        .w(px(150.))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .justify_center()
        .gap(px(5.))
        .child(
            div()
                .relative()
                .w(px(108.))
                .h(px(60.))
                .rounded(px(7.))
                .border_1()
                .border_color(
                    Rgba {
                        r: 1.,
                        g: 1.,
                        b: 1.,
                        a: 0.32,
                    }
                    .hsla(),
                )
                .bg(Rgba {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 0.10,
                }
                .hsla())
                .flex()
                .items_center()
                .justify_center()
                .gap(px(20.))
                .child(render_reel(0.))
                .child(render_reel(2.8))
                .child(
                    div()
                        .absolute()
                        .left(px(9.))
                        .top(px(7.))
                        .right(px(9.))
                        .h(px(1.))
                        .bg(Rgba {
                            r: 1.,
                            g: 1.,
                            b: 1.,
                            a: 0.3,
                        }
                        .hsla()),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .bottom(px(5.))
                        .text_size(px(6.5))
                        .font_family(player_theme::mono_family())
                        .text_color(
                            Rgba {
                                r: 1.,
                                g: 1.,
                                b: 1.,
                                a: 0.6,
                            }
                            .hsla(),
                        )
                        .child("ROMUS · C90"),
                ),
        )
        .child(
            div()
                .text_size(px(7.5))
                .font_family(player_theme::mono_family())
                .text_color(chrome.hsla())
                .child("STEREO · TYPE II"),
        )
        .child(
            div()
                .text_size(px(7.))
                .font_family(player_theme::mono_family())
                .text_color(Rgba { a: 0.55, ..chrome }.hsla())
                .child("SP 48kHz · 00:00"),
        )
        .child(
            div()
                .text_size(px(7.5))
                .font_family(player_theme::mono_family())
                .text_color(style.accent.hsla())
                .child("PLAY ▶"),
        )
}

fn meter(label: &'static str, value: f32, fill: Rgba, border: Rgba, label_color: Rgba) -> Div {
    let height = 56.;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(6.5))
                .font_family(player_theme::mono_family())
                .text_color(label_color.hsla())
                .child(label),
        )
        .child(
            div()
                .relative()
                .w(px(9.))
                .h(px(height))
                .border_1()
                .border_color(border.hsla())
                .bg(Rgba {
                    r: 0.02,
                    g: 0.03,
                    b: 0.06,
                    a: 0.22,
                }
                .hsla())
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .right(px(0.))
                        .bottom(px(0.))
                        .h(px((value.clamp(0., 1.) * (height - 2.)).max(2.)))
                        .bg(fill.hsla()),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn themed_icon_button<F>(
    id: &'static str,
    icon: IconName,
    active: bool,
    theme: PlayerTheme,
    style: Style,
    size: f32,
    icon_size: f32,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let (radius, bg, border, hover) = match theme {
        PlayerTheme::Ink => (
            size / 2.,
            if active { style.accent } else { style.control },
            if active { style.accent } else { style.border },
            Rgba {
                r: 0.47,
                g: 0.37,
                b: 0.22,
                a: 0.10,
            },
        ),
        PlayerTheme::Cyber => (
            2.,
            if active {
                Rgba {
                    a: 0.18,
                    ..style.accent
                }
            } else {
                Rgba {
                    a: 0.05,
                    ..style.accent
                }
            },
            Rgba {
                a: if active { 0.85 } else { 0.26 },
                ..style.accent
            },
            Rgba {
                a: 0.14,
                ..style.accent
            },
        ),
        PlayerTheme::Dj => (
            size / 2.,
            if active {
                Rgba {
                    a: 0.18,
                    ..style.accent
                }
            } else {
                Rgba {
                    a: 0.02,
                    ..style.accent
                }
            },
            if active {
                Rgba {
                    a: 0.55,
                    ..style.accent
                }
            } else {
                Rgba::default()
            },
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 0.08,
            },
        ),
        PlayerTheme::Vapor => (
            7.,
            if active {
                style.accent
            } else {
                Rgba {
                    r: 0.96,
                    g: 0.94,
                    b: 0.98,
                    a: 0.92,
                }
            },
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 0.35,
            },
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 1.,
            },
        ),
        PlayerTheme::Classic => (size / 2., style.control, style.border, style.control),
    };
    let fg = if active {
        match theme {
            PlayerTheme::Ink => player_theme::rgb(0xf7ecd2),
            PlayerTheme::Vapor => player_theme::rgb(0xffffff),
            _ => style.accent,
        }
    } else {
        style.control_text
    };
    div()
        .id(id)
        .flex_none()
        .size(px(size))
        .rounded(px(radius))
        .bg(bg.hsla())
        .border_1()
        .border_color(border.hsla())
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |button| button.bg(hover.hsla()))
        .on_click(on_click)
        .child(icons::icon(icon, icon_size, fg.hsla()))
}

/// A compact version of the theme play button for the floating player.
pub(crate) fn compact_play_button<F>(
    id: &'static str,
    theme: PlayerTheme,
    style: Style,
    playing: bool,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let icon = if playing {
        IconName::Pause
    } else {
        IconName::Play
    };
    let (radius, bg, fg, border) = match theme {
        PlayerTheme::Ink => (
            19.,
            style.accent,
            player_theme::rgb(0xf7ecd2),
            Rgba {
                a: 0.45,
                ..style.accent2
            },
        ),
        PlayerTheme::Cyber => (
            3.,
            Rgba {
                a: 0.18,
                ..style.accent
            },
            player_theme::rgb(0xf2ffff),
            Rgba {
                a: 0.7,
                ..style.accent
            },
        ),
        PlayerTheme::Dj => (
            19.,
            style.accent,
            player_theme::rgb(0x1a0f05),
            Rgba {
                a: 0.3,
                ..style.accent
            },
        ),
        PlayerTheme::Vapor => (
            19.,
            Rgba {
                r: 1.,
                g: 0.68,
                b: 0.85,
                a: 1.,
            },
            player_theme::rgb(0x241033),
            Rgba {
                r: 1.,
                g: 1.,
                b: 1.,
                a: 0.55,
            },
        ),
        PlayerTheme::Classic => (
            19.,
            style.accent,
            player_theme::rgb(0xffffff),
            Rgba::default(),
        ),
    };
    div()
        .id(id)
        .flex_none()
        .size(px(38.))
        .rounded(px(radius))
        .bg(Hsla::from(bg))
        .border_1()
        .border_color(Hsla::from(border))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_click(on_click)
        .child(icons::icon(icon, 16., Hsla::from(fg)))
}

pub(crate) fn play_button<F>(
    id: &'static str,
    theme: PlayerTheme,
    style: Style,
    playing: bool,
    enabled: bool,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let icon = if playing {
        IconName::Pause
    } else {
        IconName::Play
    };
    let core: AnyElement = match theme {
        PlayerTheme::Ink => div()
            .size(px(40.))
            .rounded_full()
            .bg(style.accent.hsla())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(icon, 17., player_theme::rgb(0xf7ecd2).hsla()))
            .into_any_element(),
        PlayerTheme::Cyber => div()
            .size(px(42.))
            .rounded(px(2.))
            .border_1()
            .border_color(
                Rgba {
                    a: 0.7,
                    ..style.accent
                }
                .hsla(),
            )
            .bg(Rgba {
                a: 0.16,
                ..style.accent
            }
            .hsla())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(icon, 17., player_theme::rgb(0xf2ffff).hsla()))
            .into_any_element(),
        PlayerTheme::Dj => div()
            .size(px(46.))
            .rounded_full()
            .bg(style.accent.hsla())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(icon, 19., player_theme::rgb(0x1a0f05).hsla()))
            .into_any_element(),
        PlayerTheme::Vapor => div()
            .size(px(42.))
            .rounded_full()
            .bg(Rgba {
                r: 1.,
                g: 0.68,
                b: 0.85,
                a: 1.,
            }
            .hsla())
            .border_1()
            .border_color(
                Rgba {
                    r: 1.,
                    g: 1.,
                    b: 1.,
                    a: 0.6,
                }
                .hsla(),
            )
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(icon, 17., player_theme::rgb(0x241033).hsla()))
            .into_any_element(),
        PlayerTheme::Classic => div()
            .size(px(40.))
            .rounded_full()
            .bg(style.accent.hsla())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::icon(icon, 17., player_theme::rgb(0xffffff).hsla()))
            .into_any_element(),
    };
    let outer = match theme {
        PlayerTheme::Ink => 50.,
        PlayerTheme::Cyber => 48.,
        PlayerTheme::Dj => 54.,
        PlayerTheme::Vapor => 48.,
        PlayerTheme::Classic => 44.,
    };
    let ring = match theme {
        PlayerTheme::Ink => Rgba {
            a: 0.38,
            ..style.accent2
        },
        PlayerTheme::Cyber => Rgba {
            a: 0.22,
            ..style.accent
        },
        PlayerTheme::Dj => Rgba {
            a: 0.16,
            ..style.accent
        },
        PlayerTheme::Vapor => Rgba {
            a: 0.18,
            ..style.accent
        },
        PlayerTheme::Classic => Rgba::default(),
    };
    let hover = match theme {
        PlayerTheme::Dj => Rgba {
            a: 0.14,
            ..style.accent
        },
        PlayerTheme::Vapor => Rgba {
            r: 1.,
            g: 0.9,
            b: 0.96,
            a: 0.25,
        },
        _ => Rgba {
            a: 0.08,
            ..style.accent
        },
    };
    div()
        .id(id)
        .flex_none()
        .size(px(outer))
        .rounded_full()
        .border_1()
        .border_color(ring.hsla())
        .flex()
        .items_center()
        .justify_center()
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(move |button| button.bg(hover.hsla()))
                .on_click(on_click)
        })
        .when(!enabled, |button| button.opacity(0.55))
        .child(core)
}
