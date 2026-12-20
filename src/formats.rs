//! Pictures the image crate does not read, decoded only when such a file is
//! opened (nothing of this runs at start): HEIC, HEIF and AVIF through
//! libheif's `heif-dec` (or the older `heif-convert`), and camera RAW
//! files. A RAW file carries the camera's own finished picture (a JPEG
//! preview, full size on most cameras); that is shown, upright, without any
//! external program. When a file has no preview large enough, LibRaw's
//! `dcraw_emu` (or `simple_dcraw`) develops the raw data.
use image::RgbaImage;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const HEIF_EXT: &[&str] = &["heic", "heif", "avif", "hif"];
pub const RAW_EXT: &[&str] = &[
    "dng", "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "raf", "pef",
    "srw", "x3f", "3fr", "iiq", "erf", "kdc", "dcr", "mrw", "rwl",
];

pub fn is_heif(ext: &str) -> bool {
    HEIF_EXT.contains(&ext)
}

pub fn is_raw(ext: &str) -> bool {
    RAW_EXT.contains(&ext)
}

/// A RAW preview smaller than this (long side) is not good enough to show
/// when LibRaw can develop the file.
const PREVIEW_MIN: u32 = 1200;

fn tool(names: &[&'static str]) -> Option<&'static str> {
    let path = std::env::var_os("PATH")?;
    names
        .iter()
        .copied()
        .find(|n| std::env::split_paths(&path).any(|d| d.join(n).is_file()))
}

/// Decode a HEIC, HEIF or AVIF file with libheif (its primary picture,
/// turned as the file says).
pub fn load_heif(path: &Path) -> Result<RgbaImage, String> {
    let Some(prog) = tool(&["heif-dec", "heif-convert"]) else {
        return Err("HEIC and AVIF need libheif (NIRUX installs it: nirux update)".into());
    };
    let scratch = crate::pdfops::Scratch::new("heif")?;
    let out = scratch.0.join("picture.png");
    let r = Command::new(prog)
        .arg(path)
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .map_err(|e| format!("{prog}: {e}"))?;
    // heif-dec names extra pictures (depth, alpha) picture-1.png ...; the
    // primary is the one asked for, or the first.
    let found = if out.exists() {
        Some(out)
    } else {
        let mut v: Vec<PathBuf> = std::fs::read_dir(&scratch.0)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "png"))
            .collect();
        v.sort();
        v.into_iter().next()
    };
    let Some(file) = found else {
        let err = String::from_utf8_lossy(&r.stderr);
        return Err(err
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("libheif could not read it")
            .to_string());
    };
    let img = image::open(&file).map_err(|e| e.to_string())?;
    Ok(img.into_rgba8())
}

/// A JPEG found inside a file: where it is and how large it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Embedded {
    pub start: usize,
    pub end: usize,
    pub w: u32,
    pub h: u32,
}

/// Every baseline or progressive JPEG in `data` (previews and thumbnails
/// of a RAW file), followed marker by marker so a thumbnail inside a
/// preview's EXIF is not taken for its end.
pub fn embedded_jpegs(data: &[u8]) -> Vec<Embedded> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 4 < data.len() {
        let Some(off) = data[i..].windows(3).position(|w| w == [0xff, 0xd8, 0xff]) else {
            break;
        };
        let start = i + off;
        match follow(data, start) {
            Some(e) => {
                out.push(e);
                i = e.end;
            }
            None => i = start + 2,
        }
    }
    out
}

