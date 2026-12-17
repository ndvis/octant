//! Typed-in displays: what reads, what is refused and why, the web's pending
//! EPSG lookups, recent entries.

use std::sync::Arc;

use super::custom::{Typed, read};
use super::{CustomDisplay, DisplayProjection};
use crate::data::crs::CrsRef;
use crate::i18n::{SettingsKey as K, tr};

fn custom(input: &str, proj4: &str) -> CustomDisplay {
    CustomDisplay {
        input: input.into(),
        proj4: proj4.into(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn epsg_codes_proj_strings_and_wkt_read() {
    let Typed::Ready(eqearth) = read("EPSG:8857") else {
        panic!("EPSG:8857 did not resolve");
    };
    assert_eq!(&*eqearth.input, "EPSG:8857");
    assert!(eqearth.proj4.contains("+proj=eqearth"), "{}", eqearth.proj4);
    let robin = "+proj=robin +lon_0=150 +datum=WGS84 +units=m +no_defs";
    assert_eq!(read(robin), Typed::Ready(custom(robin, robin)));
    let wkt = r#"PROJCS["WGS 84 / Pseudo-Mercator",GEOGCS["WGS 84",DATUM["WGS_1984",SPHEROID["WGS 84",6378137,298.257223563]],PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]],PROJECTION["Mercator_1SP"],PARAMETER["central_meridian",0],PARAMETER["scale_factor",1],PARAMETER["false_easting",0],PARAMETER["false_northing",0],UNIT["metre",1]]"#;
    let Typed::Ready(mercator) = read(wkt) else {
        panic!("the WKT did not resolve");
    };
    assert!(mercator.proj4.contains("+proj=merc"), "{}", mercator.proj4);
}

#[test]
fn bad_input_is_refused_with_its_reason() {
    let unknown = Typed::Rejected(tr(K::ProjectionCustomUnknown).into());
    assert_eq!(read("winkel tripel"), unknown);
    assert_eq!(read("  "), unknown);
    let Typed::Rejected(reason) = read("+proj=nosuchthing") else {
        panic!("an unknown method resolved");
    };
    assert!(!reason.is_empty());
}

#[test]
fn a_pending_epsg_code_is_taken_when_it_arrives() {
    let mut app = crate::app::OctantApp::default();
    let robin = "+proj=robin +lon_0=150";
    // As the web leaves it: the definition on its way, the display unchanged.
    app.projection_input.pending = Some((robin.into(), CrsRef::Proj4(robin.into())));
    app.poll_custom_projection();
    let chosen = DisplayProjection::Custom(custom(robin, robin));
    assert_eq!(app.display_projection, chosen);
    assert_eq!(app.projection_input.pending, None);
    assert_eq!(app.projection_input.recent, [custom(robin, robin)]);
}

#[test]
fn recent_entries_are_latest_first_without_repeats() {
    let mut app = crate::app::OctantApp::default();
    let inputs = ["+proj=robin", "+proj=moll", "+proj=robin"];
    for input in inputs {
        assert_eq!(app.choose_custom_projection(input), Ok(()));
    }
    let recent: Vec<Arc<str>> = app
        .projection_input
        .recent
        .iter()
        .map(|c| Arc::clone(&c.input))
        .collect();
    assert_eq!(recent, [Arc::from("+proj=robin"), Arc::from("+proj=moll")]);
    let refused = app.choose_custom_projection("nonsense");
    assert_eq!(refused, Err(tr(K::ProjectionCustomUnknown).into()));
    assert_eq!(
        app.projection_input.error,
        Some(tr(K::ProjectionCustomUnknown).into())
    );
    assert_eq!(app.display_projection.id(), "+proj=robin");
}
