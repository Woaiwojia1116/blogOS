//! # Storage trait
//!
//! 存储后端抽象。所有方法**只读**（write/delete 留 Phase 3）。
//!
//! # 设计要点
//!
//! - `path` 入参来自 VFS，已 normalize 为绝对路径字符串
//! - Storage **不做路径解释**，仅做 key → bytes 的不透明映射
//! - trait 是 object-safe（无泛型参数、无 `async`、无返回 `Self`）
//! - `Send + Sync + 'static`：兼容 WASM（单线程）与 Server（多线程）
//!
//! # 返回值格式约定
//!
//! - 所有返回路径型数据（`DirEntry.path`）**已 normalize**：以 `/` 开头，不以 `/` 结尾
//! - 目录路径同样 trim 末尾 `/`

use std::collections::HashMap;

use ysd_error::{BlogError, Result};
use ysd_types::{DirEntry, DirList, EntryKind, EntryMeta};

// ysd-content 提供 content/ 磁盘布局 → VFS 路径的唯一权威映射
use ysd_content::{map_disk_to_vfs, collect_dir_children};

/// 存储后端抽象。
///
/// 实现者只需关心"给定路径，返回字节/元信息/目录列表"，
/// 完全不需要理解路径语法——那是 VFS 的职责。
pub trait Storage: Send + Sync + 'static {
    /// 读取文件全部内容。
    ///
    /// `path` 是 VFS 传下来的已 normalize 绝对路径。
    /// 返回文件字节的 **owned `Vec<u8>`**（MemoryStorage 直接 move，
    /// LocalStorage 从磁盘读取后克隆一次）。
    fn read(&self, path: &str) -> Result<Vec<u8>>;

    /// 列目录下一级条目。
    ///
    /// # 参数
    /// - `path`：已 normalize 的绝对路径（如 `/home/ysd/`）
    ///
    /// # 返回
    /// - `Ok(DirList)`：条目列表（不含 `.` 和 `..`）
    /// - `Err(NotFound)`：路径不存在
    /// - `Err(NotADirectory)`：路径指向文件
    ///
    /// # 路径_contract
    /// 返回的每个 `DirEntry.path` 必须已经是 normalize 后的绝对路径，
    /// 以 `/` 开头，**不**以 `/` 结尾。
    fn list_dir(&self, path: &str) -> Result<DirList>;

    /// 文件/目录元信息。
    fn metadata(&self, path: &str) -> Result<EntryMeta>;

    /// 路径是否存在。
    ///
    /// 默认实现委托 `metadata()`；高性能场景可 override
    /// （如 `HashMap::contains_key` 比读完整 metadata 更快）。
    fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok()
    }
}

// ════════════════════════════════════════════════════════════
// MemoryStorage — Phase 1 主力
// ════════════════════════════════════════════════════════════

/// 推断 MIME 类型。
pub fn infer_mime(filename: &str) -> Option<String> {
    match filename.rsplit('.').next() {
        Some("md") => Some("text/markdown".into()),
        Some("json") => Some("application/json".into()),
        Some("yaml") | Some("yml") => Some("text/yaml".into()),
        Some("txt") => Some("text/plain".into()),
        _ => None,
    }
}

/// 规范化 Storage 内部 key。
///
/// 去掉 path 末尾的 `/`；空串视为 `"/"`。四个 Storage trait 方法都走这个函数，
/// 保证：
/// 1. `"path/"` 和 `"path"` 命中同一个 key
/// 2. `"/"` 的若干次追加 `/` 仍回到 `"/"`
/// 3. 单一修改点——规则变化时不用逐个方法改
fn normalize_key(path: &str) -> &str {
    let trim = path.trim_end_matches('/');
    if trim.is_empty() { "/" } else { trim }
}

/// 内存镜像存储后端。
///
/// 持有 `HashMap<String, Vec<u8>>`（从 content/ 目录构建）。
/// VFS 路径 → 字节，路径已 normalize（以 `/` 开头，no trailing `/`）。
pub struct MemoryStorage {
    files: HashMap<String, Vec<u8>>,
    dirs:  HashMap<String, Vec<String>>,
    metas: HashMap<String, EntryMeta>,
}

