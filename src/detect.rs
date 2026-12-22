//! Where a flat form wants its answers: lines to write on, boxes to write
//! in, rows of small boxes with one character each (comb boxes, as for a
//! personnummer) and check boxes. Found on the page as Poppler draws it
//! (grey, 100 DPI), so a form drawn with vector lines and a scanned paper
//! form are read the same way. Runs in a background job the first time a
//! page is clicked; the result is kept per page.
use std::path::Path;

/// The DPI the page is looked at.
pub const DPI: u32 = 100;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A line to write on: `rect` is (x0, y, x1, y) with y its top.
    Line,
    /// A box to write in.
    Box,
    /// A row of boxes, one character each: their rectangles.
    Comb(Vec<[f64; 4]>),
    /// A small square box to tick.
    Check,
}

/// One place, in points on the page as shown (left, top, right, bottom).
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub kind: Kind,
    pub rect: [f64; 4],
}

impl Target {
    pub fn w(&self) -> f64 {
        self.rect[2] - self.rect[0]
    }
    pub fn h(&self) -> f64 {
        self.rect[3] - self.rect[1]
    }
}

/// A run of dark pixels merged over neighbouring rows (or columns): from
/// `a0` to `a1` along it, from `b0` to `b1` across it (pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seg {
    a0: i32,
    a1: i32,
    b0: i32,
    b1: i32,
}

impl Seg {
    fn len(&self) -> i32 {
        self.a1 - self.a0 + 1
    }
    fn mid(&self) -> f64 {
        (self.b0 + self.b1) as f64 / 2.0
    }
}

/// Runs along one row: solid ones (gaps of one pixel bridged) and dotted
/// ones (many short dots close together), at least `min` long.
fn runs(dark: &dyn Fn(i32) -> bool, n: i32, min: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let mut x = 0;
    // Solid.
    while x < n {
        if !dark(x) {
            x += 1;
            continue;
        }
        let start = x;
        let mut end = x;
        let mut k = x + 1;
        while k < n {
            if dark(k) {
                end = k;
                k += 1;
            } else if k + 1 < n && dark(k + 1) {
                k += 1;
            } else {
                break;
            }
        }
        if end - start + 1 >= min {
            out.push((start, end));
        }
        x = end + 1;
    }
    // Dotted: dots of at most 3 pixels, at most 5 apart, eight or more.
    let mut x = 0;
    let mut dots: Vec<(i32, i32)> = Vec::new();
    let flush = |dots: &mut Vec<(i32, i32)>, out: &mut Vec<(i32, i32)>| {
        if dots.len() >= 8 {
            let (s, e) = (dots[0].0, dots[dots.len() - 1].1);
            if e - s + 1 >= min && !out.iter().any(|r| r.0 <= e && r.1 >= s) {
                out.push((s, e));
            }
        }
        dots.clear();
    };
    while x < n {
        if !dark(x) {
            x += 1;
            continue;
        }
        let s = x;
        while x < n && dark(x) {
            x += 1;
        }
        let e = x - 1;
        if e - s + 1 > 3 {
            flush(&mut dots, &mut out);
            continue;
        }
        if dots.last().is_some_and(|l| s - l.1 - 1 > 5) {
            flush(&mut dots, &mut out);
        }
        dots.push((s, e));
    }
    flush(&mut dots, &mut out);
    out
}

/// Thin straight segments along rows (`horizontal`) or columns.
fn segments(px: &[u8], w: i32, h: i32, horizontal: bool, min: i32, thr: u8) -> Vec<Seg> {
    let (lines, n) = if horizontal { (h, w) } else { (w, h) };
    let mut done: Vec<Seg> = Vec::new();
    let mut open: Vec<Seg> = Vec::new();
    for b in 0..lines {
        let dark = |a: i32| {
            let i = if horizontal { b * w + a } else { a * w + b };
            px[i as usize] < thr
        };
        let rs = runs(&dark, n, min);
        let mut next: Vec<Seg> = Vec::new();
        for (a0, a1) in rs {
            if let Some(k) = open
                .iter()
                .position(|s| (s.a0 - a0).abs() <= 3 && (s.a1 - a1).abs() <= 3)
            {
                let mut s = open.remove(k);
                s.a0 = s.a0.min(a0);
                s.a1 = s.a1.max(a1);
                s.b1 = b;
                next.push(s);
            } else {
                next.push(Seg {
                    a0,
                    a1,
                    b0: b,
                    b1: b,
                });
            }
        }
        done.append(&mut open);
        open = next;
    }
    done.append(&mut open);
    // Thin only: a thick dark band is a filled area or text, not a line.
    done.retain(|s| s.b1 - s.b0 < 5);
    done
}

