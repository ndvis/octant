//! Data-layer notices (warnings/errors reported from backends and background
//! workers without depending on `egui` or `ui::toast`).
//!
//! `octant::ui::toast::drain_reports` drains this queue every frame alongside
//! UI-originated notices; browser data workers drain it via `worker::host::report`.

use std::sync::Mutex;

/// Severity of a data-layer notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Severity {
    Info,
    Success,
    Warning,
    Error,
}

impl Severity {
    /// Writes the notice to the log (stderr, or the browser console).
    pub fn log(self, title: &str, detail: &str) {
        let sep = if detail.is_empty() { "" } else { ": " };
        match self {
            Self::Info | Self::Success => log::info!("{title}{sep}{detail}"),
            Self::Warning => log::warn!("{title}{sep}{detail}"),
            Self::Error => log::error!("{title}{sep}{detail}"),
        }
    }
}

/// Queued notice awaiting UI display or worker forwarding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeReport {
    pub severity: Severity,
    pub title: String,
    pub detail: String,
}

const MAX_PENDING: usize = 32;

static PENDING: Mutex<Vec<NoticeReport>> = Mutex::new(Vec::new());

/// Queues a user-facing notice from data backends or workers (and logs it).
pub fn report(severity: Severity, title: &str, detail: impl Into<String>) {
    let detail = detail.into();
    severity.log(title, &detail);
    let mut pending = PENDING.lock().unwrap_or_else(|p| p.into_inner());
    if pending.len() >= MAX_PENDING {
        pending.remove(0);
    }
    pending.push(NoticeReport {
        severity,
        title: title.to_string(),
        detail,
    });
}

/// Drains all queued data-layer notices, oldest first.
pub fn drain_reports() -> Vec<NoticeReport> {
    let mut pending = PENDING.lock().unwrap_or_else(|p| p.into_inner());
    std::mem::take(&mut *pending)
}
