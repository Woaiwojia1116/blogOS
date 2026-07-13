//! # ysd-core / output
//!
//! 命令输出行的语义分类——供 WASM（CSS class）和 CLI（ANSI 着色）复用。

/// 输出行语义类别。
///
/// 替代裸字符串（`"error"` / `"success"` / `"warning"` / `""`），
/// 让消费方在编译期穷举匹配，避免拼写错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineClass {
    Error,
    Success,
    Warning,
    Normal,
}

impl LineClass {
    /// CSS class 名（WASM 前端使用）。
    pub fn css_class(self) -> &'static str {
        match self {
            LineClass::Error   => "error",
            LineClass::Success => "success",
            LineClass::Warning => "warning",
            LineClass::Normal  => "",
        }
    }

    /// ANSI 颜色转义序列（CLI 终端使用）。
    pub fn ansi_prefix(self) -> &'static str {
        match self {
            LineClass::Error   => "\x1B[31m",
            LineClass::Success => "\x1B[32m",
            LineClass::Warning => "\x1B[33m",
            LineClass::Normal  => "",
        }
    }

    /// ANSI 重置序列。
    pub fn ansi_reset() -> &'static str {
        "\x1B[0m"
    }
}

/// 基于 Shell 输出格式对行做语义分类。
///
/// 分类规则与 Rust Shell 的输出格式强绑定：
/// - `Error: ...` → Error
/// - `<cmd>: <error msg>` → Error（命令错误格式）
/// - `🌸` / `📄` 开头 → Success
/// - `⚠` 开头 → Warning
/// - 其余 → Normal
pub fn classify_line(line: &str) -> LineClass {
    if line.starts_with("Error:") {
        return LineClass::Error;
    }
    if line.starts_with('\u{1F338}') || line.starts_with('\u{1F4C4}') {
        return LineClass::Success;
    }
    if line.starts_with('\u{26A0}') {
        return LineClass::Warning;
    }
    if let Some(colon_pos) = line.find(": ") {
        let prefix = &line[..colon_pos];
        if prefix.chars().all(|c| c.is_ascii_lowercase() || c == '_' || c == '-') {
            let rest = &line[colon_pos + 2..];
            if rest.contains("not found")
                || rest.contains("not a directory")
                || rest.contains("no such")
                || rest.contains("denied")
                || rest.contains("missing")
                || rest.contains("escapes")
                || rest.contains("invalid")
            {
                return LineClass::Error;
            }
        }
    }
    LineClass::Normal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_prefix() {
        assert_eq!(classify_line("Error: something bad"), LineClass::Error);
    }

    #[test]
    fn command_not_found() {
        assert_eq!(classify_line("foo: command not found"), LineClass::Error);
    }

    #[test]
    fn permission_denied() {
        assert_eq!(classify_line("sudo: Permission denied"), LineClass::Error);
    }

    #[test]
    fn sakura_emoji() {
        assert_eq!(classify_line("🌸 Visiting Alice"), LineClass::Success);
    }

    #[test]
    fn page_emoji() {
        assert_eq!(classify_line("📄 Article content"), LineClass::Success);
    }

    #[test]
    fn warning_emoji() {
        assert_eq!(classify_line("⚠ Deprecated"), LineClass::Warning);
    }

    #[test]
    fn normal_line() {
        assert_eq!(classify_line("hello world"), LineClass::Normal);
    }

    #[test]
    fn normal_directory_listing() {
        assert_eq!(classify_line("Documents/"), LineClass::Normal);
    }

    #[test]
    fn command_success_not_error() {
        assert_eq!(classify_line("git: learning history"), LineClass::Normal);
    }

    #[test]
    fn css_class_mapping() {
        assert_eq!(LineClass::Error.css_class(), "error");
        assert_eq!(LineClass::Success.css_class(), "success");
        assert_eq!(LineClass::Warning.css_class(), "warning");
        assert_eq!(LineClass::Normal.css_class(), "");
    }

    #[test]
    fn ansi_prefix_mapping() {
        assert_eq!(LineClass::Error.ansi_prefix(), "\x1B[31m");
        assert_eq!(LineClass::Success.ansi_prefix(), "\x1B[32m");
        assert_eq!(LineClass::Warning.ansi_prefix(), "\x1B[33m");
        assert_eq!(LineClass::Normal.ansi_prefix(), "");
    }
}
