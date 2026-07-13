//! # ysd-core / vfs
//!
//! 虚拟文件系统结构：VFS struct + 路径 normalize 行为 + 验证。
//!
//! ## 职责铁律
//!
//! - VFS 是 **无状态解析器 + 实时拉取**：从不缓存节点树
//! - 每次操作穿透到 Storage 重新拉取
//! - 路径 normalize 是纯函数，可独立测试
//! - 防逃逸检查在 normalize 之后执行（先折叠 `../`，再判断仍是 root 下）

pub mod normalize;

use ysd_error::{BlogError, Result};
use ysd_storage::Storage;
use ysd_types::{DirList, EntryMeta, ResolvedPath, VPath};

/// VFS 虚拟文件系统。
///
/// 持有：
/// - `storage: Box<dyn Storage>` — 底层存储后端（Phase 1 固定为 MemoryStorage）
/// - `root: VPath` — 根路径，永远为 `"/"`
/// - `home: VPath` — 用户 home，默认 cwd
///
/// 行为：每次操作都穿透到 Storage 重新拉取目录列表，**不缓存全量节点树**。
pub struct VFS {
    storage: Box<dyn Storage>,
    root:    VPath,
    home:    VPath,
}

impl VFS {
    /// 构造 VFS，以给定的 `storage` 作为后端。
    pub fn new(storage: Box<dyn Storage>) -> Self {
        Self {
            storage,
            root: "/".into(),
            home: "/home/ysd".into(),
        }
    }

    /// 构造 VFS 并指定 home 目录（供测试使用）。
    pub fn with_home(storage: Box<dyn Storage>, home: impl Into<VPath>) -> Self {
        Self {
            storage,
            root: "/".into(),
            home: home.into(),
        }
    }

    /// 解析输入路径（相对/绝对）为规范绝对路径。
    ///
    /// 流程：
    /// 1. 调用 `normalize()` 纯函数做路径数学运算
    /// 2. 调用 `validate()` 做防逃逸检查
    /// 3. 返回 `ResolvedPath`
    ///
    /// 注意：**不检查路径对应的文件是否存在** — 存在性检查留给 `read()` / `list_dir()`。
    /// 这样 `cd /no/such/dir` 可以先成功（更新 cwd），后续 `ls` 时再报错——
    /// 符合 Linux 语义（Linux 的 `cd` 会检查存在性，但我们的 Phase 1 先放宽）。
    pub fn resolve(&self, cwd: &VPath, input: &str) -> Result<ResolvedPath> {
        let (absolute, escaped) = normalize::normalize(cwd, input)?;
        normalize::validate(&absolute, &self.root, escaped)?;
        Ok(ResolvedPath {
            absolute,
            is_absolute_input: input.starts_with('/'),
        })
    }

    /// 列目录。无任何缓存，穿透 Storage。
    pub fn list_dir(&self, path: &VPath) -> Result<DirList> {
        self.storage.list_dir(path)
    }

    /// 读文件。
    pub fn read(&self, path: &VPath) -> Result<Vec<u8>> {
        // 路径存在性诊断：提供更有用的错误消息
        if !self.storage.exists(path.as_str()) {
            return Err(BlogError::not_found(path));
        }
        self.storage.read(path.as_str())
    }

    /// 文件/目录元信息。
    pub fn metadata(&self, path: &VPath) -> Result<EntryMeta> {
        self.storage.metadata(path.as_str())
    }

    /// 路径是否存在（存储中的真实存在性）。
    pub fn exists(&self, path: &VPath) -> bool {
        self.storage.exists(path.as_str())
    }

    /// 写入文件内容（委托 Storage::write）。
    pub fn write(&mut self, path: &VPath, content: &[u8]) -> Result<()> {
        self.storage.write(path.as_str(), content)
    }

    /// 删除文件（委托 Storage::delete）。
    pub fn delete(&mut self, path: &VPath) -> Result<()> {
        self.storage.delete(path.as_str())
    }

    /// 将脏数据刷写到外部存储（委托 Storage::flush）。
    pub fn flush(&mut self) -> Result<()> {
        self.storage.flush()
    }

    pub fn home(&self) -> &VPath {
        &self.home
    }

    pub fn root(&self) -> &VPath {
        &self.root
    }

    /// 重置 home 目录（测试用）。
    #[cfg(test)]
    pub fn set_home(&mut self, home: impl Into<VPath>) {
        self.home = home.into();
    }
}

