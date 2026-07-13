//! # ysd-types
//!
//! 全 workspace 共享的纯数据类型契约。
//! 零外部依赖（仅 std），被 ysd-storage、ysd-core/vfs、ysd-resource 单向引用。
//!
//! 本 crate 仅放"数据"不放"行为"——所有 impl 在对应使用方完成。

// ════════════════════════════════════════════════════════════
// 路径
// ════════════════════════════════════════════════════════════

/// VFS 抽象路径类型。
///
/// Phase 1 使用 `String` 以简化；未来可升级为 newtype `pub struct VPath(String)`
/// 提供 `normalize()` / `parent()` 等方法。**VFS 内部统一使用此类型，不混用 `&str`**。
pub type VPath = String;

// ════════════════════════════════════════════════════════════
// 目录条目
// ════════════════════════════════════════════════════════════

/// 条目种类：文件或目录。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EntryKind {
    File,
    Dir,
}

impl EntryKind {
    pub fn is_file(&self) -> bool { matches!(self, EntryKind::File) }
    pub fn is_dir(&self)  -> bool { matches!(self, EntryKind::Dir) }
}

/// 文件/目录元信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryMeta {
    /// 文件大小（字节）。
    pub size: u64,
    /// 修改时间（Unix 秒）。
    ///
    /// - MemoryStorage：`None`（无 mtime 概念）
    /// - LocalStorage：`Some(fs::metadata.modified)`
    pub modified: Option<u64>,
    /// MIME 类型推断值。
    ///
    /// - MemoryStorage：`None`（由 Resource 层 decode 时推断）
    /// - LocalStorage / Resource 层后：可能 `Some("text/markdown")`
    pub mime: Option<String>,
}

/// 目录的一条条目（"行"）。
///
/// 设计要点：
/// - 不持有子节点引用 — 每个 `DirEntry` 只描述自己
/// - `path` 是 **已 normalize 后的绝对路径**，VFS 保证格式统一
/// - `name` 是叶子名（不含父路径），方便快速显示
///
/// Storage::list_dir() 返回 `Vec<DirEntry>`，VFS **不缓存**结果。
#[derive(Debug, Clone)]
pub struct DirEntry {
    /// 完整绝对路径，如 `/home/ysd/Documents/MCU/STM32/SPI_DMA.md`。
    ///
    /// 约定：
    /// - 永远不以 `/` 结尾（目录路径在内部已 trim）
    /// - 永远以 `/` 开头（绝对路径）
    pub path: VPath,
    /// 叶子名，如 `SPI_DMA.md`。
    pub name: String,
    pub kind: EntryKind,
    pub meta: EntryMeta,
}

impl DirEntry {
    /// 快速构造（用于 Storage::DirEntry 缓存层）。
    pub fn new(path: VPath, name: String, kind: EntryKind, meta: EntryMeta) -> Self {
        Self { path, name, kind, meta }
    }

    pub fn is_file(&self) -> bool { self.kind.is_file() }
    pub fn is_dir(&self)  -> bool { self.kind.is_dir() }
}

/// `list_dir()` 返回的类型别名。
pub type DirList = Vec<DirEntry>;

// ════════════════════════════════════════════════════════════
// 命令输出
// ════════════════════════════════════════════════════════════

/// 命令执行结果——替代魔术字符串协议的编译期安全类型。
///
/// 旧方案通过 `__CLEAR__` / `__EXIT__` 魔术字符串编码控制流，
/// 消费方必须知道这些字符串才能正确工作，无编译期保障。
/// 新方案用枚举变体让 Rust 编译器强制所有消费方穷举匹配。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOutput {
    /// 普通文本输出。
    Text(String),
    /// 预渲染 HTML 输出（如带头像的友链卡片）。
    /// 前端用 innerHTML 注入，CLI 退化为纯文本展示。
    Html(String),
    /// 清屏信号（原 `__CLEAR__`）。
    Clear,
    /// 退出信号（原 `__EXIT__`）。
    Exit,
}

impl CommandOutput {
    /// 快速构造 `Text` 变体。
    pub fn text(s: impl Into<String>) -> Self {
        CommandOutput::Text(s.into())
    }

    /// 快速构造 `Html` 变体。
    pub fn html(s: impl Into<String>) -> Self {
        CommandOutput::Html(s.into())
    }

    /// 提取文本内容；`Html` 变体原样返回其 HTML（CLI 自行降级）；
    /// 非文本/HTML 变体返回空串。
    pub fn into_text(self) -> String {
        match self {
            CommandOutput::Text(s) | CommandOutput::Html(s) => s,
            CommandOutput::Clear | CommandOutput::Exit => String::new(),
        }
    }

    /// 是否为退出信号。
    pub fn is_exit(&self) -> bool {
        matches!(self, CommandOutput::Exit)
    }

    /// 是否为清屏信号。
    pub fn is_clear(&self) -> bool {
        matches!(self, CommandOutput::Clear)
    }
}

// ════════════════════════════════════════════════════════════
// 规范化结果
// ════════════════════════════════════════════════════════════

/// `VFS::resolve()` 的返回值。
#[derive(Debug, Clone)]
pub struct ResolvedPath {
    /// 规范化后的绝对路径（保证以 `/` 开头，不保留尾部 `/`）。
    pub absolute: VPath,
    /// 输入是否为绝对路径（影响部分错误提示与语义）。
    pub is_absolute_input: bool,
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_kind_helpers() {
        assert!(EntryKind::File.is_file());
        assert!(!EntryKind::File.is_dir());
        assert!(EntryKind::Dir.is_dir());
        assert!(!EntryKind::Dir.is_file());
    }

    #[test]
    fn entry_meta_default_like() {
        let meta = EntryMeta { size: 0, modified: None, mime: None };
        assert_eq!(meta.size, 0);
        assert_eq!(meta.modified, None);
        assert_eq!(meta.mime, None);
    }

    #[test]
    fn dir_entry_new_trims_behavior_path_contract() {
        // DirEntry 本身不做 trim —— trim 是 VFS/Storage 的职责
        // 这里只测试构造 + helper 方法
        let e = DirEntry::new(
            "/home/ysd/test.md".into(),
            "test.md".into(),
            EntryKind::File,
            EntryMeta { size: 10, modified: None, mime: None },
        );
        assert!(e.is_file());
        assert!(!e.is_dir());
        assert_eq!(e.path, "/home/ysd/test.md");
        assert_eq!(e.name, "test.md");
    }

    #[test]
    fn resolved_path_struct() {
        let r = ResolvedPath {
            absolute: "/home/ysd/docs".into(),
            is_absolute_input: false,
        };
        assert_eq!(r.absolute, "/home/ysd/docs");
        assert!(!r.is_absolute_input);
    }

    #[test]
    fn dir_list_type_alias() {
        let list: DirList = vec![
            DirEntry::new(
                "/home/ysd/a.md".into(), "a.md".into(),
                EntryKind::File,
                EntryMeta { size: 1, modified: None, mime: None },
            ),
            DirEntry::new(
                "/home/ysd/b.md".into(), "b.md".into(),
                EntryKind::File,
                EntryMeta { size: 2, modified: None, mime: None },
            ),
        ];
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "a.md");
        assert_eq!(list[1].name, "b.md");
    }

    #[test]
    fn vpath_is_string() {
        let p: VPath = "/test/path".into();
        assert_eq!(p, String::from("/test/path"));
    }
}
