//! # ysd-content
//!
//! content/ 磁盘布局 → VFS 路径的**唯一权威映射源**。
//!
//! - 被 `ysd-wasm` 的 `build.rs` 调用（编译期生成 include_bytes! 代码）
//! - 被 `ysd-storage` 的集成测试调用（校验运行时 `from_content_dir` 路径一致性）
//! - 零外部依赖（std::path + std::fs），可在任意 target 上编译
//!
//! 路径映射规则由 `VfsLayout` 配置驱动，默认布局与原硬编码行为一致：
//! ```text
//! content/posts/welcome.md                       → /home/ysd/welcome.md
//! content/posts/<cat>/顶层.md                    → /home/ysd/<cat>.md
//! content/posts/<cat>/<sub>/.../*.md              → /home/ysd/Documents/<CAT>/<SUB>/.../*.md
//! content/projects/*.md                           → /home/ysd/Projects/*.md
//! content/friends/<slug>/card.md                  → /home/friends/<slug>/card.md
//! content/etc/*                                   → /etc/*
//! ```

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// VFS 路径布局配置——参数化所有路径前缀和分类映射。
///
/// 默认值与原硬编码行为完全一致，确保向后兼容。
/// 外部 crate 可通过 `VfsLayout::builder()` 自定义路径布局。
///
/// ```ignore
/// let layout = VfsLayout::builder()
///     .home_dir("/home/alice")
///     .category_override("mcu", "Microcontroller")
///     .build();
/// let entries = map_disk_to_vfs_with_layout(&content_dir, &layout);
/// ```
#[derive(Debug, Clone)]
pub struct VfsLayout {
    /// 用户的 home 目录（默认 `/home/ysd`）。
    pub home_dir: String,
    /// posts 子目录中文档的 VFS 前缀（默认 `/home/ysd/Documents`）。
    pub documents_dir: String,
    /// projects 的 VFS 前缀（默认 `/home/ysd/Projects`）。
    pub projects_dir: String,
    /// friends 的 VFS 前缀（默认 `/home/friends`）。
    pub friends_dir: String,
    /// etc 的 VFS 前缀（默认 `/etc`）。
    pub etc_dir: String,
    /// 分类名大小写映射（默认 mcu→MCU, rtos→RTOS, linux→Linux）。
    pub category_overrides: HashMap<String, String>,
}

impl VfsLayout {
    /// 默认布局，与原硬编码行为一致。
    pub fn default_layout() -> Self {
        let mut category_overrides = HashMap::new();
        category_overrides.insert("mcu".to_string(), "MCU".to_string());
        category_overrides.insert("rtos".to_string(), "RTOS".to_string());
        category_overrides.insert("linux".to_string(), "Linux".to_string());
        Self {
            home_dir: "/home/ysd".to_string(),
            documents_dir: "/home/ysd/Documents".to_string(),
            projects_dir: "/home/ysd/Projects".to_string(),
            friends_dir: "/home/friends".to_string(),
            etc_dir: "/etc".to_string(),
            category_overrides,
        }
    }

    /// 创建 builder，用于链式配置自定义布局。
    pub fn builder() -> VfsLayoutBuilder {
        VfsLayoutBuilder::new()
    }

    /// 应用分类名大小写映射。
    pub fn uppercase_category(&self, s: &str) -> String {
        match self.category_overrides.get(s) {
            Some(override_name) => override_name.clone(),
            None => {
                let upper = s.to_uppercase();
                if upper == s.to_uppercase() && s.chars().all(|c| c.is_ascii_lowercase()) {
                    s.to_uppercase()
                } else {
                    s.to_string()
                }
            }
        }
    }
}

impl Default for VfsLayout {
    fn default() -> Self {
        Self::default_layout()
    }
}

/// Builder for VfsLayout — 链式配置路径布局。
pub struct VfsLayoutBuilder {
    layout: VfsLayout,
}

impl VfsLayoutBuilder {
    pub fn new() -> Self {
        Self { layout: VfsLayout::default_layout() }
    }

    /// 设置用户 home 目录。
    pub fn home_dir(mut self, dir: impl Into<String>) -> Self {
        self.layout.home_dir = dir.into();
        self.layout.documents_dir = format!("{}/Documents", self.layout.home_dir);
        self.layout.projects_dir = format!("{}/Projects", self.layout.home_dir);
        self
    }

    /// 设置 documents 目录（覆盖 home_dir 自动推导的值）。
    pub fn documents_dir(mut self, dir: impl Into<String>) -> Self {
        self.layout.documents_dir = dir.into();
        self
    }

