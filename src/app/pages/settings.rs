//! Settings: appearance, language, playback, online music and storage.

use std::{path::PathBuf, time::Duration};

use dtk_gpui::theme::ActiveDtkTheme;
use dtk_gpui::widgets::Slider as DtkSlider;
use gpui_kit::component::slider::SliderState;
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, Hsla, IntoElement, ParentElement, Render,
    SharedString, Styled, Task, Window, div, prelude::*, px,
};

use crate::{
    app::{
        ThemeMode,
        pages::{PageEvent, Services},
    },
    i18n::{self, LanguagePreference, tr},
    runtime::Tokio,
    services::{
        config::{LoadedClientConfig, PlayerAccent, PlayerTheme, ThemePreference},
        online::{self, Quality},
    },
    ui::{icons::IconName, theme, widgets},
};

pub struct SettingsPage {
    services: Services,
    theme: ThemePreference,
    player_theme: PlayerTheme,
    player_background: bool,
    player_accent: PlayerAccent,
    language: LanguagePreference,
    hide_unplayable_vip: bool,
    quality: Quality,
    resume_session: bool,
    mini_opacity: f32,
    mini_opacity_slider: Entity<SliderState>,
    mini_opacity_save: Option<Task<()>>,
    cache_directory: PathBuf,
    cache_bytes: u64,
}

impl EventEmitter<PageEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(cx: &mut Context<Self>, services: Services) -> Self {
        let config = cx.try_global::<LoadedClientConfig>().cloned();
        let online = online::shared();
        let mini_opacity = config
            .as_ref()
            .map(|config| config.config.mini_player.opacity)
            .unwrap_or(0.7)
            .clamp(0.4, 1.0);
        let mini_opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(0.4)
                .max(1.0)
                .step(0.05)
                .default_value(mini_opacity)
        });
        let page = Self {
            services,
            theme: config.as_ref().map_or_default(|config| config.config.theme),
            player_theme: config
                .as_ref()
                .map_or_default(|config| config.config.player_theme),
            player_background: config
                .as_ref()
                .is_none_or(|config| config.config.player_background),
            player_accent: config
                .as_ref()
                .map_or_default(|config| config.config.player_accent),
            language: config
                .as_ref()
                .map_or_default(|config| config.config.language),
            hide_unplayable_vip: config
                .as_ref()
                .map_or(false, |config| config.hide_unplayable_vip()),
            quality: config
                .as_ref()
                .map_or_else(|| online.quality(), |config| config.config.online.quality),
            resume_session: config
                .as_ref()
                .is_none_or(|config| config.config.playback.resume_session),
            mini_opacity,
            mini_opacity_slider,
            mini_opacity_save: None,
            cache_directory: online.cache_directory().to_owned(),
            cache_bytes: online.cache_size(),
        };
        let slider = page.mini_opacity_slider.clone();
        cx.observe(&slider, |page, _, cx| {
            let value = page
                .mini_opacity_slider
                .read(cx)
                .value()
                .start()
                .clamp(0.4, 1.0);
            if (value - page.mini_opacity).abs() <= 0.0006 {
                return;
            }
            page.mini_opacity = value;
            page.mini_opacity_save = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                let Some(this) = this.upgrade() else {
                    return;
                };
                this.update(cx, |page, cx| {
                    page.mini_opacity_save = None;
                    let Some(mut loaded) = cx.try_global::<LoadedClientConfig>().cloned() else {
                        return;
                    };
                    let pinned = loaded.config.mini_player.pinned;
                    if let Err(error) =
                        loaded.save_mini_player_preferences(pinned, page.mini_opacity)
                    {
                        crate::ui::feedback::error(error.to_string(), cx);
                        return;
                    }
                    loaded.config.mini_player.opacity = page.mini_opacity;
                    cx.set_global(loaded);
                    // Repaint an open mini player with the new background alpha.
                    cx.refresh_windows();
                    cx.notify();
                });
            }));
        })
        .detach();
        page
    }

    fn card(
        &self,
        p: &dtk_gpui::theme::Palette,
        title: &'static str,
        body: AnyElement,
    ) -> AnyElement {
        div()
            .w_full()
            .rounded(px(8.))
            .border_1()
            .border_color(theme::separator(p))
            .bg(theme::card_background(p))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(widgets::section_title(p, title))
            .child(body)
            .into_any_element()
    }
}

