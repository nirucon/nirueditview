//! PDF forms (AcroForm): the fields a PDF asks to be filled in, read with
//! lopdf after the first page is shown, and the values written back in
//! the same incremental update as the stamps, each widget with an
//! appearance of its own (in an embedded font) so every viewer shows the
//! value. A filled form can also be flattened (drawn into its pages, the
//! form removed), and a flat form can get real fields from the lines and
//! boxes found on it.
use crate::fonts::Face;
use crate::pdf::{num, Align, Ink, Page};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text {
        multiline: bool,
    },
    Check,
    Radio,
    /// A list or a drop-down: (value written, text shown) for each option;
    /// `edit` when other text may be typed too.
    Choice {
        options: Vec<(String, String)>,
        edit: bool,
    },
}

/// Where a field is on a page, in shown points (left, top, right, bottom).
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: ObjectId,
    pub page: usize,
    pub rect: [f64; 4],
    /// The rectangle in PDF user space (x0, y0, x1, y1), for writing.
    pub pdf_rect: [f64; 4],
    /// The name of the "on" state of a check box or a radio button.
    pub on: Option<String>,
    /// The widget is turned (`/MK /R`), in degrees.
    pub turn: i64,
    /// Its place in the page's annotations (the tab order).
    pub tab: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub id: ObjectId,
    pub name: String,
    /// The field's tooltip (`/TU`): often a better name than `name`.
    pub tip: String,
    pub kind: Kind,
    /// Text, the option's value, or the state of a button ("Off" or its
    /// on state).
    pub value: String,
    pub widgets: Vec<Widget>,
    pub read_only: bool,
    pub required: bool,
    /// Font size from the field's default appearance; 0 is "fit".
    pub size: f64,
    pub face: Face,
    pub align: Align,
    pub max_len: Option<usize>,
    /// One character a cell (`/Ff` comb with `/MaxLen`).
    pub comb: bool,
    pub changed: bool,
}

impl Field {
    pub fn is_on(&self, w: &Widget) -> bool {
        w.on.as_deref().is_some_and(|on| on == self.value)
    }

    /// Nothing filled in yet (a button counts as empty when off).
    pub fn is_empty(&self) -> bool {
        match self.kind {
            Kind::Check | Kind::Radio => self.value == "Off" || self.value.is_empty(),
            _ => self.value.trim().is_empty(),
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, Kind::Text { .. })
    }

    pub fn multiline(&self) -> bool {
        matches!(self.kind, Kind::Text { multiline: true })
    }

    /// The name people read: the tooltip, else the last part of the name.
    pub fn label(&self) -> String {
        if !self.tip.trim().is_empty() {
            return self.tip.trim().to_string();
        }
        let last = self.name.rsplit('.').next().unwrap_or(&self.name);
        let clean: String = last
            .split('[')
            .next()
            .unwrap_or(last)
            .replace(['_', '-'], " ");
        clean.trim().to_string()
    }

    /// Where the field is first in the tab order: (page, place).
    pub fn order(&self) -> (usize, usize) {
        self.widgets
            .iter()
            .map(|w| (w.page, w.tab))
            .min()
            .unwrap_or((usize::MAX, 0))
    }
}

/// The form of a PDF: its fields in tab order, and whether it is an XFA
/// form (made for Adobe Reader, drawn by the PDF's own program).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub fields: Vec<Field>,
    pub xfa: bool,
}

const READ_ONLY: i64 = 1;
const REQUIRED: i64 = 1 << 1;
const MULTILINE: i64 = 1 << 12;
const RADIO: i64 = 1 << 15;
const PUSH: i64 = 1 << 16;
const EDIT: i64 = 1 << 18;
const COMB: i64 = 1 << 24;

fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map(|(_, o)| o).unwrap_or(o)
}

fn dict_of(doc: &Document, id: ObjectId) -> Option<&Dictionary> {
    doc.get_dictionary(id).ok()
}

fn text(doc: &Document, o: &Object) -> String {
    match deref(doc, o) {
        Object::Name(n) => String::from_utf8_lossy(n).into_owned(),
        o @ Object::String(..) => lopdf::decode_text_string(o).unwrap_or_default(),
        Object::Array(a) => a.first().map(|o| text(doc, o)).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The size in "/Helv 12 Tf 0 g".
pub fn da_size(da: &str) -> f64 {
    let t: Vec<&str> = da.split_whitespace().collect();
    t.iter()
        .position(|w| *w == "Tf")
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| t[i].parse().ok())
        .unwrap_or(0.0)
}

/// The kind of font in "/TiRo 12 Tf": serif, monospace or sans.
pub fn da_face(da: &str) -> Face {
    let t: Vec<&str> = da.split_whitespace().collect();
    let name = t
        .iter()
        .position(|w| *w == "Tf")
        .and_then(|i| i.checked_sub(2))
        .map(|i| t[i].trim_start_matches('/').to_lowercase())
        .unwrap_or_default();
    if name.starts_with("tiro") || name.contains("times") || name.contains("serif") {
        Face::Serif
    } else if name.starts_with("cour") || name.contains("mono") {
        Face::Mono
    } else {
        Face::Sans
    }
}

#[derive(Clone, Default)]
struct Inherit {
    name: String,
    tip: String,
    ft: Vec<u8>,
    ff: i64,
    v: Option<Object>,
    da: String,
    opt: Option<Object>,
    q: i64,
    max_len: Option<i64>,
}

/// Every field that can be filled in, with its widgets on the pages.
pub fn read(path: &Path, pages: &[Page]) -> Result<Vec<Field>, String> {
    let doc = Document::load(path).map_err(|e| format!("cannot read the PDF: {e}"))?;
    if doc.is_encrypted() {
        return Err("the PDF is encrypted; its form cannot be filled in here".into());
    }
    Ok(read_doc(&doc, pages).fields)
}

/// The form of a document already read, its fields in tab order.
pub fn read_doc(doc: &Document, pages: &[Page]) -> Form {
    let page_ids = doc.get_pages();
    let mut page_of: HashMap<ObjectId, usize> = HashMap::new();
    let mut annot_at: HashMap<ObjectId, (usize, usize)> = HashMap::new();
    for (n, id) in &page_ids {
        let i = *n as usize - 1;
        page_of.insert(*id, i);
        if let Some(Object::Array(a)) = dict_of(doc, *id)
            .and_then(|d| d.get(b"Annots").ok())
            .map(|o| deref(doc, o))
        {
            for (k, r) in a.iter().enumerate() {
                if let Ok(rid) = r.as_reference() {
                    annot_at.insert(rid, (i, k));
                }
            }
        }
    }
    let form = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .map(|o| deref(doc, o))
        .and_then(|o| o.as_dict().ok());
    let xfa = form.is_some_and(|f| f.has(b"XFA"));
    let Some(Object::Array(roots)) = form
        .and_then(|f| f.get(b"Fields").ok())
        .map(|o| deref(doc, o))
    else {
        return Form {
            fields: Vec::new(),
            xfa,
        };
    };
    let base = Inherit {
        da: form
            .and_then(|f| f.get(b"DA").ok())
            .map(|o| deref(doc, o))
            .and_then(|o| o.as_str().ok())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .unwrap_or_default(),
        ..Default::default()
    };
    let ctx = Ctx {
        doc,
        pages,
        page_of: &page_of,
        annot_at: &annot_at,
    };
    let mut out = Vec::new();
    for r in roots {
        if let Ok(id) = r.as_reference() {
            ctx.walk(id, &base, &mut out, 0);
        }
    }
    out.sort_by_key(|f| f.order());
    Form { fields: out, xfa }
}

struct Ctx<'a> {
    doc: &'a Document,
    pages: &'a [Page],
    page_of: &'a HashMap<ObjectId, usize>,
    annot_at: &'a HashMap<ObjectId, (usize, usize)>,
}

