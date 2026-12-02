//! Reusable DTK-styled track table.

use std::rc::Rc;

use dtk_gpui::theme::Palette;
use gpui_kit::{
    App, ClickEvent, Div, IntoElement, MouseButton, Pixels, Point, SharedString, Window, div,
    prelude::*, px,
};

use crate::{
    i18n::tr,
    services::api::TrackResponse,
    ui::{icons::IconName, strings, theme},
};

use super::icons;

pub type PlayHandler = Rc<dyn Fn(TrackResponse, &mut Window, &mut App) + 'static>;
pub type MenuHandler = Rc<dyn Fn(TrackResponse, Point<Pixels>, &mut Window, &mut App) + 'static>;

pub struct TrackTable<'a> {
    tracks: &'a [TrackResponse],
    current_id: Option<&'a str>,
    show_album: bool,
    show_index: bool,
    id_prefix: SharedString,
    on_play: PlayHandler,
    on_menu: MenuHandler,
}

impl<'a> TrackTable<'a> {
    pub fn new(
        tracks: &'a [TrackResponse],
        current_id: Option<&'a str>,
        on_play: PlayHandler,
        on_menu: MenuHandler,
    ) -> Self {
        Self {
            tracks,
            current_id,
            show_album: true,
            show_index: true,
            id_prefix: SharedString::from("track"),
            on_play,
            on_menu,
        }
    }

    pub fn show_album(mut self, show: bool) -> Self {
        self.show_album = show;
        self
    }

    pub fn show_index(mut self, show: bool) -> Self {
        self.show_index = show;
        self
    }

    /// Prefixes the element ids so several tables can coexist in one page.
    pub fn id_prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.id_prefix = prefix.into();
        self
    }

    pub fn render(&self, p: &Palette) -> Div {
        let mut list = div().w_full().flex().flex_col();
        list = list.child(header(p, self.show_album, self.show_index));
        for (index, track) in self.tracks.iter().enumerate() {
            list = list.child(row(
                index,
                track,
                self.current_id,
                self.show_album,
                self.show_index,
                &self.id_prefix,
                p,
                self.on_play.clone(),
                self.on_menu.clone(),
            ));
        }
        list
    }
}

fn header(p: &Palette, show_album: bool, show_index: bool) -> Div {
    div()
        .h(px(32.))
        .px(px(10.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(theme::separator(p))
        .text_size(px(12.))
        .text_color(theme::muted(p))
        .when(show_index, |header| {
            header.child(div().w(px(34.)).child("#"))
        })
        .child(div().flex_1().min_w_0().child(tr("Title", "标题")))
        .child(div().w(px(180.)).px(px(10.)).child(strings::artist()))
        .when(show_album, |header| {
            header.child(div().w(px(200.)).px(px(10.)).child(strings::album()))
        })
        .child(
            div()
                .w(px(64.))
                .text_align(gpui_kit::TextAlign::Right)
                .child(strings::time()),
        )
        .child(div().w(px(36.)))
}

#[allow(clippy::too_many_arguments)]
fn row(
    index: usize,
    track: &TrackResponse,
    current_id: Option<&str>,
    show_album: bool,
    show_index: bool,
    id_prefix: &SharedString,
    p: &Palette,
    on_play: PlayHandler,
    on_menu: MenuHandler,
) -> impl IntoElement {
    let track = track.clone();
    let title: SharedString = track
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| strings::untitled())
        .to_owned()
        .into();
    let artist: SharedString = track
        .artist
        .as_deref()
        .filter(|artist| !artist.trim().is_empty())
        .unwrap_or_else(|| strings::unknown_artist())
        .to_owned()
        .into();
    let album: SharedString = track
        .album
        .as_deref()
        .filter(|album| !album.trim().is_empty())
        .unwrap_or("—")
        .to_owned()
        .into();
    let duration = theme::format_millis(track.duration_ms);

    let playing = current_id.is_some_and(|id| id == track.id);
    let hover = theme::hover_background(p);
    let accent = theme::accent(p);
    let text = if playing { accent } else { theme::text(p) };
    let muted = theme::muted(p);

    let play_track = track.clone();
    let menu_track = track.clone();
    let more_track = track.clone();
    let play = on_play.clone();
    let more = on_menu.clone();
    let row_id = SharedString::from(format!("{id_prefix}-row-{index}"));
    let more_id = SharedString::from(format!("{id_prefix}-more-{index}"));
    let row_group = SharedString::from(format!("{id_prefix}-track-row-{index}"));

    div()
        .id(row_id)
        .group(row_group.clone())
        .relative()
        .h(px(40.))
        .px(px(10.))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(13.))
        .hover(move |row| row.bg(hover))
        .on_click(move |_: &ClickEvent, window, cx| play(play_track.clone(), window, cx))
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            more(menu_track.clone(), event.position, window, cx);
        })
        .when(show_index, |row| {
            row.child(
                div()
                    .w(px(34.))
                    .flex_shrink_0()
                    .text_color(if playing { accent } else { muted })
                    .when(playing, |cell| {
                        cell.child(icons::icon(IconName::Volume2, 14., accent))
                    })
                    .when(!playing, |cell| cell.child((index + 1).to_string())),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().truncate().text_color(text).child(title))
                .when(track.favorite, |cell| {
                    cell.child(icons::icon(IconName::Heart, 13., accent))
                }),
        )
        .child(
            div()
                .w(px(180.))
                .flex_shrink_0()
                .px(px(10.))
                .truncate()
                .text_color(muted)
                .child(artist),
        )
        .when(show_album, |row| {
            row.child(
                div()
                    .w(px(200.))
                    .flex_shrink_0()
                    .px(px(10.))
                    .truncate()
                    .text_color(muted)
                    .child(album),
            )
        })
        .child(
            div()
                .w(px(64.))
                .flex_shrink_0()
                .text_align(gpui_kit::TextAlign::Right)
                .text_color(muted)
                .child(duration),
        )
        .child(
            div()
                .w(px(36.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child({
                    let more_on_button = on_menu.clone();
                    div()
                        .id(more_id)
                        .size(px(28.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.)
                        .group_hover(row_group, |button| button.opacity(1.))
                        .hover(move |button| button.bg(hover))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            more_on_button(more_track.clone(), event.position, window, cx);
                            cx.stop_propagation();
                        })
                        .child(icons::icon(IconName::EllipsisVertical, 15., muted))
                }),
        )
}
