use super::*;
use egui::{pos2, vec2};

#[test]
fn narrow_crop_box_picks_closest_edge_or_corner_and_widens_right() {
    let canvas = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0));
    // 20 px wide box (5% of a 400 px canvas): left and right edges are within
    // HIT_RADIUS of each other, so nearest-distance selection is required.
    let narrow = Rect::from_min_max(pos2(100.0, 100.0), pos2(120.0, 220.0));

    assert_eq!(
        hit_handle(narrow, pos2(120.0, 160.0), HIT_RADIUS),
        Some(CropHandle::Right)
    );
    assert_eq!(
        hit_handle(narrow, pos2(100.0, 160.0), HIT_RADIUS),
        Some(CropHandle::Left)
    );
    assert_eq!(
        hit_handle(narrow, pos2(120.0, 100.0), HIT_RADIUS),
        Some(CropHandle::Ne)
    );
    assert_eq!(
        hit_handle(narrow, pos2(100.0, 100.0), HIT_RADIUS),
        Some(CropHandle::Nw)
    );

    let mut crop_box = RoiCropBox {
        u_min: 0.25,
        u_max: 0.30,
        v_min: 0.25,
        v_max: 0.55,
        ..RoiCropBox::default()
    };
    apply_crop_drag(canvas, &mut crop_box, CropHandle::Right, vec2(40.0, 0.0));
    assert_eq!(crop_box.u_min, 0.25);
    assert!((crop_box.u_max - 0.40).abs() < 1e-6);
}