impl Ctx<'_> {
    fn walk(&self, id: ObjectId, up: &Inherit, out: &mut Vec<Field>, depth: usize) {
        let Some(d) = dict_of(self.doc, id) else {
            return;
        };
        if depth > 32 {
            return;
        }
        let mut me = up.clone();
        if let Ok(t) = d.get(b"T") {
            let t = text(self.doc, t);
            me.name = if up.name.is_empty() {
                t
            } else {
                format!("{}.{t}", up.name)
            };
        }
        if let Ok(t) = d.get(b"TU") {
            me.tip = text(self.doc, t);
        }
        if let Ok(Object::Name(n)) = d.get(b"FT").map(|o| deref(self.doc, o)) {
            me.ft = n.clone();
        }
        if let Ok(f) = d.get(b"Ff").and_then(|o| deref(self.doc, o).as_i64()) {
            me.ff = f;
        }
        if let Ok(v) = d.get(b"V") {
            me.v = Some(deref(self.doc, v).clone());
        }
        if let Ok(da) = d
            .get(b"DA")
            .map(|o| deref(self.doc, o))
            .and_then(Object::as_str)
        {
            me.da = String::from_utf8_lossy(da).into_owned();
        }
        if let Ok(o) = d.get(b"Opt") {
            me.opt = Some(deref(self.doc, o).clone());
        }
        if let Ok(q) = d.get(b"Q").and_then(|o| deref(self.doc, o).as_i64()) {
            me.q = q;
        }
        if let Ok(m) = d.get(b"MaxLen").and_then(|o| deref(self.doc, o).as_i64()) {
            me.max_len = Some(m);
        }
        let kids: Vec<ObjectId> = match d.get(b"Kids").map(|o| deref(self.doc, o)) {
            Ok(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
            _ => Vec::new(),
        };
        let sub: Vec<ObjectId> = kids
            .iter()
            .copied()
            .filter(|k| dict_of(self.doc, *k).is_some_and(|d| d.has(b"T")))
            .collect();
        if !sub.is_empty() {
            for k in sub {
                self.walk(k, &me, out, depth + 1);
            }
            return;
        }
        let widget_ids: Vec<ObjectId> = if kids.is_empty() { vec![id] } else { kids };
        let kind = match me.ft.as_slice() {
            b"Tx" => Kind::Text {
                multiline: me.ff & MULTILINE != 0,
            },
            b"Btn" if me.ff & PUSH != 0 => return,
            b"Btn" if me.ff & RADIO != 0 => Kind::Radio,
            b"Btn" => Kind::Check,
            b"Ch" => Kind::Choice {
                options: self.options(me.opt.as_ref()),
                edit: me.ff & EDIT != 0,
            },
            _ => return,
        };
        let widgets: Vec<Widget> = widget_ids.iter().filter_map(|w| self.widget(*w)).collect();
        if widgets.is_empty() {
            return;
        }
        let value = match (&kind, &me.v) {
            (_, None) if matches!(kind, Kind::Check | Kind::Radio) => {
                // No value: what the widgets show.
                widget_ids
                    .iter()
                    .filter_map(|w| dict_of(self.doc, *w))
                    .filter_map(|d| d.get(b"AS").ok().map(|o| text(self.doc, o)))
                    .find(|s| s != "Off")
                    .unwrap_or_else(|| "Off".into())
            }
            (_, Some(v)) => text(self.doc, v),
            _ => String::new(),
        };
        let max_len = me.max_len.filter(|m| *m > 0).map(|m| m as usize);
        out.push(Field {
            id,
            name: me.name.clone(),
            tip: me.tip.clone(),
            kind,
            value,
            widgets,
            read_only: me.ff & READ_ONLY != 0,
            required: me.ff & REQUIRED != 0,
            size: da_size(&me.da),
            face: da_face(&me.da),
            align: match me.q {
                1 => Align::Center,
                2 => Align::Right,
                _ => Align::Left,
            },
            comb: me.ff & COMB != 0 && max_len.is_some(),
            max_len,
            changed: false,
        });
    }

    fn options(&self, o: Option<&Object>) -> Vec<(String, String)> {
        let Some(Object::Array(a)) = o else {
            return Vec::new();
        };
        a.iter()
            .map(|o| match deref(self.doc, o) {
                Object::Array(p) if p.len() >= 2 => (text(self.doc, &p[0]), text(self.doc, &p[1])),
                o => {
                    let t = text(self.doc, o);
                    (t.clone(), t)
                }
            })
            .collect()
    }

    fn widget(&self, id: ObjectId) -> Option<Widget> {
        let d = dict_of(self.doc, id)?;
        let at = self.annot_at.get(&id).copied();
        let page = d
            .get(b"P")
            .ok()
            .and_then(|p| p.as_reference().ok())
            .and_then(|p| self.page_of.get(&p).copied())
            .or(at.map(|a| a.0))?;
        let r: Vec<f64> = match d.get(b"Rect").map(|o| deref(self.doc, o)) {
            Ok(Object::Array(a)) => a
                .iter()
                .filter_map(|o| deref(self.doc, o).as_float().ok().map(f64::from))
                .collect(),
            _ => return None,
        };
        if r.len() != 4 {
            return None;
        }
        // Hidden widgets are not filled in.
        let flags = d
            .get(b"F")
            .and_then(|o| deref(self.doc, o).as_i64())
            .unwrap_or(0);
        if flags & 2 != 0 {
            return None;
        }
        let pdf_rect = [
            r[0].min(r[2]),
            r[1].min(r[3]),
            r[0].max(r[2]),
            r[1].max(r[3]),
        ];
        let p = self.pages.get(page)?;
        let a = p.shown_of(pdf_rect[0], pdf_rect[1]);
        let b = p.shown_of(pdf_rect[2], pdf_rect[3]);
        let on = d
            .get(b"AP")
            .ok()
            .map(|o| deref(self.doc, o))
            .and_then(|o| o.as_dict().ok())
            .and_then(|ap| ap.get(b"N").ok())
            .map(|o| deref(self.doc, o))
            .and_then(|o| o.as_dict().ok())
            .and_then(|n| {
                n.iter()
                    .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
                    .find(|k| k != "Off")
            });
        let turn = d
            .get(b"MK")
            .ok()
            .map(|o| deref(self.doc, o))
            .and_then(|o| o.as_dict().ok())
            .and_then(|mk| mk.get(b"R").ok())
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360);
        Some(Widget {
            id,
            page,
            rect: [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)],
            pdf_rect,
            on,
            turn,
            tab: at.map_or(usize::MAX, |a| a.1),
        })
    }
}

