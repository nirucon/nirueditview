//! What the window does with the new tools: annotations written to a
//! working copy (undone by cutting it back), redaction, links, two pages
//! side by side, the tasks that run in the background (OCR, a smaller
//! copy, a locked copy, pages to pictures, a batch, pictures to a PDF),
//! and on pictures the watermark and the colour picker.
use crate::annots::{self, Op};
use crate::app::{name_of, App, Ask, Doc, Drag, PdfAct, PdfDoc, Tool, MARKS};
use crate::canvas::{Draw, Rect};
use crate::jobs::{Task, TaskOut};
use crate::pdfmodel::Target;
use crate::{pdf, pdfops, picture};
use std::path::{Path, PathBuf};

impl App {
    fn pdf_doc(&self) -> Option<&PdfDoc> {
        match &self.doc {
            Doc::Pdf(d) => Some(d),
            _ => None,
        }
    }

    fn pdf_doc_mut(&mut self) -> Option<&mut PdfDoc> {
        match &mut self.doc {
            Doc::Pdf(d) => Some(d),
            _ => None,
        }
    }

    // ------------------------------------------------------------ annotations

    /// Write one annotation change to the working copy (made from the PDF
    /// the first time), so Poppler draws it and other viewers will.
    pub fn annot_op(&mut self, op: Op, page: Option<usize>) -> bool {
        let Some(d) = self.pdf_doc_mut() else {
            return false;
        };
        if d.hist.is_empty() && !d.temps.contains(&d.src) {
            let work = pdfops::temp_file("work", "pdf");
            if let Err(e) = std::fs::copy(&d.src, &work) {
                let m = format!("Cannot annotate: {e}");
                self.flash(&m, true);
                return false;
            }
            d.temps.push(work.clone());
            d.src = work;
        }
        let len = std::fs::metadata(&d.src).map(|m| m.len()).unwrap_or(0);
        let r = annots::apply(&d.src, &d.info.pages, &op);
        match r {
            Ok(()) => {
                d.hist.push(len);
                d.clear_redo();
                d.acts.push(PdfAct::Annot);
                d.gen += 1;
                match page {
                    Some(p) => {
                        d.pages.remove(&p);
                    }
                    None => d.pages.clear(),
                }
                d.model_asked = false;
                self.dirty = true;
                true
            }
            Err(e) => {
                self.flash(&format!("Not done: {e}"), true);
                false
            }
        }
    }

    /// H, U, Shift+X: mark the text chosen at once, else take the tool and
    /// mark what is dragged over next.
    pub fn markup_key(&mut self, tool: Tool) {
        if self.text_sel.is_some() && self.want_words() && self.apply_markup(tool) {
            self.text_sel = None;
            return;
        }
        self.want_words();
        self.set_pdf_tool(tool);
    }

    pub fn set_pdf_tool(&mut self, t: Tool) {
        self.tool = if self.tool == t { Tool::None } else { t };
        self.placing = None;
        if self.tool == Tool::None {
            self.flash("Done", false);
            return;
        }
        let extra = if self.tool.annotates() {
            format!("   K colour ({})", MARKS[self.mark_ink].1)
        } else {
            String::new()
        };
        let m = format!("{}{extra}   Esc done", self.tool.label());
        self.flash(&m, false);
    }

    /// The words chosen, marked with `tool`'s kind.
    pub fn apply_markup(&mut self, tool: Tool) -> bool {
        let Some(kind) = tool.markup() else {
            return false;
        };
        let Some((page, a, b)) = self.sel_range() else {
            return false;
        };
        let Some(ws) = self
            .pdf_doc()
            .and_then(|d| d.words.as_ref())
            .and_then(|w| w.get(page))
        else {
            return false;
        };
        let boxes = annots::line_boxes(&ws[a..=b]);
        if boxes.is_empty() {
            return false;
        }
        let new = annots::New::Markup {
            kind,
            page,
            boxes,
            color: if kind == annots::Markup::Highlight {
                MARKS[self.mark_ink].0
            } else {
                // Lines are drawn darker than a highlight.
                let c = MARKS[self.mark_ink].0;
                if self.mark_ink == 0 {
                    [0.85, 0.15, 0.1]
                } else {
                    [c[0] * 0.75, c[1] * 0.75, c[2] * 0.75]
                }
            },
            comment: String::new(),
        };
        if self.annot_op(Op::Add(new), Some(page)) {
            let what = match kind {
                annots::Markup::Highlight => "Highlighted",
                annots::Markup::Underline => "Underlined",
                annots::Markup::StrikeOut => "Struck out",
            };
            self.flash(
                &format!("{what}; A lists notes and marks, Ctrl+Z undoes, Ctrl+S saves a copy"),
                false,
            );
            return true;
        }
        false
    }

