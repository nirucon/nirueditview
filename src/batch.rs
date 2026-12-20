//! Many pictures at once: resize, convert (format and quality), rename by
//! a pattern, leave out the location (and the other camera details), turn
//! upright. The originals are never touched unless that is asked for:
//! by default the results go to a new folder beside them
//! (`batch-2026-12-20-1532`), so undoing is removing that folder. The same
//! work is behind the gallery's batch panel and `nirueditview batch`.
use crate::picture;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// A new folder beside the first file.
    NewFolder,
    /// Beside each original, as `name-edited.jpg` (never over a file).
    Beside,
    /// A folder of your choice.
    Folder(PathBuf),
    /// Over the originals (only the same name and format).
    Replace,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    /// "50%", "1920x1080" (fits within), "1920" (width).
    pub resize: Option<String>,
    /// A format and a JPEG quality: ("jpg", 85), ("png", _), ("webp", _).
    pub format: Option<(&'static str, u8)>,
    /// A name pattern: `{name}` the old name, `{n}` the count (`{n:3}`
    /// with three digits), `{date}` the day it was taken.
    pub rename: Option<String>,
    pub strip_location: bool,
    /// Turned photos (EXIF orientation) are written again with the pixels
    /// upright, for programs that do not read the orientation.
    pub upright: bool,
    pub out: Out,
}

impl Default for Spec {
    fn default() -> Self {
        Spec {
            resize: None,
            format: None,
            rename: None,
            strip_location: false,
            upright: false,
            out: Out::NewFolder,
        }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub written: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    pub folder: Option<PathBuf>,
}

/// The size a picture becomes: "50%", "WxH" (fits within, never larger),
/// or a width.
pub fn target_size(spec: &str, w: u32, h: u32) -> Option<(u32, u32)> {
    let t = spec.trim().to_ascii_lowercase().replace(' ', "");
    if let Some((a, b)) = t.split_once('x') {
        let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
        if a < 1.0 || b < 1.0 {
            return None;
        }
        let s = (a / w as f64).min(b / h as f64).min(1.0);
        return Some((
            ((w as f64 * s).round() as u32).max(1),
            ((h as f64 * s).round() as u32).max(1),
        ));
    }
    picture::parse_size(&t, w, h)
}

/// The day a picture was taken (EXIF), else the day the file was last
/// changed: `2026-12-20`.
fn day_of(path: &Path, facts: Option<&picture::Facts>) -> String {
    if let Some(t) = facts.and_then(|f| f.taken.as_ref()) {
        let d: String = t.chars().take(10).collect::<String>().replace(':', "-");
        if d.len() == 10 && d.chars().filter(|c| c.is_ascii_digit()).count() == 8 {
            return d;
        }
    }
    let secs = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    unsafe {
        let t = secs as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!(
            "{:04}-{:02}-{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday
        )
    }
}

/// A name from the pattern, without the extension.
pub fn name_from(pattern: &str, stem: &str, n: usize, day: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('}') else {
            out.push_str(&rest[i..]);
            rest = "";
            break;
        };
        let tok = &rest[i + 1..i + j];
        match tok {
            "name" => out.push_str(stem),
            "date" => out.push_str(day),
            "n" => out.push_str(&n.to_string()),
            t if t.starts_with("n:") => {
                let w: usize = t[2..].parse().unwrap_or(1).min(9);
                out.push_str(&format!("{n:0w$}"));
            }
            _ => out.push_str(&rest[i..i + j + 1]),
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    let clean: String = out
        .chars()
        .map(|c| if c == '/' || c == '\0' { '-' } else { c })
        .collect();
    let clean = clean.trim().trim_start_matches('.').to_string();
    if clean.is_empty() {
        stem.to_string()
    } else {
        clean
    }
}

fn free_name(dir: &Path, stem: &str, ext: &str, taken: &[PathBuf]) -> PathBuf {
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        let p = dir.join(name);
        if !p.exists() && !taken.contains(&p) {
            return p;
        }
        n += 1;
    }
}

/// The folder for `Out::NewFolder`: `batch-YYYY-MM-DD-HHMM` beside `near`.
pub fn new_folder(near: &Path) -> PathBuf {
    let dir = near.parent().unwrap_or(Path::new("."));
    let stamp = unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!(
            "batch-{:04}-{:02}-{:02}-{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        )
    };
    crate::pdfops::free_dir(dir, &stamp)
}

/// What the format of a file is called when it is written.
fn kind(path: &Path) -> &'static str {
    match picture::ext(path).as_deref() {
        Some("jpg" | "jpeg" | "jpe" | "jfif") => "jpg",
        Some("png") => "png",
        Some("webp") => "webp",
        Some("gif") => "gif",
        Some("bmp") => "bmp",
        Some("tif" | "tiff") => "tiff",
        _ => "jpg",
    }
}