    /// 设置 projects 目录。
    pub fn projects_dir(mut self, dir: impl Into<String>) -> Self {
        self.layout.projects_dir = dir.into();
        self
    }

    /// 设置 friends 目录。
    pub fn friends_dir(mut self, dir: impl Into<String>) -> Self {
        self.layout.friends_dir = dir.into();
        self
    }

    /// 设置 etc 目录。
    pub fn etc_dir(mut self, dir: impl Into<String>) -> Self {
        self.layout.etc_dir = dir.into();
        self
    }

    /// 添加/覆盖一个分类名映射。
    pub fn category_override(mut self, disk_name: impl Into<String>, vfs_name: impl Into<String>) -> Self {
        self.layout.category_overrides.insert(disk_name.into(), vfs_name.into());
        self
    }

    /// 消费 builder，构造最终的 `VfsLayout`。
    pub fn build(self) -> VfsLayout {
        self.layout
    }
}

impl Default for VfsLayoutBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// content/ 下的一个条目。
#[derive(Debug, Clone)]
struct Entry {
    file_name: String,
    path:      PathBuf,
    is_dir:    bool,
}

/// 把磁盘 `content/` 目录下的所有文件映射到 VFS 绝对路径（使用默认布局）。
///
/// 每对 `(vfs_path, disk_rel)`：
/// - `vfs_path` 是 normalize 后的 VFS 绝对路径（以 `/` 开头，无 trailing `/`）
/// - `disk_rel` 是相对 `content_dir` 的路径（用于 include_bytes! 与 fs::read）
pub fn map_disk_to_vfs<P: AsRef<Path>>(content_dir: P) -> Vec<(String, PathBuf)> {
    map_disk_to_vfs_with_layout(content_dir, &VfsLayout::default_layout())
}

/// 把磁盘 `content/` 目录下的所有文件映射到 VFS 绝对路径（使用自定义布局）。
pub fn map_disk_to_vfs_with_layout<P: AsRef<Path>>(content_dir: P, layout: &VfsLayout) -> Vec<(String, PathBuf)> {
    let dir = content_dir.as_ref();
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let top = read_dir_sorted(dir);
    for entry in &top {
        if !entry.is_dir {
            continue;
        }
        match entry.file_name.as_str() {
            "posts"    => out.extend(map_posts(&entry.path, layout)),
            "projects" => out.extend(map_flat(&entry.path, &layout.projects_dir)),
            "friends"  => out.extend(map_friends(&entry.path, layout)),
            "etc"      => out.extend(map_flat(&entry.path, &layout.etc_dir)),
            other      => out.extend(map_flat(&entry.path, &format!("/{other}"))),
        }
    }
    out
}

/// 收集 VFS 目录结构（使用默认布局）。
pub fn collect_dir_children<P: AsRef<Path>>(content_dir: P) -> Vec<(String, Vec<String>)> {
    collect_dir_children_with_layout(content_dir, &VfsLayout::default_layout())
}

/// 收集 VFS 目录结构（使用自定义布局）。
pub fn collect_dir_children_with_layout<P: AsRef<Path>>(content_dir: P, layout: &VfsLayout) -> Vec<(String, Vec<String>)> {
    let dir = content_dir.as_ref();
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let top = read_dir_sorted(dir);
    let mut has_posts = false;
    let mut has_projects = false;
    let mut has_friends = false;
    let mut has_etc = false;
    for entry in &top {
        if !entry.is_dir {
            continue;
        }
        match entry.file_name.as_str() {
            "posts"    => { has_posts = true;    collect_posts_dirs(&entry.path, &layout.home_dir, layout, &mut out); }
            "projects" => { has_projects = true; collect_children_flat(&entry.path, &layout.projects_dir, &mut out); }
            "friends"  => { has_friends = true;  collect_friends_dirs(&entry.path, layout, &mut out); }
            "etc"      => { has_etc = true;      collect_children_flat(&entry.path, &layout.etc_dir, &mut out); }
            other      => collect_children_flat(&entry.path, &format!("/{other}"), &mut out),
        }
    }

    if has_projects {
        if let Some((_, children)) = out.iter_mut().find(|(p, _)| *p == layout.home_dir) {
            if !children.contains(&"Projects".to_string()) {
                children.push("Projects".to_string());
                children.sort();
                children.dedup();
            }
        }
    }

    let home_parent_path = layout.home_dir.rsplit_once('/').map(|(p, _)| p).unwrap_or("/home");

    if has_posts || has_friends {
        let home_name = layout.home_dir.rsplit_once('/').map(|(_, n)| n).unwrap_or("ysd");
        let mut home_children: Vec<String> = Vec::new();
        if has_posts    { home_children.push(home_name.to_string()); }
        if has_friends  {
            let friends_name = layout.friends_dir.rsplit_once('/').map(|(_, n)| n).unwrap_or("friends");
            home_children.push(friends_name.to_string());
        }
        if !home_children.is_empty() {
            home_children.sort();
            home_children.dedup();
            out.push((home_parent_path.to_string(), home_children));
        }
    }

    if has_etc || has_posts || has_friends {
        let mut root_children: Vec<String> = Vec::new();
        if has_etc {
            let etc_name = layout.etc_dir.trim_start_matches('/').rsplit_once('/').map(|(_, n)| n.to_string()).unwrap_or_else(|| layout.etc_dir.trim_start_matches('/').to_string());
            root_children.push(etc_name);
        }
        if has_posts || has_friends {
            let home_parent_name = home_parent_path.trim_start_matches('/').rsplit_once('/').map(|(_, n)| n.to_string()).unwrap_or_else(|| home_parent_path.trim_start_matches('/').to_string());
            root_children.push(home_parent_name);
        }
        if !root_children.is_empty() {
            root_children.sort();
            root_children.dedup();
            out.push(("/".to_string(), root_children));
        }
    }

    out
}

