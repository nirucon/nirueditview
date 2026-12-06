//! The window picture comes from NIRUKIT's canvas (0x00RRGGBB per pixel).
//! NIRUEDITVIEW keeps one canvas the size of the window: the frame is
//! drawn there and handed to the window in one go, so a redraw never
//! flickers. What only this app draws (rubber bands, pen strokes, pictures
//! over a checkerboard) is in [`Draw`].
pub use nirukit::canvas::{Canvas, Rect};

/// Blend `color` with coverage 0..=255 into one pixel.
#[inline]
fn blend(d: u32, color: u32, a: u32) -> u32 {
    if a >= 255 {
        return color;
    }
    let inv = 255 - a;
    let ch = |s: u32, d: u32| (s * a + d * inv + 127) / 255;
    (ch((color >> 16) & 0xff, (d >> 16) & 0xff) << 16)
        | (ch((color >> 8) & 0xff, (d >> 8) & 0xff) << 8)
        | ch(color & 0xff, d & 0xff)
}

pub trait Draw {
    /// A dashed one-pixel frame, the dashes `dash` pixels long: the rubber
    /// band's edge, in the manner of old desktops.
    fn dashed(&mut self, r: Rect, color: u32, dash: i32);
    /// Blend one pixel (clipped here).
    fn put(&mut self, x: i32, y: i32, color: u32, cov: f32);
    /// A soft-edged line through `points`, `width` pixels wide.
    fn stroke(&mut self, points: &[(f64, f64)], color: u32, width: f64);
    /// Pixels 0xAARRGGBB (`stride` per row) at (x, y), over a checkerboard
    /// where they are transparent.
    #[allow(clippy::too_many_arguments)]
    fn picture(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        px: &[u32],
        stride: usize,
        checker: (u32, u32),
    );
}

impl Draw for Canvas {
    fn dashed(&mut self, r: Rect, color: u32, dash: i32) {
        let dash = dash.max(1);
        let mut x = r.x;
        while x < r.x + r.w {
            let w = dash.min(r.x + r.w - x);
            self.fill(Rect::new(x, r.y, w, 1), color);
            self.fill(Rect::new(x, r.y + r.h - 1, w, 1), color);
            x += 2 * dash;
        }
        let mut y = r.y;
        while y < r.y + r.h {
            let h = dash.min(r.y + r.h - y);
            self.fill(Rect::new(r.x, y, 1, h), color);
            self.fill(Rect::new(r.x + r.w - 1, y, 1, h), color);
            y += 2 * dash;
        }
    }

    fn put(&mut self, x: i32, y: i32, color: u32, cov: f32) {
        if !self.clip().contains(x, y) {
            return;
        }
        let a = (cov.clamp(0.0, 1.0) * 255.0) as u32;
        if a == 0 {
            return;
        }
        let t = self.tile;
        let i = ((y - t.y) * t.w + (x - t.x)) as usize;
        let px = self.px();
        px[i] = blend(px[i], color, a);
    }

    fn stroke(&mut self, points: &[(f64, f64)], color: u32, width: f64) {
        let r = (width / 2.0).max(0.5);
        let mut cover: std::collections::HashMap<(i32, i32), f32> = Default::default();
        let segs: Vec<((f64, f64), (f64, f64))> = if points.len() == 1 {
            vec![(points[0], points[0])]
        } else {
            points.windows(2).map(|w| (w[0], w[1])).collect()
        };
        for (a, b) in segs {
            crate::picture::brush_segment(a, b, r, |x, y, c| {
                let e = cover.entry((x, y)).or_insert(0.0);
                if c > *e {
                    *e = c;
                }
            });
        }
        for ((x, y), c) in cover {
            self.put(x, y, color, c);
        }
    }

    fn picture(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        px: &[u32],
        stride: usize,
        checker: (u32, u32),
    ) {
        let area = Rect::new(x, y, w, h).intersect(&self.clip());
        if area.is_empty() {
            return;
        }
        let t = self.tile;
        let dst_px = self.px();
        for py in area.y..area.y + area.h {
            let src = (py - y) as usize * stride;
            let dst = ((py - t.y) * t.w - t.x) as isize;
            for qx in area.x..area.x + area.w {
                let s = px[src + (qx - x) as usize];
                let a = s >> 24;
                let i = (dst + qx as isize) as usize;
                if a == 255 {
                    dst_px[i] = s & 0xffffff;
                } else {
                    let ground = if ((qx >> 3) + (py >> 3)) & 1 == 0 {
                        checker.0
                    } else {
                        checker.1
                    };
                    dst_px[i] = if a == 0 {
                        ground
                    } else {
                        blend(ground, s & 0xffffff, a)
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_is_clipped_to_the_canvas_and_the_clip_rect() {
        let mut c = Canvas::new(10, 10);
        c.fill(Rect::new(-5, -5, 8, 8), 0xffffff);
        assert_eq!(c.get(0, 0), 0xffffff);
        assert_eq!(c.get(3, 0), 0);
        c.set_clip(Rect::new(5, 5, 5, 5));
        c.fill(Rect::new(0, 0, 10, 10), 0x123456);
        assert_eq!(c.get(4, 4), 0);
        assert_eq!(c.get(5, 5), 0x123456);
    }

    #[test]
    fn half_coverage_blends_halfway() {
        let mut c = Canvas::new(1, 1);
        c.put(0, 0, 0xffffff, 0.5);
        let v = c.get(0, 0) & 0xff;
        assert!((126..=130).contains(&v), "{v}");
    }

    #[test]
    fn pictures_go_over_a_checkerboard_and_dashes_skip() {
        let mut c = Canvas::new(20, 4);
        c.picture(
            0,
            0,
            2,
            1,
            &[0xff112233, 0x00000000],
            2,
            (0xaaaaaa, 0x555555),
        );
        assert_eq!(c.get(0, 0), 0x112233);
        assert_eq!(c.get(1, 0), 0xaaaaaa);
        c.dashed(Rect::new(0, 0, 20, 4), 0xffffff, 4);
        assert_eq!(c.get(2, 0), 0xffffff);
        assert_eq!(c.get(5, 0), 0);
    }
}
