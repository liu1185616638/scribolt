//! Unified modern header combining top-left brand & burger menu, crisp Lucide icon
//! actions, rounded tab strip with file-type icons, draggable titlebar spacer,
//! accented AI controls, and native-style window controls.

use crate::scribolt::files::rich_doc::RichDocKind;
use crate::scribolt::i18n::tr;
use crate::scribolt::languages::SupportedLanguage;
use crate::scribolt::ui::tab::TabId;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, GlobalState, Icon, Sizable, StyledExt,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{DropdownMenu, PopupMenu},
};
use gpui_kit::{
    AnyElement, Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, OwnedMenu, OwnedMenuItem, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, div, img, px,
};

/// Height of the unified top bar.
pub const UNIFIED_HEADER_HEIGHT: f32 = 38.0;

/// Lightweight render snapshot of a single tab.
#[derive(Debug, Clone)]
pub struct TabSummary {
    pub id: TabId,
    pub title: SharedString,
    pub language: SupportedLanguage,
    pub rich_kind: Option<RichDocKind>,
    pub modified: bool,
    pub read_only: bool,
    pub active: bool,
}

/// Events emitted by the unified header to the owning `Scribolt` window.
#[derive(Debug, Clone, Copy)]
pub enum TabBarEvent {
    NewTab,
    OpenFile,
    SaveFile,
    Activate(TabId),
    Close(TabId),
    ToggleAiPanel,
    ToggleThemeMode,
    OpenCommandPalette,
    OpenSettings,
    ShowAbout,
    CloseWindow,
}

pub struct TabBar {
    tabs: Vec<TabSummary>,
    ai_panel_open: bool,
    is_dark_theme: bool,
    action_focus: Option<FocusHandle>,
    drag_armed: bool,
}

impl EventEmitter<TabBarEvent> for TabBar {}

impl TabBar {
    #[must_use]
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            ai_panel_open: false,
            is_dark_theme: true,
            action_focus: None,
            drag_armed: false,
        }
    }

    pub fn sync(
        &mut self,
        tabs: Vec<TabSummary>,
        ai_panel_open: bool,
        is_dark_theme: bool,
        action_focus: Option<FocusHandle>,
    ) {
        self.tabs = tabs;
        self.ai_panel_open = ai_panel_open;
        self.is_dark_theme = is_dark_theme;
        self.action_focus = action_focus;
    }

    fn icon_for_tab(lang: SupportedLanguage, rich_kind: Option<RichDocKind>) -> IconName {
        if let Some(kind) = rich_kind {
            return match kind {
                RichDocKind::Image => IconName::Image,
                RichDocKind::Spreadsheet => IconName::FileSpreadsheet,
                RichDocKind::Word | RichDocKind::Presentation | RichDocKind::Pdf => {
                    IconName::FileText
                }
            };
        }
        match lang {
            SupportedLanguage::Markdown | SupportedLanguage::Plain => IconName::FileText,
            SupportedLanguage::Csv => IconName::Table,
            SupportedLanguage::Log => IconName::Terminal,
            _ => IconName::FileCode,
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn render_burger_menu(&self) -> AnyElement {
        let s = tr();
        let focus = self.action_focus.clone();
        Button::new("hdr-menu")
            .icon(Icon::new(IconName::Menu).size(px(15.0)))
            .ghost()
            .xsmall()
            .tooltip(s.tb_menu_tooltip)
            .w(px(28.0))
            .h(px(26.0))
            .rounded_md()
            .dropdown_menu(move |menu, window, cx| {
                build_burger_popup(menu, focus.as_ref(), window, cx)
            })
            .into_any_element()
    }

    #[cfg(not(target_os = "macos"))]
    fn render_window_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = tr();
        let supported = window.window_controls();
        let fg = cx.theme().muted_foreground;
        let hover_fg = cx.theme().foreground;
        let hover_bg = cx.theme().secondary_hover;
        let danger = cx.theme().danger;
        let danger_fg = cx.theme().danger_foreground;

        let mut controls = h_flex().flex_shrink_0().h_full().items_center();

        if supported.minimize {
            controls = controls.child(
                div()
                    .id("win-minimize")
                    .window_control_area(WindowControlArea::Min)
                    .w(px(42.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(fg)
                    .hover(|h| h.bg(hover_bg).text_color(hover_fg))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.minimize_window();
                    })
                    .child(Icon::new(IconName::WindowMinimize).size(px(14.0))),
            );
        }

        if supported.maximize {
            let icon = if window.is_maximized() {
                IconName::WindowRestore
            } else {
                IconName::WindowMaximize
            };
            controls = controls.child(
                div()
                    .id("win-maximize")
                    .window_control_area(WindowControlArea::Max)
                    .w(px(42.0))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(fg)
                    .hover(|h| h.bg(hover_bg).text_color(hover_fg))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.zoom_window();
                    })
                    .child(Icon::new(icon).size(px(13.0))),
            );
        }

        let _ = (s.win_minimize, s.win_maximize, s.win_restore, s.win_close);
        controls = controls.child(
            div()
                .id("win-close")
                .window_control_area(WindowControlArea::Close)
                .w(px(44.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(fg)
                .hover(|h| h.bg(danger).text_color(danger_fg))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _: &MouseDownEvent, _, cx| {
                        cx.emit(TabBarEvent::CloseWindow);
                    }),
                )
                .child(Icon::new(IconName::WindowClose).size(px(14.0))),
        );

        controls.into_any_element()
    }
}

