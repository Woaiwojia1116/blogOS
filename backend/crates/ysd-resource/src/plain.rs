//! # PlainText / Binary 资源
//!
//! 文本安全回退：Cat 命令对 .json / .yaml / .txt 等非 Markdown 文件
//! 直接输出文本内容，避免 pulldown-cmark 的 overhead。

use ysd_error::{BlogError, Result};

use crate::resource_trait::{Resource, ResourceKind, ResourceView};

pub struct PlainTextResource;

impl Resource for PlainTextResource {
    fn matches(mime: &str, ext: &str) -> bool {
        // 未被 MarkdownResource 命中的文本文件走这里
        matches!(ext, "json" | "yaml" | "yml" | "txt" | "toml" | "ini")
            || mime.starts_with("text/")
    }

    fn decode(bytes: &[u8], path: &str) -> Result<ResourceView> {
        let text = std::str::from_utf8(bytes).map_err(|e| BlogError::ParseError {
            path:   path.into(),
            detail: format!("invalid UTF-8: {e}"),
        })?;
        Ok(ResourceView {
            kind:    ResourceKind::PlainText,
            meta:    serde_json::Value::Null,
            summary: text.to_string(),
            full:    text.to_string(),
            html:    None,
        })
    }

    fn default_mime() -> &'static str {
        "text/plain"
    }
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_text_extensions() {
        assert!(PlainTextResource::matches("", "json"));
        assert!(PlainTextResource::matches("", "yaml"));
        assert!(PlainTextResource::matches("", "yml"));
        assert!(PlainTextResource::matches("text/plain", "txt"));
    }

    #[test]
    fn not_matches_md() {
        assert!(!PlainTextResource::matches("", "md")); // MarkdownResource 优先
    }

    #[test]
    fn decode_valid_utf8() {
        let v = PlainTextResource::decode(b"hello plain", "/test.txt").unwrap();
        assert_eq!(v.summary, "hello plain");
        assert_eq!(v.full, "hello plain");
        assert_eq!(v.kind, ResourceKind::PlainText);
    }

    #[test]
    fn decode_invalid_utf8_returns_parse_error() {
        let bytes = b"\xff\xfe invalid";
        let e = PlainTextResource::decode(bytes, "/bad.txt").unwrap_err();
        match e {
            BlogError::ParseError { path, .. } => assert_eq!(path, "/bad.txt"),
            _ => panic!("wrong error variant"),
        }
    }
}
