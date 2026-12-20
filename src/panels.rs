//! Panels over the view, each read with the arrows, Enter and Esc (and the
//! mouse): the outline of a PDF (B), its annotations (A), recent files
//! (Ctrl+O), the PDF tools (M), printing (Ctrl+P) and the batch panel for
//! many pictures (B in the gallery, Ctrl+B).
use crate::app::{name_of, App, Ask, Doc};
use crate::batch;
use crate::canvas::Rect;
use crate::x::keys;
use std::path::PathBuf;

pub const RESIZES: [&str; 6] = [
    "keep the size",
    "50%",
    "1920 wide",
    "1280 wide",
    "3840x2160 (4K)",
    "your own…",
];
pub const RESIZE_SPEC: [&str; 5] = ["", "50%", "1920", "1280", "3840x2160"];
pub const FORMATS: [&str; 6] = [
    "keep the format",
    "JPEG 90",
    "JPEG 80",
    "JPEG 70",
    "PNG",
    "WebP (lossless)",
];
pub const OUTS: [&str; 3] = [
    "a new folder (batch-date)",
    "beside the originals (-edited)",
    "replace the originals",
];

#[derive(Clone, Debug, PartialEq)]
pub struct BatchPanel {
    pub files: Vec<PathBuf>,
    pub row: usize,
    pub resize: usize,
    pub custom: String,
    pub format: usize,
    pub rename: Option<String>,
    pub strip: bool,
    pub upright: bool,
    pub out: usize,
}

impl BatchPanel {
    pub fn new(files: Vec<PathBuf>) -> Self {
        BatchPanel {
            files,
            row: 0,
            resize: 0,
            custom: "2000x2000".into(),
            format: 0,
            rename: None,
            strip: false,
            upright: false,
            out: 0,
        }
    }

    pub const ROWS: usize = 8;

    /// (label, value) for each row.
    pub fn rows(&self) -> Vec<(String, String)> {
        let resize = if self.resize == 5 {
            format!("{} (Enter changes)", self.custom)
        } else {
            RESIZES[self.resize].to_string()
        };
        vec![
            ("Size".into(), resize),
            ("Format".into(), FORMATS[self.format].into()),
            (
                "Names".into(),
                match &self.rename {
                    Some(p) => format!("{p} (Enter changes)"),
                    None => "keep the names (Enter: a pattern)".into(),
                },
            ),
            (
                "Location".into(),
                if self.strip {
                    "leave out GPS and camera details".into()
                } else {
                    "keep the details".into()
                },
            ),
            (
                "Upright".into(),
                if self.upright {
                    "write turned photos upright".into()
                } else {
                    "as they are".into()
                },
            ),
            ("Save to".into(), OUTS[self.out].into()),
            ("".into(), "Start (Enter)".into()),
            ("".into(), "Or: make one PDF of these pictures".into()),
        ]
    }

    pub fn spec(&self) -> batch::Spec {
        let resize = match self.resize {
            0 => None,
            5 => Some(self.custom.clone()),
            i => Some(RESIZE_SPEC[i].to_string()),
        };
        let format = match self.format {
            1 => Some(("jpg", 90)),
            2 => Some(("jpg", 80)),
            3 => Some(("jpg", 70)),
            4 => Some(("png", 90)),
            5 => Some(("webp", 90)),
            _ => None,
        };
        batch::Spec {
            resize,
            format,
            rename: self.rename.clone(),
            strip_location: self.strip,
            upright: self.upright,
            out: match self.out {
                1 => batch::Out::Beside,
                2 => batch::Out::Replace,
                _ => batch::Out::NewFolder,
            },
        }
    }

