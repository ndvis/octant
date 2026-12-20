//! Displays typed in: an EPSG code, proj string or WKT read through
//! `crs::parse` and `crs::resolve`, the web's EPSG lookups waited for, the
//! session's recent entries kept for the select. They draw through the
//! CPU-composed mapping (`mapping.rs`), coastlines and graticule included.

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
    pub error: Option<Refusal>,
    /// The session's typed-in displays, the latest first.
    pub recent: Vec<CustomDisplay>,
}

/// Why a typed CRS was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Not an EPSG code, proj string or WKT.
    Unknown,
    /// A CRS the projection library refused, with its (English) reason.
    Unsupported(Arc<str>),
}

impl Refusal {
    /// The translated message.
    pub fn headline(&self) -> &'static str {
        match self {
            Self::Unknown => tr(K::ProjectionCustomUnknown),
            Self::Unsupported(_) => tr(K::ProjectionCustomFailed),
        }
    }

    /// The library's own reason, shown under the message.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::Unknown => None,
            Self::Unsupported(reason) => Some(reason),
        }
    }
}

/// What a typed CRS gives.
#[derive(Debug, PartialEq)]
pub(super) enum Typed {
    Ready(CustomDisplay),
    Pending(CrsRef),
    Rejected(Refusal),
}

/// What `text` gives as a display.
pub(super) fn read(text: &str) -> Typed {
    let Some(crs) = crs::parse(text) else {
        return Typed::Rejected(Refusal::Unknown);
    };
    let by_code = matches!(crs, CrsRef::Epsg(_)) && crs::is_wkt(text);
    let typed = resolved(text.into(), crs);
    // A pasted WKT whose EPSG code is not at hand (offline, missing from the
    // table, still on its way) reads as itself.
    if by_code && !matches!(typed, Typed::Ready(_)) {
        let own = resolved(text.into(), CrsRef::Wkt(text.into()));
        if matches!(own, Typed::Ready(_)) {
            return own;
        }
    }
    typed
}

fn resolved(input: Arc<str>, crs: CrsRef) -> Typed {
    match crs::resolve(&crs) {
        Resolution::Ready(c) => Typed::Ready(CustomDisplay {
            input,
            proj4: Arc::clone(&c.proj4),
        }),
        Resolution::Pending => Typed::Pending(crs),
        Resolution::Unsupported(reason) => Typed::Rejected(Refusal::Unsupported(reason)),
    }
}

impl OctantApp {
    /// Draws heatmaps in the preset `text` names (`DisplayProjection::from_id`)
    /// or the CRS it names (or waits for its EPSG definition); the refusal when
    /// it names neither. Typed, linked and spoken choices all come here; a
    /// taken one fills the field, a refused one leaves it (the panel shows its
    /// own refusals).
    pub(crate) fn choose_projection(&mut self, text: &str) -> Result<(), Refusal> {
        let text = text.trim();
        if let Some(centre) = super::ortho::centre_of(text) {
            // Centred first, so the pick (which closes the field) keeps it.
            self.choose_orthographic(Some(centre));
            self.pick_projection(DisplayProjection::Orthographic);
            return Ok(());
        }
        if let Some(preset) = DisplayProjection::from_id(text) {
            self.pick_projection(preset);
            return Ok(());
        }
        // A lookup still on its way must not replace this choice when it lands.
        let pending = match read(text) {
            Typed::Ready(custom) => {
                self.geo.use_custom(custom);
                None
            }
            Typed::Pending(crs) => Some((text.into(), crs)),
            Typed::Rejected(refusal) => return Err(refusal),
        };
        let input = &mut self.geo.projection_input;
        // A lookup started by a link or voice shows its wait in the field.
        input.open |= pending.is_some();
        input.pending = pending;
        input.error = None;
        input.text = text.to_string();
        Ok(())
    }

    /// Draws heatmaps in `display`, picked from the select: the field shows a
    /// typed-in one's text, and closes for a preset.
    pub(crate) fn pick_projection(&mut self, display: DisplayProjection) {
        let input = &mut self.geo.projection_input;
        input.pending = None;
        input.error = None;
        match display {
            DisplayProjection::Custom(custom) => {
                input.open = true;
                input.text = custom.input.to_string();
                self.geo.use_custom(custom);
            }
            DisplayProjection::Orthographic => {
                input.open = false;
                self.choose_orthographic(None);
            }
            preset => {
                input.open = false;
                self.geo.display_projection = preset;
            }
        }
    }
}

impl crate::app::state::GeoDisplay {
    /// Takes a typed EPSG code whose definition arrived (the web).
    pub(crate) fn poll_custom_projection(&mut self) {
        let Some((text, crs)) = self.projection_input.pending.take() else {
            return;
        };
        match resolved(Arc::clone(&text), crs) {
            Typed::Ready(custom) => self.use_custom(custom),
            Typed::Pending(crs) => self.projection_input.pending = Some((text, crs)),
            Typed::Rejected(refusal) => {
                use crate::data::notice::{Severity, report};
                report(
                    Severity::Warning,
                    refusal.headline(),
                    refusal.detail().unwrap_or(""),
                );
                self.projection_input.error = Some(refusal);
            }
        }
    }

    fn use_custom(&mut self, custom: CustomDisplay) {
        let recent = &mut self.projection_input.recent;
        recent.retain(|c| c.input != custom.input);
        recent.insert(0, custom.clone());
        recent.truncate(RECENT);
        self.display_projection = DisplayProjection::Custom(custom);
    }
}