impl Default for TabBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for TabBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = tr();
        let border = cx.theme().border;
        let chrome_bg = cx.theme().title_bar;
        let editor_bg = cx.theme().background;
        let fg = cx.theme().foreground;
        let muted_fg = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let primary_fg = cx.theme().primary_foreground;
        let secondary_hover = cx.theme().secondary_hover;

        #[cfg(target_os = "macos")]
        let left_inset = if window.is_fullscreen() {
            px(12.0)
        } else {
            px(76.0)
        };
        #[cfg(not(target_os = "macos"))]
        let left_inset = px(8.0);

        let tab_elements: Vec<_> = self
            .tabs
            .iter()
            .map(|tab| {
                let tab_id = tab.id;
                let active = tab.active;
                let file_icon = Self::icon_for_tab(tab.language, tab.rich_kind);
                let icon_color = if active { primary } else { muted_fg };

                let mut pill = h_flex()
                    .id(SharedString::from(format!("tab-pill-{}", tab.id.0)))
                    .h(px(32.0))
                    .mt(px(6.0))
                    .px_2p5()
                    .gap_1p5()
                    .items_center()
                    .rounded_t_md()
                    .cursor_pointer();

                pill = if active {
                    pill.bg(editor_bg)
                        .text_color(fg)
                        .border_t_2()
                        .border_l_1()
                        .border_r_1()
                        .border_color(border)
                } else {
                    pill.bg(chrome_bg)
                        .text_color(muted_fg)
                        .hover(|h| h.bg(secondary_hover.opacity(0.6)).text_color(fg))
                };

                pill = pill
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, _: &MouseDownEvent, _, cx| {
                            cx.emit(TabBarEvent::Activate(tab_id));
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |_, _: &MouseDownEvent, _, cx| {
                            cx.emit(TabBarEvent::Close(tab_id));
                        }),
                    )
                    .child(Icon::new(file_icon).size(px(13.0)).text_color(icon_color));

                if tab.read_only {
                    pill = pill.child(
                        Icon::new(IconName::Lock)
                            .size(px(11.0))
                            .text_color(muted_fg),
                    );
                }

                pill = pill.child(
                    div()
                        .text_xs()
                        .when(active, |el| el.font_semibold())
                        .max_w(px(160.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(tab.title.clone()),
                );

                if tab.modified {
                    pill = pill.child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(primary)
                            .flex_shrink_0(),
                    );
                }

                pill.child(
                    div()
                        .id(SharedString::from(format!("tab-close-{}", tab.id.0)))
                        .w(px(18.0))
                        .h(px(18.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .text_color(muted_fg)
                        .hover(|h| h.bg(secondary_hover).text_color(fg))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |_, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                cx.emit(TabBarEvent::Close(tab_id));
                            }),
                        )
                        .child(Icon::new(IconName::Close).size(px(11.0))),
                )
            })
            .collect();

        // Top-left brand emblem + menu + icon actions
        let mut left_cluster = h_flex()
            .flex_shrink_0()
            .h_full()
            .pl(left_inset)
            .pr_2()
            .gap_1()
            .items_center()
            // Brand emblem (闪墨 / Scribolt)
            .child(
                div()
                    .id("hdr-brand-logo")
                    .w(px(24.0))
                    .h(px(24.0))
                    .mr(px(2.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .overflow_hidden()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| {
                            cx.emit(TabBarEvent::ShowAbout);
                        }),
                    )
                    .child(img("icon.png").w(px(24.0)).h(px(24.0))),
            );

        #[cfg(not(target_os = "macos"))]
        {
            left_cluster = left_cluster.child(self.render_burger_menu());
        }

        left_cluster = left_cluster
            // Subtle vertical divider
            .child(div().w(px(1.0)).h(px(16.0)).mx(px(2.0)).bg(border))
            .child(
                Button::new("tb-new")
                    .icon(Icon::new(IconName::Plus).size(px(15.0)))
                    .xsmall()
                    .ghost()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .tooltip(s.tb_new_tooltip)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TabBarEvent::NewTab))),
            )
            .child(
                Button::new("tb-open")
                    .icon(Icon::new(IconName::FolderOpen).size(px(14.0)))
                    .xsmall()
                    .ghost()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .tooltip(s.tb_open_tooltip)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TabBarEvent::OpenFile))),
            )
            .child(
                Button::new("tb-save")
                    .icon(Icon::new(IconName::Save).size(px(14.0)))
                    .xsmall()
                    .ghost()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .tooltip(s.tb_save_tooltip)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TabBarEvent::SaveFile))),
            );

        // Draggable empty space right of tabs for moving/maximizing the window
        let drag_spacer = div()
            .id("hdr-drag-spacer")
            .window_control_area(WindowControlArea::Drag)
            .flex_1()
            .min_w(px(32.0))
            .h_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, _| {
                    if event.click_count >= 2 {
                        this.drag_armed = false;
                        window.zoom_window();
                    } else {
                        this.drag_armed = true;
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| {
                    this.drag_armed = false;
                }),
            )
            .on_mouse_move(cx.listener(|this, _, window, _| {
                if this.drag_armed {
                    this.drag_armed = false;
                    window.start_window_move();
                }
            }));

        // Accented AI Sidebar toggle pill
        let ai_sidebar_pill = div()
            .id("tb-ai-sidebar")
            .h(px(25.0))
            .px_2p5()
            .flex()
            .items_center()
            .gap_1()
            .rounded_md()
            .cursor_pointer()
            .border_1()
            .when_else(
                self.ai_panel_open,
                |el| el.bg(primary).border_color(primary).text_color(primary_fg),
                |el| {
                    el.bg(primary.opacity(0.14))
                        .border_color(primary.opacity(0.35))
                        .text_color(primary)
                        .hover(|h| h.bg(primary.opacity(0.24)))
                },
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| {
                    cx.emit(TabBarEvent::ToggleAiPanel);
                }),
            )
            .child(Icon::new(IconName::Sparkles).size(px(13.0)))
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .child(s.tb_ai_edit_label),
            );

        let right_actions = h_flex()
            .flex_shrink_0()
            .h_full()
            .px_2()
            .gap_1()
            .items_center()
            .child(ai_sidebar_pill)
            .child(
                Button::new("tb-theme-mode")
                    .icon(
                        Icon::new(if self.is_dark_theme {
                            IconName::Sun
                        } else {
                            IconName::Moon
                        })
                        .size(px(14.0)),
                    )
                    .xsmall()
                    .ghost()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .tooltip(if self.is_dark_theme {
                        s.tb_theme_to_light
                    } else {
                        s.tb_theme_to_dark
                    })
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TabBarEvent::ToggleThemeMode))),
            )
            .child(
                Button::new("tb-cmd")
                    .icon(Icon::new(IconName::Command).size(px(14.0)))
                    .xsmall()
                    .ghost()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .tooltip(s.tb_cmd_tooltip)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TabBarEvent::OpenCommandPalette))),
            )
            .child(
                Button::new("tb-settings")
                    .icon(Icon::new(IconName::Settings).size(px(14.0)))
                    .xsmall()
                    .ghost()
                    .w(px(26.0))
                    .h(px(26.0))
                    .rounded_md()
                    .tooltip(s.tb_settings_tooltip)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TabBarEvent::OpenSettings))),
            );

        let mut header = h_flex()
            .w_full()
            .h(px(UNIFIED_HEADER_HEIGHT))
            .bg(chrome_bg)
            .border_b_1()
            .border_color(border)
            .items_center()
            .child(left_cluster)
            .child(
                div()
                    .id("scribolt-tab-strip")
                    .flex()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .overflow_x_scroll()
                    .items_end()
                    .gap_1()
                    .children(tab_elements)
                    .child(drag_spacer),
            )
            .child(right_actions);

        #[cfg(not(target_os = "macos"))]
        {
            header = header
                .child(div().w(px(1.0)).h(px(18.0)).bg(border))
                .child(self.render_window_controls(window, cx));
        }

        header
    }
}

