//! # Markdown / FriendCard 资源
//!
//! 单 Resource 实现，按 frontmatter `url` 字段分流：
//! - frontmatter 中存在 `url` → ResourceKind::FriendCard
//! - frontmatter 中无 `url` → ResourceKind::Markdown
//
//! frontmatter 解析使用 serde_saphyr 处理 YAML（不需要 serde_yaml 的 unsafe-libyaml）。

use ysd_error::{BlogError, Result};

use crate::resource_trait::{Resource, ResourceKind, ResourceView};

/// frontmatter 中间结构
#[derive(Debug, serde::Deserialize)]
struct RawFrontmatter {
    // 文章 / 友链 card 共有
    title:       Option<String>,
    name:        Option<String>,
    description: Option<String>,
    summary:     Option<String>,
    tags:        Option<Vec<String>>,
    author:      Option<String>,
    date:        Option<String>,
    category:    Option<String>,

    // 友链 unique
    url:         Option<String>,
    avatar:      Option<String>,
    slug:        Option<String>,
    since:       Option<String>,
}

pub struct MarkdownResource;

impl Resource for MarkdownResource {
    fn matches(_mime: &str, ext: &str) -> bool {
        ext.eq_ignore_ascii_case("md")
    }

    fn decode(bytes: &[u8], path: &str) -> Result<ResourceView> {
        let text = std::str::from_utf8(bytes).map_err(|e| BlogError::ParseError {
            path:   path.into(),
            detail: format!("invalid UTF-8: {e}"),
        })?;

        // 1. 切 frontmatter
        let (frontmatter_body, md_body) = match split_frontmatter(text) {
            Ok(pair)          => pair,
            Err(_)            => {
                // 无 frontmatter → 整篇作为 markdown 处理，无结构化 meta
                let full = markdown_to_html(text);
                let summary = plain_text_snippet(text, 200);
                return Ok(ResourceView {
                    kind:    ResourceKind::Markdown,
                    meta:    serde_json::Value::Null,
                    summary,
                    full,
                });
            }
        };

        // 2. 解析 YAML frontmatter（serde_saphyr）
        let raw: RawFrontmatter = serde_saphyr::from_str(frontmatter_body).map_err(|e| {
            BlogError::ParseError {
                path:   path.into(),
                detail: format!("YAML parse error: {e}"),
            }
        })?;

        // 3. markdown→HTML
        let full_html = markdown_to_html(md_body);

        // 4. 按 url 字段分流
        let kind = if raw.url.is_some() {
            ResourceKind::FriendCard
        } else {
            ResourceKind::Markdown
        };

        // 5. 构造 meta（serde_json::Value）
        let meta = serde_json::json!({
            "title":       raw.title,
            "name":        raw.name,
            "description": raw.description,
            "summary":     raw.summary,
            "tags":        raw.tags,
            "author":      raw.author,
            "date":        raw.date,
            "category":    raw.category,
            "url":         raw.url,
            "avatar":      raw.avatar,
            "slug":        raw.slug,
            "since":       raw.since,
        });

        // 6. summary 按 kind 分流
        let summary = match &kind {
            ResourceKind::FriendCard => render_friend_card_summary(&raw),
            _                        => raw.summary.clone()
                .or_else(|| raw.description.clone())
                .unwrap_or_else(|| plain_text_snippet(md_body, 200)),
        };

        Ok(ResourceView {
            kind,
            meta,
            summary,
            full: full_html,
        })
    }

    fn default_mime() -> &'static str {
        "text/markdown"
    }
}

// ════════════════════════════════════════════════════════════
// 辅助函数
// ════════════════════════════════════════════════════════════

