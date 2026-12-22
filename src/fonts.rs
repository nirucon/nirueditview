//! Fonts for text put on a PDF (typed text, dates, form values): found
//! with fontconfig (Liberation Sans, Serif and Mono come with NIRUX on
//! every distribution), measured with ttf-parser, and embedded in the
//! saved copy as a subset (only the glyphs used), so the letters look the
//! same in every viewer, åäö included. The window draws the same font
//! files, so what is seen is what is saved.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Face {
    #[default]
    Sans,
    Serif,
    Mono,
    /// A handwriting-like font, offered only when one is installed.
    Hand,
}

/// Free handwriting fonts NIRUEDITVIEW uses when fontconfig has one
/// (none ships with NIRUX; Caveat and Kalam are in most distributions).
const HANDS: [&str; 8] = [
    "Caveat",
    "Kalam",
    "Patrick Hand",
    "Comic Neue",
    "Handlee",
    "Architects Daughter",
    "Indie Flower",
    "Shadows Into Light",
];

impl Face {
    pub const ALL: [Face; 4] = [Face::Sans, Face::Serif, Face::Mono, Face::Hand];

    pub fn label(self) -> &'static str {
        match self {
            Face::Sans => "Sans",
            Face::Serif => "Serif",
            Face::Mono => "Mono",
            Face::Hand => "Handwriting",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Face::Sans => "sans",
            Face::Serif => "serif",
            Face::Mono => "mono",
            Face::Hand => "hand",
        }
    }

    pub fn from_key(s: &str) -> Option<Face> {
        Face::ALL.into_iter().find(|f| f.key() == s)
    }

    /// The fontconfig pattern and the files tried without fontconfig.
    fn wanted(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Face::Sans => (
                "Liberation Sans",
                &[
                    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
                    "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                    "/usr/share/fonts/TTF/DejaVuSans.ttf",
                ],
            ),
            Face::Serif => (
                "Liberation Serif",
                &[
                    "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
                    "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
                    "/usr/share/fonts/TTF/LiberationSerif-Regular.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
                    "/usr/share/fonts/TTF/DejaVuSerif.ttf",
                ],
            ),
            Face::Mono => (
                "Liberation Mono",
                &[
                    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
                    "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
                    "/usr/share/fonts/TTF/LiberationMono-Regular.ttf",
                    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
                ],
            ),
            Face::Hand => ("", &[]),
        }
    }
}

/// One font file, parsed once, with the glyphs looked up so far.
pub struct Font {
    pub path: PathBuf,
    pub data: Arc<Vec<u8>>,
    pub upem: f64,
    pub ascent: f64,
    pub descent: f64,
    pub cap: f64,
    pub bbox: [f64; 4],
    pub ps_name: String,
    /// char -> (glyph id, advance in em)
    glyphs: Mutex<HashMap<char, (u16, f64)>>,
}

impl Font {
    pub fn load(path: &Path) -> Option<Font> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ttf"))
        {
            return None;
        }
        let data = std::fs::read(path).ok()?;
        let face = ttf_parser::Face::parse(&data, 0).ok()?;
        // Embedded as TrueType outlines: the font must have them.
        face.tables().glyf?;
        let upem = face.units_per_em() as f64;
        let b = face.global_bounding_box();
        let ps_name = face
            .names()
            .into_iter()
            .find(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
            .and_then(|n| n.to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Font".into())
            })
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let font = Font {
            path: path.to_path_buf(),
            upem,
            ascent: face.ascender() as f64 / upem,
            descent: face.descender() as f64 / upem,
            cap: face.capital_height().unwrap_or(face.ascender()) as f64 / upem,
            bbox: [
                b.x_min as f64 / upem,
                b.y_min as f64 / upem,
                b.x_max as f64 / upem,
                b.y_max as f64 / upem,
            ],
            ps_name,
            glyphs: Mutex::new(HashMap::new()),
            data: Arc::new(Vec::new()),
        };
        Some(Font {
            data: Arc::new(data),
            ..font
        })
    }

    /// The glyph and its advance (in em) for `c`; glyph 0 when the font
    /// lacks it.
    pub fn glyph(&self, c: char) -> (u16, f64) {
        if let Ok(g) = self.glyphs.lock() {
            if let Some(v) = g.get(&c) {
                return *v;
            }
        }
        let v = ttf_parser::Face::parse(&self.data, 0)
            .ok()
            .map(|f| {
                let gid = f.glyph_index(c).unwrap_or(ttf_parser::GlyphId(0));
                let adv = f.glyph_hor_advance(gid).unwrap_or(0) as f64 / self.upem;
                (gid.0, adv)
            })
            .unwrap_or((0, 0.5));
        if let Ok(mut g) = self.glyphs.lock() {
            g.insert(c, v);
        }
        v
    }

    #[cfg(test)]
    pub fn has(&self, c: char) -> bool {
        c == ' ' || self.glyph(c).0 != 0
    }

    /// The width of `s` at `size` points.
    pub fn width(&self, s: &str, size: f64) -> f64 {
        s.chars().map(|c| self.glyph(c).1).sum::<f64>() * size
    }
}

