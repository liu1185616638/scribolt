//! Centered floating Search & Replace modal with separate Search / Replace tabs,
//! live editor match highlighting (`TextDecorationCollection`), regex/case/word
//! toggles, and rock-solid focus retention inside the modal inputs.

use crate::scribolt::i18n::tr;
use crate::scribolt::ui::tab::{replace_editor_range, replace_editor_text_undoable};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable, StyledExt,
    button::{Button, ButtonVariants},
    h_flex,
    input::{
        EditorState, Enter, Escape, Input, InputEvent, InputState, RopeExt, TextDecoration,
        TextDecorationCollection,
    },
    v_flex,
};
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, HighlightStyle, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Render, Styled, Subscription, Window,
    div, px,
};
use regex::{Regex, RegexBuilder};
use std::ops::Range;

const ALL_MATCHES_ALPHA: f32 = 0.28;
const CURRENT_MATCH_ALPHA: f32 = 0.62;

/// Active tab of the Search & Replace modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Find,
    Replace,
}

/// Events emitted by the Search & Replace modal.
#[derive(Debug, Clone, Copy)]
pub enum SearchBarEvent {
    Closed,
}

struct MatchDecorations {
    editor_id: gpui_kit::EntityId,
    all: TextDecorationCollection,
    current: TextDecorationCollection,
}

