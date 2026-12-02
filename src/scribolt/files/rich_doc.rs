//! Pure-Rust loaders & precision structural parsers for common non-plain-text formats:
//! - Images: PNG, JPG/JPEG, WebP, GIF, BMP, ICO, TIFF
//! - Spreadsheets: XLSX, XLS, XLSM, XLSB, ODS (via `calamine`)
//! - Word & Office Docs:
//!   - DOCX: full `styles.xml` + `numbering.xml` + `_rels` + `<w:sdt>` + footnotes + tables + run coalescing
//!   - DOC: magic-byte sniffing (DOCX/RTF/HTML/XML) + Word 97-2003 OLE2 FIB/Piece Table (`PlcPcd`) + table reconstruction
//!   - ODT: ordered `<office:text>` headings, lists, tables, and inline spacing
//!   - RTF: codepage-aware (`\ansicpg936` GBK / Big5 / Shift-JIS / UTF-8 / CP1252) + formatting + tables
//!   - PPTX: slide titles, nested bullets, bold/italic, tables, and speaker notes
//! - PDF: page-by-page extraction with smart paragraph reconstruction, de-hyphenation,
//!   CJK kerning cleanup, heading/list recognition, and running page-number filtering.

use crate::scribolt::files::csv_support::{CsvData, DEFAULT_DELIMITER};
use calamine::{Data, Reader, open_workbook_auto};
use encoding_rs::Encoding;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;

/// High-level category for rich/binary documents that open in a dedicated viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RichDocKind {
    Image,
    Spreadsheet,
    Word,
    Presentation,
    Pdf,
}

/// Detect whether `path` should automatically open in a rich document viewer.
#[must_use]
pub fn detect_rich_doc_kind(path: &Path) -> Option<RichDocKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "tif" | "tiff" => {
            Some(RichDocKind::Image)
        }
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" => Some(RichDocKind::Spreadsheet),
        "docx" | "doc" | "odt" | "rtf" => Some(RichDocKind::Word),
        "pptx" => Some(RichDocKind::Presentation),
        "pdf" => Some(RichDocKind::Pdf),
        _ => None,
    }
}

/// A single worksheet extracted from an Excel / ODS workbook.
#[derive(Debug, Clone)]
pub struct SpreadsheetSheet {
    pub name: String,
    pub data: CsvData,
}

impl SpreadsheetSheet {
    /// Convert a preview slice of the sheet into Markdown table text for AI context or Copy.
    #[must_use]
    pub fn to_markdown(&self, max_rows: usize) -> String {
        let mut out = String::new();
        out.push_str(&format!("### {}\n\n", self.name));
        if self.data.headers.is_empty() {
            return out;
        }
        out.push('|');
        for h in &self.data.headers {
            out.push(' ');
            out.push_str(&escape_md_cell(h));
            out.push_str(" |");
        }
        out.push('\n');
        out.push('|');
        for _ in &self.data.headers {
            out.push_str(" --- |");
        }
        out.push('\n');
        for row in self.data.rows.iter().take(max_rows) {
            out.push('|');
            for cell in row {
                out.push(' ');
                out.push_str(&escape_md_cell(cell));
                out.push_str(" |");
            }
            out.push('\n');
        }
        if self.data.rows.len() > max_rows {
            out.push_str(&format!(
                "\n... ({} total rows)\n",
                self.data.rows.len()
            ));
        }
        out
    }
}

/// Fully loaded rich document ready for rendering.
#[derive(Debug, Clone)]
pub enum LoadedRichDoc {
    Image {
        path: PathBuf,
        format_label: String,
        width: Option<u32>,
        height: Option<u32>,
        byte_len: u64,
    },
    Spreadsheet {
        path: PathBuf,
        format_label: String,
        sheets: Vec<SpreadsheetSheet>,
        byte_len: u64,
    },
    Document {
        path: PathBuf,
        kind: RichDocKind,
        format_label: String,
        meta_badge: String,
        markdown: String,
        plain_text: String,
        byte_len: u64,
    },
}

/// Load a rich/binary file from disk according to its detected [`RichDocKind`].
pub fn load_rich_document(path: &Path) -> anyhow::Result<LoadedRichDoc> {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let byte_len = fs::metadata(&canonical).map(|m| m.len()).unwrap_or(0);
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let kind = detect_rich_doc_kind(&canonical)
        .ok_or_else(|| anyhow::anyhow!("Unsupported rich document format: .{ext}"))?;

    match kind {
        RichDocKind::Image => load_image(&canonical, &ext, byte_len),
        RichDocKind::Spreadsheet => load_spreadsheet(&canonical, &ext, byte_len),
        RichDocKind::Word => match ext.as_str() {
            "docx" => load_docx(&canonical, byte_len),
            "odt" => load_odt(&canonical, byte_len),
            "rtf" => load_rtf(&canonical, byte_len),
            "doc" => load_legacy_doc(&canonical, byte_len),
            _ => anyhow::bail!("Unsupported word format: .{ext}"),
        },
        RichDocKind::Presentation => load_pptx(&canonical, byte_len),
        RichDocKind::Pdf => load_pdf(&canonical, byte_len),
    }
}

/// Format byte size in human-readable form (`B`, `KB`, `MB`).
#[must_use]
pub fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

// ============================================================================
// Images & Spreadsheets
// ============================================================================

fn load_image(path: &Path, ext: &str, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let dims = imagesize::size(path).ok();
    Ok(LoadedRichDoc::Image {
        path: path.to_path_buf(),
        format_label: ext.to_ascii_uppercase(),
        width: dims.map(|d| d.width as u32),
        height: dims.map(|d| d.height as u32),
        byte_len,
    })
}

fn load_spreadsheet(path: &Path, ext: &str, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let mut workbook = open_workbook_auto(path)?;
    let sheet_names = workbook.sheet_names().to_vec();
    let mut sheets = Vec::with_capacity(sheet_names.len());

    for name in sheet_names {
        let Ok(range) = workbook.worksheet_range(&name) else {
            continue;
        };
        let mut all_rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(format_cell_data).collect())
            .collect();

        // Trim trailing completely empty rows
        while all_rows
            .last()
            .is_some_and(|r| r.iter().all(|c| c.is_empty()))
        {
            all_rows.pop();
        }

        let max_cols = all_rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let (headers, rows) = if all_rows.is_empty() {
            (vec!["A".to_string()], Vec::new())
        } else {
            let mut h = all_rows.remove(0);
            for (idx, cell) in h.iter_mut().enumerate() {
                if cell.trim().is_empty() {
                    *cell = excel_col_name(idx);
                }
            }
            while h.len() < max_cols {
                h.push(excel_col_name(h.len()));
            }
            for row in &mut all_rows {
                while row.len() < max_cols {
                    row.push(String::new());
                }
            }
            (h, all_rows)
        };

        sheets.push(SpreadsheetSheet {
            name,
            data: CsvData {
                headers,
                rows,
                delimiter: DEFAULT_DELIMITER,
                dropped_records: 0,
            },
        });
    }

    if sheets.is_empty() {
        sheets.push(SpreadsheetSheet {
            name: "Sheet1".to_string(),
            data: CsvData {
                headers: vec!["A".to_string()],
                rows: Vec::new(),
                delimiter: DEFAULT_DELIMITER,
                dropped_records: 0,
            },
        });
    }

    Ok(LoadedRichDoc::Spreadsheet {
        path: path.to_path_buf(),
        format_label: ext.to_ascii_uppercase(),
        sheets,
        byte_len,
    })
}

fn format_cell_data(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if (f.fract()).abs() < 1e-9 && f.abs() < 1e15 {
                format!("{:.0}", f)
            } else {
                format!("{f}")
            }
        }
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Data::DateTime(dt) => format_excel_serial_datetime(dt.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#{e:?}"),
    }
}

fn format_excel_serial_datetime(serial: f64) -> String {
    if !serial.is_finite() || serial < 0.0 {
        return format!("{serial}");
    }
    let days = serial.floor() as i64;
    let frac = serial - serial.floor();
    let total_secs = (frac * 86_400.0).round() as u32;
    let Some(base) = time::Date::from_calendar_date(1899, time::Month::December, 30).ok() else {
        return format!("{serial}");
    };
    let Some(date) = base.checked_add(time::Duration::days(days)) else {
        return format!("{serial}");
    };
    if total_secs == 0 {
        format!(
            "{:04}-{:02}-{:02}",
            date.year(),
            date.month() as u8,
            date.day()
        )
    } else {
        let h = (total_secs / 3600) % 24;
        let m = (total_secs % 3600) / 60;
        let s = total_secs % 60;
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            date.year(),
            date.month() as u8,
            date.day(),
            h,
            m,
            s
        )
    }
}

