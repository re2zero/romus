//! Small shared building blocks for the DTK application pages.

use std::{cell::Cell, rc::Rc, sync::Arc};

use dtk_gpui::theme::Palette;
use gpui_kit::{
    AnyElement, ClickEvent, Div, ElementId, Hsla, Image, ImageSource, ObjectFit, Pixels, Point,
    SharedString, Stateful, StyledImage, Window, canvas, div, img, linear_color_stop,
    linear_gradient, prelude::*, px,
};

use super::{
    icons::{self, IconName},
    strings, theme,
};

/// A flat square icon button with a hover wash (DTK DIconButton, flat style).
pub fn icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    size: f32,
    color: Hsla,
    hover: Hsla,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(size + 12.))
        .flex_none()
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |button| button.bg(hover))
        .on_click(on_click)
        .child(icons::icon(name, size, color))
}

/// The labeled back button shared by every detail page.
pub fn back_button(
    id: impl Into<ElementId>,
    p: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let color = theme::text(p);
    let hover = theme::hover_background(p);
    div()
        .id(id)
        .h(px(32.))
        .px(px(10.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .gap(px(4.))
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(color)
        .hover(move |button| button.bg(hover))
        .on_click(on_click)
        .child(icons::icon(IconName::ArrowLeft, 16., color))
        .child(strings::back())
}

/// Detail-page skeleton: a fixed back toolbar above a scrolling content column.
/// The category label sits centered on the same row as the back button.
pub fn detail_page(
    id: impl Into<ElementId>,
    p: &Palette,
    back: AnyElement,
    label: Option<SharedString>,
    content: Vec<AnyElement>,
) -> AnyElement {
    detail_page_with_trailing(id, p, back, label, None, content)
}

/// Like [`detail_page`], with an extra control pinned to the toolbar's right
/// edge (e.g. a per-page track filter).
pub fn detail_page_with_trailing(
    id: impl Into<ElementId>,
    p: &Palette,
    back: AnyElement,
    label: Option<SharedString>,
    trailing: Option<AnyElement>,
    content: Vec<AnyElement>,
) -> AnyElement {
    let trailing = trailing.map(|trailing| {
        div()
            .absolute()
            .right(px(0.))
            .top(px(0.))
            .bottom(px(0.))
            .flex()
            .items_center()
            .child(trailing)
    });
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .relative()
                .flex_none()
                .h(px(32.))
                .mx(px(theme::PAGE_PAD))
                .mt(px(theme::PAGE_PAD))
                .mb(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .when_some(label, |row, label| {
                    row.child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme::muted(p))
                            .child(label),
                    )
                })
                .when_some(trailing, |row, trailing| row.child(trailing))
                .child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .bottom(px(0.))
                        .flex()
                        .items_center()
                        .child(back),
                ),
        )
        .child(
            div().id(id).flex_1().min_h_0().overflow_y_scroll().child(
                div()
                    .w_full()
                    .px(px(theme::PAGE_PAD))
                    .pb(px(theme::PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .children(content),
            ),
        )
        .into_any_element()
}

/// Standard hero header used by album, artist and playlist detail pages.
#[allow(clippy::too_many_arguments)]
pub fn detail_header(
    p: &Palette,
    cover: AnyElement,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    description: Option<SharedString>,
    meta: Option<SharedString>,
    actions: Vec<AnyElement>,
) -> Div {
    let meta = meta.map(|meta| {
        div()
            .text_size(px(12.))
            .text_color(theme::muted(p))
            .child(meta)
            .into_any_element()
    });
    detail_header_with_meta(p, None, cover, title, subtitle, description, meta, actions)
}

/// [`detail_header`] with a caller-composed metadata row (e.g. stat pills).
///
/// `artwork` paints a cover-derived color wash behind the hero: the cover is
/// stretched across the band at low opacity and the page color is faded back
/// in from left and bottom, approximating the reference UI's tinted header.
/// Actions sit at the bottom-right of the band.
#[allow(clippy::too_many_arguments)]
pub fn detail_header_with_meta(
    p: &Palette,
    artwork: Option<Arc<Image>>,
    cover: AnyElement,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    description: Option<SharedString>,
    meta: Option<AnyElement>,
    actions: Vec<AnyElement>,
) -> Div {
    let scrim = |alpha: f32| {
        let mut color = p.window().to_hsla();
        color.a = alpha;
        color
    };
    let info = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .truncate()
                .text_size(px(30.))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(theme::title(p))
                .child(title.into()),
        )
        .when_some(subtitle, |column, subtitle| {
            column.child(
                div()
                    .truncate()
                    .text_size(px(14.))
                    .text_color(theme::text(p))
                    .child(subtitle),
            )
        })
        .when_some(description, |column, description| {
            column.child(
                div()
                    .max_h(px(40.))
                    .overflow_hidden()
                    .text_size(px(13.))
                    .text_color(theme::muted(p))
                    .child(description),
            )
        })
        .when_some(meta, |column, meta| column.child(meta));

    let row = div()
        .flex()
        .gap(px(22.))
        .child(cover)
        .child(info)
        .when(!actions.is_empty(), |row| {
            row.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .children(actions),
                    ),
            )
        });

    div()
        .relative()
        .mx(px(-theme::PAGE_PAD))
        .px(px(theme::PAGE_PAD))
        .py(px(16.))
        .overflow_hidden()
        .when_some(artwork, |band, artwork| {
            band.child(
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        img(ImageSource::Image(artwork))
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .opacity(0.32),
                    ),
            )
            .child(
                div().absolute().inset_0().bg(linear_gradient(
                    180.,
                    linear_color_stop(scrim(0.06), 0.),
                    linear_color_stop(scrim(0.96), 1.),
                )),
            )
            .child(
                div().absolute().inset_0().bg(linear_gradient(
                    90.,
                    linear_color_stop(scrim(0.55), 0.),
                    linear_color_stop(scrim(0.0), 0.72),
                )),
            )
        })
        .child(row)
}

