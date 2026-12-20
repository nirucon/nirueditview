//! Whole-file PDF tools: open and set a password (AES-256), make a smaller
//! copy, make a scanned PDF searchable (Tesseract, a hidden text layer),
//! pictures to a PDF and pages to pictures, print with CUPS, and true
//! redaction. Each writes a new file; the original is never changed. They
//! run off the window's thread, and from the command line.
use crate::pdf::Page;
use lopdf::{dictionary, Dictionary, Document, IncrementalDocument, Object, ObjectId, Stream};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ------------------------------------------------------------ temporary files

/// A private folder for temporary files: `$XDG_RUNTIME_DIR/nirueditview`
/// (mode 700), else one under /tmp for this user.
pub fn temp_dir() -> PathBuf {
    use std::os::unix::fs::DirBuilderExt;
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("nirueditview-{}", unsafe { libc::getuid() }))
        });
    let dir = if base.ends_with(format!("nirueditview-{}", unsafe { libc::getuid() })) {
        base
    } else {
        base.join("nirueditview")
    };
    let _ = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir);
    dir
}

/// A new temporary file name (not created).
pub fn temp_file(tag: &str, ext: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    temp_dir().join(format!(
        "{tag}-{}-{}.{ext}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ))
}

/// A folder of its own for one task, removed when it goes out of scope.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Result<Self, String> {
        let p = temp_file(tag, "d");
        std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        Ok(Scratch(p))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn save_atomic(doc: &mut Document, dst: &Path) -> Result<(), String> {
    let tmp = dst.with_extension("pdf.part");
    doc.save(&tmp)
        .map_err(|e| format!("cannot write {}: {e}", dst.display()))?;
    std::fs::rename(&tmp, dst).map_err(|e| format!("cannot write {}: {e}", dst.display()))
}

// ------------------------------------------------------------ passwords

#[derive(Debug, PartialEq)]
pub enum Locked {
    /// Opened (no password needed or the password was right).
    Open,
    /// A password is needed, or the one given is wrong.
    NeedPassword,
}

/// Write an unencrypted copy of `src` to `dst` (a private temporary file),
/// with `password` (empty: the document opens without one).
pub fn decrypt_to(src: &Path, password: &str, dst: &Path) -> Result<Locked, String> {
    let loaded = if password.is_empty() {
        Document::load(src)
    } else {
        Document::load_with_password(src, password)
    };
    let mut doc = match loaded {
        Ok(d) => d,
        Err(lopdf::Error::Decryption(_)) | Err(lopdf::Error::InvalidPassword) => {
            return Ok(Locked::NeedPassword)
        }
        Err(e) => return Err(format!("cannot read the PDF: {e}")),
    };
    if doc.is_encrypted() && doc.decrypt(password).is_err() {
        return Ok(Locked::NeedPassword);
    }
    doc.trailer.remove(b"Encrypt");
    let tmp = dst.with_extension("part");
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        doc.save_to(&mut f).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, dst).map_err(|e| e.to_string())?;
    Ok(Locked::Open)
}

fn random_bytes<const N: usize>() -> [u8; N] {
    use std::io::Read;
    let mut b = [0u8; N];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut b);
    }
    b
}

/// A copy of `src` that opens only with `password` (AES-256, PDF 2.0
/// security handler revision 6). The owner password is the same.
pub fn encrypt(src: &Path, dst: &Path, password: &str) -> Result<(), String> {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    use std::collections::BTreeMap;
    use std::sync::Arc;
    if password.is_empty() {
        return Err("write a password".into());
    }
    let mut doc = Document::load(src).map_err(|e| format!("cannot read the PDF: {e}"))?;
    if doc.is_encrypted() {
        return Err("the PDF is encrypted already".into());
    }
    let key = random_bytes::<32>();
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let version = lopdf::EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password,
        user_password: password,
        permissions: lopdf::Permissions::all(),
    };
    let state = lopdf::EncryptionState::try_from(version).map_err(|e| e.to_string())?;
    if doc.trailer.get(b"ID").is_err() {
        let id = Object::String(
            random_bytes::<16>().to_vec(),
            lopdf::StringFormat::Hexadecimal,
        );
        doc.trailer.set("ID", vec![id.clone(), id]);
    }
    doc.version = "2.0".into();
    doc.encrypt(&state).map_err(|e| e.to_string())?;
    save_atomic(&mut doc, dst)
}