    pub fn add_note(&mut self, page: usize, u: f64, v: f64, text: String) {
        let new = annots::New::Note {
            page,
            u,
            v,
            text,
            color: MARKS[self.mark_ink].0,
        };
        if self.annot_op(Op::Add(new), Some(page)) {
            self.flash("Note added; click it to change it, A lists them", false);
        }
    }

    /// The annotation at a point of the screen (the topmost).
    pub fn annot_at(&self, x: i32, y: i32) -> Option<crate::pdfmodel::Annot> {
        let d = self.pdf_doc()?;
        let (page, u, v) = self.page_at(d, x, y)?;
        let m = d.model.as_ref()?;
        let pad = 2.0 / self.zoom;
        m.annots
            .iter()
            .rev()
            .find(|a| {
                a.page == page
                    && u >= a.rect[0] - pad
                    && u <= a.rect[2] + pad
                    && v >= a.rect[1] - pad
                    && v <= a.rect[3] + pad
            })
            .cloned()
    }

    pub fn show_annot(&mut self, i: usize) {
        let Some(a) = self
            .pdf_doc()
            .and_then(|d| d.model.as_ref())
            .and_then(|m| m.annots.get(i))
            .cloned()
        else {
            return;
        };
        self.show_place(a.page, Some(a.rect[1]));
    }

    /// Scroll to page `page`, `v` points down it (a third from the top).
    pub fn show_place(&mut self, page: usize, v: Option<f64>) {
        let Some(d) = self.pdf_doc() else { return };
        let page = page.min(d.tops.len().saturating_sub(1));
        let top = d.tops[page] + v.unwrap_or(0.0);
        let vh = self.view().h as f64;
        self.scroll = if v.is_some() {
            top * self.zoom + 20.0 - vh / 3.0
        } else {
            d.tops[page] * self.zoom
        };
        self.fit = false;
        self.clamp_pan();
        self.dirty = true;
    }

    pub fn delete_annot(&mut self, i: usize) {
        let Some(a) = self
            .pdf_doc()
            .and_then(|d| d.model.as_ref())
            .and_then(|m| m.annots.get(i))
            .cloned()
        else {
            return;
        };
        if self.annot_op(Op::Delete(a.id), Some(a.page)) {
            if let Some(d) = self.pdf_doc_mut() {
                if let Some(m) = &mut d.model {
                    m.annots.retain(|x| x.id != a.id);
                }
            }
            self.flash(
                &format!("{} removed; Ctrl+Z brings it back", a.label()),
                false,
            );
        }
    }

    pub fn edit_annot(&mut self, i: usize) {
        let Some(a) = self
            .pdf_doc()
            .and_then(|d| d.model.as_ref())
            .and_then(|m| m.annots.get(i))
            .cloned()
        else {
            return;
        };
        let label = if a.kind == "Text" {
            "Note:".to_string()
        } else {
            format!("Comment on the {}:", a.label().to_lowercase())
        };
        self.ask_with(Ask::Comment(a.id), &label, a.contents.clone());
    }

    pub fn comment_submit(&mut self, id: lopdf::ObjectId, text: &str) {
        if self.annot_op(Op::Comment(id, text.to_string()), None) {
            if let Some(d) = self.pdf_doc_mut() {
                if let Some(m) = &mut d.model {
                    if let Some(a) = m.annots.iter_mut().find(|a| a.id == id) {
                        a.contents = text.to_string();
                    }
                }
            }
            self.flash("Changed; Ctrl+S saves a copy", false);
        }
    }

