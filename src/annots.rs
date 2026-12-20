//! PDF annotations: highlight, underline and strike-out over text, sticky
//! notes and freehand ink, written as standard annotation objects (`/Annots`
//! of the page, each with its own appearance stream) in an incremental
//! update, the way signatures are. Other viewers (Okular, Evince, Acrobat,
//! browsers) show them and can edit them. Notes and comments can be
//! changed, and any annotation removed, the same way.
use crate::pdf::Page;
use lopdf::{dictionary, Dictionary, IncrementalDocument, Object, ObjectId, Stream};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Markup {
    Highlight,
    Underline,
    StrikeOut,
}

impl Markup {
    pub fn subtype(self) -> &'static str {
        match self {
            Markup::Highlight => "Highlight",
            Markup::Underline => "Underline",
            Markup::StrikeOut => "StrikeOut",
        }
    }
}

/// A new annotation, in points on the page as shown (the space of the
/// words and the stamps).
#[derive(Clone, Debug, PartialEq)]
pub enum New {
    /// Over text: one box per line of the words chosen.
    Markup {
        kind: Markup,
        page: usize,
        boxes: Vec<[f64; 4]>,
        color: [f64; 3],
        comment: String,
    },
    /// A sticky note at (u, v).
    Note {
        page: usize,
        u: f64,
        v: f64,
        text: String,
        color: [f64; 3],
    },
    /// Freehand ink: one or more strokes.
    Ink {
        page: usize,
        strokes: Vec<Vec<(f64, f64)>>,
        color: [f64; 3],
        width: f64,
    },
}

impl New {
    pub fn page(&self) -> usize {
        match self {
            New::Markup { page, .. } | New::Note { page, .. } | New::Ink { page, .. } => *page,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Add(New),
    Delete(ObjectId),
    /// Set the text of a note, or the comment of any annotation.
    Comment(ObjectId, String),
}

fn num(x: f64) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.to_string()
    }
}

/// `D:YYYYMMDDHHmmSS`, local time.
pub fn pdf_date() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!(
            "D:{:04}{:02}{:02}{:02}{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}

/// Who wrote it: the login name.
fn author() -> String {
    std::env::var("USER")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| "NIRUEDITVIEW".into())
}

fn unique_name() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    format!(
        "nev-{t:x}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

fn bbox_of(points: &[(f64, f64)], pad: f64) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for &(x, y) in points {
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x);
        b[3] = b[3].max(y);
    }
    [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad]
}

fn reals(v: &[f64]) -> Object {
    Object::Array(v.iter().map(|x| Object::Real(*x as f32)).collect())
}

/// The four corners of a shown box in user space, in the order of
/// `/QuadPoints`: upper left, upper right, lower left, lower right (as the
/// text reads, so a turned page is right too).
pub fn quad(page: &Page, b: [f64; 4]) -> [(f64, f64); 4] {
    [
        page.to_pdf(b[0], b[1]),
        page.to_pdf(b[2], b[1]),
        page.to_pdf(b[0], b[3]),
        page.to_pdf(b[2], b[3]),
    ]
}

/// The content of a markup's appearance: the quads filled (highlight) or a
/// band along the bottom (underline) or through the middle (strike-out).
pub fn markup_content(kind: Markup, quads: &[[(f64, f64); 4]], color: [f64; 3]) -> Vec<u8> {
    let mut out = String::new();
    if kind == Markup::Highlight {
        out.push_str("/NevGS gs ");
    }
    out.push_str(&format!(
        "{} {} {} rg\n",
        num(color[0]),
        num(color[1]),
        num(color[2])
    ));
    for q in quads {
        let [ul, ur, ll, lr] = *q;
        let pts: [(f64, f64); 4] = match kind {
            Markup::Highlight => [ul, ur, lr, ll],
            Markup::Underline | Markup::StrikeOut => {
                let (a, b) = if kind == Markup::Underline {
                    (0.0, 0.08)
                } else {
                    (0.44, 0.52)
                };
                let up = (ul.0 - ll.0, ul.1 - ll.1);
                let at = |p: (f64, f64), f: f64| (p.0 + up.0 * f, p.1 + up.1 * f);
                [at(ll, b), at(lr, b), at(lr, a), at(ll, a)]
            }
        };
        out.push_str(&format!(
            "{} {} m {} {} l {} {} l {} {} l h f\n",
            num(pts[0].0),
            num(pts[0].1),
            num(pts[1].0),
            num(pts[1].1),
            num(pts[2].0),
            num(pts[2].1),
            num(pts[3].0),
            num(pts[3].1)
        ));
    }
    out.into_bytes()
}

