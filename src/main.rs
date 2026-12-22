//! NIRUEDITVIEW: pictures and PDFs for NIRUX. A fast viewer with a gallery
//! and a slideshow, simple picture edits, and signatures, text and dates
//! put on PDFs. Saved changes go to a copy unless you ask otherwise.
mod annots;
mod app;
mod batch;
mod canvas;
mod cli;
mod details;
mod detect;
mod files;
mod fill;
mod fonts;
mod formats;
mod forms;
mod jobs;
mod keymap;
mod panels;
mod pdf;
mod pdfedit;
mod pdfmodel;
mod pdfops;
mod pdfpages;
mod pdftext;
mod pdftools;
mod picture;
mod state;
mod text;
mod theme;
mod ui;
mod x;

use std::process::ExitCode;

const HELP: &str = "\
nirueditview [FILE|FOLDER]...   show pictures and PDFs (a folder opens its gallery)
nirueditview --batch FILE...    the batch panel for these pictures
nirueditview COMMAND ...        batch, topdf, pages, ocr, compress, lock, redact,
                                print (nirueditview COMMAND --help)
nirueditview --version

Keys: ? in the window. Pictures: arrows turn, G gallery, S slideshow, R rotate,
C crop, P pen, X pixelate, L light, Shift+L colour, Shift+A auto-enhance,
D detail, W watermark, Shift+F frame, Shift+C colour picker, E save as,
Ctrl+L a copy without location, Shift+W wallpaper, Ctrl+S saves a copy;
gallery: M marks, B batch. PDF: S signature, T text, D date, H highlight,
U underline, Shift+X strike out, N note, Shift+D draw, R redact, A notes,
B outline, 2 two pages, M tools (OCR, smaller, password, pictures), Ctrl+P
print, Ctrl+F find, E fill in the form, P pages, Ctrl+S saves a copy. The
original is kept unless you choose Ctrl+Shift+S (pictures).";

fn main() -> ExitCode {
    let started = std::time::Instant::now();
    nirukit::app::init("nirueditview");
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Some("-V" | "--version" | "version") => {
            println!("nirueditview {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some(cmd) if cli::is_command(cmd) => {
            return match cli::run(cmd, &args[1..]) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("nirueditview: {e}");
                    ExitCode::FAILURE
                }
            };
        }
        _ => {}
    }
    let batch = args.iter().any(|a| a == "--batch");
    let paths: Vec<std::path::PathBuf> = args
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(|a| {
            // A file:// address from a file manager.
            if a.starts_with("file://") {
                nirukit::clip::parse_uri_list(a.as_bytes())
                    .0
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| a.into())
            } else {
                a.into()
            }
        })
        .collect();
    match app::run(paths, batch, started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nirueditview: {e}");
            ExitCode::FAILURE
        }
    }
}