fn excel_col_name(mut index: usize) -> String {
    let mut name = String::new();
    loop {
        let rem = index % 26;
        name.insert(0, (b'A' + rem as u8) as char);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    name
}

// ============================================================================
// DOCX Precision Parser (styles.xml + numbering.xml + _rels + footnotes + sdt)
// ============================================================================

#[derive(Debug, Clone, Default)]
struct DocxStyleInfo {
    name: String,
    based_on: Option<String>,
    outline_level: Option<usize>,
    bold: bool,
    italic: bool,
    is_quote: bool,
    is_list: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet,
    Ordered,
}

#[derive(Debug, Default)]
struct DocxContext {
    styles: HashMap<String, DocxStyleInfo>,
    /// `numId -> abstractNumId`
    num_to_abstract: HashMap<String, String>,
    /// `(abstractNumId, ilvl) -> ListKind`
    list_kinds: HashMap<(String, usize), ListKind>,
    /// `rId -> hyperlink URL`
    hyperlinks: HashMap<String, String>,
    /// `footnoteId -> plain/md text`
    footnotes: HashMap<String, String>,
}

impl DocxContext {
    fn resolve_style(&self, style_id: &str) -> DocxStyleInfo {
        let mut resolved = DocxStyleInfo::default();
        let mut visited = HashSet::new();
        let mut cur = Some(style_id.to_string());
        let mut chain = Vec::new();
        while let Some(id) = cur {
            if !visited.insert(id.clone()) {
                break;
            }
            if let Some(info) = self.styles.get(&id) {
                chain.push(info);
                cur = info.based_on.clone();
            } else {
                break;
            }
        }
        // Apply from root ancestor down to concrete style
        for info in chain.into_iter().rev() {
            if !info.name.is_empty() {
                resolved.name = info.name.clone();
            }
            if info.outline_level.is_some() {
                resolved.outline_level = info.outline_level;
            }
            if info.bold {
                resolved.bold = true;
            }
            if info.italic {
                resolved.italic = true;
            }
            if info.is_quote {
                resolved.is_quote = true;
            }
            if info.is_list {
                resolved.is_list = true;
            }
        }
        if resolved.outline_level.is_none() {
            resolved.outline_level = detect_heading_level(style_id)
                .or_else(|| detect_heading_level(&resolved.name));
        }
        resolved
    }

    fn list_kind_for(&self, num_id: &str, ilvl: usize) -> ListKind {
        if let Some(abs_id) = self.num_to_abstract.get(num_id) {
            if let Some(&kind) = self.list_kinds.get(&(abs_id.clone(), ilvl)) {
                return kind;
            }
            if let Some(&kind) = self.list_kinds.get(&(abs_id.clone(), 0)) {
                return kind;
            }
        }
        ListKind::Bullet
    }
}

fn read_zip_text(archive: &mut ZipArchive<BufReader<File>>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

fn parse_docx_styles_xml(xml: &str) -> HashMap<String, DocxStyleInfo> {
    let mut map = HashMap::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return map;
    };
    for st in doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "style")
    {
        let Some(style_id) = attr_val(st, "styleId") else {
            continue;
        };
        let mut info = DocxStyleInfo::default();
        for child in st.children().filter(|n| n.is_element()) {
            match child.tag_name().name() {
                "name" => {
                    if let Some(v) = attr_val(child, "val") {
                        info.name = v.to_string();
                        let lower = v.to_ascii_lowercase();
                        if lower.contains("quote") || lower.contains("引用") {
                            info.is_quote = true;
                        }
                        if lower.contains("list") || lower.contains("列表") {
                            info.is_list = true;
                        }
                    }
                }
                "basedOn" => {
                    info.based_on = attr_val(child, "val").map(ToString::to_string);
                }
                "pPr" => {
                    for p_child in child.children().filter(|n| n.is_element()) {
                        match p_child.tag_name().name() {
                            "outlineLvl" => {
                                if let Some(lvl) =
                                    attr_val(p_child, "val").and_then(|v| v.parse::<usize>().ok())
                                {
                                    if lvl < 6 {
                                        info.outline_level = Some(lvl + 1);
                                    }
                                }
                            }
                            "numPr" => info.is_list = true,
                            _ => {}
                        }
                    }
                }
                "rPr" => {
                    for r_child in child.children().filter(|n| n.is_element()) {
                        let off = is_xml_flag_off(r_child);
                        match r_child.tag_name().name() {
                            "b" | "bCs" if !off => info.bold = true,
                            "i" | "iCs" if !off => info.italic = true,
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        if info.outline_level.is_none() {
            info.outline_level =
                detect_heading_level(&info.name).or_else(|| detect_heading_level(style_id));
        }
        map.insert(style_id.to_string(), info);
    }
    map
}

fn parse_docx_numbering_xml(
    xml: &str,
) -> (HashMap<String, String>, HashMap<(String, usize), ListKind>) {
    let mut num_to_abstract = HashMap::new();
    let mut list_kinds = HashMap::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return (num_to_abstract, list_kinds);
    };

    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "abstractNum" => {
                let Some(abs_id) = attr_val(node, "abstractNumId") else {
                    continue;
                };
                for lvl in node
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "lvl")
                {
                    let ilvl = attr_val(lvl, "ilvl")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(0);
                    let num_fmt = lvl
                        .children()
                        .find(|c| c.is_element() && c.tag_name().name() == "numFmt")
                        .and_then(|c| attr_val(c, "val"))
                        .unwrap_or("bullet");
                    let kind = match num_fmt {
                        "bullet" | "none" => ListKind::Bullet,
                        _ => ListKind::Ordered,
                    };
                    list_kinds.insert((abs_id.to_string(), ilvl), kind);
                }
            }
            "num" => {
                if let Some(num_id) = attr_val(node, "numId") {
                    if let Some(abs_id) = node
                        .children()
                        .find(|c| c.is_element() && c.tag_name().name() == "abstractNumId")
                        .and_then(|c| attr_val(c, "val"))
                    {
                        num_to_abstract.insert(num_id.to_string(), abs_id.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    (num_to_abstract, list_kinds)
}

fn parse_docx_rels_xml(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return map;
    };
    for rel in doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "Relationship")
    {
        let rtype = attr_val(rel, "Type").unwrap_or("");
        if rtype.ends_with("/hyperlink") {
            if let (Some(id), Some(target)) = (attr_val(rel, "Id"), attr_val(rel, "Target")) {
                map.insert(id.to_string(), target.to_string());
            }
        }
    }
    map
}

fn parse_docx_footnotes_xml(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return map;
    };
    for fn_node in doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "footnote")
    {
        let Some(id) = attr_val(fn_node, "id") else {
            continue;
        };
        if id == "-1" || id == "0" {
            continue;
        }
        let mut text = String::new();
        for t in fn_node
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "t")
        {
            if let Some(s) = t.text() {
                text.push_str(s);
            }
        }
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            map.insert(id.to_string(), trimmed.to_string());
        }
    }
    map
}

/// Parse OOXML `.docx` (`word/document.xml` + `styles.xml` + `numbering.xml` + `_rels` + `footnotes.xml`).
fn load_docx(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    let document_xml = read_zip_text(&mut archive, "word/document.xml")
        .ok_or_else(|| anyhow::anyhow!("Missing word/document.xml in DOCX archive"))?;

    let mut ctx = DocxContext::default();
    if let Some(styles_xml) = read_zip_text(&mut archive, "word/styles.xml") {
        ctx.styles = parse_docx_styles_xml(&styles_xml);
    }
    if let Some(num_xml) = read_zip_text(&mut archive, "word/numbering.xml") {
        let (n2a, kinds) = parse_docx_numbering_xml(&num_xml);
        ctx.num_to_abstract = n2a;
        ctx.list_kinds = kinds;
    }
    if let Some(rels_xml) = read_zip_text(&mut archive, "word/_rels/document.xml.rels") {
        ctx.hyperlinks = parse_docx_rels_xml(&rels_xml);
    }
    if let Some(fn_xml) = read_zip_text(&mut archive, "word/footnotes.xml") {
        ctx.footnotes = parse_docx_footnotes_xml(&fn_xml);
    }

    let (markdown, plain_text, para_count) = parse_docx_with_context(&document_xml, &ctx)?;
    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Word,
        format_label: "DOCX".to_string(),
        meta_badge: format!("{para_count} 段落"),
        markdown,
        plain_text,
        byte_len,
    })
}

#[cfg(test)]
pub(crate) fn parse_docx_xml(xml: &str) -> anyhow::Result<(String, String, usize)> {
    parse_docx_with_context(xml, &DocxContext::default())
}

#[derive(Default)]
struct DocxRenderState {
    md: String,
    plain: String,
    para_count: usize,
    in_list: bool,
    /// `(num_id, ilvl) -> next 1-based counter`
    list_counters: HashMap<(String, usize), usize>,
    used_footnotes: Vec<String>,
}

impl DocxRenderState {
    fn end_list_if_needed(&mut self) {
        if self.in_list {
            if !self.md.ends_with("\n\n") {
                self.md.push('\n');
            }
            self.in_list = false;
        }
    }
}

fn parse_docx_with_context(
    xml: &str,
    ctx: &DocxContext,
) -> anyhow::Result<(String, String, usize)> {
    let doc = roxmltree::Document::parse(xml)?;
    let Some(body) = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "body")
    else {
        return Ok((String::new(), String::new(), 0));
    };

    let mut state = DocxRenderState::default();
    walk_docx_block_container(body, ctx, &mut state, false);
    state.end_list_if_needed();

    // Append referenced footnotes at the bottom
    if !state.used_footnotes.is_empty() {
        let mut seen = HashSet::new();
        let mut footer_lines = Vec::new();
        for fn_id in &state.used_footnotes {
            if seen.insert(fn_id.clone()) {
                if let Some(note) = ctx.footnotes.get(fn_id) {
                    footer_lines.push(format!("[^{fn_id}]: {note}"));
                }
            }
        }
        if !footer_lines.is_empty() {
            state.md.push_str("\n---\n\n");
            for line in &footer_lines {
                state.md.push_str(line);
                state.md.push('\n');
                state.plain.push_str(line);
                state.plain.push('\n');
            }
        }
    }

    Ok((
        state.md.trim().to_string(),
        state.plain.trim().to_string(),
        state.para_count,
    ))
}

