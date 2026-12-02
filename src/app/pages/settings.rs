//! Settings: appearance, language and account.

use dtk_gpui::theme::ActiveDtkTheme;
use gpui_kit::{
    AnyElement, Context, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, prelude::*, px,
};

use crate::{
    app::{ThemeMode, pages::{PageEvent, Services}},
    i18n::{self, LanguagePreference, tr},
    services::{
        config::{LoadedClientConfig, ThemePreference},
        online,
    },
    ui::{icons::IconName, theme, widgets},
};

pub struct SettingsPage {
    services: Services,
    theme: ThemePreference,
    language: LanguagePreference,
    hide_unplayable_vip: bool,
}

impl EventEmitter<PageEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(cx: &mut Context<Self>, services: Services) -> Self {
        let config = cx.try_global::<LoadedClientConfig>();
        Self {
            services,
            theme: config.map_or_default(|config| config.config.theme),
            language: config.map_or_default(|config| config.config.language),
            hide_unplayable_vip: config
                .map_or(false, |config| config.hide_unplayable_vip()),
        }
    }

    fn card(&self, p: &dtk_gpui::theme::Palette, title: &'static str, body: AnyElement) -> AnyElement {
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
            widgets::chip(
                id,
                label,
                theme_preference == pref,
                p,
                move |_, _, cx| {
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
                },
            )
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
                                if let Err(error) = config.save_online_preferences(*value) {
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
                                services.request(PageEvent::OnlinePreferencesChanged, cx);
                            }),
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
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::muted(&p))
                                    .child(if vip {
                                        tr("NetEase member", "网易云音乐会员")
                                    } else {
                                        tr("NetEase account", "网易云音乐账号")
                                    }),
                            ),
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
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::muted(&p))
                                    .child(tr(
                                        "Sign in to browse NetEase Music",
                                        "登录后可浏览网易云音乐",
                                    )),
                            ),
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
                    .child(language_card)
                    .child(online_card)
                    .child(account_card)
                    .child(about_card),
            )
            .into_any_element()
    }
}
