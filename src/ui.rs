//! Drawing: the picture or the pages, the bars, the gallery, the panels.
use crate::app::{Adjust, App, Doc, Drag, Tool, INKS};
use crate::canvas::{Draw, Rect};
use crate::jobs::Job;
use crate::{pdf, picture, theme};

/// The help: the key table of the open file (a picture or a PDF), section
/// by section, then what the mouse does. Built from the same table the
/// keys are read with, so the two cannot drift apart.
fn help_rows(map: &nirukit::keys::Keymap<crate::keymap::Act>, pdf: bool) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for sec in map.help() {
        if !rows.is_empty() {
            rows.push((String::new(), String::new()));
        }
        rows.push((sec.name.to_string(), String::new()));
        for (k, d) in sec.rows {
            rows.push((k, d.to_string()));
        }
    }
    rows.push((String::new(), String::new()));
    rows.push(("Mouse".to_string(), String::new()));
    for (k, d) in crate::keymap::mouse_help(pdf) {
        rows.push((k.to_string(), d.to_string()));
    }
    rows
}

impl App {
    pub fn draw(&mut self) {
        let side = self.side_w();
        if side != self.side_was {
            self.side_was = side;
            self.refit();
        }
        let p = self.pal;
        let (w, h) = (self.cv.tile.w, self.cv.tile.h);
        let ground = if self.win.fullscreen || self.slides.is_some() {
            0x000000
        } else {
            theme::blend(p.background, 0x000000, 0.25)
        };
        self.cv.unclip();
        self.cv.fill(Rect::new(0, 0, w, h), ground);
        if self.gallery {
            self.draw_gallery();
        } else {
            let v = self.view();
            self.cv.set_clip(v);
            match &self.doc {
                Doc::Pic(_) => self.draw_picture(),
                Doc::Pdf(_) if self.pages_view => self.draw_pages(),
                Doc::Pdf(_) => self.draw_pdf(),
                Doc::Empty(m) => {
                    let m = m.clone();
                    self.centred(&m, p.muted);
                }
                Doc::Loading(_) => self.centred("…", p.muted),
            }
            self.cv.unclip();
        }
        if self.bar_h() > 0 {
            self.draw_bars();
        } else if let Some((m, _, err)) = self.message.clone() {
            self.toast(&m, err);
        }
        if let Some((c, x, y)) = self.pick {
            if self.tool == Tool::Pick && !self.gallery {
                self.draw_swatch(c, x, y);
            }
        }
        if self.panel.is_some() {
            self.draw_panel();
        }
        if self.info {
            self.draw_info();
        }
        if self.pad.is_some() {
            self.draw_pad();
        }
        if self.help {
            self.draw_help();
        }
    }

    fn centred(&mut self, s: &str, color: u32) {
        let size = self.ui.size(self.font_px);
        let v = self.view();
        let s = self.ui.ellipsize(s, size, v.w - 40);
        let tw = self.ui.width(&s, size);
        self.ui.draw(
            &mut self.cv,
            v.x + (v.w - tw) / 2,
            v.y + (v.h - size.height) / 2,
            &s,
            size,
            color,
        );
    }

    fn checker(&self) -> (u32, u32) {
        (
            theme::blend(self.pal.background, 0x808080, 0.35),
            theme::blend(self.pal.background, 0x808080, 0.55),
        )
    }