fn walk_docx_block_container(
    container: roxmltree::Node<'_, '_>,
    ctx: &DocxContext,
    state: &mut DocxRenderState,
    in_quote: bool,
) {
    for child in container.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "p" => {
                let parsed = extract_docx_paragraph(child, ctx, &mut state.used_footnotes);
                let plain_trimmed = parsed.plain.trim();
                if plain_trimmed.is_empty() {
                    if parsed.has_page_break {
                        state.end_list_if_needed();
                        state.md.push_str("---\n\n");
                    }
                    // Render any textboxes embedded inside an otherwise empty anchor paragraph
                    for tb in parsed.textboxes {
                        state.end_list_if_needed();
                        for line in tb.lines() {
                            state.md.push_str(&format!("> {line}\n"));
                        }
                        state.md.push('\n');
                        state.plain.push_str(&tb);
                        state.plain.push('\n');
                        state.para_count += 1;
                    }
                    continue;
                }

                state.para_count += 1;
                let md_trimmed = parsed.md.trim();
                let quote_prefix = if in_quote || parsed.is_quote {
                    "> "
                } else {
                    ""
                };

                if let Some(level) = parsed.heading_level {
                    state.end_list_if_needed();
                    let hashes = "#".repeat(level.clamp(1, 6));
                    state
                        .md
                        .push_str(&format!("{quote_prefix}{hashes} {plain_trimmed}\n\n"));
                } else if let Some((num_id, ilvl, kind)) = parsed.list_info {
                    state.in_list = true;
                    let indent = "  ".repeat(ilvl.min(4));
                    match kind {
                        ListKind::Ordered => {
                            let counter = state
                                .list_counters
                                .entry((num_id.clone(), ilvl))
                                .or_insert(0);
                            *counter += 1;
                            let n = *counter;
                            // Reset deeper levels of the same list
                            state
                                .list_counters
                                .retain(|(nid, lvl), _| !(nid == &num_id && *lvl > ilvl));
                            state
                                .md
                                .push_str(&format!("{quote_prefix}{indent}{n}. {md_trimmed}\n"));
                        }
                        ListKind::Bullet => {
                            state
                                .md
                                .push_str(&format!("{quote_prefix}{indent}- {md_trimmed}\n"));
                        }
                    }
                } else {
                    state.end_list_if_needed();
                    let formatted = if quote_prefix.is_empty() {
                        md_trimmed.to_string()
                    } else {
                        md_trimmed
                            .lines()
                            .map(|l| format!("> {l}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    state.md.push_str(&formatted);
                    state.md.push_str("\n\n");
                }

                state.plain.push_str(plain_trimmed);
                state.plain.push('\n');

                if parsed.has_page_break {
                    state.end_list_if_needed();
                    state.md.push_str("---\n\n");
                }
                for tb in parsed.textboxes {
                    state.end_list_if_needed();
                    for line in tb.lines() {
                        state.md.push_str(&format!("> {line}\n"));
                    }
                    state.md.push('\n');
                    state.plain.push_str(&tb);
                    state.plain.push('\n');
                }
            }
            "tbl" => {
                state.end_list_if_needed();
                let table_md = extract_docx_table(child, ctx);
                if !table_md.is_empty() {
                    state.para_count += 1;
                    state.md.push_str(&table_md);
                    state.md.push('\n');
                    state.plain.push_str(&table_md);
                    state.plain.push('\n');
                }
            }
            // Content controls (WPS/Word templates/TOCs/covers) & tracked insertions
            "sdt" | "sdtContent" | "ins" | "smartTag" | "customXml" | "AlternateContent"
            | "Choice" => {
                walk_docx_block_container(child, ctx, state, in_quote);
            }
            // Skip deleted tracked changes & AlternateContent fallbacks (prevent duplicates)
            "del" | "moveFrom" | "Fallback" | "sectPr" => {}
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct RunStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

#[derive(Debug, Default)]
struct ParsedDocxParagraph {
    md: String,
    plain: String,
    heading_level: Option<usize>,
    list_info: Option<(String, usize, ListKind)>,
    is_quote: bool,
    has_page_break: bool,
    textboxes: Vec<String>,
}

fn extract_docx_paragraph(
    p: roxmltree::Node<'_, '_>,
    ctx: &DocxContext,
    used_footnotes: &mut Vec<String>,
) -> ParsedDocxParagraph {
    let mut out = ParsedDocxParagraph::default();
    let mut style_info = DocxStyleInfo::default();
    let mut direct_outline: Option<usize> = None;
    let mut direct_list: Option<(String, usize)> = None;

    if let Some(p_pr) = p
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "pPr")
    {
        for prop in p_pr.children().filter(|n| n.is_element()) {
            match prop.tag_name().name() {
                "pStyle" => {
                    if let Some(val) = attr_val(prop, "val") {
                        style_info = ctx.resolve_style(val);
                    }
                }
                "outlineLvl" => {
                    if let Some(lvl) = attr_val(prop, "val").and_then(|v| v.parse::<usize>().ok()) {
                        if lvl < 6 {
                            direct_outline = Some(lvl + 1);
                        }
                    }
                }
                "numPr" => {
                    let ilvl = prop
                        .children()
                        .find(|c| c.is_element() && c.tag_name().name() == "ilvl")
                        .and_then(|c| attr_val(c, "val"))
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(0);
                    let num_id = prop
                        .children()
                        .find(|c| c.is_element() && c.tag_name().name() == "numId")
                        .and_then(|c| attr_val(c, "val"))
                        .unwrap_or("0");
                    if num_id != "0" {
                        direct_list = Some((num_id.to_string(), ilvl));
                    }
                }
                "pageBreakBefore" if !is_xml_flag_off(prop) => {
                    out.has_page_break = true;
                }
                _ => {}
            }
        }
    }

    out.heading_level = direct_outline.or(style_info.outline_level);
    out.is_quote = style_info.is_quote;
    if let Some((num_id, ilvl)) = direct_list {
        let kind = ctx.list_kind_for(&num_id, ilvl);
        out.list_info = Some((num_id, ilvl, kind));
    } else if style_info.is_list {
        out.list_info = Some(("style".to_string(), 0, ListKind::Bullet));
    }

    let base_style = RunStyle {
        bold: style_info.bold && out.heading_level.is_none(),
        italic: style_info.italic,
        strike: false,
        code: false,
    };

    // Collect styled spans cleanly, coalescing adjacent runs with identical style
    let mut spans: Vec<(RunStyle, String, Option<String>)> = Vec::new();
    let mut in_field_code = false;
    collect_docx_inline_nodes(
        p,
        ctx,
        base_style,
        None,
        &mut in_field_code,
        &mut spans,
        &mut out.has_page_break,
        &mut out.textboxes,
        used_footnotes,
    );

    // Coalesce adjacent spans with identical style & link
    let mut coalesced: Vec<(RunStyle, String, Option<String>)> = Vec::new();
    for (style, text, link) in spans {
        if text.is_empty() {
            continue;
        }
        if let Some(last) = coalesced.last_mut() {
            if last.0 == style && last.2 == link {
                last.1.push_str(&text);
                continue;
            }
        }
        coalesced.push((style, text, link));
    }

    for (style, text, link) in coalesced {
        out.plain.push_str(&text);
        let formatted = format_styled_md(&text, style);
        if let Some(url) = link {
            let trimmed_label = formatted.trim();
            if !trimmed_label.is_empty() && !url.trim().is_empty() {
                let lead = &formatted[..formatted.len() - formatted.trim_start().len()];
                let trail = &formatted[formatted.trim_end().len()..];
                out.md.push_str(lead);
                out.md.push_str(&format!("[{trimmed_label}]({url})"));
                out.md.push_str(trail);
                continue;
            }
        }
        out.md.push_str(&formatted);
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn collect_docx_inline_nodes(
    parent: roxmltree::Node<'_, '_>,
    ctx: &DocxContext,
    base_style: RunStyle,
    active_link: Option<&str>,
    in_field_code: &mut bool,
    spans: &mut Vec<(RunStyle, String, Option<String>)>,
    has_page_break: &mut bool,
    textboxes: &mut Vec<String>,
    used_footnotes: &mut Vec<String>,
) {
    for child in parent.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "pPr" | "del" | "moveFrom" | "Fallback" | "instrText" | "fldData" | "bookmarkStart"
            | "bookmarkEnd" | "proofErr" | "commentRangeStart" | "commentRangeEnd" => {}
            "hyperlink" => {
                let url = attr_val(child, "id")
                    .and_then(|rid| ctx.hyperlinks.get(rid))
                    .map(String::as_str)
                    .or(active_link);
                collect_docx_inline_nodes(
                    child,
                    ctx,
                    base_style,
                    url,
                    in_field_code,
                    spans,
                    has_page_break,
                    textboxes,
                    used_footnotes,
                );
            }
            "ins" | "smartTag" | "sdt" | "sdtContent" | "fldSimple" | "AlternateContent"
            | "Choice" => {
                collect_docx_inline_nodes(
                    child,
                    ctx,
                    base_style,
                    active_link,
                    in_field_code,
                    spans,
                    has_page_break,
                    textboxes,
                    used_footnotes,
                );
            }
            "r" => {
                let mut style = base_style;
                if let Some(r_pr) = child
                    .children()
                    .find(|c| c.is_element() && c.tag_name().name() == "rPr")
                {
                    for rp in r_pr.children().filter(|c| c.is_element()) {
                        let off = is_xml_flag_off(rp);
                        match rp.tag_name().name() {
                            "b" | "bCs" => style.bold = !off,
                            "i" | "iCs" => style.italic = !off,
                            "strike" | "dstrike" => style.strike = !off,
                            "rFonts" => {
                                let font = attr_val(rp, "ascii")
                                    .or_else(|| attr_val(rp, "hAnsi"))
                                    .unwrap_or("")
                                    .to_ascii_lowercase();
                                if is_monospace_font(&font) {
                                    style.code = true;
                                }
                            }
                            _ => {}
                        }
                    }
                }

                let mut run_text = String::new();
                for rc in child.children().filter(|c| c.is_element()) {
                    match rc.tag_name().name() {
                        "fldChar" => match attr_val(rc, "fldCharType") {
                            Some("begin") => *in_field_code = true,
                            Some("separate") | Some("end") => *in_field_code = false,
                            _ => {}
                        },
                        "t" if !*in_field_code => {
                            if let Some(t) = rc.text() {
                                run_text.push_str(t);
                            }
                        }
                        "tab" if !*in_field_code => run_text.push_str("    "),
                        "noBreakHyphen" if !*in_field_code => run_text.push('-'),
                        "br" | "cr" if !*in_field_code => {
                            if attr_val(rc, "type") == Some("page") {
                                *has_page_break = true;
                            } else {
                                run_text.push_str("  \n");
                            }
                        }
                        "footnoteReference" if !*in_field_code => {
                            if let Some(id) = attr_val(rc, "id") {
                                used_footnotes.push(id.to_string());
                                run_text.push_str(&format!("[^{id}]"));
                            }
                        }
                        "drawing" | "AlternateContent" => {
                            extract_docx_textboxes(rc, textboxes);
                        }
                        _ => {}
                    }
                }
                if !run_text.is_empty() {
                    spans.push((style, run_text, active_link.map(ToString::to_string)));
                }
            }
            _ => {}
        }
    }
}

fn extract_docx_textboxes(node: roxmltree::Node<'_, '_>, textboxes: &mut Vec<String>) {
    for child in node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "Fallback" => {}
            "txbxContent" => {
                let mut lines = Vec::new();
                for p in child
                    .children()
                    .filter(|n| n.is_element() && n.tag_name().name() == "p")
                {
                    let line: String = p
                        .descendants()
                        .filter(|n| n.is_element() && n.tag_name().name() == "t")
                        .filter_map(|t| t.text())
                        .collect();
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        lines.push(trimmed.to_string());
                    }
                }
                if !lines.is_empty() {
                    textboxes.push(lines.join("\n"));
                }
            }
            _ => extract_docx_textboxes(child, textboxes),
        }
    }
}

fn format_styled_md(text: &str, style: RunStyle) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() || (!style.bold && !style.italic && !style.strike && !style.code) {
        return text.to_string();
    }
    // Avoid breaking multiline spans inside markdown emphasis markers
    if trimmed.contains('\n') {
        return text.to_string();
    }
    let lead_ws = &text[..text.len() - text.trim_start().len()];
    let trail_ws = &text[text.trim_end().len()..];
    let mut inner = if style.code {
        format!("`{trimmed}`")
    } else {
        trimmed.to_string()
    };
    if style.strike {
        inner = format!("~~{inner}~~");
    }
    let em = match (style.bold, style.italic) {
        (true, true) => "***",
        (true, false) => "**",
        (false, true) => "*",
        (false, false) => "",
    };
    if !em.is_empty() {
        inner = format!("{em}{inner}{em}");
    }
    format!("{lead_ws}{inner}{trail_ws}")
}

fn is_monospace_font(lower: &str) -> bool {
    lower.contains("consolas")
        || lower.contains("courier")
        || lower.contains("menlo")
        || lower.contains("monaco")
        || lower.contains("fira code")
        || lower.contains("jetbrains mono")
        || lower.contains("cascadia")
}

fn attr_val<'a>(node: roxmltree::Node<'a, '_>, local_name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == local_name)
        .map(|a| a.value())
}

fn is_xml_flag_off(node: roxmltree::Node<'_, '_>) -> bool {
    attr_val(node, "val").is_some_and(|v| matches!(v, "0" | "false" | "none"))
}

fn detect_heading_level(style_val: &str) -> Option<usize> {
    let lower = style_val.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower == "title" || lower == "标题" || lower == "文档标题" {
        return Some(1);
    }
    if lower == "subtitle" || lower == "副标题" {
        return Some(2);
    }
    for prefix in ["heading ", "heading", "标题 ", "标题", "toc ", "toc"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if let Ok(lvl) = rest.trim().parse::<usize>() {
                return Some(lvl.clamp(1, 6));
            }
        }
    }
    if matches!(style_val.trim(), "1" | "2" | "3" | "4" | "5" | "6") {
        return style_val.trim().parse::<usize>().ok();
    }
    None
}

fn extract_docx_table(tbl: roxmltree::Node<'_, '_>, ctx: &DocxContext) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut dummy_fn = Vec::new();
    for tr in tbl
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "tr")
    {
        let mut cells = Vec::new();
        for tc in tr
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "tc")
        {
            let grid_span = tc
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "tcPr")
                .and_then(|pr| {
                    pr.children()
                        .find(|c| c.is_element() && c.tag_name().name() == "gridSpan")
                })
                .and_then(|gs| attr_val(gs, "val"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 16);

            let mut para_texts = Vec::new();
            for p in tc
                .children()
                .filter(|n| n.is_element() && n.tag_name().name() == "p")
            {
                let parsed = extract_docx_paragraph(p, ctx, &mut dummy_fn);
                let t = parsed.plain.trim();
                if !t.is_empty() {
                    para_texts.push(t.to_string());
                }
            }
            let joined = para_texts.join(" / ");
            cells.push(escape_md_cell(&joined));
            for _ in 1..grid_span {
                cells.push(String::new());
            }
        }
        if !cells.is_empty() && cells.iter().any(|c| !c.is_empty()) {
            rows.push(cells);
        }
    }
    render_markdown_table(&mut rows)
}

fn render_markdown_table(rows: &mut Vec<Vec<String>>) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    for r in rows.iter_mut() {
        while r.len() < cols {
            r.push(String::new());
        }
    }
    let mut out = String::new();
    out.push('|');
    for cell in &rows[0] {
        out.push(' ');
        out.push_str(cell);
        out.push_str(" |");
    }
    out.push('\n');
    out.push('|');
    for _ in 0..cols {
        out.push_str(" --- |");
    }
    out.push('\n');
    for row in rows.iter().skip(1) {
        out.push('|');
        for cell in row {
            out.push(' ');
            out.push_str(cell);
            out.push_str(" |");
        }
        out.push('\n');
    }
    out
}

// ============================================================================
// ODT Parser (Ordered <office:text> headings, lists, tables, inline spaces)
// ============================================================================

fn load_odt(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    let mut xml = String::new();
    archive.by_name("content.xml")?.read_to_string(&mut xml)?;

    let (md, plain, count) = parse_odt_xml(&xml)?;
    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Word,
        format_label: "ODT".to_string(),
        meta_badge: format!("{count} 段落"),
        markdown: md,
        plain_text: plain,
        byte_len,
    })
}

fn parse_odt_xml(xml: &str) -> anyhow::Result<(String, String, usize)> {
    let doc = roxmltree::Document::parse(xml)?;
    let root = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "text")
        .unwrap_or_else(|| doc.root_element());

    let mut md = String::new();
    let mut plain = String::new();
    let mut count = 0usize;

    walk_odt_blocks(root, 0, &mut md, &mut plain, &mut count);
    Ok((md.trim().to_string(), plain.trim().to_string(), count))
}