impl MemoryStorage {
    /// 构造一个空的 MemoryStorage（用于测试或增量构建）。
    pub fn empty() -> Self {
        Self {
            files: HashMap::new(),
            dirs:  HashMap::new(),
            metas: HashMap::new(),
        }
    }

    /// 测试辅助：从静态数据构造（不依赖文件系统）。
    #[doc(hidden)]
    pub fn from_maps(
        files: HashMap<String, Vec<u8>>,
        dirs:  HashMap<String, Vec<String>>,
        metas: HashMap<String, EntryMeta>,
    ) -> Self {
        Self { files, dirs, metas }
    }

    /// 从 content/ 目录读取所有文件并构建 VFS 路径。
    ///
    /// `content_dir` 是磁盘上的 content/ 目录绝对路径。
    /// 路径映射规则（content/ → VFS）：
    /// - `content/posts/*.md`                → `/home/ysd/*.md` 或 `/home/ysd/Documents/...`
    /// - `content/projects/*.md`             → `/home/ysd/Projects/*.md`
    /// - `content/friends/<slug>/card.md`    → `/home/friends/<slug>/card.md`
    /// - `content/etc/*`                     → `/etc/*`
    ///
    /// 路径映射权威来源 = `ysd-content::map_disk_to_vfs`（纯路径逻辑，零 IO）
    /// + `ysd-content::collect_dir_children`。本方法**只负责读磁盘字节 + 填 files/metas**，
    /// 路径映射 100% 委托给 ysd-content。两处彻底同源，从根源消除语义漂移。
    /// 漂移测试见 `tests/content_map_drift.rs` — 含字节级内容校验。
    pub fn from_content_dir(content_dir: &std::path::Path) -> std::io::Result<Self> {
        let mut storage = Self::empty();

        if !content_dir.exists() {
            return Ok(storage);
        }

        // ── 1. 文件（权威映射 + 读磁盘字节）──
        for (vfs_path, disk_abs) in map_disk_to_vfs(content_dir) {
            let content = std::fs::read(&disk_abs)?;
            let name = vfs_path.rsplit('/').next().unwrap_or("");
            storage.metas.insert(
                vfs_path.clone(),
                EntryMeta {
                    size: content.len() as u64,
                    modified: None,
                    mime: infer_mime(name),
                },
            );
            storage.files.insert(vfs_path, content);
        }

        // ── 2. 目录结构（权威列表直接写入）──
        for (dir_path, children) in collect_dir_children(content_dir) {
            storage
                .dirs
                .insert(dir_path, children.into_iter().map(|s| s.to_string()).collect());
        }

        Ok(storage)
    }


}