    fn draw_picture(&mut self) {
        let Doc::Pic(d) = &self.doc else { return };
        let img = d.shown();
        let generation = d.generation;
        let (iw, ih) = img.dimensions();
        let z = self.zoom;
        let (sw, sh) = (
            ((iw as f64 * z).round() as u32).max(1),
            ((ih as f64 * z).round() as u32).max(1),
        );
        let v = self.view();
        let screen = Rect::new(
            self.ox.round() as i32,
            self.oy.round() as i32,
            sw as i32,
            sh as i32,
        );
        let vis = screen.intersect(&v);
        let checker = self.checker();
        if vis.w <= 0 || vis.h <= 0 {
            return;
        }
        if z < 1.0 {
            let key = (generation, z.to_bits());
            if self.scaled.as_ref().is_none_or(|s| (s.0, s.1) != key) {
                let px = picture::reduce(img, sw, sh);
                self.scaled = Some((key.0, key.1, sw, sh, px));
            }
            let (_, _, cw, _, px) = self.scaled.as_ref().unwrap();
            let (cw, sx0, sy0) = (*cw as usize, vis.x - screen.x, vis.y - screen.y);
            let mut buf = Vec::with_capacity((vis.w * vis.h) as usize);
            for y in 0..vis.h {
                let row = (sy0 + y) as usize * cw;
                buf.extend_from_slice(&px[row + sx0 as usize..row + (sx0 + vis.w) as usize]);
            }
            if let Some(Adjust::Straighten { deg }) = self.adjust {
                let ch = px.len() / cw.max(1);
                buf = turned_view(px, cw, ch, (iw, ih), z, deg, (self.ox, self.oy), vis);
            }
            buf = self.adjust_view(buf, vis, (iw, ih), z);
            self.cv
                .picture(vis.x, vis.y, vis.w, vis.h, &buf, vis.w as usize, checker);
        } else {
            if self.full.as_ref().is_none_or(|f| f.0 != generation) {
                self.full = Some((generation, picture::argb(img)));
            }
            let full = &self.full.as_ref().unwrap().1;
            let mut buf = Vec::with_capacity((vis.w * vis.h) as usize);
            let cols: Vec<usize> = (0..vis.w)
                .map(|x| {
                    (((vis.x + x) as f64 + 0.5 - self.ox) / z)
                        .floor()
                        .clamp(0.0, iw as f64 - 1.0) as usize
                })
                .collect();
            for y in 0..vis.h {
                let sy = (((vis.y + y) as f64 + 0.5 - self.oy) / z)
                    .floor()
                    .clamp(0.0, ih as f64 - 1.0) as usize;
                let row = sy * iw as usize;
                buf.extend(cols.iter().map(|c| full[row + c]));
            }
            if let Some(Adjust::Straighten { deg }) = self.adjust {
                let (w, h) = (iw as usize, ih as usize);
                buf = turned_view(full, w, h, (iw, ih), z, deg, (self.ox, self.oy), vis);
            }
            buf = self.adjust_view(buf, vis, (iw, ih), z);
            self.cv
                .picture(vis.x, vis.y, vis.w, vis.h, &buf, vis.w as usize, checker);
        }
        // What is being drawn, before it is put into the picture.
        let ink = INKS[self.ink].0;
        let width = self.width;
        let accent = self.pal.mark();
        match &self.drag {
            Drag::Line(points) if self.tool == Tool::Pen => {
                let pts: Vec<(f64, f64)> = points.iter().map(|p| self.to_screen(*p)).collect();
                self.cv.stroke(&pts, ink, width);
            }
            Drag::Rect(a, b) => {
                let (a, b) = (self.to_screen(*a), self.to_screen(*b));
                match self.tool {
                    Tool::Arrow => {
                        for line in picture::arrow_lines(a, b, width) {
                            self.cv.stroke(&line, ink, width);
                        }
                    }
                    Tool::Box => self.cv.stroke(&picture::rect_lines(a, b), ink, width),
                    _ => {
                        let r = rect_of(a, b);
                        self.cv.tint(r, accent, 50);
                        self.cv.dashed(r, accent, 4);
                    }
                }
            }
            _ => {}
        }
        if let Some(Adjust::Straighten { deg }) = self.adjust {
            // What is kept, and a grid to line the picture up with.
            let (w, h) = (iw as f64, ih as f64);
            let k = picture::straighten_keep(w, h, deg);
            let a = self.to_screen((w * (1.0 - k) / 2.0, h * (1.0 - k) / 2.0));
            let b = self.to_screen((w * (1.0 + k) / 2.0, h * (1.0 + k) / 2.0));
            let r = rect_of(a, b);
            for n in 1..6 {
                self.cv
                    .tint(Rect::new(r.x + r.w * n / 6, r.y, 1, r.h), 0xffffff, 110);
                self.cv
                    .tint(Rect::new(r.x, r.y + r.h * n / 6, r.w, 1), 0xffffff, 110);
            }
            self.cv.dashed(r, accent, 4);
        }
        self.draw_border_preview();
        if let Some((a, b)) = self.crop {
            let r = rect_of(self.to_screen(a), self.to_screen(b));
            // Darken what is cut away.
            for out in [
                Rect::new(v.x, v.y, v.w, r.y - v.y),
                Rect::new(v.x, r.y + r.h, v.w, v.y + v.h - r.y - r.h),
                Rect::new(v.x, r.y, r.x - v.x, r.h),
                Rect::new(r.x + r.w, r.y, v.x + v.w - r.x - r.w, r.h),
            ] {
                self.cv.tint(out, 0x000000, 150);
            }
            self.cv.dashed(r, accent, 4);
        }
    }

