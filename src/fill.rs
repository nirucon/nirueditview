//! Filling in a PDF the easy way: a form's fields are lit up and typed in
//! where they are (Tab goes on in the PDF's own order), and on any page a
//! click puts a cursor where you type, snapped onto a line or into a box
//! found there. Everything put on a page (text, ticks, the date, the
//! signature, initials, pictures) stays movable and editable, and every
//! step can be undone. The fill bar on top holds the tools and the style.
use crate::app::{name_of, App, Ask, Doc, PdfAct, Placing, Tool};
use crate::canvas::{Draw, Rect};
use crate::details::{self, Details};
use crate::detect::{self, Target};
use crate::fonts::{self, Face};
use crate::forms::{self, Kind as FKind};
use crate::jobs::{Job, Task, TaskOut};
use crate::pdf::{self, Align, Kind, Mark, Role, Stamp, TextBox};
use crate::text::Text;
use crate::x::keys;
use std::collections::HashMap;

pub const TAB: u32 = 0xff09;
pub const ISO_LEFT_TAB: u32 = 0xfe20;

/// What the keys type into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target2 {
    Stamp(usize),
    /// A field and the widget clicked.
    Field(usize, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub on: Target2,
    /// The cursor, in characters.
    pub cursor: usize,
    /// Changed since it started (an undo step was taken).
    pub touched: bool,
    /// Made by this click: removed again when nothing is typed.
    pub fresh: bool,
}

/// How new text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub face: Face,
    pub size: f64,
    pub blue: bool,
    pub align: Align,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            face: Face::Sans,
            size: 11.0,
            blue: false,
            align: Align::Left,
        }
    }
}

/// Ballpoint blue, and black.
pub const BLUE: [f64; 3] = [0.06, 0.2, 0.62];
pub const BLACK: [f64; 3] = [0.0, 0.0, 0.0];

impl Style {
    pub fn color(&self) -> [f64; 3] {
        if self.blue {
            BLUE
        } else {
            BLACK
        }
    }

    pub fn label(&self) -> String {
        format!(
            "{} {}{}",
            self.face.label(),
            fmt_size(self.size),
            if self.blue { " blue" } else { "" }
        )
    }
}

fn fmt_size(s: f64) -> String {
    if (s - s.round()).abs() < 0.05 {
        format!("{}", s.round() as i64)
    } else {
        format!("{s:.1}")
    }
}

pub const SIZES: [f64; 7] = [8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 18.0];

/// What is put into the PDF before it is saved: to undo and redo.
#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub stamps: Vec<Stamp>,
    pub fields: Option<Vec<forms::Field>>,
}

// ------------------------------------------------------------ dates

const MONTHS_SV: [&str; 12] = [
    "januari",
    "februari",
    "mars",
    "april",
    "maj",
    "juni",
    "juli",
    "augusti",
    "september",
    "oktober",
    "november",
    "december",
];
const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The date formats: Swedish (ISO) first.
pub const DATE_FORMATS: usize = 6;

pub fn format_date(fmt: usize, y: i32, m: u32, d: u32) -> String {
    let mi = (m.clamp(1, 12) - 1) as usize;
    match fmt % DATE_FORMATS {
        1 => format!("{d} {} {y}", MONTHS_SV[mi]),
        2 => format!("{d:02}/{m:02}/{y}"),
        3 => format!("{d:02}.{m:02}.{y}"),
        4 => format!("{m:02}/{d:02}/{y}"),
        5 => format!("{} {d}, {y}", MONTHS_EN[mi]),
        _ => format!("{y:04}-{m:02}-{d:02}"),
    }
}

pub fn today_parts() -> (i32, u32, u32) {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_year + 1900, tm.tm_mon as u32 + 1, tm.tm_mday as u32)
    }
}

pub fn today_as(fmt: usize) -> String {
    let (y, m, d) = today_parts();
    format_date(fmt, y, m, d)
}