/// 从 `text` 中切出 frontmatter（`---` 与 `---` 之间的内容）和正文。
///
/// 约定：
/// - frontmatter 必须位于第一行，以 `---` 开头
/// - frontmatter 必须在一对 `---` 之间（允许空 frontmatter `---\n---`）
/// - 返回 `(frontmatter_body, md_body)` 或错误
fn split_frontmatter(text: &str) -> Result<(&str, &str)> {
    let trimmed = text.strip_prefix("---").ok_or_else(|| BlogError::ParseError {
        path:   "(frontmatter)".into(),
        detail: "no frontmatter delim".into(),
    })?;
    // 跳过首行换行
    let after_first = trimmed.strip_prefix('\n').or_else(|| trimmed.strip_prefix("\r\n"))
        .unwrap_or(trimmed);
    // 找第二个 ---
    let end = after_first.find("\n---").ok_or_else(|| BlogError::ParseError {
        path:   "(frontmatter)".into(),
        detail: "unterminated frontmatter".into(),
    })?;
    let (fm, rest) = after_first.split_at(end);
    // rest 跳过第二个 --- 和换行
    let md_body = rest.strip_prefix("\n---").unwrap_or(rest);
    let md_body = md_body.strip_prefix('\n').unwrap_or(md_body.trim_start_matches('\r'));
    Ok((fm.trim(), md_body))
}

/// pulldown-cmark Q10 启用 Tables / Footnotes / Strikethrough。
fn markdown_to_html(md: &str) -> String {
    use pulldown_cmark::{Options, Parser, html};

    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_FOOTNOTES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);

    let parser = Parser::new_ext(md, opts);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

/// 从文本提取前 n 字符的 snippet（不解析 markdown）。
fn plain_text_snippet(text: &str, max: usize) -> String {
    // 跳过 markdown 语法字符：#
    let cleaned = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ");
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    ResourceView::summary_truncated(&collapsed, max)
}