/// Lock `path` itself with `password` (a copy written beside it, then put
/// in its place).
pub fn encrypt_in_place(path: &Path, password: &str) -> Result<(), String> {
    let tmp = path.with_extension("lock.part");
    let r = encrypt(path, &tmp, password)
        .and_then(|()| std::fs::rename(&tmp, path).map_err(|e| e.to_string()));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

// ------------------------------------------------------------ smaller

#[derive(Debug)]
pub struct Shrunk {
    pub before: u64,
    pub after: u64,
    pub images: usize,
}

/// Pictures larger than this (pixels on the long side) are made smaller.
const SHRINK_SIDE: u32 = 1800;
const SHRINK_QUALITY: u8 = 72;

fn components(doc: &Document, cs: &Object) -> Option<u8> {
    let cs = match cs {
        Object::Reference(r) => doc.get_object(*r).ok()?,
        o => o,
    };
    match cs {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        Object::Array(a) if a.first().and_then(|o| o.as_name().ok()) == Some(b"ICCBased") => {
            let s = match a.get(1)? {
                Object::Reference(r) => doc.get_object(*r).ok()?.as_stream().ok()?,
                _ => return None,
            };
            match s.dict.get(b"N").ok()?.as_i64().ok()? {
                1 => Some(1),
                3 => Some(3),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A picture of the PDF made smaller (at most SHRINK_SIDE on the long side,
/// JPEG): the new bytes and size, or None when it would not help.
fn shrink_image(doc: &Document, s: &Stream) -> Option<(Vec<u8>, u32, u32)> {
    let d = &s.dict;
    if d.get(b"Subtype").ok()?.as_name().ok()? != b"Image"
        || d.has(b"ImageMask")
        || d.has(b"Decode")
        || d.get(b"BitsPerComponent").ok()?.as_i64().ok()? != 8
    {
        return None;
    }
    let comps = components(doc, d.get(b"ColorSpace").ok()?)?;
    let (w, h) = (
        d.get(b"Width").ok()?.as_i64().ok()? as u32,
        d.get(b"Height").ok()?.as_i64().ok()? as u32,
    );
    if w < 64 || h < 64 {
        return None;
    }
    let filters: Vec<Vec<u8>> = match d.get(b"Filter").ok() {
        Some(Object::Name(n)) => vec![n.clone()],
        Some(Object::Array(a)) => a
            .iter()
            .filter_map(|o| o.as_name().ok().map(<[u8]>::to_vec))
            .collect(),
        _ => Vec::new(),
    };
    let img: image::DynamicImage = match filters.as_slice() {
        [f] if f == b"DCTDecode" => {
            image::load_from_memory_with_format(&s.content, image::ImageFormat::Jpeg).ok()?
        }
        [f] if f == b"FlateDecode" => {
            let raw = s.decompressed_content().ok()?;
            let need = (w * h * comps as u32) as usize;
            if raw.len() < need {
                return None;
            }
            let raw = raw[..need].to_vec();
            if comps == 3 {
                image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, raw)?)
            } else {
                image::DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, raw)?)
            }
        }
        _ => return None,
    };
    let img = if comps == 3 {
        image::DynamicImage::ImageRgb8(img.into_rgb8())
    } else {
        image::DynamicImage::ImageLuma8(img.into_luma8())
    };
    let img = if w.max(h) > SHRINK_SIDE {
        img.resize(
            SHRINK_SIDE,
            SHRINK_SIDE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, SHRINK_QUALITY)
        .encode_image(&img)
        .ok()?;
    (out.len() * 10 < s.content.len() * 9).then(|| (out, img.width(), img.height()))
}

/// A smaller copy: large pictures scaled down and saved as JPEG, every
/// stream compressed, objects nothing uses left out, objects packed in
/// object streams. Text and vector drawings stay as they are.
pub fn compress(src: &Path, dst: &Path) -> Result<Shrunk, String> {
    let before = std::fs::metadata(src).map_err(|e| e.to_string())?.len();
    let mut doc = Document::load(src).map_err(|e| format!("cannot read the PDF: {e}"))?;
    if doc.is_encrypted() {
        return Err("the PDF is encrypted".into());
    }
    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    let mut images = 0;
    for id in ids {
        let Some(Object::Stream(s)) = doc.objects.get(&id) else {
            continue;
        };
        if let Some((data, w, h)) = shrink_image(&doc, s) {
            if let Some(Object::Stream(s)) = doc.objects.get_mut(&id) {
                s.dict.set("Filter", "DCTDecode");
                s.dict.remove(b"DecodeParms");
                s.dict.set("Width", w as i64);
                s.dict.set("Height", h as i64);
                s.set_content(data);
                s.allows_compression = false;
                images += 1;
            }
        }
    }
    doc.compress();
    doc.prune_objects();
    let tmp = dst.with_extension("pdf.part");
    {
        let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        doc.save_with_options(
            &mut f,
            lopdf::SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build(),
        )
        .map_err(|e| format!("cannot write the copy: {e}"))?;
    }
    let after = std::fs::metadata(&tmp).map_err(|e| e.to_string())?.len();
    std::fs::rename(&tmp, dst).map_err(|e| e.to_string())?;
    Ok(Shrunk {
        before,
        after,
        images,
    })
}

// ------------------------------------------------------------ pictures and pages

const A4: (f64, f64) = (595.276, 841.89);

/// One PDF of `files` (pictures), a page each: A4, upright or across as
/// the picture is, the picture as large as fits. JPEG photos go in as they
/// are (no quality lost).
pub fn images_to_pdf(files: &[PathBuf], dst: &Path) -> Result<usize, String> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for f in files {
        let (image, w, h) = image_object(&mut doc, f)?;
        let (pw, ph) = if w > h { (A4.1, A4.0) } else { A4 };
        let s = (pw / w as f64).min(ph / h as f64);
        let (iw, ih) = (w as f64 * s, h as f64 * s);
        let (x, y) = ((pw - iw) / 2.0, (ph - ih) / 2.0);
        let content = doc.add_object(Stream::new(
            dictionary! {},
            format!("q {iw:.3} 0 0 {ih:.3} {x:.3} {y:.3} cm /Im0 Do Q").into_bytes(),
        ));
        kids.push(Object::Reference(doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(pw as f32), Object::Real(ph as f32)],
            "Contents" => content,
            "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => image } },
        })));
    }
    if kids.is_empty() {
        return Err("no pictures".into());
    }
    let n = kids.len();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => n as i64 }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    doc.compress();
    save_atomic(&mut doc, dst)?;
    Ok(n)
}

