//! # Markdown / FriendCard 资源
//!
//! 单 Resource 实现，按 frontmatter `url` 字段分流：
//! - frontmatter 中存在 `url` → ResourceKind::FriendCard
//! - frontmatter 中无 `url` → ResourceKind::Markdown
//
//! frontmatter 解析使用轻量手写解析器（替代 serde-saphyr），
//! 仅支持扁平 key: value 和 inline array [a, b] 语法。

use ysd_error::{BlogError, Result};

use crate::resource_trait::{Resource, ResourceKind, ResourceView};

#[derive(Debug, Default)]
struct RawFrontmatter {
    title:       Option<String>,
    name:        Option<String>,
    description: Option<String>,
    summary:     Option<String>,
    tags:        Option<Vec<String>>,
    author:      Option<String>,
    date:        Option<String>,
    category:    Option<String>,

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

        let (frontmatter_body, md_body) = match split_frontmatter(text) {
            Ok(pair)          => pair,
            Err(_)            => {
                let full = markdown_to_html(text);
                let summary = plain_text_snippet(text, 200);
                return Ok(ResourceView {
                    kind:    ResourceKind::Markdown,
                    meta:    serde_json::Value::Null,
                    summary,
                    full,
                    html:    None,
                });
            }
        };

        let raw = parse_frontmatter(frontmatter_body).map_err(|detail| BlogError::ParseError {
            path:   path.into(),
            detail,
        })?;

        let full_html = markdown_to_html(md_body);

        let kind = if raw.url.is_some() {
            ResourceKind::FriendCard
        } else {
            ResourceKind::Markdown
        };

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

        let summary = match &kind {
            ResourceKind::FriendCard => render_friend_card_summary(&raw),
            _                        => raw.summary.clone()
                .or_else(|| raw.description.clone())
                .unwrap_or_else(|| plain_text_snippet(md_body, 200)),
        };

        // FriendCard 的预渲染 HTML：有 avatar 时渲染 <img>，否则退化为纯文本 summary。
        let html = match &kind {
            ResourceKind::FriendCard => {
                let card_html = render_friend_card_html(&raw, &full_html);
                if card_html != summary { Some(card_html) } else { None }
            }
            _ => None,
        };

        Ok(ResourceView {
            kind,
            meta,
            summary,
            full: full_html,
            html,
        })
    }

    fn default_mime() -> &'static str {
        "text/markdown"
    }
}

// ════════════════════════════════════════════════════════════
// 轻量 YAML frontmatter 解析器
// ════════════════════════════════════════════════════════════

fn parse_frontmatter(text: &str) -> std::result::Result<RawFrontmatter, String> {
    let mut raw = RawFrontmatter::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        if key.is_empty() {
            continue;
        }

        match key {
            "title"       => raw.title = Some(parse_scalar(value)),
            "name"        => raw.name = Some(parse_scalar(value)),
            "description" => raw.description = Some(parse_scalar(value)),
            "summary"     => raw.summary = Some(parse_scalar(value)),
            "tags"        => raw.tags = Some(parse_inline_array(value)),
            "author"      => raw.author = Some(parse_scalar(value)),
            "date"        => raw.date = Some(parse_scalar(value)),
            "category"    => raw.category = Some(parse_scalar(value)),
            "url"         => raw.url = Some(parse_scalar(value)),
            "avatar"      => raw.avatar = Some(parse_scalar(value)),
            "slug"        => raw.slug = Some(parse_scalar(value)),
            "since"       => raw.since = Some(parse_scalar(value)),
            _ => {}
        }
    }
    Ok(raw)
}