/// Centered floating modal for Searching and Replacing in the active editor.
pub struct SearchBar {
    visible: bool,
    mode: SearchMode,
    find_input: Entity<InputState>,
    replace_input: Entity<InputState>,
    match_case: bool,
    whole_word: bool,
    use_regex: bool,
    matches: Vec<Range<usize>>,
    current_index: Option<usize>,
    active_editor: Option<Entity<EditorState>>,
    decorations: Option<MatchDecorations>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SearchBarEvent> for SearchBar {}

impl SearchBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let s = tr();
        let find_input = cx.new(|cx| InputState::new(window, cx).placeholder(s.search_placeholder));
        let replace_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(s.replace_placeholder));

        let sub = cx.subscribe_in(
            &find_input,
            window,
            |this: &mut Self, _, event, _window, cx| {
                if matches!(event, InputEvent::Change) && this.visible {
                    this.recompute_matches(true, cx);
                }
            },
        );

        Self {
            visible: false,
            mode: SearchMode::Find,
            find_input,
            replace_input,
            match_case: false,
            whole_word: false,
            use_regex: false,
            matches: Vec::new(),
            current_index: None,
            active_editor: None,
            decorations: None,
            _subscriptions: vec![sub],
        }
    }

    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn refresh_locale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = tr();
        self.find_input.update(cx, |inp, cx| {
            inp.set_placeholder(s.search_placeholder, window, cx);
        });
        self.replace_input.update(cx, |inp, cx| {
            inp.set_placeholder(s.replace_placeholder, window, cx);
        });
        cx.notify();
    }

    pub fn set_editor(&mut self, editor: Option<Entity<EditorState>>, cx: &mut Context<Self>) {
        let changed = self.active_editor.as_ref().map(Entity::entity_id)
            != editor.as_ref().map(Entity::entity_id);
        if changed {
            self.clear_decorations(cx);
            self.decorations = None;
            self.active_editor = editor;
            if self.visible {
                self.recompute_matches(false, cx);
            }
        }
    }

    /// Re-apply highlight decorations (e.g. after switching Dark / Light themes).
    pub fn refresh_decorations(&mut self, cx: &mut Context<Self>) {
        if self.visible {
            self.apply_decorations(cx);
        }
    }

    /// Open the centered Search/Replace modal on the specified tab (`Find` or `Replace`).
    pub fn open(
        &mut self,
        mode: SearchMode,
        editor: Option<Entity<EditorState>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_editor(editor.clone(), cx);
        self.mode = mode;
        self.visible = true;

        // Pre-populate search query from a short single-line selection if present.
        if let Some(ed) = editor {
            let state = ed.read(cx);
            let sel = state.selected_range();
            let text = state.text().to_string();
            if !sel.is_empty()
                && sel.end <= text.len()
                && text.is_char_boundary(sel.start)
                && text.is_char_boundary(sel.end)
            {
                let selected = &text[sel];
                if !selected.contains('\n') && selected.len() <= 120 {
                    self.find_input.update(cx, |inp, cx| {
                        inp.set_value(selected, window, cx);
                    });
                }
            }
        }

        self.focus_active_input(window, cx);
        self.recompute_matches(false, cx);
        cx.notify();
    }

    fn focus_active_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        let query_non_empty = !self.find_input.read(cx).value().is_empty();
        let target = if self.mode == SearchMode::Replace && query_non_empty {
            self.replace_input.clone()
        } else {
            self.find_input.clone()
        };
        window.defer(cx, move |window, cx| {
            target.update(cx, |inp, cx| inp.focus(window, cx));
        });
    }

    fn switch_mode(&mut self, mode: SearchMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.focus_active_input(window, cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.clear_decorations(cx);
        self.matches.clear();
        self.current_index = None;
        cx.emit(SearchBarEvent::Closed);
        cx.notify();
    }

    fn build_regex(&self, query: &str) -> Option<Regex> {
        if query.is_empty() {
            return None;
        }
        let pattern = if self.use_regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        let pattern = if self.whole_word {
            format!(r"\b{pattern}\b")
        } else {
            pattern
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
            .ok()
    }

    pub fn recompute_matches(&mut self, jump_to_first: bool, cx: &mut Context<Self>) {
        self.matches.clear();
        self.current_index = None;

        let query = self.find_input.read(cx).value().to_string();
        let Some(re) = self.build_regex(&query) else {
            self.clear_decorations(cx);
            cx.notify();
            return;
        };
        let Some(editor) = self.active_editor.clone() else {
            self.clear_decorations(cx);
            cx.notify();
            return;
        };

        let text = editor.read(cx).text().to_string();
        self.matches = re.find_iter(&text).map(|m| m.start()..m.end()).collect();
        if !self.matches.is_empty() {
            self.current_index = Some(0);
            if jump_to_first {
                self.scroll_to_current_match_without_stealing_focus(cx);
            }
        }
        self.apply_decorations(cx);
        cx.notify();
    }

    pub fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.matches.is_empty() {
            self.recompute_matches(true, cx);
            return;
        }
        let len = self.matches.len();
        let next = match self.current_index {
            Some(idx) if forward => (idx + 1) % len,
            Some(idx) => (idx + len - 1) % len,
            None => 0,
        };
        self.current_index = Some(next);
        self.scroll_to_current_match_without_stealing_focus(cx);
        self.apply_current_decoration(cx);
        cx.notify();
    }

    /// Scroll & unfold the editor to the current match WITHOUT stealing keyboard focus
    /// from the Search/Replace modal inputs.
    fn scroll_to_current_match_without_stealing_focus(&self, cx: &mut App) {
        let (Some(idx), Some(editor)) = (self.current_index, &self.active_editor) else {
            return;
        };
        let Some(range) = self.matches.get(idx).cloned() else {
            return;
        };
        editor.update(cx, |state, cx| {
            let pos = state.text().offset_to_position(range.start);
            state.unfold_at(pos, cx);
            state.set_selected_range(range, cx);
        });
    }

    fn ensure_decorations(&mut self, cx: &mut App) -> Option<(TextDecorationCollection, TextDecorationCollection)> {
        let editor = self.active_editor.clone()?;
        let editor_id = editor.entity_id();
        if let Some(dec) = &self.decorations {
            if dec.editor_id == editor_id {
                return Some((dec.all.clone(), dec.current.clone()));
            }
            dec.all.clear(cx);
            dec.current.clear(cx);
        }
        let (current, all) = editor.update(cx, |state, cx| {
            let current = state.create_decorations_collection(Vec::new(), cx);
            let all = state.create_decorations_collection(Vec::new(), cx);
            (current, all)
        });
        self.decorations = Some(MatchDecorations {
            editor_id,
            all: all.clone(),
            current: current.clone(),
        });
        Some((all, current))
    }

    fn apply_decorations(&mut self, cx: &mut App) {
        if self.matches.is_empty() {
            self.clear_decorations(cx);
            return;
        }
        let Some((all, _)) = self.ensure_decorations(cx) else {
            return;
        };
        let style = HighlightStyle {
            background_color: Some(cx.theme().selection.alpha(ALL_MATCHES_ALPHA)),
            ..Default::default()
        };
        let items: Vec<TextDecoration> = self
            .matches
            .iter()
            .map(|r| TextDecoration::new(r.clone(), style))
            .collect();
        all.set(items, cx);
        self.apply_current_decoration(cx);
    }

    fn apply_current_decoration(&mut self, cx: &mut App) {
        let Some((_, current)) = self.ensure_decorations(cx) else {
            return;
        };
        let style = HighlightStyle {
            background_color: Some(cx.theme().selection.alpha(CURRENT_MATCH_ALPHA)),
            ..Default::default()
        };
        let item = self
            .current_index
            .and_then(|i| self.matches.get(i))
            .map(|r| TextDecoration::new(r.clone(), style));
        current.set(item.into_iter().collect(), cx);
    }

    fn clear_decorations(&self, cx: &mut App) {
        if let Some(dec) = &self.decorations {
            dec.all.clear(cx);
            dec.current.clear(cx);
        }
    }

    pub fn replace_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(idx), Some(editor)) = (self.current_index, self.active_editor.clone()) else {
            return;
        };
        let Some(range) = self.matches.get(idx).cloned() else {
            return;
        };
        if !editor.read(cx).is_editable() {
            return;
        }
        let replacement = self.replace_input.read(cx).value().to_string();
        editor.update(cx, |state, cx| {
            replace_editor_range(state, range, &replacement, window, cx);
        });
        self.recompute_matches(true, cx);
    }

    pub fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.find_input.read(cx).value().to_string();
        let Some(re) = self.build_regex(&query) else {
            return;
        };
        let Some(editor) = self.active_editor.clone() else {
            return;
        };
        if !editor.read(cx).is_editable() {
            return;
        }
        let replacement = self.replace_input.read(cx).value().to_string();
        let current_text = editor.read(cx).text().to_string();
        let replaced = if self.use_regex {
            re.replace_all(&current_text, replacement.as_str()).into_owned()
        } else {
            re.replace_all(&current_text, regex::NoExpand(replacement.as_str()))
                .into_owned()
        };
        editor.update(cx, |state, cx| {
            replace_editor_text_undoable(state, &replaced, window, cx);
        });
        self.recompute_matches(false, cx);
    }
}

