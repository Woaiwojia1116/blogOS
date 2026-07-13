//! # ysd-wasm / js_bridge
//!
//! WASM 端 Shell 壳 + JS 对象构建 + 编译期存储构造。

use std::cell::RefCell;
use std::collections::HashMap;

use wasm_bindgen::prelude::*;

use ysd_core::output::classify_line;
use ysd_core::shell::Shell;
use ysd_core::vfs::VFS;
use ysd_resource::ResourceRegistry;
use ysd_storage::{infer_mime, MemoryStorage};
use ysd_types::{CommandOutput, EntryMeta};

use crate::event_bridge::JsEventBus;

// 编译期由 build.rs 生成（OUT_DIR/content_data.rs）
// 包含 CONTENT_ENTRIES: &[(&str, &[u8])] + CONTENT_DIRS: &[(&str, &[&str])]
include!(concat!(env!("OUT_DIR"), "/content_data.rs"));

/// WASM 端 Shell 壳。
#[wasm_bindgen]
pub struct WasmShell {
    inner: RefCell<Shell>,
}

#[wasm_bindgen]
impl WasmShell {
    /// 构造新的 WasmShell。
    ///
    /// `on_open_external` 是一个 JS 函数 `(url: string) => void`，
    /// 由 visit 命令派发 `Event::OpenExternal` 事件时调用。
    #[wasm_bindgen(constructor)]
    pub fn new(home: String, on_open_external: js_sys::Function) -> WasmShell {
        let storage = build_storage();
        let vfs = VFS::new(Box::new(storage));
        let resources = ResourceRegistry::new();
        let bus = Box::new(JsEventBus { cb: on_open_external });
        WasmShell {
            inner: RefCell::new(Shell::new(vfs, resources, bus, home)),
        }
    }

    /// 执行命令并返回 `{ output, lines, html, clear, exit }`。
    /// 当命令产出预渲染 HTML（如带头像的友链卡片）时，`html` 字段非空，
    /// 前端应优先用 innerHTML 注入该字段，忽略 `lines`。
    #[wasm_bindgen]
    pub fn run_command(&self, input: String) -> JsValue {
        let mut inner = self.inner.borrow_mut();
        let (output, lines, html, clear, exit) = match inner.run_command(&input) {
            Ok(CommandOutput::Clear) => (String::new(), Vec::new(), String::new(), true, false),
            Ok(CommandOutput::Exit) => (String::new(), Vec::new(), String::new(), false, true),
            Ok(CommandOutput::Html(raw_html)) => (String::new(), Vec::new(), raw_html, false, false),
            Ok(CommandOutput::Text(out)) => {
                let ls: Vec<(String, String)> = if out.is_empty() {
                    Vec::new()
                } else {
                    out.split('\n')
                        .map(|l| (l.to_string(), classify_line(l).css_class().to_string()))
                        .collect()
                };
                (out, ls, String::new(), false, false)
            }
            Err(e) => {
                let msg = format!("Error: {e}");
                (msg.clone(), vec![(msg, "error".to_string())], String::new(), false, false)
            }
        };

        build_result_jsvalue(&output, &lines, &html, clear, exit)
    }

    /// 当前工作目录（getter，对应 shell.cwd）。
    #[wasm_bindgen(getter)]
    pub fn cwd(&self) -> String {
        self.inner.borrow().ctx().cwd().to_string()
    }
}

/// 构造命令执行结果的 JsValue 对象。
///
/// 将 `Reflect::set` 失败从 panic 降级为返回包含错误信息的 fallback 对象，
/// 避免 WASM 端静默崩溃导致前端无任何反馈。
fn build_result_jsvalue(output: &str, lines: &[(String, String)], html: &str, clear: bool, exit: bool) -> JsValue {
    let obj = js_sys::Object::new();

    let set_or_warn = |obj: &js_sys::Object, key: &str, val: &JsValue| {
        if let Err(e) = js_sys::Reflect::set(obj, &JsValue::from_str(key), val) {
            let msg = format!("[ysd-wasm] Reflect::set failed for key '{key}': {e:?}");
            js_sys::eval(&format!("console.error({:?})", msg)).ok();
        }
    };

    set_or_warn(&obj, "output", &JsValue::from_str(output));
    // html 字段：仅当有预渲染 HTML 时非空字符串；前端据此判断是否走 innerHTML 通道。
    set_or_warn(&obj, "html", &JsValue::from_str(html));
    set_or_warn(&obj, "clear", &JsValue::from_bool(clear));
    set_or_warn(&obj, "exit", &JsValue::from_bool(exit));

    let arr = js_sys::Array::new();
    for (text, cls) in lines {
        let line_obj = js_sys::Object::new();
        set_or_warn(&line_obj, "text", &JsValue::from_str(text));
        set_or_warn(&line_obj, "cls", &JsValue::from_str(cls));
        arr.push(&line_obj);
    }
    set_or_warn(&obj, "lines", &arr);

    obj.into()
}

/// 从编译期嵌入数据构造 MemoryStorage。
///
/// !! 注意：本函数不依赖 `ysd_content` crate 的运行时 helper；
///           它只消费 build.rs 生成的静态数组。路径映射的全部
///           权威来自 ysd-content/build.rs。
fn build_storage() -> MemoryStorage {
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    let mut metas: HashMap<String, EntryMeta> = HashMap::new();

    for (vfs_path, bytes) in CONTENT_ENTRIES {
        let owned_bytes: Vec<u8> = (*bytes).to_vec();
        let size = owned_bytes.len() as u64;
        let mime = infer_mime(vfs_path);
        metas.insert(
            vfs_path.to_string(),
            EntryMeta {
                size,
                modified: None,
                mime,
            },
        );
        files.insert(vfs_path.to_string(), owned_bytes);
    }

    let mut dirs: HashMap<String, Vec<String>> = HashMap::new();
    for (dir_path, children) in CONTENT_DIRS {
        dirs.insert(
            dir_path.to_string(),
            children.iter().map(|s| s.to_string()).collect(),
        );
    }

    MemoryStorage::from_maps(files, dirs, metas)
}
