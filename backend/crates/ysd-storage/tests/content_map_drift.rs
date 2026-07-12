//! 集成漂移测试：校验 `ysd-content::map_disk_to_vfs` 与 `ysd-storage::MemoryStorage::from_content_dir`
//! 对同一份 content/ 产生**完全相同**的 VFS key 集合。
//!
//! 任何 path 映射规则变动（新增分类、改大写规则、调整层级）—— 两者必须同步改；该测试会立即
//! catch 不一致，避免 wasm 嵌入数据与 storage.rs 理解的布局出现静默偏差。

use std::collections::BTreeSet;
use std::path::PathBuf;

use ysd_storage::Storage; // 提供 read / exists / list_dir

/// 多候选路径定位 content/（ysd-storage / ysd-content 共用）
fn locate_content_dir() -> Option<PathBuf> {
    if let Ok(env) = std::env::var("YSD_CONTENT_DIR") {
        let p = PathBuf::from(env);
        if p.is_dir() { return Some(p); }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        manifest.join("../../../content"),   // ysd-blog/content (from ysd-storage)
        manifest.join("../../content"),
        manifest.join("../content"),
        PathBuf::from("content"),
        PathBuf::from("../content"),
        PathBuf::from("../../content"),
    ];
    candidates.iter().find(|p| p.is_dir()).cloned()
}

/// 权威 dirs 集合（来自 ysd-content::collect_dir_children）
fn authority_dir_keys(content_dir: &PathBuf) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = ysd_content::collect_dir_children(content_dir)
        .into_iter()
        .map(|(dir_path, _)| dir_path)
        .collect();
    keys
}

/// 权威 files 集合（来自 ysd-content::map_disk_to_vfs）
fn authority_file_keys(content_dir: &PathBuf) -> BTreeSet<String> {
    let mut keys: BTreeSet<String> = ysd_content::map_disk_to_vfs(content_dir)
        .into_iter()
        .map(|(vfs, _)| vfs)
        .collect();
    keys
}

/// 运行时 storage（来自 ysd-storage）理解到的所有 key
fn runtime_keys(content_dir: &PathBuf) -> BTreeSet<String> {
    use ysd_storage::Storage;

    let storage = ysd_storage::MemoryStorage::from_content_dir(content_dir)
        .expect("from_content_dir 应成功");

    // 递归枚举所有存在 key
    let mut keys = BTreeSet::new();
    let mut stack: Vec<String> = Vec::new();

    // 根目录启动
    if storage.exists("/") {
        keys.insert("/".to_string());
        if let Ok(children) = storage.list_dir("/") {
            for e in children {
                stack.push(e.path);
            }
        }
    }

    while let Some(path) = stack.pop() {
        if keys.contains(&path) { continue; }
        keys.insert(path.clone());

        match storage.list_dir(&path) {
            Ok(children) => {
                for e in children {
                    stack.push(e.path);
                }
            }
            Err(_) => {
                // 叶子文件（不存在 list_dir）
            }
        }
    }

    // 把 metadata 注册到的文件 / 目录也加入
    // （list_dir 只列直接子节点，已覆盖；但顶层文件如 welcome.md 需 list_dir("/home/ysd") 才能拿到）
    // 上面 BFS 已自动覆盖
    keys
}

/// 返回 storage 中所有已注册的 dirs key 集合
fn runtime_dir_keys(content_dir: &PathBuf) -> BTreeSet<String> {
    use ysd_storage::Storage;

    let storage = ysd_storage::MemoryStorage::from_content_dir(content_dir)
        .expect("from_content_dir 应成功");

    let mut keys = BTreeSet::new();
    let mut stack: Vec<String> = Vec::new();
    if storage.exists("/") {
        keys.insert("/".to_string());
        if let Ok(children) = storage.list_dir("/") {
            for e in children {
                stack.push(e.path);
            }
        }
    }
    while let Some(path) = stack.pop() {
        if keys.contains(&path) { continue; }
        // 只有 dirs 表里有 /path 才视为目录 key（文件叶子被排除）
        match storage.list_dir(&path) {
            Ok(children) => {
                keys.insert(path.clone());
                for e in children {
                    stack.push(e.path);
                }
            }
            Err(_) => {
                // 叶子文件，不入 dir_keys
            }
        }
    }
    keys
}

#[test]
fn ysd_content_map_matches_storage_from_content_dir() {
    let content_dir = locate_content_dir()
        .expect("content/ 不存在——请在 ysd-blog/backend/content/ 下创建或设置 YSD_CONTENT_DIR");

    let authority_files = authority_file_keys(&content_dir);
    let runtime_files: BTreeSet<String> = runtime_keys(&content_dir).into_iter()
        .filter(|k| k.ends_with(".md") || k.ends_with(".json") || k.ends_with(".yaml"))
        .collect();

    let only_in_authority = authority_files.difference(&runtime_files).cloned().collect::<Vec<_>>();
    let only_in_runtime = runtime_files.difference(&authority_files).cloned().collect::<Vec<_>>();

    assert!(
        only_in_authority.is_empty(),
        "ysd-content 产出但 storage 未识别的 file: {only_in_authority:?}"
    );
    assert!(
        only_in_runtime.is_empty(),
        "storage 识别但 ysd-content 未产出的 file: {only_in_runtime:?}"
    );

    // 目录 key 对齐校验（更严格）
    let authority_dirs = authority_dir_keys(&content_dir);
    let runtime_dirs = runtime_dir_keys(&content_dir);

    let dirs_only_in_authority = authority_dirs.difference(&runtime_dirs).cloned().collect::<Vec<_>>();
    let dirs_only_in_runtime = runtime_dirs.difference(&authority_dirs).cloned().collect::<Vec<_>>();

    assert!(
        dirs_only_in_authority.is_empty(),
        "ysd-content 产出但 storage 未识别的 dir: {dirs_only_in_authority:?}"
    );
    assert!(
        dirs_only_in_runtime.is_empty(),
        "storage 识别但 ysd-content 未产出的 dir: {dirs_only_in_runtime:?}"
    );
}

#[test]
 fn ysd_content_registered_files_readable_by_runtime() {
    let content_dir = match locate_content_dir() {
        Some(d) => d,
        None => return,  // 无 content/ 时跳过
    };

    let storage = ysd_storage::MemoryStorage::from_content_dir(&content_dir).unwrap();

    // 权威 map 列出的每个 vfs 文件必须能从 storage 读出字节（大小一致）
    let entries = ysd_content::map_disk_to_vfs(&content_dir);
    for (vfs_path, abs_disk) in &entries {
        let expected = std::fs::read(abs_disk)
            .unwrap_or_else(|e| panic!("读取磁盘 {:?} 失败: {e}", abs_disk));

        let runtime_bytes = storage.read(vfs_path).unwrap_or_else(|e| {
            panic!("storage.read({vfs_path:?}) 失败: {e}\n authority 认为其存在但 runtime 不识别")
        });

        assert_eq!(
            runtime_bytes.len(),
            expected.len(),
            "{vfs_path}: runtime size {} != disk file size {}",
            runtime_bytes.len(),
            expected.len()
        );

        // 前 128 字节 header 完全一致（内容一致性弱校验）
        let n = expected.len().min(128);
        assert_eq!(
            &runtime_bytes[..n],
            &expected[..n],
            "{vfs_path}: runtime 与磁盘内容不一致"
        );
    }
}
