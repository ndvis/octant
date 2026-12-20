//! Typed-in displays: what reads, what is refused and why, the web's pending
//! EPSG lookups, recent entries.

use std::sync::Arc;

use super::custom::{Refusal, Typed, read};
use super::{CustomDisplay, DisplayProjection};
use crate::data::crs::CrsRef;

fn custom(input: &str, proj4: &str) -> CustomDisplay {
    CustomDisplay {
        input: input.into(),
        proj4: proj4.into(),
    }
}

/// EPSG:3857 as WKT1, without its EPSG code.
const MERCATOR: &str = r#"PROJCS["WGS 84 / Pseudo-Mercator",GEOGCS["WGS 84",DATUM["WGS_1984",SPHEROID["WGS 84",6378137,298.257223563]],PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]],PROJECTION["Mercator_1SP"],PARAMETER["central_meridian",0],PARAMETER["scale_factor",1],PARAMETER["false_easting",0],PARAMETER["false_northing",0],UNIT["metre",1]]"#;
/// What `MERCATOR` resolves to.
const MERCATOR_PROJ4: &str = "+proj=merc +lon_0=0 +k=1 +x_0=0 +y_0=0 +units=m +a=6378137 +rf=298.257223563 +towgs84=0,0,0,0,0,0,0";

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn epsg_codes_proj_strings_and_wkt_read() {
    let eqearth = "+proj=eqearth +lon_0=0 +x_0=0 +y_0=0 +datum=WGS84 +units=m +no_defs";
    assert_eq!(
        read("EPSG:8857"),
        Typed::Ready(custom("EPSG:8857", eqearth))
    );
    let robin = "+proj=robin +lon_0=150 +datum=WGS84 +units=m +no_defs";
    assert_eq!(read(robin), Typed::Ready(custom(robin, robin)));
    assert_eq!(
        read(MERCATOR),
        Typed::Ready(custom(MERCATOR, MERCATOR_PROJ4))
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_pasted_wkt_reads_as_itself_when_its_code_is_not_at_hand() {
    let wkt = format!(
        "{},AUTHORITY[\"EPSG\",\"99999\"]]",
        MERCATOR.strip_suffix(']').unwrap_or(MERCATOR)
    );
    assert_eq!(read(&wkt), Typed::Ready(custom(&wkt, MERCATOR_PROJ4)));
}

#[test]
fn bad_input_is_refused_with_its_reason() {
    let unknown = Typed::Rejected(Refusal::Unknown);
    assert_eq!(read("winkel tripel"), unknown);
    assert_eq!(read("  "), unknown);
    let refused = Refusal::Unsupported("Projection not found".into());
    assert_eq!(read("+proj=nosuchthing"), Typed::Rejected(refused));
}

#[test]
fn a_pending_epsg_code_is_taken_when_it_arrives() {
    let mut app = crate::app::OctantApp::default();
    let robin = "+proj=robin +lon_0=150";
    // As the web leaves it: the definition on its way, the display unchanged.
    app.geo.projection_input.pending = Some((robin.into(), CrsRef::Proj4(robin.into())));
    app.geo.poll_custom_projection();
    let chosen = DisplayProjection::Custom(custom(robin, robin));
    assert_eq!(app.geo.display_projection, chosen);
    assert_eq!(app.geo.projection_input.pending, None);
    assert_eq!(app.geo.projection_input.recent, [custom(robin, robin)]);
}

#[test]
fn recent_entries_are_latest_first_without_repeats() {
    let mut app = crate::app::OctantApp::default();
    let inputs = ["+proj=robin", "+proj=moll", "+proj=robin"];
    for input in inputs {
        assert_eq!(app.choose_projection(input), Ok(()));
    }
    let recent: Vec<Arc<str>> = app
        .geo
        .projection_input
        .recent
        .iter()
        .map(|c| Arc::clone(&c.input))
        .collect();
    assert_eq!(recent, [Arc::from("+proj=robin"), Arc::from("+proj=moll")]);
    let refused = app.choose_projection("nonsense");
    assert_eq!(refused, Err(Refusal::Unknown));
    // The panel shows its own refusals; the field keeps the last taken entry.
    assert_eq!(app.geo.projection_input.error, None);
    assert_eq!(app.geo.projection_input.text, "+proj=robin");
    assert_eq!(app.geo.display_projection.id(), "+proj=robin");
}

#[test]
fn recent_entries_keep_the_latest_five() {
    let mut app = crate::app::OctantApp::default();
    let inputs = ["+proj=robin +lon_0=", "+proj=moll +lon_0="]
        .map(|p| (0..3).map(move |i| format!("{p}{i}")));
    for input in inputs.into_iter().flatten() {
        assert_eq!(app.choose_projection(&input), Ok(()));
    }
    let recent: Vec<&str> = app
        .geo
        .projection_input
        .recent
        .iter()
        .map(|c| &*c.input)
        .collect();
    let latest = [
        "+proj=moll +lon_0=2",
        "+proj=moll +lon_0=1",
        "+proj=moll +lon_0=0",
    ];
    assert_eq!(
        recent,
        [
            &latest[..],
            &["+proj=robin +lon_0=2", "+proj=robin +lon_0=1"]
        ]
        .concat()
    );
}

#[test]
fn a_recent_entry_picked_moves_to_the_front_and_fills_the_field() {
    let mut app = crate::app::OctantApp::default();
    for input in ["+proj=robin", "+proj=moll"] {
        assert_eq!(app.choose_projection(input), Ok(()));
    }
    app.pick_projection(DisplayProjection::Custom(custom(
        "+proj=robin",
        "+proj=robin",
    )));
    assert_eq!(app.geo.projection_input.text, "+proj=robin");
    assert!(app.geo.projection_input.open);
    let recent: Vec<&str> = app
        .geo
        .projection_input
        .recent
        .iter()
        .map(|c| &*c.input)
        .collect();
    assert_eq!(recent, ["+proj=robin", "+proj=moll"]);
    app.pick_projection(DisplayProjection::Mollweide);
    assert_eq!(app.geo.display_projection, DisplayProjection::Mollweide);
    assert!(!app.geo.projection_input.open);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_lookup_that_fails_is_reported_and_dropped() {
    let mut app = crate::app::OctantApp::default();
    app.geo.projection_input.pending = Some(("EPSG:99999".into(), CrsRef::Epsg(99999)));
    app.geo.poll_custom_projection();
    let refused = Refusal::Unsupported("EPSG:99999 not found".into());
    assert_eq!(app.geo.projection_input.error, Some(refused));
    assert_eq!(app.geo.projection_input.pending, None);
    assert_eq!(app.geo.display_projection, DisplayProjection::default());
}

#[test]
fn a_preset_name_typed_in_is_the_preset_and_drops_a_pending_lookup() {
    let mut app = crate::app::OctantApp::default();
    let lookup = (Arc::from("EPSG:8857"), crate::data::crs::CrsRef::Epsg(8857));
    app.geo.projection_input.pending = Some(lookup);
    assert_eq!(app.choose_projection(" Robinson "), Ok(()));
    assert_eq!(app.geo.display_projection, DisplayProjection::Robinson);
    assert_eq!(app.geo.projection_input.pending, None);
    assert!(app.geo.projection_input.recent.is_empty());
    assert!(!app.geo.projection_input.open);
}
