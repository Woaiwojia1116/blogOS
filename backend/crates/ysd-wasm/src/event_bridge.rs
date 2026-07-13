//! # ysd-wasm / event_bridge
//!
//! JS 事件总线——把 Rust 内部的 `Event::OpenExternal` 转发到 JS 回调。

use wasm_bindgen::prelude::*;

use ysd_core::event::{Event, EventBus, SubscriptionId};

/// JS 事件总线——把 Rust 内部的 `Event::OpenExternal` 转发到 JS 回调。
pub struct JsEventBus {
    pub(crate) cb: js_sys::Function,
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
