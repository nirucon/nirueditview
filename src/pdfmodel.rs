//! What a PDF holds besides its pages, read with lopdf when it is first
//! needed (after the first page is on screen, off the window's thread):
//! the outline (bookmarks), the links of every page and the annotations.
use crate::pdf::Page;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::BTreeMap;
use std::path::Path;

/// An annotation in the file. `rect` is in shown points.
#[derive(Clone, Debug, PartialEq)]
pub struct Annot {
    pub id: ObjectId,
    pub page: usize,
    pub kind: String,
    pub rect: [f64; 4],
    pub contents: String,
    pub author: String,
    pub color: Option<[f64; 3]>,
}

impl Annot {
    /// "Highlight", "Note", "Ink" and so on, as a person says it.
    pub fn label(&self) -> &str {
        match self.kind.as_str() {
            "Text" => "Note",
            "StrikeOut" => "Strike-out",
            "FreeText" => "Text box",
            "Square" => "Box",
            "Circle" => "Circle",
            k => k,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A page (0-based) and, when the link says it, how far down (shown
    /// points from the top).
    Page(usize, Option<f64>),
    Uri(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub page: usize,
    pub rect: [f64; 4],
    pub target: Target,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub level: usize,
    pub title: String,
    pub page: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// The form's fields (and whether it is XFA), read with the rest.
    pub form: crate::forms::Form,
    pub annots: Vec<Annot>,
    pub links: Vec<Link>,
    pub outline: Vec<Entry>,
}

fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(r) => doc.get_object(*r).unwrap_or(o),
        _ => o,
    }
}

fn text(doc: &Document, o: &Object) -> String {
    let o = deref(doc, o);
    lopdf::decode_text_string(o)
        .ok()
        .or_else(|| {
            o.as_str()
                .ok()
                .map(|b| String::from_utf8_lossy(b).into_owned())
        })
        .unwrap_or_default()
}

fn number(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r as f64),
        _ => None,
    }
}

fn rect_of(doc: &Document, d: &Dictionary, page: &Page) -> Option<[f64; 4]> {
    let r = deref(doc, d.get(b"Rect").ok()?).as_array().ok()?;
    let n: Vec<f64> = r.iter().filter_map(|o| number(deref(doc, o))).collect();
    if n.len() != 4 {
        return None;
    }
    let a = page.shown_of(n[0], n[1]);
    let b = page.shown_of(n[2], n[3]);
    Some([a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)])
}

/// Look `name` up in a name tree (`/Names` pairs and `/Kids`).
fn name_tree<'a>(
    doc: &'a Document,
    node: &'a Dictionary,
    name: &[u8],
    depth: u32,
) -> Option<&'a Object> {
    if depth > 32 {
        return None;
    }
    if let Ok(names) = node.get(b"Names").map(|o| deref(doc, o)) {
        if let Ok(a) = names.as_array() {
            for pair in a.chunks(2) {
                if pair.len() == 2 && deref(doc, &pair[0]).as_str().ok() == Some(name) {
                    return Some(&pair[1]);
                }
            }
        }
    }
    if let Ok(kids) = node.get(b"Kids").map(|o| deref(doc, o)) {
        for k in kids.as_array().ok()? {
            if let Ok(kd) = deref(doc, k).as_dict() {
                if let Some(o) = name_tree(doc, kd, name, depth + 1) {
                    return Some(o);
                }
            }
        }
    }
    None
}

struct Ctx<'a> {
    doc: &'a Document,
    pages: &'a [Page],
    index: BTreeMap<ObjectId, usize>,
}

impl Ctx<'_> {
    /// A destination: an array, a name or a string (named), or a
    /// dictionary with `/D`.
    fn dest(&self, o: &Object, depth: u32) -> Option<Target> {
        if depth > 8 {
            return None;
        }
        let doc = self.doc;
        match deref(doc, o) {
            Object::Array(a) => {
                let page = match a.first()? {
                    Object::Reference(r) => *self.index.get(r)?,
                    Object::Integer(i) => *i as usize,
                    _ => return None,
                };
                let p = self.pages.get(page)?;
                let kind = a.get(1).and_then(|o| o.as_name().ok()).unwrap_or(b"Fit");
                let top = match kind {
                    b"XYZ" => a.get(3).and_then(number),
                    b"FitH" | b"FitBH" => a.get(2).and_then(number),
                    _ => None,
                };
                let v = top.map(|t| p.shown_of(p.x0, t).1.max(0.0));
                Some(Target::Page(page, v))
            }
            Object::Dictionary(d) => self.dest(d.get(b"D").ok()?, depth + 1),
            Object::Name(n) | Object::String(n, _) => {
                let catalog = doc.catalog().ok()?;
                let found = catalog
                    .get(b"Names")
                    .ok()
                    .and_then(|o| deref(doc, o).as_dict().ok())
                    .and_then(|names| names.get(b"Dests").ok())
                    .and_then(|o| deref(doc, o).as_dict().ok())
                    .and_then(|tree| name_tree(doc, tree, n, 0))
                    .or_else(|| {
                        catalog
                            .get(b"Dests")
                            .ok()
                            .and_then(|o| deref(doc, o).as_dict().ok())
                            .and_then(|d| d.get(n).ok())
                    })?;
                self.dest(found, depth + 1)
            }
            _ => None,
        }
    }

    fn link(&self, d: &Dictionary) -> Option<Target> {
        if let Ok(dest) = d.get(b"Dest") {
            return self.dest(dest, 0);
        }
        let a = deref(self.doc, d.get(b"A").ok()?).as_dict().ok()?;
        match a.get(b"S").ok()?.as_name().ok()? {
            b"URI" => {
                let uri = text(self.doc, a.get(b"URI").ok()?);
                (!uri.is_empty()).then_some(Target::Uri(uri))
            }
            b"GoTo" => self.dest(a.get(b"D").ok()?, 0),
            _ => None,
        }
    }
}

