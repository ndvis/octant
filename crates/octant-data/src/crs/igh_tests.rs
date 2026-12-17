use std::collections::HashMap;

use super::igh::Igh;
use super::{CrsRef, Resolution, discover, resolve};

const SOILGRIDS: &str = "+proj=igh +lon_0=0 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs";

/// `(lon, lat, x, y)` from PROJ 9.8.1 (pyproj) for `SOILGRIDS`: every lobe, both
/// sides of the cuts at -40° (north) and 80° (south), both sides of the seam at
/// 40°44'11.8", and near the poles.
const PROJ_FORWARD: [(f64, f64, f64, f64); 18] = [
    (0.0, 0.0, 0.0, 0.0),
    (-100.0, 10.0, -11131949.079327356, 1113194.9079327357),
    (30.0, 50.0, 3339584.723798207, 5536683.82457167),
    (-150.0, -60.0, -17162554.5964084, -6539970.861689825),
    (150.0, -20.0, 16630789.751539141, -2226389.8158654715),
    (-60.0, -30.0, -6679169.447596414, -3339584.723798207),
    (20.0, -50.0, 2226389.8158654715, -5536683.82457167),
    (100.0, 80.0, 5626204.430834135, 8190697.910137991),
    (-39.9, 45.0, -2306255.6367346914, 5003456.779905257),
    (-40.1, 45.0, -6293811.202418622, 5003456.779905257),
    (-40.1, 10.0, -4565214.053411599, 1113194.9079327357),
    (80.1, -10.0, 9017993.685142541, -1113194.9079327357),
    (-179.9, -89.5, -17900385.343874272, -8674220.354120906),
    (179.9, 89.5, 4012001.6012293696, 8674220.354120906),
    (10.0, 40.73, 1652442.563889906, 4534042.860010033),
    (10.0, 40.74, 1652664.4814254479, 4535156.051432796),
    (-120.0, -40.8, -14439184.705495311, -4541833.968407968),
    (45.0, -85.0, 2744652.8394669825, -8488190.720617821),
];

fn soilgrids() -> Igh {
    Igh::from_proj4(SOILGRIDS).unwrap_or_else(|| panic!("{SOILGRIDS} not read"))
}

#[test]
fn forward_matches_proj() {
    let igh = soilgrids();
    for (lon, lat, x, y) in PROJ_FORWARD {
        let got = igh.forward(lon, lat);
        let Some((gx, gy)) = got else {
            panic!("({lon}, {lat}) → None, PROJ ({x}, {y})");
        };
        assert!(
            (gx - x).abs() < 1e-4 && (gy - y).abs() < 1e-4,
            "({lon}, {lat}) → ({gx}, {gy}), PROJ ({x}, {y})"
        );
    }
}

#[test]
fn inverse_matches_proj_and_rejects_the_interruptions() {
    let igh = soilgrids();
    let close = |got: Option<(f64, f64)>, lon: f64, lat: f64| {
        got.is_some_and(|(a, b)| (a - lon).abs() < 1e-9 && (b - lat).abs() < 1e-9)
    };
    let got = igh.inverse(-8.0e6, -6.0e6);
    assert!(close(got, -78.5185674343803, -54.50531852557785), "{got:?}");
    let got = igh.inverse(5.0e6, 2.0e6);
    assert!(close(got, 45.6803691504761, 17.966305682390427), "{got:?}");
    // In the North Atlantic cut, and above the pole: PROJ answers inf.
    assert_eq!(igh.inverse(-4447802.0, 7.0e6), None);
    assert_eq!(igh.inverse(0.0, 1.1e7), None);
    assert_eq!(igh.inverse(f64::NAN, 0.0), None);
}

#[test]
fn round_trips_over_the_globe() {
    let igh = soilgrids();
    for lat in (-89..=89).step_by(4) {
        for lon in (-179..=179).step_by(7) {
            let (lon, lat) = (f64::from(lon), f64::from(lat));
            let (x, y) = igh
                .forward(lon, lat)
                .unwrap_or_else(|| panic!("{lon} {lat}"));
            let back = igh.inverse(x, y);
            let ok = back.is_some_and(|(a, b)| (a - lon).abs() < 1e-7 && (b - lat).abs() < 1e-7);
            assert!(ok, "({lon}, {lat}) → ({x}, {y}) → {back:?}");
        }
    }
}

#[test]
fn reads_proj_strings() {
    // As proj4wkt writes it from the SoilGrids WKT.
    let from_wkt = "+proj=igh +lon_0=0 +x_0=0 +y_0=0 +units=m +a=6378137 +rf=298.257223563";
    assert_eq!(Igh::from_proj4(from_wkt), Some(soilgrids()));
    let shifted = Igh::from_proj4("+proj=igh +lon_0=10 +x_0=500 +y_0=-20 +R=1000")
        .unwrap_or_else(|| panic!("not read"));
    let got = shifted.forward(10.0, 0.0);
    let at_origin = got.is_some_and(|(x, y)| (x - 500.0).abs() < 1e-9 && (y + 20.0).abs() < 1e-9);
    assert!(at_origin, "{got:?}");
    assert_eq!(Igh::from_proj4("+proj=moll +lon_0=0"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +units=us-ft"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +ellps=intl"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +lon_0=east"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +lon_0=NaN"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +x_0=inf"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +to_meter=0.3048006096"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +k_0=0.9996"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +k=0.9996"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +towgs84=10,0,0"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +datum=NAD27"), None);
    assert_eq!(Igh::from_proj4("+proj=igh +pm=paris"), None);
    assert_eq!(
        Igh::from_proj4("+proj=igh +datum=WGS84 +towgs84=0,0,0,0,0,0,0 +units=m +no_defs"),
        Some(soilgrids())
    );
}