/// The value a choice takes from what was typed: an option's number, its
/// text or its value (any case), or the text itself when typing is allowed.
#[cfg(test)]
pub fn choose(kind: &Kind, typed: &str) -> Option<String> {
    let Kind::Choice { options, edit } = kind else {
        return Some(typed.to_string());
    };
    let t = typed.trim();
    if let Ok(n) = t.parse::<usize>() {
        if n >= 1 && n <= options.len() {
            return Some(options[n - 1].0.clone());
        }
    }
    let low = t.to_lowercase();
    options
        .iter()
        .find(|(v, s)| v.to_lowercase() == low || s.to_lowercase() == low)
        .map(|(v, _)| v.clone())
        .or_else(|| (*edit || t.is_empty()).then(|| t.to_string()))
}

/// The text a choice shows for its value.
pub fn shown_value(f: &Field) -> String {
    match &f.kind {
        Kind::Choice { options, .. } => options
            .iter()
            .find(|(v, _)| *v == f.value)
            .map(|(_, s)| s.clone())
            .unwrap_or_else(|| f.value.clone()),
        _ => f.value.clone(),
    }
}

/// A widget's box as the text sees it (turned widgets swap the sides).
pub fn box_size(w: &Widget) -> (f64, f64) {
    let (rw, rh) = (w.pdf_rect[2] - w.pdf_rect[0], w.pdf_rect[3] - w.pdf_rect[1]);
    if w.turn % 180 == 90 {
        (rh, rw)
    } else {
        (rw, rh)
    }
}

/// How a value is laid out in a widget: its size and each piece of text
/// with where it starts and its baseline, in points from the box's top
/// left corner. The window draws this and the saved appearance is made
/// from it, so both look the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub size: f64,
    pub pieces: Vec<(String, f64, f64)>,
    /// Comb cells (x0, x1) when the field has them.
    pub cells: Vec<(f64, f64)>,
}

/// Lines of `text` no wider than `max` (words wrapped, long words split).
pub fn wrap(text: &str, max: f64, width: &dyn Fn(&str) -> f64) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let try_line = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if width(&try_line) <= max || line.is_empty() && width(word) <= max {
                line = try_line;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            // A word longer than the line is split.
            let mut part = String::new();
            for c in word.chars() {
                part.push(c);
                if width(&part) > max && part.chars().count() > 1 {
                    part.pop();
                    out.push(std::mem::take(&mut part));
                    part.push(c);
                }
            }
            line = part;
        }
        out.push(line);
    }
    out
}

pub fn layout(f: &Field, w: &Widget, value: &str) -> Layout {
    let (bw, bh) = box_size(w);
    let face = f.face;
    let width = |s: &str, size: f64| crate::pdf::text_width(face, s, size);
    if f.comb {
        let n = f.max_len.unwrap_or(1).max(1);
        let cw = bw / n as f64;
        let size = if f.size > 0.0 {
            f.size
        } else {
            (bh * 0.65).min(cw * 0.95).clamp(4.0, 14.0)
        };
        let base = (bh + size * 0.7) / 2.0;
        let cells: Vec<(f64, f64)> = (0..n)
            .map(|i| (i as f64 * cw, (i + 1) as f64 * cw))
            .collect();
        let pieces = value
            .chars()
            .take(n)
            .enumerate()
            .map(|(i, c)| {
                let s = c.to_string();
                let x = (i as f64 + 0.5) * cw - width(&s, size) / 2.0;
                (s, x, base)
            })
            .collect();
        return Layout {
            size,
            pieces,
            cells,
        };
    }
    if f.multiline() {
        let mut size = if f.size > 0.0 {
            f.size
        } else {
            12.0f64.min(bh * 0.7).max(4.0)
        };
        let lines = loop {
            let lines = wrap(value, bw - 4.0, &|s| width(s, size));
            let need = lines.len() as f64 * size * 1.15 + 3.0;
            if f.size > 0.0 || need <= bh || size <= 4.0 {
                break lines;
            }
            size = (size - 0.5).max(4.0);
        };
        let pieces = lines
            .into_iter()
            .enumerate()
            .map(|(i, l)| {
                let x = f.align.x(width(&l, size), bw, 2.0);
                let base = 2.0 + size * 0.95 + i as f64 * size * 1.15;
                (l, x, base)
            })
            .collect();
        return Layout {
            size,
            pieces,
            cells: Vec::new(),
        };
    }
    let line = value.lines().next().unwrap_or("").to_string();
    let mut size = if f.size > 0.0 {
        f.size
    } else {
        (bh * 0.7).clamp(4.0, 12.0)
    };
    // An automatic size fits the width, the way viewers do.
    let lw = width(&line, size);
    if f.size <= 0.0 && lw > bw - 4.0 && lw > 0.0 {
        size = (size * (bw - 4.0) / lw).max(4.0);
    }
    let x = f.align.x(width(&line, size), bw, 2.0);
    let base = (bh + size * 0.72) / 2.0;
    Layout {
        size,
        pieces: vec![(line, x, base)],
        cells: Vec::new(),
    }
}

