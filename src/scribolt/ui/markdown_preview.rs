//! Live-synced Markdown preview state for side-by-side editing.

use crate::scribolt::ui::tab::TabId;
use gpui_kit::component::input::{EditorState, InputEvent};
use gpui_kit::component::text::TextViewState;
use gpui_kit::{App, AppContext, Entity, Subscription};

/// Keeps a `TextViewState` synchronized with a Markdown `EditorState`.
pub struct MarkdownPreview {
    pub tab_id: TabId,
    pub view_state: Entity<TextViewState>,
    _subscription: Subscription,
}

impl MarkdownPreview {
    /// Bind a live Markdown preview to the given editor tab.
    pub fn bind(tab_id: TabId, content: &Entity<EditorState>, cx: &mut App) -> Entity<Self> {
        let initial = content.read(cx).text().to_string();
        let view_state = cx.new(|cx| TextViewState::markdown(&initial, cx));
        let view_state_for_sub = view_state.clone();
        let content_clone = content.clone();

        cx.new(|cx| {
            let subscription = cx.subscribe(&content_clone, move |_this: &mut Self, state, event, cx| {
                if matches!(event, InputEvent::Change) {
                    let markdown = state.read(cx).text().to_string();
                    view_state_for_sub.update(cx, |tv, cx| {
                        tv.set_text(&markdown, cx);
                    });
                }
            });
            Self {
                tab_id,
                view_state,
                _subscription: subscription,
            }
        })
    }
}
