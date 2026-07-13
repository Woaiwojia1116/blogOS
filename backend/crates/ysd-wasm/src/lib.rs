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
//!
//! 模块拆分：
//! - `js_bridge`：WasmShell + JS 对象构建 + 编译期存储构造
//! - `event_bridge`：JsEventBus（Rust Event → JS 回调）

pub mod event_bridge;
pub mod js_bridge;

use wasm_bindgen::prelude::*;

/// WASM 模块初始化入口——安装 panic hook，确保 Rust panic 输出到浏览器控制台。
///
/// 必须在任何 WASM 导出函数被调用前执行，否则 panic 会静默失败。
#[wasm_bindgen(start)]
pub fn init() {
    console_error_panic_hook::set_once();
}