fn ink_content(strokes: &[Vec<(f64, f64)>], color: [f64; 3], width: f64) -> Vec<u8> {
    let mut out = format!(
        "{} {} {} RG {} w 1 J 1 j\n",
        num(color[0]),
        num(color[1]),
        num(color[2]),
        num(width)
    );
    for s in strokes {
        for (k, p) in s.iter().enumerate() {
            out.push_str(&format!(
                "{} {} {} ",
                num(p.0),
                num(p.1),
                if k == 0 { "m" } else { "l" }
            ));
        }
        if s.len() == 1 {
            out.push_str(&format!("{} {} l ", num(s[0].0 + 0.01), num(s[0].1)));
        }
        out.push_str("S\n");
    }
    out.into_bytes()
}

/// A note's icon: a coloured sheet with a darker edge and three lines.
fn note_content(r: [f64; 4], color: [f64; 3]) -> Vec<u8> {
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    let mut out = format!(
        "{} {} {} rg 0.25 0.22 0.1 RG 0.8 w {} {} {} {} re B\n",
        num(color[0]),
        num(color[1]),
        num(color[2]),
        num(r[0] + 0.5),
        num(r[1] + 0.5),
        num(w - 1.0),
        num(h - 1.0)
    );
    for k in 1..=3 {
        let y = r[3] - h * k as f64 / 4.0;
        out.push_str(&format!(
            "{} {} m {} {} l S\n",
            num(r[0] + w * 0.2),
            num(y),
            num(r[2] - w * 0.2),
            num(y)
        ));
    }
    out.into_bytes()
}

fn appearance(
    doc: &mut lopdf::Document,
    bbox: [f64; 4],
    content: Vec<u8>,
    multiply: bool,
) -> ObjectId {
    let mut resources = Dictionary::new();
    if multiply {
        resources.set(
            "ExtGState",
            dictionary! { "NevGS" => dictionary! { "Type" => "ExtGState", "BM" => "Multiply" } },
        );
    }
    doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Form",
            "FormType" => 1,
            "BBox" => reals(&bbox),
            "Resources" => resources,
        },
        content,
    ))
}

