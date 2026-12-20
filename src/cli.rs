//! The tools without the window: `nirueditview batch`, `topdf`, `pages`,
//! `ocr`, `compress`, `lock`, `redact` and `print`. Each writes a new file
//! (or folder) and prints where; the original is never changed (`batch
//! --replace` excepted).
use crate::batch::{self, Out, Spec};
use crate::{pdf, pdfops, pdftext, picture};
use std::path::{Path, PathBuf};

pub const HELP: &str = "\
nirueditview batch [OPTIONS] FILE|FOLDER...   many pictures at once
    --resize 50%|1920x1080|1920   (WxH fits within; a number is the width)
    --format jpg|png|webp  --quality 1-100
    --rename PATTERN       {name} {n} {n:3} {date}
    --strip-location       leave out GPS and camera details
    --upright              write turned photos with upright pixels
    --out DIR | --beside | --replace
                           default: a new folder batch-DATE beside the files
nirueditview topdf PICTURE... [-o OUT.pdf]    one PDF, a page per picture
nirueditview pages FILE.pdf [--jpg] [--dpi N] every page as a picture
nirueditview ocr FILE.pdf [-o OUT.pdf]        make a scan searchable (Tesseract)
nirueditview compress FILE.pdf [-o OUT.pdf]   a smaller copy
nirueditview lock FILE.pdf [-o OUT.pdf]       a copy with a password (read from stdin)
nirueditview redact FILE.pdf --find TEXT... [--box PAGE:X0,Y0,X1,Y1]... [-o OUT.pdf]
                           remove text for real (the pages become pictures)
nirueditview print FILE [--printer NAME] [--pages 1-3] [--copies N]";

pub fn is_command(a: &str) -> bool {
    matches!(
        a,
        "batch" | "topdf" | "pages" | "ocr" | "compress" | "lock" | "redact" | "print"
    )
}

struct Args {
    items: Vec<String>,
    opts: Vec<(String, Option<String>)>,
}

/// Options that take a value.
const VALUED: &[&str] = &[
    "--resize",
    "--format",
    "--quality",
    "--rename",
    "--out",
    "-o",
    "--dpi",
    "--find",
    "--box",
    "--printer",
    "--pages",
    "--copies",
];

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        items: Vec::new(),
        opts: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(x) = it.next() {
        if x == "--" {
            a.items.extend(it.by_ref().cloned());
            break;
        }
        if x.starts_with('-') && x.len() > 1 {
            let (k, v) = match x.split_once('=') {
                Some((k, v)) => (k.to_string(), Some(v.to_string())),
                None if VALUED.contains(&x.as_str()) => (
                    x.clone(),
                    Some(it.next().ok_or(format!("{x} needs a value"))?.clone()),
                ),
                None => (x.clone(), None),
            };
            a.opts.push((k, v));
        } else {
            a.items.push(x.clone());
        }
    }
    Ok(a)
}

impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.opts
            .iter()
            .rev()
            .find(|(n, _)| n == k)
            .and_then(|(_, v)| v.as_deref())
    }
    fn all(&self, k: &str) -> Vec<&str> {
        self.opts
            .iter()
            .filter(|(n, _)| n == k)
            .filter_map(|(_, v)| v.as_deref())
            .collect()
    }
    fn has(&self, k: &str) -> bool {
        self.opts.iter().any(|(n, _)| n == k)
    }
    fn out(&self) -> Option<PathBuf> {
        self.get("-o").or(self.get("--out")).map(PathBuf::from)
    }
}

/// Files and the pictures in folders, in natural order.
fn pictures(items: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for i in items {
        let p = PathBuf::from(i);
        if p.is_dir() {
            out.extend(
                crate::files::list(&p, crate::files::Sort::Name)
                    .into_iter()
                    .filter(|f| picture::is_picture(f)),
            );
        } else {
            out.push(p);
        }
    }
    out
}

