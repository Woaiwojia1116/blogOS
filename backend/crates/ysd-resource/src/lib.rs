//! # ysd-resource
//!
//! 资源类型抽象与实现。
//!
//! - `resource_trait`：`Resource` trait + `ResourceView` + `ResourceRegistry`
//! - `markdown`：MarkdownResource（含内嵌 frontmatter 解析 + pulldown-cmark）
//! - `plain`：PlainTextResource（二进制安全文本回退）
//! - `friendcard`：Q5 MarkdownResource::decode 按 `url` 字段分流

pub mod resource_trait;
pub mod markdown;
pub mod plain;

pub use resource_trait::{Resource, ResourceKind, ResourceRegistry, ResourceRegistryBuilder, ResourceView};
pub use markdown::MarkdownResource;