    fn draw_pdf(&mut self) {
        let Doc::Pdf(d) = &self.doc else { return };
        let v = self.view();
        let n = d.info.pages.len();
        let mut draws = Vec::new();
        for i in 0..n {
            let (x, y, w, h) = self.page_rect(d, i);
            if y + h < v.y as f64 || y > (v.y + v.h) as f64 {
                continue;
            }
            draws.push((i, x, y, w, h));
        }
        let shadow = theme::blend(self.pal.background, 0x000000, 0.6);
        for (i, x, y, w, h) in draws {
            let r = Rect::new(
                x.round() as i32,
                y.round() as i32,
                w.round() as i32,
                h.round() as i32,
            );
            self.cv.fill(Rect::new(r.x + 3, r.y + 3, r.w, r.h), shadow);
            self.cv.fill(r, 0xffffff);
            let Doc::Pdf(d) = &self.doc else { return };
            if let Some(raster) = d.pages.get(&i) {
                let vis = r.intersect(&v);
                if vis.w > 0 && vis.h > 0 {
                    let (rw, rh) = (raster.w as f64, raster.h as f64);
                    let mut buf = Vec::with_capacity((vis.w * vis.h) as usize);
                    let cols: Vec<usize> = (0..vis.w)
                        .map(|cx| {
                            ((((vis.x + cx - r.x) as f64 + 0.5) * rw / r.w as f64) as usize)
                                .min(raster.w as usize - 1)
                        })
                        .collect();
                    for cy in 0..vis.h {
                        let sy = ((((vis.y + cy - r.y) as f64 + 0.5) * rh / r.h as f64) as usize)
                            .min(raster.h as usize - 1);
                        let row = sy * raster.w as usize;
                        buf.extend(cols.iter().map(|c| raster.px[row + c]));
                    }
                    self.cv.picture(
                        vis.x,
                        vis.y,
                        vis.w,
                        vis.h,
                        &buf,
                        vis.w as usize,
                        (0xffffff, 0xffffff),
                    );
                }
            }
            self.draw_pdf_marks(i, x, y);
            self.draw_pdf_extras(i, x, y);
            let Doc::Pdf(d) = &self.doc else { return };
            let stamps: Vec<(usize, pdf::Stamp)> = d
                .stamps
                .iter()
                .enumerate()
                .filter(|(_, s)| s.page == i)
                .map(|(k, s)| (k, s.clone()))
                .collect();
            let sel = d.sel;
            for (k, s) in stamps {
                self.draw_stamp(&s, x, y, sel == Some(k));
            }
            if let Some(pl) = &self.placing {
                if pl.stamp.page == i {
                    let s = pl.stamp.clone();
                    self.draw_stamp(&s, x, y, true);
                }
            }
        }
    }

    fn draw_stamp(&mut self, s: &pdf::Stamp, px: f64, py: f64, selected: bool) {
        let z = self.zoom;
        let r = Rect::new(
            (px + s.u * z).round() as i32,
            (py + s.v * z).round() as i32,
            (s.w * z).round().max(1.0) as i32,
            (s.h * z).round().max(1.0) as i32,
        );
        match &s.kind {
            pdf::Kind::Picture { w, h, rgba } => {
                let (iw, ih) = (*w as usize, *h as usize);
                for y in 0..r.h {
                    let sy = ((y as f64 + 0.5) * ih as f64 / r.h as f64) as usize;
                    let sy = sy.min(ih - 1);
                    for x in 0..r.w {
                        let sx = (((x as f64 + 0.5) * iw as f64 / r.w as f64) as usize).min(iw - 1);
                        let i = (sy * iw + sx) * 4;
                        let a = rgba[i + 3];
                        if a > 0 {
                            let c = ((rgba[i] as u32) << 16)
                                | ((rgba[i + 1] as u32) << 8)
                                | rgba[i + 2] as u32;
                            self.cv.put(r.x + x, r.y + y, c, a as f32 / 255.0);
                        }
                    }
                }
            }
            pdf::Kind::Text { text, size } => {
                let px_size = (*size * z) as f32;
                if px_size >= 3.0 {
                    let fs = self.sans.size(px_size);
                    let top =
                        (py + s.v * z + pdf::TEXT_BASELINE * size * z).round() as i32 - fs.ascent;
                    let c = ((s.color[0] * 255.0) as u32) << 16
                        | ((s.color[1] * 255.0) as u32) << 8
                        | (s.color[2] * 255.0) as u32;
                    let text = text.clone();
                    self.sans.draw(&mut self.cv, r.x, top, &text, fs, c);
                }
            }
        }
        if selected {
            let a = self.pal.mark();
            self.cv.dashed(r.inset(-2), a, 3);
            self.cv
                .fill(Rect::new(r.x + r.w - 3, r.y + r.h - 3, 7, 7), a);
        }
    }