static FONTS: OnceLock<Mutex<HashMap<Face, Option<Arc<Font>>>>> = OnceLock::new();

/// The font of `face`, found the first time it is asked for. None: no
/// such font is installed (Hand), or no usable TrueType font at all (then
/// text is written in the PDF's standard Helvetica).
pub fn get(face: Face) -> Option<Arc<Font>> {
    let map = FONTS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(m) = map.lock() {
        if let Some(f) = m.get(&face) {
            return f.clone();
        }
    }
    let found = find(face).and_then(|p| Font::load(&p)).map(Arc::new);
    if let Ok(mut m) = map.lock() {
        m.insert(face, found.clone());
    }
    found
}

/// The faces that can be chosen here (Handwriting only when installed).
pub fn available() -> Vec<Face> {
    Face::ALL
        .into_iter()
        .filter(|f| *f != Face::Hand || get(Face::Hand).is_some())
        .collect()
}

fn fc_match(pattern: &str) -> Option<(String, PathBuf)> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{family}|%{file}", pattern])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    let (fam, file) = s.split_once('|')?;
    (out.status.success() && !file.trim().is_empty())
        .then(|| (fam.to_string(), PathBuf::from(file.trim())))
}

fn find(face: Face) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("NIRUEDITVIEW_FONTS").map(PathBuf::from) {
        // Tests: a folder with sans.ttf, serif.ttf, mono.ttf, hand.ttf.
        let p = dir.join(format!("{}.ttf", face.key()));
        return p.is_file().then_some(p);
    }
    if face == Face::Hand {
        return HANDS.iter().find_map(|name| {
            let (fam, file) = fc_match(name)?;
            let ok = fam.split(',').any(|f| f.trim().eq_ignore_ascii_case(name))
                && file
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("ttf"));
            ok.then_some(file)
        });
    }
    let (pattern, files) = face.wanted();
    if let Some((_, file)) = fc_match(pattern) {
        if Font::load(&file).is_some() {
            return Some(file);
        }
    }
    files
        .iter()
        .map(PathBuf::from)
        .find(|p| Font::load(p).is_some())
}

// ------------------------------------------------------------ embedding

/// The fonts used in one PDF update: each face's resource name, its object
/// (written at the end, when every glyph used is known) and the glyphs.
#[derive(Default)]
pub struct Embed {
    used: Vec<Used>,
}

struct Used {
    face: Face,
    font: Arc<Font>,
    id: lopdf::ObjectId,
    glyphs: BTreeMap<u16, char>,
}

impl Embed {
    /// The object of `face` (reserved in `doc` the first time), or None
    /// when the font is not installed.
    pub fn font(&mut self, doc: &mut lopdf::Document, face: Face) -> Option<lopdf::ObjectId> {
        if let Some(u) = self.used.iter().find(|u| u.face == face) {
            return Some(u.id);
        }
        let font = get(face).or_else(|| (face != Face::Sans).then(|| get(Face::Sans)).flatten())?;
        if let Some(u) = self.used.iter().find(|u| Arc::ptr_eq(&u.font, &font)) {
            return Some(u.id);
        }
        let id = doc.new_object_id();
        self.used.push(Used {
            face,
            font,
            id,
            glyphs: BTreeMap::new(),
        });
        Some(id)
    }

