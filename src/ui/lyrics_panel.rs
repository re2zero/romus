//! "Lyrics" side panel: the current track's lyrics with the active line
//! highlighted. Synced lines seek on click.

use dtk_gpui::theme::Palette;
use gpui_kit::{
    AnyElement, Entity, IntoElement, ParentElement, Styled, div, prelude::*, px,
};

use crate::{
    domain::PlaybackState,
    i18n::tr,
    state::PlaybackController,
    ui::{icons::IconName, theme, widgets},
};

pub fn render(
    snapshot: &PlaybackState,
    playback: &Entity<PlaybackController>,
    p: &Palette,
) -> AnyElement {
    let lyrics = &snapshot.track.lyrics;
    let position = snapshot.timeline.position();
    let active = lyrics.active_index(position);

    let header = div()
        .flex()
        .items_center()
        .px(px(16.))
        .h(px(52.))
        .child(widgets::section_title(p, tr("Lyrics", "歌词")));

    let body: AnyElement = if lyrics.lines.is_empty() {
        widgets::empty_state(
            p,
            IconName::MicVocal,
            tr("No lyrics for this track", "当前歌曲没有歌词"),
        )
        .into_any_element()
    } else {
        let rows = lyrics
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
                    .id(("lyrics-line", index))
                    .px(px(16.))
                    .py(px(7.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .when(selected, |row| {
                        row.bg(crate::ui::theme::overlay(p, 0.06))
                    })
                    .when_some(start, |row, start| {
                        row.cursor_pointer().on_click(move |_, _, cx| {
                            playback.update(cx, |playback, cx| {
                                playback.seek_to(start, cx)
                            });
                        })
                    })
                    .child(
                        div()
                            .text_size(px(if selected { 15. } else { 13. }))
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
                                .text_size(px(12.))
                                .text_color(theme::muted(p))
                                .child(translation),
                        )
                    })
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        div()
            .id("lyrics-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .py(px(8.))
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
        .into_any_element()
}
