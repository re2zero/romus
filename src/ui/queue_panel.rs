//! "Play queue" side panel: current track plus what plays next.

use dtk_gpui::theme::Palette;
use gpui_kit::{
    AnyElement, App, Entity, IntoElement, ParentElement, Styled, div,
    prelude::*, px,
};

use crate::{
    i18n::tr,
    state::{PlaybackController, RepeatMode},
    ui::{icons::IconName, theme, widgets},
};

pub fn render(playback: &Entity<PlaybackController>, p: &Palette, cx: &App) -> AnyElement {
    let queue = playback.read(cx).queue.clone();
    let playing_key = queue.current_key();
    let count = queue.items.len();

    let clear = {
        let playback = playback.clone();
        widgets::text_button("queue-clear-up-next", tr("Clear", "清空"), p, move |_, _, cx| {
            playback.update(cx, |playback, cx| playback.clear_up_next(cx));
        })
    };

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(16.))
        .h(px(52.))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(8.))
                .child(widgets::section_title(p, tr("Play queue", "播放队列")))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted(p))
                        .child(format!("{count}")),
                ),
        )
        .child(clear);

    let rows = queue
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let key = item.key;
            let selected = playing_key == Some(key);
            let title: gpui_kit::SharedString = item
                .track
                .title
                .clone()
                .unwrap_or_else(|| crate::ui::strings::untitled().to_owned())
                .into();
            let artist: gpui_kit::SharedString = item
                .track
                .artist
                .clone()
                .unwrap_or_else(|| crate::ui::strings::unknown_artist().to_owned())
                .into();
            let duration = theme::format_millis(item.track.duration_ms);
            let hint = if selected {
                theme::accent(p)
            } else {
                theme::muted(p)
            };
            let hover = theme::hover_background(p);
            let playback_row = playback.clone();
            let playback_remove = playback.clone();
            div()
                .id(("queue-row", index))
                .h(px(48.))
                .px(px(16.))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .when(selected, |row| {
                    row.bg(crate::ui::theme::overlay(p, 0.06))
                })
                .hover(move |row| row.bg(hover))
                .on_click(move |_, _, cx| {
                    playback_row.update(cx, |playback, cx| playback.play_queue_key(key, cx));
                })
                .child(
                    div()
                        .w(px(18.))
                        .flex_none()
                        .text_size(px(11.))
                        .text_color(hint)
                        .child(if selected {
                            "▶".to_owned()
                        } else {
                            format!("{}", index + 1)
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .text_color(if selected {
                                    theme::accent(p)
                                } else {
                                    theme::text(p)
                                })
                                .child(title),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(theme::muted(p))
                                .child(artist),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(11.))
                        .text_color(theme::muted(p))
                        .child(duration),
                )
                .child(
                    div()
                        .id(("queue-remove", index))
                        .size(px(22.))
                        .flex_none()
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |button| button.bg(hover))
                        .on_click(move |_, _, cx| {
                            playback_remove
                                .update(cx, |playback, cx| playback.remove_queue_key(key, cx));
                        })
                        .child(crate::ui::icons::icon(
                            IconName::X,
                            12.,
                            theme::muted(p),
                        )),
                )
                .into_any_element()
        })
        .collect::<Vec<_>>();

    let mode = match queue.repeat {
        RepeatMode::Off => tr("Repeat off", "循环关闭"),
        RepeatMode::All => tr("Repeat all", "列表循环"),
        RepeatMode::One => tr("Repeat one", "单曲循环"),
    };
    let footer = div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(16.))
        .h(px(40.))
        .border_t_1()
        .border_color(theme::separator(p))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(theme::muted(p))
                .child(if queue.shuffle {
                    tr("Shuffle on", "随机播放")
                } else {
                    mode
                }),
        );

    let body: AnyElement = if queue.items.is_empty() {
        widgets::empty_state(p, IconName::ListMusic, tr("The queue is empty", "播放队列为空"))
            .into_any_element()
    } else {
        div()
            .id("queue-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows)
            .into_any_element()
    };

    div()
        .w(px(theme::PANEL_WIDTH))
        .flex_shrink_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(p.window().to_hsla())
        .child(header)
        .child(widgets::divider(p))
        .child(body)
        .child(footer)
        .into_any_element()
}
