//! Pure-Rust loaders & parsers for common non-plain-text formats:
//! - Images: PNG, JPG/JPEG, WebP, GIF, BMP, ICO, TIFF
//! - Spreadsheets: XLSX, XLS, XLSM, XLSB, ODS (via `calamine`)
//! - Word & Office Docs: DOCX, DOC (OLE2), ODT, PPTX, RTF
//! - PDF: PDF page-by-page text extraction (via `pdf-extract`)

use crate::scribolt::files::csv_support::{CsvData, DEFAULT_DELIMITER};
use calamine::{Data, Reader, open_workbook_auto};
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
    // Excel epoch: 1899-12-30 (accounting for Excel's 1900 leap-year bug)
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
        format!("{:04}-{:02}-{:02}", date.year(), date.month() as u8, date.day())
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

/// Parse OOXML `.docx` (`word/document.xml`) into structured Markdown preserving
/// headings, bold/italic emphasis, list items, and tables.
fn load_docx(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    let mut xml = String::new();
    archive.by_name("word/document.xml")?.read_to_string(&mut xml)?;

    let (markdown, plain_text, para_count) = parse_docx_xml(&xml)?;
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

pub(crate) fn parse_docx_xml(xml: &str) -> anyhow::Result<(String, String, usize)> {
    let doc = roxmltree::Document::parse(xml)?;
    let Some(body) = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "body")
    else {
        return Ok((String::new(), String::new(), 0));
    };

    let mut md = String::new();
    let mut plain = String::new();
    let mut para_count = 0usize;

    for child in body.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "p" => {
                let (line_md, line_plain, heading_level, is_list) = extract_docx_paragraph(child);
                if line_plain.trim().is_empty() {
                    continue;
                }
                para_count += 1;
                if let Some(level) = heading_level {
                    let hashes = "#".repeat(level.clamp(1, 6));
                    md.push_str(&format!("{hashes} {}\n\n", line_plain.trim()));
                } else if is_list {
                    md.push_str(&format!("- {}\n", line_md.trim()));
                } else {
                    md.push_str(line_md.trim());
                    md.push_str("\n\n");
                }
                plain.push_str(line_plain.trim());
                plain.push('\n');
            }
            "tbl" => {
                let table_md = extract_docx_table(child);
                if !table_md.is_empty() {
                    para_count += 1;
                    md.push_str(&table_md);
                    md.push('\n');
                    plain.push_str(&table_md);
                    plain.push('\n');
                }
            }
            _ => {}
        }
    }

    Ok((md.trim().to_string(), plain.trim().to_string(), para_count))
}

fn extract_docx_paragraph(p: roxmltree::Node<'_, '_>) -> (String, String, Option<usize>, bool) {
    let mut heading_level: Option<usize> = None;
    let mut is_list = false;

    if let Some(p_pr) = p
        .children()
        .find(|n| n.is_element() && n.tag_name().name() == "pPr")
    {
        for prop in p_pr.children().filter(|n| n.is_element()) {
            match prop.tag_name().name() {
                "pStyle" => {
                    if let Some(val) = prop
                        .attributes()
                        .find(|a| a.name() == "val")
                        .map(|a| a.value())
                    {
                        heading_level = detect_heading_level(val);
                    }
                }
                "numPr" => {
                    is_list = true;
                }
                _ => {}
            }
        }
    }

    let mut md = String::new();
    let mut plain = String::new();

    for node in p.descendants().filter(|n| n.is_element()) {
        if node.tag_name().name() == "r" {
            let mut bold = false;
            let mut italic = false;
            if let Some(r_pr) = node
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "rPr")
            {
                for rp in r_pr.children().filter(|c| c.is_element()) {
                    let is_off = rp
                        .attributes()
                        .find(|a| a.name() == "val")
                        .is_some_and(|a| matches!(a.value(), "0" | "false" | "none"));
                    match rp.tag_name().name() {
                        "b" if !is_off => bold = true,
                        "i" if !is_off => italic = true,
                        _ => {}
                    }
                }
            }

            let mut run_text = String::new();
            for child in node.children().filter(|c| c.is_element()) {
                match child.tag_name().name() {
                    "t" => {
                        if let Some(t) = child.text() {
                            run_text.push_str(t);
                        }
                    }
                    "tab" => run_text.push('\t'),
                    "br" | "cr" => run_text.push('\n'),
                    _ => {}
                }
            }

            if run_text.is_empty() {
                continue;
            }
            plain.push_str(&run_text);
            let trimmed = run_text.trim();
            if trimmed.is_empty() || (!bold && !italic) {
                md.push_str(&run_text);
            } else {
                let lead_ws = &run_text[..run_text.len() - run_text.trim_start().len()];
                let trail_ws = &run_text[run_text.trim_end().len()..];
                let marker = match (bold, italic) {
                    (true, true) => "***",
                    (true, false) => "**",
                    (false, true) => "*",
                    _ => "",
                };
                md.push_str(lead_ws);
                md.push_str(marker);
                md.push_str(trimmed);
                md.push_str(marker);
                md.push_str(trail_ws);
            }
        }
    }

    (md, plain, heading_level, is_list)
}