/// Find the places to write on a page drawn at `DPI`, grey (one byte a
/// pixel, row by row).
pub fn find(px: &[u8], w: u32, h: u32) -> Vec<Target> {
    let (w, h) = (w as i32, h as i32);
    if px.len() < (w * h) as usize || w < 8 || h < 8 {
        return Vec::new();
    }
    let k = 72.0 / DPI as f64;
    let pt = |p: f64| p * k;
    let unpt = |p: f64| (p / k).round() as i32;
    let thr = 160;
    let hs = segments(px, w, h, true, unpt(5.0), thr);
    let vs = segments(px, w, h, false, unpt(4.0), thr);
    let mut used = vec![false; hs.len()];
    let mut out: Vec<Target> = Vec::new();
    let mut order: Vec<usize> = (0..hs.len()).collect();
    order.sort_by_key(|&i| (hs[i].b0, hs[i].a0));
    // Boxes: a top and a bottom line joined by sides.
    for (oi, &t) in order.iter().enumerate() {
        let top = hs[t];
        for &b in &order[oi + 1..] {
            let bot = hs[b];
            let gap = bot.b0 - top.b1;
            if gap < unpt(6.0) {
                continue;
            }
            if gap > unpt(90.0) {
                break;
            }
            let (x0, x1) = (top.a0.max(bot.a0), top.a1.min(bot.a1));
            if x1 - x0 < unpt(5.0) {
                continue;
            }
            let mut sides: Vec<i32> = vs
                .iter()
                .filter(|v| {
                    v.b0 as f64 >= x0 as f64 - 3.0
                        && v.b1 as f64 <= x1 as f64 + 3.0
                        && v.a0 <= top.b1 + 3
                        && v.a1 >= bot.b0 - 3
                })
                .map(|v| v.mid().round() as i32)
                .collect();
            sides.sort_unstable();
            sides.dedup_by(|a, b| (*a - *b).abs() <= 3);
            if sides.len() < 2 {
                continue;
            }
            used[t] = true;
            used[b] = true;
            let (y0, y1) = (pt(top.mid()), pt(bot.mid()));
            let cells: Vec<[f64; 4]> = sides
                .windows(2)
                .map(|p| [pt(p[0] as f64), y0, pt(p[1] as f64), y1])
                .filter(|c| c[2] - c[0] >= 5.0)
                .collect();
            push_cells(&mut out, cells, y1 - y0);
            break;
        }
    }
    // Lines left: to write on, or a comb drawn as ticks on a line.
    for (i, s) in hs.iter().enumerate() {
        if used[i] || pt(s.len() as f64) < 28.0 {
            continue;
        }
        let y = pt(s.b0 as f64);
        let mut ticks: Vec<(i32, i32)> = vs
            .iter()
            .filter(|v| {
                (v.a1 - s.b0).abs() <= 3
                    && v.b0 >= s.a0 - 3
                    && v.b1 <= s.a1 + 3
                    && pt(v.len() as f64) <= 22.0
            })
            .map(|v| (v.mid().round() as i32, v.a0))
            .collect();
        ticks.sort_unstable();
        ticks.dedup_by(|a, b| (a.0 - b.0).abs() <= 3);
        if ticks.len() >= 4 {
            let top = ticks.iter().map(|t| t.1).min().unwrap_or(s.b0);
            let cells: Vec<[f64; 4]> = ticks
                .windows(2)
                .map(|p| [pt(p[0].0 as f64), pt(top as f64), pt(p[1].0 as f64), y])
                .collect();
            if even(&cells) {
                out.push(Target {
                    rect: bounds(&cells),
                    kind: Kind::Comb(cells),
                });
                continue;
            }
        }
        out.push(Target {
            kind: Kind::Line,
            rect: [pt(s.a0 as f64), y, pt(s.a1 as f64), y],
        });
    }
    out
}

fn bounds(cells: &[[f64; 4]]) -> [f64; 4] {
    cells
        .iter()
        .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, c| {
            [
                a[0].min(c[0]),
                a[1].min(c[1]),
                a[2].max(c[2]),
                a[3].max(c[3]),
            ]
        })
}