/// The round accent play/pause button used in the player bar.
pub fn transport_button(
    id: impl Into<ElementId>,
    name: IconName,
    diameter: f32,
    p: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let icon_size = diameter * 0.44;
    let hover = dtk_gpui::theme::adjust_lightness(
        p.highlight(),
        if p.color_type.is_dark() { 8 } else { -6 },
    )
    .to_hsla();
    div()
        .id(id)
        .size(px(diameter))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(theme::accent(p))
        .hover(move |button| button.bg(hover))
        .on_click(on_click)
        .child(icons::on_accent(p, name, icon_size))
}

/// Primary text button drawn with the DTK accent color.
pub fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    p: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let accent = theme::accent(p);
    let hover = theme::hover_background(p);
    div()
        .id(id)
        .h(px(32.))
        .px(px(12.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(accent)
        .hover(move |button| button.bg(hover))
        .on_click(on_click)
        .child(label.into())
}

/// A flat DTK text button with a leading icon and a dropdown chevron.
///
/// `on_open` receives the button's bottom-right corner so its menu can hang
/// below the button and align with its right edge.
pub fn dropdown_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
    p: &Palette,
    on_open: impl Fn(Point<Pixels>, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let hover = theme::hover_background(p);
    let anchor: Rc<Cell<Option<Point<Pixels>>>> = Rc::new(Cell::new(None));
    let paint_anchor = anchor.clone();
    let on_open = Rc::new(on_open);
    div()
        .id(id)
        .relative()
        .h(px(32.))
        .px(px(10.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(theme::text(p))
        .hover(move |button| button.bg(hover))
        .on_mouse_down(gpui_kit::MouseButton::Left, move |event, window, cx| {
            let anchor = anchor.get().unwrap_or(event.position);
            on_open(anchor, window, cx);
        })
        .child(icons::icon(icon, 15., theme::muted(p)))
        .child(label.into())
        .child(icons::icon(IconName::ChevronDown, 13., theme::muted(p)))
        .child(
            div().absolute().inset_0().child(canvas(
                move |bounds, _, _| {
                    // The absolute wrapper reports the row's width but a zero
                    // height, so the fixed 32 px button height completes the
                    // bottom-right anchor.
                    paint_anchor.set(Some(Point::new(
                        bounds.right(),
                        bounds.origin.y + px(32.),
                    )));
                },
                |_, _, _, _| {},
            )),
        )
}

pub fn section_title(p: &Palette, label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(15.))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(theme::title(p))
        .child(label.into())
}

pub fn page_title(p: &Palette, label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(26.))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(theme::title(p))
        .child(label.into())
}

pub fn page_subtitle(p: &Palette, label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(theme::muted(p))
        .child(label.into())
}

pub fn empty_state(p: &Palette, name: IconName, label: impl Into<SharedString>) -> Div {
    div()
        .w_full()
        .py(px(64.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .child(icons::icon(name, 36., theme::muted(p)))
        .child(
            div()
                .text_size(px(14.))
                .text_color(theme::muted(p))
                .child(label.into()),
        )
}

pub fn divider(p: &Palette) -> Div {
    div().h(px(1.)).w_full().bg(theme::separator(p))
}

pub fn vertical_divider(p: &Palette) -> Div {
    div().w(px(1.)).h_full().flex_none().bg(theme::separator(p))
}

/// A small pill used for metadata and filters.
pub fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    p: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let hover = theme::hover_background(p);
    div()
        .id(id)
        .h(px(28.))
        .px(px(14.))
        .rounded_full()
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(if selected {
            theme::on_accent(p)
        } else {
            theme::text(p)
        })
        .bg(if selected {
            theme::accent(p)
        } else {
            theme::card_background(p)
        })
        .when(!selected, |chip| chip.hover(move |chip| chip.bg(hover)))
        .on_click(on_click)
        .child(label.into())
}

/// A rounded metadata badge (e.g. "无损").
pub fn badge(label: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .h(px(20.))
        .px(px(7.))
        .rounded(px(4.))
        .flex()
        .items_center()
        .text_size(px(11.))
        .text_color(theme::muted(p))
        .border_1()
        .border_color(theme::separator(p))
        .child(label.into())
}

/// A filled pill used for playlist statistics (count, duration, artists…).
pub fn stat_pill(label: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .h(px(26.))
        .px(px(12.))
        .rounded_full()
        .flex()
        .items_center()
        .text_size(px(12.))
        .text_color(theme::text(p))
        .bg(theme::overlay(p, 0.08))
        .child(label.into())
}
