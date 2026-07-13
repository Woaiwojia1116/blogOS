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
    /// 可选的预渲染 HTML。仅 FriendCard 等需要富媒体渲染的资源填充；
    /// 普通文章为 None，前端走 summary / full 纯文本通道。
    pub html:    Option<String>,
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
    /// 构造带默认资源类型（Markdown + PlainText）的注册表。
    pub fn new() -> Self {
        use crate::markdown::MarkdownResource;
        use crate::plain::PlainTextResource;
        let mut reg = Self { entries: Vec::new() };
        reg.register::<MarkdownResource>();
        reg.register::<PlainTextResource>();
        reg
    }

    /// 构造空注册表，供外部 crate 自定义资源类型集。
    ///
    /// 典型用法：
    /// ```ignore
    /// let registry = ResourceRegistry::builder()
    ///     .with::<MarkdownResource>()
    ///     .with::<PlainTextResource>()
    ///     .with::<MyCustomResource>()
    ///     .build();
    /// ```
    pub fn new_empty() -> Self {
        Self { entries: Vec::new() }
    }

    /// 创建 builder，用于链式注册资源类型。
    pub fn builder() -> ResourceRegistryBuilder {
        ResourceRegistryBuilder { entries: Vec::new() }
    }

    /// 注册单个资源类型。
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
            if (entry.matcher)(mime.unwrap_or(""), ext) {
                return (entry.decoder)(bytes, path);
            }
        }
        Err(BlogError::UnsupportedResourceType {
            mime: mime.unwrap_or("unknown").to_string(),
        })
    }
}

/// Builder for ResourceRegistry — 链式注册资源类型。
///
/// ```ignore
/// let registry = ResourceRegistry::builder()
///     .with::<MarkdownResource>()
///     .with::<PlainTextResource>()
///     .build();
/// ```
pub struct ResourceRegistryBuilder {
    entries: Vec<ResourceEntry>,
}

impl ResourceRegistryBuilder {
    /// 注册一个资源类型，返回 `&mut self` 供链式调用。
    pub fn with<R: Resource>(mut self) -> Self {
        self.entries.push(ResourceEntry {
            name:    std::any::type_name::<R>(),
            matcher: Box::new(R::matches),
            decoder: Box::new(R::decode),
        });
        self
    }

    /// 消费 builder，构造最终的 `ResourceRegistry`。
    pub fn build(self) -> ResourceRegistry {
        ResourceRegistry { entries: self.entries }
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

    #[test]
    fn new_empty_has_no_entries() {
        let reg = ResourceRegistry::new_empty();
        let e = reg.decode(b"test", "/x.md", None).unwrap_err();
        assert_eq!(e, BlogError::UnsupportedResourceType { mime: "unknown".into() });
    }

    #[test]
    fn builder_produces_working_registry() {
        use crate::plain::PlainTextResource;
        let reg = ResourceRegistry::builder()
            .with::<PlainTextResource>()
            .build();
        let v = reg.decode(b"hello", "/x.txt", None).unwrap();
        assert_eq!(v.summary, "hello");
    }

    #[test]
    fn builder_empty_returns_unsupported() {
        let reg = ResourceRegistry::builder().build();
        let e = reg.decode(b"test", "/x.md", None).unwrap_err();
        assert_eq!(e, BlogError::UnsupportedResourceType { mime: "unknown".into() });
    }
}
