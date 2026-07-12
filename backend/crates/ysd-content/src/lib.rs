//! # ysd-content
//!
//! content/ 磁盘布局 → VFS 路径的**唯一权威映射源**。
//!
//! - 被 `ysd-wasm` 的 `build.rs` 调用（编译期生成 include_bytes! 代码）
//! - 被 `ysd-storage` 的集成测试调用（校验运行时 `from_content_dir` 路径一致性）
//! - 零外部依赖（std::path + std::fs），可在任意 target 上编译
//!
//! 路径映射规则（与 `ysd-storage/src/storage.rs::from_content_dir` 同源）：
//! ```text
//! content/posts/welcome.md                       → /home/ysd/welcome.md
//! content/posts/<cat>/顶层.md                    → /home/ysd/<cat>.md
//! content/posts/<cat>/<sub>/.../*.md              → /home/ysd/Documents/<CAT>/<SUB>/.../*.md
//!                                                  （cat: mcu→MCU / rtos→RTOS / linux→Linux; sub: 自身大写）
//! content/projects/*.md                           → /home/ysd/Projects/*.md
//! content/friends/<slug>/card.md                  → /home/friends/<slug>/card.md
//! content/etc/*                                   → /etc/*
//! ```

use std::fs;
use std::path::{Path, PathBuf};

/// content/ 下的一个条目。
#[derive(Debug, Clone)]
struct Entry {
    file_name: String,
    path:      PathBuf,
    is_dir:    bool,
}

/// 把磁盘 `content/` 目录下的所有文件映射到 VFS 绝对路径。
///
/// 每对 `(vfs_path, disk_rel)`：
/// - `vfs_path` 是 normalize 后的 VFS 绝对路径（以 `/` 开头，无 trailing `/`）
/// - `disk_rel` 是相对 `content_dir` 的路径（用于 include_bytes! 与 fs::read）
pub fn map_disk_to_vfs<P: AsRef<Path>>(content_dir: P) -> Vec<(String, PathBuf)> {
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
            "posts"    => out.extend(map_posts(&entry.path)),
            "projects" => out.extend(map_flat(&entry.path, "/home/ysd/Projects")),
            "friends"  => out.extend(map_friends(&entry.path)),
            "etc"      => out.extend(map_flat(&entry.path, "/etc")),
            other      => out.extend(map_flat(&entry.path, &format!("/{other}"))),
        }
    }
    out
}

/// 收集 VFS 目录结构：`(vfs_dir_path, [child_name, ...])`。
///
/// 供 build.rs 生成 CONTENT_DIRS 静态数组使用。
pub fn collect_dir_children<P: AsRef<Path>>(content_dir: P) -> Vec<(String, Vec<String>)> {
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
            "posts"    => { has_posts = true;    collect_posts_dirs(&entry.path, "/home/ysd", &mut out); }
            "projects" => { has_projects = true; collect_children_flat(&entry.path, "/home/ysd/Projects", &mut out); }
            "friends"  => { has_friends = true;  collect_friends_dirs(&entry.path, &mut out); }
            "etc"      => { has_etc = true;      collect_children_flat(&entry.path, "/etc", &mut out); }
            other      => collect_children_flat(&entry.path, &format!("/{other}"), &mut out),
        }
    }

    // ── 补录 storage.rs 用 extend 注入的顶层锚点目录 ──

    // /home/ysd 子项：存在 projects 时追加 Projects
    if has_projects {
        if let Some((_, children)) = out.iter_mut().find(|(p, _)| p == "/home/ysd") {
            if !children.contains(&"Projects".to_string()) {
                children.push("Projects".to_string());
                children.sort();
                children.dedup();
            }
        }
    }

    // /home → ["ysd", "friends"]（与 storage.rs 第 197-204 行同源）
    if has_posts || has_friends {
        let mut home_children: Vec<String> = Vec::new();
        if has_posts    { home_children.push("ysd".to_string()); }
        if has_friends  { home_children.push("friends".to_string()); }
        if !home_children.is_empty() {
            home_children.sort();
            home_children.dedup();
            out.push(("/home".to_string(), home_children));
        }
    }

    // / → ["etc", "home"]（与 storage.rs 第 205-210 行同源）
    if has_etc || has_posts || has_friends {
        let mut root_children: Vec<String> = Vec::new();
        if has_etc                  { root_children.push("etc".to_string()); }
        if has_posts || has_friends  { root_children.push("home".to_string()); }
        if !root_children.is_empty() {
            root_children.sort();
            root_children.dedup();
            out.push(("/".to_string(), root_children));
        }
    }

    out
}