    fn draw_gallery(&mut self) {
        let p = self.pal;
        let v = self.view();
        let (cw, ch) = self.gallery_cell();
        let cols = self.gallery_cols();
        let left = v.x + (v.w - cols * (cw + 12) + 12) / 2;
        let size = self.ui.size(self.font_px);
        self.cv.set_clip(v);
        let rows = (self.list.len() as i32 + cols - 1) / cols;
        let max_scroll = (rows * (ch + 12) + 24 - v.h).max(0);
        self.gallery_scroll = self.gallery_scroll.clamp(0, max_scroll);
        for (i, path) in self.list.clone().iter().enumerate() {
            let (c, r) = (i as i32 % cols, i as i32 / cols);
            let x = left + c * (cw + 12);
            let y = v.y + 12 + r * (ch + 12) - self.gallery_scroll;
            if y + ch < v.y || y > v.y + v.h {
                continue;
            }
            let cell = Rect::new(x, y, cw, ch);
            if i == self.index {
                self.cv.fill(cell.inset(-4), p.selected);
                self.cv.frame(cell.inset(-4), p.mark(), 1);
            }
            let box_r = Rect::new(x, y, cw, cw);
            self.cv.fill(box_r, p.surface);
            match self.thumbs.get(path) {
                Some(Some((tw, th, px))) => {
                    let (tw, th) = (*tw as i32, *th as i32);
                    let px = px.clone();
                    self.cv.picture(
                        x + (cw - tw) / 2,
                        y + (cw - th) / 2,
                        tw,
                        th,
                        &px,
                        tw as usize,
                        self.checker(),
                    );
                }
                Some(None) => {
                    let s = if picture::is_pdf(path) { "PDF" } else { "?" };
                    let tw = self.ui.width(s, size);
                    self.ui.draw(
                        &mut self.cv,
                        x + (cw - tw) / 2,
                        y + cw / 2 - size.height / 2,
                        s,
                        size,
                        p.muted,
                    );
                }
                None => {
                    self.jobs.ask(Job::Thumb { path: path.clone() });
                }
            }
            let name = crate::app::name_of(path);
            let name = self.ui.ellipsize(&name, size, cw);
            let nw = self.ui.width(&name, size);
            let color = if i == self.index {
                p.foreground
            } else {
                p.muted
            };
            self.ui.draw(
                &mut self.cv,
                x + (cw - nw) / 2,
                y + cw + 4,
                &name,
                size,
                color,
            );
        }
        self.cv.unclip();
    }

    fn draw_bars(&mut self) {
        let p = self.pal;
        let b = self.bar_h();
        let (w, h) = (self.cv.tile.w, self.cv.tile.h);
        let size = self.ui.size(self.font_px);
        let ty = (b - size.height) / 2;
        self.cv.fill(Rect::new(0, 0, w, b), p.background);
        self.cv.fill(Rect::new(0, b - 1, w, 1), p.border);
        self.cv.fill(Rect::new(0, h - b, w, b), p.background);
        self.cv.fill(Rect::new(0, h - b, w, 1), p.border);
        // Top: the name, where in the folder, size and zoom.
        let (name, modified) = match &self.doc {
            Doc::Pic(d) => (crate::app::name_of(&d.path), d.modified),
            Doc::Pdf(d) => (crate::app::name_of(&d.path), d.modified()),
            Doc::Loading(pth) => (crate::app::name_of(pth), false),
            Doc::Empty(_) => ("NIRUEDITVIEW".to_string(), false),
        };
        let right = match &self.doc {
            Doc::Pic(d) => format!(
                "{} x {}   {}%",
                d.image.width(),
                d.image.height(),
                (self.zoom * 100.0).round()
            ),
            Doc::Pdf(d) if self.pages_view => format!(
                "page {} of {}",
                self.page_sel + 1,
                d.plan.as_ref().map_or(0, |p| p.sheets.len())
            ),
            Doc::Pdf(d) => format!(
                "page {} of {}   {}%",
                self.current_page(d) + 1,
                d.info.pages.len(),
                (self.zoom * 100.0).round()
            ),
            _ => String::new(),
        };
        let count = if self.list.len() > 1 {
            format!("{} / {}", self.index + 1, self.list.len())
        } else {
            String::new()
        };
        let rw = self.ui.width(&right, size);
        let cw = self.ui.width(&count, size);
        let shown = self.ui.ellipsize(&name, size, (w - rw - cw - 60).max(40));
        let nw = self
            .ui
            .draw(&mut self.cv, 10, ty, &shown, size, p.foreground);
        if modified {
            self.ui
                .draw(&mut self.cv, 10 + nw + 6, ty, "*", size, p.warning);
        }
        self.ui
            .draw(&mut self.cv, (w - cw) / 2, ty, &count, size, p.muted);
        self.ui
            .draw(&mut self.cv, w - rw - 10, ty, &right, size, p.muted);
        // Bottom: a question, a message, or what the keys do here.
        let by = h - b + ty;
        if let Some(pr) = &self.prompt {
            let label = pr.label.clone();
            let text = pr.text.clone();
            let lw = self.ui.draw(&mut self.cv, 10, by, &label, size, p.mark());
            let text = if pr.secret {
                "\u{2022}".repeat(text.chars().count())
            } else {
                text
            };
            let tw = self
                .ui
                .draw(&mut self.cv, 10 + lw + 8, by, &text, size, p.foreground);
            if !matches!(
                pr.ask,
                crate::app::Ask::Overwrite
                    | crate::app::Ask::Trash
                    | crate::app::Ask::Unsaved(_)
                    | crate::app::Ask::Redact
                    | crate::app::Ask::BatchReplace
            ) {
                self.cv.fill(
                    Rect::new(10 + lw + 8 + tw + 1, by, 2, size.height),
                    p.foreground,
                );
            }
            return;
        }
        if let Some((text, state)) = self
            .find_status()
            .filter(|_| self.find.as_ref().is_some_and(|f| f.open))
        {
            let lw = self.ui.draw(&mut self.cv, 10, by, "Find:", size, p.mark());
            let tw = self
                .ui
                .draw(&mut self.cv, 10 + lw + 8, by, &text, size, p.foreground);
            self.cv.fill(
                Rect::new(10 + lw + 8 + tw + 1, by, 2, size.height),
                p.foreground,
            );
            let state = match &self.message {
                Some((m, _, _)) => m.clone(),
                None => state,
            };
            let sw = self.ui.width(&state, size);
            let x = (10 + lw + 8 + tw + 24).max(w / 2 - sw / 2);
            self.ui.draw(&mut self.cv, x, by, &state, size, p.muted);
            return;
        }
        if let Some((status, frac)) = self.task_status() {
            // Work running: a thin bar along the top edge of the bottom bar.
            let fw = ((w as f64) * frac).round() as i32;
            self.cv.fill(Rect::new(0, h - b, fw, 2), p.mark());
            if self.message.is_none() {
                let t = self
                    .ui
                    .ellipsize(&format!("{status}   (Esc stops a batch)"), size, w - 20);
                self.ui.draw(&mut self.cv, 10, by, &t, size, p.foreground);
                return;
            }
        }
        let (text, color) = match (&self.message, &self.hover) {
            (Some((m, _, err)), _) => (m.clone(), if *err { p.error } else { p.foreground }),
            (None, Some(h)) => (h.clone(), p.foreground),
            (None, None) => (self.hints(), p.muted),
        };
        let text = self.ui.ellipsize(&text, size, w - 20);
        self.ui.draw(&mut self.cv, 10, by, &text, size, color);
    }