/// Cells about as wide as each other (a comb).
fn even(cells: &[[f64; 4]]) -> bool {
    if cells.len() < 3 {
        return false;
    }
    let ws: Vec<f64> = cells.iter().map(|c| c[2] - c[0]).collect();
    let (lo, hi) = ws
        .iter()
        .fold((f64::MAX, 0.0f64), |a, w| (a.0.min(*w), a.1.max(*w)));
    lo > 0.0 && hi / lo <= 1.35
}

/// The cells of one row of boxes: a comb, check boxes, or boxes.
fn push_cells(out: &mut Vec<Target>, cells: Vec<[f64; 4]>, h: f64) {
    if cells.len() >= 3 && even(&cells) && cells.iter().all(|c| c[2] - c[0] <= 1.6 * h) {
        out.push(Target {
            rect: bounds(&cells),
            kind: Kind::Comb(cells),
        });
        return;
    }
    for c in cells {
        let (w, h) = (c[2] - c[0], c[3] - c[1]);
        let square = w <= 22.0 && h <= 22.0 && (w - h).abs() <= 0.3 * w.max(h);
        out.push(Target {
            kind: if square { Kind::Check } else { Kind::Box },
            rect: c,
        });
    }
}

/// The place a click at (u, v) means: the smallest box around it, else a
/// line just under it (or a little above).
pub fn snap(targets: &[Target], u: f64, v: f64) -> Option<&Target> {
    let inside = targets
        .iter()
        .filter(|t| !matches!(t.kind, Kind::Line))
        .filter(|t| {
            u >= t.rect[0] - 1.0
                && u <= t.rect[2] + 1.0
                && v >= t.rect[1] - 1.0
                && v <= t.rect[3] + 1.0
        })
        .min_by(|a, b| (a.w() * a.h()).total_cmp(&(b.w() * b.h())));
    if inside.is_some() {
        return inside;
    }
    targets
        .iter()
        .filter(|t| matches!(t.kind, Kind::Line))
        .filter(|t| u >= t.rect[0] - 6.0 && u <= t.rect[2] + 6.0)
        .filter(|t| v >= t.rect[1] - 20.0 && v <= t.rect[1] + 5.0)
        .min_by(|a, b| {
            let da = (a.rect[1] - v).max((v - a.rect[1]) * 3.0);
            let db = (b.rect[1] - v).max((v - b.rect[1]) * 3.0);
            da.total_cmp(&db)
        })
}

/// The comb cell a click is in (or the first).
pub fn cell_at(cells: &[[f64; 4]], u: f64) -> usize {
    cells.iter().position(|c| u < c[2]).unwrap_or(0)
}

