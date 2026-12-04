//! Lightweight context menu overlay styled after DTK `QMenu`.
//!
//! The menu is a global entity so any page can open it at a window-space
//! position; the shell renders it above all pages.

use std::rc::Rc;

use dtk_gpui::theme::{ActiveDtkTheme, Palette};
use gpui_kit::{
    AnyElement, App, AppContext, BoxShadow, Context, ElementId, Entity, Global, IntoElement,
    MouseButton, Pixels, Point, Render, SharedString, Window, div, prelude::*, px,
    rgba,
};

use super::{icons::IconName, theme};

pub struct MenuItem {
    pub label: SharedString,
    pub icon: Option<IconName>,
    pub enabled: bool,
    pub danger: bool,
    pub checked: bool,
    /// Draws an empty checkbox for unchecked rows (used by column toggles).
    pub checkbox: bool,
    pub separator_before: bool,
    action: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl MenuItem {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            enabled: true,
            danger: false,
            checked: false,
            checkbox: false,
            separator_before: false,
            action: None,
        }
    }

    /// Marks the row as a checkbox: checked rows show a check, unchecked rows
    /// keep an aligned empty box.
    pub fn checkbox(mut self) -> Self {
        self.checkbox = true;
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn separator_before(mut self) -> Self {
        self.separator_before = true;
        self
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn on_select(mut self, action: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.action = Some(Rc::new(action));
        self
    }
}

pub struct ContextMenu {
    open: bool,
    position: Point<Pixels>,
    width: f32,
    /// Dropdowns hang below their anchor and line up with its right edge;
    /// context menus open down-right from the pointer.
    align_right: bool,
    items: Vec<MenuItem>,
}

impl ContextMenu {
    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.items.clear();
        cx.notify();
    }
}

impl Render for ContextMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let p = cx.dtk_palette().clone();
        let window_size = window.bounds().size;
        let width = self.width;
        let item_height = 32.0;
        let separators = self
            .items
            .iter()
            .filter(|item| item.separator_before)
            .count();
        let height = self.items.len() as f32 * item_height + separators as f32 * 9.0 + 12.0;
        let max_left = (window_size.width.as_f32() - width - 8.0).max(0.0);
        let max_top = (window_size.height.as_f32() - height - 8.0).max(0.0);
        let left = if self.align_right {
            self.position.x.as_f32() - width
        } else {
            self.position.x.as_f32()
        }
        .min(max_left)
        .max(0.0);
        let top = if self.align_right {
            self.position.y.as_f32() + 6.0
        } else {
            self.position.y.as_f32()
        }
        .min(max_top)
        .max(0.0);

        let dismiss = cx.entity().downgrade();
        let dismiss_right = dismiss.clone();
        let close_on_item = cx.entity().downgrade();

        let items = self
            .items
            .iter()
            .map(|item| {
                let label = item.label.clone();
                let enabled = item.enabled;
                let danger = item.danger;
                let checked = item.checked;
                let checkbox = item.checkbox;
                let icon = item.icon;
                let separator = item.separator_before;
                let action = item.action.clone();
                let close_on_item = close_on_item.clone();
                let p2 = p.clone();
                div()
                    .flex()
                    .flex_col()
                    .when(separator, |column| {
                        column.child(
                            div()
                                .h(px(9.))
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .h(px(1.))
                                        .mx(px(6.))
                                        .w_full()
                                        .bg(theme::separator(&p2)),
                                ),
                        )
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("menu-{label}")))
                            .h(px(item_height))
                            .mx(px(6.))
                            .px(px(10.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .text_color(if !enabled {
                                theme::muted(&p2)
                            } else if danger {
                                theme::danger(&p2)
                            } else {
                                theme::text(&p2)
                            })
                            .when(enabled, |row| {
                                let hover = theme::hover_background(&p2);
                                row.cursor_pointer().hover(move |row| row.bg(hover))
                            })
                            .when(checked, |row| {
                                row.child(super::icons::icon(
                                    IconName::Check,
                                    14.,
                                    theme::accent(&p2),
                                ))
                            })
                            .when(!checked && checkbox, |row| {
                                row.child(
                                    div()
                                        .size(px(14.))
                                        .flex_none()
                                        .rounded(px(3.))
                                        .border_1()
                                        .border_color(theme::separator(&p2)),
                                )
                            })
                            .when_some(icon.filter(|_| !checked), |row, icon| {
                                row.child(super::icons::icon(icon, 14., theme::muted(&p2)))
                            })
                            .child(div().flex_1().min_w_0().truncate().child(label))
                            .on_click(move |_, window, cx| {
                                if !enabled {
                                    return;
                                }
                                if let Some(menu) = close_on_item.upgrade() {
                                    menu.update(cx, |menu, cx| menu.close(cx));
                                }
                                if let Some(action) = &action {
                                    action(window, cx);
                                }
                            }),
                    )
            })
            .collect::<Vec<_>>();

        div()
            .id("context-menu-overlay")
            .absolute()
            .inset_0()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                if let Some(menu) = dismiss.upgrade() {
                    menu.update(cx, |menu, cx| menu.close(cx));
                }
            })
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                if let Some(menu) = dismiss_right.upgrade() {
                    menu.update(cx, |menu, cx| menu.close(cx));
                }
            })
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(width))
                    .p(px(6.))
                    .rounded(px(8.))
                    .bg(p.window().to_hsla())
                    .border_1()
                    .border_color(theme::separator(&p))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(6.), rgba(0x00000055).into())
                            .blur_radius(px(20.))
                            .spread_radius(px(0.)),
                    ])
                    .flex()
                    .flex_col()
                    .children(items)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            )
            .into_any_element()
    }
}