// ──────────────── posts/ ────────────────

fn map_posts(dir: &Path, layout: &VfsLayout) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            let dir_name = layout.uppercase_category(&entry.file_name);
            let vfs_prefix = format!("{}/Documents/{dir_name}", layout.home_dir);
            out.extend(map_posts_subtree(&entry.path, &vfs_prefix));
        } else if is_md(&entry.path) {
            let vfs = format!("{}/{}", layout.home_dir, entry.file_name);
            out.push((vfs, entry.path.clone()));
        }
    }
    out
}

fn map_posts_subtree(dir: &Path, vfs_prefix: &str) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            let sub_upper = entry.file_name.to_uppercase();
            let child_prefix = format!("{vfs_prefix}/{sub_upper}");
            out.extend(map_posts_subtree(&entry.path, &child_prefix));
        } else if is_md(&entry.path) {
            let vfs = format!("{vfs_prefix}/{}", entry.file_name);
            out.push((vfs, entry.path.clone()));
        }
    }
    out
}

fn collect_posts_dirs(dir: &Path, vfs_prefix: &str, layout: &VfsLayout, out: &mut Vec<(String, Vec<String>)>) {
    let mut top_children: Vec<String> = Vec::new();
    let mut subdirs: Vec<(String, String, PathBuf)> = Vec::new();

    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            let dir_name = layout.uppercase_category(&entry.file_name);
            let vfs_dir = format!("{vfs_prefix}/Documents/{dir_name}");
            subdirs.push((dir_name, vfs_dir, entry.path.clone()));
        } else if is_md(&entry.path) {
            top_children.push(entry.file_name.clone());
        }
    }

    if !subdirs.is_empty() {
        top_children.push("Documents".to_string());
    }
    if !top_children.is_empty() {
        top_children.sort();
        top_children.dedup();
        out.push((vfs_prefix.to_string(), top_children));
    }

    if !subdirs.is_empty() {
        let mut dc: Vec<String> = subdirs.iter().map(|(n, _, _)| n.clone()).collect();
        dc.sort();
        dc.dedup();
        out.push((format!("{vfs_prefix}/Documents"), dc));
    }

    for (_, vfs_dir, disk_path) in subdirs {
        collect_subdirs_recursive(&disk_path, &vfs_dir, out);
    }
}

fn collect_subdirs_recursive(dir: &Path, vfs_prefix: &str, out: &mut Vec<(String, Vec<String>)>) {
    let mut children: Vec<String> = Vec::new();
    let mut subdirs: Vec<(String, String, PathBuf)> = Vec::new();

    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            let sub_upper = entry.file_name.to_uppercase();
            let vfs_child = format!("{vfs_prefix}/{sub_upper}");
            children.push(sub_upper.clone());
            subdirs.push((sub_upper, vfs_child, entry.path.clone()));
        } else if is_md(&entry.path) {
            children.push(entry.file_name.clone());
        }
    }

    if !children.is_empty() {
        children.sort();
        children.dedup();
        out.push((vfs_prefix.to_string(), children));
    }

    for (_, vfs_child, disk_path) in subdirs {
        collect_subdirs_recursive(&disk_path, &vfs_child, out);
    }
}