fn detect_heading_level(style_val: &str) -> Option<usize> {
    let lower = style_val.to_ascii_lowercase();
    if lower == "title" || lower == "标题" {
        return Some(1);
    }
    if lower == "subtitle" || lower == "副标题" {
        return Some(2);
    }
    for prefix in ["heading", "heading ", "标题", "标题 "] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if let Ok(lvl) = rest.trim().parse::<usize>() {
                return Some(lvl.clamp(1, 6));
            }
        }
    }
    // Many Chinese Word templates store heading styles as "1", "2", "3"
    if matches!(style_val, "1" | "2" | "3" | "4" | "5" | "6") {
        return style_val.parse::<usize>().ok();
    }
    None
}

fn extract_docx_table(tbl: roxmltree::Node<'_, '_>) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for tr in tbl
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "tr")
    {
        let mut cells = Vec::new();
        for tc in tr
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == "tc")
        {
            let mut cell_text = String::new();
            for t in tc
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().name() == "t")
            {
                if let Some(txt) = t.text() {
                    cell_text.push_str(txt);
                }
            }
            cells.push(escape_md_cell(cell_text.trim()));
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
    }

    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    for r in &mut rows {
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

/// Parse OpenDocument Text `.odt` (`content.xml`).
fn load_odt(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    let mut xml = String::new();
    archive.by_name("content.xml")?.read_to_string(&mut xml)?;

    let doc = roxmltree::Document::parse(&xml)?;
    let mut md = String::new();
    let mut plain = String::new();
    let mut count = 0usize;

    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "h" => {
                let text: String = node
                    .descendants()
                    .filter_map(|d| d.text())
                    .collect::<String>();
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    let level = node
                        .attributes()
                        .find(|a| a.name() == "outline-level")
                        .and_then(|a| a.value().parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 6);
                    md.push_str(&format!("{} {trimmed}\n\n", "#".repeat(level)));
                    plain.push_str(trimmed);
                    plain.push('\n');
                    count += 1;
                }
            }
            "p" => {
                let text: String = node
                    .descendants()
                    .filter_map(|d| d.text())
                    .collect::<String>();
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    md.push_str(trimmed);
                    md.push_str("\n\n");
                    plain.push_str(trimmed);
                    plain.push('\n');
                    count += 1;
                }
            }
            _ => {}
        }
    }

    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Word,
        format_label: "ODT".to_string(),
        meta_badge: format!("{count} 段落"),
        markdown: md.trim().to_string(),
        plain_text: plain.trim().to_string(),
        byte_len,
    })
}

