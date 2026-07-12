//! # ysd-wasm
//!
//! ysd-core::Shell 的浏览器壳——通过 wasm-bindgen 把完整 blog 引擎暴露给 JS。
//!
//! 对外 API（与 frontend/js/terminal.js 的 MockShell / WasmShell 双后端契约对齐）：
//! ```text
//! new WasmShell(home: string, on_open_external: (url) => void)
//! shell.run_command(input: string) -> { output: string, lines: [{text,cls}], clear: boolean, exit: boolean }
//! shell.cwd -> string   (getter)
//! ```

use std::cell::RefCell;
use std::collections::HashMap;

use wasm_bindgen::prelude::*;

use ysd_core::event::{Event, EventBus, SubscriptionId};
use ysd_core::shell::Shell;
use ysd_core::vfs::VFS;
use ysd_resource::ResourceRegistry;
use ysd_storage::{infer_mime, MemoryStorage};
use ysd_types::EntryMeta;

// 编译期由 build.rs 生成（OUT_DIR/content_data.rs）
// 包含 CONTENT_ENTRIES: &[(&str, &[u8])] + CONTENT_DIRS: &[(&str, &[&str])]
include!(concat!(env!("OUT_DIR"), "/content_data.rs"));

/// WASM 模块初始化入口——安装 panic hook，确保 Rust panic 输出到浏览器控制台。
///
/// 必须在任何 WASM 导出函数被调用前执行，否则 panic 会静默失败。
#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}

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

    /// 执行命令并返回 `{ output, lines, clear, exit }`。
    ///
    /// 所有 `.unwrap()` 已替换为安全错误处理：`Reflect::set` 失败时
    /// 返回包含错误信息的 fallback 对象，而非触发 WASM panic。
    #[wasm_bindgen]
    pub fn run_command(&self, input: String) -> JsValue {
        let mut inner = self.inner.borrow_mut();
        let (output, lines, clear, exit) = match inner.run_command(&input) {
            Ok(out) if out == "__CLEAR__" => (String::new(), Vec::new(), true, false),
            Ok(out) if out == "__EXIT__" => (String::new(), Vec::new(), false, true),
            Ok(out) => {
                let ls: Vec<(String, String)> = out
                    .split('\n')
                    .map(|l| (l.to_string(), classify_line(l).to_string()))
                    .collect();
                (out, ls, false, false)
            }
            Err(e) => {
                let msg = format!("Error: {e}");
                (msg.clone(), vec![(msg, "error".to_string())], false, false)
            }
        };

        build_result_jsvalue(&output, &lines, clear, exit)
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
fn build_result_jsvalue(output: &str, lines: &[(String, String)], clear: bool, exit: bool) -> JsValue {
    let obj = js_sys::Object::new();

    let set_or_warn = |obj: &js_sys::Object, key: &str, val: &JsValue| {
        if let Err(e) = js_sys::Reflect::set(obj, &JsValue::from_str(key), val) {
            let msg = format!("[ysd-wasm] Reflect::set failed for key '{key}': {e:?}");
            js_sys::eval(&format!("console.error({:?})", msg)).ok();
        }
    };

    set_or_warn(&obj, "output", &JsValue::from_str(output));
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

/// 基于 Shell 输出格式对行做语义分类。
///
/// 分类规则与 Rust Shell 的输出格式强绑定：
/// - `Error: ...` → error
/// - `<cmd>: <error msg>` → error（命令错误格式）
/// - `🌸` / `📄` 开头 → success
/// - `⚠` 开头 → warning
fn classify_line(line: &str) -> &'static str {
    if line.starts_with("Error:") {
        return "error";
    }
    if line.starts_with('\u{1F338}') || line.starts_with('\u{1F4C4}') {
        return "success";
    }
    if line.starts_with('\u{26A0}') {
        return "warning";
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
                return "error";
            }
        }
    }
    ""
}

/// JS 事件总线——把 Rust 内部的 `Event::OpenExternal` 转发到 JS 回调。
struct JsEventBus {
    cb: js_sys::Function,
}

impl EventBus for JsEventBus {
    fn publish(&self, event: Event) -> ysd_error::Result<()> {
        if let Event::OpenExternal { url } = event {
            let this = JsValue::NULL;
            let url_js = JsValue::from_str(&url);
            self.cb
                .call1(&this, &url_js)
                .map_err(|e| ysd_error::BlogError::Io(format!("js callback error: {e:?}")))?;
        }
        Ok(())
    }

    fn subscribe(
        &mut self,
        _handler: Box<dyn Fn(&Event) + Send + Sync + 'static>,
    ) -> SubscriptionId {
        SubscriptionId(0)
    }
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