// ------------------------------------------------------------ the bar and menus

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Btn {
    Text,
    Mark(Mark),
    Date,
    Sign,
    Initials,
    Picture,
    Details,
    Style,
    FillDetails,
    NextEmpty,
    Every,
    Save,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuAct {
    Choice(usize, String),
    Date(usize),
    Face(Face),
    Size(f64),
    Blue(bool),
    Align(Align),
    Detail(&'static str),
    EditDetail(&'static str),
    Sign { initials: bool, fresh: bool },
    Save { flat: bool },
    MakeFillable,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub label: String,
    pub right: String,
    pub act: Option<MenuAct>,
    pub on: bool,
}

impl MenuItem {
    fn new(label: impl Into<String>, act: MenuAct) -> Self {
        MenuItem {
            label: label.into(),
            right: String::new(),
            act: Some(act),
            on: false,
        }
    }
    fn heading(label: &str) -> Self {
        MenuItem {
            label: label.into(),
            right: String::new(),
            act: None,
            on: false,
        }
    }
    fn right(mut self, r: impl Into<String>) -> Self {
        self.right = r.into();
        self
    }
    fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub title: String,
    pub hint: String,
    pub items: Vec<MenuItem>,
    pub sel: usize,
    /// Where it hangs from (screen).
    pub x: i32,
    pub y: i32,
    /// The details menu: E changes the value of the row chosen.
    pub details: bool,
}

impl Menu {
    fn new(title: &str, items: Vec<MenuItem>, x: i32, y: i32) -> Self {
        let sel = items.iter().position(|i| i.act.is_some()).unwrap_or(0);
        Menu {
            title: title.into(),
            hint: "Up Down choose   Enter   Esc".into(),
            items,
            sel,
            x,
            y,
            details: false,
        }
    }

    fn step(&mut self, d: i64) {
        let n = self.items.len() as i64;
        if n == 0 {
            return;
        }
        let mut i = self.sel as i64;
        for _ in 0..n {
            i = (i + d).rem_euclid(n);
            if self.items[i as usize].act.is_some() {
                self.sel = i as usize;
                return;
            }
        }
    }
}

impl App {
    fn doc_pdf(&self) -> Option<&crate::app::PdfDoc> {
        match &self.doc {
            Doc::Pdf(d) => Some(d),
            _ => None,
        }
    }

    fn doc_pdf_mut(&mut self) -> Option<&mut crate::app::PdfDoc> {
        match &mut self.doc {
            Doc::Pdf(d) => Some(d),
            _ => None,
        }
    }

    /// The fill bar is on top of a PDF.
    pub fn fill_bar_on(&self) -> bool {
        self.form
            && matches!(self.doc, Doc::Pdf(_))
            && !self.pages_view
            && !self.gallery
            && !self.win.fullscreen
            && self.slides.is_none()
    }

    pub fn fill_bar_h(&self) -> i32 {
        if self.fill_bar_on() {
            self.ui.size(self.font_px).height + 14
        } else {
            0
        }
    }

    /// Show the fill bar (the view gets shorter, the place stays).
    pub fn start_filling(&mut self) {
        if !self.form && matches!(self.doc, Doc::Pdf(_)) {
            self.form = true;
            // The bar covers the top; the pages stay where they were.
            self.scroll += self.fill_bar_h() as f64;
            self.clamp_pan();
            self.dirty = true;
        }
    }

    /// E: the fill bar on or off.
    pub fn toggle_form(&mut self) {
        if self.form {
            self.stop_edit(false);
            let b = self.fill_bar_h() as f64;
            self.form = false;
            self.menu = None;
            if matches!(self.tool, Tool::Mark(_)) {
                self.tool = Tool::None;
            }
            self.scroll -= b;
            self.clamp_pan();
            return;
        }
        if self.doc_pdf().is_none() {
            return;
        }
        // The fields may not be read yet (the model comes after the first page).
        let need = self
            .doc_pdf()
            .is_some_and(|d| d.fields.is_none() && d.info.form);
        if need {
            let r = self.doc_pdf().map(|d| forms::read(&d.src, &d.info.pages));
            match r {
                Some(Ok(f)) => {
                    if let Some(d) = self.doc_pdf_mut() {
                        d.fields = Some(f);
                    }
                }
                Some(Err(e)) => self.flash(&format!("Cannot read the form: {e}"), true),
                None => {}
            }
        }
        self.start_filling();
        let n = self.field_count();
        let m = if n > 0 {
            format!(
                "{n} field{}: click one and type, Tab goes on; click anywhere else to type on the page",
                if n == 1 { "" } else { "s" }
            )
        } else {
            "Click anywhere on the page and type; text snaps onto lines and into boxes".into()
        };
        self.flash(&m, false);
    }

    pub fn field_count(&self) -> usize {
        self.doc_pdf()
            .and_then(|d| d.fields.as_ref())
            .map_or(0, |f| f.len())
    }

    /// The model came with the form: fields lit up, the bar shown.
    pub fn form_read(&mut self, form: forms::Form) {
        let Some(d) = self.doc_pdf_mut() else { return };
        d.xfa = form.xfa;
        if d.fields.is_some() {
            return;
        }
        let n = form.fields.len();
        let xfa = form.xfa;
        d.fields = Some(form.fields);
        if n > 0 {
            self.start_filling();
            let req = self
                .doc_pdf()
                .and_then(|d| d.fields.as_ref())
                .map_or(0, |f| f.iter().filter(|f| f.required).count());
            let m = format!(
                "A form with {n} field{}{}: click one and type, Tab goes on, Ctrl+S saves a filled copy",
                if n == 1 { "" } else { "s" },
                if req > 0 {
                    format!(" ({req} required, marked red)")
                } else {
                    String::new()
                }
            );
            self.flash(&m, false);
        } else if xfa {
            self.flash(
                "This is an XFA form (made for Adobe Reader): its own fields cannot be filled in here. Click on the page and type instead",
                true,
            );
        }
    }

    // ------------------------------------------------------------ undo

    /// Keep what is filled in now, to undo to.
    pub fn checkpoint(&mut self) {
        self.checkpoint_without(None);
    }

    /// The same, leaving out a stamp just made by a click (undo then takes
    /// it away with what was typed).
    fn checkpoint_without(&mut self, fresh: Option<usize>) {
        let Some(d) = self.doc_pdf_mut() else { return };
        let mut stamps = d.stamps.clone();
        if let Some(i) = fresh {
            if i < stamps.len() {
                stamps.remove(i);
            }
        }
        d.fill_undo.push(Snap {
            stamps,
            fields: d.fields.clone(),
        });
        if d.fill_undo.len() > 200 {
            d.fill_undo.remove(0);
            if let Some(k) = d.acts.iter().position(|a| *a == PdfAct::Fill) {
                d.acts.remove(k);
            }
        }
        d.acts.push(PdfAct::Fill);
        d.clear_redo();
    }

    /// Keep a snapshot taken before a drag, as a step.
    pub fn push_snap(&mut self, snap: Snap) {
        let Some(d) = self.doc_pdf_mut() else { return };
        d.fill_undo.push(snap);
        d.acts.push(PdfAct::Fill);
        d.clear_redo();
    }

    /// Stamp `idx` is a text (Some(true)), something else, or gone.
    pub fn drag_kind_text(&self, idx: usize) -> Option<bool> {
        let s = self.doc_pdf()?.stamps.get(idx)?;
        Some(matches!(s.kind, Kind::Text(_)))
    }

    /// Type into text stamp `i`, the cursor where (x, y) is.
    pub fn edit_click(&mut self, i: usize, x: i32, y: i32) {
        let same = matches!(self.edit.as_ref().map(|e| e.on), Some(Target2::Stamp(k)) if k == i);
        if !same {
            self.stop_edit(false);
            if self.drag_kind_text(i) != Some(true) {
                return;
            }
            // A text made earlier: Undo takes back what is typed now.
            self.edit = Some(Edit {
                on: Target2::Stamp(i),
                cursor: 0,
                touched: false,
                fresh: false,
            });
            self.start_filling();
        }
        let c = self.stamp_cursor_at(i, x, y);
        if let Some(e) = &mut self.edit {
            e.cursor = c.unwrap_or(e.cursor);
        }
        if let Some(d) = self.doc_pdf_mut() {
            d.sel = None;
        }
        self.dirty = true;
    }

    /// Ctrl+Z for what was filled in: back to the last step.
    pub fn undo_fill(&mut self) {
        self.edit = None;
        let Some(d) = self.doc_pdf_mut() else { return };
        let Some(s) = d.fill_undo.pop() else { return };
        let now = Snap {
            stamps: std::mem::replace(&mut d.stamps, s.stamps),
            fields: std::mem::replace(&mut d.fields, s.fields),
        };
        d.fill_redo.push(now);
        d.redo_acts.push(PdfAct::Fill);
        d.sel = None;
        self.dirty = true;
    }

    pub fn redo_fill(&mut self) {
        self.edit = None;
        let Some(d) = self.doc_pdf_mut() else { return };
        let Some(s) = d.fill_redo.pop() else { return };
        let now = Snap {
            stamps: std::mem::replace(&mut d.stamps, s.stamps),
            fields: std::mem::replace(&mut d.fields, s.fields),
        };
        d.fill_undo.push(now);
        d.acts.push(PdfAct::Fill);
        d.sel = None;
        self.dirty = true;
    }

    // ------------------------------------------------------------ fields

    fn field(&self, i: usize) -> Option<&forms::Field> {
        self.doc_pdf()?.fields.as_ref()?.get(i)
    }

    fn field_mut(&mut self, i: usize) -> Option<&mut forms::Field> {
        self.doc_pdf_mut()?.fields.as_mut()?.get_mut(i)
    }

    /// Put the keys on field `i` (its widget `k`), scrolled into view.
    pub fn focus_field(&mut self, i: usize, k: usize) {
        self.stop_edit(false);
        let Some(f) = self.field(i) else { return };
        if f.read_only {
            let m = format!("{} cannot be changed", f.label());
            self.flash(&m, false);
            return;
        }
        let cursor = f.value.chars().count();
        let k = k.min(f.widgets.len().saturating_sub(1));
        self.edit = Some(Edit {
            on: Target2::Field(i, k),
            cursor,
            touched: false,
            fresh: false,
        });
        if let Some(d) = self.doc_pdf_mut() {
            d.sel = None;
        }
        self.start_filling();
        self.show_widget(i, k);
        self.dirty = true;
    }

    fn show_widget(&mut self, i: usize, k: usize) {
        let Some(w) = self.field(i).and_then(|f| f.widgets.get(k)).cloned() else {
            return;
        };
        let v = self.view();
        let Doc::Pdf(d) = &self.doc else { return };
        let (_, y, _, _) = self.page_rect(d, w.page);
        let top_of = d.tops[w.page];
        let (top, bottom) = (y + w.rect[1] * self.zoom, y + w.rect[3] * self.zoom);
        if top < v.y as f64 + 10.0 || bottom > (v.y + v.h) as f64 - 10.0 {
            self.scroll = (top_of + w.rect[1]) * self.zoom + 20.0 - v.h as f64 / 3.0;
            self.clamp_pan();
        }
        let Doc::Pdf(d) = &self.doc else { return };
        let (x, _, _, _) = self.page_rect(d, w.page);
        let (l, r) = (x + w.rect[0] * self.zoom, x + w.rect[2] * self.zoom);
        if l < v.x as f64 || r > (v.x + v.w) as f64 {
            self.ox -= l - (v.x + 20) as f64;
            self.fit = false;
            self.clamp_pan();
        }
    }

    /// A click on a field: tick a box, choose a radio button, open a list,
    /// or put the cursor in the text where it was clicked.
    pub fn field_click(&mut self, x: i32, y: i32) -> bool {
        let Some((i, k)) = self.field_at(x, y) else {
            return false;
        };
        let Some(f) = self.field(i).cloned() else {
            return false;
        };
        if f.read_only {
            self.flash(&format!("{} cannot be changed", f.label()), false);
            return true;
        }
        match &f.kind {
            FKind::Check => {
                self.focus_field(i, k);
                self.toggle_button(i, k);
            }
            FKind::Radio => {
                self.focus_field(i, k);
                self.toggle_button(i, k);
            }
            FKind::Choice { .. } => {
                self.focus_field(i, k);
                self.open_choice(i, k);
            }
            FKind::Text { .. } => {
                let same = matches!(self.edit.as_ref().map(|e| e.on), Some(Target2::Field(a, b)) if a == i && b == k);
                if !same {
                    self.focus_field(i, k);
                }
                if let Some(c) = self.field_cursor_at(i, k, x, y) {
                    if let Some(e) = &mut self.edit {
                        e.cursor = c;
                    }
                }
            }
        }
        self.dirty = true;
        true
    }

    /// Tick or clear a check box; choose a radio button.
    fn toggle_button(&mut self, i: usize, k: usize) {
        let Some(f) = self.field(i).cloned() else {
            return;
        };
        let on = f.widgets[k].on.clone().unwrap_or_else(|| "Yes".into());
        let next = match f.kind {
            FKind::Check => {
                if f.value == on {
                    "Off".to_string()
                } else {
                    on
                }
            }
            FKind::Radio => on,
            _ => return,
        };
        if next == f.value {
            return;
        }
        self.checkpoint();
        if let Some(f) = self.field_mut(i) {
            f.value = next;
            f.changed = true;
        }
        if let Some(e) = &mut self.edit {
            e.touched = true;
        }
    }

    fn open_choice(&mut self, i: usize, k: usize) {
        let Some(f) = self.field(i).cloned() else {
            return;
        };
        let FKind::Choice { options, .. } = &f.kind else {
            return;
        };
        let (x, y) = self
            .widget_screen(i, k)
            .map_or((100, 100), |r| (r.x, r.y + r.h));
        let items: Vec<MenuItem> = options
            .iter()
            .map(|(v, s)| MenuItem::new(s.clone(), MenuAct::Choice(i, v.clone())).on(*v == f.value))
            .collect();
        if items.is_empty() {
            return;
        }
        let mut m = Menu::new(&f.label(), items, x, y);
        if let Some(p) = m.items.iter().position(|it| it.on) {
            m.sel = p;
        }
        self.menu = Some(m);
    }

    /// Where widget `k` of field `i` is on screen.
    pub fn widget_screen(&self, i: usize, k: usize) -> Option<Rect> {
        let w = self.field(i)?.widgets.get(k)?.clone();
        let d = self.doc_pdf()?;
        let (x, y, _, _) = self.page_rect(d, w.page);
        let z = self.zoom;
        Some(Rect::new(
            (x + w.rect[0] * z).floor() as i32,
            (y + w.rect[1] * z).floor() as i32,
            ((w.rect[2] - w.rect[0]) * z).ceil() as i32 + 1,
            ((w.rect[3] - w.rect[1]) * z).ceil() as i32 + 1,
        ))
    }

    /// Tab and Shift+Tab: the next field in the PDF's order (only `empty`
    /// ones for Ctrl+Enter).
    pub fn tab(&mut self, back: bool, empty: bool) {
        let n = self.field_count();
        if n == 0 {
            return;
        }
        let cur = match self.edit.as_ref().map(|e| e.on) {
            Some(Target2::Field(i, _)) => Some(i),
            _ => None,
        };
        self.stop_edit(false);
        let order: Vec<usize> = (1..=n)
            .map(|s| match (cur, back) {
                (None, false) => s - 1,
                (None, true) => n - s,
                (Some(c), false) => (c + s) % n,
                (Some(c), true) => (c + n * 2 - s) % n,
            })
            .collect();
        let next = order.into_iter().find(|&i| {
            self.field(i)
                .is_some_and(|f| !f.read_only && (!empty || f.is_empty()))
        });
        match next {
            Some(i) => {
                self.focus_field(i, 0);
                let f = self.field(i).cloned();
                if let Some(f) = f {
                    let req = if f.required { " (required)" } else { "" };
                    let left = self
                        .doc_pdf()
                        .and_then(|d| d.fields.as_ref())
                        .map_or(0, |fs| {
                            fs.iter().filter(|f| !f.read_only && f.is_empty()).count()
                        });
                    let m = format!("{}{req}   {left} empty left", f.label());
                    self.flash(&m, false);
                }
            }
            None => self.flash(
                if empty {
                    "Every field is filled in"
                } else {
                    "No field to fill in"
                },
                false,
            ),
        }
    }

    // ------------------------------------------------------------ text

    /// The text being typed into, and its cursor.
    pub fn edit_text(&self) -> Option<String> {
        let e = self.edit.as_ref()?;
        let d = self.doc_pdf()?;
        match e.on {
            Target2::Stamp(i) => match &d.stamps.get(i)?.kind {
                Kind::Text(t) => Some(t.text.clone()),
                _ => None,
            },
            Target2::Field(i, _) => {
                let f = d.fields.as_ref()?.get(i)?;
                match f.kind {
                    FKind::Text { .. } | FKind::Choice { edit: true, .. } => Some(f.value.clone()),
                    _ => None,
                }
            }
        }
    }

    /// Change the text typed into (an undo step at its first change).
    fn set_edit_text(&mut self, text: String, cursor: usize) {
        let Some(e) = self.edit.clone() else { return };
        if !e.touched {
            match e.on {
                Target2::Stamp(i) if e.fresh => self.checkpoint_without(Some(i)),
                _ => self.checkpoint(),
            }
        }
        let Some(d) = self.doc_pdf_mut() else { return };
        match e.on {
            Target2::Stamp(i) => {
                if let Some(s) = d.stamps.get_mut(i) {
                    if let Kind::Text(t) = &mut s.kind {
                        t.text = text;
                        t.date = None;
                    }
                    s.refit();
                }
            }
            Target2::Field(i, _) => {
                if let Some(f) = d.fields.as_mut().and_then(|f| f.get_mut(i)) {
                    f.value = text;
                    f.changed = true;
                }
            }
        }
        if let Some(e) = &mut self.edit {
            e.touched = true;
            e.cursor = cursor;
        }
        self.dirty = true;
    }

    /// Put `s` at the cursor (cut to the field's length).
    pub fn edit_insert(&mut self, s: &str) {
        let Some(text) = self.edit_text() else { return };
        let Some(e) = self.edit.clone() else { return };
        let mut chars: Vec<char> = text.chars().collect();
        let mut add: Vec<char> = s.chars().collect();
        if let Target2::Field(i, _) = e.on {
            let f = self.field(i);
            if !f.is_some_and(|f| f.multiline()) {
                add.retain(|c| *c != '\n');
            }
            if let Some(max) = f.and_then(|f| f.max_len) {
                let room = max.saturating_sub(chars.len());
                if room == 0 {
                    self.flash(&format!("This field takes {max} characters"), false);
                    return;
                }
                add.truncate(room);
            }
        }
        let at = e.cursor.min(chars.len());
        let n = add.len();
        chars.splice(at..at, add);
        self.set_edit_text(chars.into_iter().collect(), at + n);
    }

    /// Keys while typing; false lets the key go on (Ctrl+S and the like,
    /// after the typing is done).
    pub fn edit_key(&mut self, sym: u32, ctrl: bool, shift: bool) -> bool {
        let Some(e) = self.edit.clone() else {
            return false;
        };
        let field = match e.on {
            Target2::Field(i, k) => self.field(i).cloned().map(|f| (i, k, f)),
            _ => None,
        };
        // Buttons and lists take few keys.
        if let Some((i, k, f)) = &field {
            if !f.is_text() && !matches!(f.kind, FKind::Choice { edit: true, .. }) {
                match sym {
                    0x20 | keys::RETURN | keys::KP_ENTER
                        if matches!(f.kind, FKind::Check | FKind::Radio) =>
                    {
                        self.toggle_button(*i, *k)
                    }
                    0x20 | keys::RETURN | keys::KP_ENTER | keys::DOWN => self.open_choice(*i, *k),
                    TAB | ISO_LEFT_TAB => self.tab(shift || sym == ISO_LEFT_TAB, false),
                    keys::ESCAPE => self.stop_edit(false),
                    _ if ctrl && matches!(sym, keys::RETURN | keys::KP_ENTER) => {
                        self.tab(false, true)
                    }
                    _ => return false,
                }
                self.dirty = true;
                return true;
            }
        }
        let Some(text) = self.edit_text() else {
            self.edit = None;
            return false;
        };
        let chars: Vec<char> = text.chars().collect();
        let cur = e.cursor.min(chars.len());
        let multi = match &field {
            Some((_, _, f)) => f.multiline(),
            None => true,
        };
        if ctrl {
            match sym {
                keys::RETURN | keys::KP_ENTER if field.is_some() => self.tab(false, true),
                keys::UP | keys::DOWN if field.is_none() => {
                    self.restyle(|s| {
                        s.size =
                            (s.size + if sym == keys::UP { 1.0 } else { -1.0 }).clamp(4.0, 96.0)
                    });
                }
                // Ctrl+Space: the detail this field asks for.
                0x20 => {
                    self.fill_suggestion();
                }
                keys::BACKSPACE => {
                    // A word back.
                    let mut a = cur;
                    while a > 0 && chars[a - 1] == ' ' {
                        a -= 1;
                    }
                    while a > 0 && chars[a - 1] != ' ' && chars[a - 1] != '\n' {
                        a -= 1;
                    }
                    let t: String = chars[..a].iter().chain(chars[cur..].iter()).collect();
                    self.set_edit_text(t, a);
                }
                _ => {
                    // Saving, undo and the rest: the typing is done first.
                    self.stop_edit(true);
                    return false;
                }
            }
            self.dirty = true;
            return true;
        }
        match sym {
            keys::ESCAPE => self.stop_edit(true),
            TAB | ISO_LEFT_TAB => {
                if field.is_some() || self.field_count() > 0 {
                    self.tab(shift || sym == ISO_LEFT_TAB, false);
                } else {
                    self.stop_edit(true);
                }
            }
            keys::RETURN | keys::KP_ENTER => {
                if multi && !(field.is_some() && shift) {
                    self.edit_insert("\n");
                } else if field.is_some() {
                    self.tab(false, false);
                } else {
                    self.stop_edit(true);
                }
            }
            keys::BACKSPACE => {
                if cur > 0 {
                    let t: String = chars[..cur - 1].iter().chain(chars[cur..].iter()).collect();
                    self.set_edit_text(t, cur - 1);
                }
            }
            keys::DELETE => {
                if cur < chars.len() {
                    let t: String = chars[..cur].iter().chain(chars[cur + 1..].iter()).collect();
                    self.set_edit_text(t, cur);
                } else if text.is_empty() {
                    self.stop_edit(false);
                }
            }
            keys::LEFT => self.move_cursor(cur.saturating_sub(1)),
            keys::RIGHT => self.move_cursor((cur + 1).min(chars.len())),
            keys::HOME => {
                let a = chars[..cur]
                    .iter()
                    .rposition(|c| *c == '\n')
                    .map_or(0, |p| p + 1);
                self.move_cursor(a);
            }
            keys::END => {
                let b = chars[cur..]
                    .iter()
                    .position(|c| *c == '\n')
                    .map_or(chars.len(), |p| cur + p);
                self.move_cursor(b);
            }
            keys::UP | keys::DOWN => {
                // The same column on the line above or below.
                let start = chars[..cur]
                    .iter()
                    .rposition(|c| *c == '\n')
                    .map_or(0, |p| p + 1);
                let col = cur - start;
                let to = if sym == keys::UP {
                    if start == 0 {
                        0
                    } else {
                        let prev = chars[..start - 1]
                            .iter()
                            .rposition(|c| *c == '\n')
                            .map_or(0, |p| p + 1);
                        (prev + col).min(start - 1)
                    }
                } else {
                    match chars[cur..].iter().position(|c| *c == '\n') {
                        Some(p) => {
                            let next = cur + p + 1;
                            let end = chars[next..]
                                .iter()
                                .position(|c| *c == '\n')
                                .map_or(chars.len(), |q| next + q);
                            (next + col).min(end)
                        }
                        None => chars.len(),
                    }
                };
                self.move_cursor(to);
            }
            _ => {
                let typed = if self.typed != 0 { self.typed } else { sym };
                if (0xfe50..=0xfe57).contains(&typed) {
                    // A dead key: the next letter gets the accent.
                    self.dead = Some(typed);
                    return true;
                }
                match crate::app::keysym_char(typed) {
                    Some(c) => {
                        let c = match self.dead.take() {
                            Some(d) => compose(d, c),
                            None => c.to_string(),
                        };
                        self.edit_insert(&c);
                    }
                    None => return false,
                }
            }
        }
        self.dirty = true;
        true
    }

    fn move_cursor(&mut self, to: usize) {
        if let Some(e) = &mut self.edit {
            e.cursor = to;
        }
        self.dirty = true;
    }

    /// Stop typing. An empty text made by a click goes away; `select`
    /// keeps a stamp chosen (to move it, Delete it).
    pub fn stop_edit(&mut self, select: bool) {
        let Some(e) = self.edit.take() else { return };
        self.menu = self.menu.take().filter(|m| m.details);
        if let Target2::Stamp(i) = e.on {
            let Some(d) = self.doc_pdf_mut() else { return };
            let empty = matches!(d.stamps.get(i).map(|s| &s.kind), Some(Kind::Text(t)) if t.text.trim().is_empty());
            if empty {
                if i < d.stamps.len() {
                    d.stamps.remove(i);
                }
                d.sel = None;
                if e.touched {
                    // Typed and rubbed out: nothing to undo either.
                    if d.acts.last() == Some(&PdfAct::Fill) {
                        d.acts.pop();
                        d.fill_undo.pop();
                    }
                }
            } else if select {
                d.sel = Some(i);
            }
        }
        self.dirty = true;
    }

    /// The character a click at (x, y) is nearest to in a text stamp.
    fn stamp_cursor_at(&self, i: usize, x: i32, y: i32) -> Option<usize> {
        let d = self.doc_pdf()?;
        let s = d.stamps.get(i)?;
        let Kind::Text(t) = &s.kind else { return None };
        let (px, py, _, _) = self.page_rect(d, s.page);
        let u = (x as f64 - px) / self.zoom - s.u;
        let v = (y as f64 - py) / self.zoom - s.v;
        if !t.cells.is_empty() {
            let n = t.text.chars().count();
            return Some(detect::cell_at(&t.cells, u).min(n));
        }
        let lines = t.lines();
        let k = ((v / (t.size * pdf::TEXT_HEIGHT)).floor().max(0.0) as usize).min(lines.len() - 1);
        let before: usize = lines[..k].iter().map(|l| l.chars().count() + 1).sum();
        let line = lines[k];
        let x0 = t.align.x(t.width_of(line), s.w, 0.0);
        Some(before + nearest(line, u - x0, &|p| t.width_of(p)))
    }

    fn field_cursor_at(&self, i: usize, k: usize, x: i32, y: i32) -> Option<usize> {
        let f = self.field(i)?;
        let w = f.widgets.get(k)?;
        let d = self.doc_pdf()?;
        let (px, py, _, _) = self.page_rect(d, w.page);
        let u = (x as f64 - px) / self.zoom - w.rect[0];
        let v = (y as f64 - py) / self.zoom - w.rect[1];
        let lay = forms::layout(f, w, &f.value);
        let n = f.value.chars().count();
        if !lay.cells.is_empty() {
            let c = lay.cells.iter().position(|c| u < c.1).unwrap_or(n);
            return Some(c.min(n));
        }
        let lh = lay.size * 1.15;
        let mut count = 0;
        let mut best = n;
        for (li, (s, x0, base)) in lay.pieces.iter().enumerate() {
            let len = s.chars().count();
            let last = li + 1 == lay.pieces.len();
            if v <= base + lh * 0.3 || last {
                let face = f.face;
                let size = lay.size;
                best = count + nearest(s, u - x0, &|p| pdf::text_width(face, p, size));
                break;
            }
            count += len + 1;
        }
        Some(best.min(n))
    }

    // ------------------------------------------------------------ typing on a page

    /// A click on a page (no field there): type there. On a found line the
    /// text sits on it, in a box it fits the box, in a row of boxes each
    /// character gets its own; a click in a small square box ticks it.
    pub fn type_at(&mut self, page: usize, u: f64, v: f64) {
        self.stop_edit(false);
        self.start_filling();
        self.want_targets(page);
        let target = self.target_at(page, u, v);
        if let Some(t) = &target {
            if t.kind == detect::Kind::Check {
                self.mark_in(page, t.rect, Mark::Check);
                return;
            }
        }
        let style = self.style;
        let mut tb = TextBox::new("", style.size, style.face, style.align);
        tb.align = style.align;
        let stamp = Stamp {
            page,
            u,
            v: v - style.size * pdf::TEXT_HEIGHT / 2.0,
            w: 1.0,
            h: style.size * pdf::TEXT_HEIGHT,
            kind: Kind::Text(tb),
            color: style.color(),
        };
        let Some(d) = self.doc_pdf_mut() else { return };
        d.stamps.push(stamp);
        let i = d.stamps.len() - 1;
        d.sel = None;
        d.stamps[i].refit();
        if style.align != Align::Left {
            // The click is where the line's middle or end goes.
            let w = d.stamps[i].w;
            d.stamps[i].u = u - if style.align == Align::Center {
                w / 2.0
            } else {
                w
            };
        }
        self.edit = Some(Edit {
            on: Target2::Stamp(i),
            cursor: 0,
            touched: false,
            fresh: true,
        });
        match target {
            Some(t) => self.snap_text(i, &t, u),
            None => {
                if let Some(d) = self.doc_pdf_mut() {
                    if !d.targets.contains_key(&page) {
                        d.pending_snap = Some((i, page, u, v));
                    }
                }
            }
        }
        self.dirty = true;
    }

    /// The place found under (u, v) on `page`, when the page was looked at.
    pub fn target_at(&self, page: usize, u: f64, v: f64) -> Option<Target> {
        let d = self.doc_pdf()?;
        detect::snap(d.targets.get(&page)?, u, v).cloned()
    }

    /// Look for lines and boxes on `page` (once, in the background).
    pub fn want_targets(&mut self, page: usize) {
        let Some(d) = self.doc_pdf_mut() else { return };
        if d.targets.contains_key(&page) || !d.targets_asked.insert(page) {
            return;
        }
        let (path, gen) = (d.src.clone(), d.gen);
        self.jobs.ask(Job::Detect { path, page, gen });
    }

    pub fn targets_done(
        &mut self,
        path: std::path::PathBuf,
        page: usize,
        gen: u64,
        r: Result<Vec<Target>, String>,
    ) {
        let Some(d) = self.doc_pdf_mut() else { return };
        if !d.is_mine(&path) || d.gen != gen {
            d.targets_asked.remove(&page);
            return;
        }
        d.targets.insert(page, r.unwrap_or_default());
        // A text just started there, nothing typed yet: snap it now.
        if let Some((i, p, u, v)) = d.pending_snap {
            if p == page {
                d.pending_snap = None;
                let editing =
                    matches!(self.edit.as_ref().map(|e| e.on), Some(Target2::Stamp(k)) if k == i);
                if editing {
                    if let Some(t) = self.target_at(page, u, v) {
                        if t.kind == detect::Kind::Check {
                            self.stop_edit(false);
                            self.mark_in(page, t.rect, Mark::Check);
                        } else {
                            self.snap_text(i, &t, u);
                        }
                    }
                }
            }
        }
        self.dirty = true;
    }

    /// Put text stamp `i` on the place `t` (clicked at `u`).
    fn snap_text(&mut self, i: usize, t: &Target, u: f64) {
        let style = self.style;
        let Some(d) = self.doc_pdf_mut() else { return };
        let Some(s) = d.stamps.get_mut(i) else { return };
        let Kind::Text(tb) = &mut s.kind else { return };
        match &t.kind {
            detect::Kind::Line => {
                tb.size = style.size;
                s.u = if u - t.rect[0] < 30.0 {
                    t.rect[0] + 2.0
                } else {
                    u
                };
                s.v = t.rect[1] - 1.5 - tb.size * pdf::TEXT_BASELINE;
            }
            detect::Kind::Box => {
                let h = t.h();
                let one = (h - 3.0) / pdf::TEXT_HEIGHT;
                tb.size = style.size.min(one).max(5.0);
                s.u = t.rect[0] + 3.0;
                s.v = if h > tb.size * pdf::TEXT_HEIGHT * 2.6 {
                    t.rect[1] + 3.0
                } else {
                    t.rect[1] + (h - tb.size * pdf::TEXT_HEIGHT) / 2.0
                };
                if tb.align != Align::Left {
                    // Aligned in the box: the box's width is the line's.
                    s.u = match tb.align {
                        Align::Center => (t.rect[0] + t.rect[2]) / 2.0,
                        _ => t.rect[2] - 3.0,
                    };
                }
            }
            detect::Kind::Comb(cells) => {
                let c0 = cells[0];
                let (cw, ch) = (c0[2] - c0[0], c0[3] - c0[1]);
                tb.size = style.size.min(ch * 0.72).min(cw * 1.1).max(5.0);
                s.u = t.rect[0];
                s.v = t.rect[1];
                tb.cells = cells
                    .iter()
                    .map(|c| {
                        [
                            c[0] - t.rect[0],
                            c[1] - t.rect[1],
                            c[2] - t.rect[0],
                            c[3] - t.rect[1],
                        ]
                    })
                    .collect();
                tb.align = Align::Left;
            }
            detect::Kind::Check => {}
        }
        s.refit();
        self.dirty = true;
    }

    /// A mark in the middle of a small box (another click there takes it
    /// away again).
    fn mark_in(&mut self, page: usize, r: [f64; 4], mark: Mark) {
        let size = (r[2] - r[0]).min(r[3] - r[1]) * 0.82;
        let (cx, cy) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
        let existing = self.doc_pdf().and_then(|d| {
            d.stamps.iter().position(|s| {
                s.page == page
                    && matches!(s.kind, Kind::Mark(_))
                    && (s.u + s.w / 2.0 - cx).abs() < 2.0
                    && (s.v + s.h / 2.0 - cy).abs() < 2.0
            })
        });
        self.checkpoint();
        let color = self.style.color();
        let Some(d) = self.doc_pdf_mut() else { return };
        match existing {
            Some(i) => {
                d.stamps.remove(i);
                d.sel = None;
            }
            None => {
                d.stamps.push(Stamp {
                    page,
                    u: cx - size / 2.0,
                    v: cy - size / 2.0,
                    w: size,
                    h: size,
                    kind: Kind::Mark(mark),
                    color,
                });
                d.sel = Some(d.stamps.len() - 1);
            }
        }
        self.dirty = true;
    }

    /// A click with a mark tool: into the box there, else where clicked.
    pub fn place_mark(&mut self, page: usize, u: f64, v: f64, mark: Mark) {
        self.stop_edit(false);
        self.want_targets(page);
        if let Some(t) = self.target_at(page, u, v) {
            let small = matches!(t.kind, detect::Kind::Check)
                || (matches!(t.kind, detect::Kind::Box) && t.w() <= 30.0 && t.h() <= 30.0);
            if small {
                self.mark_in(page, t.rect, mark);
                return;
            }
        }
        let size = (self.style.size * 1.1).max(8.0);
        self.mark_in(
            page,
            [
                u - size / 2.0,
                v - size / 2.0,
                u + size / 2.0,
                v + size / 2.0,
            ],
            mark,
        );
    }

    /// A stamp following the pointer (signature, picture, a text from the
    /// details) snapped to the place under it.
    pub fn snap_placing(&mut self) {
        let Some(pl) = &self.placing else { return };
        let s = pl.stamp.clone();
        let (cu, cv) = (s.u + s.w / 2.0, s.v + s.h / 2.0);
        let Some(t) = self.target_at(s.page, cu, cv) else {
            return;
        };
        let mut s = s;
        match (&mut s.kind, &t.kind) {
            (Kind::Picture { w, h, .. }, detect::Kind::Line) => {
                // A signature sits on the line, a little over it.
                let ratio = *w as f64 / (*h).max(1) as f64;
                let nh = s.h.min(40.0);
                s.h = nh;
                s.w = nh * ratio;
                s.v = t.rect[1] - nh + nh * 0.18;
                s.u = s.u.max(t.rect[0]);
            }
            (Kind::Picture { w, h, .. }, detect::Kind::Box) => {
                let ratio = *w as f64 / (*h).max(1) as f64;
                let (bw, bh) = (t.w() - 4.0, t.h() - 4.0);
                let (mut nw, mut nh) = (bw, bw / ratio);
                if nh > bh {
                    nh = bh;
                    nw = bh * ratio;
                }
                s.w = nw;
                s.h = nh;
                s.u = t.rect[0] + 2.0;
                s.v = t.rect[1] + (t.h() - nh) / 2.0;
            }
            (Kind::Text(tb), detect::Kind::Line) => {
                s.u = s.u.max(t.rect[0] + 2.0);
                s.v = t.rect[1] - 1.5 - tb.size * pdf::TEXT_BASELINE;
            }
            (Kind::Text(tb), detect::Kind::Box) => {
                let one = (t.h() - 3.0) / pdf::TEXT_HEIGHT;
                tb.size = tb.size.min(one).max(5.0);
                s.u = t.rect[0] + 3.0;
                s.v = t.rect[1] + (t.h() - tb.size * pdf::TEXT_HEIGHT) / 2.0;
                s.refit();
            }
            _ => return,
        }
        if let Some(pl) = &mut self.placing {
            pl.stamp = s;
        }
    }

    // ------------------------------------------------------------ style

    /// Change the style, and the text being typed or chosen with it.
    pub fn restyle(&mut self, f: impl Fn(&mut Style)) {
        let mut st = self.style;
        f(&mut st);
        if st.face == Face::Hand && fonts::get(Face::Hand).is_none() {
            st.face = Face::Sans;
        }
        let target = match self.edit.as_ref().map(|e| e.on) {
            Some(Target2::Stamp(i)) => Some(i),
            _ => self.doc_pdf().and_then(|d| d.sel),
        };
        if let Some(i) = target {
            let is_text = self
                .doc_pdf()
                .and_then(|d| d.stamps.get(i))
                .is_some_and(|s| matches!(s.kind, Kind::Text(_) | Kind::Mark(_)));
            if is_text {
                let touched = self.edit.as_ref().is_some_and(|e| e.touched);
                if !touched {
                    self.checkpoint();
                    if let Some(e) = &mut self.edit {
                        e.touched = true;
                    }
                }
                // What changed, from the style before.
                let old = self.style;
                let Some(d) = self.doc_pdf_mut() else { return };
                let s = &mut d.stamps[i];
                s.color = st.color();
                if let Kind::Text(t) = &mut s.kind {
                    if st.face != old.face {
                        t.face = st.face;
                    }
                    if st.size != old.size {
                        t.size = (t.size + st.size - old.size).clamp(4.0, 96.0);
                    }
                    if st.align != old.align && t.cells.is_empty() {
                        t.align = st.align;
                    }
                    s.refit();
                } else if st.size != old.size {
                    let k = (st.size / old.size).clamp(0.5, 2.0);
                    let (cx, cy) = (s.u + s.w / 2.0, s.v + s.h / 2.0);
                    s.w = (s.w * k).clamp(4.0, 200.0);
                    s.h = s.w;
                    s.u = cx - s.w / 2.0;
                    s.v = cy - s.h / 2.0;
                }
            }
        }
        self.style = st;
        crate::state::save_style(&st);
        self.dirty = true;
    }

    // ------------------------------------------------------------ details

    pub fn details(&mut self) -> &mut Details {
        if self.my_details.is_none() {
            self.my_details = Some(details::load());
        }
        self.my_details.get_or_insert_with(Details::default)
    }

    /// The detail the field being typed in asks for, when it is empty.
    pub fn suggestion(&mut self) -> Option<(String, String)> {
        let Some(Target2::Field(i, _)) = self.edit.as_ref().map(|e| e.on) else {
            return None;
        };
        let f = self.field(i)?.clone();
        if !f.is_text() || !f.is_empty() {
            return None;
        }
        let d = self.details().clone();
        d.for_field(&f.label()).or_else(|| d.for_field(&f.name))
    }

    pub fn fill_suggestion(&mut self) {
        match self.suggestion() {
            Some((_, v)) => self.edit_insert(&v),
            None => self.flash(
                "No detail fits this field (the details are under My details)",
                false,
            ),
        }
    }

    /// The empty fields my details can fill: (field, value).
    pub fn detail_matches(&mut self) -> Vec<(usize, String)> {
        let det = self.details().clone();
        if det.is_empty() {
            return Vec::new();
        }
        let Some(fields) = self.doc_pdf().and_then(|d| d.fields.as_ref()) else {
            return Vec::new();
        };
        fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.is_text() && f.is_empty() && !f.read_only)
            .filter_map(|(i, f)| {
                det.for_field(&f.label())
                    .or_else(|| det.for_field(&f.name))
                    .map(|(_, v)| (i, v))
            })
            .collect()
    }

    /// Fill every empty field my details fit, as one step.
    pub fn fill_from_details(&mut self) {
        self.stop_edit(false);
        let m = self.detail_matches();
        if m.is_empty() {
            self.flash("No empty field asks for my details", false);
            return;
        }
        self.checkpoint();
        let n = m.len();
        for (i, v) in m {
            let max = self.field(i).and_then(|f| f.max_len);
            if let Some(f) = self.field_mut(i) {
                f.value = match max {
                    Some(mx) => v.chars().take(mx).collect(),
                    None => v,
                };
                f.changed = true;
            }
        }
        self.flash(
            &format!(
                "{n} field{} filled from my details; Ctrl+Z undoes",
                if n == 1 { "" } else { "s" }
            ),
            false,
        );
        self.dirty = true;
    }

    /// The details picker: a click puts the value in.
    pub fn open_details(&mut self, x: i32, y: i32) {
        let det = self.details().clone();
        let mut items = Vec::new();
        for (key, label, _) in details::KEYS {
            let v = det.get(key);
            let right = if v.is_empty() {
                "(empty: Enter writes it)".to_string()
            } else {
                v
            };
            items.push(MenuItem::new(label, MenuAct::Detail(key)).right(right));
        }
        let mut m = Menu::new("My details", items, x, y);
        m.hint = "Enter or click puts it in   E changes it   Esc".into();
        m.details = true;
        self.menu = Some(m);
    }

    /// Put text in: at the cursor when typing, else it follows the pointer
    /// until a click puts it down.
    pub fn insert_text(&mut self, s: String) {
        if self.edit_text().is_some() {
            self.edit_insert(&s);
            return;
        }
        let style = self.style;
        let mut tb = TextBox::new(&s, style.size, style.face, style.align);
        tb.align = Align::Left;
        let (w, h) = tb.measure();
        self.placing = Some(Placing {
            stamp: Stamp {
                page: 0,
                u: 0.0,
                v: 0.0,
                w,
                h,
                kind: Kind::Text(tb),
                color: style.color(),
            },
        });
        self.flash("Click where it goes", false);
        let (x, y) = self.mouse;
        self.follow_pointer(x, y);
    }

    /// D: today's date at the cursor, or to put down with a click.
    pub fn put_date(&mut self, fmt: usize) {
        self.date_fmt = fmt % DATE_FORMATS;
        crate::state::save_date_format(self.date_fmt);
        let s = today_as(fmt);
        if self.edit_text().is_some() {
            self.edit_insert(&s);
            return;
        }
        // A date chosen: the next format.
        let sel = self.doc_pdf().and_then(|d| d.sel);
        if let Some(i) = sel {
            let is_date = self
                .doc_pdf()
                .and_then(|d| d.stamps.get(i))
                .is_some_and(|s| matches!(&s.kind, Kind::Text(t) if t.date.is_some()));
            if is_date {
                self.checkpoint();
                if let Some(d) = self.doc_pdf_mut() {
                    let st = &mut d.stamps[i];
                    if let Kind::Text(t) = &mut st.kind {
                        let next = (t.date.unwrap_or(0) + 1) % DATE_FORMATS;
                        t.text = today_as(next);
                        t.date = Some(next);
                        st.refit();
                        self.date_fmt = next;
                    }
                }
                crate::state::save_date_format(self.date_fmt);
                let m = format!(
                    "Date as {}; D again for the next format",
                    today_as(self.date_fmt)
                );
                self.flash(&m, false);
                return;
            }
        }
        self.insert_text(s);
        if let Some(pl) = &mut self.placing {
            if let Kind::Text(t) = &mut pl.stamp.kind {
                t.date = Some(self.date_fmt);
            }
        }
        self.flash(
            "Click where the date goes; D on a date changes its format",
            false,
        );
    }

    // ------------------------------------------------------------ pages

    /// Ctrl+E: the stamp chosen (initials, a reference) on every page, at
    /// the same place.
    pub fn every_page(&mut self) {
        let Some(d) = self.doc_pdf() else { return };
        let Some(i) = d.sel.or(match self.edit.as_ref().map(|e| e.on) {
            Some(Target2::Stamp(i)) => Some(i),
            _ => None,
        }) else {
            self.flash(
                "Put your initials (Shift+I) or a text on one page first, then Ctrl+E",
                false,
            );
            return;
        };
        let s = d.stamps[i].clone();
        let pages = d.info.pages.clone();
        let (pw, ph) = pages[s.page].shown();
        let others: Vec<usize> = (0..pages.len())
            .filter(|p| *p != s.page)
            .filter(|p| !d.stamps.iter().any(|o| o.page == *p && o.kind == s.kind))
            .collect();
        if others.is_empty() {
            self.flash("It is on every page already", false);
            return;
        }
        self.stop_edit(false);
        self.checkpoint();
        let n = others.len();
        if let Some(d) = self.doc_pdf_mut() {
            for p in others {
                let (w, h) = pages[p].shown();
                let mut c = s.clone();
                c.page = p;
                c.u = s.u / pw * w;
                c.v = s.v / ph * h;
                d.stamps.push(c);
            }
        }
        self.flash(
            &format!(
                "Put on {n} more page{}; Ctrl+Z takes them away",
                if n == 1 { "" } else { "s" }
            ),
            false,
        );
        self.dirty = true;
    }

    // ------------------------------------------------------------ pictures

    /// A picture from a file, to put on the page (a photo, a logo, an ID).
    pub fn picture_from(&mut self, p: &std::path::Path) {
        let p = crate::files::expand_home(p);
        match crate::picture::load(&p) {
            Ok(pic) => {
                let mut img = pic.image;
                let (w, h) = img.dimensions();
                let long = w.max(h);
                if long > 1800 {
                    let k = 1800.0 / long as f64;
                    img = crate::picture::resize(
                        &img,
                        ((w as f64 * k) as u32).max(1),
                        ((h as f64 * k) as u32).max(1),
                    );
                }
                let (w, h) = img.dimensions();
                let pw = 180.0f64;
                let ph = pw * h as f64 / w.max(1) as f64;
                self.placing = Some(Placing {
                    stamp: Stamp {
                        page: 0,
                        u: 0.0,
                        v: 0.0,
                        w: pw,
                        h: ph,
                        kind: Kind::Picture {
                            w,
                            h,
                            rgba: std::sync::Arc::new(img.into_raw()),
                            role: Role::Image,
                        },
                        color: [0.0; 3],
                    },
                });
                self.start_filling();
                self.flash(
                    "Click where the picture goes; drag its corner to resize",
                    false,
                );
                let (x, y) = self.mouse;
                self.follow_pointer(x, y);
            }
            Err(e) => self.flash(&format!("Not a picture: {e}"), true),
        }
    }

    /// Put the stamp that follows the pointer down (a step to undo).
    pub fn put_down(&mut self) {
        let Some(pl) = self.placing.take() else {
            return;
        };
        self.checkpoint();
        let Some(d) = self.doc_pdf_mut() else { return };
        d.stamps.push(pl.stamp);
        d.sel = Some(d.stamps.len() - 1);
        self.flash(
            "Drag moves it, the corner resizes, Delete removes; Ctrl+E puts it on every page",
            false,
        );
    }

    // ------------------------------------------------------------ saving

    /// Ctrl+S (fillable) and Ctrl+Shift+S (locked): a filled copy,
    /// "name (filled).pdf"; the original stays.
    pub fn save_filled(&mut self, flat: bool) -> bool {
        self.stop_edit(false);
        let Some(d) = self.doc_pdf() else {
            return false;
        };
        let has_fields = d.fields.as_ref().is_some_and(|f| !f.is_empty());
        if d.stamps.is_empty() && !d.fields_changed() && !(flat && has_fields) {
            return false;
        }
        let missing: Vec<String> = d
            .fields
            .as_ref()
            .map(|f| {
                f.iter()
                    .filter(|f| f.required && f.is_empty())
                    .map(|f| f.label())
                    .collect()
            })
            .unwrap_or_default();
        let label = if flat { "filled, locked" } else { "filled" };
        let to = pdf::named_copy(&d.path, label);
        let mut fields = d.fields.clone().unwrap_or_default();
        if flat {
            // Every field is drawn from the values, changed or not.
            for f in fields
                .iter_mut()
                .filter(|f| f.is_text() || matches!(f.kind, FKind::Choice { .. }))
            {
                f.changed = true;
            }
        }
        let r =
            pdf::write_fill(&d.src, &to, &d.info.pages, &d.stamps, &fields, flat).and_then(|_| {
                match &d.password {
                    Some(pw) => crate::pdfops::encrypt_in_place(&to, pw),
                    None => Ok(()),
                }
            });
        match r {
            Ok(()) => {
                let pw = d.password.clone();
                if let Some(d) = self.doc_pdf_mut() {
                    d.discard();
                }
                if let Some(pw) = pw {
                    self.passwords.insert(to.clone(), pw);
                }
                let name = name_of(&to);
                self.after_save(to);
                self.load_current();
                self.refit();
                let mut m = if flat {
                    format!("Saved as {name}: locked, the values are part of the pages now")
                } else {
                    format!("Saved as {name}; the original is unchanged")
                };
                if !missing.is_empty() {
                    m.push_str(&format!(
                        "; {} required field{} still empty: {}",
                        missing.len(),
                        if missing.len() == 1 { " is" } else { "s are" },
                        missing.join(", ")
                    ));
                }
                self.flash(&m, !missing.is_empty());
                true
            }
            Err(e) => {
                self.flash(&format!("Not saved: {e}"), true);
                false
            }
        }
    }

    /// A copy of a flat form with real fields where its lines and boxes
    /// are, named after the words beside them.
    pub fn make_fillable(&mut self) {
        if self.task.is_some() {
            self.flash("Busy: wait for the work running now", false);
            return;
        }
        let Some(d) = self.doc_pdf() else { return };
        if d.fields.as_ref().is_some_and(|f| !f.is_empty()) {
            self.flash("This PDF has form fields already", false);
            return;
        }
        let (src, pages, to) = (
            d.src.clone(),
            d.info.pages.clone(),
            pdf::named_copy(&d.path, "fillable"),
        );
        self.task = Some(Task::spawn("Making the form fillable", move |p, _| {
            let words = crate::pdftext::read(&src).ok();
            let mut new = Vec::new();
            for (i, _) in pages.iter().enumerate() {
                p.set(i, pages.len(), "looking for lines and boxes");
                let targets = detect::page(&src, i + 1)?;
                let ws = words.as_ref().and_then(|w| w.get(i));
                new.extend(new_fields(
                    i,
                    &targets,
                    ws.map(|w| w.as_slice()).unwrap_or(&[]),
                ));
            }
            if new.is_empty() {
                return Ok(TaskOut {
                    message: "No lines or boxes to make fields of were found".into(),
                    ..Default::default()
                });
            }
            let n = forms::make_fillable(&src, &to, &pages, &new)?;
            Ok(TaskOut {
                message: format!(
                    "{} with {n} field{}: they can be filled in in any PDF viewer",
                    name_of(&to),
                    if n == 1 { "" } else { "s" }
                ),
                open: Some(to),
                refresh: true,
            })
        }));
        self.dirty = true;
    }

    // ------------------------------------------------------------ menus

    pub fn menu_key(&mut self, sym: u32) -> bool {
        let Some(m) = &mut self.menu else {
            return false;
        };
        match sym {
            keys::ESCAPE => self.menu = None,
            keys::UP => m.step(-1),
            keys::DOWN | TAB => m.step(1),
            keys::RETURN | keys::KP_ENTER | 0x20 => {
                let act = m.items.get(m.sel).and_then(|i| i.act.clone());
                self.menu = None;
                if let Some(a) = act {
                    self.menu_act(a);
                }
            }
            0x65 | 0x45 if m.details => {
                if let Some(MenuAct::Detail(key)) = m.items.get(m.sel).and_then(|i| i.act.clone()) {
                    self.menu = None;
                    self.menu_act(MenuAct::EditDetail(key));
                }
            }
            _ => {
                // A letter jumps to the first item starting with it.
                if let Some(c) = crate::app::keysym_char(sym).map(|c| c.to_lowercase().to_string())
                {
                    if let Some(i) = m
                        .items
                        .iter()
                        .position(|it| it.act.is_some() && it.label.to_lowercase().starts_with(&c))
                    {
                        m.sel = i;
                    }
                }
            }
        }
        self.dirty = true;
        true
    }

    pub fn menu_act(&mut self, a: MenuAct) {
        match a {
            MenuAct::Choice(i, v) => {
                if self.field(i).is_some_and(|f| f.value != v) {
                    self.checkpoint();
                    if let Some(f) = self.field_mut(i) {
                        f.value = v;
                        f.changed = true;
                    }
                }
            }
            MenuAct::Date(f) => self.put_date(f),
            MenuAct::Face(f) => self.restyle(|s| s.face = f),
            MenuAct::Size(z) => self.restyle(|s| s.size = z),
            MenuAct::Blue(b) => self.restyle(|s| s.blue = b),
            MenuAct::Align(al) => self.restyle(|s| s.align = al),
            MenuAct::Detail(key) => {
                let v = self.details().get(key);
                if v.is_empty() {
                    self.menu_act(MenuAct::EditDetail(key));
                } else {
                    self.insert_text(v);
                }
            }
            MenuAct::EditDetail(key) => {
                let v = self.details().get(key);
                self.ask_with(
                    Ask::Detail(key),
                    &format!("{} (kept only on this computer):", details::label_of(key)),
                    v,
                );
            }
            MenuAct::Sign { initials, fresh } => self.start_pad(initials, fresh),
            MenuAct::Save { flat } => {
                if !self.save_filled(flat) {
                    self.flash("Nothing filled in yet", false);
                }
            }
            MenuAct::MakeFillable => self.make_fillable(),
        }
        self.dirty = true;
    }

    /// A detail written in its question: kept, and put in.
    pub fn detail_submit(&mut self, key: &'static str, text: &str) {
        self.details().set(key, text);
        let d = self.details().clone();
        if let Err(e) = details::save(&d) {
            self.flash(&format!("Not saved: {e}"), true);
            return;
        }
        if !text.trim().is_empty() {
            self.insert_text(text.trim().to_string());
        }
    }

    pub fn menu_rect(&self) -> Option<(Rect, i32)> {
        let m = self.menu.as_ref()?;
        let size = self.ui.size(self.font_px);
        let lh = size.height + 8;
        let tw = |s: &str| s.chars().count() as i32 * (size.height / 2 + 1);
        let w = m
            .items
            .iter()
            .map(|i| {
                tw(&i.label)
                    + if i.right.is_empty() {
                        0
                    } else {
                        tw(&i.right) + 30
                    }
            })
            .max()
            .unwrap_or(100)
            .max(tw(&m.title))
            .max(tw(&m.hint))
            + 40;
        let full = Rect::new(0, 0, self.cv.tile.w, self.cv.tile.h);
        let w = w.min(full.w - 20).max(160);
        let rows = m.items.len() as i32;
        let h = (rows + 2) * lh + 12;
        let h = h.min(full.h - 20);
        let x = m.x.clamp(10, (full.w - w - 10).max(10));
        let y = if m.y + h > full.h - 10 {
            (m.y - h - 30).max(10)
        } else {
            m.y
        };
        Some((Rect::new(x, y, w, h), lh))
    }

    /// A click on an open menu: true when it was in it (outside closes it).
    pub fn menu_click(&mut self, x: i32, y: i32) -> bool {
        let Some((r, lh)) = self.menu_rect() else {
            return false;
        };
        if !r.contains(x, y) {
            self.menu = None;
            return true;
        }
        let row = (y - r.y - 6 - lh) / lh;
        let Some(m) = &mut self.menu else { return true };
        let first = m.first_row(r.h, lh);
        let i = (row + first as i32).max(0) as usize;
        if row >= 0 && i < m.items.len() && m.items[i].act.is_some() {
            m.sel = i;
            let a = m.items[i].act.clone();
            self.menu = None;
            if let Some(a) = a {
                self.menu_act(a);
            }
        }
        true
    }

    pub fn draw_menu(&mut self) {
        let Some((r, lh)) = self.menu_rect() else {
            return;
        };
        let Some(m) = self.menu.clone() else { return };
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        self.cv.fill(
            Rect::new(r.x + 4, r.y + 4, r.w, r.h),
            crate::theme::blend(p.background, 0x000000, 0.6),
        );
        self.cv.fill(r, p.background);
        self.cv.frame(r, p.border, 1);
        self.cv.fill(Rect::new(r.x, r.y, r.w, 2), p.mark());
        let title = self.ui.ellipsize(&m.title, size, r.w - 20);
        self.ui
            .draw(&mut self.cv, r.x + 10, r.y + 6, &title, size, p.mark());
        let first = m.first_row(r.h, lh);
        let rows_fit = ((r.h - 12) / lh - 2).max(1) as usize;
        for (k, it) in m.items.iter().enumerate().skip(first).take(rows_fit) {
            let y = r.y + 6 + lh * (k - first + 1) as i32;
            if k == m.sel {
                self.cv
                    .fill(Rect::new(r.x + 2, y - 3, r.w - 4, lh), p.selected);
            }
            let (c, x) = if it.act.is_none() {
                (p.muted, r.x + 10)
            } else {
                (p.foreground, r.x + 18)
            };
            let mark = if it.on { "● " } else { "" };
            let label = format!("{mark}{}", it.label);
            let lw = self.ui.width(&label, size);
            self.ui.draw(&mut self.cv, x, y, &label, size, c);
            if !it.right.is_empty() {
                let room = r.w - (x - r.x) - lw - 30;
                let right = self.ui.ellipsize(&it.right, size, room.max(20));
                let rw = self.ui.width(&right, size);
                self.ui
                    .draw(&mut self.cv, r.x + r.w - rw - 12, y, &right, size, p.muted);
            }
        }
        let hint = self.ui.ellipsize(&m.hint, size, r.w - 20);
        self.ui
            .draw(&mut self.cv, r.x + 10, r.y + r.h - lh, &hint, size, p.muted);
    }

    // ------------------------------------------------------------ fill bar

    fn bar_buttons(&mut self) -> Vec<(Btn, String, bool)> {
        let tool = self.tool;
        let has_initials = crate::app::App::initials_path().exists();
        let mut v = vec![
            (Btn::Text, "Text".to_string(), false),
            (
                Btn::Mark(Mark::Check),
                "✓".into(),
                tool == Tool::Mark(Mark::Check),
            ),
            (
                Btn::Mark(Mark::Cross),
                "✗".into(),
                tool == Tool::Mark(Mark::Cross),
            ),
            (
                Btn::Mark(Mark::Dot),
                "●".into(),
                tool == Tool::Mark(Mark::Dot),
            ),
            (Btn::Date, "Date".into(), false),
            (Btn::Sign, "Sign".into(), false),
            (
                Btn::Initials,
                if has_initials {
                    "Initials"
                } else {
                    "Initials…"
                }
                .into(),
                false,
            ),
            (Btn::Picture, "Picture".into(), false),
            (Btn::Details, "My details".into(), false),
            (Btn::Style, format!("Aa {}", self.style.label()), false),
        ];
        let sel_stamp = self.doc_pdf().and_then(|d| d.sel).is_some();
        if sel_stamp && self.doc_pdf().is_some_and(|d| d.info.pages.len() > 1) {
            v.push((Btn::Every, "Every page".into(), false));
        }
        let n = self.detail_matches().len();
        if n > 0 {
            v.push((Btn::FillDetails, format!("Fill {n} from my details"), false));
        }
        if self.field_count() > 0 {
            v.push((Btn::NextEmpty, "Next empty".into(), false));
        }
        v.push((Btn::Save, "Save…".into(), false));
        v
    }

    /// The fill bar: the tools as buttons over the document.
    pub fn draw_fill_bar(&mut self) {
        self.bar_hits.clear();
        if !self.fill_bar_on() {
            return;
        }
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        let full = self.full_view();
        let bh = self.fill_bar_h();
        let bar = Rect::new(full.x + self.side_w(), full.y, full.w - self.side_w(), bh);
        self.cv.fill(bar, p.surface);
        self.cv
            .fill(Rect::new(bar.x, bar.y + bar.h - 1, bar.w, 1), p.border);
        let btns = self.bar_buttons();
        let pad = 9;
        let gap = 4;
        let mut x = bar.x + 8;
        let y = bar.y + (bh - size.height - 6) / 2;
        let save_w = self.ui.width("Save…", size) + 2 * pad;
        for (b, label, on) in btns {
            let w = self.ui.width(&label, size) + 2 * pad;
            let last = b == Btn::Save;
            let bx = if last { bar.x + bar.w - w - 8 } else { x };
            if !last && bx + w > bar.x + bar.w - save_w - 16 {
                continue;
            }
            let r = Rect::new(bx, y, w, size.height + 6);
            let hover = r.contains(self.mouse.0, self.mouse.1);
            let bg = if on {
                p.selected
            } else if hover {
                crate::theme::blend(p.surface, p.foreground, 0.08)
            } else {
                p.background
            };
            self.cv.fill(r, bg);
            let strong = matches!(b, Btn::FillDetails | Btn::Save);
            let edge = if on || strong { p.mark() } else { p.border };
            self.cv.frame(r, edge, 1);
            let c = p.foreground;
            self.ui.draw(&mut self.cv, bx + pad, y + 3, &label, size, c);
            self.bar_hits.push((r, b));
            if !last {
                x += w + gap;
                if matches!(b, Btn::Mark(Mark::Dot) | Btn::Picture | Btn::Style) {
                    x += 8;
                }
            }
        }
    }

    /// A click on the fill bar: true when it was on it.
    pub fn bar_click(&mut self, x: i32, y: i32) -> bool {
        if !self.fill_bar_on() {
            return false;
        }
        let full = self.full_view();
        if y < full.y || y >= full.y + self.fill_bar_h() || x < full.x + self.side_w() {
            return false;
        }
        let Some((r, b)) = self
            .bar_hits
            .iter()
            .find(|(r, _)| r.contains(x, y))
            .cloned()
        else {
            return true;
        };
        self.bar_press(b, r.x, r.y + r.h + 2);
        true
    }

    pub fn bar_press(&mut self, b: Btn, mx: i32, my: i32) {
        match b {
            Btn::Text => {
                self.stop_edit(false);
                self.tool = Tool::None;
                self.flash("Click where the text goes and type", false);
            }
            Btn::Mark(m) => {
                self.stop_edit(false);
                self.tool = if self.tool == Tool::Mark(m) {
                    Tool::None
                } else {
                    Tool::Mark(m)
                };
                if self.tool != Tool::None {
                    let s = m.symbol();
                    self.flash(
                        &format!(
                            "{s}: click a box to tick it (again to clear), or anywhere; Esc done"
                        ),
                        false,
                    );
                }
            }
            Btn::Date => {
                let items: Vec<MenuItem> = (0..DATE_FORMATS)
                    .map(|f| MenuItem::new(today_as(f), MenuAct::Date(f)).on(f == self.date_fmt))
                    .collect();
                let mut m = Menu::new("Today's date", items, mx, my);
                m.sel = self.date_fmt;
                m.hint = "Enter puts it (D does it at once)   Esc".into();
                self.menu = Some(m);
            }
            Btn::Sign | Btn::Initials => {
                let initials = b == Btn::Initials;
                let saved = if initials {
                    App::initials_path()
                } else {
                    App::signature_path()
                }
                .exists();
                if !saved {
                    self.start_pad(initials, true);
                } else {
                    let what = if initials { "initials" } else { "signature" };
                    let items = vec![
                        MenuItem::new(
                            format!("My {what}"),
                            MenuAct::Sign {
                                initials,
                                fresh: false,
                            },
                        )
                        .right(if initials { "Shift+I" } else { "S" }),
                        MenuItem::new(
                            format!("Draw new {what}"),
                            MenuAct::Sign {
                                initials,
                                fresh: true,
                            },
                        )
                        .right(if initials { "" } else { "Shift+S" }),
                    ];
                    self.menu = Some(Menu::new(
                        if initials { "Initials" } else { "Signature" },
                        items,
                        mx,
                        my,
                    ));
                }
            }
            Btn::Picture => {
                let dir = crate::files::home().join("Pictures");
                let start = if dir.is_dir() {
                    format!("{}/", dir.display())
                } else {
                    format!("{}/", crate::files::home().display())
                };
                self.ask_with(
                    Ask::Picture,
                    "Picture to put on the page (or drop one on the window):",
                    start,
                );
            }
            Btn::Details => self.open_details(mx, my),
            Btn::Style => self.open_style(mx, my),
            Btn::FillDetails => self.fill_from_details(),
            Btn::NextEmpty => self.tab(false, true),
            Btn::Every => self.every_page(),
            Btn::Save => {
                let items = vec![
                    MenuItem::new("Save a filled copy", MenuAct::Save { flat: false })
                        .right("Ctrl+S"),
                    MenuItem::new(
                        "Save locked (nobody can change it)",
                        MenuAct::Save { flat: true },
                    )
                    .right("Ctrl+Shift+S"),
                    MenuItem::new("Make this flat form fillable", MenuAct::MakeFillable),
                ];
                let mut m = Menu::new("Save", items, mx - 200, my);
                m.hint = "The original is never changed   Esc".into();
                self.menu = Some(m);
            }
        }
        self.dirty = true;
    }

    pub fn open_style(&mut self, x: i32, y: i32) {
        let st = self.style;
        let mut items = vec![MenuItem::heading("Font")];
        for f in fonts::available() {
            items.push(MenuItem::new(f.label(), MenuAct::Face(f)).on(f == st.face));
        }
        items.push(MenuItem::heading("Size"));
        for z in SIZES {
            items.push(
                MenuItem::new(format!("{} pt", fmt_size(z)), MenuAct::Size(z))
                    .on((z - st.size).abs() < 0.05),
            );
        }
        items.push(MenuItem::heading("Colour"));
        items.push(MenuItem::new("Black", MenuAct::Blue(false)).on(!st.blue));
        items.push(MenuItem::new("Blue", MenuAct::Blue(true)).on(st.blue));
        items.push(MenuItem::heading("Alignment"));
        for al in [Align::Left, Align::Center, Align::Right] {
            let l = al.label();
            let label = l[..1].to_uppercase() + &l[1..];
            items.push(MenuItem::new(label, MenuAct::Align(al)).on(al == st.align));
        }
        let mut m = Menu::new("Text style", items, x, y);
        m.hint = "Changes the text chosen too   Ctrl+Up Down size".into();
        self.menu = Some(m);
    }

    // ------------------------------------------------------------ drawing

    /// The face's font for the window (the same file the PDF gets).
    fn face_text(faces: &mut HashMap<Face, Option<Text>>, face: Face) -> Option<&mut Text> {
        faces
            .entry(face)
            .or_insert_with(|| {
                fonts::get(face)
                    .or_else(|| fonts::get(Face::Sans))
                    .and_then(|f| Text::new(Some(&f.path.to_string_lossy())).ok())
            })
            .as_mut()
    }

    /// Text at a baseline, in a face (the window's sans when it has none).
    #[allow(clippy::too_many_arguments)]
    fn draw_in_face(&mut self, face: Face, x: f64, base: f64, s: &str, px: f32, color: u32) {
        if px < 2.5 || s.is_empty() {
            return;
        }
        match Self::face_text(&mut self.faces, face) {
            Some(t) => {
                let size = t.size(px);
                t.draw_subpixel(&mut self.cv, x as f32, base as f32, s, size, color);
            }
            None => {
                let size = self.sans.size(px);
                let top = base.round() as i32 - size.ascent;
                self.sans
                    .draw(&mut self.cv, x.round() as i32, top, s, size, color);
            }
        }
    }

    fn cursor_bar(&mut self, x: f64, base: f64, px: f64) {
        let c = self.pal.mark();
        let r = Rect::new(
            x.round() as i32,
            (base - px * 0.9).round() as i32,
            2,
            (px * 1.15).round().max(6.0) as i32,
        );
        self.cv.fill(r, c);
    }

    /// A text, a mark or a picture put on the page, at (px, py) for the
    /// page's corner on screen.
    pub fn draw_stamp(&mut self, idx: Option<usize>, s: &Stamp, px: f64, py: f64, selected: bool) {
        let z = self.zoom;
        let r = Rect::new(
            (px + s.u * z).round() as i32,
            (py + s.v * z).round() as i32,
            (s.w * z).round().max(1.0) as i32,
            (s.h * z).round().max(1.0) as i32,
        );
        let editing = idx.is_some()
            && matches!(self.edit.as_ref().map(|e| e.on), Some(Target2::Stamp(i)) if Some(i) == idx);
        let color = ((s.color[0] * 255.0) as u32) << 16
            | ((s.color[1] * 255.0) as u32) << 8
            | (s.color[2] * 255.0) as u32;
        match &s.kind {
            Kind::Picture { w, h, rgba, .. } => {
                let (iw, ih) = (*w as usize, *h as usize);
                let clip = self.view();
                for y in 0..r.h {
                    let yy = r.y + y;
                    if yy < clip.y || yy >= clip.y + clip.h {
                        continue;
                    }
                    let sy = (((y as f64 + 0.5) * ih as f64 / r.h as f64) as usize).min(ih - 1);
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
            Kind::Mark(m) => {
                let (x0, y0, w, h) = (px + s.u * z, py + s.v * z, s.w * z, s.h * z);
                let to = |p: (f64, f64)| (x0 + p.0 * w, y0 + (1.0 - p.1) * h);
                let lw = (0.13 * w).max(1.2);
                if *m == Mark::Dot {
                    let c = to((0.5, 0.5));
                    self.cv.stroke(&[c, c], color, 0.6 * w);
                } else {
                    for line in m.strokes() {
                        let pts: Vec<(f64, f64)> = line.into_iter().map(to).collect();
                        self.cv.stroke(&pts, color, lw);
                    }
                }
            }
            Kind::Text(t) => {
                let cursor = if editing {
                    self.edit.as_ref().map(|e| e.cursor)
                } else {
                    None
                };
                let size_px = t.size * z;
                if editing {
                    // A light frame shows where the typing goes.
                    let fr = r.inset(-3);
                    self.cv.tint(fr, 0xffffff, 120);
                    self.cv.dashed(fr, self.pal.mark(), 3);
                }
                if t.cells.is_empty() {
                    let lines: Vec<String> = t.lines().iter().map(|l| l.to_string()).collect();
                    let mut count = 0;
                    for (k, line) in lines.iter().enumerate() {
                        let lx = t.align.x(t.width_of(line), s.w, 0.0);
                        let base = py
                            + (s.v + t.size * (pdf::TEXT_BASELINE + k as f64 * pdf::TEXT_HEIGHT))
                                * z;
                        let x = px + (s.u + lx) * z;
                        self.draw_in_face(t.face, x, base, line, size_px as f32, color);
                        let len = line.chars().count();
                        if let Some(c) = cursor {
                            if c >= count && c <= count + len {
                                let pre: String = line.chars().take(c - count).collect();
                                let cx = x + t.width_of(&pre) * z;
                                self.cursor_bar(cx, base, size_px);
                            }
                        }
                        count += len + 1;
                    }
                } else {
                    // The cells, faintly, so the comb is seen while typing.
                    if editing {
                        for c in &t.cells {
                            let cr = Rect::new(
                                (px + (s.u + c[0]) * z).round() as i32,
                                (py + (s.v + c[1]) * z).round() as i32,
                                ((c[2] - c[0]) * z).round() as i32,
                                ((c[3] - c[1]) * z).round() as i32,
                            );
                            self.cv.tint(cr.inset(2), 0x2f6fdf, 30);
                        }
                    }
                    let places = t.comb_places();
                    for (ch, x, base) in &places {
                        self.draw_in_face(
                            t.face,
                            px + (s.u + x) * z,
                            py + (s.v + base) * z,
                            &ch.to_string(),
                            size_px as f32,
                            color,
                        );
                    }
                    if let Some(c) = cursor {
                        let cell = t.cells.get(c).copied().or_else(|| {
                            t.cells.last().map(|l| {
                                let k = (c + 1 - t.cells.len()) as f64 * (l[2] - l[0]);
                                [l[0] + k, l[1], l[2] + k, l[3]]
                            })
                        });
                        if let Some(cell) = cell {
                            let base = py + (s.v + (cell[1] + cell[3]) / 2.0 + t.size * 0.35) * z;
                            self.cursor_bar(px + (s.u + cell[0] + 2.0) * z, base, size_px);
                        }
                    }
                }
            }
        }
        if selected && !editing {
            let a = self.pal.mark();
            self.cv.dashed(r.inset(-2), a, 3);
            self.cv
                .fill(Rect::new(r.x + r.w - 3, r.y + r.h - 3, 7, 7), a);
        }
    }

    /// The form's fields on page `i`: lit up softly (required ones in red),
    /// the one typed in framed, the values as they will be saved.
    pub fn draw_fields(&mut self, i: usize, x: f64, y: f64) {
        let z = self.zoom;
        let Doc::Pdf(d) = &self.doc else { return };
        let Some(fields) = &d.fields else { return };
        let focus = match self.edit.as_ref().map(|e| (e.on, e.cursor)) {
            Some((Target2::Field(a, b), c)) => Some((a, b, c)),
            _ => None,
        };
        let hover = self.field_at(self.mouse.0, self.mouse.1).map(|h| h.0);
        let mut draws = Vec::new();
        for (k, f) in fields.iter().enumerate() {
            for (wi, w) in f.widgets.iter().enumerate().filter(|(_, w)| w.page == i) {
                draws.push((k, wi, f.clone(), w.clone()));
            }
        }
        let mark = self.pal.mark();
        for (k, wi, f, w) in draws {
            let r = Rect::new(
                (x + w.rect[0] * z).floor() as i32,
                (y + w.rect[1] * z).floor() as i32,
                ((w.rect[2] - w.rect[0]) * z).ceil().max(1.0) as i32 + 1,
                ((w.rect[3] - w.rect[1]) * z).ceil().max(1.0) as i32 + 1,
            );
            let focused = focus.is_some_and(|(a, b, _)| a == k && b == wi);
            let shows = f.changed || focused;
            if shows && !matches!(f.kind, FKind::Check | FKind::Radio) {
                self.cv.fill(r, 0xffffff);
            }
            if f.read_only {
                continue;
            }
            let empty = f.is_empty();
            let alpha = if focused {
                26
            } else if hover == Some(k) {
                70
            } else if empty {
                42
            } else {
                18
            };
            let tint = if f.required && empty {
                0xd8433a
            } else {
                0x2f6fdf
            };
            self.cv.tint(r, tint, alpha);
            if focused {
                self.cv.frame(r.inset(-1), mark, 2);
            } else if f.required && empty {
                self.cv.frame(r, 0xd8433a, 1);
            }
            if f.required && empty {
                // A small red corner: required.
                let s = (r.h / 3).clamp(4, 9);
                for t in 0..s {
                    self.cv
                        .fill(Rect::new(r.x + r.w - s + t, r.y + t, s - t, 1), 0xd8433a);
                }
            }
            match &f.kind {
                FKind::Check | FKind::Radio => {
                    if f.changed && f.is_on(&w) {
                        let s = r.inset((r.w.min(r.h) / 5).max(1));
                        if matches!(f.kind, FKind::Check) {
                            let pts = vec![
                                (s.x as f64, (s.y + s.h / 2) as f64),
                                ((s.x + s.w / 3) as f64, (s.y + s.h) as f64),
                                ((s.x + s.w) as f64, s.y as f64),
                            ];
                            self.cv.stroke(&pts, 0x111111, (z * 1.6).max(1.5));
                        } else {
                            let c = ((s.x + s.w / 2) as f64, (s.y + s.h / 2) as f64);
                            self.cv.stroke(&[c, c], 0x111111, s.w.min(s.h) as f64 * 0.8);
                        }
                    } else if f.changed {
                        // Cleared here though the page may still show it.
                        self.cv.fill(r.inset(1), 0xffffff);
                        self.cv.tint(r, tint, alpha);
                    }
                }
                _ => {
                    if !shows {
                        continue;
                    }
                    let value = forms::shown_value(&f);
                    let lay = forms::layout(&f, &w, &value);
                    let size_px = lay.size * z;
                    if w.turn != 0 {
                        // Turned widgets: the value, unturned.
                        let line = value.lines().next().unwrap_or("").to_string();
                        self.draw_in_face(
                            f.face,
                            r.x as f64 + 2.0,
                            (r.y + r.h) as f64 - 3.0,
                            &line,
                            size_px as f32,
                            0x111111,
                        );
                        continue;
                    }
                    if !lay.cells.is_empty() && focused {
                        for c in &lay.cells {
                            let cr = Rect::new(
                                (x + (w.rect[0] + c.0) * z).round() as i32 + 1,
                                r.y + 2,
                                ((c.1 - c.0) * z).round() as i32 - 2,
                                r.h - 4,
                            );
                            self.cv.tint(cr, 0x2f6fdf, 22);
                        }
                    }
                    self.cv.set_clip(r.intersect(&self.view()));
                    for (s, px_, base) in &lay.pieces {
                        let sx = x + (w.rect[0] + px_) * z;
                        let sy = y + (w.rect[1] + base) * z;
                        self.draw_in_face(f.face, sx, sy, s, size_px as f32, 0x111111);
                    }
                    let typed_in = matches!(
                        f.kind,
                        FKind::Text { .. } | FKind::Choice { edit: true, .. }
                    );
                    if let Some((_, _, c)) =
                        focus.filter(|(a, b, _)| *a == k && *b == wi && typed_in)
                    {
                        let face = f.face;
                        let sz = lay.size;
                        let (cx, base) = cursor_place(
                            &lay,
                            &value,
                            c,
                            &|s| pdf::text_width(face, s, sz),
                            w.rect[3] - w.rect[1],
                        );
                        self.cursor_bar(
                            x + (w.rect[0] + cx) * z,
                            y + (w.rect[1] + base) * z,
                            size_px,
                        );
                    }
                    let v = self.view();
                    self.cv.set_clip(v);
                }
            }
        }
    }

    /// Under the field typed in, the detail that fits it (a click puts it in).
    pub fn draw_suggestion(&mut self) {
        self.suggest_hit = None;
        let Some((label, value)) = self.suggestion() else {
            return;
        };
        let Some(Target2::Field(i, k)) = self.edit.as_ref().map(|e| e.on) else {
            return;
        };
        let Some(r) = self.widget_screen(i, k) else {
            return;
        };
        let p = self.pal;
        let size = self.ui.size(self.font_px);
        let text = format!("{label}: {value}   (click or Ctrl+Space)");
        let w = self.ui.width(&text, size) + 16;
        let chip = Rect::new(r.x, r.y + r.h + 3, w, size.height + 8);
        self.cv.fill(
            Rect::new(chip.x + 2, chip.y + 2, chip.w, chip.h),
            crate::theme::blend(p.background, 0, 0.5),
        );
        self.cv.fill(chip, p.background);
        self.cv.frame(chip, p.mark(), 1);
        self.ui.draw(
            &mut self.cv,
            chip.x + 8,
            chip.y + 4,
            &text,
            size,
            p.foreground,
        );
        self.suggest_hit = Some(chip);
    }

    /// The place under the pointer, outlined, so a click's meaning is seen.
    pub fn draw_target_hint(&mut self, i: usize, x: f64, y: f64) {
        let fill_ui = self.form || matches!(self.tool, Tool::Mark(_)) || self.placing.is_some();
        if !fill_ui || !matches!(self.drag, crate::app::Drag::None) || self.edit.is_some() {
            return;
        }
        let Some(d) = self.doc_pdf() else { return };
        let Some((page, u, v)) = self.page_at(d, self.mouse.0, self.mouse.1) else {
            return;
        };
        if page != i || self.field_at(self.mouse.0, self.mouse.1).is_some() {
            return;
        }
        let Some(t) = self.target_at(page, u, v) else {
            return;
        };
        let z = self.zoom;
        let m = self.pal.mark();
        match &t.kind {
            detect::Kind::Line => {
                let r = Rect::new(
                    (x + t.rect[0] * z).round() as i32,
                    (y + t.rect[1] * z).round() as i32 - 2,
                    (t.w() * z).round() as i32,
                    3,
                );
                self.cv.fill(r, m);
            }
            _ => {
                let r = Rect::new(
                    (x + t.rect[0] * z).round() as i32,
                    (y + t.rect[1] * z).round() as i32,
                    (t.w() * z).round() as i32 + 1,
                    (t.h() * z).round() as i32 + 1,
                );
                self.cv.tint(r, m, 40);
                self.cv.dashed(r, m, 3);
            }
        }
    }

    /// The bottom line while filling.
    pub fn fill_hint(&self) -> Option<String> {
        if let Some(e) = &self.edit {
            return Some(match e.on {
                Target2::Stamp(_) => {
                    "Typing on the page: Enter new line   Esc done   Ctrl+Up Down size   drag moves it   Ctrl+Z undoes   Ctrl+S saves".into()
                }
                Target2::Field(i, _) => {
                    let n = self.field_count();
                    let f = self.field(i).cloned();
                    let name = f.as_ref().map(|f| f.label()).unwrap_or_default();
                    let req = if f.as_ref().is_some_and(|f| f.required) { " (required)" } else { "" };
                    let keys = match f.as_ref().map(|f| &f.kind) {
                        Some(FKind::Check) | Some(FKind::Radio) => "Space ticks",
                        Some(FKind::Choice { .. }) => "Enter opens the list",
                        Some(FKind::Text { multiline: true }) => "Enter new line",
                        _ => "Enter next",
                    };
                    format!(
                        "{} of {n}: {name}{req}   {keys}   Tab next   Shift+Tab back   Ctrl+Enter next empty   Esc done",
                        i + 1
                    )
                }
            });
        }
        if let Tool::Mark(m) = self.tool {
            return Some(format!(
                "{}: click a box to tick it (again clears it), or anywhere   X another mark   Esc done",
                m.symbol()
            ));
        }
        if !self.form {
            return None;
        }
        let n = self.field_count();
        Some(if n > 0 {
            format!("{n} fields: click one and type   Tab first field   Ctrl+Enter next empty   click elsewhere to type on the page   Ctrl+S save   E hides the bar")
        } else {
            "Click anywhere and type (snaps onto lines and into boxes)   X tick   D date   S sign   Ctrl+S save   E hides the bar".into()
        })
    }
}

/// A dead key and a letter: the accented letter (or both as typed).
pub fn compose(dead: u32, c: char) -> String {
    let (from, to): (&str, &str) = match dead {
        0xfe51 => ("aeiouyAEIOUY ", "áéíóúýÁÉÍÓÚÝ´"),
        0xfe50 => ("aeiouAEIOU ", "àèìòùÀÈÌÒÙ`"),
        0xfe57 => ("aeiouyAEIOU ", "äëïöüÿÄËÏÖÜ¨"),
        0xfe52 => ("aeiouAEIOU ", "âêîôûÂÊÎÔÛ^"),
        0xfe53 => ("anoANO ", "ãñõÃÑÕ~"),
        _ => ("", ""),
    };
    match from.chars().position(|f| f == c) {
        Some(i) => to.chars().nth(i).map(String::from).unwrap_or_default(),
        None => {
            let mark = match dead {
                0xfe51 => "´",
                0xfe50 => "`",
                0xfe57 => "¨",
                0xfe52 => "^",
                0xfe53 => "~",
                _ => "",
            };
            format!("{mark}{c}")
        }
    }
}

/// The character nearest to `x` points into `s`.
fn nearest(s: &str, x: f64, width: &dyn Fn(&str) -> f64) -> usize {
    let mut best = 0;
    let mut prev = 0.0;
    let mut acc = String::new();
    for (i, c) in s.chars().enumerate() {
        acc.push(c);
        let w = width(&acc);
        if x < (prev + w) / 2.0 {
            return i;
        }
        prev = w;
        best = i + 1;
    }
    best
}

/// Where the cursor goes in a field's layout: (x, baseline) in the box.
fn cursor_place(
    lay: &forms::Layout,
    value: &str,
    c: usize,
    width: &dyn Fn(&str) -> f64,
    bh: f64,
) -> (f64, f64) {
    if !lay.cells.is_empty() {
        let i = c.min(lay.cells.len().saturating_sub(1));
        let cell = lay.cells.get(i).copied().unwrap_or((0.0, 4.0));
        let x = if c >= lay.cells.len() {
            cell.1 - 2.0
        } else {
            cell.0 + 2.0
        };
        return (x, (bh + lay.size * 0.7) / 2.0);
    }
    let mut count = 0;
    for (k, (s, x, base)) in lay.pieces.iter().enumerate() {
        let len = s.chars().count();
        if c <= count + len || k + 1 == lay.pieces.len() {
            let pre: String = s.chars().take(c.saturating_sub(count)).collect();
            return (x + width(&pre), *base);
        }
        count += len + 1;
    }
    let _ = value;
    (2.0, (bh + lay.size * 0.72) / 2.0)
}

/// Fields for the places found on a page of a flat form, named after the
/// words just left of them or just above.
pub fn new_fields(
    page: usize,
    targets: &[Target],
    words: &[crate::pdftext::Word],
) -> Vec<forms::NewField> {
    let mut out = Vec::new();
    for t in targets {
        let (rect, kind) = match &t.kind {
            detect::Kind::Line => {
                if t.w() < 40.0 {
                    continue;
                }
                (
                    [t.rect[0], t.rect[1] - 15.0, t.rect[2], t.rect[1] - 0.5],
                    forms::NewKind::Text { multiline: false },
                )
            }
            detect::Kind::Box => (
                [
                    t.rect[0] + 1.0,
                    t.rect[1] + 1.0,
                    t.rect[2] - 1.0,
                    t.rect[3] - 1.0,
                ],
                forms::NewKind::Text {
                    multiline: t.h() > 34.0,
                },
            ),
            detect::Kind::Comb(cells) => (t.rect, forms::NewKind::Comb(cells.len())),
            detect::Kind::Check => (t.rect, forms::NewKind::Check),
        };
        let name = label_for(&rect, words);
        out.push(forms::NewField {
            page,
            name,
            rect,
            kind,
        });
    }
    out
}

/// The words that name a place: on its line just to the left, else just
/// above it.
fn label_for(r: &[f64; 4], words: &[crate::pdftext::Word]) -> String {
    let cy = (r[1] + r[3]) / 2.0;
    let mut left: Vec<&crate::pdftext::Word> = words
        .iter()
        .filter(|w| {
            let wy = (w.b[1] + w.b[3]) / 2.0;
            (wy - cy).abs() < (r[3] - r[1]).max(10.0) * 0.8
                && w.b[2] <= r[0] + 2.0
                && r[0] - w.b[2] < 160.0
        })
        .collect();
    left.sort_by(|a, b| a.b[0].total_cmp(&b.b[0]));
    // The words nearest the place, at most four, without a gap between.
    let mut picked: Vec<&crate::pdftext::Word> = Vec::new();
    for w in left.iter().rev() {
        if let Some(first) = picked.first() {
            if first.b[0] - w.b[2] > 12.0 {
                break;
            }
        } else if r[0] - w.b[2] > 60.0 {
            break;
        }
        picked.insert(0, w);
        if picked.len() == 4 {
            break;
        }
    }
    if picked.is_empty() {
        let mut above: Vec<&crate::pdftext::Word> = words
            .iter()
            .filter(|w| {
                w.b[3] <= r[1] + 2.0 && r[1] - w.b[3] < 16.0 && w.b[2] > r[0] - 4.0 && w.b[0] < r[2]
            })
            .collect();
        above.sort_by(|a, b| a.b[0].total_cmp(&b.b[0]));
        picked = above.into_iter().take(4).collect();
    }
    let s: Vec<&str> = picked.iter().map(|w| w.text.as_str()).collect();
    s.join(" ")
        .trim_end_matches([':', '.', '_'])
        .trim()
        .to_string()
}

impl Menu {
    /// The first row shown, so the chosen one is in sight.
    pub fn first_row(&self, h: i32, lh: i32) -> usize {
        let fit = ((h - 12) / lh - 2).max(1) as usize;
        if self.sel < fit {
            0
        } else {
            self.sel + 1 - fit
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_in_every_format() {
        assert_eq!(format_date(0, 2026, 12, 22), "2026-12-22");
        assert_eq!(format_date(1, 2026, 3, 5), "5 mars 2026");
        assert_eq!(format_date(2, 2026, 3, 5), "05/03/2026");
        assert_eq!(format_date(3, 2026, 3, 5), "05.03.2026");
        assert_eq!(format_date(4, 2026, 3, 5), "03/05/2026");
        assert_eq!(format_date(5, 2026, 12, 22), "December 22, 2026");
    }

    #[test]
    fn dead_keys_make_accents() {
        assert_eq!(compose(0xfe51, 'e'), "é");
        assert_eq!(compose(0xfe57, 'U'), "Ü");
        assert_eq!(compose(0xfe53, 'n'), "ñ");
        assert_eq!(compose(0xfe51, 'x'), "´x");
    }

    #[test]
    fn the_nearest_character_to_a_click() {
        let w = |s: &str| s.chars().count() as f64 * 10.0;
        assert_eq!(nearest("abc", 0.0, &w), 0);
        assert_eq!(nearest("abc", 6.0, &w), 1);
        assert_eq!(nearest("abc", 14.0, &w), 1);
        assert_eq!(nearest("abc", 99.0, &w), 3);
    }

    #[test]
    fn flat_form_fields_are_named_after_their_labels() {
        use crate::pdftext::Word;
        let word = |t: &str, b: [f64; 4]| Word {
            text: t.into(),
            b,
            line: 0,
        };
        let words = vec![
            word("Namn:", [60.0, 90.0, 95.0, 101.0]),
            word("Personnummer", [60.0, 205.0, 130.0, 216.0]),
        ];
        let targets = vec![
            Target {
                kind: detect::Kind::Line,
                rect: [110.0, 102.0, 400.0, 102.0],
            },
            Target {
                kind: detect::Kind::Comb(vec![[60.0, 220.0, 76.0, 240.0]; 10]),
                rect: [60.0, 220.0, 220.0, 240.0],
            },
        ];
        let f = new_fields(0, &targets, &words);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].name, "Namn");
        assert_eq!(f[0].kind, forms::NewKind::Text { multiline: false });
        assert_eq!(f[1].name, "Personnummer");
        assert_eq!(f[1].kind, forms::NewKind::Comb(10));
    }
}