/// Q9 友链卡片 summary 格式。
fn render_friend_card_summary(raw: &RawFrontmatter) -> String {
    let name = raw.name.as_deref().unwrap_or("(unnamed)");
    let url  = raw.url.as_deref().unwrap_or("");
    let desc = raw.description.as_deref().unwrap_or("");
    let tags = raw.tags.as_ref()
        .map(|t| t.join(", "))
        .unwrap_or_default();
    let since = raw.since.as_deref().unwrap_or("");

    let mut lines = vec![
        format!("🌸 {name}"),
        format!("  🔗 {url}"),
    ];
    if !desc.is_empty() {
        lines.push(format!("  📝 {desc}"));
    }
    if !tags.is_empty() {
        lines.push(format!("  🏷️ {tags}"));
    }
    if !since.is_empty() {
        lines.push(format!("  📅 {since}"));
    }
    lines.join("\n")
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    // ──────────────── frontmatter 解析 ────────────────

    #[test]
    fn split_frontmatter_basic() {
        let text = "---\ntitle: hello\n---\n# Body\n";
        let (fm, body) = split_frontmatter(text).unwrap();
        assert_eq!(fm, "title: hello");
        assert!(body.contains("# Body"));
    }

    #[test]
    fn split_frontmatter_no_frontmatter() {
        let text = "# Just a heading\n";
        assert!(split_frontmatter(text).is_err());
    }

    #[test]
    fn split_frontmatter_unterminated() {
        let text = "---\ntitle: hello\nno end\n";
        assert!(split_frontmatter(text).is_err());
    }

    // ──────────────── Markdown 文章 ────────────────

    #[test]
    fn decode_article_with_frontmatter() {
        let md = "---\ntitle: Test Article\ndate: 2026-01-01\ncategory: MCU\nsummary: A short summary.\ntags: [a, b]\n---\n# Heading\n\nSome content.\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/test.md").unwrap();
        assert_eq!(v.kind, ResourceKind::Markdown);
        assert!(v.full.contains("<h1"));
        assert!(v.full.contains("Heading"));
        assert!(v.summary.contains("short summary"));
    }

    #[test]
    fn decode_article_without_frontmatter() {
        let md = "# Just a heading\n\nSome content.\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/test.md").unwrap();
        assert_eq!(v.kind, ResourceKind::Markdown);
        assert!(v.full.contains("<h1"));
    }

    #[test]
    fn decode_article_with_description_fallback() {
        let md = "---\ntitle: T\ndescription: A description.\n---\n# Body\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/test.md").unwrap();
        assert!(v.summary.contains("description"));
    }

    // ──────────────── FriendCard 友链 ────────────────

    #[test]
    fn decode_friend_card_has_url() {
        let md = "---\nslug: alice\nname: Alice's Lab\nurl: https://alice.example.com\ndescription: Rust embedded dev.\ntags: [rust, embedded]\nsince: 2025-03-15\n---\n# Alice\n\nProfile here.\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/alice/card.md").unwrap();
        assert_eq!(v.kind, ResourceKind::FriendCard);
        assert!(v.summary.contains("Alice's Lab"));
        assert!(v.summary.contains("https://alice.example.com"));
        assert!(v.summary.contains("Rust embedded dev"));
        assert!(v.summary.contains("rust, embedded"));
        assert!(v.summary.contains("2025-03-15"));
    }

    #[test]
    fn decode_friend_card_minimal() {
        let md = "---\nname: Bob\nurl: https://bob.io\n---\n# Bob\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/bob/card.md").unwrap();
        assert_eq!(v.kind, ResourceKind::FriendCard);
        assert!(v.summary.contains("Bob"));
        assert!(v.summary.contains("https://bob.io"));
    }

    #[test]
    fn decode_friend_card_no_url_is_markdown() {
        // 没有 url 字段 → 普通 Markdown
        let md = "---\nname: Not a friend\n---\n# Just a doc\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/doc.md").unwrap();
        assert_eq!(v.kind, ResourceKind::Markdown);
    }

    // ──────────────── meta 字段 ────────────────

    #[test]
    fn decode_meta_contains_all_fields() {
        let md = "---\ntitle: T\ndate: 2026-01-01\ncategory: MCU\nsummary: S\ntags: [a, b]\nauthor: ysd\n---\n# Body\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/test.md").unwrap();
        let obj = v.meta.as_object().unwrap();
        assert!(obj.contains_key("title"));
        assert!(obj.contains_key("date"));
        assert!(obj.contains_key("category"));
        assert!(obj.contains_key("summary"));
        assert!(obj.contains_key("tags"));
        assert!(obj.contains_key("author"));
    }

    // ──────────────── 错误处理 ────────────────

    #[test]
    fn decode_invalid_utf8_returns_parse_error() {
        let bytes = b"\xff\xfe invalid";
        let e = MarkdownResource::decode(bytes, "/bad.md").unwrap_err();
        match e {
            BlogError::ParseError { path, .. } => assert_eq!(path, "/bad.md"),
            _ => panic!("wrong error variant"),
        }
    }

    #[test]
    fn decode_invalid_yaml_returns_parse_error() {
        let md = "---\n: invalid: yaml: [\n---\n# Body\n";
        let e = MarkdownResource::decode(md.as_bytes(), "/bad.md").unwrap_err();
        match e {
            BlogError::ParseError { detail, .. } => assert!(detail.contains("YAML")),
            _ => panic!("wrong error variant"),
        }
    }

    // ──────────────── pulldown-cmark ────────────────

    #[test]
    fn markdown_to_html_renders_heading() {
        let html = markdown_to_html("# Hello\n");
        assert!(html.contains("<h1"));
        assert!(html.contains("Hello"));
    }

    #[test]
    fn markdown_to_html_renders_table() {
        let md = "| a | b |\n|---|---|\n| 1 | 2 |\n";
        let html = markdown_to_html(md);
        assert!(html.contains("<table"));
    }

    #[test]
    fn markdown_to_html_renders_strikethrough() {
        let html = markdown_to_html("~~deleted~~\n");
        assert!(html.contains("<del>deleted</del>"));
    }

    // ──────────────── matches ────────────────

    #[test]
    fn matches_md_extension() {
        assert!(MarkdownResource::matches("", "md"));
        assert!(MarkdownResource::matches("", "MD"));
    }

    #[test]
    fn not_matches_other_extensions() {
        assert!(!MarkdownResource::matches("", "json"));
        assert!(!MarkdownResource::matches("", "yaml"));
    }
}
