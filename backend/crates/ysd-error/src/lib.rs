//! # ysd-error
//!
//! 全 crate 共享的错误类型。
//! 所有上层 crate（storage / resource / core / server / cli）统一使用本 crate 的 `Result<T>`。

use thiserror::Error;

/// 博客系统统一错误类型。
///
/// 设计原则：
/// - 每个变体携带 `path` 上下文，方便定位文件系统错误
/// - `Clone + PartialEq` 供 WASM 端序列化抛给 Vue
/// - 不加 `Eq`：防御性约束，避免未来引入浮点/非 Eq 字段时被锁死
#[derive(Debug, Error, Clone, PartialEq)]
pub enum BlogError {
    // ──────────────────── 系统层 ────────────────────
    #[error("io error: {0}")]
    Io(String),

    #[error("not found: {path}")]
    NotFound { path: String },

    #[error("permission denied: {path}")]
    PermissionDenied { path: String },

    #[error("already exists: {path}")]
    AlreadyExists { path: String },

    // ──────────────────── VFS 层 ────────────────────
    #[error("invalid path: {path} — {reason}")]
    InvalidPath { path: String, reason: String },

    #[error("not a directory: {path}")]
    NotADirectory { path: String },

    #[error("not a file: {path}")]
    NotAFile { path: String },

    // ──────────────────── Resource / Serde 层 ────────────────────
    #[error("parse error in {path}: {detail}")]
    ParseError { path: String, detail: String },

    #[error("unsupported resource type: {mime}")]
    UnsupportedResourceType { mime: String },

    // ──────────────────── Storage 层 ────────────────────
    #[error("unsupported operation '{op}' on path: {path}")]
    UnsupportedOperation { op: String, path: String },

    // ──────────────────── Shell 层 ────────────────────
    #[error("unknown command: {cmd}")]
    UnknownCommand { cmd: String },

    #[error("invalid arguments for {cmd}: expected {expected}, got {got}")]
    InvalidArguments {
        cmd: String,
        expected: String,
        got: String,
    },

    #[error("missing argument: {arg} for command {cmd}")]
    MissingArgument { cmd: String, arg: String },

    // ──────────────────── Server 层（预留） ────────────────────
    #[error("internal: {0}")]
    Internal(String),
}

/// 全 crate 统一 Result 类型别名。
pub type Result<T> = std::result::Result<T, BlogError>;

// ════════════════════════════════════════════════════════════
// Helper 构造函数（高频 4 个，按 §1.1 Q3 冻结）
// ════════════════════════════════════════════════════════════

impl BlogError {
    /// 路径不存在。
    ///
    /// ```
    /// # use ysd_error::BlogError;
    /// let e = BlogError::not_found("/home/ysd/missing.md");
    /// ```
    pub fn not_found(path: impl Into<String>) -> Self {
        BlogError::NotFound { path: path.into() }
    }

    /// 路径非法（含具体原因）。
    ///
    /// ```
    /// # use ysd_error::BlogError;
    /// let e = BlogError::invalid_path("/../../etc", "path escapes root");
    /// ```
    pub fn invalid_path(path: impl Into<String>, reason: impl Into<String>) -> Self {
        BlogError::InvalidPath {
            path: path.into(),
            reason: reason.into(),
        }
    }

    /// 未知命令。
    pub fn unknown_command(cmd: impl Into<String>) -> Self {
        BlogError::UnknownCommand { cmd: cmd.into() }
    }

    /// 解析错误（frontmatter / JSON / YAML）。
    pub fn parse_error(path: impl Into<String>, detail: impl Into<String>) -> Self {
        BlogError::ParseError {
            path: path.into(),
            detail: detail.into(),
        }
    }
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_contains_path() {
        let e = BlogError::not_found("/foo/bar.md");
        let msg = e.to_string();
        assert!(msg.contains("/foo/bar.md"), "error message should contain path, got: {msg}");
    }

    #[test]
    fn error_display_contains_reason() {
        let e = BlogError::invalid_path("/../../etc", "path escapes root");
        let msg = e.to_string();
        assert!(msg.contains("path escapes root"));
        assert!(msg.contains("/../../etc"));
    }

    #[test]
    fn error_clone_works() {
        let e = BlogError::unknown_command("foo");
        let e2 = e.clone();
        assert_eq!(e, e2);
    }

    #[test]
    fn error_partial_eq_works() {
        let a = BlogError::not_found("/x");
        let b = BlogError::not_found("/x");
        let c = BlogError::not_found("/y");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn helper_not_found() {
        let e = BlogError::not_found("test.md");
        match e {
            BlogError::NotFound { path } => assert_eq!(path, "test.md"),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn helper_invalid_path() {
        let e = BlogError::invalid_path("p", "bad");
        match e {
            BlogError::InvalidPath { path, reason } => {
                assert_eq!(path, "p");
                assert_eq!(reason, "bad");
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn helper_accepts_str_and_string() {
        // &str
        let _ = BlogError::not_found("str_arg");
        // String
        let _ = BlogError::not_found(String::from("string_arg"));
    }
}