    fn hints(&self) -> String {
        if self.gallery {
            return if self.marks.is_empty() {
                "Arrows choose   Enter opens   M marks   Ctrl+A all   B batch   Esc back   ? help"
                    .into()
            } else {
                format!(
                    "{} marked   M marks   Ctrl+A all   B batch   Esc back",
                    self.marks.len()
                )
            };
        }
        if let Some(a) = &self.adjust {
            return a.label();
        }
        match &self.doc {
            Doc::Pdf(_) if self.pages_view => {
                "Arrows choose   R Shift+R turn   Delete removes   Shift+arrows move   M add a PDF   E save pages apart   Ctrl+S save   Esc back".into()
            }
            Doc::Pdf(_) if self.form => {
                "Click a field or Tab to it   Enter or Space fills it in   Ctrl+S saves a filled copy   E or Esc done".into()
            }
            Doc::Pdf(d) if d.sel.is_some() => {
                "Drag moves   corner resizes   arrows nudge   Delete removes   Ctrl+S saves a signed copy".into()
            }
            Doc::Pdf(_) if self.tool != Tool::None => {
                let colour = if self.tool.annotates() {
                    format!("   K colour: {}", crate::app::MARKS[self.mark_ink].1)
                } else {
                    String::new()
                };
                format!("{}{colour}   Esc done", self.tool.label())
            }
            Doc::Pdf(d) if !d.redactions.is_empty() => format!(
                "{} area{} to remove   Ctrl+S saves a redacted copy   Ctrl+Z undoes",
                d.redactions.len(),
                if d.redactions.len() == 1 { "" } else { "s" }
            ),
            Doc::Pdf(d) if d.info.form => "E fill in the form   S sign   H highlight   N note   Ctrl+F find   M tools   Ctrl+S save a copy   ? help".into(),
            Doc::Pdf(_) => "S sign   H highlight   N note   A notes   B outline   Ctrl+F find   M tools   Ctrl+S save a copy   ? help".into(),
            Doc::Pic(_) if self.tool != Tool::None => {
                format!("{}   ink {}   line {} px   Esc done", self.tool.label(), INKS[self.ink].1, self.width)
            }
            Doc::Pic(_) => "Arrows next   G gallery   R rotate   C crop   Shift+A enhance   Shift+L colour   W watermark   ? help".into(),
            _ => "? help".into(),
        }
    }

    /// A message over the picture in full screen: NIRUKIT's toast, the
    /// same place and look as in every NIRUX app.
    fn toast(&mut self, m: &str, err: bool) {
        let mut th = self.kit_theme.clone();
        th.font_px = self.font_base;
        let area = Rect::new(0, 0, self.cv.tile.w, self.cv.tile.h);
        let tone = if err {
            nirukit::look::Tone::Error
        } else {
            nirukit::look::Tone::Info
        };
        let mut f = nirukit::shell::Frame {
            cv: &mut self.cv,
            text: &mut self.ui,
            theme: &th,
        };
        nirukit::look::toast(&mut f, area, m, tone);
    }

