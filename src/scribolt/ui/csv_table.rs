//! Interactive CSV table delegate backed by `gpui_kit::component::table::DataTable`.

use crate::scribolt::files::csv_support::CsvData;
use gpui_kit::component::{ActiveTheme, StyledExt};
use gpui_kit::component::table::{Column, TableDelegate, TableState};
use gpui_kit::{App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

/// `TableDelegate` displaying parsed CSV headers and rows with a row-number gutter.
pub struct CsvTableDelegate {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    columns: Vec<Column>,
}

impl CsvTableDelegate {
    #[must_use]
    pub fn new(data: CsvData) -> Self {
        let mut columns = Vec::with_capacity(data.headers.len() + 1);
        columns.push(Column::new("row-num", "#").width(px(52.0)));
        for (idx, header) in data.headers.iter().enumerate() {
            let max_chars = data
                .rows
                .iter()
                .take(100)
                .filter_map(|r| r.get(idx))
                .map(|cell| cell.chars().count())
                .max()
                .unwrap_or(0)
                .max(header.chars().count())
                .clamp(8, 36);
            let width = (max_chars as f32 * 8.5 + 24.0).clamp(90.0, 320.0);
            columns.push(Column::new(format!("col-{idx}"), header.clone()).width(px(width)));
        }

        Self {
            headers: data.headers,
            rows: data.rows,
            columns,
        }
    }
}

impl TableDelegate for CsvTableDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.headers.len() + 1
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns.get(col_ix).cloned().unwrap_or_default()
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let label = if col_ix == 0 {
            "#".to_string()
        } else {
            self.headers.get(col_ix - 1).cloned().unwrap_or_default()
        };
        div()
            .size_full()
            .text_sm()
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(SharedString::from(label))
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        if col_ix == 0 {
            return div()
                .size_full()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from((row_ix + 1).to_string()));
        }
        let text = self
            .rows
            .get(row_ix)
            .and_then(|row| row.get(col_ix - 1))
            .cloned()
            .unwrap_or_default();
        div()
            .size_full()
            .text_sm()
            .text_color(cx.theme().foreground)
            .child(SharedString::from(text))
    }
}
