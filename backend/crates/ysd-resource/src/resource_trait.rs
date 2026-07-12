//! # Resource trait
//!
//! 资源类型抽象。每个 `matches()` / `decode()` / `default_mime()` 均为 static 方法。
//! 通过 `ResourceRegistry` 注册，运行时根据路径 + MIME 命中。

use ysd_error::{BlogError, Result};

/// 资源类型枚举。
///
/// 识别路径：frontmatter 中存在 `url` 字段 → FriendCard，否则 → Markdown。
#[derive(Debug, Clone, PartialEq)]
pub enum ResourceKind {
    Markdown,
    FriendCard,       // 友链卡片：frontmatter 中存在 `url` 字段
    PlainText,
    Image { width: u32, height: u32 },
    Pdf,
    Binary { mime: String },
}

impl ResourceKind {
    pub fn is_friend_card(&self) -> bool {
        matches!(self, ResourceKind::FriendCard)
    }
}

/// 资源解析后的视图。
#[derive(Debug, Clone)]
pub struct ResourceView {
    pub kind:    ResourceKind,
    pub meta:    serde_json::Value,
    pub summary: String,
    pub full:    String,
}

impl ResourceView {
    /// 文章默认 summary（200 字前缀）。
    pub fn summary_truncated(text: &str, max: usize) -> String {
        if text.chars().count() <= max {
            text.to_string()
        } else {
            text.chars().take(max).collect::<String>() + "..."
        }
    }
}

/// 资源类型 trait — 全部 static，无实例化。
pub trait Resource: Send + Sync + 'static {
    fn matches(mime: &str, ext: &str) -> bool;
    fn decode(bytes: &[u8], path: &str) -> Result<ResourceView>;
    fn default_mime() -> &'static str;
}

/// 单个 matcher + decoder + 调试名组合（替代平行 Vec，避免索引错位）。
struct ResourceEntry {
    name:    &'static str,
    matcher: Box<dyn Fn(&str, &str) -> bool>,
    decoder: Box<dyn Fn(&[u8], &str) -> Result<ResourceView>>,
}

/// 资源注册表 — 每个注册的 Resource 对应一个 ResourceEntry。
///
/// 单一 `Vec<ResourceEntry>` 消除了原方案中平行 `matchers` / `decoders`
/// 两 Vec 必须手动保持同索引的风险。
pub struct ResourceRegistry {
    entries: Vec<ResourceEntry>,
}

impl ResourceRegistry {
    pub fn new() -> Self {
        use crate::markdown::MarkdownResource;
        use crate::plain::PlainTextResource;
        let mut reg = Self { entries: Vec::new() };
        reg.register::<MarkdownResource>();
        reg.register::<PlainTextResource>();
        reg
    }

    pub fn register<R: Resource>(&mut self) {
        self.entries.push(ResourceEntry {
            name:    std::any::type_name::<R>(),
            matcher: Box::new(R::matches),
            decoder: Box::new(R::decode),
        });
    }

    /// 路由：按 ext / mime 命中第一个 entry 的 decoder。
    pub fn decode(&self, bytes: &[u8], path: &str, mime: Option<&str>) -> Result<ResourceView> {
        let ext = path.rsplit('.').next().unwrap_or("");
        for entry in &self.entries {
            // 包括号以明确是 Fn 调用而非方法调用
            if (entry.matcher)(mime.unwrap_or(""), ext) {
                return (entry.decoder)(bytes, path);
            }
        }
        Err(BlogError::UnsupportedResourceType {
            mime: mime.unwrap_or("unknown").to_string(),
        })
    }
}

impl Default for ResourceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_truncated_short_unchanged() {
        let s = ResourceView::summary_truncated("hello", 200);
        assert_eq!(s, "hello");
    }

    #[test]
    fn summary_truncated_long_trims() {
        let long = "a".repeat(300);
        let s = ResourceView::summary_truncated(&long, 200);
        assert_eq!(s.len(), 200 + 3); // "a" * 200 + "..."
    }

    #[test]
    fn resource_kind_helpers() {
        assert!(ResourceKind::FriendCard.is_friend_card());
        assert!(!ResourceKind::Markdown.is_friend_card());
    }

    #[test]
    fn registry_unsupported_returns_error() {
        let reg = ResourceRegistry::new();
        let e = reg.decode(b"test", "/x.zzz", None).unwrap_err();
        assert_eq!(e, BlogError::UnsupportedResourceType { mime: "unknown".into() });
    }
}
