//! # ysd-core
//!
//! 核心引擎：VFS + Shell + EventBus。
//!
//! 模块 vfs 和 shell 使用 feature gate，默认同时启用。
//! ysd-cli / ysd-server / ysd-wasm 通过本 crate 组合得到完整 blog 引擎。

#[cfg(feature = "vfs")]
pub mod vfs;

#[cfg(feature = "shell")]
pub mod commands;

#[cfg(feature = "shell")]
pub mod shell;

#[cfg(feature = "event")]
pub mod event;

pub mod args;
pub mod output;