/// The annotation dictionary for `new` on `page`, its appearance added to
/// `doc`.
pub fn build(doc: &mut lopdf::Document, page_id: ObjectId, page: &Page, new: &New) -> Dictionary {
    let now = pdf_date();
    let mut d = dictionary! {
        "Type" => "Annot",
        "P" => Object::Reference(page_id),
        "M" => Object::string_literal(now.clone()),
        "CreationDate" => Object::string_literal(now),
        "NM" => Object::string_literal(unique_name()),
        "T" => lopdf::text_string(&author()),
        "F" => 4,
    };
    match new {
        New::Markup {
            kind,
            boxes,
            color,
            comment,
            ..
        } => {
            let quads: Vec<[(f64, f64); 4]> = boxes.iter().map(|b| quad(page, *b)).collect();
            let pts: Vec<(f64, f64)> = quads.iter().flatten().copied().collect();
            let rect = bbox_of(&pts, 1.0);
            let qp: Vec<f64> = pts.iter().flat_map(|p| [p.0, p.1]).collect();
            let ap = appearance(
                doc,
                rect,
                markup_content(*kind, &quads, *color),
                *kind == Markup::Highlight,
            );
            d.set("Subtype", kind.subtype());
            d.set("Rect", reals(&rect));
            d.set("QuadPoints", reals(&qp));
            d.set("C", reals(color));
            d.set("CA", Object::Real(1.0));
            if !comment.is_empty() {
                d.set("Contents", lopdf::text_string(comment));
            }
            d.set("AP", dictionary! { "N" => Object::Reference(ap) });
        }
        New::Note {
            u, v, text, color, ..
        } => {
            let size = 20.0;
            let a = page.to_pdf(*u, *v);
            let b = page.to_pdf(u + size, v + size);
            let rect = bbox_of(&[a, b], 0.0);
            let ap = appearance(doc, rect, note_content(rect, *color), false);
            d.set("Subtype", "Text");
            d.set("Rect", reals(&rect));
            d.set("Name", "Comment");
            d.set("Open", false);
            d.set("C", reals(color));
            d.set("Contents", lopdf::text_string(text));
            d.set("AP", dictionary! { "N" => Object::Reference(ap) });
        }
        New::Ink {
            strokes,
            color,
            width,
            ..
        } => {
            let user: Vec<Vec<(f64, f64)>> = strokes
                .iter()
                .map(|s| s.iter().map(|p| page.to_pdf(p.0, p.1)).collect())
                .collect();
            let pts: Vec<(f64, f64)> = user.iter().flatten().copied().collect();
            let rect = bbox_of(&pts, width / 2.0 + 1.0);
            let ap = appearance(doc, rect, ink_content(&user, *color, *width), false);
            let list = Object::Array(
                user.iter()
                    .map(|s| {
                        let flat: Vec<f64> = s.iter().flat_map(|p| [p.0, p.1]).collect();
                        reals(&flat)
                    })
                    .collect(),
            );
            d.set("Subtype", "Ink");
            d.set("Rect", reals(&rect));
            d.set("InkList", list);
            d.set("C", reals(color));
            d.set(
                "BS",
                dictionary! { "Type" => "Border", "W" => Object::Real(*width as f32), "S" => "S" },
            );
            d.set("AP", dictionary! { "N" => Object::Reference(ap) });
        }
    }
    d
}

/// The page's `/Annots`, in the new part of the document, with `f` done to
/// it (an array kept in an object of its own is copied there first).
fn edit_annots(
    doc: &mut IncrementalDocument,
    page_id: ObjectId,
    f: impl FnOnce(&mut Vec<Object>),
) -> Result<(), String> {
    let e = |e: lopdf::Error| e.to_string();
    doc.opt_clone_object_to_new_document(page_id).map_err(e)?;
    let current = doc
        .new_document
        .get_object(page_id)
        .and_then(Object::as_dict)
        .map_err(e)?
        .get(b"Annots")
        .ok()
        .cloned();
    match current {
        Some(Object::Reference(aid)) => {
            doc.opt_clone_object_to_new_document(aid).map_err(e)?;
            let arr = doc
                .new_document
                .get_object_mut(aid)
                .and_then(Object::as_array_mut)
                .map_err(e)?;
            f(arr);
        }
        other => {
            let mut arr = match other {
                Some(Object::Array(a)) => a,
                _ => Vec::new(),
            };
            f(&mut arr);
            let page = doc
                .new_document
                .get_object_mut(page_id)
                .and_then(Object::as_dict_mut)
                .map_err(e)?;
            page.set("Annots", Object::Array(arr));
        }
    }
    Ok(())
}

/// The page an annotation is on (0-based), from the pages' `/Annots`.
fn page_of(doc: &lopdf::Document, id: ObjectId) -> Option<(usize, ObjectId)> {
    for (n, pid) in doc.get_pages() {
        let page = doc.get_dictionary(pid).ok()?;
        let arr = match page.get(b"Annots") {
            Ok(Object::Reference(r)) => doc.get_object(*r).and_then(Object::as_array).ok(),
            Ok(Object::Array(a)) => Some(a),
            _ => None,
        };
        if arr.is_some_and(|a| a.iter().any(|o| o.as_reference().ok() == Some(id))) {
            return Some((n as usize - 1, pid));
        }
    }
    None
}

