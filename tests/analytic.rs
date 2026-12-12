use tiny_skia::{analytic_mask, PathBuilder};

#[test]
fn convex_slanted_sides_snap_at_sixteenths() {
    let mut path = PathBuilder::new();
    path.move_to(7.96875, 6.3125);
    path.line_to(6.921875, 24.75);
    path.line_to(0.4375, 24.75);
    path.line_to(0.484375, 0.75);
    path.line_to(7.96875, 0.75);
    path.close();
    let path = path.finish().unwrap();
    let mask = analytic_mask(&path, 8, 25).unwrap();
    assert_eq!(&mask[..8], &[32, 64, 64, 64, 64, 64, 64, 64]);
    assert_eq!(&mask[192..], &[107, 191, 191, 191, 191, 191, 179, 0]);
    assert!(analytic_mask(&path, 7, 25).is_none());
}

#[test]
fn curved_mask_uses_partial_trapezoids() {
    let mut path = PathBuilder::new();
    path.move_to(0.203125, 5.234375);
    path.quad_to(0.203125, 3.265625, 1.375, 1.9375);
    path.quad_to(2.5625, 0.609375, 4.90625, 0.609375);
    path.quad_to(7.265625, 0.609375, 8.484375, 1.9375);
    path.quad_to(9.703125, 3.265625, 9.703125, 5.234375);
    path.quad_to(9.703125, 7.140625, 8.484375, 8.421875);
    path.quad_to(7.265625, 9.703125, 4.90625, 9.703125);
    path.quad_to(2.5625, 9.703125, 1.375, 8.421875);
    path.quad_to(0.203125, 7.140625, 0.203125, 5.234375);
    path.close();
    let mask = analytic_mask(&path.finish().unwrap(), 10, 10).unwrap();
    assert_eq!(&mask[..10], &[0, 0, 18, 84, 115, 111, 76, 8, 0, 0]);
    assert_eq!(&mask[90..], &[0, 0, 64, 150, 181, 173, 140, 48, 0, 0]);
}

#[test]
fn collinear_segments_keep_rectangle_coverage() {
    let mut path = PathBuilder::new();
    path.move_to(0.953125, 0.0);
    path.line_to(1.140625, 0.0);
    path.line_to(2.0625, 0.0);
    path.line_to(2.0625, 1.0);
    path.line_to(0.953125, 1.0);
    path.close();
    assert_eq!(analytic_mask(&path.finish().unwrap(), 3, 1).unwrap(), [11, 255, 15]);
}
