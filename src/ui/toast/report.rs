//! Drains notices reported through [`crate::data::notice::report`] into UI [`Notice`]s.

use super::model::Notice;

/// The reports since the last drain, oldest first.
pub(crate) fn drain_reports() -> Vec<Notice> {
    crate::data::notice::drain_reports()
        .into_iter()
        .map(|report| Notice::new(report.severity, report.title, report.detail))
        .collect()
}
