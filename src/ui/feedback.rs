//! Application notifications, rendered like DTK floating messages.

use std::{
    collections::VecDeque,
    time::Duration,
};

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    App, AppContext, Context, Div, Entity, Global, IntoElement, Render, SharedString, Task, Window,
    div, prelude::*, px, rgba,
};

use super::{icons::IconName, theme};
use crate::i18n::tr;

const HOLD: Duration = Duration::from_secs(3);

struct Notice {
    id: usize,
    text: SharedString,
    error: bool,
}

pub struct Feedback {
    current: Option<Notice>,
    pending: VecDeque<Notice>,
    next_id: usize,
    dismiss_task: Option<Task<()>>,
}

impl Feedback {
    fn push(&mut self, notice: Notice, cx: &mut Context<Self>) {
        if let Some(current) = &self.current
            && current.text == notice.text
            && current.error == notice.error
        {
            return;
        }
        if self
            .pending
            .iter()
            .any(|pending| pending.text == notice.text && pending.error == notice.error)
        {
            return;
        }
        self.pending.push_back(notice);
        if self.current.is_none() {
            self.advance(cx);
        }
    }

    fn advance(&mut self, cx: &mut Context<Self>) {
        self.dismiss_task = None;
        self.current = self.pending.pop_front().map(|mut notice| {
            self.next_id += 1;
            notice.id = self.next_id;
            notice
        });
        if let Some(notice) = &self.current
            && !notice.error
        {
            self.schedule_dismiss(notice.id, HOLD, cx);
        }
        cx.notify();
    }

    fn schedule_dismiss(&mut self, id: usize, delay: Duration, cx: &mut Context<Self>) {
        self.dismiss_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            if let Some(this) = this.upgrade() {
                this.update(cx, |this, cx| {
                    if this.current.as_ref().is_some_and(|notice| notice.id == id) {
                        this.advance(cx);
                    }
                });
            }
        }));
    }
}

impl Render for Feedback {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        let Some(notice) = &self.current else {
            return div().into_any_element();
        };
        let id = notice.id;
        let icon = if notice.error {
            IconName::TriangleAlert
        } else {
            IconName::CircleCheck
        };
        let color = if notice.error {
            theme::warning(&p)
        } else {
            theme::on_accent(&p)
        };
        let background = if notice.error {
            rgba(0x7a1f2bff)
        } else {
            rgba(0x1f2937f2)
        };
        div()
            .id(("feedback", id))
            .px(px(16.))
            .py(px(10.))
            .rounded(px(8.))
            .bg(background)
            .shadow(vec![
                gpui_kit::BoxShadow::new(px(0.), px(6.), rgba(0x00000055).into())
                    .blur_radius(px(18.))
                    .spread_radius(px(0.)),
            ])
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .text_color(rgba(0xffffffff))
            .child(super::icons::icon(icon, 16., color))
            .child(notice.text.clone())
            .when(notice.error, |card| {
                card.child(
                    div()
                        .id(("feedback-dismiss", id))
                        .ml(px(8.))
                        .px(px(6.))
                        .rounded(px(4.))
                        .cursor_pointer()
                        .text_color(rgba(0xffffffb0))
                        .hover(|style| style.bg(rgba(0xffffff1a)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this
                                .current
                                .as_ref()
                                .is_some_and(|notice| notice.id == id)
                            {
                                this.advance(cx);
                            }
                        }))
                        .child(tr("Dismiss", "忽略")),
                )
            })
            .into_any_element()
    }
}

struct GlobalFeedback(Entity<Feedback>);
impl Global for GlobalFeedback {}

pub fn init(cx: &mut App) {
    if cx.has_global::<GlobalFeedback>() {
        return;
    }
    let feedback = cx.new(|_| Feedback {
        current: None,
        pending: VecDeque::new(),
        next_id: 0,
        dismiss_task: None,
    });
    cx.set_global(GlobalFeedback(feedback));
}

/// Renders the active notification at the bottom edge of its positioned parent.
pub fn layer(cx: &mut App) -> Div {
    let feedback = cx.global::<GlobalFeedback>().0.clone();
    let player_height = cx
        .try_global::<crate::services::config::LoadedClientConfig>()
        .map(|config| config.config.player_height)
        .unwrap_or(theme::PLAYER_BAR_HEIGHT);
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(player_height + 14.))
        .flex()
        .justify_center()
        .child(feedback)
}

pub fn cover_layer(cx: &mut App) -> Div {
    layer(cx)
}

pub fn success(message: impl Into<SharedString>, cx: &mut App) {
    show(message.into(), false, cx);
}

pub fn error(message: impl Into<SharedString>, cx: &mut App) {
    show(message.into(), true, cx);
}

/// Removes a visible error notice, e.g. once playback recovers.
pub fn clear_error(cx: &mut App) {
    let feedback = cx.global::<GlobalFeedback>().0.clone();
    feedback.update(cx, |feedback, cx| {
        if feedback
            .current
            .as_ref()
            .is_some_and(|notice| notice.error)
        {
            feedback.advance(cx);
        }
    });
}

fn show(text: SharedString, error: bool, cx: &mut App) {
    let feedback = cx.global::<GlobalFeedback>().0.clone();
    feedback.update(cx, |feedback, cx| {
        feedback.push(
            Notice {
                id: 0,
                text,
                error,
            },
            cx,
        )
    });
}
