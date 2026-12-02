//! Interactive Settings modal (`Ctrl+,`) for configuring UI language, Dark/Light
//! appearance & live-preview themes, AI protocol (`chat` / `response` / `message`),
//! endpoint/model/API key, and editor preferences.

use crate::scribolt::ai::AiProviderKind;
use crate::scribolt::i18n::strings_for;
use crate::scribolt::settings::{AppearanceMode, Settings};
use crate::scribolt::ui::themes::{
    ThemePreview, apply_appearance_mode, apply_theme_by_name, available_theme_previews_for_mode,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Icon, IndexPath, Sizable, StyledExt, WindowExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputState},
    select::{Select, SelectState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Open the Settings modal dialog and invoke `on_save` when the user confirms.
pub fn open_settings_dialog(
    current: &Settings,
    window: &mut Window,
    cx: &mut App,
    on_save: impl Fn(Settings, &mut Window, &mut App) + 'static,
) {
    let initial_strings = strings_for(current.app.locale);
    let locale_state = Rc::new(RefCell::new(current.app.locale));
    let appearance_state = Rc::new(RefCell::new(current.app.appearance));
    let theme_state = Rc::new(RefCell::new(current.app.theme.clone()));
    let dark_theme_state = Rc::new(RefCell::new(current.app.dark_theme.clone()));
    let light_theme_state = Rc::new(RefCell::new(current.app.light_theme.clone()));

    let protocol_options: Vec<SharedString> = AiProviderKind::ALL
        .iter()
        .map(|kind| SharedString::from(kind.display_label()))
        .collect();
    let protocol_select: Entity<SelectState<Vec<SharedString>>> = cx.new(|cx| {
        SelectState::new(
            protocol_options,
            Some(IndexPath::default().row(current.ai.provider.index())),
            window,
            cx,
        )
    });

    let base_url_input: Entity<InputState> = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("https://api.openai.com/v1")
            .default_value(current.ai.base_url.clone())
    });
    let model_input: Entity<InputState> = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("gpt-4o-mini / deepseek-chat / qwen-plus")
            .default_value(current.ai.model.clone())
    });
    let api_key_input: Entity<InputState> = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(initial_strings.settings_api_key_placeholder)
            .default_value(current.ai.api_key.clone())
    });
    let font_size_input: Entity<InputState> = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("14")
            .default_value(format!("{}", current.editor.font_size))
    });
    let tab_size_input: Entity<InputState> = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder("4")
            .default_value(format!("{}", current.editor.tab_size))
    });

    let base_settings = current.clone();
    let on_save = Rc::new(on_save);

    window.open_dialog(cx, move |dialog, _, _| {
        let locale_state = locale_state.clone();
        let appearance_state = appearance_state.clone();
        let theme_state = theme_state.clone();
        let dark_theme_state = dark_theme_state.clone();
        let light_theme_state = light_theme_state.clone();
        let protocol_select = protocol_select.clone();
        let base_url_input = base_url_input.clone();
        let model_input = model_input.clone();
        let api_key_input = api_key_input.clone();
        let font_size_input = font_size_input.clone();
        let tab_size_input = tab_size_input.clone();
        let base_settings = base_settings.clone();
        let on_save = on_save.clone();

        dialog
            .title(initial_strings.settings_title)
            .w(px(640.0))
            .content(move |content, _window, cx| {
                let fg = cx.theme().foreground;
                let muted = cx.theme().muted_foreground;
                let border = cx.theme().border;
                let primary = cx.theme().primary;
                let secondary_bg = cx.theme().secondary;
                let secondary_hover = cx.theme().secondary_hover;
                let active_locale = *locale_state.borrow();
                let s = strings_for(active_locale);
                let active_appearance = *appearance_state.borrow();
                let active_theme_name = theme_state.borrow().clone();

                // Dark / Light mode live-preview handlers
                let dark_btn = {
                    let app_st = appearance_state.clone();
                    let th_st = theme_state.clone();
                    let dk_st = dark_theme_state.clone();
                    let btn = Button::new("settings-mode-dark")
                        .icon(Icon::new(IconName::Moon).size(px(13.0)))
                        .label(s.settings_dark_mode)
                        .xsmall();
                    let btn = if active_appearance.is_dark() {
                        btn.primary()
                    } else {
                        btn.ghost()
                    };
                    btn.on_click(move |_, _, cx| {
                        let preferred = dk_st.borrow().clone();
                        let applied = apply_appearance_mode(AppearanceMode::Dark, &preferred, cx);
                        *app_st.borrow_mut() = AppearanceMode::Dark;
                        *th_st.borrow_mut() = applied.clone();
                        *dk_st.borrow_mut() = applied;
                    })
                };

                let light_btn = {
                    let app_st = appearance_state.clone();
                    let th_st = theme_state.clone();
                    let lt_st = light_theme_state.clone();
                    let btn = Button::new("settings-mode-light")
                        .icon(Icon::new(IconName::Sun).size(px(13.0)))
                        .label(s.settings_light_mode)
                        .xsmall();
                    let btn = if !active_appearance.is_dark() {
                        btn.primary()
                    } else {
                        btn.ghost()
                    };
                    btn.on_click(move |_, _, cx| {
                        let preferred = lt_st.borrow().clone();
                        let applied = apply_appearance_mode(AppearanceMode::Light, &preferred, cx);
                        *app_st.borrow_mut() = AppearanceMode::Light;
                        *th_st.borrow_mut() = applied.clone();
                        *lt_st.borrow_mut() = applied;
                    })
                };

                // Dynamic theme preset chips with color swatches for current Dark/Light mode
                let theme_previews: Vec<ThemePreview> =
                    available_theme_previews_for_mode(active_appearance, cx);
                let theme_count = theme_previews.len();
                let theme_chips: Vec<_> = theme_previews
                    .into_iter()
                    .enumerate()
                    .map(|(i, preview)| {
                        let app_st = appearance_state.clone();
                        let th_st = theme_state.clone();
                        let dk_st = dark_theme_state.clone();
                        let lt_st = light_theme_state.clone();
                        let selected = active_theme_name == preview.name;
                        let click_name = preview.name.clone();
                        let chip_bg = if selected {
                            primary.opacity(0.16)
                        } else {
                            secondary_bg.opacity(0.55)
                        };
                        let chip_border = if selected { primary } else { border };
                        let chip_fg = if selected { fg } else { fg.opacity(0.9) };

                        h_flex()
                            .id(SharedString::from(format!("theme-chip-{i}")))
                            .items_center()
                            .gap_1p5()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(chip_border)
                            .bg(chip_bg)
                            .cursor_pointer()
                            .hover(move |el| {
                                if selected {
                                    el.bg(primary.opacity(0.22))
                                } else {
                                    el.bg(secondary_hover)
                                }
                            })
                            .on_click(move |_, _, cx| {
                                if let Some(mode) = apply_theme_by_name(&click_name, cx) {
                                    *app_st.borrow_mut() = mode;
                                    *th_st.borrow_mut() = click_name.clone();
                                    if mode.is_dark() {
                                        *dk_st.borrow_mut() = click_name.clone();
                                    } else {
                                        *lt_st.borrow_mut() = click_name.clone();
                                    }
                                }
                            })
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .size(px(10.0))
                                            .rounded_full()
                                            .bg(preview.background)
                                            .border_1()
                                            .border_color(border),
                                    )
                                    .child(
                                        div()
                                            .size(px(8.0))
                                            .rounded_full()
                                            .bg(preview.primary),
                                    )
                                    .child(
                                        div()
                                            .size(px(7.0))
                                            .rounded_full()
                                            .bg(preview.foreground),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(chip_fg)
                                    .when(selected, |el| el.font_semibold())
                                    .child(preview.name),
                            )
                    })
                    .collect();

                let l_cycle = locale_state.clone();

                let cancel_orig_mode = base_settings.app.appearance;
                let cancel_orig_theme = base_settings.app.theme.clone();

                let save_locale = locale_state.clone();
                let save_appearance = appearance_state.clone();
                let save_theme = theme_state.clone();
                let save_dark_theme = dark_theme_state.clone();
                let save_light_theme = light_theme_state.clone();
                let save_protocol = protocol_select.clone();
                let save_url = base_url_input.clone();
                let save_model = model_input.clone();
                let save_key = api_key_input.clone();
                let save_font = font_size_input.clone();
                let save_tab = tab_size_input.clone();
                let save_base = base_settings.clone();
                let save_cb = on_save.clone();

                content.child(
                    v_flex()
                        .w_full()
                        .gap_3()
                        // Section: General & Appearance
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .child(s.settings_general_section),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(s.settings_ui_language),
                                )
                                .child(
                                    Button::new("settings-locale-cycle")
                                        .label(active_locale.display_name())
                                        .small()
                                        .ghost()
                                        .on_click(move |_, _, cx| {
                                            let next = l_cycle.borrow().next();
                                            *l_cycle.borrow_mut() = next;
                                            cx.refresh_windows();
                                        }),
                                ),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(s.settings_appearance),
                                )
                                .child(h_flex().gap_1().child(dark_btn).child(light_btn)),
                        )
                        .child(
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(s.settings_theme_preset),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted)
                                                .child(format!("{theme_count}")),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("settings-theme-presets-scroll")
                                        .w_full()
                                        .max_h(px(148.0))
                                        .overflow_y_scroll()
                                        .pr_1()
                                        .child(
                                            h_flex()
                                                .w_full()
                                                .flex_wrap()
                                                .gap_1p5()
                                                .children(theme_chips),
                                        ),
                                ),
                        )
                        .child(div().w_full().h(px(1.0)).bg(border))
                        // Section: AI Model Configuration
                        .child(div().text_sm().font_semibold().child(s.settings_ai_section))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(div().text_xs().text_color(muted).child(s.settings_protocol))
                                .child(
                                    div().w(px(280.0)).flex_shrink_0().child(
                                        Select::new(&protocol_select)
                                            .small()
                                            .w(px(280.0))
                                            .menu_width(px(280.0)),
                                    ),
                                ),
                        )
                        .child(field_row(s.settings_base_url, &base_url_input, muted))
                        .child(field_row(s.settings_model, &model_input, muted))
                        .child(field_row(s.settings_api_key_cloud, &api_key_input, muted))
                        // Divider
                        .child(div().w_full().h(px(1.0)).bg(border))
                        // Section: Editor
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .child(s.settings_editor_section),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .gap_3()
                                .child(div().flex_1().child(field_row(
                                    s.settings_font_size,
                                    &font_size_input,
                                    muted,
                                )))
                                .child(div().flex_1().child(field_row(
                                    s.settings_tab_size,
                                    &tab_size_input,
                                    muted,
                                ))),
                        )
                        // Footer buttons
                        .child(
                            h_flex()
                                .w_full()
                                .pt_2()
                                .justify_end()
                                .gap_2()
                                .child(
                                    Button::new("settings-cancel")
                                        .label(s.cancel)
                                        .small()
                                        .ghost()
                                        .on_click(move |_, window, cx| {
                                            let _ = apply_appearance_mode(
                                                cancel_orig_mode,
                                                &cancel_orig_theme,
                                                cx,
                                            );
                                            window.close_dialog(cx);
                                        }),
                                )
                                .child(
                                    Button::new("settings-save")
                                        .label(s.settings_save_btn)
                                        .small()
                                        .primary()
                                        .on_click(move |_, window, cx| {
                                            let mut updated = save_base.clone();
                                            updated.app.locale = *save_locale.borrow();
                                            updated.app.appearance = *save_appearance.borrow();
                                            updated.app.theme = save_theme.borrow().clone();
                                            updated.app.dark_theme =
                                                save_dark_theme.borrow().clone();
                                            updated.app.light_theme =
                                                save_light_theme.borrow().clone();
                                            if let Some(proto_name) =
                                                save_protocol.read(cx).selected_value()
                                            {
                                                updated.ai.provider =
                                                    AiProviderKind::from_protocol_name(
                                                        proto_name.as_ref(),
                                                    );
                                            }
                                            updated.ai.base_url =
                                                save_url.read(cx).value().trim().to_string();
                                            updated.ai.model =
                                                save_model.read(cx).value().trim().to_string();
                                            updated.ai.api_key =
                                                save_key.read(cx).value().trim().to_string();
                                            if let Ok(fs) =
                                                save_font.read(cx).value().trim().parse::<f32>()
                                            {
                                                updated.editor.font_size = fs.clamp(9.0, 36.0);
                                            }
                                            if let Ok(ts) =
                                                save_tab.read(cx).value().trim().parse::<usize>()
                                            {
                                                updated.editor.tab_size = ts.clamp(1, 16);
                                            }
                                            window.close_dialog(cx);
                                            save_cb(updated, window, cx);
                                        }),
                                ),
                        ),
                )
            })
    });
}

fn field_row(label: &str, state: &Entity<InputState>, muted: gpui_kit::Hsla) -> impl IntoElement {
    v_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .child(SharedString::from(label.to_string())),
        )
        .child(Input::new(state).small())
}