fn follow(data: &[u8], start: usize) -> Option<Embedded> {
    let mut p = start + 2;
    let mut size = None;
    loop {
        if p + 4 > data.len() || data[p] != 0xff {
            return None;
        }
        let marker = data[p + 1];
        if marker == 0xff {
            p += 1;
            continue;
        }
        let len = u16::from_be_bytes([data[p + 2], data[p + 3]]) as usize;
        if len < 2 {
            return None;
        }
        match marker {
            // Baseline, extended, progressive (Huffman). Lossless (0xc3,
            // raw sensor data) is not a picture to show.
            0xc0..=0xc2 => {
                if p + 9 > data.len() {
                    return None;
                }
                let h = u16::from_be_bytes([data[p + 5], data[p + 6]]) as u32;
                let w = u16::from_be_bytes([data[p + 7], data[p + 8]]) as u32;
                size = Some((w, h));
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return None,
            0xda => {
                let (w, h) = size?;
                // Entropy-coded data: the end is the first 0xFFD9 that is
                // not a stuffed byte or a restart marker.
                let mut q = p + 2 + len;
                while q + 1 < data.len() {
                    if data[q] == 0xff {
                        match data[q + 1] {
                            0xd9 => {
                                return (w > 0 && h > 0).then_some(Embedded {
                                    start,
                                    end: q + 2,
                                    w,
                                    h,
                                })
                            }
                            0x00 | 0xd0..=0xd7 | 0xff => q += 1,
                            // Another marker inside the scans (progressive).
                            _ => {}
                        }
                    }
                    q += 1;
                }
                return None;
            }
            _ => {}
        }
        p += 2 + len;
    }
}

/// The orientation tag (0x0112) of a TIFF-based RAW file's first IFD, also
/// when its magic number is a maker's own (ORF, RW2).
pub fn tiff_orientation(data: &[u8]) -> Option<u16> {
    let le = match data.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |o: usize| -> Option<u16> {
        let b = data.get(o..o + 2)?;
        Some(if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let u32_at = |o: usize| -> Option<u32> {
        let b = data.get(o..o + 4)?;
        Some(if le {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    let ifd = u32_at(4)? as usize;
    let n = u16_at(ifd)? as usize;
    for k in 0..n.min(400) {
        let e = ifd + 2 + k * 12;
        if u16_at(e)? == 0x0112 {
            let v = u16_at(e + 8)?;
            return (1..=8).contains(&v).then_some(v);
        }
    }
    None
}

fn orient(img: image::DynamicImage, o: u16) -> image::DynamicImage {
    match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// What a RAW file shows: its picture and how it was got.
pub struct Raw {
    pub image: RgbaImage,
    pub how: &'static str,
}

/// Open a camera RAW file: the largest preview the camera put in it,
/// upright; LibRaw develops it when there is no large enough preview.
pub fn load_raw(path: &Path) -> Result<Raw, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut previews = embedded_jpegs(&data);
    previews.sort_by_key(|e| std::cmp::Reverse(e.w as u64 * e.h as u64));
    let mut best: Option<image::DynamicImage> = None;
    for e in &previews {
        let bytes = &data[e.start..e.end];
        let Ok(reader) =
            image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg)
                .into_decoder()
        else {
            continue;
        };
        use image::ImageDecoder;
        let mut dec = reader;
        let own = dec.orientation().ok();
        let Ok(img) = image::DynamicImage::from_decoder(dec) else {
            continue;
        };
        let img = match own {
            Some(o) if o != image::metadata::Orientation::NoTransforms => {
                let mut i = img;
                i.apply_orientation(o);
                i
            }
            _ => orient(img, tiff_orientation(&data).unwrap_or(1)),
        };
        best = Some(img);
        break;
    }
    let big = best
        .as_ref()
        .is_some_and(|i| i.width().max(i.height()) >= PREVIEW_MIN);
    if !big {
        if let Some(img) = develop(path) {
            return Ok(Raw {
                image: img.into_rgba8(),
                how: "developed by LibRaw",
            });
        }
    }
    match best {
        Some(img) => Ok(Raw {
            image: img.into_rgba8(),
            how: "the camera's preview",
        }),
        None => Err("no picture found in this RAW file (LibRaw's dcraw_emu develops it; nirux update installs it)".into()),
    }
}

/// Develop a RAW file with LibRaw's sample programs (camera white
/// balance, 8 bits, upright). They write `NAME.ppm` beside the file they
/// are given, so they get a link to it in a private folder.
fn develop(path: &Path) -> Option<image::DynamicImage> {
    let prog = tool(&["dcraw_emu", "simple_dcraw"])?;
    let scratch = crate::pdfops::Scratch::new("raw").ok()?;
    let link = scratch.0.join(path.file_name()?);
    std::os::unix::fs::symlink(std::fs::canonicalize(path).ok()?, &link).ok()?;
    let mut cmd = Command::new(prog);
    if prog == "dcraw_emu" {
        cmd.arg("-w");
    }
    let st = cmd
        .arg(&link)
        .current_dir(&scratch.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    if !st.success() {
        return None;
    }
    let mut ppm = link.clone().into_os_string();
    ppm.push(".ppm");
    image::open(PathBuf::from(ppm)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 100, 50]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80)
            .encode_image(&img)
            .unwrap();
        out
    }

    /// A TIFF-like RAW: header, IFD0 with orientation 6, a small and a
    /// large JPEG preview.
    pub fn fake_raw() -> Vec<u8> {
        let mut d = b"II*\0\x08\0\0\0".to_vec();
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&0x0112u16.to_le_bytes());
        d.extend_from_slice(&3u16.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&6u16.to_le_bytes());
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&[0, 0, 0, 0]);
        d.extend_from_slice(&[0x12; 300]);
        d.extend_from_slice(&jpeg(160, 120));
        d.extend_from_slice(&[0x34; 100]);
        d.extend_from_slice(&jpeg(1600, 1200));
        d.extend_from_slice(&[0x56; 50]);
        d
    }

    #[test]
    fn raw_previews_are_found_and_turned() {
        let d = fake_raw();
        let e = embedded_jpegs(&d);
        assert_eq!(e.len(), 2);
        assert_eq!((e[1].w, e[1].h), (1600, 1200));
        assert_eq!(tiff_orientation(&d), Some(6));
        let dir = std::env::temp_dir().join(format!("nev-raw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("x.nef");
        std::fs::write(&f, &d).unwrap();
        let r = load_raw(&f).unwrap();
        // Upright: orientation 6 turns it a quarter.
        assert_eq!(r.image.dimensions(), (1200, 1600));
        assert_eq!(r.how, "the camera's preview");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_preview_no_picture() {
        assert!(embedded_jpegs(b"II*\0 nothing here \xff\xd8\xff\xe0").is_empty());
    }
}