fn walk_odt_blocks(
    container: roxmltree::Node<'_, '_>,
    list_depth: usize,
    md: &mut String,
    plain: &mut String,
    count: &mut usize,
) {
    for child in container.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "h" => {
                let text = extract_odt_inline_text(child);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    let level = attr_val(child, "outline-level")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 6);
                    md.push_str(&format!("{} {trimmed}\n\n", "#".repeat(level)));
                    plain.push_str(trimmed);
                    plain.push('\n');
                    *count += 1;
                }
            }
            "p" => {
                let text = extract_odt_inline_text(child);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    if list_depth > 0 {
                        let indent = "  ".repeat(list_depth - 1);
                        md.push_str(&format!("{indent}- {trimmed}\n"));
                    } else {
                        md.push_str(trimmed);
                        md.push_str("\n\n");
                    }
                    plain.push_str(trimmed);
                    plain.push('\n');
                    *count += 1;
                }
            }
            "list" => {
                for item in child
                    .children()
                    .filter(|n| n.is_element() && n.tag_name().name() == "list-item")
                {
                    walk_odt_blocks(item, list_depth + 1, md, plain, count);
                }
                if list_depth == 0 && !md.ends_with("\n\n") {
                    md.push('\n');
                }
            }
            "table" => {
                let mut rows: Vec<Vec<String>> = Vec::new();
                for tr in child
                    .children()
                    .filter(|n| n.is_element() && n.tag_name().name() == "table-row")
                {
                    let mut cells = Vec::new();
                    for tc in tr
                        .children()
                        .filter(|n| n.is_element() && n.tag_name().name() == "table-cell")
                    {
                        let t = extract_odt_inline_text(tc);
                        cells.push(escape_md_cell(t.trim()));
                    }
                    if cells.iter().any(|c| !c.is_empty()) {
                        rows.push(cells);
                    }
                }
                let tbl = render_markdown_table(&mut rows);
                if !tbl.is_empty() {
                    md.push_str(&tbl);
                    md.push('\n');
                    plain.push_str(&tbl);
                    plain.push('\n');
                    *count += 1;
                }
            }
            "section" => walk_odt_blocks(child, list_depth, md, plain, count),
            _ => {}
        }
    }
}

fn extract_odt_inline_text(node: roxmltree::Node<'_, '_>) -> String {
    let mut out = String::new();
    for child in node.children() {
        if child.is_text() {
            if let Some(t) = child.text() {
                out.push_str(t);
            }
        } else if child.is_element() {
            match child.tag_name().name() {
                "s" => {
                    let count = attr_val(child, "c")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(1)
                        .min(16);
                    for _ in 0..count {
                        out.push(' ');
                    }
                }
                "tab" => out.push('\t'),
                "line-break" => out.push('\n'),
                "p" => {
                    let sub = extract_odt_inline_text(child);
                    if !out.is_empty() && !sub.trim().is_empty() {
                        out.push_str(" / ");
                    }
                    out.push_str(sub.trim());
                }
                _ => out.push_str(&extract_odt_inline_text(child)),
            }
        }
    }
    out
}

// ============================================================================
// PPTX Parser (Titles, Nested Bullets, Bold/Italic, Tables, Speaker Notes)
// ============================================================================

fn load_pptx(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;

    let mut slide_entries: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        let name = archive.by_index(i)?.name().to_string();
        if let Some(rest) = name.strip_prefix("ppt/slides/slide") {
            if let Some(num_str) = rest.strip_suffix(".xml") {
                if let Ok(num) = num_str.parse::<usize>() {
                    slide_entries.push((num, name));
                }
            }
        }
    }
    slide_entries.sort_by_key(|(n, _)| *n);

    let mut md = String::new();
    let mut plain = String::new();
    let slide_count = slide_entries.len();

    for (num, entry_name) in slide_entries {
        let Some(xml) = read_zip_text(&mut archive, &entry_name) else {
            continue;
        };
        let notes_xml = read_zip_text(&mut archive, &format!("ppt/notesSlides/notesSlide{num}.xml"));
        let (slide_md, slide_plain) =
            parse_pptx_slide_xml(num, &xml, notes_xml.as_deref())?;
        md.push_str(&slide_md);
        md.push_str("\n\n---\n\n");
        if !slide_plain.is_empty() {
            plain.push_str(&slide_plain);
            plain.push_str("\n\n");
        }
    }

    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Presentation,
        format_label: "PPTX".to_string(),
        meta_badge: format!("{slide_count} 页"),
        markdown: md.trim().trim_end_matches("---").trim().to_string(),
        plain_text: plain.trim().to_string(),
        byte_len,
    })
}

fn parse_pptx_slide_xml(
    num: usize,
    xml: &str,
    notes_xml: Option<&str>,
) -> anyhow::Result<(String, String)> {
    let doc = roxmltree::Document::parse(xml)?;
    let mut title: Option<String> = None;
    let mut body_md = String::new();
    let mut body_plain = String::new();

    for shape in doc.descendants().filter(|n| n.is_element()) {
        match shape.tag_name().name() {
            "sp" => {
                let ph_type = shape
                    .descendants()
                    .find(|n| n.is_element() && n.tag_name().name() == "ph")
                    .and_then(|ph| attr_val(ph, "type"))
                    .unwrap_or("");
                // Skip slide number, date, and footer chrome placeholders
                if matches!(ph_type, "sldNum" | "dt" | "ftr") {
                    continue;
                }
                let is_title = matches!(ph_type, "title" | "ctrTitle");
                let is_subtitle = ph_type == "subTitle";

                let Some(tx_body) = shape
                    .children()
                    .find(|c| c.is_element() && c.tag_name().name() == "txBody")
                else {
                    continue;
                };

                for p in tx_body
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "p")
                {
                    let (p_md, p_plain, lvl, has_bullet) = extract_pptx_paragraph(p);
                    let trimmed_plain = p_plain.trim();
                    if trimmed_plain.is_empty() {
                        continue;
                    }
                    if is_title && title.is_none() {
                        title = Some(trimmed_plain.to_string());
                        body_plain.push_str(trimmed_plain);
                        body_plain.push('\n');
                        continue;
                    }
                    if is_subtitle {
                        body_md.push_str(&format!("*{}*\n\n", p_md.trim()));
                    } else if lvl > 0 || has_bullet {
                        let indent = "  ".repeat(lvl.min(4));
                        body_md.push_str(&format!("{indent}- {}\n", p_md.trim()));
                    } else {
                        body_md.push_str(p_md.trim());
                        body_md.push_str("\n\n");
                    }
                    body_plain.push_str(trimmed_plain);
                    body_plain.push('\n');
                }
            }
            "tbl" => {
                let mut rows: Vec<Vec<String>> = Vec::new();
                for tr in shape
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "tr")
                {
                    let mut cells = Vec::new();
                    for tc in tr
                        .children()
                        .filter(|c| c.is_element() && c.tag_name().name() == "tc")
                    {
                        let cell_text: String = tc
                            .descendants()
                            .filter(|n| n.is_element() && n.tag_name().name() == "t")
                            .filter_map(|t| t.text())
                            .collect();
                        cells.push(escape_md_cell(cell_text.trim()));
                    }
                    if cells.iter().any(|c| !c.is_empty()) {
                        rows.push(cells);
                    }
                }
                let tbl_md = render_markdown_table(&mut rows);
                if !tbl_md.is_empty() {
                    body_md.push('\n');
                    body_md.push_str(&tbl_md);
                    body_md.push('\n');
                    body_plain.push_str(&tbl_md);
                    body_plain.push('\n');
                }
            }
            _ => {}
        }
    }

    // Speaker notes
    if let Some(n_xml) = notes_xml {
        if let Ok(ndoc) = roxmltree::Document::parse(n_xml) {
            let mut note_lines = Vec::new();
            for sp in ndoc
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().name() == "sp")
            {
                let ph_type = sp
                    .descendants()
                    .find(|n| n.is_element() && n.tag_name().name() == "ph")
                    .and_then(|ph| attr_val(ph, "type"))
                    .unwrap_or("");
                if ph_type != "body" {
                    continue;
                }
                for p in sp
                    .descendants()
                    .filter(|n| n.is_element() && n.tag_name().name() == "p")
                {
                    let line: String = p
                        .descendants()
                        .filter(|n| n.is_element() && n.tag_name().name() == "t")
                        .filter_map(|t| t.text())
                        .collect();
                    if !line.trim().is_empty() {
                        note_lines.push(line.trim().to_string());
                    }
                }
            }
            if !note_lines.is_empty() {
                body_md.push_str("\n> **备注**：");
                body_md.push_str(&note_lines.join("  \n> "));
                body_md.push('\n');
            }
        }
    }

    let heading = match title {
        Some(t) => format!("## 第 {num} 页：{t}\n\n"),
        None => format!("## 第 {num} 页 / Slide {num}\n\n"),
    };
    Ok((
        format!("{heading}{}", body_md.trim()),
        body_plain.trim().to_string(),
    ))
}

fn extract_pptx_paragraph(p: roxmltree::Node<'_, '_>) -> (String, String, usize, bool) {
    let mut lvl = 0usize;
    let mut has_bullet = false;
    if let Some(p_pr) = p
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "pPr")
    {
        if let Some(v) = attr_val(p_pr, "lvl").and_then(|s| s.parse::<usize>().ok()) {
            lvl = v;
        }
        let has_bu_none = p_pr
            .children()
            .any(|c| c.is_element() && c.tag_name().name() == "buNone");
        if !has_bu_none {
            has_bullet = p_pr.children().any(|c| {
                c.is_element()
                    && matches!(
                        c.tag_name().name(),
                        "buChar" | "buAutoNum" | "buBlip"
                    )
            });
        }
    }

    let mut md = String::new();
    let mut plain = String::new();
    for child in p.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "r" => {
                let mut style = RunStyle::default();
                if let Some(r_pr) = child
                    .children()
                    .find(|c| c.is_element() && c.tag_name().name() == "rPr")
                {
                    style.bold = attr_val(r_pr, "b") == Some("1");
                    style.italic = attr_val(r_pr, "i") == Some("1");
                    style.strike = matches!(attr_val(r_pr, "strike"), Some("sngStrike" | "dblStrike"));
                }
                let text: String = child
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "t")
                    .filter_map(|t| t.text())
                    .collect();
                plain.push_str(&text);
                md.push_str(&format_styled_md(&text, style));
            }
            "br" => {
                plain.push('\n');
                md.push_str("  \n");
            }
            _ => {}
        }
    }

    (md, plain, lvl, has_bullet)
}

// ============================================================================
// Legacy Binary Word .doc (Magic Sniffing + OLE2 FIB / Piece Table PlcPcd)
// ============================================================================