/// The appearance of a text or choice widget: the value laid out as
/// `layout` says, in its own box (turned with it).
pub fn appearance(
    f: &Field,
    w: &Widget,
    value: &str,
    ink: &mut Ink,
) -> (Dictionary, Vec<u8>, String) {
    let (bw, bh) = box_size(w);
    let lay = layout(f, w, value);
    let mut body = format!(
        "/Tx BMC q 1 1 {} {} re W n BT 0 g ",
        num(bw - 2.0),
        num(bh - 2.0)
    )
    .into_bytes();
    let mut font_name = String::new();
    for (s, x, base) in &lay.pieces {
        if s.is_empty() {
            continue;
        }
        let (font, operand) = ink.show(f.face, s);
        font_name = font.clone();
        body.extend_from_slice(
            format!(
                "/{font} {} Tf 1 0 0 1 {} {} Tm ",
                num(lay.size),
                num(*x),
                num(bh - base)
            )
            .as_bytes(),
        );
        body.extend_from_slice(&operand);
        body.extend_from_slice(b" Tj ");
    }
    body.extend_from_slice(b"ET Q EMC");
    let matrix: Vec<Object> = match w.turn {
        90 => vec![
            0.into(),
            1.into(),
            (-1).into(),
            0.into(),
            0.into(),
            0.into(),
        ],
        180 => vec![
            (-1).into(),
            0.into(),
            0.into(),
            (-1).into(),
            0.into(),
            0.into(),
        ],
        270 => vec![
            0.into(),
            (-1).into(),
            1.into(),
            0.into(),
            0.into(),
            0.into(),
        ],
        _ => vec![1.into(), 0.into(), 0.into(), 1.into(), 0.into(), 0.into()],
    };
    let dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), Object::Real(bw as f32), Object::Real(bh as f32)],
        "Matrix" => matrix,
    };
    (dict, body, font_name)
}