impl Storage for MemoryStorage {
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        let lookup = normalize_key(path);
        self.files
            .get(lookup)
            .cloned()
            .ok_or_else(|| BlogError::not_found(path))
    }

    fn list_dir(&self, path: &str) -> Result<DirList> {
        let lookup = normalize_key(path);

        let child_names = self.dirs
            .get(lookup)
            .ok_or_else(|| {
                if self.files.contains_key(lookup) {
                    BlogError::NotADirectory { path: path.into() }
                } else {
                    BlogError::not_found(path)
                }
            })?;

        let mut entries = Vec::with_capacity(child_names.len());
        for name in child_names {
            let child_path = if lookup == "/" {
                format!("/{name}")
            } else {
                format!("{lookup}/{name}")
            };
            let meta = self.metas
                .get(&child_path)
                .cloned()
                .unwrap_or(EntryMeta { size: 0, modified: None, mime: None });
            let kind = if self.dirs.contains_key(&child_path) {
                EntryKind::Dir
            } else {
                EntryKind::File
            };
            entries.push(DirEntry::new(child_path, name.clone(), kind, meta));
        }
        Ok(entries)
    }

    fn metadata(&self, path: &str) -> Result<EntryMeta> {
        let lookup = normalize_key(path);
        self.metas
            .get(lookup)
            .cloned()
            .ok_or_else(|| BlogError::not_found(path))
    }

    fn exists(&self, path: &str) -> bool {
        let lookup = normalize_key(path);
        self.files.contains_key(lookup) || self.dirs.contains_key(lookup)
    }
}

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    /// 构造一个简化的 MemoryStorage 用于测试（使用 from_maps 直接构造）。
    fn make_test_storage() -> MemoryStorage {
        use std::collections::HashMap;
        let mut files = HashMap::new();
        files.insert("/hello.txt".to_string(), b"hello world".to_vec());
        files.insert("/docs/a.md".to_string(), b"# A".to_vec());

        let mut dirs = HashMap::new();
        dirs.insert("/".to_string(), vec!["docs".to_string(), "hello.txt".to_string()]);
        dirs.insert("/docs".to_string(), vec!["a.md".to_string()]);

        let mut metas = HashMap::new();
        metas.insert("/hello.txt".to_string(), EntryMeta { size: 11, modified: None, mime: None });
        metas.insert("/docs/a.md".to_string(), EntryMeta { size: 4, modified: None, mime: None });
        metas.insert("/docs".to_string(),      EntryMeta { size: 0, modified: None, mime: None });
        metas.insert("/".to_string(),          EntryMeta { size: 0, modified: None, mime: None });

        MemoryStorage::from_maps(files, dirs, metas)
    }

    #[test]
    fn read_existing_file() {
        let s = make_test_storage();
        let bytes = s.read("/hello.txt").unwrap();
        assert_eq!(bytes, b"hello world");
    }

    #[test]
    fn read_nonexistent_returns_not_found() {
        let s = make_test_storage();
        let e = s.read("/no_such_file.md").unwrap_err();
        assert_eq!(e, BlogError::not_found("/no_such_file.md"));
    }

    #[test]
    fn read_with_trailing_slash_still_works() {
        let s = make_test_storage();
        let bytes = s.read("/hello.txt/").unwrap();
        assert_eq!(bytes, b"hello world");
    }

    #[test]
    fn list_root_returns_all_top_level() {
        let s = make_test_storage();
        let list = s.list_dir("/").unwrap();
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"docs"));
        assert!(names.contains(&"hello.txt"));
    }

    #[test]
    fn list_subdir_returns_entries() {
        let s = make_test_storage();
        let list = s.list_dir("/docs").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "a.md");
        assert_eq!(list[0].kind, EntryKind::File);
        assert_eq!(list[0].path, "/docs/a.md");
    }

    #[test]
    fn list_returns_paths_not_ending_with_slash() {
        let s = make_test_storage();
        let list = s.list_dir("/").unwrap();
        for e in list {
            assert!(!e.path.ends_with('/'), "DirEntry.path must not end with /, got {}", e.path);
            assert!(e.path.starts_with('/'),  "DirEntry.path must start with /, got {}", e.path);
        }
    }

    #[test]
    fn list_on_file_returns_not_a_directory() {
        let s = make_test_storage();
        let e = s.list_dir("/hello.txt").unwrap_err();
        assert_eq!(e, BlogError::NotADirectory { path: "/hello.txt".into() });
    }

    #[test]
    fn list_on_nonexistent_returns_not_found() {
        let s = make_test_storage();
        let e = s.list_dir("/no_such_dir").unwrap_err();
        assert_eq!(e, BlogError::not_found("/no_such_dir"));
    }

    #[test]
    fn metadata_returns_entry_meta() {
        let s = make_test_storage();
        let m = s.metadata("/hello.txt").unwrap();
        assert_eq!(m.size, 11);
        assert_eq!(m.modified, None);
    }

    #[test]
    fn exists_returns_true_for_file_and_dir() {
        let s = make_test_storage();
        assert!(s.exists("/hello.txt"));
        assert!(s.exists("/docs"));
        assert!(s.exists("/"));
        assert!(!s.exists("/nonexistent"));
    }

    #[test]
    fn empty_storage_has_nothing() {
        let s = MemoryStorage::empty();
        assert!(!s.exists("/"));
        assert!(s.read("/x").is_err());
        assert!(s.list_dir("/").is_err());
    }
}