    fn panel(&mut self, r: Rect) {
        let p = self.pal;
        self.cv.fill(
            Rect::new(r.x + 4, r.y + 4, r.w, r.h),
            theme::blend(p.background, 0x000000, 0.6),
        );
        self.cv.fill(r, p.background);
        self.cv.frame(r, p.border, 1);
        self.cv.fill(Rect::new(r.x, r.y, r.w, 2), p.mark());
    }

    fn draw_info(&mut self) {
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        let mut lines: Vec<(String, String)> = Vec::new();
        let mut warn: Option<usize> = None;
        if let Some(path) = self.doc.path() {
            lines.push(("Name".into(), crate::app::name_of(path)));
            if let Some(dir) = path.parent() {
                let home = crate::files::home();
                let d = dir
                    .strip_prefix(&home)
                    .map(|r| format!("~/{}", r.display()))
                    .unwrap_or_else(|_| dir.display().to_string());
                lines.push(("Folder".into(), d));
            }
            if let Ok(m) = std::fs::metadata(path) {
                lines.push(("Size".into(), human(m.len())));
            }
        }
        match &self.doc {
            Doc::Pic(d) => {
                lines.push((
                    "Pixels".into(),
                    format!("{} x {}", d.image.width(), d.image.height()),
                ));
                if !d.frames.is_empty() {
                    lines.push(("Frames".into(), (d.frames.len() + 1).to_string()));
                }
                let f = &d.facts;
                for (k, v) in [
                    ("Taken", &f.taken),
                    ("Camera", &f.camera),
                    ("Exposure", &f.exposure),
                ] {
                    if let Some(v) = v {
                        lines.push((k.into(), v.clone()));
                    }
                }
                let place = f.place.clone().or_else(|| {
                    (d.xmp_gps == Some(true)).then(|| "in the XMP details".to_string())
                });
                if let Some(place) = place {
                    lines.push(("Location".into(), format!("GPS {place}")));
                    warn = Some(lines.len());
                    lines.push((
                        String::new(),
                        "shared with the file; Ctrl+L saves a copy without it".into(),
                    ));
                }
            }
            Doc::Pdf(d) => {
                lines.push(("Pages".into(), d.info.pages.len().to_string()));
                if !d.info.title.is_empty() {
                    lines.push(("Title".into(), d.info.title.clone()));
                }
                let (w, h) = d.info.pages[0].shown();
                lines.push((
                    "Page size".into(),
                    format!("{:.0} x {:.0} mm", w / 72.0 * 25.4, h / 72.0 * 25.4),
                ));
            }
            _ => {}
        }
        let kw = lines
            .iter()
            .map(|(k, _)| self.ui.width(k, size))
            .max()
            .unwrap_or(0);
        let vw = lines
            .iter()
            .map(|(_, v)| self.ui.width(v, size))
            .max()
            .unwrap_or(0)
            .min(self.cv.tile.w / 2);
        let lh = size.height + 4;
        let r = Rect::new(
            self.cv.tile.w - kw - vw - 60,
            self.bar_h() + 12,
            kw + vw + 44,
            lines.len() as i32 * lh + 20,
        );
        self.panel(r);
        for (n, (k, v)) in lines.iter().enumerate() {
            let y = r.y + 12 + n as i32 * lh;
            self.ui.draw(&mut self.cv, r.x + 14, y, k, size, p.muted);
            let v = self.ui.ellipsize(v, size, vw);
            let color = if warn.is_some_and(|w| n + 1 == w || n == w) {
                p.warning
            } else {
                p.foreground
            };
            self.ui
                .draw(&mut self.cv, r.x + 14 + kw + 16, y, &v, size, color);
        }
    }

    fn draw_help(&mut self) {
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        let lh = size.height + 3;
        let pdf = matches!(self.doc, Doc::Pdf(_));
        let help = help_rows(if pdf { &self.keys_pdf } else { &self.keys_pic }, pdf);
        let help = &help[..];
        let kw = help
            .iter()
            .filter(|(_, d)| !d.is_empty())
            .map(|(k, _)| self.ui.width(k, size))
            .max()
            .unwrap_or(0);
        let dw = help
            .iter()
            .map(|(_, d)| self.ui.width(d, size))
            .max()
            .unwrap_or(0);
        // One column when it fits, else two, split at the blank line nearest
        // the middle.
        let one = help.len() as i32 * lh + 50 <= self.cv.tile.h - 20;
        let split = if one {
            help.len()
        } else {
            (0..help.len())
                .filter(|i| help[*i].0.is_empty())
                .min_by_key(|i| (*i as i32 - help.len() as i32 / 2).abs())
                .unwrap_or(help.len() / 2)
        };
        let cols: Vec<&[(String, String)]> = if one {
            vec![help]
        } else {
            vec![&help[..split], &help[split + 1..]]
        };
        let col_w = kw + dw + 44;
        let rows = cols.iter().map(|c| c.len()).max().unwrap_or(0) as i32;
        let w = (col_w * cols.len() as i32 + 16).min(self.cv.tile.w - 20);
        let h = (rows * lh + 50).min(self.cv.tile.h - 20);
        let r = Rect::new((self.cv.tile.w - w) / 2, (self.cv.tile.h - h) / 2, w, h);
        self.panel(r);
        self.ui.draw(
            &mut self.cv,
            r.x + 16,
            r.y + 12,
            "NIRUEDITVIEW",
            size,
            p.mark(),
        );
        for (c, col) in cols.iter().enumerate() {
            let x = r.x + 16 + c as i32 * col_w;
            for (n, (k, d)) in col.iter().enumerate() {
                let y = r.y + 36 + n as i32 * lh;
                if y + lh > r.y + r.h {
                    break;
                }
                // A section's name has no text beside it.
                let kc = if d.is_empty() { p.mark() } else { p.foreground };
                self.ui.draw(&mut self.cv, x, y, k, size, kc);
                self.ui.draw(&mut self.cv, x + kw + 24, y, d, size, p.muted);
            }
        }
    }

