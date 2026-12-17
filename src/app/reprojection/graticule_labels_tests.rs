//! Tests of the graticule's label placement and formatting.

mod labels {
    use super::super::{crossing, decimals, degrees};
    use egui::Pos2;

    #[test]
    fn a_polyline_crosses_a_line_where_it_passes_it() {
        let line = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 10.0),
            Pos2::new(20.0, 10.0),
        ];
        assert_eq!(crossing(line.into_iter(), 5.0, false), Some(5.0));
        assert_eq!(crossing(line.into_iter(), 15.0, true), Some(10.0));
        assert_eq!(crossing(line.into_iter(), 20.0, false), None);
    }

    #[test]
    fn labels_name_their_hemisphere() {
        let mut buf = [0u8; 32];
        assert_eq!(degrees(&mut buf, -30.0, true, 0), "30°W");
        assert_eq!(degrees(&mut buf, 0.0, true, 0), "0°E");
        assert_eq!(degrees(&mut buf, 2.5, false, 1), "2.5°N");
        assert_eq!(degrees(&mut buf, -0.25, false, 2), "0.25°S");
        // Unwrapped longitudes past 180° name their place within ±180°.
        assert_eq!(degrees(&mut buf, 200.0, true, 0), "160°W");
        assert_eq!(degrees(&mut buf, -190.0, true, 0), "170°E");
        assert_eq!(degrees(&mut buf, 180.0, true, 0), "180°E");
    }

    #[test]
    fn every_step_gets_the_decimals_its_lines_need() {
        let steps = crate::app::reprojection::graticule::STEPS;
        let got: Vec<usize> = steps.iter().map(|&s| decimals(s)).collect();
        assert_eq!(got, [0, 0, 0, 0, 0, 0, 1, 2, 1, 2, 2, 2]);
    }
}

mod edges {
    use super::super::{meridian_anchor, parallel_anchor};
    use crate::app::reprojection::{
        DataEdges, DisplayProjection as D, Reprojection, ReprojectionKey,
    };
    use egui::{Align2, Pos2, Rect, pos2};

    /// A global lon/lat grid in Robinson, its quad on `plot`.
    fn robinson_on(plot: Rect) -> impl Fn(f64, f64) -> Option<Pos2> {
        let edges = DataEdges {
            left: -180.0,
            right: 180.0,
            top: 90.0,
            bottom: -90.0,
        };
        let key = ReprojectionKey {
            proj4: "+proj=longlat +datum=WGS84 +no_defs".into(),
            edges,
            display: D::Robinson.proj4(),
            geographic: true,
        };
        let r = Reprojection::build(key, [64, 32]).unwrap_or_else(|| panic!("no reprojection"));
        move |lon, lat| {
            r.quad_of((lon, lat))
                .map(|(u, v)| plot.min + egui::vec2(u, v) * plot.size())
        }
    }

    #[test]
    fn whole_world_labels_sit_on_the_equator_and_the_outline() {
        let plot = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
        let screen = robinson_on(plot);
        // Meridians: below their equator point.
        let equator = screen(60.0, 0.0);
        let along = (0..=18).filter_map(|k| screen(60.0, -90.0 + 10.0 * f64::from(k)));
        let m = meridian_anchor(true, equator, along, plot);
        assert_eq!(m.map(|(_, a)| a), Some(Align2::CENTER_TOP));
        assert!(m.is_some_and(|(p, _)| (p.y - 106.0).abs() < 1.0), "{m:?}");
        // 60°N stops at the outline, well inside the plot's left edge.
        let along = (0..=36).filter_map(|k| screen(-180.0 + 10.0 * f64::from(k), 60.0));
        let [p, inside] = parallel_anchor(along, plot);
        assert_eq!(p.map(|(_, a)| a), Some(Align2::RIGHT_CENTER));
        assert!(
            p.is_some_and(|(q, _)| (q.x - 34.3).abs() < 1.0 && (q.y - 26.5).abs() < 1.0),
            "{p:?}"
        );
        // Its fallback, where the outside spot does not fit: just inside.
        assert_eq!(inside.map(|(_, a)| a), Some(Align2::LEFT_CENTER));
        assert!(
            inside.is_some_and(|(q, _)| (q.x - 46.3).abs() < 1.0 && (q.y - 26.5).abs() < 1.0),
            "{inside:?}"
        );
    }

    #[test]
    fn zoomed_in_labels_sit_on_the_visible_edges() {
        // The plot four times the canvas, the canvas over Europe.
        let plot = Rect::from_min_size(pos2(-800.0, -100.0), egui::vec2(1600.0, 800.0));
        let screen = robinson_on(plot);
        let visible = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(400.0, 200.0));
        let along = (0..=180).filter_map(|k| screen(10.0, -90.0 + f64::from(k)));
        let m = meridian_anchor(false, None, along, visible);
        assert_eq!(
            m.map(|(p, a)| (p.y, a)),
            Some((194.0, Align2::CENTER_BOTTOM))
        );
        let along = (0..=360).filter_map(|k| screen(-180.0 + f64::from(k), 50.0));
        let p = parallel_anchor(along, visible)[0];
        assert_eq!(p.map(|(p, a)| (p.x, a)), Some((6.0, Align2::LEFT_CENTER)));
    }
}
