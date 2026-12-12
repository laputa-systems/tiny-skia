use crate::{Color, IntRect, Pixmap};

/// Compositing modes supported by the Skia N32 solid rectangle path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum N32Blend {
    /// Replace destination pixels.
    Source,
    /// Composite over destination pixels.
    SourceOver,
}

impl Pixmap {
    /// Fills an integer-aligned rectangle with Skia's N32 solid-color blitter.
    ///
    /// The rectangle is clipped to the pixmap. Color components are converted
    /// to premultiplied RGBA8 before applying Src or SrcOver. This method does
    /// not affect the existing `fill_rect` pipeline.
    pub fn fill_rect_n32(&mut self, rect: IntRect, color: Color, blend: N32Blend) {
        let left = rect.left().max(0).min(self.width() as i32) as usize;
        let top = rect.top().max(0).min(self.height() as i32) as usize;
        let right = rect.right().max(0).min(self.width() as i32) as usize;
        let bottom = rect.bottom().max(0).min(self.height() as i32) as usize;
        if left >= right || top >= bottom { return; }
        let byte = |value: f32| (value * 255.0 + 0.5) as u8;
        let alpha = byte(color.alpha());
        let premultiply = |value: f32| {
            let product = u32::from(byte(value)) * u32::from(alpha) + 128;
            ((product + (product >> 8)) >> 8) as u8
        };
        let source = [premultiply(color.red()), premultiply(color.green()), premultiply(color.blue()), alpha];
        let scale = 256_u16 - u16::from(alpha);
        let stride = self.width() as usize * 4;
        let pixels = self.data_mut();
        for y in top..bottom {
            let row = &mut pixels[y * stride + left * 4..y * stride + right * 4];
            for pixel in row.chunks_exact_mut(4) {
                for (destination, source) in pixel.iter_mut().zip(source) {
                    *destination = match blend {
                        N32Blend::Source => source,
                        N32Blend::SourceOver => source.saturating_add(((u16::from(*destination) * scale) >> 8) as u8),
                    };
                }
            }
        }
    }
}