    /// The resource name a face's font goes under.
    pub fn name(&self, id: lopdf::ObjectId) -> String {
        format!("NevT{}", id.0)
    }

    /// `text` as a hex string of glyph ids for the font `id` (two bytes
    /// each, Identity-H), noting the glyphs for the subset.
    pub fn encode(&mut self, id: lopdf::ObjectId, text: &str) -> String {
        let Some(u) = self.used.iter_mut().find(|u| u.id == id) else {
            return "<>".into();
        };
        let mut s = String::with_capacity(text.len() * 4 + 2);
        s.push('<');
        for c in text.chars() {
            let (g, _) = u.font.glyph(c);
            u.glyphs.entry(g).or_insert(c);
            s.push_str(&format!("{g:04X}"));
        }
        s.push('>');
        s
    }

    /// Write every font used: a Type0 font over a CIDFontType2 with the
    /// subset font file, widths and a ToUnicode map (so text can be found
    /// and copied).
    pub fn finish(self, doc: &mut lopdf::Document) -> Result<(), String> {
        use lopdf::{dictionary, Object, Stream};
        for u in self.used {
            let gids: BTreeSet<u16> = u.glyphs.keys().copied().chain([0]).collect();
            let sub = subset(&u.font.data, &gids)?;
            let tag = subset_tag(&gids, &u.font.ps_name);
            let base = format!("{tag}+{}", u.font.ps_name);
            let k = 1000.0;
            let len1 = sub.len() as i64;
            let file = doc.add_object(Stream::new(
                dictionary! { "Length1" => len1, "Filter" => "FlateDecode" },
                crate::pdf::deflate(&sub),
            ));
            let f = &u.font;
            let fd = doc.add_object(dictionary! {
                "Type" => "FontDescriptor",
                "FontName" => Object::Name(base.clone().into_bytes()),
                "Flags" => 32,
                "FontBBox" => vec![
                    Object::Real((f.bbox[0] * k) as f32),
                    Object::Real((f.bbox[1] * k) as f32),
                    Object::Real((f.bbox[2] * k) as f32),
                    Object::Real((f.bbox[3] * k) as f32),
                ],
                "ItalicAngle" => 0,
                "Ascent" => Object::Real((f.ascent * k) as f32),
                "Descent" => Object::Real((f.descent * k) as f32),
                "CapHeight" => Object::Real((f.cap * k) as f32),
                "StemV" => 80,
                "FontFile2" => file,
            });
            let mut w: Vec<Object> = Vec::new();
            for (g, c) in &u.glyphs {
                let adv = if *g == 0 { 0.0 } else { f.glyph(*c).1 * k };
                w.push(Object::Integer(*g as i64));
                w.push(Object::Array(vec![Object::Real(adv as f32)]));
            }
            let cid = doc.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "CIDFontType2",
                "BaseFont" => Object::Name(base.clone().into_bytes()),
                "CIDSystemInfo" => dictionary! {
                    "Registry" => Object::string_literal("Adobe"),
                    "Ordering" => Object::string_literal("Identity"),
                    "Supplement" => 0,
                },
                "FontDescriptor" => fd,
                "W" => w,
                "CIDToGIDMap" => "Identity",
            });
            let tu = doc.add_object(Stream::new(
                dictionary! { "Filter" => "FlateDecode" },
                crate::pdf::deflate(to_unicode(&u.glyphs).as_bytes()),
            ));
            doc.objects.insert(
                u.id,
                Object::Dictionary(dictionary! {
                    "Type" => "Font",
                    "Subtype" => "Type0",
                    "BaseFont" => Object::Name(base.into_bytes()),
                    "Encoding" => "Identity-H",
                    "DescendantFonts" => vec![Object::Reference(cid)],
                    "ToUnicode" => tu,
                }),
            );
        }
        Ok(())
    }
}

/// Six capital letters naming the subset (the same glyphs, the same tag).
fn subset_tag(gids: &BTreeSet<u16>, name: &str) -> String {
    let mut bytes: Vec<u8> = name.bytes().collect();
    for g in gids {
        bytes.extend_from_slice(&g.to_be_bytes());
    }
    let d = md5::compute(&bytes).0;
    d.iter().take(6).map(|b| (b'A' + b % 26) as char).collect()
}