/// Read the outline, links and annotations. `pages` are Poppler's boxes
/// (the same the view uses), so the rectangles land where they are drawn.
pub fn read(path: &Path, pages: &[Page]) -> Result<Model, String> {
    let doc = Document::load(path).map_err(|e| format!("cannot read the PDF: {e}"))?;
    from_doc(&doc, pages)
}

pub fn from_doc(doc: &Document, pages: &[Page]) -> Result<Model, String> {
    let ids = doc.get_pages();
    let ctx = Ctx {
        doc,
        pages,
        index: ids.iter().map(|(n, id)| (*id, *n as usize - 1)).collect(),
    };
    let mut m = Model::default();
    for (n, pid) in &ids {
        let i = *n as usize - 1;
        let Some(page) = pages.get(i) else { break };
        let Ok(pd) = doc.get_dictionary(*pid) else {
            continue;
        };
        let Ok(arr) = pd.get(b"Annots").map(|o| deref(doc, o)) else {
            continue;
        };
        let Ok(arr) = arr.as_array() else { continue };
        for item in arr {
            let id = item.as_reference().ok();
            let Ok(d) = deref(doc, item).as_dict() else {
                continue;
            };
            let kind = d
                .get(b"Subtype")
                .and_then(Object::as_name)
                .map(|n| String::from_utf8_lossy(n).into_owned())
                .unwrap_or_default();
            let Some(rect) = rect_of(doc, d, page) else {
                continue;
            };
            match kind.as_str() {
                "Link" => {
                    if let Some(target) = ctx.link(d) {
                        m.links.push(Link {
                            page: i,
                            rect,
                            target,
                        });
                    }
                }
                "Widget" | "Popup" | "" => {}
                _ => {
                    let Some(id) = id else { continue };
                    let color = d
                        .get(b"C")
                        .ok()
                        .and_then(|o| deref(doc, o).as_array().ok())
                        .and_then(|a| {
                            let n: Vec<f64> = a.iter().filter_map(number).collect();
                            (n.len() == 3).then(|| [n[0], n[1], n[2]])
                        });
                    m.annots.push(Annot {
                        id,
                        page: i,
                        kind,
                        rect,
                        contents: d.get(b"Contents").map(|o| text(doc, o)).unwrap_or_default(),
                        author: d.get(b"T").map(|o| text(doc, o)).unwrap_or_default(),
                        color,
                    });
                }
            }
        }
    }
    m.form = crate::forms::read_doc(doc, pages);
    if let Ok(toc) = doc.get_toc() {
        m.outline = toc
            .toc
            .into_iter()
            .filter(|t| t.page >= 1 && t.page <= pages.len())
            .map(|t| Entry {
                level: t.level.max(1) - 1,
                title: t.title.trim().to_string(),
                page: t.page - 1,
            })
            .collect();
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};

    #[test]
    fn links_and_the_outline_are_read() {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for _ in 0..3 {
            let c = doc.add_object(Stream::new(dictionary! {}, b"".to_vec()));
            kids.push(doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages_id, "Contents" => c,
                "MediaBox" => vec![0.into(), 0.into(), 300.into(), 400.into()],
            }));
        }
        let uri = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Link",
            "Rect" => vec![10.into(), 350.into(), 110.into(), 370.into()],
            "A" => dictionary! { "S" => "URI", "URI" => Object::string_literal("https://example.org/") },
        });
        let goto = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Link",
            "Rect" => vec![10.into(), 300.into(), 110.into(), 320.into()],
            "Dest" => Object::string_literal("chap3"),
        });
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(kids[0]) {
            d.set("Annots", vec![uri.into(), goto.into()]);
        }
        let names = doc.add_object(dictionary! {
            "Names" => vec![Object::string_literal("chap3"),
                vec![kids[2].into(), "XYZ".into(), 0.into(), 300.into(), Object::Null].into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids.iter().map(|k| Object::Reference(*k)).collect::<Vec<_>>(),
                "Count" => 3,
            }),
        );
        let outlines = doc.new_object_id();
        let item = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Second page"), "Parent" => outlines,
            "Dest" => vec![kids[1].into(), "Fit".into()],
        });
        doc.objects.insert(
            outlines,
            Object::Dictionary(
                dictionary! { "Type" => "Outlines", "First" => item, "Last" => item, "Count" => 1 },
            ),
        );
        let catalog = doc.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => pages_id, "Outlines" => outlines,
            "Names" => dictionary! { "Dests" => names },
        });
        doc.trailer.set("Root", catalog);
        let pages = vec![
            Page {
                x0: 0.0,
                y0: 0.0,
                x1: 300.0,
                y1: 400.0,
                rot: 0
            };
            3
        ];
        let m = from_doc(&doc, &pages).unwrap();
        assert_eq!(m.links.len(), 2);
        assert_eq!(
            m.links[0].target,
            Target::Uri("https://example.org/".into())
        );
        assert_eq!(m.links[0].rect, [10.0, 30.0, 110.0, 50.0]);
        assert_eq!(m.links[1].target, Target::Page(2, Some(100.0)));
        assert_eq!(m.outline.len(), 1);
        assert_eq!(m.outline[0].title, "Second page");
        assert_eq!(m.outline[0].page, 1);
    }
}
