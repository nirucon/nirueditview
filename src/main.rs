//! NIRUEDITVIEW: pictures and PDFs for NIRUX. A fast viewer with a gallery
//! and a slideshow, simple picture edits, and signatures, text and dates
//! put on PDFs. Saved changes go to a copy unless you ask otherwise.
mod app;
mod canvas;
mod files;
mod forms;
mod jobs;
mod keymap;
mod pdf;
mod pdfpages;
mod pdftext;
mod pdftools;
mod picture;
mod text;
mod theme;
mod ui;
mod x;

use std::process::ExitCode;

const HELP: &str = "\
nirueditview [FILE|FOLDER]...   show pictures and PDFs (a folder opens its gallery)
nirueditview --version

Keys: ? in the window. Pictures: arrows turn, G gallery, S slideshow, R rotate,
C crop, P pen, X pixelate, L light, Z straighten, E save as, Ctrl+L a copy
without location, Shift+W wallpaper, Ctrl+S saves a copy. PDF: S signature,
T text, D date, Ctrl+F find, Shift+drag and Ctrl+C copy text, E fill in the
form, P pages, Ctrl+S saves a copy. The original is kept unless you choose
Ctrl+Shift+S (pictures).";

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
        _ => {}
    }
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
    match app::run(paths, started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nirueditview: {e}");
            ExitCode::FAILURE
        }
    }
}