struct GlobalMenu(Entity<ContextMenu>);
impl Global for GlobalMenu {}

pub fn init(cx: &mut App) {
    if cx.has_global::<GlobalMenu>() {
        return;
    }
    let menu = cx.new(|_| ContextMenu {
        open: false,
        position: Point::default(),
        width: 236.0,
        align_right: false,
        items: Vec::new(),
    });
    cx.set_global(GlobalMenu(menu));
}

/// The overlay element; place it last in the root view.
pub fn layer(cx: &mut App) -> AnyElement {
    cx.global::<GlobalMenu>().0.clone().into_any_element()
}

pub fn open(
    position: Point<Pixels>,
    items: Vec<MenuItem>,
    cx: &mut App,
) {
    if items.is_empty() {
        return;
    }
    let menu = cx.global::<GlobalMenu>().0.clone();
    menu.update(cx, |menu, cx| {
        menu.position = position;
        menu.width = 236.0;
        menu.align_right = false;
        menu.items = items;
        menu.open = true;
        cx.notify();
    });
}

/// Opens a dropdown menu below `anchor` (the button's bottom-right corner),
/// with the menu's right edge lined up with the button.
pub fn open_dropdown(anchor: Point<Pixels>, width: f32, items: Vec<MenuItem>, cx: &mut App) {
    if items.is_empty() {
        return;
    }
    let menu = cx.global::<GlobalMenu>().0.clone();
    menu.update(cx, |menu, cx| {
        menu.position = anchor;
        menu.width = width;
        menu.align_right = true;
        menu.items = items;
        menu.open = true;
        cx.notify();
    });
}

pub fn close(cx: &mut App) {
    let menu = cx.global::<GlobalMenu>().0.clone();
    menu.update(cx, |menu, cx| menu.close(cx));
}

pub fn is_open(cx: &App) -> bool {
    cx.try_global::<GlobalMenu>()
        .is_some_and(|menu| menu.0.read(cx).open)
}

/// Conversion helper so pages can build items without importing all types.
pub fn item(label: impl Into<SharedString>) -> MenuItem {
    MenuItem::new(label)
}

pub fn separator_item() -> MenuItem {
    MenuItem::new("").disabled().separator_before()
}

pub fn divider_before(item: MenuItem) -> MenuItem {
    item.separator_before()
}

/// Menu label helper honouring the active language.
pub fn label(en: &'static str, zh: &'static str) -> SharedString {
    crate::i18n::tr(en, zh).into()
}

pub fn palette(cx: &App) -> Palette {
    cx.dtk_palette().clone()
}

pub type MenuEntry = MenuItem;

pub fn element_id(value: impl Into<SharedString>) -> ElementId {
    ElementId::from(value.into())
}