fn image_object(doc: &mut Document, f: &Path) -> Result<(ObjectId, u32, u32), String> {
    let name = crate::app::name_of(f);
    // A JPEG that is upright as stored goes in byte for byte.
    if matches!(
        crate::picture::ext(f).as_deref(),
        Some("jpg" | "jpeg" | "jpe" | "jfif")
    ) && crate::picture::orientation_of(f) == 1
    {
        if let Ok(reader) = image::ImageReader::open(f).and_then(|r| r.with_guessed_format()) {
            if let Ok(dec) = reader.into_decoder() {
                use image::ImageDecoder;
                let (w, h) = dec.dimensions();
                let cs = match dec.color_type() {
                    image::ColorType::L8 => Some("DeviceGray"),
                    image::ColorType::Rgb8 => Some("DeviceRGB"),
                    _ => None,
                };
                if let (Some(cs), Ok(data)) = (cs, std::fs::read(f)) {
                    let id = doc.add_object(
                        Stream::new(
                            dictionary! {
                                "Type" => "XObject", "Subtype" => "Image",
                                "Width" => w as i64, "Height" => h as i64,
                                "ColorSpace" => cs, "BitsPerComponent" => 8,
                                "Filter" => "DCTDecode",
                            },
                            data,
                        )
                        .with_compression(false),
                    );
                    return Ok((id, w, h));
                }
            }
        }
    }
    let pic = crate::picture::load(f).map_err(|e| format!("{name}: {e}"))?;
    let img = pic.image;
    let (w, h) = img.dimensions();
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    let mut alpha = Vec::with_capacity((w * h) as usize);
    for p in img.pixels() {
        rgb.extend_from_slice(&p.0[..3]);
        alpha.push(p.0[3]);
    }
    let mut dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Image",
        "Width" => w as i64, "Height" => h as i64,
        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
        "Filter" => "FlateDecode",
    };
    if alpha.iter().any(|a| *a < 255) {
        let smask = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image",
                "Width" => w as i64, "Height" => h as i64,
                "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
                "Filter" => "FlateDecode",
            },
            crate::pdf::deflate(&alpha),
        ));
        dict.set("SMask", smask);
    }
    let id = doc.add_object(Stream::new(dict, crate::pdf::deflate(&rgb)).with_compression(false));
    Ok((id, w, h))
}

/// A folder name beside `near` that does not exist yet: `base`, `base-2`, ...
pub fn free_dir(parent: &Path, base: &str) -> PathBuf {
    let mut n = 1;
    loop {
        let p = if n == 1 {
            parent.join(base)
        } else {
            parent.join(format!("{base}-{n}"))
        };
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

/// Every page of `src` as a picture (PNG, or JPEG at quality 90) at `dpi`,
/// in `dir` (made here): `stem-01.png` and so on.
pub fn pdf_to_images(
    src: &Path,
    dir: &Path,
    stem: &str,
    png: bool,
    dpi: u32,
) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut cmd = Command::new("pdftoppm");
    cmd.args(["-r", &dpi.to_string()]);
    if png {
        cmd.arg("-png");
    } else {
        cmd.args(["-jpeg", "-jpegopt", "quality=90"]);
    }
    let out = cmd
        .arg(src)
        .arg(dir.join(stem))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("pdftoppm: {e} (install poppler)"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().next().unwrap_or("pdftoppm failed").to_string());
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    Ok(files)
}

// ------------------------------------------------------------ OCR

/// The languages to read with: Swedish and English when Tesseract has them.
pub fn ocr_langs() -> Result<String, String> {
    let out = Command::new("tesseract")
        .arg("--list-langs")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "Tesseract is not installed (NIRUX installs it: nirux update)".to_string())?;
    let all =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let have: Vec<&str> = ["swe", "eng"]
        .into_iter()
        .filter(|l| all.lines().any(|x| x.trim() == *l))
        .collect();
    if have.is_empty() {
        return Err("Tesseract has neither Swedish nor English installed".into());
    }
    Ok(have.join("+"))
}