/// Do `spec` to every file, in order. `progress(done, total, file)` is
/// called before each file and once at the end; it returns false to stop.
pub fn run(
    files: &[PathBuf],
    spec: &Spec,
    progress: &mut dyn FnMut(usize, usize, &Path) -> bool,
) -> Report {
    let mut report = Report::default();
    if files.is_empty() {
        return report;
    }
    if spec.out == Out::Replace && (spec.rename.is_some() || spec.format.is_some()) {
        report.failed.push((
            files[0].clone(),
            "replacing the originals keeps their names and formats; leave out rename and format"
                .into(),
        ));
        return report;
    }
    let folder = match &spec.out {
        Out::NewFolder => Some(new_folder(&files[0])),
        Out::Folder(p) => Some(p.clone()),
        _ => None,
    };
    if let Some(f) = &folder {
        if let Err(e) = std::fs::create_dir_all(f) {
            report.failed.push((f.clone(), e.to_string()));
            return report;
        }
    }
    report.folder = folder.clone();
    let total = files.len();
    for (i, src) in files.iter().enumerate() {
        if !progress(i, total, src) {
            break;
        }
        match one(src, i + 1, spec, folder.as_deref(), &report.written) {
            Ok(p) => report.written.push(p),
            Err(e) => report.failed.push((src.clone(), e)),
        }
    }
    progress(total, total, Path::new(""));
    report
}

