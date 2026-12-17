//! The projection in share links: where it applies, the view it drops, and
//! typed-in CRSs written and read back.

use super::{pair, parse_share};
use crate::app::actions::AppAction;

#[test]
fn the_projection_applies_before_the_plot_and_the_view() {
    let link = "?src=https://x.org/soil.icechunk&var=ocs&view=0..1,0..1&proj=native\
                &coastlines=on&plot=heatmap";
    let actions = parse_share(link).unwrap_or_default();
    let at = |f: fn(&AppAction) -> bool| actions.iter().position(f);
    let projection = at(|a| matches!(a, AppAction::SetProjection { .. }));
    let plot = at(|a| matches!(a, AppAction::Plot { .. }));
    let view = at(|a| matches!(a, AppAction::SetView { .. }));
    assert!(
        projection.is_some() && projection < plot && plot < view,
        "{actions:?}"
    );
    let set = actions.get(projection.unwrap_or(0));
    assert_eq!(
        set,
        Some(&AppAction::SetProjection {
            projection: "native".into()
        })
    );
    // `proj` is no dimension.
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, AppAction::SetDim { .. }))
    );
}

#[test]
fn a_reprojected_link_leaves_out_its_view() {
    for proj in ["robinson", "EPSG:8857", "orthographic,10,50"] {
        let link = format!("?src=https://x.org/a&var=t&proj={proj}&view=1..2,3..4");
        let actions = parse_share(&link).unwrap_or_default();
        let set = AppAction::SetProjection {
            projection: proj.into(),
        };
        assert!(actions.contains(&set), "{actions:?}");
        let view = actions
            .iter()
            .find(|a| matches!(a, AppAction::SetView { .. }));
        assert_eq!(view, None, "{proj}");
    }
    // A value naming no projection changes nothing, so the view stays.
    let actions = parse_share("?src=https://x.org/a&var=t&proj=winkel&view=1..2,3..4");
    let views = actions
        .unwrap_or_default()
        .into_iter()
        .filter(|a| matches!(a, AppAction::SetView { .. }));
    assert_eq!(views.count(), 1);
}

#[test]
fn a_typed_crs_survives_the_link() {
    let wkt = r#"PROJCS["WGS 84 / Pseudo-Mercator",UNIT["metre",1],AUTHORITY["EPSG","3857"]]"#;
    for typed in [
        "+proj=robin +lon_0=150 +x_0=0",
        wkt,
        "urn:ogc:def:crs:EPSG::3857",
    ] {
        let mut query = String::new();
        pair(&mut query, "src", "https://x.org/a");
        pair(&mut query, "var", "t");
        pair(&mut query, "proj", typed);
        let actions = parse_share(&format!("?{query}")).unwrap_or_default();
        let set = AppAction::SetProjection {
            projection: typed.into(),
        };
        assert!(actions.contains(&set), "{typed}: {actions:?}");
    }
}