/// The pages with text on them already (more than a few letters).
fn pages_with_text(src: &Path) -> Vec<bool> {
    let Ok(out) = Command::new("pdftotext")
        .args(["-enc", "UTF-8"])
        .arg(src)
        .arg("-")
        .stdin(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .split('\x0c')
        .map(|p| p.chars().filter(|c| c.is_alphanumeric()).count() >= 12)
        .collect()
}

/// Copy `o` and everything it refers to from `src` into `dst`.
fn import(
    dst: &mut Document,
    src: &Document,
    o: &Object,
    map: &mut HashMap<ObjectId, ObjectId>,
) -> Object {
    match o {
        Object::Reference(id) => {
            if let Some(n) = map.get(id) {
                return Object::Reference(*n);
            }
            let new = dst.new_object_id();
            map.insert(*id, new);
            let obj = src.get_object(*id).cloned().unwrap_or(Object::Null);
            let conv = import(dst, src, &obj, map);
            dst.objects.insert(new, conv);
            Object::Reference(new)
        }
        Object::Array(a) => Object::Array(a.iter().map(|x| import(dst, src, x, map)).collect()),
        Object::Dictionary(d) => Object::Dictionary(import_dict(dst, src, d, map)),
        Object::Stream(s) => {
            let mut n = s.clone();
            n.dict = import_dict(dst, src, &s.dict, map);
            Object::Stream(n)
        }
        other => other.clone(),
    }
}

fn import_dict(
    dst: &mut Document,
    src: &Document,
    d: &Dictionary,
    map: &mut HashMap<ObjectId, ObjectId>,
) -> Dictionary {
    let mut n = Dictionary::new();
    for (k, v) in d.iter() {
        n.set(k.clone(), import(dst, src, v, map));
    }
    n
}

/// Draw `form` over page `page_id`: the old content in `q ... Q`, then the
/// form with matrix `m`.
fn append_form(
    doc: &mut IncrementalDocument,
    page_id: ObjectId,
    name: &str,
    form: ObjectId,
    m: [f64; 6],
) -> Result<(), String> {
    crate::pdf::add_resource(doc, page_id, b"XObject", name, form)?;
    let before = doc
        .new_document
        .add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    let after = doc.new_document.add_object(Stream::new(
        dictionary! {},
        format!(
            "Q\nq {:.6} {:.6} {:.6} {:.6} {:.4} {:.4} cm /{name} Do Q\n",
            m[0], m[1], m[2], m[3], m[4], m[5]
        )
        .into_bytes(),
    ));
    doc.opt_clone_object_to_new_document(page_id)
        .map_err(|e| e.to_string())?;
    let page = doc
        .new_document
        .get_object_mut(page_id)
        .and_then(Object::as_dict_mut)
        .map_err(|e| e.to_string())?;
    let old: Vec<Object> = match page.get(b"Contents") {
        Ok(Object::Array(a)) => a.clone(),
        Ok(o @ Object::Reference(_)) => vec![o.clone()],
        _ => Vec::new(),
    };
    let mut contents = vec![Object::Reference(before)];
    contents.extend(old);
    contents.push(Object::Reference(after));
    page.set("Contents", Object::Array(contents));
    Ok(())
}

#[derive(Debug, Default)]
pub struct OcrReport {
    /// Pages (1-based) that were read and got a text layer.
    pub read: Vec<usize>,
    /// Pages that had text already.
    pub had_text: usize,
    pub langs: String,
}

/// A searchable copy: every page without text is drawn at 300 DPI, read by
/// Tesseract, and the text it found is laid over the page, invisible, where
/// the words are (so finding, choosing and copying work). The page looks as
/// before. `progress(done, total)` after each page.
pub fn ocr(
    src: &Path,
    dst: &Path,
    pages: &[Page],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<OcrReport, String> {
    let langs = ocr_langs()?;
    let has_text = pages_with_text(src);
    let todo: Vec<usize> = (0..pages.len())
        .filter(|i| !has_text.get(*i).copied().unwrap_or(false))
        .collect();
    let mut report = OcrReport {
        had_text: pages.len() - todo.len(),
        langs: langs.clone(),
        ..Default::default()
    };
    if todo.is_empty() {
        return Ok(report);
    }
    let scratch = Scratch::new("ocr")?;
    let mut doc =
        IncrementalDocument::load(src).map_err(|e| format!("cannot read the PDF: {e}"))?;
    if doc.get_prev_documents().is_encrypted() {
        return Err("the PDF is encrypted".into());
    }
    let page_ids = doc.get_prev_documents().get_pages();
    progress(0, todo.len());
    for (k, &i) in todo.iter().enumerate() {
        let n = i + 1;
        let img = scratch.0.join(format!("p{n}"));
        let st = Command::new("pdftoppm")
            .args([
                "-r",
                "300",
                "-gray",
                "-singlefile",
                "-f",
                &n.to_string(),
                "-l",
                &n.to_string(),
            ])
            .arg(src)
            .arg(&img)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("pdftoppm: {e}"))?;
        let pgm = img.with_extension("pgm");
        if !st.success() || !pgm.exists() {
            return Err(format!("page {n} could not be drawn"));
        }
        let base = scratch.0.join(format!("t{n}"));
        let out = Command::new("tesseract")
            .arg(&pgm)
            .arg(&base)
            .args(["-l", &langs, "--dpi", "300", "-c", "textonly_pdf=1", "pdf"])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("tesseract: {e}"))?;
        let tess_pdf = base.with_extension("pdf");
        if !out.status.success() || !tess_pdf.exists() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "Tesseract could not read page {n}: {}",
                err.lines().last().unwrap_or("")
            ));
        }
        let _ = std::fs::remove_file(&pgm);
        let tess = Document::load(&tess_pdf).map_err(|e| format!("Tesseract's page {n}: {e}"))?;
        let Some((_, &tp)) = tess.get_pages().iter().next() else {
            continue;
        };
        let tpage = tess.get_dictionary(tp).map_err(|e| e.to_string())?;
        let mb: Vec<f64> = tpage
            .get(b"MediaBox")
            .and_then(Object::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|o| o.as_float().ok().map(|f| f as f64))
                    .collect()
            })
            .unwrap_or_default();
        if mb.len() != 4 {
            continue;
        }
        let (tw, th) = (mb[2] - mb[0], mb[3] - mb[1]);
        let content = tess.get_page_content(tp);
        if content.is_empty() {
            progress(k + 1, todo.len());
            continue;
        }
        let res = tpage
            .get(b"Resources")
            .cloned()
            .unwrap_or(Object::Dictionary(Dictionary::new()));
        let mut map = HashMap::new();
        let res = import(&mut doc.new_document, &tess, &res, &mut map);
        let form = doc.new_document.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Form", "FormType" => 1,
                "BBox" => vec![Object::Real(mb[0] as f32), Object::Real(mb[1] as f32), Object::Real(mb[2] as f32), Object::Real(mb[3] as f32)],
                "Resources" => res,
                "Filter" => "FlateDecode",
            },
            crate::pdf::deflate(&content),
        ));
        let page = pages[i];
        let (sw, sh) = page.shown();
        let u = page.matrix(0.0, 0.0, sw, sh);
        let m = [u[0] / tw, u[1] / tw, u[2] / th, u[3] / th, u[4], u[5]];
        let Some(&page_id) = page_ids.get(&(n as u32)) else {
            continue;
        };
        append_form(&mut doc, page_id, &format!("NevOcr{n}"), form, m)?;
        report.read.push(n);
        progress(k + 1, todo.len());
    }
    let tmp = dst.with_extension("pdf.part");
    doc.save(&tmp)
        .map_err(|e| format!("cannot write the copy: {e}"))?;
    std::fs::rename(&tmp, dst).map_err(|e| e.to_string())?;
    Ok(report)
}