    fn draw_pad(&mut self) {
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        let (w, h) = (self.cv.tile.w, self.cv.tile.h);
        self.cv.tint(Rect::new(0, 0, w, h), 0x000000, 140);
        let r = self.pad_rect();
        let outer = Rect::new(
            r.x - 16,
            r.y - size.height - 24,
            r.w + 32,
            r.h + 2 * size.height + 48,
        );
        self.panel(outer);
        self.ui.draw(
            &mut self.cv,
            outer.x + 16,
            outer.y + 10,
            "Sign with the mouse or the touchpad",
            size,
            p.foreground,
        );
        self.cv.fill(r, 0xfbfaf6);
        self.cv.fill(
            Rect::new(r.x + 24, r.y + r.h * 3 / 4, r.w - 48, 1),
            0xb8b4aa,
        );
        if let Some(strokes) = &self.pad {
            let strokes = strokes.clone();
            for s in strokes {
                let pts: Vec<(f64, f64)> = s
                    .iter()
                    .map(|q| (r.x as f64 + q.0, r.y as f64 + q.1))
                    .collect();
                self.cv.stroke(&pts, 0x14183c, 2.6);
            }
        }
        let hint =
            "Enter uses it   Backspace clears   Esc cancels   or drop a picture of your signature";
        let hint = self.ui.ellipsize(hint, size, outer.w - 32);
        self.ui.draw(
            &mut self.cv,
            outer.x + 16,
            r.y + r.h + 12,
            &hint,
            size,
            p.muted,
        );
    }
}