// ──────────────── projects/ & etc/ (flat) ────────────────

fn map_flat(dir: &Path, vfs_prefix: &str) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            continue;
        }
        let vfs = format!("{vfs_prefix}/{}", entry.file_name);
        out.push((vfs, entry.path.clone()));
    }
    out
}

fn collect_children_flat(dir: &Path, vfs_prefix: &str, out: &mut Vec<(String, Vec<String>)>) {
    let mut children: Vec<String> = Vec::new();
    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            continue;
        }
        children.push(entry.file_name.clone());
    }
    if !children.is_empty() {
        children.sort();
        children.dedup();
        out.push((vfs_prefix.to_string(), children));
    }
}

// ──────────────── friends/ ────────────────

fn map_friends(dir: &Path, layout: &VfsLayout) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for entry in read_dir_sorted(dir) {
        if !entry.is_dir {
            continue;
        }
        let slug = &entry.file_name;
        for sub in read_dir_sorted(&entry.path) {
            if sub.is_dir {
                continue;
            }
            let vfs = format!("{}/{slug}/{}", layout.friends_dir, sub.file_name);
            out.push((vfs, sub.path.clone()));
        }
    }
    out
}

fn collect_friends_dirs(dir: &Path, layout: &VfsLayout, out: &mut Vec<(String, Vec<String>)>) {
    let mut friends_children: Vec<String> = Vec::new();
    let mut slug_dirs: Vec<(String, PathBuf)> = Vec::new();

    for entry in read_dir_sorted(dir) {
        if !entry.is_dir {
            continue;
        }
        let slug = entry.file_name.clone();
        friends_children.push(slug.clone());
        slug_dirs.push((slug, entry.path.clone()));
    }

    if !friends_children.is_empty() {
        friends_children.sort();
        friends_children.dedup();
        out.push((layout.friends_dir.clone(), friends_children));
    }

    for (slug, disk_path) in slug_dirs {
        let vfs_dir = format!("{}/{slug}", layout.friends_dir);
        let mut children: Vec<String> = Vec::new();
        for sub in read_dir_sorted(&disk_path) {
            if sub.is_dir {
                continue;
            }
            children.push(sub.file_name.clone());
        }
        if !children.is_empty() {
            children.sort();
            children.dedup();
            out.push((vfs_dir, children));
        }
    }
}

// ──────────────── helpers ────────────────

/// 定位 content/ 目录（单一权威源）。
///
/// 搜索顺序：
/// 1. `YSD_CONTENT_DIR` 环境变量（若设置且目录存在则直接使用）
/// 2. `CARGO_MANIFEST_DIR` 向上回溯的 `content/` 目录
/// 3. 当前工作目录及其上级的 `content/` 目录
///
/// 返回 `Some(path)` 如果找到存在的目录，否则 `None`。
///
/// 本函数是 content/ 目录定位的唯一权威实现，其他 crate 应复用此函数
/// 而非各自实现候选路径搜索逻辑。
pub fn locate_content_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("YSD_CONTENT_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() { return Some(p); }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("../../../content"),
        manifest.join("../../content"),
        manifest.join("../content"),
        PathBuf::from("content"),
        PathBuf::from("../content"),
        PathBuf::from("../../content"),
    ];
    candidates.iter().find(|p| p.is_dir()).cloned()
}

fn is_md(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("md")
}

fn read_dir_sorted(dir: &Path) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let is_dir = path.is_dir();
            entries.push(Entry { file_name: name, path, is_dir });
        }
    }
    // 排序：目录在前，按名字升序 — 与 ysd-storage 一致
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.file_name.cmp(&b.file_name)));
    entries
}

