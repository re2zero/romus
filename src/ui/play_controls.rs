//! Shared filter, playback-mode and column controls for detail track lists.

use std::rc::Rc;

use dtk_gpui::{theme::Palette, widgets::search_edit};
use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, App, Div, Entity, IntoElement, ParentElement, Stateful, Styled, div, px,
};

use crate::{
    i18n::tr,
    state::{PlaybackController, RepeatMode},
    ui::{
        icons::IconName,
        menu,
        track_list::{TrackColumn, TrackColumns},
        widgets,
    },
};

/// The 220 px search edit shared by detail toolbars.
pub fn filter_edit(input: &Entity<InputState>, cx: &App) -> AnyElement {
    div()
        .w(px(220.))
        .child(search_edit(input, cx))
        .into_any_element()
}

/// `顺序 / 随机` dropdown bound to the shared play queue.
pub fn play_mode_button(
    id: &'static str,
    playback: &Entity<PlaybackController>,
    shuffle: bool,
    p: &Palette,
) -> Stateful<Div> {
    let playback = playback.clone();
    widgets::dropdown_button(
        id,
        if shuffle {
            IconName::Shuffle
        } else {
            IconName::ListOrdered
        },
        if shuffle {
            tr("Shuffle", "随机")
        } else {
            tr("In order", "顺序")
        },
        p,
        move |anchor, _, cx| {
            let shuffle = playback.read(cx).queue.shuffle;
            let order_playback = playback.clone();
            let shuffle_playback = playback.clone();
            menu::open_dropdown(
                anchor,
                160.,
                vec![
                    menu::MenuItem::new(tr("Play in order", "顺序播放"))
                        .icon(IconName::ListOrdered)
                        .checked(!shuffle)
                        .on_select(move |_, cx| {
                            order_playback.update(cx, |playback, cx| {
                                let repeat = playback.queue.repeat;
                                playback.set_queue_mode(false, repeat, cx);
                            });
                        }),
                    menu::MenuItem::new(tr("Shuffle", "随机播放"))
                        .icon(IconName::Shuffle)
                        .checked(shuffle)
                        .on_select(move |_, cx| {
                            shuffle_playback.update(cx, |playback, cx| {
                                playback.set_queue_mode(true, RepeatMode::Off, cx)
                            });
                        }),
                ],
                cx,
            );
        },
    )
}

/// `列` dropdown: shows or hides the optional table columns.
///
/// Title and length are structural and appear checked but disabled, matching
/// the reference menu.
pub fn columns_button(
    id: &'static str,
    columns: TrackColumns,
    p: &Palette,
    on_toggle: impl Fn(TrackColumn, &mut App) + 'static,
) -> Stateful<Div> {
    let on_toggle = Rc::new(on_toggle);
    widgets::dropdown_button(
        id,
        IconName::Columns3,
        tr("Columns", "列"),
        p,
        move |anchor, _, cx| {
            let items = TrackColumn::ALL
                .iter()
                .map(|column| {
                    let column = *column;
                    let item = menu::MenuItem::new(column.label())
                        .checkbox()
                        .checked(columns.visible(column));
                    if column.always_visible() {
                        item.disabled()
                    } else {
                        let on_toggle = on_toggle.clone();
                        item.on_select(move |_, cx| on_toggle(column, cx))
                    }
                })
                .collect::<Vec<_>>();
            menu::open_dropdown(anchor, 160., items, cx);
        },
    )
}