/// Parse PowerPoint `.pptx` slides in numerical slide order.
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
        let mut xml = String::new();
        archive.by_name(&entry_name)?.read_to_string(&mut xml)?;
        let doc = roxmltree::Document::parse(&xml)?;
        let mut slide_lines = Vec::new();
        for p in doc
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "p")
        {
            let line: String = p
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().name() == "t")
                .filter_map(|t| t.text())
                .collect();
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                slide_lines.push(trimmed.to_string());
            }
        }
        md.push_str(&format!("## Slide {num}\n\n"));
        for line in &slide_lines {
            md.push_str(line);
            md.push_str("\n\n");
            plain.push_str(line);
            plain.push('\n');
        }
        md.push_str("---\n\n");
    }

    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Presentation,
        format_label: "PPTX".to_string(),
        meta_badge: format!("{slide_count} 页"),
        markdown: md.trim().to_string(),
        plain_text: plain.trim().to_string(),
        byte_len,
    })
}

/// Extract readable text from legacy binary Word `.doc` (OLE2 Compound File) or RTF-disguised `.doc`.
fn load_legacy_doc(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let raw_bytes = fs::read(path)?;

    // Some `.doc` files are actually RTF or HTML/XML saved with `.doc` extension
    if raw_bytes.starts_with(b"{\\rtf") {
        let text = parse_rtf_bytes(&raw_bytes);
        return Ok(LoadedRichDoc::Document {
            path: path.to_path_buf(),
            kind: RichDocKind::Word,
            format_label: "DOC (RTF)".to_string(),
            meta_badge: format!("{} 字符", text.chars().count()),
            markdown: text.clone(),
            plain_text: text,
            byte_len,
        });
    }

    // Standard OLE2 Compound Binary Format (`WordDocument` stream)
    let stream_bytes = if let Ok(mut comp) = cfb::open(path) {
        let mut buf = Vec::new();
        if comp
            .open_stream("/WordDocument")
            .and_then(|mut s| s.read_to_end(&mut buf))
            .is_ok()
            && !buf.is_empty()
        {
            buf
        } else {
            raw_bytes
        }
    } else {
        raw_bytes
    };

    let extracted = extract_text_from_ole_doc_stream(&stream_bytes);
    let display = if extracted.is_empty() {
        "_未能从该旧版 .doc 二进制流中提取到可读文本，可点击右上角「系统打开」使用 Word 查看。_"
            .to_string()
    } else {
        extracted.clone()
    };

    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Word,
        format_label: "DOC".to_string(),
        meta_badge: format!("{} 字符", extracted.chars().count()),
        markdown: display,
        plain_text: extracted,
        byte_len,
    })
}

/// Heuristic text extractor for Word 97-2003 `WordDocument` binary streams (handles
/// UTF-16LE Unicode runs including CJK + plain ANSI text runs).
fn extract_text_from_ole_doc_stream(bytes: &[u8]) -> String {
    // 1. Scan for coherent UTF-16LE runs (Word stores Unicode text in UTF-16LE)
    let mut utf16_paragraphs: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let code = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        i += 2;
        if let Some(ch) = char::from_u32(u32::from(code)) {
            if is_readable_doc_char(ch) {
                current.push(ch);
            } else if ch == '\r' || ch == '\n' {
                if is_coherent_run(&current) {
                    utf16_paragraphs.push(current.trim().to_string());
                }
                current.clear();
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

    // 2. Fallback: extract coherent printable ASCII runs (older ANSI-only .doc files)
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
    if count < 4 {
        return false;
    }
    let has_cjk = trimmed
        .chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
    if has_cjk {
        return count >= 2;
    }
    // Filter out short random ASCII pairs from binary headers
    let alnum = trimmed.chars().filter(|c| c.is_alphanumeric()).count();
    count >= 8 && alnum * 2 >= count
}

/// Parse `.rtf` documents cleanly into plain/markdown text.
fn load_rtf(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let bytes = fs::read(path)?;
    let text = parse_rtf_bytes(&bytes);
    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Word,
        format_label: "RTF".to_string(),
        meta_badge: format!("{} 字符", text.chars().count()),
        markdown: text.clone(),
        plain_text: text,
        byte_len,
    })
}