// ════════════════════════════════════════════════════════════
// 单元测试（对照真实 content/ 校验映射规则）
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    fn vfs_keys() -> Vec<String> {
        match locate_content_dir() {
            Some(d) => {
                let mut keys: Vec<String> = map_disk_to_vfs(&d).into_iter().map(|(v, _)| v).collect();
                keys.sort();
                keys
            }
            None => Vec::new(),
        }
    }

    #[test]
    fn content_dir_must_exist() {
        assert!(
            locate_content_dir().is_some(),
            "content/ 不存在——请在 ysd-blog/backend/content/ 下创建内容或设置 YSD_CONTENT_DIR 环境变量"
        );
    }

    #[test]
    fn welcome_at_home_root() {
        let keys = vfs_keys();
        assert!(keys.contains(&"/home/ysd/welcome.md".to_string()),
            "顶层文章 welcome.md 应映射到 /home/ysd/welcome.md; got: {keys:?}");
    }

    #[test]
    fn nested_category_is_uppercased_in_vfs() {
        // VFS 路径形如 /home/ysd/Documents/<CAT>/<SUB>/file.md
        let keys = vfs_keys();
        assert!(
            keys.iter().any(|k| k.contains("/Documents/MCU/")),
            "mcu 应转为 MCU; got: {keys:?}"
        );
        assert!(
            keys.iter().any(|k| k.contains("/MCU/STM32/")),
            "stm32 应转为 STM32; got: {keys:?}"
        );
        assert!(
            keys.iter().any(|k| k.contains("/Documents/RTOS/")),
            "rtos 应转为 RTOS; got: {keys:?}"
        );
        assert!(
            keys.iter().any(|k| k.contains("/Documents/Linux/")),
            "linux 应转为 Linux; got: {keys:?}"
        );
    }

    #[test]
    fn projects_under_home_ysd_Projects() {
        let keys = vfs_keys();
        assert!(keys.iter().any(|k| k.starts_with("/home/ysd/Projects/")),
            "projects/ 应在 /home/ysd/Projects/ 下; got: {keys:?}");
    }

    #[test]
    fn friends_under_home_friends() {
        let keys = vfs_keys();
        assert!(keys.iter().any(|k| k.starts_with("/home/friends/alice/")),
            "alice 应在 /home/friends/alice/; got: {keys:?}");
        assert!(keys.iter().any(|k| k.starts_with("/home/friends/bob/")),
            "bob 应在 /home/friends/bob/; got: {keys:?}");
    }

    #[test]
    fn etc_at_root() {
        let keys = vfs_keys();
        assert!(keys.contains(&"/etc/os.json".to_string()),
            "/etc/os.json 应存在; got: {keys:?}");
        assert!(keys.contains(&"/etc/friends.yaml".to_string()),
            "/etc/friends.yaml 应存在; got: {keys:?}");
    }

    #[test]
    fn no_trailing_slash_in_vfs_keys() {
        let keys = vfs_keys();
        for k in &keys {
            assert!(!k.ends_with('/'), "VFS key 不应以 / 结尾: {k}");
        }
    }

    #[test]
    fn dir_children_non_when_content_has_dirs() {
        match locate_content_dir() {
            Some(d) => {
                let dirs = collect_dir_children(&d);
                assert!(!dirs.is_empty(), "content/ 存在但 collect_dir_children 返回空");
                // 根必须有 home 和 etc
                let root = dirs.iter().find(|(path, _)| path == "/");
                // （posts 的顶层根是 /home/ysd，不是 / — 直接查顶层 /home/ysd 子项）
                let home_ysd = dirs.iter().find(|(path, _)| path == "/home/ysd");
                if let Some((_, children)) = home_ysd {
                    // 顶层 at least welcome.md + Documents + Projects
                    assert!(children.contains(&"welcome.md".to_string()),
                        "/home/ysd 子项应含 welcome.md; got: {children:?}");
                }
            }
            None => {
                // 没有 content/ 时跳过（让 test harness 优雅退出）
            }
        }
    }

    #[test]
    fn default_layout_matches_hardcoded_paths() {
        let layout = VfsLayout::default_layout();
        assert_eq!(layout.home_dir, "/home/ysd");
        assert_eq!(layout.documents_dir, "/home/ysd/Documents");
        assert_eq!(layout.projects_dir, "/home/ysd/Projects");
        assert_eq!(layout.friends_dir, "/home/friends");
        assert_eq!(layout.etc_dir, "/etc");
        assert_eq!(layout.uppercase_category("mcu"), "MCU");
        assert_eq!(layout.uppercase_category("rtos"), "RTOS");
        assert_eq!(layout.uppercase_category("linux"), "Linux");
        assert_eq!(layout.uppercase_category("other"), "OTHER");
    }

    #[test]
    fn builder_custom_home_dir() {
        let layout = VfsLayout::builder()
            .home_dir("/home/alice")
            .build();
        assert_eq!(layout.home_dir, "/home/alice");
        assert_eq!(layout.documents_dir, "/home/alice/Documents");
        assert_eq!(layout.projects_dir, "/home/alice/Projects");
    }

    #[test]
    fn builder_category_override() {
        let layout = VfsLayout::builder()
            .category_override("mcu", "Microcontroller")
            .build();
        assert_eq!(layout.uppercase_category("mcu"), "Microcontroller");
        assert_eq!(layout.uppercase_category("rtos"), "RTOS");
    }
}