// ════════════════════════════════════════════════════════════
// 单元测试（§4.4 normalize 规则集 11 条逐条覆盖）
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;
    use ysd_storage::{infer_mime, MemoryStorage};

    fn setup_vfs_with(storage: MemoryStorage) -> VFS {
        VFS::with_home(Box::new(storage), "/home/ysd")
    }

    // ──────────────── #1 基础相对路径 ────────────────

    #[test]
    fn rule01_relative_path() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd/Documents/MCU".into(), "STM32").unwrap();
        assert_eq!(r.absolute, "/home/ysd/Documents/MCU/STM32");
        assert!(!r.is_absolute_input);
    }

    // ──────────────── #2 显式当前 ────────────────

    #[test]
    fn rule02_dot_prefix() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd/Documents/MCU".into(), "./STM32").unwrap();
        assert_eq!(r.absolute, "/home/ysd/Documents/MCU/STM32");
    }

    // ──────────────── #3 父目录穿越 ────────────────

    #[test]
    fn rule03_parent_traversal() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd/Documents/MCU".into(), "../Linux").unwrap();
        assert_eq!(r.absolute, "/home/ysd/Documents/Linux");
    }

    // ──────────────── #4 绝对路径忽略 cwd ────────────────

    #[test]
    fn rule04_absolute_path_ignores_cwd() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd/Documents/MCU".into(), "/etc/os.json").unwrap();
        assert_eq!(r.absolute, "/etc/os.json");
        assert!(r.is_absolute_input);
    }

    // ──────────────── #5 当前目录原地不动 ────────────────

    #[test]
    fn rule05_dot_self() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd".into(), ".").unwrap();
        assert_eq!(r.absolute, "/home/ysd");
    }

    // ──────────────── #6 到达 root 即停 ────────────────

    #[test]
    fn rule06_dotdot_reaches_root_stops() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd".into(), "..").unwrap();
        assert_eq!(r.absolute, "/home");
    }

    // ──────────────── #7 中尾 `/` 压缩 ────────────────

    #[test]
    fn rule07_multiple_slashes_compressed() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd".into(), "a//b///c").unwrap();
        assert_eq!(r.absolute, "/home/ysd/a/b/c");
    }

    // ──────────────── #8 尾部 `/` trim ────────────────

    #[test]
    fn rule08_trailing_slash_trim() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let r = vfs.resolve(&"/home/ysd/Documents/MCU".into(), "STM32/").unwrap();
        assert_eq!(r.absolute, "/home/ysd/Documents/MCU/STM32");
    }

    // ──────────────── #9 空路径报错 ────────────────

    #[test]
    fn rule09_empty_path_errors() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let e = vfs.resolve(&"/home/ysd".into(), "").unwrap_err();
        assert_eq!(e, BlogError::invalid_path("", "empty path"));
    }

    // ──────────────── #10 防逃逸 ────────────────

    #[test]
    fn rule10_anti_escape_absolute() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let e = vfs.resolve(&"/home/ysd".into(), "/../../etc").unwrap_err();
        assert_eq!(e, BlogError::invalid_path("/", "path escapes root"));
    }

    // ──────────────── #11 防逃逸多跳 ────────────────

    #[test]
    fn rule11_anti_escape_deep() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let e = vfs.resolve(&"/home/ysd".into(), "../../../../etc/passwd").unwrap_err();
        assert_eq!(e, BlogError::invalid_path("/", "path escapes root"));
    }

    // ──────────────── 额外路径检查 ────────────────

    #[test]
    fn list_dir_delegates_to_storage() {
        use std::collections::HashMap;

        let mut files = HashMap::new();
        files.insert("/home/ysd/a.md".to_string(), b"hello".to_vec());
        let mut dirs = HashMap::new();
        dirs.insert("/home/ysd".to_string(), vec!["a.md".to_string()]);
        let mut metas = HashMap::new();
        metas.insert("/home/ysd/a.md".to_string(), EntryMeta { size: 5, modified: None, mime: infer_mime("a.md") });
        metas.insert("/home/ysd".to_string(),      EntryMeta { size: 0, modified: None, mime: None });
        let storage = MemoryStorage::from_maps(files, dirs, metas);

        let vfs = setup_vfs_with(storage);
        let list = vfs.list_dir(&"/home/ysd".into()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "a.md");
        assert_eq!(list[0].path, "/home/ysd/a.md");
    }

    #[test]
    fn read_returns_bytes() {
        use std::collections::HashMap;

        let mut files = HashMap::new();
        files.insert("/home/ysd/a.md".to_string(), b"hello".to_vec());
        let mut metas = HashMap::new();
        metas.insert("/home/ysd/a.md".to_string(), EntryMeta { size: 5, modified: None, mime: infer_mime("a.md") });
        let storage = MemoryStorage::from_maps(files, HashMap::new(), metas);

        let vfs = setup_vfs_with(storage);
        let bytes = vfs.read(&"/home/ysd/a.md".into()).unwrap();
        assert_eq!(bytes, b"hello");
    }

    #[test]
    fn read_nonexistent_returns_not_found() {
        let vfs = setup_vfs_with(MemoryStorage::empty());
        let e = vfs.read(&"/no/such/file.md".into()).unwrap_err();
        assert_eq!(e, BlogError::not_found("/no/such/file.md"));
    }

    #[test]
    fn exists_returns_true_for_existing_path() {
        use std::collections::HashMap;

        let mut files = HashMap::new();
        files.insert("/home/ysd/a.md".to_string(), b"hello".to_vec());
        let mut metas = HashMap::new();
        metas.insert("/home/ysd/a.md".to_string(), EntryMeta { size: 5, modified: None, mime: infer_mime("a.md") });
        let storage = MemoryStorage::from_maps(files, HashMap::new(), metas);

        let vfs = setup_vfs_with(storage);
        assert!(vfs.exists(&"/home/ysd/a.md".into()));
        assert!(!vfs.exists(&"/no/such/file.md".into()));
    }

    #[test]
    fn validate_anti_escape_basic() {
        // 直接测试 VFS::normalize::validate（private 函数，通过 resolve 间接调用已覆盖）
        // 这里直接测试受保护路径
        let vfs = setup_vfs_with(MemoryStorage::empty());

        // normalize 折叠 /a/b/../../c → /c，不 escape
        let ok = vfs.resolve(&"/home/ysd".into(), "a/b/../../c").unwrap();
        assert_eq!(ok.absolute, "/home/ysd/c");
    }
}
