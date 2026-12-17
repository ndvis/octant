//! `CrsRef` to a proj string `proj4rs` (or our `igh`) reads: WKT without an
//! EPSG code through `proj4wkt`, EPSG
//! codes through `crs-definitions` on the desktop and spatialreference.org
//! on the web (fetched once per code, the frame woken when it arrives).

use std::collections::HashMap;
#[cfg(target_arch = "wasm32")]
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};

use super::CrsRef;

/// A CRS `proj4rs` understands.
#[derive(Debug, Clone, PartialEq)]
pub struct Crs {
    /// Longitude/latitude in degrees (`+proj=longlat`).
    pub geographic: bool,
    /// The unit of its x/y (`m`, `us-ft`, ...; `degrees` when geographic).
    pub unit: &'static str,
    /// Whether grid +Y aligns closely with true north (geographic, cylindrical,
    /// UTM, transverse Mercator; false for polar stereographic, conic, rotated).
    pub north_up: bool,
    /// The proj string it was read from (`Projection::from_proj4` transforms through it).
    pub proj4: Arc<str>,
}

/// What a `CrsRef` resolves to.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolution {
    Ready(Arc<Crs>),
    /// On the web: its EPSG definition is on its way.
    Pending,
    Unsupported(Arc<str>),
}

pub(super) const WGS84_PROJ4: &str = "+proj=longlat +datum=WGS84 +no_defs";

static CACHE: Mutex<Option<HashMap<CrsRef, Resolution>>> = Mutex::new(None);
#[cfg(target_arch = "wasm32")]
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// What wakes the UI when a fetched definition arrives (a repaint).
#[cfg(target_arch = "wasm32")]
pub fn set_wake(wake: impl Fn() + Send + Sync + 'static) {
    let _ = WAKE.set(Box::new(wake));
}

/// What `crs` resolves to; computed once per reference.
pub fn resolve(crs: &CrsRef) -> Resolution {
    if let Some(known) = cached(crs) {
        return known;
    }
    let resolution = match crs {
        CrsRef::Geographic => from_proj4(WGS84_PROJ4),
        CrsRef::Wkt(wkt) => from_wkt(wkt),
        CrsRef::Epsg(code) => epsg(*code),
        CrsRef::Proj4(proj4) => from_proj4(proj4),
    };
    store(crs.clone(), resolution.clone());
    resolution
}

fn cached(crs: &CrsRef) -> Option<Resolution> {
    let cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    cache.as_ref()?.get(crs).cloned()
}

fn store(crs: CrsRef, resolution: Resolution) {
    // Once per CRS: the cache answers every later ask.
    if let Resolution::Unsupported(reason) = &resolution {
        log::warn!("CRS {crs:?} not supported: {reason}");
    }
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    cache.get_or_insert_default().insert(crs, resolution);
}

/// `proj4` read by `proj4rs`, or by our own `igh`, which `proj4rs` lacks.
fn from_proj4(proj4: &str) -> Resolution {
    if proj4_param(proj4, "proj") == Some("igh") {
        return match super::igh::Igh::from_proj4(proj4) {
            Some(_) => Resolution::Ready(Arc::new(Crs {
                geographic: false,
                unit: "m",
                north_up: false,
                proj4: proj4.into(),
            })),
            None => Resolution::Unsupported("igh with another unit or ellipsoid".into()),
        };
    }
    match proj4rs::proj::Proj::from_proj_string(proj4) {
        Ok(proj) => Resolution::Ready(Arc::new(Crs {
            geographic: proj.is_latlong(),
            unit: if proj.is_latlong() {
                "degrees"
            } else {
                proj.units()
            },
            north_up: proj.is_latlong() || proj4_north_up(proj4),
            proj4: proj4.into(),
        })),
        Err(e) => Resolution::Unsupported(e.to_string().into()),
    }
}

/// Whether a proj4 string's grid +Y aligns closely with true north across its
/// domain (excludes polar stereographic, conic, azimuthal, and rotated-pole).
fn proj4_north_up(proj4: &str) -> bool {
    let Some(method) = proj4_param(proj4, "proj") else {
        return false;
    };
    matches!(
        method,
        "longlat" | "latlong" | "lonlat" | "latlon" | "merc" | "utm" | "tmerc" | "eqc" | "cea"
    )
}

/// The value of `+{key}=...` in a proj string.
pub(super) fn proj4_param<'a>(proj4: &'a str, key: &str) -> Option<&'a str> {
    proj4
        .split_whitespace()
        .find_map(|tok| tok.strip_prefix('+')?.strip_prefix(key)?.strip_prefix('='))
}

/// Whether an ESRI WKT1 `Goode_Homolosine` sets `PARAMETER["Option", 1]`
/// (interrupted over land, i.e. `+proj=igh`; 0 or absent is uninterrupted).
fn esri_goode_option_is_land(wkt: &str) -> bool {
    let Some((_, rest)) = wkt.split_once("PARAMETER[\"Option\",") else {
        return false;
    };
    let Some((val, _)) = rest.split_once(']') else {
        return false;
    };
    val.trim().parse::<f64>().is_ok_and(|n| n == 1.0)
}

/// A WKT without an EPSG code (`discover` reads those as `Epsg`).
fn from_wkt(wkt: &str) -> Resolution {
    match proj4wkt::wkt_to_projstring(wkt) {
        Ok(proj4) => from_proj4(&proj4),
        Err(e) => {
            // ESRI WKT1 names Interrupted Goode Homolosine `"Goode_Homolosine"` with Option = 1.
            if wkt.contains("PROJECTION[\"Goode_Homolosine\"]") && esri_goode_option_is_land(wkt) {
                let normalized = wkt.replace(
                    "PROJECTION[\"Goode_Homolosine\"]",
                    "PROJECTION[\"Interrupted_Goode_Homolosine\"]",
                );
                if let Ok(proj4) = proj4wkt::wkt_to_projstring(&normalized) {
                    return from_proj4(&proj4);
                }
            }
            Resolution::Unsupported(e.to_string().into())
        }
    }
}

fn unknown(code: u32) -> Resolution {
    Resolution::Unsupported(format!("EPSG:{code} not found").into())
}

#[cfg(not(target_arch = "wasm32"))]
fn epsg(code: u32) -> Resolution {
    let def = u16::try_from(code)
        .ok()
        .and_then(crs_definitions::from_code);
    def.map_or_else(|| unknown(code), |d| from_proj4(d.proj4))
}

/// Pending until spatialreference.org answers; the answer replaces it.
#[cfg(target_arch = "wasm32")]
fn epsg(code: u32) -> Resolution {
    wasm_bindgen_futures::spawn_local(async move {
        let url = format!("https://spatialreference.org/ref/epsg/{code}/proj4.txt");
        let answer = crate::backends::http::fetch::fetch_url_bytes(&url).await;
        let resolution = match answer.map(|b| String::from_utf8_lossy(&b).trim().to_string()) {
            Ok(proj4) if proj4.starts_with('+') => from_proj4(&proj4),
            Ok(_) | Err(_) => unknown(code),
        };
        store(CrsRef::Epsg(code), resolution);
        if let Some(wake) = WAKE.get() {
            wake();
        }
    });
    Resolution::Pending
}
