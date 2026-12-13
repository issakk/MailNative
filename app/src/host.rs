//! The engine host: one async runtime, one open profile, and the queue that
//! carries the engine's own events back to the window.
//!
//! The engine reports sync progress, new mail, write-back results and preview
//! arrivals on its own threads. Nothing here interprets those events: any of
//! them means the lists on screen may be stale, so the window reloads what it
//! shows and asks CPUI for a frame.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use cpui::Waker;
use mailx_core::{CoreEvent, EventSink, Events, MailxCore};

/// What the engine told us since the last frame.
#[derive(Default)]
pub struct EventQueue {
    pending: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl EventQueue {
    /// Called on an engine thread, so it only records and wakes.
    fn note_event(&self) {
        self.pending.store(true, Ordering::Release);
        let waker = self.waker.lock().ok().and_then(|slot| slot.clone());
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Remembers how to ask the window for a frame.
    pub fn attach(&self, waker: Waker) {
        if let Ok(mut slot) = self.waker.lock() {
            *slot = Some(waker);
        }
    }

    /// Asks for a frame after work this module started, which the engine does
    /// not report on its own.
    pub fn kick(&self) {
        self.note_event();
    }

    /// Whether something happened since the last call, without clearing it:
    /// a caller that cannot use the news yet must not swallow it.
    pub fn pending(&self) -> bool {
        self.pending.load(Ordering::Acquire)
    }

    /// Takes the flag: true when something happened since the last call.
    pub fn take(&self) -> bool {
        self.pending.swap(false, Ordering::AcqRel)
    }
}

struct UiEvents(std::sync::Arc<EventQueue>);

impl EventSink for UiEvents {
    fn emit(&self, event: &CoreEvent) {
        // Assistant events only happen when the AI surface is used, which this
        // application never does; every other event may change a list.
        if !matches!(event, CoreEvent::Assistant(_)) {
            self.0.note_event();
        }
    }
}

/// The open profile and the runtime its workers run on.
pub struct Host {
    pub core: MailxCore,
    pub handle: tokio::runtime::Handle,
    pub events: std::sync::Arc<EventQueue>,
    /// Kept alive for as long as the engine is: declared last so it is dropped
    /// after the engine has stopped its workers.
    _runtime: tokio::runtime::Runtime,
}

impl Host {
    pub fn open(data_dir: &Path) -> Result<Host, String> {
        std::fs::create_dir_all(data_dir)
            .map_err(|error| format!("无法创建数据目录 {}：{error}", data_dir.display()))?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("mailnative-core")
            .build()
            .map_err(|error| format!("无法启动后台运行时：{error}"))?;
        let handle = runtime.handle().clone();
        let events = std::sync::Arc::new(EventQueue::default());
        let sink: Events = std::sync::Arc::new(UiEvents(events.clone()));
        let core = MailxCore::open(data_dir, crate::secrets::system_store(), handle.clone(), sink)
            .map_err(|error| format!("无法打开邮件库：{error}"))?;
        Ok(Host {
            core,
            handle,
            events,
            _runtime: runtime,
        })
    }
}
