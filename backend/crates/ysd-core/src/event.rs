//! # ysd-core / event
//!
//! EventBus — 同步 trait + 本地实现。
//!
//! Phase 1 同步。Server 异步 WebSocket 推送放在 ysd-server 适配，不污染本 crate。

use ysd_error::BlogError;
use ysd_types::VPath;

/// 事件枚举。
#[derive(Debug, Clone)]
pub enum Event {
    ShellInit       { version: String },
    CommandRun      { cmd: String, args: Vec<String> },
    StorageRead     { path: String },
    StorageList     { path: String },
    CwdChanged      { from: VPath, to: VPath },
    OpenExternal    { url: String },
}

impl std::fmt::Display for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Event::ShellInit       { version }   => write!(f, "ShellInit({version})"),
            Event::CommandRun      { cmd, args }  => write!(f, "CommandRun({cmd}, {args:?})"),
            Event::StorageRead     { path }       => write!(f, "StorageRead({path})"),
            Event::StorageList     { path }       => write!(f, "StorageList({path})"),
            Event::CwdChanged      { from, to }   => write!(f, "CwdChanged({from} → {to})"),
            Event::OpenExternal    { url }        => write!(f, "OpenExternal({url})"),
        }
    }
}

/// EventBus trait。
pub trait EventBus: Send + Sync {
    fn publish(&self, event: Event) -> Result<(), BlogError>;
    fn subscribe(&mut self, handler: Box<dyn Fn(&Event) + Send + Sync + 'static>) -> SubscriptionId;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionId(pub usize);

/// 本地同步实现（CLI/WASM 使用）。
pub struct LocalEventBus {
    handlers: Vec<Box<dyn Fn(&Event) + Send + Sync + 'static>>,
}

impl LocalEventBus {
    pub fn new() -> Self { Self { handlers: Vec::new() } }
}

impl Default for LocalEventBus {
    fn default() -> Self { Self::new() }
}

impl EventBus for LocalEventBus {
    fn publish(&self, event: Event) -> ysd_error::Result<()> {
        for handler in &self.handlers {
            handler(&event);
        }
        Ok(())
    }

    fn subscribe(&mut self, handler: Box<dyn Fn(&Event) + Send + Sync + 'static>) -> SubscriptionId {
        let id = self.handlers.len();
        self.handlers.push(handler);
        SubscriptionId(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_bus_delivers_events() {
        let mut bus = LocalEventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let r2 = received.clone();
        let handler: Box<dyn Fn(&Event) + Send + Sync + 'static> = Box::new(move |e| {
            r2.lock().unwrap().push(format!("{e}"));
        });
        bus.subscribe(handler);

        bus.publish(Event::ShellInit { version: "0.1.0".into() }).unwrap();
        bus.publish(Event::CommandRun { cmd: "ls".into(), args: vec![] }).unwrap();

        let events = received.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert!(events[0].contains("ShellInit"));
        assert!(events[1].contains("CommandRun"));
    }

    #[test]
    fn subscription_returns_incrementing_id() {
        let mut bus = LocalEventBus::new();
        let h0: Box<dyn Fn(&Event) + Send + Sync + 'static> = Box::new(|_| {});
        let h1: Box<dyn Fn(&Event) + Send + Sync + 'static> = Box::new(|_| {});
        let id0 = bus.subscribe(h0);
        let id1 = bus.subscribe(h1);
        assert_ne!(id0, id1);
    }

    #[test]
    fn event_display_formats() {
        let e = Event::CwdChanged { from: "/a".into(), to: "/b".into() };
        assert_eq!(format!("{e}"), "CwdChanged(/a → /b)");
    }
}