    /// Ctrl+Z on a PDF: the last stamp, annotation or redaction area.
    pub fn pdf_undo(&mut self) {
        self.stop_edit(false);
        let Some(d) = self.pdf_doc_mut() else { return };
        match d.acts.pop() {
            Some(PdfAct::Fill) => {
                self.undo_fill();
                return;
            }
            Some(PdfAct::Redact) => {
                d.redactions.pop();
            }
            Some(PdfAct::Annot) => {
                let Some(len) = d.hist.pop() else { return };
                let Ok(all) = std::fs::read(&d.src) else {
                    return;
                };
                let cut = (len as usize).min(all.len());
                d.redo.push(all[cut..].to_vec());
                d.redo_acts.push(PdfAct::Annot);
                if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&d.src) {
                    let _ = f.set_len(len);
                }
                d.gen += 1;
                d.pages.clear();
                d.model_asked = false;
            }
            None => {
                self.flash("Nothing to undo", false);
                return;
            }
        }
        self.dirty = true;
    }

    pub fn pdf_redo(&mut self) {
        self.stop_edit(false);
        let Some(d) = self.pdf_doc_mut() else { return };
        match d.redo_acts.pop() {
            Some(PdfAct::Fill) => {
                self.redo_fill();
                return;
            }
            Some(PdfAct::Annot) => {}
            _ => {
                self.flash("Nothing to redo", false);
                return;
            }
        }
        let Some(tail) = d.redo.pop() else {
            self.flash("Nothing to redo", false);
            return;
        };
        let len = std::fs::metadata(&d.src).map(|m| m.len()).unwrap_or(0);
        use std::io::Write;
        let ok = std::fs::OpenOptions::new()
            .append(true)
            .open(&d.src)
            .and_then(|mut f| f.write_all(&tail))
            .is_ok();
        if ok {
            d.hist.push(len);
            d.acts.push(PdfAct::Annot);
            d.gen += 1;
            d.pages.clear();
            d.model_asked = false;
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------ links

    pub fn link_at(&self, x: i32, y: i32) -> Option<crate::pdfmodel::Link> {
        let d = self.pdf_doc()?;
        let (page, u, v) = self.page_at(d, x, y)?;
        d.model
            .as_ref()?
            .links
            .iter()
            .find(|l| {
                l.page == page
                    && u >= l.rect[0]
                    && u <= l.rect[2]
                    && v >= l.rect[1]
                    && v <= l.rect[3]
            })
            .cloned()
    }

    /// Where the link under the pointer goes, shown in the bottom bar.
    pub fn hover_at(&mut self, x: i32, y: i32) {
        let h = self.link_at(x, y).map(|l| match l.target {
            Target::Uri(u) => format!("Link: {u}"),
            Target::Page(p, _) => format!("Link to page {}", p + 1),
        });
        if h != self.hover {
            self.hover = h;
            self.dirty = true;
        }
    }

    /// Follow the link at a click: a page here, or a web or mail address
    /// in the browser (xdg-open). True when there was one.
    pub fn follow_link(&mut self, x: i32, y: i32) -> bool {
        let Some(l) = self.link_at(x, y) else {
            return false;
        };
        match l.target {
            Target::Page(p, v) => {
                self.show_place(p, v);
                self.flash(
                    &format!("Page {}; Backspace or PgUp goes back", p + 1),
                    false,
                );
            }
            Target::Uri(u) => {
                let lower = u.to_ascii_lowercase();
                if lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower.starts_with("mailto:")
                {
                    let r = std::process::Command::new("xdg-open")
                        .arg(&u)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn();
                    match r {
                        Ok(mut c) => {
                            std::thread::spawn(move || {
                                let _ = c.wait();
                            });
                            self.flash(&format!("Opening {u}"), false);
                        }
                        Err(e) => self.flash(&format!("Cannot open {u}: {e}"), true),
                    }
                } else {
                    self.flash(
                        &format!("Not opened (only web and mail links are): {u}"),
                        true,
                    );
                }
            }
        }
        true
    }

    // ------------------------------------------------------------ drags

    pub fn pdf_press(&mut self, x: i32, y: i32) -> bool {
        let Some(d) = self.pdf_doc() else {
            return false;
        };
        let Some((page, u, v)) = self.page_at(d, x, y) else {
            return false;
        };
        match self.tool {
            t if t.markup().is_some() => {
                self.start_select(page, u, v);
                true
            }
            Tool::Note => {
                self.ask(Ask::Note { page, u, v }, "Note:");
                true
            }
            Tool::Draw => {
                self.drag = Drag::PdfLine {
                    page,
                    points: vec![(u, v)],
                };
                true
            }
            Tool::Redact => {
                self.drag = Drag::PdfRect {
                    page,
                    a: (u, v),
                    b: (u, v),
                };
                true
            }
            _ => false,
        }
    }

    /// The pointer moved during an ink line or a redaction box.
    pub fn pdf_motion(&mut self, x: i32, y: i32) {
        let page = match &self.drag {
            Drag::PdfLine { page, .. } | Drag::PdfRect { page, .. } => *page,
            _ => return,
        };
        let Some(d) = self.pdf_doc() else { return };
        let (px, py, pw, ph) = self.page_rect(d, page);
        let z = self.zoom;
        let u = ((x as f64 - px) / z).clamp(0.0, pw / z);
        let v = ((y as f64 - py) / z).clamp(0.0, ph / z);
        match &mut self.drag {
            Drag::PdfLine { points, .. } => {
                if points
                    .last()
                    .is_none_or(|l| (l.0 - u).abs() + (l.1 - v).abs() > 0.8 / z)
                {
                    points.push((u, v));
                }
            }
            Drag::PdfRect { b, .. } => *b = (u, v),
            _ => {}
        }
        self.dirty = true;
    }

    /// The end of a PDF drag: true when it was one of the new tools'.
    pub fn pdf_release(&mut self) -> bool {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::PdfLine { page, points } => {
                if points.len() > 1 {
                    let width = (self.width / 2.0).clamp(0.5, 12.0);
                    let new = annots::New::Ink {
                        page,
                        strokes: vec![points],
                        color: MARKS[self.mark_ink].0,
                        width,
                    };
                    self.annot_op(Op::Add(new), Some(page));
                }
                true
            }
            Drag::PdfRect { page, a, b } => {
                let r = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
                if r[2] - r[0] > 2.0 && r[3] - r[1] > 2.0 {
                    if let Some(d) = self.pdf_doc_mut() {
                        d.redactions.push((page, r));
                        d.acts.push(PdfAct::Redact);
                        let n = d.redactions.len();
                        self.flash(
                            &format!(
                                "{n} area{} to remove; Ctrl+S saves a redacted copy, Ctrl+Z undoes",
                                if n == 1 { "" } else { "s" }
                            ),
                            false,
                        );
                    }
                }
                true
            }
            other => {
                self.drag = other;
                false
            }
        }
    }

    /// R with text chosen: its words become redaction areas; without, the
    /// redaction tool.
    pub fn redact_key(&mut self) {
        if let Some((page, a, b)) = self.sel_range() {
            let boxes: Vec<[f64; 4]> = self
                .pdf_doc()
                .and_then(|d| d.words.as_ref())
                .and_then(|w| w.get(page))
                .map(|ws| ws[a..=b].iter().map(|w| w.b).collect())
                .unwrap_or_default();
            if let Some(d) = self.pdf_doc_mut() {
                for bx in boxes {
                    d.redactions.push((page, bx));
                    d.acts.push(PdfAct::Redact);
                }
            }
            self.text_sel = None;
            self.flash("Marked to remove; Ctrl+S saves a redacted copy", false);
            return;
        }
        self.set_pdf_tool(Tool::Redact);
    }

    /// Every place found (Ctrl+F) becomes a redaction area.
    pub fn redact_found(&mut self) {
        let hits = self
            .find
            .as_ref()
            .map(|f| f.hits.clone())
            .unwrap_or_default();
        if hits.is_empty() {
            self.flash(
                "Find the text first (Ctrl+F), then M and R remove every place",
                false,
            );
            return;
        }
        let n = hits.len();
        if let Some(d) = self.pdf_doc_mut() {
            for h in hits {
                for b in h.boxes {
                    d.redactions.push((h.page, b));
                    d.acts.push(PdfAct::Redact);
                }
            }
        }
        self.flash(
            &format!(
                "{n} place{} marked to remove; Ctrl+S saves a redacted copy",
                if n == 1 { "" } else { "s" }
            ),
            false,
        );
    }

    pub fn toggle_spread(&mut self) {
        let Some(d) = self.pdf_doc() else { return };
        let cur = self.current_page(d);
        let Some(d) = self.pdf_doc_mut() else { return };
        d.spread = !d.spread;
        let on = d.spread;
        d.relayout();
        self.fit = true;
        self.refit();
        self.scroll_to_page(cur);
        self.flash(
            if on {
                "Two pages side by side; 2 again for one"
            } else {
                "One page at a time"
            },
            false,
        );
    }

    // ------------------------------------------------------------ saving

    /// Ctrl+S on a PDF: pages, redaction, or a copy with what was added.
    pub fn save_pdf(&mut self) -> bool {
        let Some(d) = self.pdf_doc() else {
            return false;
        };
        if d.plan_changed() {
            return self.save_pages();
        }
        if !d.redactions.is_empty() {
            let mut pages: Vec<usize> = d.redactions.iter().map(|r| r.0 + 1).collect();
            pages.sort_unstable();
            pages.dedup();
            let list: Vec<String> = pages.iter().map(|p| p.to_string()).collect();
            let what = if pages.len() == 1 {
                format!("Page {} becomes a picture", list[0])
            } else {
                format!("Pages {} become pictures", list.join(", "))
            };
            let ocr = if pdfops::ocr_langs().is_ok() {
                " (its text is read again by OCR)"
            } else {
                ""
            };
            let m = format!(
                "Remove {} area{} for real? {what}{ocr}. Y removes, Esc waits",
                d.redactions.len(),
                if d.redactions.len() == 1 { "" } else { "s" },
            );
            self.ask(Ask::Redact, &m);
            return false;
        }
        if d.stamps.is_empty() && !d.fields_changed() && !d.annotated() {
            let m = if self.pages_view {
                "No page changes yet: R turns, Delete removes, Shift+arrows move"
            } else {
                "Nothing added yet: S signature, T text, H highlight, N note, R redact"
            };
            self.flash(m, false);
            return false;
        }
        if !d.stamps.is_empty() || d.fields_changed() {
            return self.save_filled(false);
        }
        let to = pdf::copy_path(&d.path, "annotated");
        let r = write_copy(d, &to);
        match r {
            Ok(()) => {
                let pw = d.password.clone();
                if let Some(d) = self.pdf_doc_mut() {
                    d.discard();
                }
                if let Some(pw) = pw {
                    self.passwords.insert(to.clone(), pw);
                }
                let name = name_of(&to);
                self.after_save(to);
                self.load_current();
                self.refit();
                self.flash(
                    &format!("Saved as {name}; the original is unchanged"),
                    false,
                );
                true
            }
            Err(e) => {
                self.flash(&format!("Not saved: {e}"), true);
                false
            }
        }
    }

    /// Y to the redaction question: the copy is written in the background
    /// (then read by OCR where Tesseract is installed, and locked with the
    /// same password when the PDF had one).
    pub fn start_redaction(&mut self) {
        let Some(d) = self.pdf_doc() else { return };
        let Ok(scratch) = pdfops::Scratch::new("redact") else {
            self.flash("Cannot make a temporary folder", true);
            return;
        };
        let input = scratch.0.join("in.pdf");
        let r = if !d.stamps.is_empty() || d.fields_changed() {
            pdf::write_stamps(
                &d.src,
                &input,
                &d.info.pages,
                &d.stamps,
                &d.fields.clone().unwrap_or_default(),
            )
        } else {
            std::fs::copy(&d.src, &input)
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        if let Err(e) = r {
            self.flash(&format!("Not redacted: {e}"), true);
            return;
        }
        let pages = d.info.pages.clone();
        let areas = d.redactions.clone();
        let to = pdf::copy_path(&d.path, "redacted");
        let pw = d.password.clone();
        if let Some(pw) = &pw {
            self.passwords.insert(to.clone(), pw.clone());
        }
        self.task = Some(Task::spawn("Redacting", move |p, _| {
            let _keep = scratch;
            p.set(0, 2, "removing");
            let done = pdfops::redact(&input, &to, &pages, &areas)?;
            let mut read = String::new();
            if pdfops::ocr_langs().is_ok() {
                p.set(1, 2, "reading the text again");
                let info = pdf::info(&to)?;
                let tmp = to.with_extension("ocr.part");
                let rep = pdfops::ocr(&to, &tmp, &info.pages, &mut |_, _| {})?;
                if !rep.read.is_empty() {
                    std::fs::rename(&tmp, &to).map_err(|e| e.to_string())?;
                    read = " (the text left on it read again by OCR)".into();
                } else {
                    let _ = std::fs::remove_file(&tmp);
                }
            }
            if let Some(pw) = pw {
                pdfops::encrypt_in_place(&to, &pw)?;
            }
            Ok(TaskOut {
                message: format!(
                    "Redacted copy {}: {} area{} removed for real; {}{read}",
                    name_of(&to),
                    areas.len(),
                    if areas.len() == 1 { "" } else { "s" },
                    if done.len() == 1 {
                        format!("page {} became a picture", done[0])
                    } else {
                        format!(
                            "pages {} became pictures",
                            done.iter()
                                .map(|n| n.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                ),
                open: Some(to),
                refresh: true,
            })
        }));
        if let Some(d) = self.pdf_doc_mut() {
            d.redactions.clear();
            d.acts.retain(|a| *a != PdfAct::Redact);
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------ tasks

    fn busy(&mut self) -> bool {
        if self.task.is_some() {
            self.flash(
                "Busy: wait for the work running now (Esc stops a batch)",
                false,
            );
            return true;
        }
        false
    }

    pub fn start_ocr(&mut self) {
        if self.busy() {
            return;
        }
        let Some(d) = self.pdf_doc() else { return };
        if let Err(e) = pdfops::ocr_langs() {
            self.flash(&e, true);
            return;
        }
        let (src, pages, to, pw) = (
            d.src.clone(),
            d.info.pages.clone(),
            pdf::copy_path(&d.path, "searchable"),
            d.password.clone(),
        );
        if let Some(pw) = &pw {
            self.passwords.insert(to.clone(), pw.clone());
        }
        self.task = Some(Task::spawn("Reading the text", move |p, _| {
            let r = pdfops::ocr(&src, &to, &pages, &mut |d, n| p.set(d, n, "pages"))?;
            if r.read.is_empty() {
                return Ok(TaskOut {
                    message: "Every page has text already: nothing to read".into(),
                    ..Default::default()
                });
            }
            if let Some(pw) = pw {
                pdfops::encrypt_in_place(&to, &pw)?;
            }
            Ok(TaskOut {
                message: format!(
                    "Searchable copy {}: {} page{} read ({}); Ctrl+F finds the text",
                    name_of(&to),
                    r.read.len(),
                    if r.read.len() == 1 { "" } else { "s" },
                    r.langs
                        .replace('+', " and ")
                        .replace("swe", "Swedish")
                        .replace("eng", "English")
                ),
                open: Some(to),
                refresh: true,
            })
        }));
        self.dirty = true;
    }

    pub fn start_compress(&mut self) {
        if self.busy() {
            return;
        }
        let Some(d) = self.pdf_doc() else { return };
        let (src, path, to, pw) = (
            d.src.clone(),
            d.path.clone(),
            pdf::copy_path(&d.path, "smaller"),
            d.password.clone(),
        );
        self.task = Some(Task::spawn("Making a smaller copy", move |_, _| {
            let r = pdfops::compress(&src, &to)?;
            let before = std::fs::metadata(&path)
                .map(|m| m.len())
                .unwrap_or(r.before);
            if let Some(pw) = pw {
                pdfops::encrypt_in_place(&to, &pw)?;
            }
            let after = std::fs::metadata(&to).map(|m| m.len()).unwrap_or(r.after);
            if after >= before {
                let _ = std::fs::remove_file(&to);
                return Ok(TaskOut {
                    message: format!(
                        "It is as small as it gets ({}); no copy made",
                        crate::ui::human(before)
                    ),
                    ..Default::default()
                });
            }
            Ok(TaskOut {
                message: format!(
                    "Smaller copy {}: {} instead of {} ({} picture{} scaled down)",
                    name_of(&to),
                    crate::ui::human(after),
                    crate::ui::human(before),
                    r.images,
                    if r.images == 1 { "" } else { "s" }
                ),
                open: None,
                refresh: true,
            })
        }));
        self.dirty = true;
    }

    pub fn start_lock(&mut self, password: String) {
        if self.busy() {
            return;
        }
        let Some(d) = self.pdf_doc() else { return };
        let (src, to) = (d.src.clone(), pdf::copy_path(&d.path, "locked"));
        let unsaved = d.modified();
        self.passwords.insert(to.clone(), password.clone());
        self.task = Some(Task::spawn("Locking a copy", move |_, _| {
            pdfops::encrypt(&src, &to, &password)?;
            Ok(TaskOut {
                message: format!(
                    "Locked copy {}: it opens only with the password (AES-256){}",
                    name_of(&to),
                    if unsaved {
                        "; signatures not saved yet are not in it"
                    } else {
                        ""
                    }
                ),
                open: None,
                refresh: true,
            })
        }));
        self.dirty = true;
    }

    pub fn start_to_images(&mut self, png: bool) {
        if self.busy() {
            return;
        }
        let Some(d) = self.pdf_doc() else { return };
        let stem = d
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dir = pdfops::free_dir(
            d.path.parent().unwrap_or(Path::new(".")),
            &format!("{stem}-pages"),
        );
        let src = d.src.clone();
        self.task = Some(Task::spawn("Saving the pages as pictures", move |_, _| {
            let files = pdfops::pdf_to_images(&src, &dir, &stem, png, 150)?;
            Ok(TaskOut {
                message: format!(
                    "{} picture{} in {}/ (150 DPI)",
                    files.len(),
                    if files.len() == 1 { "" } else { "s" },
                    name_of(&dir)
                ),
                open: None,
                refresh: false,
            })
        }));
        self.dirty = true;
    }

    pub fn start_batch(&mut self, bp: crate::panels::BatchPanel) {
        if self.busy() {
            return;
        }
        let spec = bp.spec();
        let files = bp.files.clone();
        self.panel = None;
        self.task = Some(Task::spawn("Batch", move |p, cancel| {
            let r = crate::batch::run(&files, &spec, &mut |i, n, f| {
                p.set(
                    i,
                    n,
                    &f.file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                );
                !cancel.load(std::sync::atomic::Ordering::Relaxed)
            });
            let stopped = cancel.load(std::sync::atomic::Ordering::Relaxed);
            let mut m = format!(
                "{} picture{} written",
                r.written.len(),
                if r.written.len() == 1 { "" } else { "s" }
            );
            if let Some(f) = &r.folder {
                m.push_str(&format!(" to {}/ (remove the folder to undo)", name_of(f)));
            }
            if !r.failed.is_empty() {
                m.push_str(&format!("; {} not: {}", r.failed.len(), r.failed[0].1));
            }
            if stopped {
                m.push_str("; stopped");
            }
            Ok(TaskOut {
                message: m,
                open: None,
                refresh: true,
            })
        }));
        self.marks.clear();
        self.dirty = true;
    }

    pub fn start_topdf(&mut self, files: Vec<PathBuf>) {
        if self.busy() {
            return;
        }
        let Some(first) = files.first() else { return };
        let plain = first.with_extension("pdf");
        let to = if plain.exists() {
            pdf::copy_path(&plain, "pictures")
        } else {
            plain
        };
        self.panel = None;
        self.task = Some(Task::spawn("Making a PDF", move |p, _| {
            p.set(0, 1, "");
            let n = pdfops::images_to_pdf(&files, &to)?;
            Ok(TaskOut {
                message: format!(
                    "{} with {n} page{}",
                    name_of(&to),
                    if n == 1 { "" } else { "s" }
                ),
                open: Some(to),
                refresh: true,
            })
        }));
        self.marks.clear();
        self.dirty = true;
    }

    /// A finished task: say how it went, show its file.
    pub fn task_tick(&mut self) {
        let Some(t) = &mut self.task else { return };
        let Some(r) = t.poll() else {
            self.dirty = true;
            return;
        };
        self.task = None;
        match r {
            Ok(out) => {
                if let Some(to) = out.open {
                    if !self.modified_doc() {
                        self.after_save(to);
                        self.load_current();
                        self.refit();
                    }
                } else if out.refresh {
                    let cur = self.current().cloned();
                    if let Some(dir) = cur.as_ref().and_then(|c| c.parent()) {
                        self.list = crate::files::list(dir, self.sort);
                    }
                    if let Some(c) = cur {
                        self.index = self.list.iter().position(|p| *p == c).unwrap_or(0);
                    }
                    self.thumbs.clear();
                }
                self.flash(&out.message, false);
            }
            Err(e) => self.flash(&format!("Not done: {e}"), true),
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------ drawing

    /// Redaction areas, the box and the ink being drawn, and the link under
    /// the pointer, on page `i` at (x, y).
    pub fn draw_pdf_extras(&mut self, i: usize, x: f64, y: f64) {
        let z = self.zoom;
        let to_rect = |b: [f64; 4]| {
            Rect::new(
                (x + b[0] * z).floor() as i32,
                (y + b[1] * z).floor() as i32,
                ((b[2] - b[0]) * z).ceil().max(1.0) as i32,
                ((b[3] - b[1]) * z).ceil().max(1.0) as i32,
            )
        };
        let Doc::Pdf(d) = &self.doc else { return };
        let areas: Vec<Rect> = d
            .redactions
            .iter()
            .filter(|r| r.0 == i)
            .map(|r| to_rect(r.1))
            .collect();
        for r in areas {
            self.cv.fill(r, 0x000000);
            self.cv.dashed(r.inset(-2), 0xe03c31, 3);
        }
        match &self.drag {
            Drag::PdfRect { page, a, b } if *page == i => {
                let r = to_rect([a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]);
                self.cv.tint(r, 0x000000, 170);
                self.cv.dashed(r, 0xe03c31, 3);
            }
            Drag::PdfLine { page, points } if *page == i => {
                let c = MARKS[self.mark_ink].0;
                let rgb = ((c[0] * 255.0) as u32) << 16
                    | ((c[1] * 255.0) as u32) << 8
                    | (c[2] * 255.0) as u32;
                let pts: Vec<(f64, f64)> =
                    points.iter().map(|p| (x + p.0 * z, y + p.1 * z)).collect();
                let w = (self.width / 2.0).clamp(0.5, 12.0) * z;
                self.cv.stroke(&pts, rgb, w.max(1.0));
            }
            _ => {}
        }
        // The annotation chosen in the list.
        if let Some(crate::panels::Panel::Annots { sel }) = &self.panel {
            if let Some(a) = d.model.as_ref().and_then(|m| m.annots.get(*sel)) {
                if a.page == i {
                    let r = to_rect(a.rect).inset(-3);
                    let m = self.pal.mark();
                    self.cv.dashed(r, m, 3);
                }
            }
        }
        if self.hover.is_some() {
            let (mx, my) = self.mouse;
            if let Some(l) = self.link_at(mx, my).filter(|l| l.page == i) {
                let r = to_rect(l.rect);
                let m = self.pal.mark();
                self.cv.fill(Rect::new(r.x, r.y + r.h, r.w, 1), m);
            }
        }
    }

    // ------------------------------------------------------------ pictures

    /// The colour under the pointer on a picture.
    pub fn pick_at(&mut self, x: i32, y: i32) {
        let Doc::Pic(d) = &self.doc else { return };
        let (ix, iy) = self.to_image(x, y);
        let img = d.shown();
        let c = (ix >= 0.0 && iy >= 0.0 && (ix as u32) < img.width() && (iy as u32) < img.height())
            .then(|| {
                let p = img.get_pixel(ix as u32, iy as u32).0;
                ((p[0] as u32) << 16) | ((p[1] as u32) << 8) | p[2] as u32
            });
        self.pick = c.map(|c| (c, x, y));
        self.dirty = true;
    }

    pub fn pick_copy(&mut self) {
        let Some((c, _, _)) = self.pick else { return };
        let hex = format!("#{c:06x}");
        self.clip_text = hex.clone();
        self.clip_png.clear();
        self.win.claim_clipboard = true;
        self.flash(&format!("{hex} is on the clipboard"), false);
    }

    /// The watermark as a picture `w` pixels wide: the logo scaled, or the
    /// text in white with a soft dark edge so it reads on light and dark.
    pub fn watermark_layer(&mut self, w: u32) -> Option<image::RgbaImage> {
        let w = w.max(8);
        if let Some(logo) = &self.wm_logo {
            let h = ((logo.height() as f64 * w as f64 / logo.width().max(1) as f64).round() as u32)
                .max(1);
            return Some(picture::resize(logo, w, h));
        }
        let text = self.wm_text.trim().to_string();
        if text.is_empty() {
            return None;
        }
        let probe = self.sans.size(100.0);
        let tw = self.sans.width(&text, probe).max(1);
        let px = (100.0 * w as f32 / tw as f32).clamp(4.0, 2000.0);
        let size = self.sans.size(px);
        let lw = self.sans.width(&text, size).max(1) as u32 + 4;
        let lh = size.height.max(1) as u32 + 4;
        let mut layer = image::RgbaImage::new(lw, lh);
        let edge = ((px / 28.0).round() as i32).max(1);
        for (dx, dy) in [(-edge, 0), (edge, 0), (0, -edge), (0, edge)] {
            crate::text::draw_rgba(
                &mut self.sans,
                &mut layer,
                2 + dx,
                2 + dy,
                &text,
                size,
                [0, 0, 0, 110],
            );
        }
        crate::text::draw_rgba(
            &mut self.sans,
            &mut layer,
            2,
            2,
            &text,
            size,
            [255, 255, 255, 255],
        );
        Some(layer)
    }

    /// Put the watermark (as the adjust shows it) into the picture.
    pub fn apply_watermark(&mut self, place: u8, size: u32, opacity: u32) {
        let Doc::Pic(d) = &self.doc else { return };
        let (iw, ih) = d.image.dimensions();
        let Some(layer) = self.watermark_layer(iw * size / 100) else {
            return;
        };
        let (x, y) = picture::watermark_at(place, iw, ih, layer.width(), layer.height());
        self.edit(|img| {
            let mut n = img.clone();
            picture::overlay(&mut n, &layer, x, y, opacity as f32 / 100.0);
            Some(n)
        });
        let _ = crate::state::save_watermark(&self.wm_text);
    }
}

/// A copy with what was added: stamps and form values written over the
/// working copy (which holds the annotations), locked again with the
/// password the PDF opened with.
fn write_copy(d: &PdfDoc, to: &Path) -> Result<(), String> {
    if !d.stamps.is_empty() || d.fields_changed() {
        pdf::write_stamps(
            &d.src,
            to,
            &d.info.pages,
            &d.stamps,
            &d.fields.clone().unwrap_or_default(),
        )?;
    } else {
        let tmp = to.with_extension("pdf.part");
        std::fs::copy(&d.src, &tmp).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, to).map_err(|e| e.to_string())?;
    }
    if let Some(pw) = &d.password {
        pdfops::encrypt_in_place(to, pw)?;
    }
    Ok(())
}
