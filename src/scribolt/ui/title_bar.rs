//! Custom window title bar with platform menu bar and active file title.

#[cfg(not(target_os = "macos"))]
use gpui_kit::component::menu::AppMenuBar;
use gpui_kit::component::{ActiveTheme, StyledExt, TitleBar, h_flex};
use gpui_kit::{
    App, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div,
};

const APP_TITLE: &str = "Scribolt";

pub struct ScriboltTitleBar {
    #[cfg(not(target_os = "macos"))]
    app_menu_bar: Entity<AppMenuBar>,
    title: SharedString,
}

impl ScriboltTitleBar {
    pub fn new(cx: &mut App) -> Entity<Self> {
        #[cfg(not(target_os = "macos"))]
        let app_menu_bar = AppMenuBar::new(cx);

        cx.new(|_| Self {
            #[cfg(not(target_os = "macos"))]
            app_menu_bar,
            title: SharedString::new_static(APP_TITLE),
        })
    }

    pub fn set_active_file(&mut self, file_title: Option<&str>, modified: bool) {
        self.title = match file_title {
            Some(name) if modified => format!("● {name} — {APP_TITLE}").into(),
            Some(name) => format!("{name} — {APP_TITLE}").into(),
            None => SharedString::new_static(APP_TITLE),
        };
    }

    /// Reload embedded menus on Windows/Linux after a live UI language switch.
    pub fn reload_menus(&mut self, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "macos"))]
        {
            self.app_menu_bar.update(cx, AppMenuBar::reload);
        }
        cx.notify();
    }
}

impl Render for ScriboltTitleBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = TitleBar::new().bg(cx.theme().tab_bar);

        #[cfg(not(target_os = "macos"))]
        {
            bar = bar.child(div().flex().items_center().child(self.app_menu_bar.clone()));
        }

        bar = bar.child(
            h_flex().flex_1().justify_center().items_center().child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().foreground)
                    .child(self.title.clone()),
            ),
        );

        #[cfg(not(target_os = "macos"))]
        {
            bar = bar.child(div().w_32());
        }

        bar
    }
}