fn one(
    src: &Path,
    n: usize,
    spec: &Spec,
    folder: Option<&Path>,
    taken: &[PathBuf],
) -> Result<PathBuf, String> {
    if !picture::is_picture(src) {
        return Err("not a picture".into());
    }
    let read_only = picture::read_only(src);
    let (ext, quality) = match spec.format {
        Some((e, q)) => (e, q),
        None => (kind(src), 92),
    };
    let orientation = picture::orientation_of(src);
    let needs_pixels = spec.resize.is_some()
        || spec.format.is_some_and(|(e, _)| e != kind(src))
        || read_only
        || (spec.upright && orientation != 1);
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "picture".into());
    let mut facts = None;
    let pic = if needs_pixels || spec.rename.as_deref().is_some_and(|r| r.contains("{date}")) {
        let p = picture::load(src)?;
        facts = Some(p.facts.clone());
        Some(p)
    } else {
        None
    };
    let name = match &spec.rename {
        Some(pat) => name_from(pat, &stem, n, &day_of(src, facts.as_ref())),
        None => stem.clone(),
    };
    let dst = match (&spec.out, folder) {
        (Out::Replace, _) => src.to_path_buf(),
        (_, Some(dir)) => free_name(dir, &name, ext, taken),
        _ => {
            let dir = src.parent().unwrap_or(Path::new("."));
            let base = if spec.rename.is_some() {
                name.clone()
            } else {
                format!("{name}-edited")
            };
            free_name(dir, &base, ext, taken)
        }
    };
    if !needs_pixels {
        // Same pixels: copied as they are, or without the camera details
        // (no quality lost); a turned photo stays upright either way.
        let r = if spec.strip_location {
            let img = match &pic {
                Some(p) => p.image.clone(),
                None => picture::load(src)?.image,
            };
            picture::save_private(src, &img, &dst)
        } else if dst == src {
            Ok(())
        } else {
            std::fs::copy(src, &dst)
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        return r.map(|_| dst);
    }
    let mut img = match pic {
        Some(p) => p.image,
        None => picture::load(src)?.image,
    };
    if let Some(sz) = &spec.resize {
        let (w, h) = img.dimensions();
        let (nw, nh) = target_size(sz, w, h).ok_or_else(|| format!("not a size: {sz}"))?;
        if (nw, nh) != (w, h) {
            img = picture::resize(&img, nw, nh);
        }
    }
    // Written anew from upright pixels: no EXIF goes along, so the location
    // is left out whatever was chosen, and the picture is upright.
    let tmp = dst.with_file_name(format!(
        ".{}.batch",
        dst.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let tmp = tmp.with_extension(ext);
    picture::save_with(&img, &tmp, quality)?;
    std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_pattern() {
        assert_eq!(name_from("{name}", "IMG_1", 3, "2026-12-20"), "IMG_1");
        assert_eq!(name_from("trip-{n:3}", "IMG_1", 7, "d"), "trip-007");
        assert_eq!(
            name_from("{date} {n}", "x", 12, "2026-12-20"),
            "2026-12-20 12"
        );
        assert_eq!(name_from("a/b{nope}", "x", 1, "d"), "a-b{nope}");
        assert_eq!(name_from("", "x", 1, "d"), "x");
    }

    #[test]
    fn sizes_fit_within() {
        assert_eq!(target_size("1920x1080", 4000, 3000), Some((1440, 1080)));
        assert_eq!(target_size("1920x1080", 800, 600), Some((800, 600)));
        assert_eq!(target_size("50%", 800, 600), Some((400, 300)));
        assert_eq!(target_size("1000", 4000, 3000), Some((1000, 750)));
        assert_eq!(target_size("x", 10, 10), None);
    }

    #[test]
    fn a_batch_writes_a_new_folder_and_keeps_the_originals() {
        let dir = std::env::temp_dir().join(format!("nev-batch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.png");
        let b = dir.join("b.png");
        for p in [&a, &b] {
            picture::save(
                &image::RgbaImage::from_pixel(400, 200, image::Rgba([10, 20, 30, 255])),
                p,
            )
            .unwrap();
        }
        let before = std::fs::read(&a).unwrap();
        let spec = Spec {
            resize: Some("50%".into()),
            format: Some(("jpg", 80)),
            rename: Some("x-{n:2}".into()),
            ..Spec::default()
        };
        let mut calls = 0;
        let r = run(&[a.clone(), b.clone()], &spec, &mut |_, _, _| {
            calls += 1;
            true
        });
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert_eq!(calls, 3);
        let folder = r.folder.unwrap();
        assert!(folder
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("batch-"));
        assert_eq!(
            r.written,
            vec![folder.join("x-01.jpg"), folder.join("x-02.jpg")]
        );
        let img = image::open(&r.written[0]).unwrap();
        assert_eq!((img.width(), img.height()), (200, 100));
        assert_eq!(std::fs::read(&a).unwrap(), before);
        // Beside the originals: never over a file.
        let spec = Spec {
            out: Out::Beside,
            ..Spec::default()
        };
        let r = run(std::slice::from_ref(&a), &spec, &mut |_, _, _| true);
        assert_eq!(r.written, vec![dir.join("a-edited.png")]);
        let r = run(std::slice::from_ref(&a), &spec, &mut |_, _, _| true);
        assert_eq!(r.written, vec![dir.join("a-edited-2.png")]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