impl Render for SearchBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = tr();
        let border = cx.theme().border;
        let bg = cx.theme().popover;
        let header_bg = cx.theme().title_bar;
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let primary_fg = cx.theme().primary_foreground;
        let danger = cx.theme().danger;
        let secondary = cx.theme().secondary;

        let query_empty = self.find_input.read(cx).value().is_empty();
        let has_matches = !self.matches.is_empty();
        let editable = self
            .active_editor
            .as_ref()
            .is_some_and(|e| e.read(cx).is_editable());

        let count_text = if query_empty {
            String::new()
        } else if has_matches {
            format!(
                "{} / {}",
                self.current_index.map_or(0, |i| i + 1),
                self.matches.len()
            )
        } else {
            s.search_no_results.to_string()
        };

        let is_find_tab = self.mode == SearchMode::Find;
        let case_active = self.match_case;
        let word_active = self.whole_word;
        let regex_active = self.use_regex;

        // Centered floating modal card (stops click propagation so editor behind isn't focused)
        let mut card = v_flex()
            .id("scribolt-search-modal")
            .w(px(520.0))
            .rounded_xl()
            .bg(bg)
            .border_1()
            .border_color(border)
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.close(cx)))
            // Modal header with Search / Replace tabs + match counter + close button
            .child(
                h_flex()
                    .w_full()
                    .h(px(40.0))
                    .px_3()
                    .bg(header_bg)
                    .border_b_1()
                    .border_color(border)
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .p(px(2.0))
                            .gap(px(2.0))
                            .rounded_md()
                            .bg(bg)
                            .border_1()
                            .border_color(border)
                            .child(
                                h_flex()
                                    .id("search-tab-find")
                                    .px_3()
                                    .py(px(3.0))
                                    .gap_1p5()
                                    .rounded_sm()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_xs()
                                    .when_else(
                                        is_find_tab,
                                        |el| el.bg(primary).text_color(primary_fg).font_semibold(),
                                        |el| el.text_color(muted).hover(|h| h.text_color(fg)),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                                            this.switch_mode(SearchMode::Find, window, cx);
                                        }),
                                    )
                                    .child(Icon::new(IconName::Search).size(px(12.0)))
                                    .child(s.search_tab_find),
                            )
                            .child(
                                h_flex()
                                    .id("search-tab-replace")
                                    .px_3()
                                    .py(px(3.0))
                                    .gap_1p5()
                                    .rounded_sm()
                                    .items_center()
                                    .cursor_pointer()
                                    .text_xs()
                                    .when_else(
                                        !is_find_tab,
                                        |el| el.bg(primary).text_color(primary_fg).font_semibold(),
                                        |el| el.text_color(muted).hover(|h| h.text_color(fg)),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                                            this.switch_mode(SearchMode::Replace, window, cx);
                                        }),
                                    )
                                    .child(Icon::new(IconName::RefreshCw).size(px(12.0)))
                                    .child(s.search_tab_replace),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .children((!count_text.is_empty()).then(|| {
                                div()
                                    .px_2()
                                    .py(px(2.0))
                                    .rounded_full()
                                    .bg(if has_matches {
                                        secondary.opacity(0.8)
                                    } else {
                                        danger.opacity(0.14)
                                    })
                                    .text_xs()
                                    .text_color(if has_matches { fg } else { danger })
                                    .child(count_text)
                            }))
                            .child(
                                Button::new("srch-close")
                                    .icon(Icon::new(IconName::Close).size(px(13.0)))
                                    .xsmall()
                                    .ghost()
                                    .w(px(24.0))
                                    .h(px(24.0))
                                    .rounded_md()
                                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                            ),
                    ),
            );

        // Modal body
        let mut body = v_flex()
            .w_full()
            .p_3()
            .gap_2p5()
            // Find input row (shown on both Search and Replace tabs)
            .child(
                div()
                    .w_full()
                    .on_action(cx.listener(|this, enter: &Enter, _, cx| {
                        this.step(!enter.shift, cx);
                    }))
                    .child(Input::new(&self.find_input).bordered(true).small()),
            );

        // Replace input row (shown ONLY on the Replace tab)
        if !is_find_tab {
            body = body.child(
                div()
                    .w_full()
                    .on_action(cx.listener(|this, _: &Enter, window, cx| {
                        this.replace_current(window, cx);
                    }))
                    .child(Input::new(&self.replace_input).bordered(true).small()),
            );
            if !editable {
                body = body.child(
                    div()
                        .text_xs()
                        .text_color(danger)
                        .child(s.search_readonly_hint),
                );
            }
        }

        // Bottom controls row: match options on left, navigation/replace actions on right
        let mut right_controls = h_flex()
            .items_center()
            .gap_1p5()
            .child(
                Button::new("srch-prev")
                    .icon(Icon::new(IconName::ChevronUp).size(px(14.0)))
                    .xsmall()
                    .ghost()
                    .tooltip(s.search_prev)
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
            )
            .child(
                Button::new("srch-next")
                    .icon(Icon::new(IconName::ChevronDown).size(px(14.0)))
                    .xsmall()
                    .ghost()
                    .tooltip(s.search_next)
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
            );

        if !is_find_tab && editable {
            right_controls = right_controls
                .child(div().w(px(1.0)).h(px(16.0)).mx(px(2.0)).bg(border))
                .child(
                    Button::new("srch-replace")
                        .label(s.search_replace)
                        .xsmall()
                        .ghost()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.replace_current(window, cx);
                        })),
                )
                .child(
                    Button::new("srch-replace-all")
                        .label(s.search_replace_all)
                        .xsmall()
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.replace_all(window, cx);
                        })),
                );
        }

        body = body.child(
            h_flex()
                .w_full()
                .pt_0p5()
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("srch-case")
                                .label("Aa")
                                .xsmall()
                                .tooltip(s.search_match_case)
                                .apply_variant(case_active)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.match_case = !this.match_case;
                                    this.recompute_matches(true, cx);
                                })),
                        )
                        .child(
                            Button::new("srch-word")
                                .label("\\b")
                                .xsmall()
                                .tooltip(s.search_whole_word)
                                .apply_variant(word_active)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.whole_word = !this.whole_word;
                                    this.recompute_matches(true, cx);
                                })),
                        )
                        .child(
                            Button::new("srch-regex")
                                .label(".*")
                                .xsmall()
                                .tooltip(s.search_regex)
                                .apply_variant(regex_active)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.use_regex = !this.use_regex;
                                    this.recompute_matches(true, cx);
                                })),
                        ),
                )
                .child(right_controls),
        );

        card = card.child(body);

        // Position centered near upper-middle of the editor canvas
        div()
            .absolute()
            .top(px(28.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(card)
    }
}

trait ToggleButtonVariant {
    fn apply_variant(self, active: bool) -> Self;
}

impl ToggleButtonVariant for Button {
    fn apply_variant(self, active: bool) -> Self {
        if active { self.primary() } else { self.ghost() }
    }
}

trait FluentWhenElse: Sized {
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

impl<T> FluentWhenElse for T {}