fn rect_of(a: (f64, f64), b: (f64, f64)) -> Rect {
    let (x0, y0) = (a.0.min(b.0).round() as i32, a.1.min(b.1).round() as i32);
    let (x1, y1) = (a.0.max(b.0).round() as i32, a.1.max(b.1).round() as i32);
    Rect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

pub fn human(n: u64) -> String {
    let f = n as f64;
    if f >= 1e9 {
        format!("{:.1} GB", f / 1e9)
    } else if f >= 1e6 {
        format!("{:.1} MB", f / 1e6)
    } else if f >= 1e3 {
        format!("{:.0} kB", f / 1e3)
    } else {
        format!("{n} bytes")
    }
}

impl App {
    /// The part `vis` of the picture as the adjustment will make it.
    fn adjust_view(
        &mut self,
        mut buf: Vec<u32>,
        vis: Rect,
        (iw, ih): (u32, u32),
        z: f64,
    ) -> Vec<u32> {
        match self.adjust {
            Some(Adjust::Light { .. }) => light_view(&mut buf, self.adjust),
            Some(Adjust::Colour { sat, warm }) => picture::colour_argb(&mut buf, sat, warm),
            Some(Adjust::Detail { amount }) if amount != 0 => {
                buf = picture::detail_argb(
                    &buf,
                    vis.w as usize,
                    vis.h as usize,
                    amount,
                    iw.max(ih) as f64,
                    z,
                );
            }
            Some(Adjust::Watermark {
                place,
                size,
                opacity,
            }) => {
                let want = (iw * size / 100).max(8);
                if self.wm_layer.as_ref().is_none_or(|l| l.width() != want) {
                    self.wm_layer = self.watermark_layer(want);
                }
                if let Some(layer) = &self.wm_layer {
                    let (lw, lh) = layer.dimensions();
                    let (lx, ly) = picture::watermark_at(place, iw, ih, lw, lh);
                    let a = opacity as f32 / 100.0;
                    for y in 0..vis.h {
                        let iy = (((vis.y + y) as f64 + 0.5 - self.oy) / z).floor() as i64 - ly;
                        if iy < 0 || iy >= lh as i64 {
                            continue;
                        }
                        for x in 0..vis.w {
                            let ix = (((vis.x + x) as f64 + 0.5 - self.ox) / z).floor() as i64 - lx;
                            if ix < 0 || ix >= lw as i64 {
                                continue;
                            }
                            let p = layer.get_pixel(ix as u32, iy as u32).0;
                            let k = p[3] as f32 / 255.0 * a;
                            if k <= 0.0 {
                                continue;
                            }
                            let d = &mut buf[(y * vis.w + x) as usize];
                            let mut out = *d & 0xff00_0000;
                            for (c, sh) in [16u32, 8, 0].iter().enumerate() {
                                let v = ((*d >> sh) & 0xff) as f32 * (1.0 - k) + p[c] as f32 * k;
                                out |= (v.round() as u32) << sh;
                            }
                            *d = out | 0xff00_0000;
                        }
                    }
                }
            }
            _ => {}
        }
        buf
    }

    /// The frame being chosen, drawn around the picture on screen.
    pub fn draw_border_preview(&mut self) {
        let Some(Adjust::Border { width, colour }) = self.adjust else {
            return;
        };
        let Doc::Pic(d) = &self.doc else { return };
        let (iw, ih) = d.shown().dimensions();
        let z = self.zoom;
        let b = ((iw.max(ih) as f64 * width as f64 / 100.0).round() * z).max(1.0) as i32;
        let (w, h) = (
            (iw as f64 * z).round() as i32,
            (ih as f64 * z).round() as i32,
        );
        let (x, y) = (self.ox.round() as i32, self.oy.round() as i32);
        let rgb = crate::app::FRAMES[colour % crate::app::FRAMES.len()].0;
        let c = (rgb[0] as u32) << 16 | (rgb[1] as u32) << 8 | rgb[2] as u32;
        for r in [
            Rect::new(x - b, y - b, w + 2 * b, b),
            Rect::new(x - b, y + h, w + 2 * b, b),
            Rect::new(x - b, y, b, h),
            Rect::new(x + w, y, b, h),
        ] {
            self.cv.fill(r, c);
        }
    }

    /// The colour under the pointer: a swatch and its #rrggbb.
    fn draw_swatch(&mut self, c: u32, x: i32, y: i32) {
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        let text = format!("#{c:06x}");
        let tw = self.ui.width(&text, size);
        let sw = size.height + 4;
        let w = sw + tw + 18;
        let h = sw + 8;
        let (mut bx, mut by) = (x + 18, y + 18);
        if bx + w > self.cv.tile.w {
            bx = x - 18 - w;
        }
        if by + h > self.cv.tile.h {
            by = y - 18 - h;
        }
        let r = Rect::new(bx, by, w, h);
        self.cv.fill(r, p.background);
        self.cv.frame(r, p.border, 1);
        let s = Rect::new(bx + 4, by + 4, sw, sw);
        self.cv.fill(s, c);
        self.cv.frame(s, 0x808080, 1);
        self.ui.draw(
            &mut self.cv,
            bx + sw + 12,
            by + (h - size.height) / 2,
            &text,
            size,
            p.foreground,
        );
    }
}

/// The picture as it will look with brightness and contrast changed.
fn light_view(buf: &mut [u32], a: Option<Adjust>) {
    let Some(Adjust::Light {
        brightness,
        contrast,
    }) = a
    else {
        return;
    };
    let t = picture::light_table(brightness, contrast);
    for p in buf.iter_mut() {
        let (r, g, b) = ((*p >> 16) & 0xff, (*p >> 8) & 0xff, *p & 0xff);
        *p = (*p & 0xff00_0000)
            | ((t[r as usize] as u32) << 16)
            | ((t[g as usize] as u32) << 8)
            | t[b as usize] as u32;
    }
}

/// The part `vis` of the screen with the picture turned by `deg` about its
/// middle (what straightening does, before the cut), sampled from `src`:
/// the picture as `sw` x `sh` pixels. `zoom` is screen pixels per picture
/// pixel and (ox, oy) where the picture's corner is on screen.
#[allow(clippy::too_many_arguments)]
fn turned_view(
    src: &[u32],
    sw: usize,
    sh: usize,
    (iw, ih): (u32, u32),
    zoom: f64,
    deg: f64,
    (ox, oy): (f64, f64),
    vis: Rect,
) -> Vec<u32> {
    let (sn, cs) = deg.to_radians().sin_cos();
    let (cx, cy) = (iw as f64 / 2.0, ih as f64 / 2.0);
    let (fx, fy) = (sw as f64 / iw as f64, sh as f64 / ih as f64);
    let mut out = Vec::with_capacity((vis.w * vis.h) as usize);
    for y in vis.y..vis.y + vis.h {
        let dy = (y as f64 + 0.5 - oy) / zoom - cy;
        for x in vis.x..vis.x + vis.w {
            let dx = (x as f64 + 0.5 - ox) / zoom - cx;
            let qx = (cx + dx * cs + dy * sn) * fx;
            let qy = (cy - dx * sn + dy * cs) * fy;
            out.push(
                if qx >= 0.0 && qy >= 0.0 && (qx as usize) < sw && (qy as usize) < sh {
                    src[qy as usize * sw + qx as usize]
                } else {
                    0
                },
            );
        }
    }
    out
}