fn one_pdf(a: &Args) -> Result<PathBuf, String> {
    match a.items.as_slice() {
        [f] if picture::is_pdf(Path::new(f)) => Ok(PathBuf::from(f)),
        _ => Err("give one PDF".into()),
    }
}

pub fn run(cmd: &str, args: &[String]) -> Result<(), String> {
    let a = parse(args)?;
    if a.has("-h") || a.has("--help") {
        println!("{HELP}");
        return Ok(());
    }
    match cmd {
        "batch" => {
            let files = pictures(&a.items);
            if files.is_empty() {
                return Err("no pictures given".into());
            }
            let format = match a.get("--format") {
                Some(f) => {
                    let q = a.get("--quality").unwrap_or("85");
                    Some(
                        picture::parse_save_as(&format!("{f} {q}"))
                            .ok_or(format!("format: jpg, png or webp (not {f})"))?,
                    )
                }
                None => None,
            };
            let out = if a.has("--replace") {
                Out::Replace
            } else if a.has("--beside") {
                Out::Beside
            } else if let Some(d) = a.out() {
                Out::Folder(d)
            } else {
                Out::NewFolder
            };
            let spec = Spec {
                resize: a.get("--resize").map(String::from),
                format,
                rename: a.get("--rename").map(String::from),
                strip_location: a.has("--strip-location"),
                upright: a.has("--upright"),
                out,
            };
            let r = batch::run(&files, &spec, &mut |i, n, f| {
                if i < n {
                    eprintln!("[{}/{}] {}", i + 1, n, f.display());
                }
                true
            });
            for w in &r.written {
                println!("{}", w.display());
            }
            for (f, e) in &r.failed {
                eprintln!("nirueditview: {}: {e}", f.display());
            }
            if r.failed.is_empty() {
                Ok(())
            } else {
                Err(format!("{} of {} not done", r.failed.len(), files.len()))
            }
        }
        "topdf" => {
            let files = pictures(&a.items);
            if files.is_empty() {
                return Err("no pictures given".into());
            }
            let dst = a.out().unwrap_or_else(|| {
                let first = &files[0];
                let plain = first.with_extension("pdf");
                if plain.exists() {
                    pdf::copy_path(&plain, "pictures")
                } else {
                    plain
                }
            });
            let n = pdfops::images_to_pdf(&files, &dst)?;
            eprintln!("{n} pages");
            println!("{}", dst.display());
            Ok(())
        }
        "pages" => {
            let src = one_pdf(&a)?;
            let dpi: u32 = a
                .get("--dpi")
                .unwrap_or("150")
                .parse()
                .map_err(|_| "--dpi takes a number")?;
            let stem = src
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let dir = a.out().unwrap_or_else(|| {
                pdfops::free_dir(
                    src.parent().unwrap_or(Path::new(".")),
                    &format!("{stem}-pages"),
                )
            });
            let files =
                pdfops::pdf_to_images(&src, &dir, &stem, !a.has("--jpg"), dpi.clamp(30, 600))?;
            for f in files {
                println!("{}", f.display());
            }
            Ok(())
        }
        "ocr" => {
            let src = one_pdf(&a)?;
            let info = pdf::info(&src)?;
            let dst = a
                .out()
                .unwrap_or_else(|| pdf::copy_path(&src, "searchable"));
            let r = pdfops::ocr(&src, &dst, &info.pages, &mut |d, n| {
                eprintln!("read {d} of {n} pages")
            })?;
            if r.read.is_empty() {
                eprintln!("every page has text already; nothing to read");
                return Ok(());
            }
            eprintln!(
                "{} pages read ({}); {} had text",
                r.read.len(),
                r.langs,
                r.had_text
            );
            println!("{}", dst.display());
            Ok(())
        }
        "compress" => {
            let src = one_pdf(&a)?;
            let dst = a.out().unwrap_or_else(|| pdf::copy_path(&src, "smaller"));
            let r = pdfops::compress(&src, &dst)?;
            eprintln!(
                "{} -> {} ({} pictures made smaller)",
                crate::ui::human(r.before),
                crate::ui::human(r.after),
                r.images
            );
            println!("{}", dst.display());
            Ok(())
        }
        "lock" => {
            let src = one_pdf(&a)?;
            let dst = a.out().unwrap_or_else(|| pdf::copy_path(&src, "locked"));
            let mut pw = String::new();
            std::io::stdin()
                .read_line(&mut pw)
                .map_err(|e| e.to_string())?;
            let pw = pw.trim_end_matches(['\n', '\r']);
            pdfops::encrypt(&src, &dst, pw)?;
            println!("{}", dst.display());
            Ok(())
        }
        "redact" => {
            let src = one_pdf(&a)?;
            let info = pdf::info(&src)?;
            let mut areas: Vec<(usize, [f64; 4])> = Vec::new();
            let finds = a.all("--find");
            if !finds.is_empty() {
                let words = pdftext::read(&src)?;
                for f in finds {
                    let hits = pdftext::find(&words, f);
                    if hits.is_empty() {
                        eprintln!("nirueditview: \"{f}\" is not in the text");
                    }
                    for h in hits {
                        areas.extend(h.boxes.into_iter().map(|b| (h.page, b)));
                    }
                }
            }
            for b in a.all("--box") {
                let (p, r) = b.split_once(':').ok_or("--box PAGE:X0,Y0,X1,Y1")?;
                let p: usize = p.parse().map_err(|_| "--box PAGE:X0,Y0,X1,Y1")?;
                let n: Vec<f64> = r.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if n.len() != 4 || p == 0 || p > info.pages.len() {
                    return Err("--box PAGE:X0,Y0,X1,Y1 (points from the top-left corner)".into());
                }
                areas.push((p - 1, [n[0], n[1], n[2], n[3]]));
            }
            if areas.is_empty() {
                return Err("nothing to redact".into());
            }
            let dst = a.out().unwrap_or_else(|| pdf::copy_path(&src, "redacted"));
            let pages = pdfops::redact(&src, &dst, &info.pages, &areas)?;
            let list: Vec<String> = pages.iter().map(|p| p.to_string()).collect();
            eprintln!(
                "{} area{} removed; {} {}",
                areas.len(),
                if areas.len() == 1 { "" } else { "s" },
                if pages.len() == 1 { "page" } else { "pages" },
                if pages.len() == 1 {
                    format!("{} is a picture now", list.join(", "))
                } else {
                    format!("{} are pictures now", list.join(", "))
                }
            );
            println!("{}", dst.display());
            Ok(())
        }
        "print" => {
            let [f] = a.items.as_slice() else {
                return Err("give one file".into());
            };
            let printer = match a.get("--printer") {
                Some(p) => p.to_string(),
                None => {
                    let (list, def) = pdfops::printers()?;
                    def.unwrap_or_else(|| list[0].clone())
                }
            };
            let count = pdf::info(Path::new(f))
                .map(|i| i.pages.len())
                .unwrap_or(9999);
            let range = pdfops::page_list(a.get("--pages").unwrap_or("all"), count)
                .ok_or("--pages: all, 3, 2-5 or 1,4")?;
            let copies: u32 = a
                .get("--copies")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "--copies takes a number")?;
            let id = pdfops::print(Path::new(f), &printer, range.as_deref(), copies)?;
            println!("{id}");
            Ok(())
        }
        _ => Err(format!("unknown command {cmd}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_with_and_without_values() {
        let v: Vec<String> = [
            "a.jpg",
            "--resize",
            "50%",
            "--strip-location",
            "--format=png",
            "b.jpg",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let a = parse(&v).unwrap();
        assert_eq!(a.items, vec!["a.jpg", "b.jpg"]);
        assert_eq!(a.get("--resize"), Some("50%"));
        assert_eq!(a.get("--format"), Some("png"));
        assert!(a.has("--strip-location"));
        assert!(parse(&["--resize".to_string()]).is_err());
    }
}