/// Write the changed fields into the incremental update `doc`. `ink`
/// shows the text (an embedded font, or Helvetica `helv`).
pub fn write(
    doc: &mut lopdf::IncrementalDocument,
    fields: &[Field],
    ink: &mut Ink,
    helv: ObjectId,
) -> Result<(), String> {
    let changed: Vec<&Field> = fields.iter().filter(|f| f.changed).collect();
    if changed.is_empty() {
        return Ok(());
    }
    for f in changed {
        doc.opt_clone_object_to_new_document(f.id)
            .map_err(|e| e.to_string())?;
        let v = match f.kind {
            Kind::Check | Kind::Radio => Object::Name(f.value.clone().into_bytes()),
            _ => lopdf::text_string(&f.value),
        };
        doc.new_document
            .get_object_mut(f.id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?
            .set("V", v);
        for w in &f.widgets {
            let ap = match &f.kind {
                Kind::Text { .. } => Some(appearance(f, w, &f.value, ink)),
                Kind::Choice { .. } => Some(appearance(f, w, &shown_value(f), ink)),
                _ => None,
            };
            let ap = ap.map(|(mut dict, body, font)| {
                let fid = if font.is_empty() || font == "NevF1" {
                    helv
                } else {
                    font.trim_start_matches("NevT")
                        .parse::<u32>()
                        .map(|n| (n, 0))
                        .unwrap_or(helv)
                };
                let name = if font.is_empty() {
                    "NevF1".to_string()
                } else {
                    font
                };
                let mut fonts = Dictionary::new();
                fonts.set(name, fid);
                dict.set("Resources", dictionary! { "Font" => fonts });
                doc.new_document.add_object(Stream::new(dict, body))
            });
            doc.opt_clone_object_to_new_document(w.id)
                .map_err(|e| e.to_string())?;
            let wd = doc
                .new_document
                .get_object_mut(w.id)
                .and_then(Object::as_dict_mut)
                .map_err(|e| e.to_string())?;
            match f.kind {
                Kind::Check | Kind::Radio => {
                    let state = if f.is_on(w) {
                        f.value.clone()
                    } else {
                        "Off".into()
                    };
                    wd.set("AS", Object::Name(state.into_bytes()));
                }
                _ => {
                    if let Some(ap) = ap {
                        wd.set("AP", dictionary! { "N" => ap });
                    }
                }
            }
        }
    }
    // An XFA form beside the fields would show its own (old) data in
    // Adobe Reader: the copy keeps only the fields, which hold the values.
    let form = doc
        .get_prev_documents()
        .catalog()
        .and_then(|c| c.get(b"AcroForm"))
        .map_err(|e| e.to_string())?
        .clone();
    match form {
        Object::Reference(fid) => {
            let has = doc
                .get_prev_documents()
                .get_dictionary(fid)
                .is_ok_and(|d| d.has(b"XFA"));
            if has {
                doc.opt_clone_object_to_new_document(fid)
                    .map_err(|e| e.to_string())?;
                doc.new_document
                    .get_object_mut(fid)
                    .and_then(Object::as_dict_mut)
                    .map_err(|e| e.to_string())?
                    .remove(b"XFA");
            }
        }
        Object::Dictionary(mut d) if d.has(b"XFA") => {
            d.remove(b"XFA");
            let cat_id = doc
                .get_prev_documents()
                .trailer
                .get(b"Root")
                .and_then(Object::as_reference)
                .map_err(|e| e.to_string())?;
            doc.opt_clone_object_to_new_document(cat_id)
                .map_err(|e| e.to_string())?;
            doc.new_document
                .get_object_mut(cat_id)
                .and_then(Object::as_dict_mut)
                .map_err(|e| e.to_string())?
                .set("AcroForm", d);
        }
        _ => {}
    }
    Ok(())
}

/// Draw every visible widget's appearance into its page and remove the
/// form: the values stay, nobody can change them in a viewer.
pub fn flatten(doc: &mut Document) -> Result<usize, String> {
    let pages = doc.get_pages();
    let mut done = 0;
    for (_, pid) in pages {
        let annots: Vec<Object> = match doc
            .get_dictionary(pid)
            .ok()
            .and_then(|d| d.get(b"Annots").ok())
            .cloned()
        {
            Some(Object::Array(a)) => a,
            Some(Object::Reference(r)) => match doc.get_object(r) {
                Ok(Object::Array(a)) => a.clone(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        if annots.is_empty() {
            continue;
        }
        let mut keep = Vec::new();
        let mut draws: Vec<(String, ObjectId, [f64; 6])> = Vec::new();
        for a in annots {
            let d = match deref(doc, &a).as_dict() {
                Ok(d) => d.clone(),
                Err(_) => {
                    keep.push(a);
                    continue;
                }
            };
            let widget = d
                .get(b"Subtype")
                .and_then(Object::as_name)
                .is_ok_and(|n| n == b"Widget");
            if !widget {
                keep.push(a);
                continue;
            }
            let flags = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
            if flags & 2 != 0 {
                continue;
            }
            let ap = d
                .get(b"AP")
                .ok()
                .map(|o| deref(doc, o).clone())
                .and_then(|o| o.as_dict().ok().cloned())
                .and_then(|ap| ap.get(b"N").ok().cloned());
            let stream_id = match ap {
                Some(Object::Reference(r)) => match doc.get_object(r) {
                    Ok(Object::Stream(_)) => Some(r),
                    Ok(Object::Dictionary(states)) => {
                        let st = d
                            .get(b"AS")
                            .and_then(Object::as_name)
                            .map(|n| n.to_vec())
                            .unwrap_or_default();
                        states.get(&st).ok().and_then(|o| o.as_reference().ok())
                    }
                    _ => None,
                },
                Some(Object::Dictionary(states)) => {
                    let st = d
                        .get(b"AS")
                        .and_then(Object::as_name)
                        .map(|n| n.to_vec())
                        .unwrap_or_default();
                    states.get(&st).ok().and_then(|o| o.as_reference().ok())
                }
                _ => None,
            };
            let Some(sid) = stream_id else { continue };
            let rect: Vec<f64> = match d.get(b"Rect").map(|o| deref(doc, o)) {
                Ok(Object::Array(r)) => r
                    .iter()
                    .filter_map(|o| deref(doc, o).as_float().ok().map(f64::from))
                    .collect(),
                _ => continue,
            };
            if rect.len() != 4 {
                continue;
            }
            let Ok(Object::Stream(st)) = doc.get_object(sid) else {
                continue;
            };
            let nums = |k: &[u8]| -> Vec<f64> {
                match st.dict.get(k).map(|o| deref(doc, o)) {
                    Ok(Object::Array(a)) => a
                        .iter()
                        .filter_map(|o| deref(doc, o).as_float().ok().map(f64::from))
                        .collect(),
                    _ => Vec::new(),
                }
            };
            let bbox = nums(b"BBox");
            if bbox.len() != 4 {
                continue;
            }
            let m = nums(b"Matrix");
            let m = if m.len() == 6 {
                [m[0], m[1], m[2], m[3], m[4], m[5]]
            } else {
                [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
            };
            // The box as the form's matrix turns it, fitted to the rectangle.
            let corners = [
                (bbox[0], bbox[1]),
                (bbox[2], bbox[1]),
                (bbox[0], bbox[3]),
                (bbox[2], bbox[3]),
            ]
            .map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
            let (tx0, tx1) = corners
                .iter()
                .fold((f64::MAX, f64::MIN), |a, c| (a.0.min(c.0), a.1.max(c.0)));
            let (ty0, ty1) = corners
                .iter()
                .fold((f64::MAX, f64::MIN), |a, c| (a.0.min(c.1), a.1.max(c.1)));
            let (rx0, ry0, rx1, ry1) = (
                rect[0].min(rect[2]),
                rect[1].min(rect[3]),
                rect[0].max(rect[2]),
                rect[1].max(rect[3]),
            );
            let sx = if tx1 > tx0 {
                (rx1 - rx0) / (tx1 - tx0)
            } else {
                1.0
            };
            let sy = if ty1 > ty0 {
                (ry1 - ry0) / (ty1 - ty0)
            } else {
                1.0
            };
            let cm = [sx, 0.0, 0.0, sy, rx0 - tx0 * sx, ry0 - ty0 * sy];
            draws.push((format!("NevFl{}", sid.0), sid, cm));
        }
        if draws.is_empty() && keep.len() == annots_len(doc, pid) {
            continue;
        }
        // The page's own resources, copied in when inherited or shared.
        let mut content = b"Q\n".to_vec();
        for (name, sid, cm) in &draws {
            content.extend_from_slice(
                format!(
                    "q {} {} {} {} {} {} cm /{name} Do Q\n",
                    num(cm[0]),
                    num(cm[1]),
                    num(cm[2]),
                    num(cm[3]),
                    num(cm[4]),
                    num(cm[5])
                )
                .as_bytes(),
            );
            if let Ok(Object::Stream(st)) = doc.get_object_mut(*sid) {
                // Drawn as a form XObject now.
                st.dict.set("Type", "XObject");
                st.dict.set("Subtype", "Form");
            }
        }
        let before = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
        let after = doc.add_object(Stream::new(dictionary! {}, content));
        let res = page_resources(doc, pid);
        let mut res = res;
        let mut xo = match res.get(b"XObject").map(|o| deref(doc, o).clone()) {
            Ok(Object::Dictionary(d)) => d,
            _ => Dictionary::new(),
        };
        for (name, sid, _) in &draws {
            xo.set(name.as_bytes().to_vec(), Object::Reference(*sid));
        }
        res.set("XObject", xo);
        let pd = doc
            .get_object_mut(pid)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?;
        let old: Vec<Object> = match pd.get(b"Contents") {
            Ok(Object::Array(a)) => a.clone(),
            Ok(o @ Object::Reference(_)) => vec![o.clone()],
            _ => Vec::new(),
        };
        let mut contents = vec![Object::Reference(before)];
        contents.extend(old);
        contents.push(Object::Reference(after));
        pd.set("Contents", Object::Array(contents));
        pd.set("Resources", res);
        if keep.is_empty() {
            pd.remove(b"Annots");
        } else {
            pd.set("Annots", Object::Array(keep));
        }
        done += draws.len();
    }
    let root = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|e| e.to_string())?;
    if let Ok(c) = doc.get_object_mut(root).and_then(Object::as_dict_mut) {
        c.remove(b"AcroForm");
    }
    Ok(done)
}

fn annots_len(doc: &Document, pid: ObjectId) -> usize {
    match doc
        .get_dictionary(pid)
        .ok()
        .and_then(|d| d.get(b"Annots").ok())
        .map(|o| deref(doc, o))
    {
        Some(Object::Array(a)) => a.len(),
        _ => 0,
    }
}

/// A page's resources as a dictionary of its own (inherited ones copied).
fn page_resources(doc: &Document, pid: ObjectId) -> Dictionary {
    let mut id = Some(pid);
    let mut depth = 0;
    while let Some(i) = id {
        let Ok(d) = doc.get_dictionary(i) else { break };
        if let Ok(r) = d.get(b"Resources") {
            if let Ok(r) = deref(doc, r).as_dict() {
                return r.clone();
            }
        }
        id = d.get(b"Parent").and_then(Object::as_reference).ok();
        depth += 1;
        if depth > 32 {
            break;
        }
    }
    Dictionary::new()
}

// ------------------------------------------------------------ new fields

/// A field to make on a flat form.
#[derive(Clone, Debug, PartialEq)]
pub struct NewField {
    pub page: usize,
    pub name: String,
    /// Shown points (left, top, right, bottom).
    pub rect: [f64; 4],
    pub kind: NewKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NewKind {
    Text { multiline: bool },
    Comb(usize),
    Check,
}

/// A copy of `src` with real form fields at the places found, so the form
/// can be filled in again in any viewer.
pub fn make_fillable(
    src: &Path,
    dst: &Path,
    pages: &[Page],
    new: &[NewField],
) -> Result<usize, String> {
    let mut doc = Document::load(src).map_err(|e| format!("cannot read the PDF: {e}"))?;
    if doc.is_encrypted() {
        return Err("the PDF is encrypted".into());
    }
    let page_ids = doc.get_pages();
    let helv = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let zadb = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "ZapfDingbats",
    });
    let root = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|e| e.to_string())?;
    let mut field_ids: Vec<Object> = match doc
        .get_dictionary(root)
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .map(|o| deref(&doc, o).clone())
        .and_then(|o| o.as_dict().ok().cloned())
        .and_then(|f| f.get(b"Fields").ok().cloned())
    {
        Some(Object::Array(a)) => a,
        _ => Vec::new(),
    };
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut made = 0;
    for nf in new {
        let Some(&pid) = page_ids.get(&(nf.page as u32 + 1)) else {
            continue;
        };
        let Some(page) = pages.get(nf.page) else {
            continue;
        };
        let a = page.to_pdf(nf.rect[0], nf.rect[3]);
        let b = page.to_pdf(nf.rect[2], nf.rect[1]);
        let r = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
        let rect: Vec<Object> = r.iter().map(|x| Object::Real(*x as f32)).collect();
        let base = if nf.name.trim().is_empty() {
            "Field".to_string()
        } else {
            nf.name.trim().to_string()
        };
        let n = used.entry(base.clone()).or_insert(0);
        *n += 1;
        let name = if *n == 1 { base } else { format!("{base} {n}") };
        let mut d = dictionary! {
            "Type" => "Annot",
            "Subtype" => "Widget",
            "Rect" => rect,
            "P" => pid,
            "F" => 4,
            "T" => lopdf::text_string(&name),
            "TU" => lopdf::text_string(&name),
            "MK" => dictionary! { "BC" => vec![0.6.into(), 0.65.into(), 0.75.into()] },
        };
        match nf.kind {
            NewKind::Text { multiline } => {
                d.set("FT", "Tx");
                d.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
                if multiline {
                    d.set("Ff", MULTILINE);
                }
            }
            NewKind::Comb(cells) => {
                d.set("FT", "Tx");
                d.set("DA", Object::string_literal("/Helv 0 Tf 0 g"));
                d.set("Ff", COMB | (1 << 23));
                d.set("MaxLen", cells as i64);
                d.set("Q", 1);
            }
            NewKind::Check => {
                let (w, h) = (r[2] - r[0], r[3] - r[1]);
                let s = w.min(h);
                let on = format!(
                    "q 0 g BT /ZaDb {} Tf {} {} Td (4) Tj ET Q",
                    num(s * 0.8),
                    num((w - s * 0.65) / 2.0),
                    num((h - s * 0.6) / 2.0)
                );
                let bbox = vec![
                    0.into(),
                    0.into(),
                    Object::Real(w as f32),
                    Object::Real(h as f32),
                ];
                let yes = doc.add_object(Stream::new(
                    dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox.clone(),
                    "Resources" => dictionary! { "Font" => dictionary! { "ZaDb" => zadb } } },
                    on.into_bytes(),
                ));
                let off = doc.add_object(Stream::new(
                    dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => bbox },
                    Vec::new(),
                ));
                d.set("FT", "Btn");
                d.set("V", "Off");
                d.set("AS", "Off");
                d.set("DA", Object::string_literal("/ZaDb 0 Tf 0 g"));
                d.set(
                    "AP",
                    dictionary! { "N" => dictionary! { "Yes" => yes, "Off" => off } },
                );
                let mut mk = dictionary! { "CA" => Object::string_literal("4") };
                mk.set("BC", vec![0.6.into(), 0.65.into(), 0.75.into()]);
                d.set("MK", mk);
            }
        }
        let id = doc.add_object(d);
        field_ids.push(Object::Reference(id));
        let annots = match doc
            .get_dictionary(pid)
            .ok()
            .and_then(|p| p.get(b"Annots").ok())
            .cloned()
        {
            Some(Object::Array(a)) => a,
            Some(Object::Reference(r)) => doc
                .get_object(r)
                .ok()
                .and_then(|o| o.as_array().ok().cloned())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut annots = annots;
        annots.push(Object::Reference(id));
        if let Ok(p) = doc.get_object_mut(pid).and_then(Object::as_dict_mut) {
            p.set("Annots", Object::Array(annots));
        }
        made += 1;
    }
    let form = dictionary! {
        "Fields" => Object::Array(field_ids),
        "DA" => Object::string_literal("/Helv 0 Tf 0 g"),
        "DR" => dictionary! { "Font" => dictionary! { "Helv" => helv, "ZaDb" => zadb } },
        "NeedAppearances" => true,
    };
    let form_id = doc.add_object(form);
    doc.get_object_mut(root)
        .and_then(Object::as_dict_mut)
        .map_err(|e| e.to_string())?
        .set("AcroForm", form_id);
    let tmp = dst.with_extension("pdf.part");
    doc.save(&tmp)
        .map_err(|e| format!("cannot write the copy: {e}"))?;
    std::fs::rename(&tmp, dst).map_err(|e| format!("cannot write the copy: {e}"))?;
    Ok(made)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A one-page form: a text field "name", a check box "agree", a
    /// drop-down "colour" and a radio group "size" with two buttons.
    pub fn make(path: &Path) {
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let page = doc.new_object_id();
        let on = doc.add_object(Stream::new(dictionary! {"Type"=>"XObject","Subtype"=>"Form","BBox"=>vec![0.into(),0.into(),12.into(),12.into()]}, b"0 g 2 2 8 8 re f".to_vec()));
        let off = doc.add_object(Stream::new(dictionary! {"Type"=>"XObject","Subtype"=>"Form","BBox"=>vec![0.into(),0.into(),12.into(),12.into()]}, Vec::new()));
        let r = |a: i64, b: i64, c: i64, d: i64| -> Object {
            vec![a.into(), b.into(), c.into(), d.into()].into()
        };
        let name = doc.add_object(dictionary! {
            "FT" => "Tx", "T" => Object::string_literal("name"), "Type" => "Annot", "Subtype" => "Widget",
            "Rect" => r(100, 700, 300, 720), "P" => page, "DA" => Object::string_literal("/Helv 0 Tf 0 g"),
        });
        let agree = doc.add_object(dictionary! {
            "FT" => "Btn", "T" => Object::string_literal("agree"), "Type" => "Annot", "Subtype" => "Widget",
            "Rect" => r(100, 650, 112, 662), "P" => page, "V" => "Off", "AS" => "Off",
            "AP" => dictionary! { "N" => dictionary! { "Yes" => on, "Off" => off } },
        });
        let colour = doc.add_object(dictionary! {
            "FT" => "Ch", "T" => Object::string_literal("colour"), "Ff" => 1i64 << 17,
            "Type" => "Annot", "Subtype" => "Widget", "Rect" => r(100, 600, 250, 620), "P" => page,
            "Opt" => vec![Object::string_literal("Red"), vec![Object::string_literal("g"), Object::string_literal("Green")].into()],
        });
        let size = doc.new_object_id();
        let small = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "Parent" => size, "Rect" => r(100, 550, 112, 562), "P" => page,
            "AS" => "S", "AP" => dictionary! { "N" => dictionary! { "S" => on, "Off" => off } },
        });
        let large = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "Parent" => size, "Rect" => r(150, 550, 162, 562), "P" => page,
            "AS" => "Off", "AP" => dictionary! { "N" => dictionary! { "L" => on, "Off" => off } },
        });
        doc.objects.insert(
            size,
            Object::Dictionary(dictionary! {
                "FT" => "Btn", "T" => Object::string_literal("size"), "Ff" => RADIO, "V" => "S",
                "Kids" => vec![small.into(), large.into()],
            }),
        );
        let content = doc.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 18 Tf 100 750 Td (Form) Tj ET".to_vec(),
        ));
        let font =
            doc.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
        doc.objects.insert(page, Object::Dictionary(dictionary! {
            "Type" => "Page", "Parent" => pages, "MediaBox" => r(0, 0, 595, 842), "Contents" => content,
            "Resources" => dictionary! {"Font" => dictionary! {"F1" => font}},
            "Annots" => vec![name.into(), agree.into(), colour.into(), small.into(), large.into()],
        }));
        doc.objects.insert(
            pages,
            Object::Dictionary(dictionary! {"Type"=>"Pages","Kids"=>vec![page.into()],"Count"=>1}),
        );
        let form = doc.add_object(dictionary! {
            "Fields" => vec![name.into(), agree.into(), colour.into(), size.into()],
            "DA" => Object::string_literal("/Helv 0 Tf 0 g"),
        });
        let cat = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages,"AcroForm"=>form});
        doc.trailer.set("Root", cat);
        doc.save(path).unwrap();
    }

    fn a4() -> Vec<Page> {
        vec![Page {
            x0: 0.0,
            y0: 0.0,
            x1: 595.0,
            y1: 842.0,
            rot: 0,
        }]
    }

    #[test]
    fn fields_are_read_with_kinds_values_and_places() {
        let dir = std::env::temp_dir().join(format!("nev-form-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.pdf");
        make(&p);
        let f = read(&p, &a4()).unwrap();
        assert_eq!(f.len(), 4);
        assert_eq!(f[0].name, "name");
        assert_eq!(f[0].kind, Kind::Text { multiline: false });
        // 100..300 across, 122..142 from the top of an 842-point page.
        assert_eq!(f[0].widgets[0].rect, [100.0, 122.0, 300.0, 142.0]);
        assert_eq!(f[1].kind, Kind::Check);
        assert_eq!(f[1].value, "Off");
        assert_eq!(f[1].widgets[0].on.as_deref(), Some("Yes"));
        let Kind::Choice { options, edit } = &f[2].kind else {
            panic!()
        };
        assert_eq!(options[1], ("g".to_string(), "Green".to_string()));
        assert!(!edit);
        assert_eq!(f[3].kind, Kind::Radio);
        assert_eq!(f[3].widgets.len(), 2);
        assert_eq!(f[3].value, "S");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn choices_take_a_number_a_text_or_a_value() {
        let k = Kind::Choice {
            options: vec![("r".into(), "Red".into()), ("g".into(), "Green".into())],
            edit: false,
        };
        assert_eq!(choose(&k, "2").as_deref(), Some("g"));
        assert_eq!(choose(&k, "red").as_deref(), Some("r"));
        assert_eq!(choose(&k, "G").as_deref(), Some("g"));
        assert_eq!(choose(&k, "Blue"), None);
        assert_eq!(da_size("/Helv 9.5 Tf 0 g"), 9.5);
        assert_eq!(da_size("0 g"), 0.0);
    }

    #[test]
    fn filled_values_are_written_with_appearances() {
        let dir = std::env::temp_dir().join(format!("nev-fill-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.pdf");
        make(&p);
        let original = std::fs::read(&p).unwrap();
        let mut f = read(&p, &a4()).unwrap();
        f[0].value = "Ada Lovelace".into();
        f[1].value = "Yes".into();
        f[2].value = "g".into();
        f[3].value = "L".into();
        for x in f.iter_mut() {
            x.changed = true;
        }
        let out = dir.join("filled.pdf");
        crate::pdf::write_stamps(&p, &out, &a4(), &[], &f).unwrap();
        let written = std::fs::read(&out).unwrap();
        assert_eq!(
            &written[..original.len()],
            &original[..],
            "an incremental update"
        );
        let back = read(&out, &a4()).unwrap();
        assert_eq!(back[0].value, "Ada Lovelace");
        assert_eq!(back[1].value, "Yes");
        assert_eq!(back[2].value, "g");
        assert_eq!(back[3].value, "L");
        let doc = Document::load(&out).unwrap();
        let w = doc.get_dictionary(back[1].widgets[0].id).unwrap();
        assert_eq!(w.get(b"AS").unwrap().as_name().unwrap(), b"Yes");
        let small = doc.get_dictionary(back[3].widgets[0].id).unwrap();
        assert_eq!(small.get(b"AS").unwrap().as_name().unwrap(), b"Off");
        let name = doc.get_dictionary(back[0].widgets[0].id).unwrap();
        let ap = name
            .get(b"AP")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"N")
            .unwrap()
            .as_reference()
            .unwrap();
        let s = doc.get_object(ap).unwrap().as_stream().unwrap();
        let body = String::from_utf8_lossy(&s.content).into_owned();
        assert!(body.contains(" Tj"), "{body}");
        if crate::fonts::get(Face::Sans).is_none() {
            assert!(body.contains("(Ada Lovelace) Tj"), "{body}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A tool's output, or None when it is not installed.
    fn run(cmd: &str, args: &[&std::ffi::OsStr]) -> Option<std::process::Output> {
        std::process::Command::new(cmd).args(args).output().ok()
    }

    #[test]
    fn swedish_letters_combs_and_flattening_work_in_every_viewer() {
        let dir = std::env::temp_dir().join(format!("nev-flat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("f.pdf");
        make(&p);
        // A comb field of ten boxes for a personnummer, required.
        let mut doc = Document::load(&p).unwrap();
        let page = doc.get_pages()[&1];
        let pnr = doc.add_object(dictionary! {
            "FT" => "Tx", "T" => Object::string_literal("Personnummer"), "Type" => "Annot",
            "Subtype" => "Widget", "Ff" => COMB | REQUIRED, "MaxLen" => 10,
            "Rect" => vec![100.into(), 500.into(), 300.into(), 520.into()], "P" => page,
            "DA" => Object::string_literal("/Helv 12 Tf 0 g"),
        });
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(page) {
            if let Ok(Object::Array(a)) = d.get_mut(b"Annots") {
                a.push(pnr.into());
            }
        }
        let root = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
        let form = doc
            .get_dictionary(root)
            .unwrap()
            .get(b"AcroForm")
            .unwrap()
            .as_reference()
            .unwrap();
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(form) {
            if let Ok(Object::Array(a)) = d.get_mut(b"Fields") {
                a.push(pnr.into());
            }
        }
        doc.save(&p).unwrap();
        let mut f = read(&p, &a4()).unwrap();
        let k = f.iter().position(|x| x.name == "Personnummer").unwrap();
        assert!(f[k].required && f[k].comb);
        assert_eq!(f[k].max_len, Some(10));
        // Ten even boxes, a digit centred in each.
        let lay = layout(&f[k], &f[k].widgets[0], "1234567890");
        assert_eq!(lay.cells.len(), 10);
        assert!((lay.cells[3].1 - lay.cells[3].0 - 20.0).abs() < 1e-6);
        f[0].value = "Åsa Öberg".into();
        f[k].value = "1234567890".into();
        f[0].changed = true;
        f[k].changed = true;
        let out = dir.join("filled.pdf");
        crate::pdf::write_fill(&p, &out, &a4(), &[], &f, false).unwrap();
        let back = read(&out, &a4()).unwrap();
        assert_eq!(back[0].value, "Åsa Öberg");
        assert_eq!(back[k].value, "1234567890");
        // Locked: the values are drawn on the page, the fields are gone.
        let flat = dir.join("flat.pdf");
        crate::pdf::write_fill(&p, &flat, &a4(), &[], &f, true).unwrap();
        assert!(read(&flat, &a4()).unwrap().is_empty());
        let has_font = crate::fonts::get(Face::Sans).is_some();
        if let Some(o) = run("pdftotext", &[flat.as_os_str(), "-".as_ref()]) {
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            if has_font {
                assert!(text.contains("Åsa Öberg"), "{text}");
            }
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            assert!(digits.contains("1234567890"), "{text}");
        }
        for file in [&out, &flat] {
            if let Some(o) = run("qpdf", &["--check".as_ref(), file.as_os_str()]) {
                assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