#[test]
fn rejects_non_finite_inputs_and_is_continuous_at_seam() {
    let igh = soilgrids();
    assert_eq!(igh.forward(0.0, f64::NAN), None);
    assert_eq!(igh.forward(f64::NAN, 0.0), None);
    assert_eq!(igh.forward(0.0, f64::INFINITY), None);
    assert_eq!(igh.inverse(0.0, f64::INFINITY), None);
    // Sinusoidal and Mollweide lobes meet continuously at 40°44'11.8" (validates DY0).
    let seam_deg = 40.0 + 44.0 / 60.0 + 11.8 / 3600.0;
    let (x_lo, y_lo) = igh
        .forward(30.0, seam_deg - 1e-11)
        .unwrap_or_else(|| panic!("below seam"));
    let (x_hi, y_hi) = igh
        .forward(30.0, seam_deg + 1e-11)
        .unwrap_or_else(|| panic!("above seam"));
    assert!((x_lo - x_hi).abs() < 1e-4 && (y_lo - y_hi).abs() < 1e-4);
}

/// `spatial_ref`'s `crs_wkt` in the SoilGrids Icechunk store: no EPSG code.
const SOILGRIDS_WKT: &str = concat!(
    r#"PROJCRS["unknown",BASEGEOGCRS["unknown",DATUM["Unknown based on WGS 84 ellipsoid","#,
    r#"ELLIPSOID["WGS 84",6378137,298.257223563,LENGTHUNIT["metre",1],ID["EPSG",7030]]],"#,
    r#"PRIMEM["Greenwich",0,ANGLEUNIT["degree",0.0174532925199433],ID["EPSG",8901]]],"#,
    r#"CONVERSION["unknown",METHOD["Interrupted Goode Homolosine"],"#,
    r#"PARAMETER["Longitude of natural origin",0,ANGLEUNIT["degree",0.0174532925199433],"#,
    r#"ID["EPSG",8802]],PARAMETER["False easting",0,LENGTHUNIT["metre",1],ID["EPSG",8806]],"#,
    r#"PARAMETER["False northing",0,LENGTHUNIT["metre",1],ID["EPSG",8807]]],"#,
    r#"CS[Cartesian,2],AXIS["(E)",east,ORDER[1],LENGTHUNIT["metre",1]],"#,
    r#"AXIS["(N)",north,ORDER[2],LENGTHUNIT["metre",1]]]"#,
);

#[test]
fn soilgrids_wkt_resolves_to_a_projected_grid_in_metres() {
    let attrs = HashMap::from([("crs_wkt".to_string(), SOILGRIDS_WKT.to_string())]);
    let dims = ["y".to_string(), "x".to_string()];
    let found = discover(&attrs, &dims);
    assert_eq!(found, Some(CrsRef::Wkt(SOILGRIDS_WKT.into())));
    let Some(crs) = found else { return };
    let Resolution::Ready(crs) = resolve(&crs) else {
        panic!(
            "{:?} (proj4: {:?})",
            resolve(&crs),
            proj4wkt::wkt_to_projstring(SOILGRIDS_WKT)
        );
    };
    assert_eq!(
        (crs.geographic, crs.unit, crs.north_up),
        (false, "m", false)
    );
}

#[test]
fn igh_this_port_cannot_read_is_unsupported() {
    let crs = CrsRef::Proj4("+proj=igh +ellps=intl".into());
    assert_eq!(
        resolve(&crs),
        Resolution::Unsupported("igh with another unit or ellipsoid".into())
    );
}

#[test]
fn soilgrids_esri_wkt1_resolves_to_projected_igh() {
    let wkt = concat!(
        r#"PROJCS["Homolosine",GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984","#,
        r#"SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],"#,
        r#"UNIT["Degree",0.0174532925199433]],PROJECTION["Goode_Homolosine"],"#,
        r#"PARAMETER["False_Easting",0.0],PARAMETER["False_Northing",0.0],"#,
        r#"PARAMETER["Central_Meridian",0.0],PARAMETER["Option",1.0],UNIT["Meter",1.0]]"#,
    );
    let attrs = HashMap::from([("crs_wkt".to_string(), wkt.to_string())]);
    let dims = ["y".to_string(), "x".to_string()];
    let found = discover(&attrs, &dims);
    assert_eq!(found, Some(CrsRef::Wkt(wkt.into())));
    let Some(crs) = found else { return };
    let Resolution::Ready(crs) = resolve(&crs) else {
        panic!("{:?}", resolve(&crs));
    };
    assert_eq!(
        (crs.geographic, crs.unit, crs.north_up),
        (false, "m", false)
    );
    // Uninterrupted (Option 0) or missing Option must not be misread as interrupted Goode.
    let uninterrupted = wkt.replace("PARAMETER[\"Option\",1.0]", "PARAMETER[\"Option\",0.0]");
    assert!(matches!(
        resolve(&CrsRef::Wkt(uninterrupted.into())),
        Resolution::Unsupported(_)
    ));
    let no_option = wkt.replace("PARAMETER[\"Option\",1.0],", "");
    assert!(matches!(
        resolve(&CrsRef::Wkt(no_option.into())),
        Resolution::Unsupported(_)
    ));
}