pub(crate) fn parse_rtf_bytes(bytes: &[u8]) -> String {
    let input = String::from_utf8_lossy(bytes);
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut skip_depth: Option<usize> = None;
    let mut depth: usize = 0;

    while i < chars.len() {
        match chars[i] {
            '{' => {
                depth += 1;
                i += 1;
                if skip_depth.is_none() && i < chars.len() && chars[i] == '\\' {
                    let rest: String = chars[i..chars.len().min(i + 20)].iter().collect();
                    if rest.starts_with("\\*")
                        || rest.starts_with("\\fonttbl")
                        || rest.starts_with("\\colortbl")
                        || rest.starts_with("\\stylesheet")
                        || rest.starts_with("\\info")
                        || rest.starts_with("\\pict")
                    {
                        skip_depth = Some(depth);
                    }
                }
            }
            '}' => {
                if skip_depth == Some(depth) {
                    skip_depth = None;
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                let ch = chars[i];
                if skip_depth.is_some() {
                    i += 1;
                    continue;
                }
                match ch {
                    '\\' | '{' | '}' => {
                        out.push(ch);
                        i += 1;
                    }
                    '\'' => {
                        i += 1;
                        if i + 1 < chars.len() {
                            let hex: String = chars[i..i + 2].iter().collect();
                            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                                out.push(byte as char);
                            }
                            i += 2;
                        }
                    }
                    _ if ch.is_ascii_alphabetic() => {
                        let start = i;
                        while i < chars.len() && chars[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word: String = chars[start..i].iter().collect();
                        let num_start = i;
                        if i < chars.len() && (chars[i] == '-' || chars[i].is_ascii_digit()) {
                            i += 1;
                            while i < chars.len() && chars[i].is_ascii_digit() {
                                i += 1;
                            }
                        }
                        let num_str: String = chars[num_start..i].iter().collect();
                        if i < chars.len() && chars[i] == ' ' {
                            i += 1;
                        }
                        match word.as_str() {
                            "par" | "line" => out.push('\n'),
                            "tab" => out.push('\t'),
                            "u" => {
                                if let Ok(n) = num_str.parse::<i32>() {
                                    let code = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                    if let Some(u) = char::from_u32(code) {
                                        out.push(u);
                                    }
                                    // Skip the ANSI fallback char (usually `?`)
                                    if i < chars.len() && chars[i] == '?' {
                                        i += 1;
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
            '\r' | '\n' => {
                i += 1;
            }
            c => {
                if skip_depth.is_none() {
                    out.push(c);
                }
                i += 1;
            }
        }
    }

    out.trim().to_string()
}

/// Extract text page-by-page from `.pdf` files using pure-Rust `pdf-extract`.
fn load_pdf(path: &Path, byte_len: u64) -> anyhow::Result<LoadedRichDoc> {
    let path_buf = path.to_path_buf();
    let pages_res = std::panic::catch_unwind(move || pdf_extract::extract_text_by_pages(&path_buf));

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

    for (idx, page_text) in pages.iter().enumerate() {
        let cleaned = page_text.trim();
        if !cleaned.is_empty() {
            non_empty_pages += 1;
        }
        if page_count > 1 {
            md.push_str(&format!("### 第 {} 页 / Page {}\n\n", idx + 1, idx + 1));
        }
        if cleaned.is_empty() {
            md.push_str("*(本页无可选文本，可能为扫描图片页)*\n\n");
        } else {
            md.push_str(cleaned);
            md.push_str("\n\n");
            plain.push_str(cleaned);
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

    Ok(LoadedRichDoc::Document {
        path: path.to_path_buf(),
        kind: RichDocKind::Pdf,
        format_label: "PDF".to_string(),
        meta_badge: format!("{page_count} 页"),
        markdown: md.trim().to_string(),
        plain_text: plain.trim().to_string(),
        byte_len,
    })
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
    fn parses_rtf_with_unicode() {
        let rtf = br#"{\rtf1\ansi{\fonttbl{\f0 Arial;}}\u20013?\u25991? Hello\par Line 2}"#;
        let text = parse_rtf_bytes(rtf);
        assert_eq!(text, "中文 Hello\nLine 2");
    }
}