/// Do `op` to the PDF at `path`, in place, as an incremental update: the
/// bytes before stay as they were, so cutting the file back to its old
/// length undoes it.
pub fn apply(path: &Path, pages: &[Page], op: &Op) -> Result<(), String> {
    let mut doc =
        IncrementalDocument::load(path).map_err(|e| format!("cannot read the PDF: {e}"))?;
    if doc.get_prev_documents().is_encrypted() {
        return Err("the PDF is encrypted".into());
    }
    match op {
        Op::Add(new) => {
            let index = new.page();
            let page_ids = doc.get_prev_documents().get_pages();
            let Some(&page_id) = page_ids.get(&(index as u32 + 1)) else {
                return Err(format!("page {} is missing", index + 1));
            };
            let page = pages.get(index).ok_or("no such page")?;
            let dict = build(&mut doc.new_document, page_id, page, new);
            let id = doc.new_document.add_object(dict);
            edit_annots(&mut doc, page_id, |a| a.push(Object::Reference(id)))?;
        }
        Op::Delete(id) => {
            let prev = doc.get_prev_documents();
            let (_, page_id) = page_of(prev, *id).ok_or("the annotation is not on a page")?;
            let popup = prev
                .get_dictionary(*id)
                .ok()
                .and_then(|d| d.get(b"Popup").ok())
                .and_then(|p| p.as_reference().ok());
            let gone: Vec<ObjectId> = std::iter::once(*id).chain(popup).collect();
            edit_annots(&mut doc, page_id, |a| {
                a.retain(|o| o.as_reference().map_or(true, |r| !gone.contains(&r)))
            })?;
        }
        Op::Comment(id, text) => {
            doc.opt_clone_object_to_new_document(*id)
                .map_err(|e| e.to_string())?;
            let d = doc
                .new_document
                .get_object_mut(*id)
                .and_then(Object::as_dict_mut)
                .map_err(|e| e.to_string())?;
            d.set("Contents", lopdf::text_string(text));
            d.set("M", Object::string_literal(pdf_date()));
        }
    }
    let tmp = path.with_extension("pdf.part");
    doc.save(&tmp)
        .map_err(|e| format!("cannot write the PDF: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write the PDF: {e}"))
}