fn load_legacy_doc(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let raw_bytes = fs::read(path)?;

    // 1. Magic-byte detection: many `.doc` files are actually renamed DOCX, RTF, or HTML!
    if raw_bytes.starts_with(b"PK\x03\x04") {
        if let Ok(mut doc) = load_docx(path, byte_len) {
            if let LoadedRichDoc::Document { format_label, .. } = &mut doc {
                *format_label = "DOC (DOCX)".to_string();
            }
            return Ok(doc);
        }
    }
    if raw_bytes.starts_with(b"{\\rtf") {
        let (md, plain, para_count) = parse_rtf_structured(&raw_bytes);
        return Ok(LoadedRichDoc::Document {
            path: path.to_path_buf(),
            kind: RichDocKind::Word,
            format_label: "DOC (RTF)".to_string(),
            meta_badge: format!("{para_count} 段落"),
            markdown: md,
            plain_text: plain,
            byte_len,
        });
    }
    if looks_like_html_or_mhtml(&raw_bytes) {
        let (md, plain, para_count) = parse_html_doc_bytes(&raw_bytes);
        return Ok(LoadedRichDoc::Document {
            path: path.to_path_buf(),
            kind: RichDocKind::Word,
            format_label: "DOC (HTML)".to_string(),
            meta_badge: format!("{para_count} 段落"),
            markdown: md,
            plain_text: plain,
            byte_len,
        });
    }

    // 2. Real OLE2 Compound File: parse Word 97-2003 FIB + Piece Table (PlcPcd)
    if let Ok(mut comp) = cfb::open(path) {
        let mut word_doc = Vec::new();
        if comp
            .open_stream("/WordDocument")
            .and_then(|mut s| s.read_to_end(&mut word_doc))
            .is_ok()
            && !word_doc.is_empty()
        {
            if let Some(raw_text) = extract_doc_via_piece_table(&word_doc, &mut comp) {
                let (md, plain, para_count) = format_word_binary_text(&raw_text);
                if !plain.is_empty() {
                    return Ok(LoadedRichDoc::Document {
                        path: path.to_path_buf(),
                        kind: RichDocKind::Word,
                        format_label: "DOC".to_string(),
                        meta_badge: format!("{para_count} 段落"),
                        markdown: md,
                        plain_text: plain,
                        byte_len,
                    });
                }
            }

            // Fallback to cleaned heuristic scan over WordDocument stream
            let extracted = extract_text_from_ole_doc_stream(&word_doc);
            if !extracted.is_empty() {
                let (md, plain, para_count) = format_structured_paragraphs(&extracted);
                return Ok(LoadedRichDoc::Document {
                    path: path.to_path_buf(),
                    kind: RichDocKind::Word,
                    format_label: "DOC".to_string(),
                    meta_badge: format!("{para_count} 段落"),
                    markdown: md,
                    plain_text: plain,
                    byte_len,
                });
            }
        }
    }

    let extracted = extract_text_from_ole_doc_stream(&raw_bytes);
    if extracted.is_empty() {
        Ok(LoadedRichDoc::Document {
            path: path.to_path_buf(),
            kind: RichDocKind::Word,
            format_label: "DOC".to_string(),
            meta_badge: "解析受限".to_string(),
            markdown: "_未能从该旧版 .doc 二进制流中提取到可读文本，可点击右上角「系统打开」使用 Word 查看。_"
                .to_string(),
            plain_text: String::new(),
            byte_len,
        })
    } else {
        let (md, plain, para_count) = format_structured_paragraphs(&extracted);
        Ok(LoadedRichDoc::Document {
            path: path.to_path_buf(),
            kind: RichDocKind::Word,
            format_label: "DOC".to_string(),
            meta_badge: format!("{para_count} 段落"),
            markdown: md,
            plain_text: plain,
            byte_len,
        })
    }
}

/// Exact Word 97–2003 FIB + CLX (`PlcPcd`) piece-table extractor.
fn extract_doc_via_piece_table<F: Read + std::io::Seek>(
    word_doc: &[u8],
    comp: &mut cfb::CompoundFile<F>,
) -> Option<String> {
    if word_doc.len() < 0x01AA {
        return None;
    }
    let w_ident = u16::from_le_bytes([word_doc[0], word_doc[1]]);
    if w_ident != 0xA5EC && w_ident != 0xA5DC {
        return None;
    }
    let flags = u16::from_le_bytes([word_doc[0x000A], word_doc[0x000B]]);
    // Encrypted document cannot be decoded without password
    if (flags & 0x0100) != 0 {
        return None;
    }
    let table_stream_name = if (flags & 0x0200) != 0 {
        "/1Table"
    } else {
        "/0Table"
    };
    let ccp_text = u32::from_le_bytes([
        word_doc[0x004C],
        word_doc[0x004D],
        word_doc[0x004E],
        word_doc[0x004F],
    ]) as usize;
    let fc_clx = u32::from_le_bytes([
        word_doc[0x01A2],
        word_doc[0x01A3],
        word_doc[0x01A4],
        word_doc[0x01A5],
    ]) as usize;
    let lcb_clx = u32::from_le_bytes([
        word_doc[0x01A6],
        word_doc[0x01A7],
        word_doc[0x01A8],
        word_doc[0x01A9],
    ]) as usize;

    if ccp_text == 0 || lcb_clx < 16 {
        return None;
    }

    let mut table_stream = Vec::new();
    comp.open_stream(table_stream_name)
        .ok()?
        .read_to_end(&mut table_stream)
        .ok()?;
    if fc_clx + lcb_clx > table_stream.len() {
        return None;
    }

    let clx = &table_stream[fc_clx..fc_clx + lcb_clx];
    let mut pos = 0usize;
    // Skip any Prc (0x01) records before Pcdt (0x02)
    while pos < clx.len() && clx[pos] == 0x01 {
        if pos + 3 > clx.len() {
            return None;
        }
        let cb_grpprl = u16::from_le_bytes([clx[pos + 1], clx[pos + 2]]) as usize;
        pos = pos.checked_add(3 + cb_grpprl)?;
    }
    if pos + 5 > clx.len() || clx[pos] != 0x02 {
        return None;
    }
    let lcb_plc = u32::from_le_bytes([
        clx[pos + 1],
        clx[pos + 2],
        clx[pos + 3],
        clx[pos + 4],
    ]) as usize;
    pos += 5;
    if pos + lcb_plc > clx.len() || lcb_plc < 16 {
        return None;
    }

    let plc = &clx[pos..pos + lcb_plc];
    let piece_count = (lcb_plc - 4) / 12;
    if piece_count == 0 {
        return None;
    }
    let pcd_base = (piece_count + 1) * 4;
    let mut text = String::with_capacity(ccp_text.min(262_144));
    let mut collected_chars = 0usize;

    for i in 0..piece_count {
        if collected_chars >= ccp_text {
            break;
        }
        let cp_start = u32::from_le_bytes(plc[i * 4..i * 4 + 4].try_into().ok()?) as usize;
        let cp_end = u32::from_le_bytes(plc[(i + 1) * 4..(i + 1) * 4 + 4].try_into().ok()?) as usize;
        if cp_end <= cp_start {
            continue;
        }
        let piece_chars = (cp_end - cp_start).min(ccp_text - collected_chars);
        let pcd_off = pcd_base + i * 8;
        if pcd_off + 8 > plc.len() {
            break;
        }
        let fc_raw = u32::from_le_bytes(plc[pcd_off + 2..pcd_off + 6].try_into().ok()?);
        let is_compressed = (fc_raw & 0x4000_0000) != 0;
        if is_compressed {
            let byte_off = ((fc_raw & 0x3FFF_FFFF) / 2) as usize;
            let byte_end = byte_off.saturating_add(piece_chars).min(word_doc.len());
            if byte_off < byte_end {
                let (decoded, _, _) = encoding_rs::WINDOWS_1252.decode(&word_doc[byte_off..byte_end]);
                text.push_str(&decoded);
                collected_chars += byte_end - byte_off;
            }
        } else {
            let byte_off = (fc_raw & 0x3FFF_FFFF) as usize;
            let byte_end = byte_off
                .saturating_add(piece_chars * 2)
                .min(word_doc.len());
            if byte_off < byte_end {
                let slice = &word_doc[byte_off..byte_end];
                let units: Vec<u16> = slice
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                text.push_str(&String::from_utf16_lossy(&units));
                collected_chars += units.len();
            }
        }
    }

    Some(text)
}

/// Strip Word binary field instructions (`\x13 ... \x14 ... \x15`), reconstruct
/// binary tables (`\x07`), and format paragraphs cleanly into Markdown + plain text.
pub(crate) fn format_word_binary_text(raw: &str) -> (String, String, usize) {
    // 1. Strip hidden Word field instructions (between 0x13 and 0x14, keeping result 0x14..0x15)
    let mut cleaned = String::with_capacity(raw.len());
    let mut field_depth = 0usize;
    let mut in_field_instr = false;
    for ch in raw.chars() {
        match ch {
            '\u{0013}' => {
                field_depth += 1;
                in_field_instr = true;
            }
            '\u{0014}' => {
                in_field_instr = false;
            }
            '\u{0015}' => {
                field_depth = field_depth.saturating_sub(1);
                if field_depth == 0 {
                    in_field_instr = false;
                }
            }
            '\u{0001}' | '\u{0002}' | '\u{0005}' | '\u{0008}' | '\u{001E}' | '\u{001F}' => {}
            _ if in_field_instr => {}
            _ => cleaned.push(ch),
        }
    }

    // 2. Walk paragraph/table records split by `\r` and `\x07`
    let mut md = String::new();
    let mut plain = String::new();
    let mut para_count = 0usize;

    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_buf = String::new();

    let flush_table = |rows: &mut Vec<Vec<String>>,
                       md: &mut String,
                       plain: &mut String,
                       para_count: &mut usize| {
        if !rows.is_empty() {
            let tbl = render_markdown_table(rows);
            if !tbl.is_empty() {
                md.push_str(&tbl);
                md.push('\n');
                plain.push_str(&tbl);
                plain.push('\n');
                *para_count += 1;
            }
            rows.clear();
        }
    };

    for ch in cleaned.chars() {
        match ch {
            '\u{0007}' => {
                // End of cell, or end of row if current_buf is empty right after a cell
                let cell = current_buf.trim().replace('\u{000B}', " / ");
                current_buf.clear();
                if cell.is_empty() && !current_row.is_empty() {
                    table_rows.push(std::mem::take(&mut current_row));
                } else {
                    current_row.push(escape_md_cell(&cell));
                }
            }
            '\r' | '\n' => {
                if !current_row.is_empty() {
                    if !current_buf.trim().is_empty() {
                        current_row.push(escape_md_cell(current_buf.trim()));
                        current_buf.clear();
                    }
                    table_rows.push(std::mem::take(&mut current_row));
                }
                flush_table(&mut table_rows, &mut md, &mut plain, &mut para_count);

                let text = current_buf.trim().replace('\u{000B}', "  \n");
                current_buf.clear();
                if !text.is_empty() {
                    append_classified_paragraph(&text, &mut md, &mut plain, &mut para_count);
                }
            }
            '\u{000C}' => {
                flush_table(&mut table_rows, &mut md, &mut plain, &mut para_count);
                let text = current_buf.trim().to_string();
                current_buf.clear();
                if !text.is_empty() {
                    append_classified_paragraph(&text, &mut md, &mut plain, &mut para_count);
                }
                md.push_str("---\n\n");
            }
            c if !c.is_control() || c == '\t' || c == '\u{000B}' => {
                current_buf.push(c);
            }
            _ => {}
        }
    }

    if !current_row.is_empty() {
        table_rows.push(current_row);
    }
    flush_table(&mut table_rows, &mut md, &mut plain, &mut para_count);
    let tail = current_buf.trim().replace('\u{000B}', "  \n");
    if !tail.is_empty() {
        append_classified_paragraph(&tail, &mut md, &mut plain, &mut para_count);
    }

    (md.trim().to_string(), plain.trim().to_string(), para_count)
}

fn looks_like_html_or_mhtml(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_ascii_lowercase();
    let t = head.trim_start();
    t.starts_with("<!doctype html")
        || t.starts_with("<html")
        || t.starts_with("<meta")
        || t.starts_with("mime-version:")
        || t.contains("<w:worddocument")
        || t.contains("<html")
}