impl Render for SettingsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.dtk_palette().clone();
        let services = self.services.clone();
        let config = cx.global::<LoadedClientConfig>().clone();
        let theme_preference = self.theme;
        let language_preference = self.language;
        let page = cx.entity().downgrade();

        let theme_chip = |id: &'static str,
                          label: &'static str,
                          pref: ThemePreference,
                          p: &dtk_gpui::theme::Palette|
         -> AnyElement {
            let config = config.clone();
            let services = services.clone();
            let page = page.clone();
            widgets::chip(id, label, theme_preference == pref, p, move |_, _, cx| {
                if let Err(error) = config.save_theme(pref) {
                    crate::ui::feedback::error(error.to_string(), cx);
                    return;
                }
                let _ = page.update(cx, |page, cx| {
                    page.theme = pref;
                    cx.notify();
                });
                services.request(
                    PageEvent::ThemeChanged(ThemeMode::from_preference(pref)),
                    cx,
                );
            })
            .into_any_element()
        };

        let language_chip = |id: &'static str,
                             label: &'static str,
                             pref: LanguagePreference,
                             p: &dtk_gpui::theme::Palette|
         -> AnyElement {
            let config = config.clone();
            let services = services.clone();
            let page = page.clone();
            widgets::chip(
                id,
                label,
                language_preference == pref,
                p,
                move |_, _, cx| {
                    if let Err(error) = config.save_language(pref) {
                        crate::ui::feedback::error(error.to_string(), cx);
                        return;
                    }
                    i18n::set_language(pref.resolve());
                    let _ = page.update(cx, |page, cx| {
                        page.language = pref;
                        cx.notify();
                    });
                    services.request(PageEvent::LanguageChanged, cx);
                },
            )
            .into_any_element()
        };

        let theme_card = self.card(
            &p,
            tr("Appearance", "外观"),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(theme_chip(
                    "theme-light",
                    tr("Light", "浅色"),
                    ThemePreference::Light,
                    &p,
                ))
                .child(theme_chip(
                    "theme-dark",
                    tr("Dark", "深色"),
                    ThemePreference::Dark,
                    &p,
                ))
                .child(theme_chip(
                    "theme-system",
                    tr("Follow system", "跟随系统"),
                    ThemePreference::Auto,
                    &p,
                ))
                .into_any_element(),
        );

        let player_theme = self.player_theme;
        let player_theme_chip = |id: &'static str,
                                 label: &'static str,
                                 value: PlayerTheme,
                                 p: &dtk_gpui::theme::Palette|
         -> AnyElement {
            let config = config.clone();
            let services = services.clone();
            let page = page.clone();
            widgets::chip(id, label, player_theme == value, p, move |_, _, cx| {
                if let Err(error) = config.save_player_theme(value) {
                    crate::ui::feedback::error(error.to_string(), cx);
                    return;
                }
                if let Some(mut loaded) = cx.try_global::<LoadedClientConfig>().cloned() {
                    loaded.config.player_theme = value;
                    cx.set_global(loaded);
                }
                let _ = page.update(cx, |page, cx| {
                    page.player_theme = value;
                    cx.notify();
                });
                services.request(PageEvent::PlayerThemeChanged(value), cx);
            })
            .into_any_element()
        };

        let player_accent = self.player_accent;
        let player_accent_chip = |id: &'static str,
                                  label: &'static str,
                                  value: PlayerAccent,
                                  p: &dtk_gpui::theme::Palette|
         -> AnyElement {
            let config = config.clone();
            let services = services.clone();
            let page = page.clone();
            let selected = player_accent == value;
            let dot = value
                .rgb()
                .map(|hex| Hsla::from(crate::ui::player_theme::rgb(hex)))
                .unwrap_or_else(|| theme::muted(p));
            let hover = theme::hover_background(p);
            div()
                .id(id)
                .h(px(28.))
                .px(px(12.))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .text_size(px(12.))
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
                .on_click(move |_, _, cx| {
                    if let Err(error) = config.save_player_accent(value) {
                        crate::ui::feedback::error(error.to_string(), cx);
                        return;
                    }
                    if let Some(mut loaded) = cx.try_global::<LoadedClientConfig>().cloned() {
                        loaded.config.player_accent = value;
                        cx.set_global(loaded);
                    }
                    let _ = page.update(cx, |page, cx| {
                        page.player_accent = value;
                        cx.notify();
                    });
                    services.request(PageEvent::PlayerAppearanceChanged, cx);
                })
                .child(div().size(px(9.)).rounded_full().bg(dot))
                .child(label)
                .into_any_element()
        };
        let player_background = self.player_background;
        let background_switch = {
            let config = config.clone();
            let services = services.clone();
            let page = page.clone();
            dtk_gpui::widgets::SwitchButton::new("settings-player-background")
                .checked(player_background)
                .on_change(move |value, _, cx| {
                    if let Err(error) = config.save_player_background(*value) {
                        crate::ui::feedback::error(error.to_string(), cx);
                        return;
                    }
                    if let Some(mut loaded) = cx.try_global::<LoadedClientConfig>().cloned() {
                        loaded.config.player_background = *value;
                        cx.set_global(loaded);
                    }
                    let _ = page.update(cx, |page, cx| {
                        page.player_background = *value;
                        cx.notify();
                    });
                    services.request(PageEvent::PlayerAppearanceChanged, cx);
                })
        };

        let player_theme_card = self.card(
            &p,
            tr("Player area", "播放区"),
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(player_theme_chip(
                            "player-theme-classic",
                            tr("Classic", "经典"),
                            PlayerTheme::Classic,
                            &p,
                        ))
                        .child(player_theme_chip(
                            "player-theme-ink",
                            tr("Ink wash", "水墨"),
                            PlayerTheme::Ink,
                            &p,
                        ))
                        .child(player_theme_chip(
                            "player-theme-cyber",
                            tr("Neon pulse", "赛博"),
                            PlayerTheme::Cyber,
                            &p,
                        ))
                        .child(player_theme_chip(
                            "player-theme-dj",
                            tr("Club", "夜店"),
                            PlayerTheme::Dj,
                            &p,
                        ))
                        .child(player_theme_chip(
                            "player-theme-vapor",
                            tr("Vaporwave", "蒸汽波"),
                            PlayerTheme::Vapor,
                            &p,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(theme::text(&p))
                                        .child(tr("Stage background", "装饰背景")),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme::muted(&p))
                                        .child(tr(
                                            "Paint the themed artwork behind the player; turn it off for a clean gradient.",
                                            "主题播放区绘制装饰背景；关闭后使用简洁渐变。",
                                        )),
                                ),
                        )
                        .child(background_switch),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text(&p))
                                .child(tr("Accent color", "强调色")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(6.))
                                .child(player_accent_chip(
                                    "player-accent-default",
                                    tr("Theme", "跟随主题"),
                                    PlayerAccent::Default,
                                    &p,
                                ))
                                .child(player_accent_chip(
                                    "player-accent-blue",
                                    tr("Blue", "蓝"),
                                    PlayerAccent::Blue,
                                    &p,
                                ))
                                .child(player_accent_chip(
                                    "player-accent-cyan",
                                    tr("Cyan", "青"),
                                    PlayerAccent::Cyan,
                                    &p,
                                ))
                                .child(player_accent_chip(
                                    "player-accent-magenta",
                                    tr("Magenta", "品红"),
                                    PlayerAccent::Magenta,
                                    &p,
                                ))
                                .child(player_accent_chip(
                                    "player-accent-amber",
                                    tr("Amber", "琥珀"),
                                    PlayerAccent::Amber,
                                    &p,
                                ))
                                .child(player_accent_chip(
                                    "player-accent-green",
                                    tr("Green", "绿"),
                                    PlayerAccent::Green,
                                    &p,
                                ))
                                .child(player_accent_chip(
                                    "player-accent-rose",
                                    tr("Rose", "玫红"),
                                    PlayerAccent::Rose,
                                    &p,
                                )),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted(&p))
                        .child(tr(
                            "Background and accent apply to the four themed styles; Classic keeps the system colors and the 110px bar.",
                            "背景与强调色作用于四种主题样式；经典模式沿用系统配色并保留 110px 播放条。",
                        )),
                )
                .into_any_element(),
        );

        let language_card = self.card(
            &p,
            tr("Language", "语言"),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(language_chip(
                    "lang-auto",
                    tr("Follow system", "跟随系统"),
                    LanguagePreference::Auto,
                    &p,
                ))
                .child(language_chip(
                    "lang-zh",
                    "简体中文",
                    LanguagePreference::SimplifiedChinese,
                    &p,
                ))
                .child(language_chip(
                    "lang-en",
                    "English",
                    LanguagePreference::English,
                    &p,
                ))
                .into_any_element(),
        );

        let quality = self.quality;
        let quality_chip = |id: &'static str,
                            label: &'static str,
                            value: Quality,
                            p: &dtk_gpui::theme::Palette|
         -> AnyElement {
            let config = config.clone();
            let page = page.clone();
            widgets::chip(id, label, quality == value, p, move |_, _, cx| {
                if let Err(error) = config.save_online_quality(value) {
                    crate::ui::feedback::error(error.to_string(), cx);
                    return;
                }
                online::shared().set_quality(value);
                let _ = page.update(cx, |page, cx| {
                    page.quality = value;
                    cx.notify();
                });
            })
            .into_any_element()
        };

        let hide_vip = self.hide_unplayable_vip;
        let online_card = {
            let config = config.clone();
            let services = services.clone();
            let page = page.clone();
            self.card(
                &p,
                tr("Online music", "在线音乐"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::text(&p))
                                    .child(tr("Streaming quality", "在线音质")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::muted(&p))
                                    .child(tr(
                                        "Used for the next NetEase track. Membership-dependent qualities may fall back when the account is not allowed.",
                                        "对下一首网易云歌曲生效；账号无权限时可能自动回退到较低音质。",
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(quality_chip(
                                        "quality-standard",
                                        tr("Standard", "标准"),
                                        Quality::Standard,
                                        &p,
                                    ))
                                    .child(quality_chip(
                                        "quality-higher",
                                        tr("Higher", "较高"),
                                        Quality::Higher,
                                        &p,
                                    ))
                                    .child(quality_chip(
                                        "quality-exhigh",
                                        tr("High", "极高"),
                                        Quality::Exhigh,
                                        &p,
                                    ))
                                    .child(quality_chip(
                                        "quality-lossless",
                                        tr("Lossless", "无损"),
                                        Quality::Lossless,
                                        &p,
                                    ))
                                    .child(quality_chip(
                                        "quality-hires",
                                        "Hi-Res",
                                        Quality::Hires,
                                        &p,
                                    )),
                            ),
                    )
                    .child(widgets::divider(&p))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(theme::text(&p))
                                            .child(tr(
                                                "Hide unavailable member tracks",
                                                "隐藏无法播放的会员歌曲",
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme::muted(&p))
                                            .child(tr(
                                                "Tracks that need a NetEase membership the current account does not have will be hidden.",
                                                "当前账号没有权限播放的网易云会员歌曲将被隐藏。",
                                            )),
                                    ),
                            )
                            .child(
                                dtk_gpui::widgets::SwitchButton::new("settings-hide-vip")
                                    .checked(hide_vip)
                                    .on_change(move |value, _, cx| {
                                        if let Err(error) =
                                            config.save_online_preferences(*value)
                                        {
                                            crate::ui::feedback::error(error.to_string(), cx);
                                            return;
                                        }
                                        if let Some(mut loaded) =
                                            cx.try_global::<LoadedClientConfig>().cloned()
                                        {
                                            loaded.config.online.hide_unplayable_vip = *value;
                                            cx.set_global(loaded);
                                        }
                                        let _ = page.update(cx, |page, cx| {
                                            page.hide_unplayable_vip = *value;
                                            cx.notify();
                                        });
                                        services.request(
                                            PageEvent::OnlinePreferencesChanged,
                                            cx,
                                        );
                                    }),
                            ),
                    )
                    .into_any_element(),
            )
        };

        let resume_session = self.resume_session;
        let playback_card = {
            let config = config.clone();
            let page = page.clone();
            self.card(
                &p,
                tr("Playback", "播放"),
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::text(&p))
                                    .child(tr(
                                        "Resume the last session",
                                        "启动时恢复上次播放",
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::muted(&p))
                                    .child(tr(
                                        "Restore the previous queue and playback position when Romus starts.",
                                        "启动 Romus 时恢复上次的播放队列和进度。",
                                    )),
                            ),
                    )
                    .child(
                        dtk_gpui::widgets::SwitchButton::new("settings-resume-session")
                            .checked(resume_session)
                            .on_change(move |value, _, cx| {
                                if let Err(error) =
                                    config.save_playback_preferences(*value)
                                {
                                    crate::ui::feedback::error(error.to_string(), cx);
                                    return;
                                }
                                if let Some(mut loaded) =
                                    cx.try_global::<LoadedClientConfig>().cloned()
                                {
                                    loaded.config.playback.resume_session = *value;
                                    cx.set_global(loaded);
                                }
                                let _ = page.update(cx, |page, cx| {
                                    page.resume_session = *value;
                                    cx.notify();
                                });
                            }),
                    )
                    .into_any_element(),
            )
        };

        let mini_opacity_percent = (self.mini_opacity * 100.).round() as i32;
        let mini_player_card = self.card(
            &p,
            tr("Mini player", "迷你播放器"),
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text(&p))
                                .child(tr("Background opacity", "背景透明度")),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::muted(&p))
                                .child(format!("{mini_opacity_percent}%")),
                        ),
                )
                .child(DtkSlider::new(&self.mini_opacity_slider).length(320.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted(&p))
                        .child(tr(
                            "The floating mini player shows the desktop through its background.",
                            "浮动迷你播放器的背景会透出桌面。",
                        )),
                )
                .into_any_element(),
        );

        let cache_bytes = self.cache_bytes;
        let cache_path: SharedString = self.cache_directory.display().to_string().into();
        let storage_card = {
            let service = online::shared();
            let page = page.clone();
            self.card(
                &p,
                tr("Storage", "存储"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(theme::text(&p))
                                            .child(tr("Online stream cache", "在线歌曲缓存")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme::muted(&p))
                                            .child(format_bytes(cache_bytes)),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.))
                                            .text_color(theme::muted(&p))
                                            .child(cache_path),
                                    ),
                            )
                            .child(widgets::text_button(
                                "settings-clear-cache",
                                tr("Clear cache", "清理缓存"),
                                &p,
                                move |_, _, cx| {
                                    let service = service;
                                    let request =
                                        Tokio::spawn(
                                            cx,
                                            async move { service.clear_cache().await },
                                        );
                                    let page = page.clone();
                                    cx.spawn(async move |cx| {
                                        let Ok(Ok(())) = request.await else {
                                            cx.update(|cx| {
                                                crate::ui::feedback::error(
                                                    tr("Unable to clear the cache", "无法清理缓存"),
                                                    cx,
                                                )
                                            });
                                            return;
                                        };
                                        let _ = page.update(cx, |page, cx| {
                                            page.cache_bytes = 0;
                                            cx.notify();
                                        });
                                        cx.update(|cx| {
                                            crate::ui::feedback::success(
                                                tr("Cache cleared", "缓存已清理"),
                                                cx,
                                            )
                                        });
                                    })
                                    .detach();
                                },
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme::muted(&p))
                            .child(tr(
                                "Cached songs are downloaded again when needed.",
                                "缓存的歌曲会在再次播放时重新下载。",
                            )),
                    )
                    .into_any_element(),
            )
        };

        let account = online::shared().current_account();
        let account_body: AnyElement = match account {
            Some(account) => {
                let nickname: SharedString = account.nickname.clone().into();
                let vip = account.vip_type.is_some_and(|vip| vip > 0);
                let services = services.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(44.))
                            .rounded_full()
                            .bg(theme::accent(&p))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(16.))
                            .text_color(theme::on_accent(&p))
                            .child(account.initial()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .text_color(theme::text(&p))
                                    .child(nickname),
                            )
                            .child(div().text_size(px(12.)).text_color(theme::muted(&p)).child(
                                if vip {
                                    tr("NetEase member", "网易云音乐会员")
                                } else {
                                    tr("NetEase account", "网易云音乐账号")
                                },
                            )),
                    )
                    .child(widgets::text_button(
                        "settings-logout",
                        tr("Sign out", "退出登录"),
                        &p,
                        move |_, _, cx| {
                            services.request(PageEvent::LogoutRequested, cx);
                        },
                    ))
                    .into_any_element()
            }
            None => {
                let services = services.clone();
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(crate::ui::icons::icon(
                                IconName::ScanQrCode,
                                18.,
                                theme::muted(&p),
                            ))
                            .child(div().text_size(px(13.)).text_color(theme::muted(&p)).child(
                                tr("Sign in to browse NetEase Music", "登录后可浏览网易云音乐"),
                            )),
                    )
                    .child(widgets::text_button(
                        "settings-login",
                        tr("Sign in", "登录"),
                        &p,
                        move |_, _, cx| {
                            services.request(PageEvent::LoginRequested, cx);
                        },
                    ))
                    .into_any_element()
            }
        };
        let account_card = self.card(&p, tr("Account", "账号"), account_body);

        let about_card = self.card(
            &p,
            tr("About", "关于"),
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(crate::ui::icons::logo(40.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(theme::title(&p))
                                        .child("Romus"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme::muted(&p))
                                        .child(format!("Version {}", env!("CARGO_PKG_VERSION"))),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted(&p))
                        .child(tr(
                            "A local and online music player built on GPUI and the DTK widget library.",
                            "基于 GPUI 与 DTK 控件库的本地/在线音乐播放器。",
                        )),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::muted(&p))
                        .child(format!(
                            "{}: {}",
                            tr("Config file", "配置文件"),
                            config.path.display()
                        )),
                )
                .into_any_element(),
        );

        div()
            .id("settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(px(720.))
                    .p(px(theme::PAGE_PAD))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(widgets::page_title(&p, tr("Settings", "设置")))
                            .child(widgets::page_subtitle(
                                &p,
                                tr("Personalize Romus", "个性化 Romus"),
                            )),
                    )
                    .child(theme_card)
                    .child(player_theme_card)
                    .child(language_card)
                    .child(playback_card)
                    .child(mini_player_card)
                    .child(online_card)
                    .child(storage_card)
                    .child(account_card)
                    .child(about_card),
            )
            .into_any_element()
    }
}

fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.;
    const MIB: f64 = KIB * 1024.;
    const GIB: f64 = MIB * 1024.;
    let bytes = bytes as f64;
    if bytes >= GIB {
        format!("{:.1} GB", bytes / GIB)
    } else if bytes >= MIB {
        format!("{:.1} MB", bytes / MIB)
    } else if bytes >= KIB {
        format!("{:.1} KB", bytes / KIB)
    } else {
        format!("{:.0} B", bytes)
    }
}