/// The words chosen as one box per line: the boxes of the words on a line
/// joined, so a highlight is one band over each line.
pub fn line_boxes(words: &[crate::pdftext::Word]) -> Vec<[f64; 4]> {
    let mut out: Vec<(usize, [f64; 4])> = Vec::new();
    for w in words {
        match out.last_mut() {
            Some((line, b)) if *line == w.line => {
                b[0] = b[0].min(w.b[0]);
                b[1] = b[1].min(w.b[1]);
                b[2] = b[2].max(w.b[2]);
                b[3] = b[3].max(w.b[3]);
            }
            _ => out.push((w.line, w.b)),
        }
    }
    out.into_iter().map(|(_, b)| b).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use lopdf::Document;

    /// A one-page PDF (300 x 400) with some text, written to `path`.
    pub fn make(path: &Path, rotate: i64) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let content = doc.add_object(Stream::new(
            dictionary! {},
            b"BT /F1 12 Tf 20 360 Td (Secret name here) Tj ET".to_vec(),
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content,
            "Rotate" => rotate,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            "MediaBox" => vec![0.into(), 0.into(), 300.into(), 400.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        doc.save(path).unwrap();
    }

    fn plain() -> Vec<Page> {
        vec![Page {
            x0: 0.0,
            y0: 0.0,
            x1: 300.0,
            y1: 400.0,
            rot: 0,
        }]
    }

    #[test]
    fn annotations_are_added_commented_and_removed_incrementally() {
        let dir = std::env::temp_dir().join(format!("nev-annot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.pdf");
        make(&f, 0);
        let original = std::fs::read(&f).unwrap();
        let pages = plain();
        let hl = New::Markup {
            kind: Markup::Highlight,
            page: 0,
            boxes: vec![[20.0, 28.0, 120.0, 42.0]],
            color: [1.0, 0.9, 0.2],
            comment: String::new(),
        };
        apply(&f, &pages, &Op::Add(hl)).unwrap();
        let after_one = std::fs::read(&f).unwrap();
        assert!(after_one.starts_with(&original));
        let note = New::Note {
            page: 0,
            u: 200.0,
            v: 50.0,
            text: "Ring Åsa".into(),
            color: [1.0, 0.85, 0.3],
        };
        apply(&f, &pages, &Op::Add(note)).unwrap();
        let ink = New::Ink {
            page: 0,
            strokes: vec![vec![(10.0, 10.0), (50.0, 60.0), (90.0, 20.0)]],
            color: [0.9, 0.2, 0.2],
            width: 2.0,
        };
        apply(&f, &pages, &Op::Add(ink)).unwrap();
        let m = crate::pdfmodel::read(&f, &pages).unwrap();
        let kinds: Vec<&str> = m.annots.iter().map(|a| a.kind.as_str()).collect();
        assert_eq!(kinds, vec!["Highlight", "Text", "Ink"]);
        assert_eq!(m.annots[1].contents, "Ring Åsa");
        // The highlight's box, back in shown points.
        let r = m.annots[0].rect;
        assert!(
            (r[0] - 19.0).abs() < 0.01 && (r[1] - 27.0).abs() < 0.01,
            "{r:?}"
        );
        let quads = {
            let d = Document::load(&f).unwrap();
            let a = d.get_dictionary(m.annots[0].id).unwrap();
            a.get(b"QuadPoints").unwrap().as_array().unwrap().len()
        };
        assert_eq!(quads, 8);
        apply(&f, &pages, &Op::Comment(m.annots[1].id, "Call Åsa".into())).unwrap();
        apply(&f, &pages, &Op::Delete(m.annots[0].id)).unwrap();
        let m = crate::pdfmodel::read(&f, &pages).unwrap();
        let kinds: Vec<&str> = m.annots.iter().map(|a| a.kind.as_str()).collect();
        assert_eq!(kinds, vec!["Text", "Ink"]);
        assert_eq!(m.annots[0].contents, "Call Åsa");
        // Cutting the file back undoes the last change.
        let all = std::fs::read(&f).unwrap();
        std::fs::write(&f, &all[..after_one.len()]).unwrap();
        let m = crate::pdfmodel::read(&f, &pages).unwrap();
        assert_eq!(m.annots.len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn quads_follow_a_turned_page() {
        let p = Page {
            x0: 0.0,
            y0: 0.0,
            x1: 300.0,
            y1: 400.0,
            rot: 90,
        };
        let q = quad(&p, [10.0, 20.0, 110.0, 34.0]);
        // Upper left as read is the shown top-left corner.
        assert_eq!(q[0], p.to_pdf(10.0, 20.0));
        assert_eq!(q[3], p.to_pdf(110.0, 34.0));
        let c = String::from_utf8(markup_content(Markup::Underline, &[q], [0.0; 3])).unwrap();
        assert!(c.contains(" m ") && c.ends_with("h f\n"), "{c}");
    }

    #[test]
    fn words_on_a_line_make_one_box() {
        use crate::pdftext::Word;
        let w = |t: &str, b: [f64; 4], line| Word {
            text: t.into(),
            b,
            line,
        };
        let ws = [
            w("a", [10.0, 10.0, 20.0, 20.0], 0),
            w("b", [25.0, 9.0, 40.0, 21.0], 0),
            w("c", [10.0, 30.0, 30.0, 40.0], 1),
        ];
        assert_eq!(
            line_boxes(&ws),
            vec![[10.0, 9.0, 40.0, 21.0], [10.0, 30.0, 30.0, 40.0]]
        );
    }
}
