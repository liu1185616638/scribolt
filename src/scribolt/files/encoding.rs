//! Automatic character encoding detection (`chardetng` + `encoding_rs`) and
//! lossless re-encoding on save.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE};

pub const UTF_8: &str = "UTF-8";

/// Result of decoding raw file bytes.
#[derive(Debug, Clone)]
pub struct DecodedFile {
    pub encoding: String,
    pub content: String,
    pub lossy: bool,
    pub byte_len: usize,
}

/// Detect encoding and decode raw file bytes into a UTF-8 `String`.
#[must_use]
pub fn decode_bytes(bytes: Vec<u8>) -> DecodedFile {
    let byte_len = bytes.len();

    // 1. UTF-8 BOM
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        if let Ok(text) = std::str::from_utf8(&bytes[3..]) {
            return DecodedFile {
                encoding: "UTF-8-BOM".to_string(),
                content: text.to_string(),
                lossy: false,
                byte_len,
            };
        }
    }

    // 2. UTF-16 LE / BE BOM
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (decoded, had_errors) = UTF_16LE.decode_with_bom_removal(&bytes);
        return DecodedFile {
            encoding: "UTF-16LE".to_string(),
            content: decoded.into_owned(),
            lossy: had_errors,
            byte_len,
        };
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (decoded, had_errors) = UTF_16BE.decode_with_bom_removal(&bytes);
        return DecodedFile {
            encoding: "UTF-16BE".to_string(),
            content: decoded.into_owned(),
            lossy: had_errors,
            byte_len,
        };
    }

    // 3. Fast path: valid UTF-8
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => {
            return DecodedFile {
                encoding: UTF_8.to_string(),
                content: text,
                lossy: false,
                byte_len,
            };
        }
        Err(err) => err.into_bytes(),
    };

    // 4. Heuristic detection (GBK / GB18030 / Shift-JIS / EUC-KR / Windows-1252 / etc.)
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Allow);
    detector.feed(&bytes, true);
    let encoding = detector.guess(None, Utf8Detection::Allow);
    let (decoded, _, had_errors) = encoding.decode(&bytes);
    if had_errors {
        return DecodedFile {
            encoding: UTF_8.to_string(),
            content: String::from_utf8_lossy(&bytes).into_owned(),
            lossy: true,
            byte_len,
        };
    }

    DecodedFile {
        encoding: encoding.name().to_string(),
        content: decoded.into_owned(),
        lossy: false,
        byte_len,
    }
}

/// Re-encode editor text using the tab's encoding label. Falls back to UTF-8 if
/// the target encoding cannot represent all characters.
#[must_use]
pub fn encode_text(text: &str, encoding_label: &str) -> (Vec<u8>, bool) {
    match encoding_label {
        UTF_8 | "utf-8" | "UTF8" => (text.as_bytes().to_vec(), false),
        "UTF-8-BOM" => {
            let mut out = Vec::with_capacity(text.len() + 3);
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            out.extend_from_slice(text.as_bytes());
            (out, false)
        }
        "UTF-16LE" => {
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            out.extend_from_slice(&[0xFF, 0xFE]);
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
            (out, false)
        }
        "UTF-16BE" => {
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            out.extend_from_slice(&[0xFE, 0xFF]);
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
            (out, false)
        }
        other => {
            if let Some(enc) = Encoding::for_label(other.as_bytes()) {
                let (encoded, _, had_unmappable) = enc.encode(text);
                if !had_unmappable {
                    return (encoded.into_owned(), false);
                }
                return (text.as_bytes().to_vec(), true);
            }
            (text.as_bytes().to_vec(), false)
        }
    }
}

/// Quick heuristic to detect likely binary files (null byte in leading bytes).
#[must_use]
pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return false;
    }
    let sample = &bytes[..bytes.len().min(8_192)];
    sample.contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_utf8_and_utf16() {
        let sample = "Hello, Scribolt! 你好世界";
        let decoded = decode_bytes(sample.as_bytes().to_vec());
        assert_eq!(decoded.encoding, UTF_8);
        assert_eq!(decoded.content, sample);
        assert!(!decoded.lossy);

        let (utf16_bytes, fallback) = encode_text(sample, "UTF-16LE");
        assert!(!fallback);
        let decoded16 = decode_bytes(utf16_bytes);
        assert_eq!(decoded16.encoding, "UTF-16LE");
        assert_eq!(decoded16.content, sample);
    }

    #[test]
    fn detects_gbk_chinese_text() {
        let (gbk_bytes, _, _) = encoding_rs::GBK.encode("这是一个GBK编码的测试文件，用于验证自动编码检测。");
        let decoded = decode_bytes(gbk_bytes.into_owned());
        assert!(!decoded.lossy);
        assert!(decoded.content.contains("自动编码检测"));
    }
}
