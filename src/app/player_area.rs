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
    /// True while the shell drags the player's top edge; suppress seek/hover
    /// handling so the resize gesture cannot scrub the track.
    resizing: bool,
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
            resizing: false,
        }
    }

    pub(crate) fn set_resizing(&mut self, resizing: bool) {
        self.resizing = resizing;
    }

    fn seek_at(&self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.resizing {
            return;
        }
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
        let (theme_mode, player_height, background, accent) = cx
            .try_global::<crate::services::config::LoadedClientConfig>()
            .map(|config| {
                (
                    config.config.player_theme,
                    config.config.player_height,
                    config.config.player_background,
                    config.config.player_accent,
                )
            })
            .unwrap_or((
                PlayerTheme::default(),
                STAGE_HEIGHT,
                true,
                crate::services::config::PlayerAccent::default(),
            ));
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
        let skin = player_theme::Skin::new(theme_mode, background, accent);
        let style = skin.style();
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

        let cover_size = if compact { 48. } else { 56. };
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
            PlayerTheme::Ink => 18.,
            PlayerTheme::Cyber => 16.,
            PlayerTheme::Dj => 17.,
            PlayerTheme::Vapor => 17.,
            PlayerTheme::Classic => 14.,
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
            .when(trial, |row| row.child(widgets::badge(strings::trial(), &p)));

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
                    skin.accent_pair(),
                );
            },
        )
        .size_full();

        let progress_surface = div()
            .id("themed-progress")
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(PROGRESS_HEIGHT))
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
                if area.resizing {
                    return;
                }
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

        let progress_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(9.))
            .font_family(mono)
            .text_color(style.muted.hsla())
            .child(
                div()
                    .w(px(36.))
                    .flex_none()
                    .text_align(gpui_kit::TextAlign::Right)
                    .child(theme::format_duration(shown_position)),
            )
            .child(progress_surface)
            .child(
                div()
                    .w(px(36.))
                    .flex_none()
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
            .child(transport);

        let metadata = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(eyebrow)
            .child(title_row)
            .child(artist_row);

        let left = div()
            .w(px(player_theme::PLAYER_LEFT_WIDTH))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(art)
            .child(metadata)
            .child(like_button);

        let center = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_start()
            .pt(px(player_theme::player_content_top(player_height)))
            .gap(px(2.))
            .child(progress_row)
            .child(transport_row);

        let extras = channel_meters(theme_mode, time, playing, player_height, &style);

        let utilities = div()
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
            ));

        let right = div()
            .w(px(player_theme::PLAYER_RIGHT_WIDTH))
            .flex_none()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(10.))
            .child(extras)
            .child(utilities);

        let canvas = {
            let started = self.started;
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    player_theme::paint_player_stage(
                        skin,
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
            .h(px(player_height))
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
                    .gap(px(player_theme::PLAYER_CONTENT_GAP))
                    .px(px(player_theme::PLAYER_EDGE_PADDING))
                    .child(left)
                    .child(center)
                    .child(right),
            );

        if window.is_window_active() && !reduce_motion {
            window.request_animation_frame();
        }

        root.into_any_element()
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

fn channel_meters(
    theme: PlayerTheme,
    time: f32,
    playing: bool,
    player_height: f32,
    style: &Style,
) -> AnyElement {
    if matches!(theme, PlayerTheme::Classic) {
        return div().into_any_element();
    }
    let (bottom, top, label_color) = match theme {
        PlayerTheme::Ink => (style.accent2, style.accent, style.muted),
        PlayerTheme::Cyber => (style.accent, style.accent2, style.accent),
        PlayerTheme::Dj => (style.accent, player_theme::rgb(0xff4d3d), style.muted),
        PlayerTheme::Vapor => (style.accent2, style.accent, style.text),
        PlayerTheme::Classic => unreachable!(),
    };
    stereo_vu_element(
        time,
        playing,
        player_height,
        bottom,
        top,
        label_color,
        true,
    )
    .into_any_element()
}

/// Two-channel L/R VU meters shared by the themed player and the classic bar.
///
/// `dark_track` uses the dark translucent gauge used by the themed stages;
/// the classic bar passes false to blend with the DTK window background.
pub(crate) fn stereo_vu_element(
    time: f32,
    playing: bool,
    player_height: f32,
    bottom: Rgba,
    top: Rgba,
    label_color: Rgba,
    dark_track: bool,
) -> Div {
    let track_h = (player_height - 38.).clamp(34., 68.);
    let segments = (((track_h - 2.) / 5.).floor() as usize).max(4);
    let seg_h = ((track_h - 2. - (segments as f32 - 1.)) / segments as f32).max(1.);
    let track_bg = if dark_track {
        Rgba {
            r: 0.03,
            g: 0.02,
            b: 0.05,
            a: 0.30,
        }
    } else {
        Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.035,
        }
    };
    let meter = |index: usize, label: &'static str| {
        let level = player_theme::level(index, time, playing);
        let lit = (level * segments as f32).round() as usize;
        let mut track = div()
            .relative()
            .w(px(10.))
            .h(px(track_h))
            .p(px(1.))
            .border_1()
            .border_color(Rgba { a: 0.25, ..bottom }.hsla())
            .bg(track_bg.hsla())
            .flex()
            .flex_col()
            .gap(px(1.));
        for segment in 0..segments {
            let from_bottom = segments - 1 - segment;
            let lit_segment = from_bottom < lit;
            let k = from_bottom as f32 / (segments - 1) as f32;
            let color = mix_rgba(bottom, top, k);
            track = track.child(
                div()
                    .w_full()
                    .h(px(seg_h))
                    .rounded(px(0.5))
                    .bg(Rgba {
                        a: if lit_segment { 0.96 } else { 0.10 },
                        ..color
                    }
                    .hsla()),
            );
        }
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .child(track)
            .child(
                div()
                    .text_size(px(7.))
                    .font_family(player_theme::mono_family())
                    .text_color(Rgba { a: 0.7, ..label_color }.hsla())
                    .child(label),
            )
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(meter(3, "L"))
        .child(meter(9, "R"))
}

fn mix_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0., 1.);
    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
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