/// Draw page `n` (1-based) grey at `DPI` and find its places.
pub fn page(path: &Path, n: usize) -> Result<Vec<Target>, String> {
    let (w, h, px) = crate::pdf::render_gray(path, n, DPI)?;
    Ok(find(&px, w, h))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A white page `w` x `h` points at `DPI`, to draw on in points.
    pub struct Sheet {
        pub w: u32,
        pub h: u32,
        pub px: Vec<u8>,
    }

    impl Sheet {
        pub fn new(wp: f64, hp: f64) -> Sheet {
            let s = DPI as f64 / 72.0;
            let (w, h) = ((wp * s) as u32, (hp * s) as u32);
            Sheet {
                w,
                h,
                px: vec![255; (w * h) as usize],
            }
        }
        fn dot(&mut self, x: i32, y: i32, c: u8) {
            if x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h {
                self.px[(y as u32 * self.w + x as u32) as usize] = c;
            }
        }
        /// A line from (x0, y0) to (x1, y1) in points, `t` pixels thick,
        /// straight across or down.
        pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, t: i32) {
            let s = DPI as f64 / 72.0;
            let (a, b, c, d) = (
                (x0 * s) as i32,
                (y0 * s) as i32,
                (x1 * s) as i32,
                (y1 * s) as i32,
            );
            for y in b.min(d)..=b.max(d) + if b == d { t - 1 } else { 0 } {
                for x in a.min(c)..=a.max(c) + if a == c { t - 1 } else { 0 } {
                    self.dot(x, y, 30);
                }
            }
        }
        pub fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
            self.line(x0, y0, x1, y0, 1);
            self.line(x0, y1, x1, y1, 1);
            self.line(x0, y0, x0, y1, 1);
            self.line(x1, y0, x1, y1, 1);
        }
        /// Text-like noise: short dark blobs.
        pub fn words(&mut self, x: f64, y: f64, n: usize) {
            for i in 0..n {
                let x = x + i as f64 * 7.0;
                self.line(x, y, x + 4.0, y, 1);
                self.line(x, y, x, y + 8.0, 2);
                self.line(x, y + 8.0, x + 4.0, y + 8.0, 1);
            }
        }
    }

    pub fn form_sheet() -> Sheet {
        let mut s = Sheet::new(595.0, 842.0);
        // "Name ____" : a label and a line.
        s.words(60.0, 90.0, 4);
        s.line(110.0, 100.0, 400.0, 100.0, 1);
        // A box to write in.
        s.rect(60.0, 150.0, 400.0, 180.0);
        // A personnummer comb: 10 boxes of 16 x 20.
        for i in 0..=10 {
            let x = 60.0 + i as f64 * 16.0;
            s.line(x, 220.0, x, 240.0, 1);
        }
        s.line(60.0, 220.0, 220.0, 220.0, 1);
        s.line(60.0, 240.0, 220.0, 240.0, 1);
        // Two check boxes.
        s.rect(60.0, 280.0, 72.0, 292.0);
        s.rect(160.0, 280.0, 172.0, 292.0);
        // A dotted line.
        for i in 0..40 {
            let x = 300.0 + i as f64 * 3.0;
            s.line(x, 320.0, x, 320.0, 1);
        }
        // A comb of ticks on a line (postcode, 5 cells).
        s.line(60.0, 380.0, 160.0, 380.0, 1);
        for i in 0..=5 {
            let x = 60.0 + i as f64 * 20.0;
            s.line(x, 372.0, x, 380.0, 1);
        }
        s
    }

    #[test]
    fn lines_boxes_combs_and_check_boxes_are_found() {
        let s = form_sheet();
        let t = find(&s.px, s.w, s.h);
        let near = |a: f64, b: f64| (a - b).abs() < 2.5;
        let line = t
            .iter()
            .find(|t| t.kind == Kind::Line && near(t.rect[1], 100.0))
            .expect("the line");
        assert!(
            near(line.rect[0], 110.0) && near(line.rect[2], 400.0),
            "{line:?}"
        );
        let bx = t.iter().find(|t| t.kind == Kind::Box).expect("the box");
        assert!(near(bx.rect[0], 60.0) && near(bx.rect[3], 180.0), "{bx:?}");
        let combs: Vec<&Target> = t
            .iter()
            .filter(|t| matches!(t.kind, Kind::Comb(_)))
            .collect();
        assert_eq!(combs.len(), 2, "{t:#?}");
        let Kind::Comb(cells) = &combs.iter().find(|c| near(c.rect[1], 220.0)).unwrap().kind else {
            unreachable!()
        };
        assert_eq!(cells.len(), 10);
        let Kind::Comb(ticks) = &combs.iter().find(|c| near(c.rect[3], 380.0)).unwrap().kind else {
            unreachable!()
        };
        assert_eq!(ticks.len(), 5);
        assert_eq!(t.iter().filter(|t| t.kind == Kind::Check).count(), 2);
        let dotted = t
            .iter()
            .find(|t| t.kind == Kind::Line && near(t.rect[1], 320.0))
            .expect("the dotted line");
        assert!(dotted.w() > 100.0);
        // The label's letters are not lines.
        assert!(!t
            .iter()
            .any(|t| t.kind == Kind::Line && near(t.rect[1], 90.0)));
    }

    #[test]
    fn clicks_snap_to_the_place_they_mean() {
        let s = form_sheet();
        let t = find(&s.px, s.w, s.h);
        // Just above the line: the line.
        let l = snap(&t, 200.0, 92.0).unwrap();
        assert_eq!(l.kind, Kind::Line);
        // In the box: the box; in the comb: the comb.
        assert_eq!(snap(&t, 300.0, 165.0).unwrap().kind, Kind::Box);
        let c = snap(&t, 90.0, 230.0).unwrap();
        let Kind::Comb(cells) = &c.kind else { panic!() };
        assert_eq!(cell_at(cells, 90.0), 1);
        assert_eq!(snap(&t, 66.0, 286.0).unwrap().kind, Kind::Check);
        // Far from everything: nothing.
        assert!(snap(&t, 500.0, 700.0).is_none());
    }

    #[test]
    fn an_empty_page_has_no_places() {
        let s = Sheet::new(200.0, 200.0);
        assert!(find(&s.px, s.w, s.h).is_empty());
        assert!(find(&[], 0, 0).is_empty());
    }
}