#[cfg(not(target_os = "macos"))]
fn build_burger_popup(
    mut menu: PopupMenu,
    focus: Option<&FocusHandle>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let menus: Vec<OwnedMenu> = GlobalState::global(cx).app_menus().to_vec();
    if let Some(handle) = focus {
        menu = menu.action_context(handle.clone());
    }
    for app_menu in menus {
        if app_menu.disabled {
            continue;
        }
        let items = app_menu.items.clone();
        let focus_clone = focus.cloned();
        menu = menu.submenu(app_menu.name, window, cx, move |mut submenu, window, cx| {
            if let Some(handle) = &focus_clone {
                submenu = submenu.action_context(handle.clone());
            }
            append_owned_items(submenu, &items, focus_clone.as_ref(), window, cx)
        });
    }
    menu
}

#[cfg(not(target_os = "macos"))]
fn append_owned_items(
    mut menu: PopupMenu,
    items: &[OwnedMenuItem],
    focus: Option<&FocusHandle>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    for item in items {
        match item {
            OwnedMenuItem::Action {
                name,
                action,
                checked,
                disabled,
                ..
            } => {
                menu = menu.menu_with_check_and_disabled(
                    name.clone(),
                    *checked,
                    action.boxed_clone(),
                    *disabled,
                );
            }
            OwnedMenuItem::Separator => menu = menu.separator(),
            OwnedMenuItem::Submenu(sub) => {
                let nested = sub.items.clone();
                let focus_clone = focus.cloned();
                menu = menu.submenu(sub.name.clone(), window, cx, move |mut s, window, cx| {
                    if let Some(handle) = &focus_clone {
                        s = s.action_context(handle.clone());
                    }
                    append_owned_items(s, &nested, focus_clone.as_ref(), window, cx)
                });
            }
            OwnedMenuItem::SystemMenu(_) => {}
        }
    }
    menu
}

trait FluentHelpers: Sized {
    fn when(self, condition: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if condition { f(self) } else { self }
    }

    fn when_else(
        self,
        condition: bool,
        then_fn: impl FnOnce(Self) -> Self,
        else_fn: impl FnOnce(Self) -> Self,
    ) -> Self {
        if condition {
            then_fn(self)
        } else {
            else_fn(self)
        }
    }
}

impl<T> FluentHelpers for T {}