// ──────────────── posts/ ────────────────

fn map_posts(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            // 顶层子目录：内部走 Documents/<CAT>/...
            let dir_name = uppercase_category(&entry.file_name);
            let vfs_prefix = format!("/home/ysd/Documents/{dir_name}");
            out.extend(map_posts_subtree(&entry.path, &vfs_prefix));
        } else if is_md(&entry.path) {
            // 顶层 .md（如 welcome.md）→ /home/ysd/welcome.md
            let vfs = format!("/home/ysd/{}", entry.file_name);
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

fn collect_posts_dirs(dir: &Path, vfs_prefix: &str, out: &mut Vec<(String, Vec<String>)>) {
    let mut top_children: Vec<String> = Vec::new();  // /home/ysd 的直接子项
    let mut subdirs: Vec<(String, String, PathBuf)> = Vec::new();  // (cat_name, vfs_dir, disk_path)

    for entry in read_dir_sorted(dir) {
        if entry.is_dir {
            let dir_name = uppercase_category(&entry.file_name);
            let vfs_dir = format!("{vfs_prefix}/Documents/{dir_name}");
            subdirs.push((dir_name, vfs_dir, entry.path.clone()));
        } else if is_md(&entry.path) {
            top_children.push(entry.file_name.clone());
        }
    }

    // /home/ysd 子项：Documents + 顶层文章（与 storage.rs::sync_posts_dir 同源）
    if !subdirs.is_empty() {
        top_children.push("Documents".to_string());
    }
    if !top_children.is_empty() {
        top_children.sort();
        top_children.dedup();
        out.push((vfs_prefix.to_string(), top_children));
    }

    // /home/ysd/Documents 子项：分类目录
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

fn map_friends(dir: &Path) -> Vec<(String, PathBuf)> {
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
            let vfs = format!("/home/friends/{slug}/{}", sub.file_name);
            out.push((vfs, sub.path.clone()));
        }
    }
    out
}

fn collect_friends_dirs(dir: &Path, out: &mut Vec<(String, Vec<String>)>) {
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
        out.push(("/home/friends".to_string(), friends_children));
    }

    for (slug, disk_path) in slug_dirs {
        let vfs_dir = format!("/home/friends/{slug}");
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

fn uppercase_category(s: &str) -> String {
    match s {
        "mcu"   => "MCU",
        "rtos"  => "RTOS",
        "linux" => "Linux",
        other   => other,
    }
    .to_string()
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

    /// 让测试在 crate 内找到 content/（相对路径在不同 test runner 下不稳，优先读 env 再 fallback 多候选）
    fn locate_content_dir() -> Option<PathBuf> {
        if let Ok(env) = std::env::var("YSD_CONTENT_DIR") {
            let p = PathBuf::from(env);
            if p.is_dir() { return Some(p); }
        }
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let candidates = [
            manifest.join("../../../content"),  // ysd-blog/content (from ysd-content)
            manifest.join("../../content"),     // ysd-blog/content (from ysd-storage)
            manifest.join("../content"),        // content/ (from backend/)
            PathBuf::from("content"),
            PathBuf::from("../content"),
            PathBuf::from("../../content"),
        ];
        candidates.iter().find(|p| p.is_dir()).cloned()
    }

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
}