// ------------------------------------------------------------ printing

/// The printers CUPS knows and the default one.
pub fn printers() -> Result<(Vec<String>, Option<String>), String> {
    let out = Command::new("lpstat")
        .arg("-e")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "printing needs CUPS (lp and lpstat), which is not installed".to_string())?;
    let list: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let default = Command::new("lpstat")
        .arg("-d")
        .stdin(Stdio::null())
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split(':')
                .nth(1)
                .map(|s| s.trim().to_string())
        })
        .filter(|d| list.contains(d));
    if list.is_empty() {
        return Err("no printer is set up in CUPS (http://localhost:631 adds one)".into());
    }
    Ok((list, default))
}

/// "all", "3", "2-5", "1,3-4": a CUPS page list, or None when it is not one.
pub fn page_list(text: &str, count: usize) -> Option<Option<String>> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("all") {
        return Some(None);
    }
    crate::pdfpages::parse_range(t, count)?;
    Some(Some(t.replace(' ', "")))
}

/// Send `file` to `printer`: `copies` of the pages in `range` (None: all).
pub fn print(
    file: &Path,
    printer: &str,
    range: Option<&str>,
    copies: u32,
) -> Result<String, String> {
    let mut cmd = Command::new("lp");
    cmd.args(["-d", printer, "-n", &copies.clamp(1, 99).to_string()]);
    if let Some(r) = range {
        cmd.args(["-P", r]);
    }
    let out = cmd
        .arg("--")
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| "printing needs CUPS (lp), which is not installed".to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err
            .lines()
            .next()
            .unwrap_or("lp failed")
            .trim_start_matches("lp: ")
            .to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

// ------------------------------------------------------------ redaction

/// The DPI redacted pages are drawn at.
pub const REDACT_DPI: u32 = 200;

/// True redaction: each page with an area to remove is drawn as a picture
/// (Poppler), the areas are painted black in it, and the page becomes that
/// picture alone. The page's text, pictures, drawings, annotations, form
/// fields and the document's structure tree (which can hold text too) are
/// dropped, and the copy is written whole (not as an update), so nothing
/// of the old page is left in the file. Returns the pages (1-based) that
/// became pictures.
pub fn redact(
    src: &Path,
    dst: &Path,
    pages: &[Page],
    areas: &[(usize, [f64; 4])],
) -> Result<Vec<usize>, String> {
    let mut doc = Document::load(src).map_err(|e| format!("cannot read the PDF: {e}"))?;
    if doc.is_encrypted() {
        return Err("the PDF is encrypted".into());
    }
    let page_ids = doc.get_pages();
    let mut affected: Vec<usize> = areas.iter().map(|a| a.0).collect();
    affected.sort_unstable();
    affected.dedup();
    let mut gone_annots: Vec<ObjectId> = Vec::new();
    let mut gone_pages: Vec<ObjectId> = Vec::new();
    for &i in &affected {
        let page = *pages.get(i).ok_or("no such page")?;
        let &pid = page_ids.get(&(i as u32 + 1)).ok_or("no such page")?;
        let r = crate::pdf::render(src, i + 1, REDACT_DPI)?;
        let mut rgb = r.rgb;
        let (sw, sh) = page.shown();
        let (fx, fy) = (r.w as f64 / sw, r.h as f64 / sh);
        for (_, b) in areas.iter().filter(|a| a.0 == i) {
            let x0 = ((b[0] * fx).floor() as i64 - 1).clamp(0, r.w as i64) as usize;
            let y0 = ((b[1] * fy).floor() as i64 - 1).clamp(0, r.h as i64) as usize;
            let x1 = ((b[2] * fx).ceil() as i64 + 1).clamp(0, r.w as i64) as usize;
            let y1 = ((b[3] * fy).ceil() as i64 + 1).clamp(0, r.h as i64) as usize;
            for y in y0..y1 {
                let row = y * r.w as usize * 3;
                rgb[row + x0 * 3..row + x1 * 3].fill(0);
            }
        }
        let image = doc.add_object(
            Stream::new(
                dictionary! {
                    "Type" => "XObject", "Subtype" => "Image",
                    "Width" => r.w as i64, "Height" => r.h as i64,
                    "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
                    "Filter" => "FlateDecode",
                },
                crate::pdf::deflate(&rgb),
            )
            .with_compression(false),
        );
        let content = doc.add_object(Stream::new(
            dictionary! {},
            format!("q {sw:.4} 0 0 {sh:.4} 0 0 cm /NevRedacted Do Q").into_bytes(),
        ));
        let Ok(Object::Dictionary(pd)) = doc.get_object_mut(pid) else {
            return Err(format!("page {} is not a page", i + 1));
        };
        if let Ok(a) = pd.get(b"Annots") {
            let arr = match a {
                Object::Array(a) => a.clone(),
                _ => Vec::new(),
            };
            gone_annots.extend(arr.iter().filter_map(|o| o.as_reference().ok()));
            if let Object::Reference(r) = a {
                gone_annots.push(*r);
            }
        }
        for k in [
            &b"Annots"[..],
            b"CropBox",
            b"TrimBox",
            b"BleedBox",
            b"ArtBox",
            b"StructParents",
            b"Thumb",
            b"PieceInfo",
            b"B",
            b"AA",
            b"Metadata",
            b"Group",
        ] {
            pd.remove(k);
        }
        pd.set(
            "MediaBox",
            vec![
                0.into(),
                0.into(),
                Object::Real(sw as f32),
                Object::Real(sh as f32),
            ],
        );
        pd.set("Rotate", 0);
        pd.set("Contents", content);
        pd.set(
            "Resources",
            dictionary! { "XObject" => dictionary! { "NevRedacted" => image } },
        );
        gone_pages.push(pid);
    }
    // An array of annotations kept in its own object: resolve the members.
    let mut extra = Vec::new();
    for id in &gone_annots {
        if let Ok(Object::Array(a)) = doc.get_object(*id) {
            extra.extend(a.iter().filter_map(|o| o.as_reference().ok()));
        }
    }
    gone_annots.extend(extra);
    if !gone_pages.is_empty() {
        drop_fields(&mut doc, &gone_annots, &gone_pages);
        if let Ok(cat) = doc.catalog_mut() {
            cat.remove(b"StructTreeRoot");
            cat.remove(b"MarkInfo");
        }
    }
    doc.prune_objects();
    doc.compress();
    save_atomic(&mut doc, dst)?;
    Ok(affected.into_iter().map(|i| i + 1).collect())
}

/// Leave out of the form every field (or widget) that was on a redacted
/// page: its value could hold the text.
fn drop_fields(doc: &mut Document, annots: &[ObjectId], pages: &[ObjectId]) {
    let on_page = |doc: &Document, id: ObjectId| -> bool {
        annots.contains(&id)
            || doc
                .get_dictionary(id)
                .ok()
                .and_then(|d| d.get(b"P").ok())
                .and_then(|p| p.as_reference().ok())
                .is_some_and(|p| pages.contains(&p))
    };
    // Fields whose widgets (or whose own widget) were on such a page.
    fn walk(
        doc: &Document,
        list: &[Object],
        gone: &dyn Fn(&Document, ObjectId) -> bool,
        out: &mut Vec<ObjectId>,
    ) {
        for o in list {
            let Ok(id) = o.as_reference() else { continue };
            let kids = doc
                .get_dictionary(id)
                .ok()
                .and_then(|d| d.get(b"Kids").ok())
                .and_then(|k| match k {
                    Object::Array(a) => Some(a.clone()),
                    Object::Reference(r) => doc
                        .get_object(*r)
                        .ok()
                        .and_then(|o| o.as_array().ok().cloned()),
                    _ => None,
                });
            match kids {
                Some(k) if !k.is_empty() => {
                    let mut sub = Vec::new();
                    walk(doc, &k, gone, &mut sub);
                    if sub.len() == k.len() {
                        out.push(id);
                    }
                    out.extend(sub);
                }
                _ => {
                    if gone(doc, id) {
                        out.push(id);
                    }
                }
            }
        }
    }
    let Some(form_ref) = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .cloned()
    else {
        return;
    };
    let fields = match &form_ref {
        Object::Reference(r) => doc
            .get_dictionary(*r)
            .ok()
            .and_then(|d| d.get(b"Fields").ok())
            .cloned(),
        Object::Dictionary(d) => d.get(b"Fields").ok().cloned(),
        _ => None,
    };
    let list = match fields {
        Some(Object::Array(a)) => a,
        Some(Object::Reference(r)) => doc
            .get_object(r)
            .ok()
            .and_then(|o| o.as_array().ok().cloned())
            .unwrap_or_default(),
        _ => return,
    };
    let mut gone = Vec::new();
    walk(doc, &list, &on_page, &mut gone);
    if gone.is_empty() {
        return;
    }
    let keep =
        |a: &mut Vec<Object>| a.retain(|o| o.as_reference().map_or(true, |r| !gone.contains(&r)));
    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    for id in ids {
        if let Some(Object::Dictionary(d)) = doc.objects.get_mut(&id) {
            if let Ok(Object::Array(k)) = d.get_mut(b"Kids") {
                keep(k);
            }
            if let Ok(Object::Array(k)) = d.get_mut(b"Fields") {
                keep(k);
            }
        }
    }
    if let Ok(cat) = doc.catalog_mut() {
        if let Ok(Object::Dictionary(f)) = cat.get_mut(b"AcroForm") {
            if let Ok(Object::Array(k)) = f.get_mut(b"Fields") {
                keep(k);
            }
        }
    }
    for id in gone {
        doc.objects.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Vec<Page> {
        vec![Page {
            x0: 0.0,
            y0: 0.0,
            x1: 300.0,
            y1: 400.0,
            rot: 0,
        }]
    }

    #[test]
    fn pictures_make_a_pdf_and_it_gets_smaller() {
        let dir = Scratch::new("test-topdf").unwrap();
        let a = dir.0.join("a.png");
        let b = dir.0.join("b.jpg");
        let mut big = image::RgbImage::new(3000, 2000);
        for (x, y, p) in big.enumerate_pixels_mut() {
            *p = image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x ^ y) % 256) as u8]);
        }
        big.save(&a).unwrap();
        image::RgbImage::from_pixel(400, 600, image::Rgb([20, 120, 220]))
            .save(&b)
            .unwrap();
        let pdf = dir.0.join("both.pdf");
        assert_eq!(images_to_pdf(&[a, b], &pdf).unwrap(), 2);
        let info = crate::pdf::info(&pdf).unwrap();
        assert_eq!(info.pages.len(), 2);
        let small = dir.0.join("small.pdf");
        let r = compress(&pdf, &small).unwrap();
        assert_eq!(r.images, 1);
        assert!(r.after < r.before, "{r:?}");
        assert_eq!(crate::pdf::info(&small).unwrap().pages.len(), 2);
        let pics = pdf_to_images(&small, &dir.0.join("out"), "both", true, 30).unwrap();
        assert_eq!(pics.len(), 2);
        assert!(pics.iter().all(|p| p.exists()));
    }

    #[test]
    fn ocr_makes_a_scan_searchable() {
        if ocr_langs().is_err() {
            eprintln!("no tesseract with swe or eng: skipped");
            return;
        }
        let dir = Scratch::new("test-ocr").unwrap();
        // A "scan": a picture of words, with no text in the PDF.
        let png = dir.0.join("scan.png");
        let st = std::process::Command::new("magick")
            .args([
                "-size",
                "1200x400",
                "xc:white",
                "-fill",
                "black",
                "-pointsize",
                "72",
            ])
            .args(["-annotate", "+60+200", "Invoice number 4711"])
            .arg(&png)
            .status();
        if !st.is_ok_and(|s| s.success()) {
            eprintln!("no ImageMagick to draw the scan: skipped");
            return;
        }
        let scan = dir.0.join("scan.pdf");
        images_to_pdf(&[png], &scan).unwrap();
        let info = crate::pdf::info(&scan).unwrap();
        let out = dir.0.join("found.pdf");
        let r = ocr(&scan, &out, &info.pages, &mut |_, _| {}).unwrap();
        assert_eq!(r.read, vec![1]);
        let text = std::process::Command::new("pdftotext")
            .arg(&out)
            .arg("-")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&text.stdout).to_lowercase();
        assert!(text.contains("invoice") && text.contains("4711"), "{text}");
        // Read again: the page has text now and is left alone.
        let again = ocr(&out, &dir.0.join("again.pdf"), &info.pages, &mut |_, _| {}).unwrap();
        assert!(again.read.is_empty());
    }

    #[test]
    fn a_password_locks_and_opens_a_copy() {
        let dir = std::env::temp_dir().join(format!("nev-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.pdf");
        crate::annots::tests::make(&f, 0);
        let locked = dir.join("locked.pdf");
        encrypt(&f, &locked, "hemligt ord").unwrap();
        let raw = std::fs::read(&locked).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"Secret"), "plain text left");
        let open = dir.join("open.pdf");
        assert_eq!(
            decrypt_to(&locked, "", &open).unwrap(),
            Locked::NeedPassword
        );
        assert_eq!(
            decrypt_to(&locked, "wrong", &open).unwrap(),
            Locked::NeedPassword
        );
        assert_eq!(
            decrypt_to(&locked, "hemligt ord", &open).unwrap(),
            Locked::Open
        );
        let d = Document::load(&open).unwrap();
        assert!(!d.is_encrypted());
        let p = d.get_pages()[&1];
        let c = String::from_utf8_lossy(&d.get_page_content(p)).to_string();
        assert!(c.contains("Secret name here"), "{c}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cups_page_lists() {
        assert_eq!(page_list("all", 5), Some(None));
        assert_eq!(page_list("", 5), Some(None));
        assert_eq!(page_list("2-3, 5", 5), Some(Some("2-3,5".into())));
        assert_eq!(page_list("9", 5), None);
        assert_eq!(page_list("x", 5), None);
    }

    #[test]
    fn redaction_drops_the_page_content() {
        // Without Poppler (unit tests) only the structure is checked when
        // pdftoppm is missing; the end-to-end test checks the text.
        if Command::new("pdftoppm").arg("-v").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("nev-redact-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.pdf");
        crate::annots::tests::make(&f, 0);
        let out = dir.join("r.pdf");
        let done = redact(&f, &out, &page(), &[(0, [18.0, 26.0, 70.0, 44.0])]).unwrap();
        assert_eq!(done, vec![1]);
        let d = Document::load(&out).unwrap();
        let p = d.get_pages()[&1];
        let c = String::from_utf8_lossy(&d.get_page_content(p)).to_string();
        assert!(!c.contains("Secret") && c.contains("NevRedacted Do"), "{c}");
        let raw = std::fs::read(&out).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"Secret"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
