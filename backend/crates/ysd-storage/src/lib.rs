//! # ysd-storage
//!
//! 存储后端抽象与实现。
//!
//! - `storage.rs`：`Storage` trait + `MemoryStorage` 实现
//! - `lib.rs`：从 content/ 目录加载的入口函数
//!
//! 本 crate 仅含**只读**方法。write / delete 留 Phase 3。

pub mod storage;

pub use storage::{infer_mime, MemoryStorage, Storage};

// ════════════════════════════════════════════════════════════
// content/ 目录加载入口
// ════════════════════════════════════════════════════════════

/// 构造默认的 MemoryStorage，从磁盘 `content/` 目录读取所有文件。
///
/// content/ 目录通过 `YSD_CONTENT_DIR` 环境变量指定，未设置时自动搜索：
/// - `CARGO_MANIFEST_DIR` 向上回溯 1-3 层的 `content/` 目录
/// - 当前工作目录及其上级的 `content/` 目录
///
/// 目录定位委托给 `ysd_content::locate_content_dir()`（单一权威源）。
pub fn default_memory_storage() -> MemoryStorage {
    let content_dir = ysd_content::locate_content_dir()
        .unwrap_or_else(|| panic!(
            "content/ directory not found. Set YSD_CONTENT_DIR or ensure content/ exists."
        ));
    MemoryStorage::from_content_dir(&content_dir)
        .unwrap_or_else(|e| panic!("Failed to load content from {}: {}", content_dir.display(), e))
}

// ════════════════════════════════════════════════════════════
// 测试辅助
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod test_helpers {
    use super::*;

    /// 测试用的 content/ 目录定位（复用 ysd_content::locate_content_dir 权威实现）。
    pub fn test_content_dir() -> std::path::PathBuf {
        ysd_content::locate_content_dir()
            .unwrap_or_else(|| panic!(
                "content/ directory not found for tests. Set YSD_CONTENT_DIR or ensure content/ exists."
            ))
    }

    /// 测试 MemoryStorage 构造
    pub fn test_memory_storage() -> MemoryStorage {
        MemoryStorage::from_content_dir(&test_content_dir()).unwrap_or_else(|e| {
            panic!("Failed to load content for tests: {}. Ensure 'content/' exists relative to crate dir.", e)
        })
    }

}

#[cfg(test)]
pub use test_helpers::*;

// ════════════════════════════════════════════════════════════
// 单元测试
// ════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_storage_has_root() {
        let s = default_memory_storage();
        assert!(s.exists("/"));
    }

    #[test]
    fn default_storage_has_home_ysd() {
        let s = default_memory_storage();
        assert!(s.exists("/home/ysd"));
    }

    #[test]
    fn default_storage_list_root() {
        let s = default_memory_storage();
        let list = s.list_dir("/").unwrap();
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"home"));
        assert!(names.contains(&"etc"));
    }

    #[test]
    fn default_storage_list_home_ysd() {
        let s = default_memory_storage();
        let list = s.list_dir("/home/ysd").unwrap();
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"Documents"));
        assert!(names.contains(&"Projects"));
        assert!(names.contains(&"welcome.md"));
    }

    #[test]
    fn default_storage_read_welcome() {
        let s = default_memory_storage();
        let bytes = s.read("/home/ysd/welcome.md").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("欢迎来到 ysd 的数字实验室"));
    }

    #[test]
    fn default_storage_read_spi_dma() {
        let s = default_memory_storage();
        let bytes = s.read("/home/ysd/Documents/MCU/STM32/spi_dma.md").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("SPI DMA 踩坑记录"));
        assert!(text.contains("W25Q64"));
    }

    #[test]
    fn default_storage_list_friends() {
        let s = default_memory_storage();
        let list = s.list_dir("/home/friends").unwrap();
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"alice"));
        assert!(names.contains(&"bob"));
    }

    #[test]
    fn default_storage_read_alice_card() {
        let s = default_memory_storage();
        let bytes = s.read("/home/friends/alice/card.md").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("Alice's Lab"));
        assert!(text.contains("https://alice.example.com"));
    }

    #[test]
    fn default_storage_read_etc_os() {
        let s = default_memory_storage();
        let bytes = s.read("/etc/os.json").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("Arch Linux"));
    }

    #[test]
    fn default_storage_read_etc_friends() {
        let s = default_memory_storage();
        let bytes = s.read("/etc/friends.yaml").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("alice"));
        assert!(text.contains("bob"));
    }

    #[test]
    fn default_storage_list_stm32_dir() {
        let s = default_memory_storage();
        let list = s.list_dir("/home/ysd/Documents/MCU/STM32").unwrap();
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"spi_dma.md"));
        assert!(names.contains(&"nvic.md"));
    }

    #[test]
    fn default_storage_nonexistent_returns_not_found() {
        let s = default_memory_storage();
        assert!(s.read("/no/such/file.md").is_err());
    }

    #[test]
    fn default_storage_metadata_size_matches_content() {
        let s = default_memory_storage();
        let m = s.metadata("/home/ysd/welcome.md").unwrap();
        // 大小应 > 0（具体值取决于 content/posts/welcome.md 文件内容）
        assert!(m.size > 0);
    }
}
