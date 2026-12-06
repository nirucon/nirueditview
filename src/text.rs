//! Text comes from NIRUKIT: the suite's monospace font for the window, and
//! a sans-serif one with Helvetica's measures (Liberation Sans) for text
//! put on PDFs and pictures. Glyph coverage masks are cached per
//! (character, size).
pub use nirukit::text::{Size, Text};

const SANS: &str = "Liberation Sans,Arimo,Nimbus Sans,Helvetica,DejaVu Sans";
const SANS_FILES: &[&str] = &[
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
];

/// Liberation Sans (metric-compatible with Helvetica) or the nearest
/// sans-serif font: what text added to a PDF will look like.
pub fn sans() -> Result<Text, String> {
    Text::matching(SANS, SANS_FILES)
}

/// Draw `s` into a picture, its top at `y`. Returns the width.
pub fn draw_rgba(
    text: &mut Text,
    img: &mut image::RgbaImage,
    x: i32,
    y: i32,
    s: &str,
    size: Size,
    c: [u8; 4],
) -> i32 {
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    text.draw_with(x, y, s, size, |px, py, cov| {
        if px < 0 || py < 0 || px >= iw || py >= ih {
            return;
        }
        let cov = cov as f32 / 255.0;
        let p = img.get_pixel_mut(px as u32, py as u32);
        let a = cov * c[3] as f32 / 255.0;
        for (ch, ink) in p.0.iter_mut().zip(c).take(3) {
            *ch = (*ch as f32 * (1.0 - a) + ink as f32 * a).round() as u8;
        }
        p.0[3] = (p.0[3] as f32 + (255.0 - p.0[3] as f32) * a).round() as u8;
    })
}
