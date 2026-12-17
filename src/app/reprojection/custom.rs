//! Displays typed in (`plans/PROJECTION_CHOICE_PLAN.md` phase 5): an EPSG code,
//! proj string or WKT read through `crs::parse` and `crs::resolve`, the web's
//! EPSG lookups waited for, the session's recent entries kept for the select.
//! They draw through the CPU-composed mapping (`mapping.rs`), coastlines and
//! graticule included.

use std::sync::Arc;

use super::display::{CustomDisplay, DisplayProjection};
use crate::app::OctantApp;
use crate::data::crs::{self, CrsRef, Resolution};
use crate::i18n::{SettingsKey as K, tr};

/// Typed-in displays the select keeps offering.
const RECENT: usize = 5;

/// The Settings field's state.
#[derive(Default)]
pub struct ProjectionInput {
    pub text: String,
    /// The field is shown with a preset chosen (after picking Custom).
    pub open: bool,
    /// What was typed while its EPSG definition is on its way (the web).
    pub pending: Option<(Arc<str>, CrsRef)>,
    /// Why the last input was not taken.
    pub error: Option<Arc<str>>,
    /// The session's typed-in displays, the latest first.
    pub recent: Vec<CustomDisplay>,
}

/// What a typed CRS gives.
#[derive(Debug, PartialEq)]
pub enum Typed {
    Ready(CustomDisplay),
    Pending(CrsRef),
    Rejected(Arc<str>),
}

/// What `text` gives as a display.
pub fn read(text: &str) -> Typed {
    let input: Arc<str> = text.trim().into();
    match crs::parse(&input) {
        Some(crs) => resolved(input, crs),
        None => Typed::Rejected(tr(K::ProjectionCustomUnknown).into()),
    }
}

fn resolved(input: Arc<str>, crs: CrsRef) -> Typed {
    match crs::resolve(&crs) {
        Resolution::Ready(c) => Typed::Ready(CustomDisplay {
            input,
            proj4: Arc::clone(&c.proj4),
        }),
        Resolution::Pending => Typed::Pending(crs),
        Resolution::Unsupported(reason) => Typed::Rejected(reason),
    }
}

impl OctantApp {
    /// Draws heatmaps in the CRS `text` names (or waits for its EPSG
    /// definition); the reason when it names none `proj4rs` reads.
    pub(crate) fn choose_custom_projection(&mut self, text: &str) -> Result<(), Arc<str>> {
        let input = &mut self.projection_input;
        input.text = text.trim().to_string();
        input.pending = None;
        input.error = None;
        match read(text) {
            Typed::Ready(custom) => self.use_custom(custom),
            Typed::Pending(crs) => input.pending = Some((text.trim().into(), crs)),
            Typed::Rejected(reason) => {
                input.error = Some(Arc::clone(&reason));
                return Err(reason);
            }
        }
        Ok(())
    }

    fn use_custom(&mut self, custom: CustomDisplay) {
        let recent = &mut self.projection_input.recent;
        recent.retain(|c| c.input != custom.input);
        recent.insert(0, custom.clone());
        recent.truncate(RECENT);
        self.display_projection = DisplayProjection::Custom(custom);
    }

    /// Takes a typed EPSG code whose definition arrived (the web).
    pub(crate) fn poll_custom_projection(&mut self) {
        let Some((input, crs)) = self.projection_input.pending.clone() else {
            return;
        };
        match resolved(input, crs) {
            Typed::Pending(_) => {}
            Typed::Ready(custom) => {
                self.projection_input.pending = None;
                self.use_custom(custom);
            }
            Typed::Rejected(reason) => {
                use crate::ui::toast::{Severity, report};
                report(Severity::Warning, tr(K::ProjectionCustomFailed), &*reason);
                self.projection_input.pending = None;
                self.projection_input.error = Some(reason);
            }
        }
    }
}