fn to_unicode(glyphs: &BTreeMap<u16, char>) -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let pairs: Vec<(u16, char)> = glyphs
        .iter()
        .filter(|(g, _)| **g != 0)
        .map(|(g, c)| (*g, *c))
        .collect();
    for chunk in pairs.chunks(100) {
        s.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (g, c) in chunk {
            let mut u = [0u16; 2];
            let hex: String = c
                .encode_utf16(&mut u)
                .iter()
                .map(|x| format!("{x:04X}"))
                .collect();
            s.push_str(&format!("<{g:04X}> <{hex}>\n"));
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}

// ------------------------------------------------------------ subsetting

fn be16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]))
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(at)?,
        *d.get(at + 1)?,
        *d.get(at + 2)?,
        *d.get(at + 3)?,
    ]))
}

fn checksum(d: &[u8]) -> u32 {
    let mut sum = 0u32;
    for ch in d.chunks(4) {
        let mut b = [0u8; 4];
        b[..ch.len()].copy_from_slice(ch);
        sum = sum.wrapping_add(u32::from_be_bytes(b));
    }
    sum
}

/// A TrueType font with only the glyphs `keep` (and the parts of composite
/// glyphs they use): every other glyph is left empty, so glyph ids stay as
/// they were (the PDF maps them one to one). Hinting tables are kept; the
/// layout tables (GSUB, GPOS, kern...) are dropped.
pub fn subset(font: &[u8], keep: &BTreeSet<u16>) -> Result<Vec<u8>, String> {
    let bad = || "not a TrueType font".to_string();
    let n = be16(font, 4).ok_or_else(bad)? as usize;
    let mut tables: BTreeMap<[u8; 4], &[u8]> = BTreeMap::new();
    for i in 0..n {
        let r = 12 + i * 16;
        let tag: [u8; 4] = font.get(r..r + 4).ok_or_else(bad)?.try_into().unwrap();
        let off = be32(font, r + 8).ok_or_else(bad)? as usize;
        let len = be32(font, r + 12).ok_or_else(bad)? as usize;
        tables.insert(tag, font.get(off..off + len).ok_or_else(bad)?);
    }
    let head = *tables.get(b"head").ok_or_else(bad)?;
    let maxp = *tables.get(b"maxp").ok_or_else(bad)?;
    let loca = *tables.get(b"loca").ok_or_else(bad)?;
    let glyf = *tables.get(b"glyf").ok_or_else(bad)?;
    let long = be16(head, 50).ok_or_else(bad)? != 0;
    let count = be16(maxp, 4).ok_or_else(bad)? as usize;
    let at = |g: usize| -> Option<usize> {
        if long {
            be32(loca, g * 4).map(|v| v as usize)
        } else {
            be16(loca, g * 2).map(|v| v as usize * 2)
        }
    };
    let range = |g: usize| -> Option<(usize, usize)> {
        let (a, b) = (at(g)?, at(g + 1)?);
        (a <= b && b <= glyf.len()).then_some((a, b))
    };
    // The glyphs kept, with the parts of composites.
    let mut all: BTreeSet<u16> = keep
        .iter()
        .copied()
        .filter(|g| (*g as usize) < count)
        .collect();
    all.insert(0);
    let mut todo: Vec<u16> = all.iter().copied().collect();
    while let Some(g) = todo.pop() {
        let Some((a, b)) = range(g as usize) else {
            continue;
        };
        let d = &glyf[a..b];
        if d.len() < 10 || (be16(d, 0).unwrap_or(0) as i16) >= 0 {
            continue;
        }
        let mut p = 10;
        while let (Some(flags), Some(part)) = (be16(d, p), be16(d, p + 2)) {
            if (part as usize) < count && all.insert(part) {
                todo.push(part);
            }
            p += 4 + if flags & 1 != 0 { 4 } else { 2 };
            p += if flags & 8 != 0 {
                2
            } else if flags & 0x40 != 0 {
                4
            } else if flags & 0x80 != 0 {
                8
            } else {
                0
            };
            if flags & 0x20 == 0 {
                break;
            }
        }
    }
    let mut new_glyf = Vec::new();
    let mut new_loca = Vec::with_capacity((count + 1) * 4);
    for g in 0..count {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        if all.contains(&(g as u16)) {
            if let Some((a, b)) = range(g) {
                new_glyf.extend_from_slice(&glyf[a..b]);
                while new_glyf.len() % 4 != 0 {
                    new_glyf.push(0);
                }
            }
        }
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
    let mut new_head = head.to_vec();
    if new_head.len() < 54 {
        return Err(bad());
    }
    new_head[8..12].copy_from_slice(&[0; 4]);
    new_head[50..52].copy_from_slice(&1u16.to_be_bytes());
    let mut out_tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for (tag, data) in &tables {
        let keep_it = matches!(
            tag,
            b"cmap" | b"cvt " | b"fpgm" | b"hhea" | b"hmtx" | b"maxp" | b"prep" | b"OS/2" | b"name"
        );
        match tag {
            b"head" => out_tables.push((*tag, new_head.clone())),
            b"loca" => out_tables.push((*tag, new_loca.clone())),
            b"glyf" => out_tables.push((*tag, new_glyf.clone())),
            _ if keep_it => out_tables.push((*tag, data.to_vec())),
            _ => {}
        }
    }
    let nt = out_tables.len();
    let mut pow = 1;
    let mut log = 0;
    while pow * 2 <= nt {
        pow *= 2;
        log += 1;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&(nt as u16).to_be_bytes());
    out.extend_from_slice(&((pow * 16) as u16).to_be_bytes());
    out.extend_from_slice(&(log as u16).to_be_bytes());
    out.extend_from_slice(&((nt * 16 - pow * 16) as u16).to_be_bytes());
    let mut offset = 12 + nt * 16;
    let mut body = Vec::new();
    let mut head_at = 0;
    for (tag, data) in &out_tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        if tag == b"head" {
            head_at = 12 + nt * 16 + body.len();
        }
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + nt * 16 + body.len();
    }
    out.extend_from_slice(&body);
    let adj = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
    out[head_at + 8..head_at + 12].copy_from_slice(&adj.to_be_bytes());
    Ok(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A font for tests: Liberation Sans (CI installs it) or DejaVu Sans.
    pub fn any_font() -> Option<Font> {
        [
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ]
        .iter()
        .find_map(|p| Font::load(Path::new(p)))
    }

    #[test]
    fn a_subset_keeps_the_glyphs_used_and_their_parts() {
        let Some(f) = any_font() else { return };
        let keep: BTreeSet<u16> = "Åsa åäö".chars().map(|c| f.glyph(c).0).collect();
        assert!(keep.iter().all(|g| *g != 0), "the font has åäö");
        let sub = subset(&f.data, &keep).unwrap();
        assert!(
            sub.len() < f.data.len() / 2,
            "{} of {}",
            sub.len(),
            f.data.len()
        );
        let face = ttf_parser::Face::parse(&sub, 0).expect("the subset parses");
        for c in "Åsa åäö".chars() {
            let g = face.glyph_index(c).unwrap();
            assert_eq!(g.0, f.glyph(c).0, "the same glyph ids");
            if c != ' ' {
                let mut b = Bounds;
                assert!(
                    face.outline_glyph(g, &mut b).is_some(),
                    "{c} has its outline"
                );
            }
        }
        // A glyph not asked for is empty.
        let z = face.glyph_index('Z').unwrap();
        assert!(face.outline_glyph(z, &mut Bounds).is_none());
        // The checksums add up as the format wants.
        assert_eq!(checksum(&sub), 0xB1B0_AFBA);
    }

    #[derive(Default)]
    struct Bounds;
    impl ttf_parser::OutlineBuilder for Bounds {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }

    #[test]
    fn widths_are_measured_in_points() {
        let Some(f) = any_font() else { return };
        let w = f.width("Hello", 10.0);
        assert!(w > 20.0 && w < 30.0, "{w}");
        assert!(f.has('ö') && f.has('Å'));
        assert_eq!(f.width("", 12.0), 0.0);
    }

    #[test]
    fn to_unicode_maps_glyphs_back_to_letters() {
        let mut g = BTreeMap::new();
        g.insert(36u16, 'A');
        g.insert(200u16, 'ö');
        let s = to_unicode(&g);
        assert!(s.contains("<0024> <0041>"));
        assert!(s.contains("<00C8> <00F6>"));
    }
}
