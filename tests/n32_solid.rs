use tiny_skia::{BlendMode, Color, IntRect, N32Blend, Paint, Pixmap, Rect, Transform};

#[test]
fn overlapping_half_alpha_matches_skia_n32_and_preserves_existing_pipeline() {
    let mut pixmap = Pixmap::new(1, 1).unwrap();
    let rect = IntRect::from_xywh(0, 0, 1, 1).unwrap();
    for color in [Color::WHITE, Color::from_rgba(1.0, 0.0, 0.0, 0.5).unwrap(), Color::from_rgba(0.0, 0.0, 1.0, 0.5).unwrap()] {
        pixmap.fill_rect_n32(rect, color, N32Blend::SourceOver);
    }
    assert_eq!(pixmap.data(), &[127, 63, 191, 255]);

    let mut existing = Pixmap::new(1, 1).unwrap();
    let rect = Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap();
    let mut paint = Paint::default();
    paint.blend_mode = BlendMode::SourceOver;
    for color in [Color::WHITE, Color::from_rgba(1.0, 0.0, 0.0, 0.5).unwrap(), Color::from_rgba(0.0, 0.0, 1.0, 0.5).unwrap()] {
        paint.set_color(color);
        existing.fill_rect(rect, &paint, Transform::identity(), None);
    }
    assert_eq!(existing.data(), &[127, 64, 192, 255]);
}

#[test]
fn n32_source_replaces_only_the_clipped_rectangle() {
    let mut pixmap = Pixmap::new(2, 1).unwrap();
    pixmap.fill(Color::WHITE);
    let partly_outside = IntRect::from_xywh(-1, 0, 2, 1).unwrap();
    pixmap.fill_rect_n32(partly_outside, Color::TRANSPARENT, N32Blend::Source);
    assert_eq!(pixmap.data(), &[0, 0, 0, 0, 255, 255, 255, 255]);
}