fn parse_scalar(value: &str) -> String {
    let s = value.trim();
    if s.len() >= 2 {
        if (s.starts_with('"') && s.ends_with('"'))
            || (s.starts_with('\'') && s.ends_with('\''))
        {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

fn parse_inline_array(value: &str) -> Vec<String> {
    let s = value.trim();
    if s.starts_with('[') && s.ends_with(']') {
        s[1..s.len() - 1]
            .split(',')
            .map(|item| parse_scalar(item))
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        vec![parse_scalar(s)]
    }
}

// ════════════════════════════════════════════════════════════
// 辅助函数
// ════════════════════════════════════════════════════════════

fn split_frontmatter(text: &str) -> Result<(&str, &str)> {
    let trimmed = text.strip_prefix("---").ok_or_else(|| BlogError::ParseError {
        path:   "(frontmatter)".into(),
        detail: "no frontmatter delim".into(),
    })?;
    let after_first = trimmed.strip_prefix('\n').or_else(|| trimmed.strip_prefix("\r\n"))
        .unwrap_or(trimmed);
    let end = after_first.find("\n---").ok_or_else(|| BlogError::ParseError {
        path:   "(frontmatter)".into(),
        detail: "unterminated frontmatter".into(),
    })?;
    let (fm, rest) = after_first.split_at(end);
    let md_body = rest.strip_prefix("\n---").unwrap_or(rest);
    let md_body = md_body.strip_prefix('\n').unwrap_or(md_body.trim_start_matches('\r'));
    Ok((fm.trim(), md_body))
}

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

fn plain_text_snippet(text: &str, max: usize) -> String {
    let cleaned = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ");
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    ResourceView::summary_truncated(&collapsed, max)
}

fn render_friend_card_summary(raw: &RawFrontmatter) -> String {
    let name = raw.name.as_deref().unwrap_or("(unnamed)");
    let url  = raw.url.as_deref().unwrap_or("");
    let desc = raw.description.as_deref().unwrap_or("");
    let tags = raw.tags.as_ref()
        .map(|t| t.join(", "))
        .unwrap_or_default();
    let since = raw.since.as_deref().unwrap_or("");

    let mut lines = vec![
        format!("\u{1F338} {name}"),
        format!("  \u{1F517} {url}"),
    ];
    if !desc.is_empty() {
        lines.push(format!("  \u{1F4DD} {desc}"));
    }
    if !tags.is_empty() {
        lines.push(format!("  \u{1F3F7}\u{FE0F} {tags}"));
    }
    if !since.is_empty() {
        lines.push(format!("  \u{1F4C5} {since}"));
    }
    lines.join("\n")
}

/// 友链卡片的预渲染 HTML。
///
/// 有 avatar 时返回包含 <img> 的富媒体卡片（前端用 innerHTML 注入）；
/// 无 avatar 时返回纯文本 summary（前端走普通文本通道）。
///
/// 注意：avatar 字段应为外部 URL（https://...），不走本地 assets/ —
/// 与静态资源管线解耦，避免把第三方头像打包进 .wasm。
fn render_friend_card_html(raw: &RawFrontmatter, body_html: &str) -> String {
    let name = raw.name.as_deref().unwrap_or("(unnamed)");
    let url  = raw.url.as_deref().unwrap_or("");
    let desc = raw.description.as_deref().unwrap_or("");
    let tags = raw.tags.as_ref()
        .map(|t| t.join(", "))
        .unwrap_or_default();
    let since = raw.since.as_deref().unwrap_or("");
    let avatar = raw.avatar.as_deref().unwrap_or("");

    // 无头像 → 退化到纯文本 summary，前端不需要 innerHTML 注入。
    if avatar.is_empty() {
        return render_friend_card_summary(raw);
    }

    let mut card = String::from(r#"<div class="friend-card">"#);

    // 头像区
    card.push_str(&format!(
        r#"<img class="friend-card-avatar" src="{avatar}" alt="{name} avatar" loading="lazy" width="64" height="64" />"#
    ));

    // 信息区
    card.push_str(r#"<div class="friend-card-info">"#);
    card.push_str(&format!(
        r#"<div class="friend-card-head"><span class="friend-card-name">🌸 {name}</span><a class="friend-card-link" href="{url}" target="_blank" rel="noopener noreferrer">↗</a></div>"#
    ));
    card.push_str(&format!(r#"<div class="friend-card-url">{url}</div>"#));

    if !desc.is_empty() {
        card.push_str(&format!(r#"<div class="friend-card-desc">{desc}</div>"#));
    }
    if !tags.is_empty() {
        card.push_str(&format!(
            r#"<div class="friend-card-tags">🏷 {tags}</div>"#
        ));
    }
    if !since.is_empty() {
        card.push_str(&format!(
            r#"<div class="friend-card-since">📅 {since}</div>"#
        ));
    }

    card.push_str("</div></div>");

    // 正文（markdown 渲染结果）
    if !body_html.trim().is_empty() {
        card.push_str(&format!(r#"<div class="friend-card-body">{body_html}</div>"#));
    }

    card
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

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
        let md = "---\nname: Not a friend\n---\n# Just a doc\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/doc.md").unwrap();
        assert_eq!(v.kind, ResourceKind::Markdown);
    }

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
    fn decode_malformed_frontmatter_ignored_gracefully() {
        let md = "---\n: invalid: yaml: [\n---\n# Body\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/bad.md").unwrap();
        assert_eq!(v.kind, ResourceKind::Markdown);
        assert!(v.full.contains("Body"));
    }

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

    // ──────────────── 轻量解析器单元测试 ────────────────

    #[test]
    fn parse_frontmatter_basic_fields() {
        let yaml = "title: Hello\ndate: 2026-01-01\ncategory: MCU";
        let raw = parse_frontmatter(yaml).unwrap();
        assert_eq!(raw.title.as_deref(), Some("Hello"));
        assert_eq!(raw.date.as_deref(), Some("2026-01-01"));
        assert_eq!(raw.category.as_deref(), Some("MCU"));
    }

    #[test]
    fn parse_frontmatter_inline_array() {
        let yaml = "tags: [rust, embedded, mcu]";
        let raw = parse_frontmatter(yaml).unwrap();
        assert_eq!(raw.tags.unwrap(), vec!["rust", "embedded", "mcu"]);
    }

    #[test]
    fn parse_frontmatter_quoted_values() {
        let yaml = "title: \"Hello World\"\nname: 'Alice'";
        let raw = parse_frontmatter(yaml).unwrap();
        assert_eq!(raw.title.as_deref(), Some("Hello World"));
        assert_eq!(raw.name.as_deref(), Some("Alice"));
    }

    #[test]
    fn parse_frontmatter_empty_lines_skipped() {
        let yaml = "title: Hello\n\ndate: 2026-01-01\n# comment\nauthor: ysd";
        let raw = parse_frontmatter(yaml).unwrap();
        assert_eq!(raw.title.as_deref(), Some("Hello"));
        assert_eq!(raw.date.as_deref(), Some("2026-01-01"));
        assert_eq!(raw.author.as_deref(), Some("ysd"));
    }

    #[test]
    fn parse_frontmatter_unknown_keys_ignored() {
        let yaml = "title: Hello\nunknown_field: value";
        let raw = parse_frontmatter(yaml).unwrap();
        assert_eq!(raw.title.as_deref(), Some("Hello"));
    }

    #[test]
    fn parse_frontmatter_colon_in_value() {
        let yaml = "url: https://example.com/path";
        let raw = parse_frontmatter(yaml).unwrap();
        assert_eq!(raw.url.as_deref(), Some("https://example.com/path"));
    }

    #[test]
    fn parse_frontmatter_empty_input() {
        let raw = parse_frontmatter("").unwrap();
        assert!(raw.title.is_none());
    }

    // ──────────────── FriendCard HTML 渲染测试 ────────────────

    #[test]
    fn render_friend_card_html_with_avatar_contains_img_tag() {
        let md = "---\nslug: alice\nname: Alice's Lab\nurl: https://alice.example.com\navatar: https://alice.example.com/avatar.png\ndescription: Rust embedded dev.\ntags: [rust, embedded]\nsince: 2025-03-15\n---\n\n# Alice's Lab\n\nSome intro.\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/friends/alice/card.md").unwrap();
        assert_eq!(v.kind, ResourceKind::FriendCard);

        // html 字段应有值，并包含 <img> 标签
        let html = v.html.expect("friend card with avatar should have html rendered");
        assert!(html.contains("<img"), "html should contain <img>; got: {html}");
        assert!(html.contains("https://alice.example.com/avatar.png"), "html should reference the avatar url");
        assert!(html.contains("Alice's Lab"), "html should contain name");
        assert!(html.contains("https://alice.example.com"), "html should contain url");
        assert!(html.contains("Rust embedded dev."), "html should contain description");
        assert!(html.contains("rust, embedded"), "html should contain tags");
        assert!(html.contains("2025-03-15"), "html should contain since");
    }

    #[test]
    fn render_friend_card_html_no_avatar_falls_back_to_summary() {
        let md = "---\nslug: bob\nname: Bob\nurl: https://bob.io\ndescription: Linux kernel enthusiast.\n---\n\n# Bob\n\nBody.\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/friends/bob/card.md").unwrap();
        assert_eq!(v.kind, ResourceKind::FriendCard);

        // 无头像 → html 为 None，前端走 summary 纯文本通道
        assert!(v.html.is_none(), "friend card without avatar should have html=None");
        assert!(v.summary.contains("Bob"), "summary should still work");
    }

    #[test]
    fn render_friend_card_html_body_injected() {
        let md = "---\nslug: carol\nname: Carol\nurl: https://carol.dev\navatar: https://carol.dev/me.png\n---\n\n## Interests\n\n- FPGAs\n- Rust\n";
        let v = MarkdownResource::decode(md.as_bytes(), "/friends/carol/card.md").unwrap();
        let html = v.html.expect("should render html");
        assert!(html.contains("friend-card-body"), "html should have body container");
        assert!(html.contains("<h2"), "body should contain rendered markdown heading");
        assert!(html.contains("FPGAs"), "body should contain rendered markdown content");
    }
}