    fn change(&mut self, d: i64) {
        let cyc = |v: usize, n: usize| (v as i64 + d).rem_euclid(n as i64) as usize;
        match self.row {
            0 => self.resize = cyc(self.resize, RESIZES.len()),
            1 => self.format = cyc(self.format, FORMATS.len()),
            2 => {
                self.rename = match self.rename {
                    Some(_) => None,
                    None => Some("{name}-{n:3}".into()),
                }
            }
            3 => self.strip = !self.strip,
            4 => self.upright = !self.upright,
            5 => self.out = cyc(self.out, OUTS.len()),
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrintPanel {
    pub file: PathBuf,
    pub printers: Vec<String>,
    pub printer: usize,
    pub pages: String,
    pub copies: u32,
    pub row: usize,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Panel {
    Outline {
        sel: usize,
    },
    Annots {
        sel: usize,
    },
    Recent {
        items: Vec<crate::state::Recent>,
        sel: usize,
    },
    Tools {
        sel: usize,
    },
    Print(PrintPanel),
    Batch(BatchPanel),
}

impl Panel {
    /// Stays open when another file opens (recent files, batch).
    pub fn survives_open(&self) -> bool {
        matches!(self, Panel::Batch(_))
    }

    pub fn side(&self) -> bool {
        matches!(
            self,
            Panel::Outline { .. } | Panel::Annots { .. } | Panel::Recent { .. }
        )
    }
}

/// The PDF tools: key, what it does.
pub const TOOLS: [(char, &str); 8] = [
    (
        'o',
        "Make it searchable: read the text of scanned pages (Swedish, English)",
    ),
    ('c', "Make a smaller copy (large pictures scaled down)"),
    ('l', "Lock a copy with a password"),
    ('i', "Save every page as a picture (PNG)"),
    ('j', "Save every page as a picture (JPEG)"),
    ('r', "Redact every place found (Ctrl+F first)"),
    ('2', "Two pages side by side (2)"),
    ('p', "Print (Ctrl+P)"),
];

impl App {
    pub fn open_recent(&mut self) {
        let items = crate::state::recent();
        if items.is_empty() {
            self.flash("No recent files yet", false);
            return;
        }
        self.panel = Some(Panel::Recent { items, sel: 0 });
        self.dirty = true;
    }

    pub fn toggle_outline(&mut self) {
        if matches!(self.panel, Some(Panel::Outline { .. })) {
            self.panel = None;
            return;
        }
        let Doc::Pdf(d) = &self.doc else { return };
        let cur = self.current_page(d);
        let sel = d
            .model
            .as_ref()
            .and_then(|m| m.outline.iter().rposition(|e| e.page <= cur))
            .unwrap_or(0);
        if d.model.as_ref().is_some_and(|m| m.outline.is_empty()) {
            self.flash("This PDF has no outline (bookmarks)", false);
            return;
        }
        self.panel = Some(Panel::Outline { sel });
        self.dirty = true;
    }

    pub fn toggle_annots(&mut self) {
        if matches!(self.panel, Some(Panel::Annots { .. })) {
            self.panel = None;
            return;
        }
        if !matches!(self.doc, Doc::Pdf(_)) {
            return;
        }
        self.panel = Some(Panel::Annots { sel: 0 });
        self.want_words();
        self.dirty = true;
    }

    /// The model came: a panel waiting for it fills in.
    pub fn model_done(&mut self) {
        let Doc::Pdf(d) = &self.doc else { return };
        let Some(m) = &d.model else { return };
        match &mut self.panel {
            Some(Panel::Outline { .. }) if m.outline.is_empty() => {
                self.panel = None;
                self.flash("This PDF has no outline (bookmarks)", false);
            }
            Some(Panel::Annots { sel }) => *sel = (*sel).min(m.annots.len().saturating_sub(1)),
            _ => {}
        }
        self.dirty = true;
    }

    pub fn open_tools(&mut self) {
        if !matches!(self.doc, Doc::Pdf(_)) {
            return;
        }
        self.panel = Some(Panel::Tools { sel: 0 });
        self.dirty = true;
    }

    pub fn open_print(&mut self) {
        let (file, count) = match &self.doc {
            Doc::Pdf(d) => (d.src.clone(), d.info.pages.len()),
            Doc::Pic(d) => (d.path.clone(), 1),
            _ => return,
        };
        match crate::pdfops::printers() {
            Ok((printers, def)) => {
                let printer = def
                    .and_then(|d| printers.iter().position(|p| *p == d))
                    .unwrap_or(0);
                self.panel = Some(Panel::Print(PrintPanel {
                    file,
                    printers,
                    printer,
                    pages: "all".into(),
                    copies: 1,
                    row: 0,
                    count,
                }));
            }
            Err(e) => self.flash(&format!("Cannot print: {e}"), true),
        }
        self.dirty = true;
    }

    /// The batch panel for the marked pictures, else every picture here.
    pub fn open_batch(&mut self, files: Option<Vec<PathBuf>>) {
        let files = files.unwrap_or_else(|| {
            if self.marks.is_empty() {
                self.list
                    .iter()
                    .filter(|p| crate::picture::is_picture(p))
                    .cloned()
                    .collect()
            } else {
                self.marks.clone()
            }
        });
        if files.is_empty() {
            self.flash("No pictures for a batch here", false);
            return;
        }
        self.panel = Some(Panel::Batch(BatchPanel::new(files)));
        self.dirty = true;
    }

    /// M: mark the picture (for a batch), or unmark it.
    pub fn toggle_mark(&mut self, i: usize) {
        let Some(p) = self.list.get(i).cloned() else {
            return;
        };
        if !crate::picture::is_picture(&p) {
            return;
        }
        if let Some(k) = self.marks.iter().position(|m| *m == p) {
            self.marks.remove(k);
        } else {
            self.marks.push(p);
        }
        let n = self.marks.len();
        self.flash(
            &format!("{n} marked   M marks, Ctrl+A all, B batch, Esc keeps them"),
            false,
        );
    }

    pub fn mark_all(&mut self) {
        let all: Vec<PathBuf> = self
            .list
            .iter()
            .filter(|p| crate::picture::is_picture(p))
            .cloned()
            .collect();
        if self.marks.len() == all.len() {
            self.marks.clear();
            self.flash("None marked", false);
        } else {
            self.marks = all;
            let n = self.marks.len();
            self.flash(
                &format!("All {n} pictures marked; B opens the batch"),
                false,
            );
        }
    }

    // ------------------------------------------------------------ keys

    /// Keys while a panel is open; false lets the key go on to the view
    /// (only for the side panels, so the document can still be scrolled).
    pub fn panel_key(&mut self, sym: u32, ctrl: bool, shift: bool) -> bool {
        let Some(mut panel) = self.panel.take() else {
            return false;
        };
        self.dirty = true;
        let n = self.panel_len(&panel);
        let is_annots = matches!(panel, Panel::Annots { .. });
        let is_outline = matches!(panel, Panel::Outline { .. });
        let is_tools = matches!(panel, Panel::Tools { .. });
        let up = |s: &mut usize| *s = s.saturating_sub(1);
        let down = |s: &mut usize| *s = (*s + 1).min(n.saturating_sub(1));
        match &mut panel {
            Panel::Outline { sel }
            | Panel::Annots { sel }
            | Panel::Recent { sel, .. }
            | Panel::Tools { sel } => {
                match sym {
                    keys::ESCAPE => return true,
                    keys::UP => up(sel),
                    keys::DOWN => down(sel),
                    keys::PRIOR => *sel = sel.saturating_sub(10),
                    keys::NEXT => *sel = (*sel + 10).min(n.saturating_sub(1)),
                    keys::HOME => *sel = 0,
                    keys::END => *sel = n.saturating_sub(1),
                    keys::RETURN | keys::KP_ENTER => {
                        let i = *sel;
                        return self.panel_enter(panel, i);
                    }
                    keys::DELETE if is_annots => {
                        let i = *sel;
                        self.panel = Some(panel);
                        self.delete_annot(i);
                        return true;
                    }
                    // E or C: change a note's text or an annotation's comment.
                    0x65 | 0x63 if is_annots => {
                        let i = *sel;
                        self.panel = Some(panel);
                        self.edit_annot(i);
                        return true;
                    }
                    0x62 if is_outline => return true,
                    0x61 if is_annots => return true,
                    _ if is_tools => {
                        let ch = crate::app::keysym_char(sym).map(|c| c.to_ascii_lowercase());
                        if let Some(i) = TOOLS.iter().position(|t| Some(t.0) == ch) {
                            return self.panel_enter(panel, i);
                        }
                        if sym == 0x6d {
                            return true;
                        }
                    }
                    _ => {
                        // Other keys still scroll the document under a side panel.
                        self.panel = Some(panel);
                        return false;
                    }
                }
            }
            Panel::Print(pp) => match sym {
                keys::ESCAPE => return true,
                keys::UP => pp.row = pp.row.saturating_sub(1),
                keys::DOWN | 0xff09 => pp.row = (pp.row + 1).min(3),
                keys::LEFT | keys::RIGHT => {
                    let d: i64 = if sym == keys::LEFT { -1 } else { 1 };
                    match pp.row {
                        0 => {
                            pp.printer = (pp.printer as i64 + d)
                                .rem_euclid(pp.printers.len().max(1) as i64)
                                as usize
                        }
                        2 => pp.copies = (pp.copies as i64 + d).clamp(1, 99) as u32,
                        _ => {}
                    }
                }
                keys::RETURN | keys::KP_ENTER => {
                    let pp = pp.clone();
                    self.print(pp);
                    return true;
                }
                keys::BACKSPACE if pp.row == 1 => {
                    pp.pages.pop();
                }
                _ => {
                    if let Some(c) = crate::app::keysym_char(sym) {
                        if pp.row == 1 && (c.is_ascii_digit() || matches!(c, '-' | ',' | ' ')) {
                            if pp.pages == "all" {
                                pp.pages.clear();
                            }
                            pp.pages.push(c);
                        } else if pp.row == 2 && c.is_ascii_digit() {
                            let v = format!("{}{c}", if pp.copies == 1 { 0 } else { pp.copies });
                            pp.copies = v.parse::<u32>().unwrap_or(1).clamp(1, 99);
                        }
                    }
                }
            },
            Panel::Batch(bp) => match sym {
                keys::ESCAPE => {
                    return true;
                }
                keys::UP => bp.row = bp.row.saturating_sub(1),
                keys::DOWN | 0xff09 => bp.row = (bp.row + 1).min(BatchPanel::ROWS - 1),
                keys::LEFT => bp.change(-1),
                keys::RIGHT | 0x20 => bp.change(1),
                keys::RETURN | keys::KP_ENTER => {
                    let row = bp.row;
                    match row {
                        0 if bp.resize == 5 => {
                            let t = bp.custom.clone();
                            self.panel = Some(panel);
                            self.ask_with(
                                Ask::BatchValue(0),
                                "Size: 50%, 1920x1080 (fits within) or a width:",
                                t,
                            );
                            return true;
                        }
                        0 => {
                            bp.resize = 5;
                        }
                        2 => {
                            let t = bp.rename.clone().unwrap_or_else(|| "{name}-{n:3}".into());
                            self.panel = Some(panel);
                            self.ask_with(
                                Ask::BatchValue(2),
                                "Names ({name} old name, {n} or {n:3} a count, {date} the day taken):",
                                t,
                            );
                            return true;
                        }
                        6 => {
                            let bp = bp.clone();
                            if bp.out == 2 {
                                self.panel = Some(Panel::Batch(bp));
                                self.ask(
                                    Ask::BatchReplace,
                                    "Replace the original pictures? They cannot be brought back. Y replaces, Esc keeps them",
                                );
                            } else {
                                self.start_batch(bp);
                            }
                            return true;
                        }
                        7 => {
                            let files = bp.files.clone();
                            self.start_topdf(files);
                            return true;
                        }
                        _ => bp.change(1),
                    }
                }
                _ => {
                    let _ = (ctrl, shift);
                }
            },
        }
        self.panel = Some(panel);
        true
    }

    fn panel_len(&self, p: &Panel) -> usize {
        let model = match &self.doc {
            Doc::Pdf(d) => d.model.as_ref(),
            _ => None,
        };
        match p {
            Panel::Outline { .. } => model.map_or(0, |m| m.outline.len()),
            Panel::Annots { .. } => model.map_or(0, |m| m.annots.len()),
            Panel::Recent { items, .. } => items.len(),
            Panel::Tools { .. } => TOOLS.len(),
            Panel::Print(_) => 4,
            Panel::Batch(_) => BatchPanel::ROWS,
        }
    }

    /// Enter (or a click) on row `i`.
    fn panel_enter(&mut self, panel: Panel, i: usize) -> bool {
        match panel {
            Panel::Outline { .. } => {
                let Doc::Pdf(d) = &self.doc else { return true };
                if let Some(e) = d.model.as_ref().and_then(|m| m.outline.get(i)) {
                    let page = e.page;
                    self.scroll_to_page(page);
                }
                self.panel = Some(Panel::Outline { sel: i });
            }
            Panel::Annots { .. } => {
                self.show_annot(i);
                self.panel = Some(Panel::Annots { sel: i });
            }
            Panel::Recent { items, .. } => {
                if let Some(r) = items.get(i) {
                    let p = r.path.clone();
                    if self.doc.path() == Some(&p) {
                        return true;
                    }
                    if self.modified_doc() {
                        self.flash("Save or undo the changes first", true);
                        self.panel = Some(Panel::Recent { items, sel: i });
                        return true;
                    }
                    self.gallery = false;
                    self.open_paths(vec![p]);
                    self.refit();
                }
            }
            Panel::Tools { .. } => match TOOLS.get(i).map(|t| t.0) {
                Some('o') => self.start_ocr(),
                Some('c') => self.start_compress(),
                Some('l') => self.ask(Ask::Lock, "Password for the locked copy:"),
                Some('i') => self.start_to_images(true),
                Some('j') => self.start_to_images(false),
                Some('r') => self.redact_found(),
                Some('2') => self.toggle_spread(),
                Some('p') => self.open_print(),
                _ => {}
            },
            other => self.panel = Some(other),
        }
        true
    }

    fn print(&mut self, pp: PrintPanel) {
        let Some(printer) = pp.printers.get(pp.printer).cloned() else {
            return;
        };
        let Some(range) = crate::pdfops::page_list(&pp.pages, pp.count) else {
            self.flash(
                &format!("Pages: all, 3, 2-5 or 1,4 (1 to {})", pp.count),
                true,
            );
            self.panel = Some(Panel::Print(pp));
            return;
        };
        let unsaved = match &self.doc {
            Doc::Pdf(d) => !d.stamps.is_empty() || d.fields_changed() || !d.redactions.is_empty(),
            Doc::Pic(d) => d.modified,
            _ => false,
        };
        let file = match &self.doc {
            Doc::Pic(d) if d.modified => {
                let tmp = crate::pdfops::temp_file("print", "png");
                if let Err(e) = crate::picture::save(&d.image, &tmp) {
                    self.flash(&format!("Not printed: {e}"), true);
                    return;
                }
                tmp
            }
            _ => pp.file.clone(),
        };
        let copies = pp.copies;
        let label = format!("Printing on {printer}");
        self.task = Some(crate::jobs::Task::spawn(&label, move |_, _| {
            let id = crate::pdfops::print(&file, &printer, range.as_deref(), copies);
            if file.starts_with(crate::pdfops::temp_dir()) {
                // CUPS has its own copy once lp is done.
                let _ = std::fs::remove_file(&file);
            }
            let id = id?;
            Ok(crate::jobs::TaskOut {
                message: format!(
                    "Sent to {printer} ({}){}",
                    id.trim_start_matches("request id is ")
                        .split(' ')
                        .next()
                        .unwrap_or(""),
                    if unsaved {
                        "; unsaved changes are not in the print"
                    } else {
                        ""
                    }
                ),
                ..Default::default()
            })
        }));
        self.dirty = true;
    }

    // ------------------------------------------------------------ mouse

    /// A click in a panel: true when it was in one.
    pub fn panel_click(&mut self, x: i32, y: i32) -> bool {
        let Some(panel) = &self.panel else {
            return false;
        };
        let r = self.panel_rect(panel);
        if !r.contains(x, y) {
            if panel.side() {
                return false;
            }
            self.panel = None;
            return true;
        }
        let hit = self
            .panel_hits
            .iter()
            .find(|(r, _)| r.contains(x, y))
            .map(|h| h.1);
        if let Some(i) = hit {
            let mut p = self.panel.take().unwrap();
            match &mut p {
                Panel::Outline { sel }
                | Panel::Annots { sel }
                | Panel::Recent { sel, .. }
                | Panel::Tools { sel } => *sel = i,
                Panel::Print(pp) => pp.row = i,
                Panel::Batch(bp) => bp.row = i,
            }
            match p {
                Panel::Print(_) | Panel::Batch(_) => self.panel = Some(p),
                _ => {
                    self.panel_enter(p, i);
                }
            }
        }
        self.dirty = true;
        true
    }

    pub fn panel_scroll(&mut self, up: bool) -> bool {
        let Some(panel) = &self.panel else {
            return false;
        };
        let r = self.panel_rect(panel);
        if !r.contains(self.mouse.0, self.mouse.1) {
            return false;
        }
        let n = self.panel_len(panel);
        if let Some(Panel::Outline { sel } | Panel::Annots { sel } | Panel::Recent { sel, .. }) =
            &mut self.panel
        {
            *sel = if up {
                sel.saturating_sub(3)
            } else {
                (*sel + 3).min(n.saturating_sub(1))
            };
        }
        self.dirty = true;
        true
    }

    // ------------------------------------------------------------ drawing

    pub fn panel_rect(&self, panel: &Panel) -> Rect {
        let v = self.full_view();
        let size = self.ui.size(self.font_px);
        let lh = size.height + 6;
        if panel.side() {
            let w = self.side_w().max((v.w / 3).clamp(260.min(v.w / 2), 460));
            return Rect::new(v.x, v.y, w, v.h);
        }
        let rows = match panel {
            Panel::Tools { .. } => TOOLS.len() as i32,
            Panel::Print(_) => 4,
            Panel::Batch(_) => BatchPanel::ROWS as i32 + 1,
            _ => 8,
        };
        let w = (v.w - 40).min(720);
        let h = (rows * lh + 3 * lh + 16).min(v.h - 20);
        Rect::new(v.x + (v.w - w) / 2, v.y + (v.h - h) / 2, w, h)
    }

    pub fn draw_panel(&mut self) {
        let Some(panel) = self.panel.clone() else {
            return;
        };
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        let lh = size.height + 6;
        let r = self.panel_rect(&panel);
        self.panel_hits.clear();
        if panel.side() {
            self.cv.fill(r, p.background);
            self.cv
                .fill(Rect::new(r.x + r.w - 1, r.y, 1, r.h), p.border);
        } else {
            self.cv.tint(
                Rect::new(0, 0, self.cv.tile.w, self.cv.tile.h),
                0x000000,
                90,
            );
            self.panel_card(r);
        }
        let (title, hint) = match &panel {
            Panel::Outline { .. } => ("Outline", "Enter goes there   Esc closes"),
            Panel::Annots { .. } => (
                "Notes and marks",
                "Enter shows   E changes the text   Delete removes   Esc",
            ),
            Panel::Recent { .. } => ("Recent files", "Enter opens   Esc closes"),
            Panel::Tools { .. } => ("PDF tools", "A key or Enter   Esc closes"),
            Panel::Print(_) => (
                "Print",
                "Up Down choose   Left Right change   Enter prints   Esc",
            ),
            Panel::Batch(_) => (
                "Batch",
                "Up Down choose   Left Right change   Enter   Esc closes",
            ),
        };
        let title_full = match &panel {
            Panel::Batch(bp) => format!(
                "{title}: {} picture{}",
                bp.files.len(),
                if bp.files.len() == 1 { "" } else { "s" }
            ),
            _ => title.to_string(),
        };
        self.ui.draw(
            &mut self.cv,
            r.x + 14,
            r.y + 10,
            &title_full,
            size,
            p.mark(),
        );
        let top = r.y + 10 + lh + 4;
        let bottom = r.y + r.h - lh - 6;
        let hint = self.ui.ellipsize(hint, size, r.w - 28);
        self.ui
            .draw(&mut self.cv, r.x + 14, bottom + 4, &hint, size, p.muted);
        let rows_fit = ((bottom - top) / lh).max(1) as usize;
        // (text, right text, selected, warn)
        let mut rows: Vec<(String, String, bool, bool)> = Vec::new();
        let sel_row;
        let model = match &self.doc {
            Doc::Pdf(d) => d.model.clone(),
            _ => None,
        };
        match &panel {
            Panel::Outline { sel } => {
                sel_row = *sel;
                match &model {
                    None => rows.push(("reading…".into(), String::new(), false, false)),
                    Some(m) => {
                        for (k, e) in m.outline.iter().enumerate() {
                            rows.push((
                                format!("{}{}", "  ".repeat(e.level.min(6)), e.title),
                                (e.page + 1).to_string(),
                                k == *sel,
                                false,
                            ));
                        }
                    }
                }
            }
            Panel::Annots { sel } => {
                sel_row = *sel;
                match &model {
                    None => rows.push(("reading…".into(), String::new(), false, false)),
                    Some(m) if m.annots.is_empty() => rows.push((
                        "None yet: H highlight, U underline, N note, Shift+D draw".into(),
                        String::new(),
                        false,
                        false,
                    )),
                    Some(m) => {
                        let words = match &self.doc {
                            Doc::Pdf(d) => d.words.clone(),
                            _ => None,
                        };
                        for (k, a) in m.annots.iter().enumerate() {
                            let what = if !a.contents.is_empty() {
                                a.contents.replace('\n', " ")
                            } else {
                                words
                                    .as_ref()
                                    .and_then(|w| w.get(a.page))
                                    .map(|ws| {
                                        ws.iter()
                                            .filter(|w| {
                                                let cx = (w.b[0] + w.b[2]) / 2.0;
                                                let cy = (w.b[1] + w.b[3]) / 2.0;
                                                cx >= a.rect[0]
                                                    && cx <= a.rect[2]
                                                    && cy >= a.rect[1]
                                                    && cy <= a.rect[3]
                                            })
                                            .map(|w| w.text.as_str())
                                            .collect::<Vec<_>>()
                                            .join(" ")
                                    })
                                    .filter(|t| !t.is_empty())
                                    .map(|t| format!("\u{201c}{t}\u{201d}"))
                                    .unwrap_or_default()
                            };
                            rows.push((
                                format!("{}  {what}", a.label()),
                                format!("p. {}", a.page + 1),
                                k == *sel,
                                false,
                            ));
                        }
                    }
                }
            }
            Panel::Recent { items, sel } => {
                sel_row = *sel;
                let home = crate::files::home();
                for (k, it) in items.iter().enumerate() {
                    let dir = it
                        .path
                        .parent()
                        .map(|d| {
                            d.strip_prefix(&home)
                                .map(|r| format!("~/{}", r.display()))
                                .unwrap_or_else(|_| d.display().to_string())
                        })
                        .unwrap_or_default();
                    let page = if crate::picture::is_pdf(&it.path) && it.page > 0 {
                        format!("p. {}  ", it.page + 1)
                    } else {
                        String::new()
                    };
                    rows.push((name_of(&it.path), format!("{page}{dir}"), k == *sel, false));
                }
            }
            Panel::Tools { sel } => {
                sel_row = *sel;
                let found = self.find.as_ref().is_some_and(|f| !f.hits.is_empty());
                for (k, (key, what)) in TOOLS.iter().enumerate() {
                    let off = *key == 'r' && !found;
                    rows.push((
                        format!("{}   {what}", key.to_ascii_uppercase()),
                        String::new(),
                        k == *sel,
                        off,
                    ));
                }
            }
            Panel::Print(pp) => {
                sel_row = pp.row;
                let printer = pp.printers.get(pp.printer).cloned().unwrap_or_default();
                let n = pp.printers.len();
                rows.push((
                    format!(
                        "Printer    {printer}{}",
                        if n > 1 {
                            format!("   ({} of {n})", pp.printer + 1)
                        } else {
                            String::new()
                        }
                    ),
                    String::new(),
                    pp.row == 0,
                    false,
                ));
                rows.push((
                    format!("Pages      {}", pp.pages),
                    format!("1 to {}", pp.count),
                    pp.row == 1,
                    false,
                ));
                rows.push((
                    format!("Copies     {}", pp.copies),
                    String::new(),
                    pp.row == 2,
                    false,
                ));
                rows.push(("Print".into(), String::new(), pp.row == 3, false));
            }
            Panel::Batch(bp) => {
                sel_row = bp.row;
                for (k, (label, value)) in bp.rows().into_iter().enumerate() {
                    let warn = k == 5 && bp.out == 2;
                    let text = if label.is_empty() {
                        value
                    } else {
                        format!("{label:<10} {value}")
                    };
                    rows.push((text, String::new(), k == bp.row, warn));
                }
            }
        }
        let first = sel_row
            .saturating_sub(rows_fit.saturating_sub(1).min(rows_fit / 2 + 1))
            .min(rows.len().saturating_sub(rows_fit));
        let first = if rows.len() <= rows_fit { 0 } else { first };
        for (k, (text, right, sel, warn)) in rows.iter().enumerate().skip(first).take(rows_fit) {
            let y = top + (k - first) as i32 * lh;
            let row = Rect::new(r.x + 6, y - 3, r.w - 12, lh);
            self.panel_hits.push((row, k));
            if *sel {
                self.cv.fill(row, p.selected);
                self.cv.fill(Rect::new(row.x, row.y, 3, row.h), p.mark());
            }
            let rw = self.ui.width(right, size);
            let t = self.ui.ellipsize(text, size, r.w - 40 - rw);
            // In the tools a row that cannot be used now is muted; in the
            // batch "replace the originals" is a warning.
            let color = match (*warn, matches!(panel, Panel::Tools { .. })) {
                (true, true) => p.muted,
                (true, false) => p.warning,
                _ => p.foreground,
            };
            self.ui.draw(&mut self.cv, r.x + 16, y, &t, size, color);
            self.ui
                .draw(&mut self.cv, r.x + r.w - 16 - rw, y, right, size, p.muted);
        }
    }

    fn panel_card(&mut self, r: Rect) {
        let p = self.pal;
        self.cv.fill(
            Rect::new(r.x + 4, r.y + 4, r.w, r.h),
            crate::theme::blend(p.background, 0x000000, 0.6),
        );
        self.cv.fill(r, p.background);
        self.cv.frame(r, p.border, 1);
        self.cv.fill(Rect::new(r.x, r.y, r.w, 2), p.mark());
    }

    /// The bar along the bottom while a task runs: what, how far, Esc.
    pub fn task_status(&self) -> Option<(String, f64)> {
        let t = self.task.as_ref()?;
        let frac = if t.total > 0 {
            t.done as f64 / t.total as f64
        } else {
            0.0
        };
        let mut s = t.label.clone();
        if t.total > 0 {
            s.push_str(&format!("   {} of {}", t.done.min(t.total), t.total));
        }
        if !t.step.is_empty() {
            s.push_str(&format!("   {}", t.step));
        }
        Some((s, frac))
    }

    pub fn modified_doc(&self) -> bool {
        match &self.doc {
            Doc::Pic(d) => d.modified,
            Doc::Pdf(d) => d.modified(),
            _ => false,
        }
    }
}
