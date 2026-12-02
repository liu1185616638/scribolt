//! Built-in fast document formatters (JSON pretty-print / minify, line sorting,
//! trailing-whitespace trimming) for universal editing ergonomics.

/// Pretty-print JSON with 2-space indentation.
pub fn format_json_pretty(input: &str) -> anyhow::Result<String> {
    let value: serde_json::Value = serde_json::from_str(input)?;
    Ok(serde_json::to_string_pretty(&value)?)
}

/// Minify JSON into compact single-line form.
pub fn format_json_minify(input: &str) -> anyhow::Result<String> {
    let value: serde_json::Value = serde_json::from_str(input)?;
    Ok(serde_json::to_string(&value)?)
}

/// Trim trailing spaces/tabs from every line while preserving line breaks.
#[must_use]
pub fn trim_trailing_whitespace(input: &str) -> String {
    let ends_with_newline = input.ends_with('\n');
    let mut out: String = input
        .lines()
        .map(|line| line.trim_end_matches([' ', '\t', '\r']))
        .collect::<Vec<_>>()
        .join("\n");
    if ends_with_newline {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_minifies_json() {
        let raw = r#"{"b":1,"a":[2,3]}"#;
        let pretty = format_json_pretty(raw).unwrap();
        assert!(pretty.contains('\n'));
        let mini = format_json_minify(&pretty).unwrap();
        assert!(!mini.contains('\n'));
        let v1: serde_json::Value = serde_json::from_str(raw).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&mini).unwrap();
        assert_eq!(v1, v2);
    }
}