/// Extract clean structured Markdown & plain text from HTML-disguised `.doc` files.
fn parse_html_doc_bytes(bytes: &[u8]) -> (String, String, usize) {
    let decoded = crate::scribolt::files::encoding::decode_bytes(bytes.to_vec()).content;

    let mut out = String::new();
    let chars: Vec<char> = decoded.chars().collect();
    let mut i = 0;
    let mut skip_tag: Option<&'static str> = None;

    while i < chars.len() {
        if chars[i] == '<' {
            let start = i + 1;
            let mut end = start;
            while end < chars.len() && chars[end] != '>' {
                end += 1;
            }
            let tag_raw: String = chars[start..end].iter().collect();
            let tag_lower = tag_raw.trim().to_ascii_lowercase();
            let tag_name = tag_lower
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            let is_close = tag_lower.starts_with('/');

            if let Some(skip) = skip_tag {
                if is_close && tag_name == skip {
                    skip_tag = None;
                }
            } else if !is_close && matches!(tag_name, "style" | "script" | "head" | "xml") {
                skip_tag = Some(match tag_name {
                    "style" => "style",
                    "script" => "script",
                    "head" => "head",
                    _ => "xml",
                });
            } else if matches!(
                tag_name,
                "p" | "div" | "br" | "tr" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
            ) {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                if !is_close && tag_name == "li" {
                    out.push_str("- ");
                }
            } else if !is_close && matches!(tag_name, "td" | "th") {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push_str(" | ");
                }
            }

            i = (end + 1).min(chars.len());
        } else if skip_tag.is_some() {
            i += 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }

    let decoded_entities = decode_html_entities(&out);
    format_structured_paragraphs(&decoded_entities)
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Fallback heuristic text extractor for corrupted legacy `.doc` streams.
fn extract_text_from_ole_doc_stream(bytes: &[u8]) -> String {
    let mut utf16_paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let code = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        i += 2;
        if let Some(ch) = char::from_u32(u32::from(code)) {
            if is_readable_doc_char(ch) {
                current.push(ch);
            } else {
                if is_coherent_run(&current) {
                    utf16_paragraphs.push(current.trim().to_string());
                }
                current.clear();
            }
        } else {
            if is_coherent_run(&current) {
                utf16_paragraphs.push(current.trim().to_string());
            }
            current.clear();
        }
    }
    if is_coherent_run(&current) {
        utf16_paragraphs.push(current.trim().to_string());
    }
    if !utf16_paragraphs.is_empty() {
        return utf16_paragraphs.join("\n\n");
    }

    let mut ascii_paragraphs: Vec<String> = Vec::new();
    let mut cur = String::new();
    for &b in bytes {
        if (0x20..=0x7E).contains(&b) || b == b'\t' {
            cur.push(b as char);
        } else {
            if cur.trim().len() >= 12 {
                ascii_paragraphs.push(cur.trim().to_string());
            }
            cur.clear();
        }
    }
    if cur.trim().len() >= 12 {
        ascii_paragraphs.push(cur.trim().to_string());
    }
    ascii_paragraphs.join("\n\n")
}

fn is_readable_doc_char(ch: char) -> bool {
    matches!(
        ch,
        ' '..='~'
            | '\t'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{3000}'..='\u{303F}'
            | '\u{FF00}'..='\u{FFEF}'
            | '\u{2000}'..='\u{206F}'
            | '\u{00A0}'..='\u{024F}'
    )
}

fn is_coherent_run(s: &str) -> bool {
    let trimmed = s.trim();
    let count = trimmed.chars().count();
    if count < 2 {
        return false;
    }
    let has_cjk = trimmed.chars().any(is_cjk);
    if has_cjk {
        return count >= 2;
    }
    let alnum = trimmed.chars().filter(|c| c.is_alphanumeric()).count();
    count >= 8 && alnum * 2 >= count
}

// ============================================================================
// RTF Parser (Codepage GBK/Big5/Shift-JIS/CP1252 + \ucN + Tables + Paragraphs)
// ============================================================================

fn load_rtf(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let bytes = fs::read(path)?;
    let (md, plain, para_count) = parse_rtf_structured(&bytes);
    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Word,
        format_label: "RTF".to_string(),
        meta_badge: format!("{para_count} 段落"),
        markdown: md,
        plain_text: plain,
        byte_len,
    })
}

fn encoding_for_rtf_codepage(cpg: u32) -> &'static Encoding {
    match cpg {
        936 | 54936 => encoding_rs::GBK,
        950 => encoding_rs::BIG5,
        932 => encoding_rs::SHIFT_JIS,
        949 => encoding_rs::EUC_KR,
        65001 => encoding_rs::UTF_8,
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        1253 => encoding_rs::WINDOWS_1253,
        1254 => encoding_rs::WINDOWS_1254,
        _ => encoding_rs::WINDOWS_1252,
    }
}

#[cfg(test)]
pub(crate) fn parse_rtf_bytes(bytes: &[u8]) -> String {
    parse_rtf_structured(bytes).1
}

