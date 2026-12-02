//! Delimiter detection and CSV parsing for Scribolt's interactive CSV Table View.

pub const DEFAULT_DELIMITER: u8 = b',';

/// Parsed CSV dataset ready for rendering in `gpui_kit::component::table::DataTable`.
#[derive(Debug, Clone)]
pub struct CsvData {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub delimiter: u8,
    pub dropped_records: usize,
}

/// Sniff the most consistent delimiter (`,`, `;`, `\t`, `|`) across the first 10 lines.
#[must_use]
pub fn detect_delimiter(content: &str) -> u8 {
    let candidates = [b',', b';', b'\t', b'|'];
    let lines: Vec<&str> = content
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(10)
        .collect();
    if lines.is_empty() {
        return DEFAULT_DELIMITER;
    }

    let mut best = DEFAULT_DELIMITER;
    let mut best_score: usize = 0;

    for &delim in &candidates {
        let ch = delim as char;
        let counts: Vec<usize> = lines.iter().map(|l| count_unquoted(l, ch)).collect();
        let min_count = counts.iter().copied().min().unwrap_or(0);
        let max_count = counts.iter().copied().max().unwrap_or(0);
        if min_count > 0 && min_count == max_count {
            let score = min_count * 100 + lines.len();
            if score > best_score {
                best_score = score;
                best = delim;
            }
        }
    }

    best
}

fn count_unquoted(line: &str, delimiter: char) -> usize {
    let mut in_quotes = false;
    let mut count = 0;
    for ch in line.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == delimiter && !in_quotes {
            count += 1;
        }
    }
    count
}

/// Parse CSV text using `delimiter`, normalizing row widths to match the widest row.
#[must_use]
pub fn parse_csv(content: &str, delimiter: u8) -> CsvData {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(content.as_bytes());

    let mut all_rows: Vec<Vec<String>> = Vec::new();
    let mut dropped_records = 0usize;

    for result in reader.records() {
        match result {
            Ok(record) => {
                all_rows.push(record.iter().map(ToString::to_string).collect());
            }
            Err(_) => {
                dropped_records += 1;
            }
        }
    }

    if all_rows.is_empty() {
        return CsvData {
            headers: vec!["Column 1".to_string()],
            rows: Vec::new(),
            delimiter,
            dropped_records,
        };
    }

    let max_cols = all_rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let mut headers = all_rows.remove(0);
    while headers.len() < max_cols {
        headers.push(format!("Column {}", headers.len() + 1));
    }
    for row in &mut all_rows {
        while row.len() < max_cols {
            row.push(String::new());
        }
    }

    CsvData {
        headers,
        rows: all_rows,
        delimiter,
        dropped_records,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_semicolon_and_tab() {
        assert_eq!(detect_delimiter("a;b;c\n1;2;3\n4;5;6"), b';');
        assert_eq!(detect_delimiter("a\tb\tc\n1\t2\t3"), b'\t');
        assert_eq!(detect_delimiter("a,b,c\n1,2,3"), b',');
    }

    #[test]
    fn parses_headers_and_rows() {
        let data = parse_csv("name,role\nAlice,Engineer\nBob,Designer\n", b',');
        assert_eq!(data.headers, vec!["name", "role"]);
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows[0], vec!["Alice", "Engineer"]);
    }
}