fn parse_rtf_structured(bytes: &[u8]) -> (String, String, usize) {
    #[derive(Clone, Copy)]
    struct RtfGroupState {
        uc: usize,
        skip: bool,
    }

    let mut codepage: u32 = 1252;
    let mut stack: Vec<RtfGroupState> = vec![RtfGroupState { uc: 1, skip: false }];
    let mut hex_buf: Vec<u8> = Vec::new();
    let mut raw_text = String::new();
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut md = String::new();
    let mut plain = String::new();
    let mut para_count = 0usize;

    let flush_hex = |hex_buf: &mut Vec<u8>, cpg: u32, target: &mut String| {
        if !hex_buf.is_empty() {
            let enc = encoding_for_rtf_codepage(cpg);
            let (decoded, _, _) = enc.decode(hex_buf);
            target.push_str(&decoded);
            hex_buf.clear();
        }
    };

    let flush_table = |rows: &mut Vec<Vec<String>>,
                       md: &mut String,
                       plain: &mut String,
                       para_count: &mut usize| {
        if !rows.is_empty() {
            let tbl = render_markdown_table(rows);
            if !tbl.is_empty() {
                md.push_str(&tbl);
                md.push('\n');
                plain.push_str(&tbl);
                plain.push('\n');
                *para_count += 1;
            }
            rows.clear();
        }
    };

    let mut i = 0usize;
    let len = bytes.len();

    while i < len {
        let cur_state = *stack.last().unwrap_or(&RtfGroupState { uc: 1, skip: false });
        match bytes[i] {
            b'{' => {
                flush_hex(&mut hex_buf, codepage, &mut raw_text);
                i += 1;
                let mut next_state = cur_state;
                if !cur_state.skip && i < len && bytes[i] == b'\\' {
                    let peek_end = (i + 24).min(len);
                    let rest = String::from_utf8_lossy(&bytes[i..peek_end]);
                    if rest.starts_with("\\*")
                        || rest.starts_with("\\fonttbl")
                        || rest.starts_with("\\colortbl")
                        || rest.starts_with("\\stylesheet")
                        || rest.starts_with("\\info")
                        || rest.starts_with("\\pict")
                        || rest.starts_with("\\listtable")
                        || rest.starts_with("\\listoverridetable")
                        || rest.starts_with("\\revtbl")
                        || rest.starts_with("\\rsidtbl")
                        || rest.starts_with("\\header")
                        || rest.starts_with("\\footer")
                        || rest.starts_with("\\themedata")
                        || rest.starts_with("\\colorschememapping")
                        || rest.starts_with("\\latentstyles")
                        || rest.starts_with("\\object")
                        || rest.starts_with("\\shppict")
                        || rest.starts_with("\\nonshppict")
                    {
                        next_state.skip = true;
                    }
                }
                stack.push(next_state);
            }
            b'}' => {
                flush_hex(&mut hex_buf, codepage, &mut raw_text);
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= len {
                    break;
                }
                let b = bytes[i];
                if cur_state.skip {
                    i += 1;
                    continue;
                }
                match b {
                    b'\\' | b'{' | b'}' => {
                        flush_hex(&mut hex_buf, codepage, &mut raw_text);
                        raw_text.push(b as char);
                        i += 1;
                    }
                    b'~' => {
                        flush_hex(&mut hex_buf, codepage, &mut raw_text);
                        raw_text.push(' ');
                        i += 1;
                    }
                    b'_' => {
                        flush_hex(&mut hex_buf, codepage, &mut raw_text);
                        raw_text.push('-');
                        i += 1;
                    }
                    b'\'' => {
                        i += 1;
                        if i + 1 < len {
                            if let Ok(hex_str) = std::str::from_utf8(&bytes[i..i + 2]) {
                                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                                    hex_buf.push(val);
                                }
                            }
                            i += 2;
                        }
                    }
                    _ if b.is_ascii_alphabetic() => {
                        flush_hex(&mut hex_buf, codepage, &mut raw_text);
                        let start = i;
                        while i < len && bytes[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                        let num_start = i;
                        if i < len && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                            i += 1;
                            while i < len && bytes[i].is_ascii_digit() {
                                i += 1;
                            }
                        }
                        let num_str = std::str::from_utf8(&bytes[num_start..i]).unwrap_or("");
                        if i < len && bytes[i] == b' ' {
                            i += 1;
                        }

                        match word {
                            "ansicpg" => {
                                if let Ok(cpg) = num_str.parse::<u32>() {
                                    codepage = cpg;
                                }
                            }
                            "uc" => {
                                if let Ok(uc) = num_str.parse::<usize>() {
                                    if let Some(top) = stack.last_mut() {
                                        top.uc = uc.min(8);
                                    }
                                }
                            }
                            "par" => {
                                if !current_row.is_empty() || !table_rows.is_empty() {
                                    flush_table(&mut table_rows, &mut md, &mut plain, &mut para_count);
                                }
                                let trimmed = raw_text.trim().to_string();
                                raw_text.clear();
                                if !trimmed.is_empty() {
                                    append_classified_paragraph(
                                        &trimmed,
                                        &mut md,
                                        &mut plain,
                                        &mut para_count,
                                    );
                                }
                            }
                            "line" => raw_text.push('\n'),
                            "tab" => raw_text.push('\t'),
                            "cell" => {
                                let cell = escape_md_cell(raw_text.trim());
                                raw_text.clear();
                                current_row.push(cell);
                            }
                            "row" => {
                                if !raw_text.trim().is_empty() {
                                    current_row.push(escape_md_cell(raw_text.trim()));
                                    raw_text.clear();
                                }
                                if !current_row.is_empty() {
                                    table_rows.push(std::mem::take(&mut current_row));
                                }
                            }
                            "u" => {
                                if let Ok(n) = num_str.parse::<i32>() {
                                    let code =
                                        if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                    if let Some(u) = char::from_u32(code) {
                                        raw_text.push(u);
                                    }
                                    // Skip `uc` ANSI replacement tokens (either `\'xx` or single byte)
                                    let skip_n = stack.last().map(|s| s.uc).unwrap_or(1);
                                    for _ in 0..skip_n {
                                        if i + 3 < len
                                            && bytes[i] == b'\\'
                                            && bytes[i + 1] == b'\''
                                        {
                                            i += 4;
                                        } else if i < len
                                            && bytes[i] != b'{'
                                            && bytes[i] != b'}'
                                            && bytes[i] != b'\\'
                                        {
                                            i += 1;
                                        } else {
                                            break;
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            b => {
                if !cur_state.skip {
                    flush_hex(&mut hex_buf, codepage, &mut raw_text);
                    raw_text.push(b as char);
                }
                i += 1;
            }
        }
    }

    flush_hex(&mut hex_buf, codepage, &mut raw_text);
    if !current_row.is_empty() {
        table_rows.push(current_row);
    }
    flush_table(&mut table_rows, &mut md, &mut plain, &mut para_count);
    let tail = raw_text.trim().to_string();
    if !tail.is_empty() {
        append_classified_paragraph(&tail, &mut md, &mut plain, &mut para_count);
    }

    (md.trim().to_string(), plain.trim().to_string(), para_count)
}

// ============================================================================
// PDF Smart Paragraph & Structure Reconstruction
// ============================================================================

/// Extract text page-by-page from `.pdf` files and reconstruct clean paragraphs,
/// headings, lists, and de-hyphenated sentences.
fn load_pdf(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let path_buf = path.to_path_buf();
    let pages_res =
        std::panic::catch_unwind(move || pdf_extract::extract_text_by_pages(&path_buf));

    let pages = match pages_res {
        Ok(Ok(pages)) => pages,
        Ok(Err(err)) => {
            return Ok(LoadedRichDoc::Document {
                path: path.to_path_buf(),
                kind: RichDocKind::Pdf,
                format_label: "PDF".to_string(),
                meta_badge: "解析受限".to_string(),
                markdown: format!(
                    "### PDF 预览受限\n\n无法提取该 PDF 的文本内容（可能为加密 PDF 或特殊编码）：`{err}`\n\n请点击右上角「系统打开」使用默认 PDF 阅读器查看。"
                ),
                plain_text: String::new(),
                byte_len,
            });
        }
        Err(_) => {
            return Ok(LoadedRichDoc::Document {
                path: path.to_path_buf(),
                kind: RichDocKind::Pdf,
                format_label: "PDF".to_string(),
                meta_badge: "解析受限".to_string(),
                markdown: "### PDF 预览受限\n\n该 PDF 包含不受支持的内部结构。请点击右上角「系统打开」使用默认阅读器查看。".to_string(),
                plain_text: String::new(),
                byte_len,
            });
        }
    };

    let page_count = pages.len();
    let mut md = String::new();
    let mut plain = String::new();
    let mut non_empty_pages = 0usize;
    let mut total_paras = 0usize;

    for (idx, page_text) in pages.iter().enumerate() {
        let (page_md, page_plain, paras) = reconstruct_pdf_page_paragraphs(page_text);
        if !page_plain.is_empty() {
            non_empty_pages += 1;
            total_paras += paras;
        }
        if page_count > 1 {
            md.push_str(&format!("### 第 {} 页 / Page {}\n\n", idx + 1, idx + 1));
        }
        if page_plain.is_empty() {
            md.push_str("*(本页无可选文本，可能为扫描图片页)*\n\n");
        } else {
            md.push_str(&page_md);
            md.push_str("\n\n");
            plain.push_str(&page_plain);
            plain.push_str("\n\n");
        }
        if idx + 1 < page_count {
            md.push_str("---\n\n");
        }
    }

    if non_empty_pages == 0 {
        md = format!(
            "### 扫描版 / 纯图片 PDF（共 {page_count} 页）\n\n该 PDF 未包含嵌入式文本层。请点击右上角「系统打开」使用默认 PDF 阅读器查看。"
        );
    }

    let badge = if total_paras > 0 {
        format!("{page_count} 页 · {total_paras} 段落")
    } else {
        format!("{page_count} 页")
    };

    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Pdf,
        format_label: "PDF".to_string(),
        meta_badge: badge,
        markdown: md.trim().to_string(),
        plain_text: plain.trim().to_string(),
        byte_len,
    })
}

/// Smartly reconstruct logical paragraphs, headings, lists, and de-hyphenated
/// prose from a raw line-wrapped PDF page.
pub(crate) fn reconstruct_pdf_page_paragraphs(raw_page: &str) -> (String, String, usize) {
    let normalized = normalize_pdf_text(raw_page);
    let mut raw_lines: Vec<&str> = normalized.lines().collect();

    // Trim leading/trailing empty lines and isolated page number headers/footers
    while raw_lines.first().is_some_and(|l| l.trim().is_empty()) {
        raw_lines.remove(0);
    }
    while raw_lines.last().is_some_and(|l| l.trim().is_empty()) {
        raw_lines.pop();
    }
    if raw_lines.first().is_some_and(|l| is_page_number_line(l)) {
        raw_lines.remove(0);
    }
    if raw_lines.last().is_some_and(|l| is_page_number_line(l)) {
        raw_lines.pop();
    }

    // Estimate typical visual body line width (75th percentile of non-empty lines)
    let mut widths: Vec<usize> = raw_lines
        .iter()
        .map(|l| visual_width(l.trim()))
        .filter(|&w| w >= 12)
        .collect();
    widths.sort_unstable();
    let typical_width = if widths.is_empty() {
        60
    } else {
        widths[(widths.len() * 3) / 4].max(24)
    };

    let mut md = String::new();
    let mut plain = String::new();
    let mut para_count = 0usize;

    let mut cur_para = String::new();
    let mut cur_last_width = 0usize;
    let mut cur_is_list = false;

    let flush_para = |cur_para: &mut String,
                      cur_is_list: &mut bool,
                      md: &mut String,
                      plain: &mut String,
                      para_count: &mut usize| {
        let trimmed = cur_para.trim();
        if !trimmed.is_empty() {
            if *cur_is_list {
                let normalized_item = normalize_list_prefix(trimmed);
                md.push_str(&normalized_item);
                md.push('\n');
                plain.push_str(trimmed);
                plain.push('\n');
                *para_count += 1;
            } else {
                if md.ends_with('\n') && !md.ends_with("\n\n") && !md.is_empty() {
                    md.push('\n');
                }
                append_classified_paragraph(trimmed, md, plain, para_count);
            }
        }
        cur_para.clear();
        *cur_is_list = false;
    };

    for raw_line in raw_lines {
        let has_indent =
            raw_line.starts_with("  ") || raw_line.starts_with('\t') || raw_line.starts_with('　');
        let cleaned = clean_cjk_kerning_spaces(raw_line.trim());

        if cleaned.is_empty() {
            flush_para(
                &mut cur_para,
                &mut cur_is_list,
                &mut md,
                &mut plain,
                &mut para_count,
            );
            cur_last_width = 0;
            continue;
        }

        let line_w = visual_width(&cleaned);

        // Standalone heading line -> flush previous paragraph and emit heading immediately
        if detect_inline_heading_level(&cleaned).is_some() && line_w < typical_width * 9 / 10 {
            flush_para(
                &mut cur_para,
                &mut cur_is_list,
                &mut md,
                &mut plain,
                &mut para_count,
            );
            if md.ends_with('\n') && !md.ends_with("\n\n") && !md.is_empty() {
                md.push('\n');
            }
            append_classified_paragraph(&cleaned, &mut md, &mut plain, &mut para_count);
            cur_last_width = 0;
            continue;
        }

        // List item start -> flush previous block and start a list item
        if is_list_item_line(&cleaned) {
            flush_para(
                &mut cur_para,
                &mut cur_is_list,
                &mut md,
                &mut plain,
                &mut para_count,
            );
            cur_para.push_str(&cleaned);
            cur_is_list = true;
            cur_last_width = line_w;
            continue;
        }

        // Multi-column aligned table-like line (3+ internal wide gaps) -> keep its own line
        if looks_like_columnar_row(&cleaned) {
            flush_para(
                &mut cur_para,
                &mut cur_is_list,
                &mut md,
                &mut plain,
                &mut para_count,
            );
            md.push_str(&cleaned);
            md.push_str("  \n");
            plain.push_str(&cleaned);
            plain.push('\n');
            para_count += 1;
            cur_last_width = 0;
            continue;
        }

        if cur_para.is_empty() {
            cur_para.push_str(&cleaned);
            cur_last_width = line_w;
            continue;
        }

        // Decide whether `cleaned` is a wrapped continuation of `cur_para` or a new paragraph
        let prev_ends_sentence = ends_with_sentence_punct(&cur_para);
        let prev_is_short = cur_last_width * 100 < typical_width * 62;
        let starts_new_para =
            has_indent || (prev_ends_sentence && prev_is_short) || (prev_ends_sentence && cur_is_list);

        if starts_new_para {
            flush_para(
                &mut cur_para,
                &mut cur_is_list,
                &mut md,
                &mut plain,
                &mut para_count,
            );
            cur_para.push_str(&cleaned);
            cur_last_width = line_w;
        } else {
            smart_join_wrapped_line(&mut cur_para, &cleaned);
            cur_last_width = line_w;
        }
    }

    flush_para(
        &mut cur_para,
        &mut cur_is_list,
        &mut md,
        &mut plain,
        &mut para_count,
    );

    (md.trim().to_string(), plain.trim().to_string(), para_count)
}

fn normalize_pdf_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let normalized = s
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{FB00}', "ff")
        .replace('\u{FB01}', "fi")
        .replace('\u{FB02}', "fl")
        .replace('\u{FB03}', "ffi")
        .replace('\u{FB04}', "ffl")
        .replace('\u{00A0}', " ");
    for ch in normalized.chars() {
        if ch == '\n' || ch == '\t' || (!ch.is_control() && ch != '\u{200B}' && ch != '\u{FEFF}') {
            out.push(ch);
        }
    }
    out
}

/// Collapse PDF kerning-split runs of isolated single CJK characters
/// (e.g. `人 工 智 能` -> `人工智能`) while preserving intentional spaces between
/// multi-character phrases (e.g. `第一章 系统概述`) and multi-space column gaps.
fn clean_cjk_kerning_spaces(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        // Detect a run of `single_cjk (' ' single_cjk)+`
        if is_cjk(chars[i]) {
            let mut end = i;
            let mut single_cjk_count = 1usize;
            while end + 2 < chars.len()
                && chars[end + 1] == ' '
                && is_cjk(chars[end + 2])
                && (end + 3 >= chars.len() || !is_cjk(chars[end + 3]))
            {
                end += 2;
                single_cjk_count += 1;
            }
            // Only collapse if preceded by non-CJK (so the first token is also a single CJK char)
            let prev_is_cjk = i > 0 && is_cjk(chars[i - 1]);
            if !prev_is_cjk && single_cjk_count >= 2 {
                let mut k = i;
                while k <= end {
                    if chars[k] != ' ' {
                        out.push(chars[k]);
                    }
                    k += 1;
                }
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Join a visually wrapped continuation line onto `acc`, handling English
/// hyphenation (`compu-` + `ter` -> `computer`) and CJK/Latin spacing rules.
fn smart_join_wrapped_line(acc: &mut String, next: &str) {
    let next_first = next.chars().next();
    let prev_last = acc.chars().last();

    // English hyphenated line break: `algo-` + `rithm` -> `algorithm`
    if prev_last == Some('-')
        && next_first.is_some_and(|c| c.is_ascii_lowercase())
        && acc
            .chars()
            .rev()
            .nth(1)
            .is_some_and(|c| c.is_ascii_alphabetic())
    {
        acc.pop();
        acc.push_str(next);
        return;
    }

    match (prev_last, next_first) {
        (Some(p), Some(n))
            if is_cjk_or_fullwidth_punct(p) && is_cjk_or_fullwidth_punct(n) =>
        {
            acc.push_str(next);
        }
        (Some(p), _) if p.is_whitespace() => {
            acc.push_str(next);
        }
        _ => {
            acc.push(' ');
            acc.push_str(next);
        }
    }
}

fn is_page_number_line(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() || t.chars().count() > 24 {
        return false;
    }
    if t.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let stripped = t
        .trim_matches(|c: char| matches!(c, '-' | '—' | '–' | '·' | ' ' | '[' | ']'))
        .trim();
    if !stripped.is_empty() && stripped.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    if let Some(rest) = t.strip_prefix('第').and_then(|s| s.strip_suffix('页')) {
        if !rest.trim().is_empty() && rest.trim().chars().all(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("page ") && lower[5..].chars().all(|c| c.is_ascii_digit() || c == '/' || c == ' ' || c == 'o' || c == 'f') {
        return true;
    }
    if let Some((a, b)) = t.split_once('/') {
        let (a, b) = (a.trim(), b.trim());
        if !a.is_empty()
            && !b.is_empty()
            && a.chars().all(|c| c.is_ascii_digit())
            && b.chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

fn looks_like_columnar_row(line: &str) -> bool {
    let mut wide_gaps = 0usize;
    let mut run = 0usize;
    for ch in line.chars() {
        if ch == ' ' || ch == '\t' {
            run += if ch == '\t' { 4 } else { 1 };
        } else {
            if run >= 3 {
                wide_gaps += 1;
            }
            run = 0;
        }
    }
    wide_gaps >= 2
}

// ============================================================================
// Shared Structural Paragraph Classifier (Headings, Lists, Paragraphs)
// ============================================================================

fn format_structured_paragraphs(raw: &str) -> (String, String, usize) {
    let mut md = String::new();
    let mut plain = String::new();
    let mut count = 0usize;

    for line in raw.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        append_classified_paragraph(trimmed, &mut md, &mut plain, &mut count);
    }

    (md.trim().to_string(), plain.trim().to_string(), count)
}

fn append_classified_paragraph(
    text: &str,
    md: &mut String,
    plain: &mut String,
    para_count: &mut usize,
) {
    *para_count += 1;
    if let Some(level) = detect_inline_heading_level(text) {
        let hashes = "#".repeat(level.clamp(1, 6));
        md.push_str(&format!("{hashes} {text}\n\n"));
    } else if is_list_item_line(text) {
        md.push_str(&normalize_list_prefix(text));
        md.push('\n');
    } else {
        md.push_str(text);
        md.push_str("\n\n");
    }
    plain.push_str(text);
    plain.push('\n');
}

/// Detect natural Chinese/English section headings in plain paragraphs (used for PDF/DOC/RTF).
pub(crate) fn detect_inline_heading_level(line: &str) -> Option<usize> {
    let t = line.trim();
    let char_len = t.chars().count();
    if char_len < 2 || char_len > 64 {
        return None;
    }
    // Never classify full sentences ending in period/comma/semicolon as headings
    if matches!(
        t.chars().last(),
        Some('。' | '，' | '；' | '！' | '？' | ',' | ';')
    ) {
        return None;
    }

    // Chinese chapter / section: 第一章 / 第2节 / 第三部分
    if let Some(rest) = t.strip_prefix('第') {
        let mut idx = 0;
        for (byte_i, ch) in rest.char_indices() {
            if matches!(
                ch,
                '0'..='9'
                    | '一'
                    | '二'
                    | '三'
                    | '四'
                    | '五'
                    | '六'
                    | '七'
                    | '八'
                    | '九'
                    | '十'
                    | '百'
                    | '零'
            ) {
                idx = byte_i + ch.len_utf8();
            } else {
                if idx > 0 {
                    return match ch {
                        '篇' | '部' | '章' => Some(2),
                        '节' | '条' => Some(3),
                        _ => None,
                    };
                }
                break;
            }
        }
    }

    // Chinese enumerated top heading: `一、背景` / `二、目标`
    if let Some(pos) = t.find('、') {
        let prefix = &t[..pos];
        if !prefix.is_empty()
            && prefix.chars().count() <= 3
            && prefix.chars().all(|c| {
                matches!(
                    c,
                    '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
                )
            })
            && t[pos + '、'.len_utf8()..].trim().chars().count() <= 40
        {
            return Some(3);
        }
    }

    // Multi-level numeric heading: `1.2 系统架构` / `2.3.1 详细设计`
    if let Some(first_space) = t.find(char::is_whitespace) {
        let num = &t[..first_space];
        let rest = t[first_space..].trim();
        if !rest.is_empty() && num.contains('.') && num.chars().all(|c| c.is_ascii_digit() || c == '.') {
            let segs: Vec<&str> = num.trim_end_matches('.').split('.').collect();
            if segs.len() >= 2 && segs.len() <= 4 && segs.iter().all(|s| !s.is_empty() && s.len() <= 3) {
                return Some((segs.len() + 1).min(5));
            }
        }
    }

    // `Chapter 1 ...` / `Section 2 ...` / `Appendix A ...`
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("chapter ") || lower.starts_with("appendix ") {
        return Some(2);
    }
    if lower.starts_with("section ") {
        return Some(3);
    }

    None
}

fn is_list_item_line(line: &str) -> bool {
    let t = line.trim();
    if t.is_empty() {
        return false;
    }
    // Bullet glyphs
    if let Some(first) = t.chars().next() {
        if matches!(first, '•' | '●' | '▪' | '▫' | '◦' | '○' | '◆' | '◇' | '➢' | '➤' | '·') {
            return true;
        }
    }
    if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
        return true;
    }
    // `(1)` / `（1）`
    if (t.starts_with('(') || t.starts_with('（')) && t.chars().nth(1).is_some_and(|c| c.is_ascii_digit()) {
        return true;
    }
    // `1. item` / `1) item` / `1、item` (not multi-level `1.2`)
    let mut digits = 0usize;
    for (byte_i, ch) in t.char_indices() {
        if ch.is_ascii_digit() {
            digits += 1;
            if digits > 3 {
                return false;
            }
        } else {
            if digits > 0 {
                let after = &t[byte_i + ch.len_utf8()..];
                if (ch == '.' || ch == ')' || ch == '）')
                    && after.starts_with(' ')
                    && !after.trim().is_empty()
                {
                    return true;
                }
                if ch == '、' && !after.trim().is_empty() {
                    return true;
                }
            }
            break;
        }
    }
    false
}

fn normalize_list_prefix(line: &str) -> String {
    let t = line.trim();
    if let Some(first) = t.chars().next() {
        if matches!(first, '•' | '●' | '▪' | '▫' | '◦' | '○' | '◆' | '◇' | '➢' | '➤' | '·') {
            let rest = t[first.len_utf8()..].trim_start();
            return format!("- {rest}");
        }
    }
    t.to_string()
}

fn ends_with_sentence_punct(s: &str) -> bool {
    matches!(
        s.trim_end().chars().last(),
        Some('。' | '！' | '？' | '；' | '：' | '.' | '!' | '?' | ';' | ':' | '”' | '"' | '》' | '）' | ')')
    )
}

fn visual_width(s: &str) -> usize {
    s.chars()
        .map(|c| if is_cjk_or_fullwidth_punct(c) { 2 } else { 1 })
        .sum()
}

fn is_cjk(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{3040}'..='\u{30FF}'
            | '\u{AC00}'..='\u{D7AF}'
    )
}

fn is_cjk_or_fullwidth_punct(c: char) -> bool {
    is_cjk(c) || matches!(c, '\u{3000}'..='\u{303F}' | '\u{FF00}'..='\u{FFEF}')
}

fn escape_md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_rich_formats() {
        assert_eq!(detect_rich_doc_kind(Path::new("photo.png")), Some(RichDocKind::Image));
        assert_eq!(detect_rich_doc_kind(Path::new("pic.JPG")), Some(RichDocKind::Image));
        assert_eq!(detect_rich_doc_kind(Path::new("budget.xlsx")), Some(RichDocKind::Spreadsheet));
        assert_eq!(detect_rich_doc_kind(Path::new("old.xls")), Some(RichDocKind::Spreadsheet));
        assert_eq!(detect_rich_doc_kind(Path::new("report.docx")), Some(RichDocKind::Word));
        assert_eq!(detect_rich_doc_kind(Path::new("legacy.doc")), Some(RichDocKind::Word));
        assert_eq!(detect_rich_doc_kind(Path::new("manual.pdf")), Some(RichDocKind::Pdf));
        assert_eq!(detect_rich_doc_kind(Path::new("slides.pptx")), Some(RichDocKind::Presentation));
        assert_eq!(detect_rich_doc_kind(Path::new("main.rs")), None);
    }

    #[test]
    fn parses_docx_xml_headings_sdt_lists_and_tables() {
        let styles = r#"
        <w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:style w:type="paragraph" w:styleId="CustomH1">
            <w:name w:val="heading 1"/>
            <w:pPr><w:outlineLvl w:val="0"/></w:pPr>
          </w:style>
        </w:styles>
        "#;
        let numbering = r#"
        <w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:abstractNum w:abstractNumId="1">
            <w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl>
            <w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl>
          </w:abstractNum>
          <w:num w:numId="9"><w:abstractNumId w:val="1"/></w:num>
        </w:numbering>
        "#;
        let rels = r#"
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://github.com/liu1185616638/scribolt"/>
        </Relationships>
        "#;
        let sample = r#"
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
          <w:body>
            <w:sdt><w:sdtContent>
              <w:p>
                <w:pPr><w:pStyle w:val="CustomH1"/></w:pPr>
                <w:r><w:t>季度总结</w:t></w:r>
              </w:p>
            </w:sdtContent></w:sdt>
            <w:p>
              <w:r><w:rPr><w:b/></w:rPr><w:t>重</w:t></w:r>
              <w:r><w:rPr><w:b/></w:rPr><w:t>点</w:t></w:r>
              <w:del><w:r><w:t>已删除错字</w:t></w:r></w:del>
              <w:r><w:t>：访问 </w:t></w:r>
              <w:hyperlink r:id="rId5"><w:r><w:t>闪墨主页</w:t></w:r></w:hyperlink>
            </w:p>
            <w:p>
              <w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="9"/></w:numPr></w:pPr>
              <w:r><w:t>第一项</w:t></w:r>
            </w:p>
            <w:p>
              <w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="9"/></w:numPr></w:pPr>
              <w:r><w:t>子要点</w:t></w:r>
            </w:p>
            <w:tbl>
              <w:tr><w:tc><w:p><w:r><w:t>项目</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>数值</w:t></w:r></w:p></w:tc></w:tr>
              <w:tr><w:tc><w:p><w:r><w:t>收入</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>100</w:t></w:r></w:p></w:tc></w:tr>
            </w:tbl>
          </w:body>
        </w:document>
        "#;
        let (n2a, kinds) = parse_docx_numbering_xml(numbering);
        let ctx = DocxContext {
            styles: parse_docx_styles_xml(styles),
            num_to_abstract: n2a,
            list_kinds: kinds,
            hyperlinks: parse_docx_rels_xml(rels),
            footnotes: HashMap::new(),
        };
        let (md, plain, count) = parse_docx_with_context(sample, &ctx).unwrap();
        assert_eq!(count, 5);
        assert!(md.contains("# 季度总结"));
        assert!(md.contains("**重点**：访问 [闪墨主页](https://github.com/liu1185616638/scribolt)"));
        assert!(!md.contains("已删除错字"));
        assert!(md.contains("1. 第一项"));
        assert!(md.contains("  - 子要点"));
        assert!(md.contains("| 项目 | 数值 |"));
        assert!(plain.contains("季度总结"));
    }

    #[test]
    fn parses_docx_xml_headings_and_tables() {
        let sample = r#"
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body>
            <w:p>
              <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
              <w:r><w:t>季度总结</w:t></w:r>
            </w:p>
            <w:p>
              <w:r><w:rPr><w:b/></w:rPr><w:t>重点</w:t></w:r>
              <w:r><w:t>：增长显著</w:t></w:r>
            </w:p>
            <w:tbl>
              <w:tr><w:tc><w:p><w:r><w:t>项目</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>数值</w:t></w:r></w:p></w:tc></w:tr>
              <w:tr><w:tc><w:p><w:r><w:t>收入</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>100</w:t></w:r></w:p></w:tc></w:tr>
            </w:tbl>
          </w:body>
        </w:document>
        "#;
        let (md, plain, count) = parse_docx_xml(sample).unwrap();
        assert_eq!(count, 3);
        assert!(md.contains("# 季度总结"));
        assert!(md.contains("**重点**：增长显著"));
        assert!(md.contains("| 项目 | 数值 |"));
        assert!(plain.contains("季度总结"));
    }

    #[test]
    fn parses_rtf_with_unicode_and_gbk_codepage() {
        let rtf = br#"{\rtf1\ansi\ansicpg936{\fonttbl{\f0 SimSun;}}\u20013?\u25991? \'b2\'e2\'ca\'d4 Hello\par Line 2}"#;
        let text = parse_rtf_bytes(rtf);
        assert_eq!(text, "中文 测试 Hello\nLine 2");
    }

    #[test]
    fn reconstructs_pdf_paragraphs_headings_and_hyphenation() {
        let raw_pdf = "\
- 1 -
第一章 系统概述
  本系统采用原生 GPU 渲染架构，在打开超大文本与复杂文档时仍能保持毫秒级响
应速度。同时内置了智能的段落重建算法，自动消除折行断裂。

1.2 英文连字符测试
This architecture supports high-perfor-
mance rendering across all modern systems.

• 支持多格式预览
• 支持 AI 差异对比
第 1 页";
        let (md, plain, paras) = reconstruct_pdf_page_paragraphs(raw_pdf);
        assert!(md.contains("## 第一章 系统概述"));
        assert!(md.contains("毫秒级响应速度。同时内置了智能的段落重建算法"));
        assert!(md.contains("### 1.2 英文连字符测试"));
        assert!(md.contains("high-performance rendering"));
        assert!(md.contains("- 支持多格式预览"));
        assert!(!md.contains("- 1 -"));
        assert!(!md.contains("第 1 页"));
        assert!(paras >= 5);
        assert!(plain.contains("high-performance"));
    }

    #[test]
    fn formats_word_binary_text_with_fields_and_tables() {
        let raw = "第一章 简介\r正文包含 \u{0013}HYPERLINK \"https://example.com\"\u{0014}示例链接\u{0015}。\r列A\u{0007}列B\u{0007}\u{0007}值1\u{0007}值2\u{0007}\u{0007}\r尾段";
        let (md, plain, count) = format_word_binary_text(raw);
        assert!(md.contains("## 第一章 简介"));
        assert!(md.contains("正文包含 示例链接。"));
        assert!(!md.contains("HYPERLINK"));
        assert!(md.contains("| 列A | 列B |"));
        assert!(md.contains("| 值1 | 值2 |"));
        assert!(plain.contains("尾段"));
        assert_eq!(count, 4);
    }
}
