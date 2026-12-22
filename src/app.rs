//! The viewer: what is open, how it is shown, and what the keys and the
//! mouse do. Drawing is in `ui.rs`.
use crate::canvas::{Canvas, Rect};
use crate::files::{self, Sort};
use crate::jobs::{Done, Job, Jobs};
use crate::keymap::Act;
use crate::pdftools::{Find, TextSel};
use crate::text::Text;
use crate::x::{keys, Win};
use crate::{annots, forms, pdf, pdfmodel, pdfops, pdfpages, pdftext, picture, state, theme};
use image::RgbaImage;
use nirukit::clip::{self, Offer};
use nirukit::shell::Redraw;
use nirukit::x::{Ext, X};
use nirukit::xdnd::{DropEv, Target};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use x11rb::protocol::xproto::{ButtonPressEvent, KeyButMask};
use x11rb::protocol::Event;

pub struct PicDoc {
    pub path: PathBuf,
    pub image: RgbaImage,
    pub frames: Vec<(RgbaImage, u32)>,
    pub first_delay: u32,
    pub frame: usize,
    pub next_frame: Option<Instant>,
    pub facts: picture::Facts,
    pub undo: Vec<RgbaImage>,
    pub redo: Vec<RgbaImage>,
    pub modified: bool,
    /// Bumped on every change, so the view caches know to redo their work.
    pub generation: u64,
    /// GPS in XMP: looked for when the details are first shown.
    pub xmp_gps: Option<bool>,
}

impl PicDoc {
    /// The frame on screen (the picture itself unless it is animated).
    pub fn shown(&self) -> &RgbaImage {
        if self.frame == 0 || self.frames.is_empty() {
            &self.image
        } else {
            &self.frames[self.frame - 1].0
        }
    }

    fn change(&mut self, next: RgbaImage) {
        let old = std::mem::replace(&mut self.image, next);
        self.undo.push(old);
        if self.undo.len() > 12 {
            self.undo.remove(0);
        }
        self.redo.clear();
        // An edited animation is its first frame from now on.
        self.frames.clear();
        self.frame = 0;
        self.next_frame = None;
        self.modified = true;
        self.generation += 1;
    }
}

pub struct PageRaster {
    pub dpi: u32,
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
}

pub struct PdfDoc {
    pub path: PathBuf,
    /// The file Poppler and lopdf read: the PDF itself, an unlocked copy
    /// of a password-protected one, or the working copy that annotations
    /// are written to (private temporary files, removed when it closes).
    pub src: PathBuf,
    pub info: pdf::Info,
    /// Each page's top and left, in points from the top-left corner of the
    /// first page (two pages side by side share a top).
    pub tops: Vec<f64>,
    pub lefts: Vec<f64>,
    pub total_h: f64,
    /// The width of the widest row of pages.
    pub max_w: f64,
    /// Two pages side by side.
    pub spread: bool,
    pub pages: HashMap<usize, PageRaster>,
    pub stamps: Vec<pdf::Stamp>,
    pub sel: Option<usize>,
    /// The words, read when text is first searched or selected.
    pub words: Option<pdftext::Words>,
    pub words_asked: bool,
    /// The form, read when it is first filled in.
    pub fields: Option<Vec<forms::Field>>,
    /// The pages view: the new order, what to undo, its thumbnails.
    pub plan: Option<pdfpages::Plan>,
    pub plan_undo: Vec<pdfpages::Plan>,
    pub strip: HashMap<(PathBuf, usize), PageRaster>,
    /// Outline, links and annotations, read after the first page is shown.
    pub model: Option<pdfmodel::Model>,
    pub model_asked: bool,
    /// Bumped when `src` changes, so pages drawn before are let go.
    pub gen: u64,
    /// The length of the working copy before each annotation change (cut
    /// back to it to undo), and what was cut (to redo).
    pub hist: Vec<u64>,
    pub redo: Vec<Vec<u8>>,
    /// Areas to remove for real when saved (page, shown points).
    pub redactions: Vec<(usize, [f64; 4])>,
    /// What was done last, to undo in order.
    pub acts: Vec<PdfAct>,
    /// The password the PDF opened with: saved copies get it too.
    pub password: Option<String>,
    pub temps: Vec<PathBuf>,
    /// The page to show once the zoom is known (where it was left).
    pub goto: Option<usize>,
    /// The form is XFA (Adobe's own kind): its fields are not filled here.
    pub xfa: bool,
    /// What was put in before each filling step, to undo; and to redo.
    pub fill_undo: Vec<crate::fill::Snap>,
    pub fill_redo: Vec<crate::fill::Snap>,
    /// What undo took back, to redo in order.
    pub redo_acts: Vec<PdfAct>,
    /// Lines and boxes found on a page (asked for when it is clicked).
    pub targets: HashMap<usize, Vec<crate::detect::Target>>,
    pub targets_asked: std::collections::HashSet<usize>,
    /// A text just started (stamp, page, u, v) waiting for its page's
    /// lines and boxes, to snap onto them.
    pub pending_snap: Option<(usize, usize, f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfAct {
    /// Something filled in, put on, moved or removed (a snapshot).
    Fill,
    Annot,
    Redact,
}

impl Drop for PdfDoc {
    fn drop(&mut self) {
        for t in &self.temps {
            let _ = std::fs::remove_file(t);
        }
    }
}

impl PdfDoc {
    pub const GAP: f64 = 14.0;

    fn new(path: PathBuf, src: PathBuf, info: pdf::Info) -> Self {
        let mut d = Self {
            path,
            src,
            info,
            tops: Vec::new(),
            lefts: Vec::new(),
            total_h: 1.0,
            max_w: 1.0,
            spread: false,
            pages: HashMap::new(),
            stamps: Vec::new(),
            sel: None,
            words: None,
            words_asked: false,
            fields: None,
            plan: None,
            plan_undo: Vec::new(),
            strip: HashMap::new(),
            model: None,
            model_asked: false,
            gen: 1,
            hist: Vec::new(),
            redo: Vec::new(),
            redactions: Vec::new(),
            acts: Vec::new(),
            password: None,
            temps: Vec::new(),
            goto: None,
            xfa: false,
            fill_undo: Vec::new(),
            fill_redo: Vec::new(),
            redo_acts: Vec::new(),
            targets: HashMap::new(),
            targets_asked: Default::default(),
            pending_snap: None,
        };
        d.relayout();
        d
    }

    /// Place the pages: one under the other, or two side by side (the
    /// first page alone on the right, as a book opens).
    pub fn relayout(&mut self) {
        let n = self.info.pages.len();
        let sizes: Vec<(f64, f64)> = self.info.pages.iter().map(|p| p.shown()).collect();
        // Side by side: pages 1 and 2, 3 and 4, ... each pair centred.
        let rows: Vec<Vec<usize>> = if self.spread && n > 1 {
            (0..n)
                .step_by(2)
                .map(|i| (i..(i + 2).min(n)).collect())
                .collect()
        } else {
            (0..n).map(|i| vec![i]).collect()
        };
        let row_w = |r: &[usize]| {
            r.iter().map(|&i| sizes[i].0).sum::<f64>() + Self::GAP * (r.len() as f64 - 1.0)
        };
        let max_w = rows.iter().map(|r| row_w(r)).fold(1.0, f64::max);
        self.tops = vec![0.0; n];
        self.lefts = vec![0.0; n];
        let mut y = 0.0;
        for r in &rows {
            let h = r.iter().map(|&i| sizes[i].1).fold(0.0, f64::max);
            let mut x = (max_w - row_w(r)) / 2.0;
            for &i in r {
                self.tops[i] = y;
                self.lefts[i] = x;
                x += sizes[i].0 + Self::GAP;
            }
            y += h + Self::GAP;
        }
        self.total_h = (y - Self::GAP).max(1.0);
        self.max_w = max_w;
    }

    /// A file this document reads or read (the PDF, an unlocked copy, the
    /// working copy): results for it are still wanted.
    pub fn is_mine(&self, p: &Path) -> bool {
        self.path == p || self.src == p || self.temps.iter().any(|t| t == p)
    }

    pub fn fields_changed(&self) -> bool {
        self.fields
            .as_ref()
            .is_some_and(|f| f.iter().any(|f| f.changed))
    }

    pub fn plan_changed(&self) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|p| !p.untouched(self.info.pages.len()))
    }

    pub fn annotated(&self) -> bool {
        !self.hist.is_empty()
    }

    pub fn modified(&self) -> bool {
        !self.stamps.is_empty()
            || self.fields_changed()
            || self.plan_changed()
            || self.annotated()
            || !self.redactions.is_empty()
    }

    /// A new step: what was undone cannot be redone any more.
    pub fn clear_redo(&mut self) {
        self.fill_redo.clear();
        self.redo_acts.clear();
        self.redo.clear();
    }

    /// Forget what was added, filled in, moved, annotated and marked.
    pub fn discard(&mut self) {
        self.fill_undo.clear();
        self.fill_redo.clear();
        self.redo_acts.clear();
        self.pending_snap = None;
        self.stamps.clear();
        self.sel = None;
        self.fields = None;
        self.plan = None;
        self.plan_undo.clear();
        self.redactions.clear();
        self.acts.clear();
        if let Some(&first) = self.hist.first() {
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&self.src) {
                let _ = f.set_len(first);
            }
            self.hist.clear();
            self.redo.clear();
            self.gen += 1;
            self.pages.clear();
            self.model = None;
            self.model_asked = false;
        }
    }
}

#[allow(clippy::large_enum_variant)]
pub enum Doc {
    Empty(String),
    Loading(PathBuf),
    Pic(PicDoc),
    Pdf(PdfDoc),
}

impl Doc {
    pub fn path(&self) -> Option<&Path> {
        match self {
            Doc::Empty(_) => None,
            Doc::Loading(p) => Some(p),
            Doc::Pic(d) => Some(&d.path),
            Doc::Pdf(d) => Some(&d.path),
        }
    }
    fn modified(&self) -> bool {
        match self {
            Doc::Pic(d) => d.modified,
            Doc::Pdf(d) => d.modified(),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    None,
    Crop,
    Pen,
    Arrow,
    Box,
    Text,
    Blur,
    /// Picture: the colour under the pointer, a click copies it.
    Pick,
    /// PDF: drag over text to mark it.
    Highlight,
    Underline,
    Strike,
    /// PDF: click where a sticky note goes.
    Note,
    /// PDF: freehand ink.
    Draw,
    /// PDF: drag a box over what is removed when saved.
    Redact,
    /// PDF: a click puts a tick, a cross or a dot (into the box there).
    Mark(pdf::Mark),
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::None => "",
            Tool::Crop => "crop: drag, Enter crops",
            Tool::Pen => "pen: draw",
            Tool::Arrow => "arrow: drag",
            Tool::Box => "box: drag",
            Tool::Text => "text: click where it goes",
            Tool::Blur => "pixelate: drag over it",
            Tool::Pick => "colour picker: click copies the colour as #rrggbb",
            Tool::Highlight => "highlight: drag over the text",
            Tool::Underline => "underline: drag over the text",
            Tool::Strike => "strike out: drag over the text",
            Tool::Note => "note: click where it goes",
            Tool::Draw => "draw: freehand ink on the page",
            Tool::Redact => "redact: drag a box over what goes; Ctrl+S removes it for real",
            Tool::Mark(_) => "marks: click a box to tick it",
        }
    }

    pub fn markup(self) -> Option<annots::Markup> {
        match self {
            Tool::Highlight => Some(annots::Markup::Highlight),
            Tool::Underline => Some(annots::Markup::Underline),
            Tool::Strike => Some(annots::Markup::StrikeOut),
            _ => None,
        }
    }

    /// A tool of the PDF annotations (K picks their colour).
    pub fn annotates(self) -> bool {
        matches!(
            self,
            Tool::Highlight | Tool::Underline | Tool::Strike | Tool::Note | Tool::Draw
        )
    }
}

/// Colours of annotations (K): yellow, green, blue, pink, red.
pub const MARKS: [([f64; 3], &str); 5] = [
    ([1.0, 0.86, 0.2], "yellow"),
    ([0.45, 0.85, 0.4], "green"),
    ([0.4, 0.7, 1.0], "blue"),
    ([1.0, 0.5, 0.75], "pink"),
    ([0.9, 0.2, 0.18], "red"),
];

/// Frame colours (Shift+F, Left and Right): white, black, paper, graphite.
pub const FRAMES: [([u8; 3], &str); 4] = [
    ([255, 255, 255], "white"),
    ([0, 0, 0], "black"),
    ([244, 239, 230], "paper"),
    ([40, 40, 44], "graphite"),
];

pub enum Drag {
    None,
    /// A click that may become a pan.
    Press {
        x: i32,
        y: i32,
        ox: f64,
        oy: f64,
        scroll: f64,
    },
    Pan {
        x: i32,
        y: i32,
        ox: f64,
        oy: f64,
        scroll: f64,
    },
    Line(Vec<(f64, f64)>),
    Rect((f64, f64), (f64, f64)),
    Move {
        idx: usize,
        du: f64,
        dv: f64,
    },
    Resize {
        idx: usize,
    },
    Pad,
    /// Choosing text on a PDF (Shift and a drag); the ends are in `text_sel`.
    Select,
    /// Freehand ink on a PDF page (shown points).
    PdfLine {
        page: usize,
        points: Vec<(f64, f64)>,
    },
    /// A box to redact on a PDF page (shown points).
    PdfRect {
        page: usize,
        a: (f64, f64),
        b: (f64, f64),
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum After {
    Open(usize),
    Quit,
    LeavePages,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Resize,
    PicText {
        at: (f64, f64),
    },
    Overwrite,
    Trash,
    Unsaved(After),
    /// A value of my details (its key).
    Detail(&'static str),
    /// A picture to put on a PDF page.
    Picture,
    /// A format and quality to save a picture as.
    SaveAs,
    /// A PDF whose pages go at the end.
    Merge,
    /// Pages saved as a file of their own.
    Extract,
    /// The password of a locked PDF.
    Password {
        retry: bool,
    },
    /// A password for a locked copy, then the same again.
    Lock,
    LockAgain(String),
    /// Remove the redacted areas for real (yes or no).
    Redact,
    /// The text of a new note at a place on a page.
    Note {
        page: usize,
        u: f64,
        v: f64,
    },
    /// The text of a note or the comment of an annotation in the file.
    Comment(lopdf::ObjectId),
    /// The text of a watermark.
    Watermark,
    /// A value of the batch panel (its row).
    BatchValue(usize),
    /// Replace the originals in a batch (yes or no).
    BatchReplace,
}

/// A picture edit shown before it is made: brightness and contrast, or
/// straightening by a small angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Adjust {
    Light {
        brightness: i32,
        contrast: i32,
    },
    Straighten {
        deg: f64,
    },
    /// Saturation (Up Down) and warmth (Left Right).
    Colour {
        sat: i32,
        warm: i32,
    },
    /// Blur below 0, sharpen above.
    Detail {
        amount: i32,
    },
    /// Where (Left Right), how wide (Up Down, % of the width), how strong
    /// (PgUp PgDn, %).
    Watermark {
        place: u8,
        size: u32,
        opacity: u32,
    },
    /// How wide (Up Down, % of the long side) and its colour (Left Right).
    Border {
        width: u32,
        colour: usize,
    },
}

impl Adjust {
    fn clamp(self) -> Self {
        match self {
            Adjust::Straighten { deg } => Adjust::Straighten {
                deg: deg.clamp(-20.0, 20.0),
            },
            Adjust::Colour { sat, warm } => Adjust::Colour {
                sat: sat.clamp(-100, 100),
                warm: warm.clamp(-100, 100),
            },
            Adjust::Detail { amount } => Adjust::Detail {
                amount: amount.clamp(-100, 100),
            },
            Adjust::Watermark {
                place,
                size,
                opacity,
            } => Adjust::Watermark {
                place: place % 5,
                size: size.clamp(5, 90),
                opacity: opacity.clamp(10, 100),
            },
            Adjust::Border { width, colour } => Adjust::Border {
                width: width.clamp(1, 25),
                colour: colour % FRAMES.len(),
            },
            a => a,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Adjust::Light {
                brightness,
                contrast,
            } => format!(
                "Brightness {brightness:+}   contrast {contrast:+}   (Up Down, Left Right, Shift finer, Enter applies)"
            ),
            Adjust::Straighten { deg } => format!(
                "Straighten {deg:+.1}°   (Left Right, Shift finer, Enter applies, Esc cancels)"
            ),
            Adjust::Colour { sat, warm } => format!(
                "Saturation {sat:+}   warmth {warm:+}   (Up Down, Left Right, Shift finer, Enter applies)"
            ),
            Adjust::Detail { amount } => {
                let what = match amount {
                    a if *a < 0 => format!("blur {}", -a),
                    0 => "unchanged".to_string(),
                    a => format!("sharpen {a}"),
                };
                format!("Detail: {what}   (Left blurs, Right sharpens, Shift finer, Enter applies)")
            }
            Adjust::Watermark {
                place,
                size,
                opacity,
            } => format!(
                "Watermark {}, {size}% wide, {opacity}% strong   (Left Right place, Up Down size, PgUp PgDn strength, Enter)",
                picture::WATERMARK_PLACES[*place as usize % 5]
            ),
            Adjust::Border { width, colour } => format!(
                "Frame {width}%, {}   (Up Down width, Left Right colour, Enter applies)",
                FRAMES[*colour % FRAMES.len()].1
            ),
        }
    }
}

fn adjust_hint(a: Adjust) -> &'static str {
    match a {
        Adjust::Light { .. } => {
            "Up and Down: brightness, Left and Right: contrast, Shift finer, 0 resets, Enter applies, Esc cancels"
        }
        Adjust::Straighten { .. } => {
            "Left and Right turn the picture (Shift: finer), line it up with the grid, Enter cuts it straight"
        }
        Adjust::Colour { .. } => {
            "Up and Down: saturation, Left and Right: cooler or warmer, Shift finer, 0 resets, Enter applies, Esc cancels"
        }
        Adjust::Detail { .. } => {
            "Left blurs, Right sharpens (Shift: finer), 0 resets, Enter applies, Esc cancels"
        }
        Adjust::Watermark { .. } => {
            "Left and Right: where, Up and Down: size, PgUp and PgDn: strength, Enter applies, Esc cancels"
        }
        Adjust::Border { .. } => {
            "Up and Down: width, Left and Right: colour, Enter applies, Esc cancels"
        }
    }
}

pub struct Prompt {
    pub ask: Ask,
    pub label: String,
    pub text: String,
    /// A password: shown as dots, never kept after the answer.
    pub secret: bool,
}

pub struct Slides {
    pub every: Duration,
    pub next: Instant,
    pub paused: bool,
    pub was_fullscreen: bool,
}

/// A stamp following the pointer until a click puts it down.
pub struct Placing {
    pub stamp: pdf::Stamp,
}

pub const INKS: [(u32, &str); 5] = [
    (0xe03c31, "red"),
    (0x111111, "black"),
    (0xffffff, "white"),
    (0xf2c12e, "yellow"),
    (0x2f6fdf, "blue"),
];

pub struct App {
    pub win: Win,
    /// The atoms of selections and drag and drop, once the window exists.
    pub ext: Option<Ext>,
    /// A drag over the window (XDND).
    pub drop: Target,
    pub cv: Canvas,
    pub ui: Text,
    pub sans: Text,
    pub pal: theme::Palette,
    pub font_px: f32,
    pub jobs: Jobs,
    pub list: Vec<PathBuf>,
    pub index: usize,
    pub sort: Sort,
    pub doc: Doc,
    /// Decoded neighbours, ready when the page turns.
    pub ready: HashMap<PathBuf, picture::Picture>,
    pub zoom: f64,
    pub fit: bool,
    pub ox: f64,
    pub oy: f64,
    pub scroll: f64,
    pub scaled: Option<(u64, u64, u32, u32, Vec<u32>)>,
    pub full: Option<(u64, Vec<u32>)>,
    pub tool: Tool,
    pub ink: usize,
    pub width: f64,
    pub drag: Drag,
    pub crop: Option<((f64, f64), (f64, f64))>,
    pub prompt: Option<Prompt>,
    pub placing: Option<Placing>,
    pub pad: Option<Vec<Vec<(f64, f64)>>>,
    pub help: bool,
    pub info: bool,
    pub gallery: bool,
    pub gallery_scroll: i32,
    pub thumbs: HashMap<PathBuf, Option<(u32, u32, Vec<u32>)>>,
    pub slides: Option<Slides>,
    pub message: Option<(String, Instant, bool)>,
    pub mouse: (i32, i32),
    pub last_click: Option<(Instant, i32, i32)>,
    pub dirty: bool,
    pub quit: bool,
    pub clip_png: Vec<u8>,
    pub clip_text: String,
    pub find: Option<Find>,
    pub text_sel: Option<TextSel>,
    /// Filling in the PDF's form (E).
    pub form: bool,
    /// Typing into a field or a text on the page.
    pub edit: Option<crate::fill::Edit>,
    /// A small menu (choices, date formats, style, my details, save).
    pub menu: Option<crate::fill::Menu>,
    /// How new text looks, and the date format chosen.
    pub style: crate::fill::Style,
    pub date_fmt: usize,
    /// My details (read when first wanted; kept only on this computer).
    pub my_details: Option<crate::details::Details>,
    /// The fonts of the faces, for the window.
    pub faces: HashMap<crate::fonts::Face, Option<Text>>,
    /// Where the fill bar's buttons and the suggestion chip were drawn.
    pub bar_hits: Vec<(Rect, crate::fill::Btn)>,
    pub suggest_hit: Option<Rect>,
    /// The pad draws initials (else the signature).
    pub pad_initials: bool,
    /// The keysym as typed (AltGr included), for text.
    pub typed: u32,
    /// What a drag of a stamp started from (kept as a step if it moved).
    pub drag_snap: Option<(crate::fill::Snap, f64, f64, f64)>,
    /// Arrows are moving the stamp chosen (one undo step for them all).
    pub nudging: bool,
    /// A pending dead key (´ ` ¨ ^ ~).
    pub dead: Option<u32>,
    /// The pages view of a PDF (P).
    pub pages_view: bool,
    pub page_sel: usize,
    pub strip_scroll: i32,
    pub adjust: Option<Adjust>,
    /// The key tables (NIRUKIT's key standard) for a picture and a PDF;
    /// the help is drawn from them.
    pub keys_pic: nirukit::keys::Keymap<Act>,
    pub keys_pdf: nirukit::keys::Keymap<Act>,
    /// The base font size before the HiDPI scale.
    pub font_base: f32,
    /// The NIRUKIT theme of the last frame (toasts are drawn with it).
    pub kit_theme: nirukit::theme::Theme,
    /// The colour of PDF annotations (MARKS).
    pub mark_ink: usize,
    /// A panel over the view: outline, annotations, recent files, tools,
    /// print, batch.
    pub panel: Option<crate::panels::Panel>,
    /// Work running in the background (OCR, a batch, a smaller copy...).
    pub task: Option<crate::jobs::Task>,
    /// Pictures chosen for a batch (M in the gallery), in order.
    pub marks: Vec<PathBuf>,
    /// Where the link under the pointer goes.
    pub hover: Option<String>,
    /// The colour under the pointer (colour picker) and where.
    pub pick: Option<(u32, i32, i32)>,
    /// The watermark: its text or logo, and the layer drawn from it.
    pub wm_text: String,
    pub wm_logo: Option<RgbaImage>,
    pub wm_layer: Option<RgbaImage>,
    /// Passwords given this session, so a saved copy opens again.
    pub passwords: HashMap<PathBuf, String>,
    /// Where the rows of the panel were drawn (for clicks).
    pub panel_hits: Vec<(Rect, usize)>,
    /// A markup tool's drag ended before the words were read.
    pub pending_markup: bool,
    /// The side panel's width when the view was last fitted.
    pub side_was: i32,
}

impl App {
    pub fn new(paths: Vec<PathBuf>) -> Result<Self, String> {
        let kit = nirukit::theme::load(None);
        let pal = theme::from_kit(&kit.palette);
        let font_px = theme::configured_font_size(&nirukit::theme::config_home()).unwrap_or(13.0);
        let ui = Text::new(kit.font_path.as_deref())?;
        let sans = crate::text::sans().or_else(|_| Text::new(None))?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(2);
        let mut app = Self {
            win: Win {
                title: "NIRUEDITVIEW".into(),
                ..Win::default()
            },
            ext: None,
            drop: Target::new(),
            cv: Canvas::new(800, 600),
            ui,
            sans,
            pal,
            font_px,
            jobs: Jobs::start(threads),
            list: Vec::new(),
            index: 0,
            sort: Sort::Name,
            doc: Doc::Empty("Drop a picture or a PDF here, or open one: nirueditview FILE".into()),
            ready: HashMap::new(),
            zoom: 1.0,
            fit: true,
            ox: 0.0,
            oy: 0.0,
            scroll: 0.0,
            scaled: None,
            full: None,
            tool: Tool::None,
            ink: 0,
            width: 4.0,
            drag: Drag::None,
            crop: None,
            prompt: None,
            placing: None,
            pad: None,
            help: false,
            info: false,
            gallery: false,
            gallery_scroll: 0,
            thumbs: HashMap::new(),
            slides: None,
            message: None,
            mouse: (0, 0),
            last_click: None,
            dirty: true,
            quit: false,
            clip_png: Vec::new(),
            clip_text: String::new(),
            find: None,
            text_sel: None,
            form: false,
            edit: None,
            menu: None,
            style: crate::state::load_style(),
            date_fmt: crate::state::load_date_format(),
            my_details: None,
            faces: HashMap::new(),
            bar_hits: Vec::new(),
            suggest_hit: None,
            pad_initials: false,
            typed: 0,
            drag_snap: None,
            nudging: false,
            dead: None,
            pages_view: false,
            page_sel: 0,
            strip_scroll: 0,
            adjust: None,
            keys_pic: crate::keymap::keymap(false),
            keys_pdf: crate::keymap::keymap(true),
            font_base: font_px,
            kit_theme: kit,
            mark_ink: 0,
            panel: None,
            task: None,
            marks: Vec::new(),
            hover: None,
            pick: None,
            wm_text: String::new(),
            wm_logo: None,
            wm_layer: None,
            passwords: HashMap::new(),
            panel_hits: Vec::new(),
            pending_markup: false,
            side_was: 0,
        };
        let none = paths.is_empty();
        app.open_paths(paths);
        if none {
            app.open_recent();
        }
        Ok(app)
    }

    // ------------------------------------------------------------ files

    /// One file: its folder becomes the list. Several: just those. A folder:
    /// its pictures, in the gallery.
    pub fn open_paths(&mut self, paths: Vec<PathBuf>) {
        let paths: Vec<PathBuf> = paths
            .into_iter()
            .filter_map(|p| std::fs::canonicalize(&p).ok())
            .collect();
        if paths.is_empty() {
            return;
        }
        if paths.len() == 1 {
            let p = &paths[0];
            if p.is_dir() {
                self.list = files::list(p, self.sort);
                self.index = 0;
                if self.list.is_empty() {
                    self.doc = Doc::Empty(format!("No pictures or PDFs in {}", p.display()));
                    self.dirty = true;
                    return;
                }
                self.gallery = true;
                self.load_current();
                return;
            }
            let dir = p
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(files::home);
            self.list = files::list(&dir, self.sort);
            if !self.list.contains(p) {
                self.list.insert(0, p.clone());
            }
            self.index = self.list.iter().position(|q| q == p).unwrap_or(0);
        } else {
            self.list = paths.into_iter().filter(|p| files::shown(p)).collect();
            self.index = 0;
        }
        self.load_current();
    }

    pub fn current(&self) -> Option<&PathBuf> {
        self.list.get(self.index)
    }

    pub fn load_current(&mut self) {
        let Some(path) = self.current().cloned() else {
            self.doc = Doc::Empty("Nothing to show".into());
            self.dirty = true;
            return;
        };
        self.tool = Tool::None;
        self.crop = None;
        self.placing = None;
        self.drag = Drag::None;
        self.find = None;
        self.text_sel = None;
        self.form = false;
        self.edit = None;
        self.menu = None;
        self.pages_view = false;
        self.adjust = None;
        self.scaled = None;
        self.full = None;
        self.fit = true;
        self.scroll = 0.0;
        self.remember_here();
        self.hover = None;
        self.pick = None;
        self.panel = self.panel.take().filter(|p| p.survives_open());
        if picture::is_pdf(&path) {
            self.open_pdf(path.clone(), None);
        } else if let Some(pic) = self.ready.remove(&path) {
            self.doc = Doc::Pic(pic_doc(path.clone(), pic));
        } else {
            self.doc = Doc::Loading(path.clone());
            self.jobs.ask(Job::Picture {
                path: path.clone(),
                preload: false,
            });
        }
        self.win
            .set_title(&format!("{} · NIRUEDITVIEW", name_of(&path)));
        let page = match &self.doc {
            Doc::Pdf(d) => d.goto.unwrap_or(0),
            _ => 0,
        };
        state::remember(&path, page);
        self.preload();
        self.dirty = true;
    }

    /// Open a PDF; one locked with a password is unlocked into a private
    /// temporary copy (asking for the password when it needs one).
    pub fn open_pdf(&mut self, path: PathBuf, password: Option<String>) {
        let goto = state::last_page(&path).filter(|p| *p > 0);
        let name = name_of(&path);
        // Poppler cannot read a PDF locked with a password it was not given.
        let info = match pdf::info(&path) {
            Err(e) if e.to_lowercase().contains("password") => Ok(pdf::Info {
                encrypted: true,
                ..Default::default()
            }),
            r => r,
        };
        match info {
            Ok(info) if info.encrypted => {
                let pw = password
                    .or_else(|| self.passwords.get(&path).cloned())
                    .unwrap_or_default();
                let tmp = pdfops::temp_file("open", "pdf");
                match pdfops::decrypt_to(&path, &pw, &tmp) {
                    Ok(pdfops::Locked::Open) => match pdf::info(&tmp) {
                        Ok(info) => {
                            let mut d = PdfDoc::new(path.clone(), tmp.clone(), info);
                            d.temps.push(tmp);
                            d.goto = goto.filter(|p| *p < d.info.pages.len());
                            if !pw.is_empty() {
                                d.password = Some(pw.clone());
                                self.passwords.insert(path, pw);
                            }
                            self.doc = Doc::Pdf(d);
                        }
                        Err(e) => {
                            let _ = std::fs::remove_file(&tmp);
                            self.doc = Doc::Empty(format!("{name}: {e}"));
                        }
                    },
                    Ok(pdfops::Locked::NeedPassword) => {
                        let retry = !pw.is_empty();
                        self.passwords.remove(&path);
                        self.doc = Doc::Empty(format!("{name} is locked with a password"));
                        let label = if retry {
                            "Wrong password; try again (Esc gives up):".to_string()
                        } else {
                            format!("Password for {name}:")
                        };
                        self.ask(Ask::Password { retry }, &label);
                    }
                    Err(e) => self.doc = Doc::Empty(format!("{name}: {e}")),
                }
            }
            Ok(info) => {
                let mut d = PdfDoc::new(path.clone(), path, info);
                d.goto = goto.filter(|p| *p < d.info.pages.len());
                self.doc = Doc::Pdf(d);
            }
            Err(e) => self.doc = Doc::Empty(format!("{name}: {e}")),
        }
        self.dirty = true;
    }

    /// Keep the page a PDF is on (and the file among the recent ones).
    pub fn remember_here(&self) {
        if let Doc::Pdf(d) = &self.doc {
            state::remember(&d.path, self.current_page(d));
        }
    }

    /// Decode the next and previous pictures now, and forget the rest.
    fn preload(&mut self) {
        let n = self.list.len();
        if n < 2 {
            return;
        }
        let near: Vec<PathBuf> = [1, n - 1, 2]
            .iter()
            .map(|d| self.list[(self.index + d) % n].clone())
            .filter(|p| picture::is_picture(p))
            .collect();
        self.ready.retain(|p, _| near.contains(p));
        self.jobs
            .drop_where(|j| matches!(j, Job::Picture { preload: true, .. }));
        for p in near {
            if !self.ready.contains_key(&p) {
                self.jobs.ask(Job::Picture {
                    path: p,
                    preload: true,
                });
            }
        }
    }

    pub fn go(&mut self, to: usize) {
        if self.list.is_empty() {
            return;
        }
        let to = to.min(self.list.len() - 1);
        if self.doc.modified() {
            self.ask(
                Ask::Unsaved(After::Open(to)),
                "Unsaved changes: S saves a copy, D discards, Esc stays",
            );
            return;
        }
        self.index = to;
        self.load_current();
    }

    pub fn step(&mut self, d: i64) {
        let n = self.list.len() as i64;
        if n == 0 {
            return;
        }
        self.go(((self.index as i64 + d).rem_euclid(n)) as usize);
    }

    pub fn resort(&mut self) {
        self.sort = self.sort.next();
        let cur = self.current().cloned();
        if let Some(dir) = cur.as_ref().and_then(|p| p.parent()) {
            self.list = files::list(dir, self.sort);
        }
        if let Some(c) = cur {
            self.index = self.list.iter().position(|p| *p == c).unwrap_or(0);
        }
        self.flash(&format!("Sorted by {}", self.sort.label()), false);
        self.preload();
    }

    pub fn flash(&mut self, msg: &str, error: bool) {
        self.message = Some((msg.to_string(), Instant::now(), error));
        self.dirty = true;
    }

    pub fn ask(&mut self, ask: Ask, label: &str) {
        let text = match &ask {
            Ask::Resize => "50%".to_string(),
            _ => String::new(),
        };
        self.ask_with(ask, label, text);
    }

    /// A question with an answer already written, to change or keep.
    pub fn ask_with(&mut self, ask: Ask, label: &str, text: String) {
        let secret = matches!(ask, Ask::Password { .. } | Ask::Lock | Ask::LockAgain(_));
        self.prompt = Some(Prompt {
            ask,
            label: label.to_string(),
            text,
            secret,
        });
        self.dirty = true;
    }

    // ------------------------------------------------------------ geometry

    pub fn bar_h(&self) -> i32 {
        if self.win.fullscreen || self.slides.is_some() {
            0
        } else {
            self.ui.size(self.font_px).height + 10
        }
    }

    pub fn view(&self) -> Rect {
        let v = self.full_view();
        let s = self.side_w();
        let b = self.fill_bar_h();
        Rect::new(v.x + s, v.y + b, (v.w - s).max(1), (v.h - b).max(1))
    }

    /// The window between the bars, a side panel included.
    pub fn full_view(&self) -> Rect {
        let b = self.bar_h();
        Rect::new(0, b, self.cv.tile.w, (self.cv.tile.h - 2 * b).max(1))
    }

    /// The width of a side panel (outline, notes, recent files) beside the
    /// document; 0 without one.
    pub fn side_w(&self) -> i32 {
        match &self.panel {
            Some(p) if p.side() && !self.gallery && !self.pages_view => {
                (self.cv.tile.w / 3).clamp(260.min(self.cv.tile.w / 2), 460)
            }
            _ => 0,
        }
    }

    /// Fit the picture or the page width, and centre.
    pub fn refit(&mut self) {
        let v = self.view();
        match &self.doc {
            Doc::Pic(d) => {
                let (iw, ih) = (d.image.width() as f64, d.image.height() as f64);
                if self.fit {
                    self.zoom = (v.w as f64 / iw).min(v.h as f64 / ih).min(1.0);
                    if self.slides.is_some() || self.win.fullscreen {
                        self.zoom = (v.w as f64 / iw).min(v.h as f64 / ih);
                    }
                }
                self.clamp_pan();
            }
            Doc::Pdf(d) => {
                if self.fit {
                    let old = self.zoom;
                    self.zoom = ((v.w as f64 - 40.0) / d.max_w).clamp(0.1, 8.0);
                    // The same place stays in view.
                    if old > 0.0 {
                        self.scroll *= self.zoom / old;
                    }
                }
                if let Some(p) = d.goto {
                    self.scroll = d.tops[p] * self.zoom;
                    if let Doc::Pdf(d) = &mut self.doc {
                        d.goto = None;
                    }
                }
                self.clamp_pan();
            }
            _ => {}
        }
    }

    pub fn clamp_pan(&mut self) {
        let v = self.view();
        match &self.doc {
            Doc::Pic(d) => {
                let (w, h) = (
                    d.image.width() as f64 * self.zoom,
                    d.image.height() as f64 * self.zoom,
                );
                let place = |o: f64, size: f64, vx: i32, vw: i32| {
                    if size <= vw as f64 {
                        vx as f64 + (vw as f64 - size) / 2.0
                    } else {
                        o.clamp(vx as f64 + vw as f64 - size, vx as f64)
                    }
                };
                if self.fit {
                    self.ox = v.x as f64 + (v.w as f64 - w) / 2.0;
                    self.oy = v.y as f64 + (v.h as f64 - h) / 2.0;
                } else {
                    self.ox = place(self.ox, w, v.x, v.w);
                    self.oy = place(self.oy, h, v.y, v.h);
                }
            }
            Doc::Pdf(d) => {
                let content = d.total_h * self.zoom + 40.0;
                self.scroll = self.scroll.clamp(0.0, (content - v.h as f64).max(0.0));
                let w = d.max_w * self.zoom;
                if w + 40.0 <= v.w as f64 {
                    self.ox = (v.w as f64 - w) / 2.0;
                } else {
                    self.ox = self.ox.clamp(v.w as f64 - w - 20.0, 20.0);
                }
            }
            _ => {}
        }
    }

    pub fn zoom_at(&mut self, factor: f64, at: (i32, i32)) {
        let old = self.zoom;
        let new = (old * factor).clamp(0.02, 32.0);
        self.fit = false;
        match &self.doc {
            Doc::Pic(_) => {
                let (ix, iy) = ((at.0 as f64 - self.ox) / old, (at.1 as f64 - self.oy) / old);
                self.zoom = new;
                self.ox = at.0 as f64 - ix * new;
                self.oy = at.1 as f64 - iy * new;
            }
            Doc::Pdf(_) => {
                let v = self.view();
                let doc_y = (self.scroll + (at.1 - v.y) as f64 - 20.0) / old;
                let doc_x = (at.0 as f64 - self.ox) / old;
                self.zoom = new.clamp(0.1, 8.0);
                self.scroll = doc_y * self.zoom + 20.0 - (at.1 - v.y) as f64;
                self.ox = at.0 as f64 - doc_x * self.zoom;
            }
            _ => {}
        }
        self.clamp_pan();
        self.dirty = true;
    }

    pub fn set_zoom(&mut self, z: f64) {
        let v = self.view();
        let c = (v.x + v.w / 2, v.y + v.h / 2);
        let f = z / self.zoom;
        self.zoom_at(f, c);
    }

    /// Screen to picture pixels.
    pub fn to_image(&self, x: i32, y: i32) -> (f64, f64) {
        (
            (x as f64 - self.ox) / self.zoom,
            (y as f64 - self.oy) / self.zoom,
        )
    }

    pub fn to_screen(&self, p: (f64, f64)) -> (f64, f64) {
        (self.ox + p.0 * self.zoom, self.oy + p.1 * self.zoom)
    }

    /// Where page `i` is on screen (its shown size times the zoom).
    pub fn page_rect(&self, d: &PdfDoc, i: usize) -> (f64, f64, f64, f64) {
        let v = self.view();
        let (w, h) = d.info.pages[i].shown();
        let x = self.ox + d.lefts[i] * self.zoom;
        let y = v.y as f64 + 20.0 + d.tops[i] * self.zoom - self.scroll;
        (x, y, w * self.zoom, h * self.zoom)
    }

    /// The page under a screen point and the point on it (shown points).
    pub fn page_at(&self, d: &PdfDoc, x: i32, y: i32) -> Option<(usize, f64, f64)> {
        (0..d.info.pages.len()).find_map(|i| {
            let (px, py, pw, ph) = self.page_rect(d, i);
            let (fx, fy) = (x as f64, y as f64);
            (fx >= px && fy >= py && fx < px + pw && fy < py + ph)
                .then(|| (i, (fx - px) / self.zoom, (fy - py) / self.zoom))
        })
    }

    pub fn current_page(&self, d: &PdfDoc) -> usize {
        let v = self.view();
        let mid = (self.scroll + v.h as f64 / 3.0 - 20.0) / self.zoom;
        d.tops.iter().rposition(|t| *t <= mid).unwrap_or(0)
    }

    pub fn scroll_to_page(&mut self, i: usize) {
        if let Doc::Pdf(d) = &self.doc {
            let i = i.min(d.tops.len().saturating_sub(1));
            self.scroll = d.tops[i] * self.zoom;
            self.clamp_pan();
            self.dirty = true;
        }
    }

    /// The DPI a page is drawn at for this zoom, in steps so a small zoom
    /// change does not redraw every page.
    pub fn dpi(&self) -> u32 {
        let want = 72.0 * self.zoom;
        let step = 12.0;
        ((want / step).ceil() * step).clamp(24.0, 600.0) as u32
    }

    // ------------------------------------------------------------ results

    fn job_done(&mut self, done: Done) {
        match done {
            Done::Picture(path, r) => {
                let wanted = matches!(&self.doc, Doc::Loading(p) if *p == path);
                match r {
                    Ok(pic) if wanted => {
                        self.doc = Doc::Pic(pic_doc(path, pic));
                        self.refit();
                    }
                    Ok(pic) => {
                        let n = self.list.len();
                        let near = (1..=2)
                            .chain([n.saturating_sub(1)])
                            .any(|d| n > 0 && self.list[(self.index + d) % n] == path);
                        if near {
                            self.ready.insert(path, pic);
                        }
                    }
                    Err(e) if wanted => {
                        self.doc = Doc::Empty(format!("{}: {e}", name_of(&path)));
                    }
                    Err(_) => {}
                }
            }
            Done::Model(path, gen, r) => {
                if let Doc::Pdf(d) = &mut self.doc {
                    if d.is_mine(&path) && d.gen == gen {
                        match r {
                            Ok(mut m) => {
                                let form = std::mem::take(&mut m.form);
                                d.model = Some(m);
                                self.form_read(form);
                            }
                            Err(_) => d.model = Some(pdfmodel::Model::default()),
                        }
                    }
                }
                self.model_done();
            }
            Done::Page(path, page, dpi, _, Ok(raster)) if dpi == crate::pdftools::STRIP_DPI => {
                let px = raster
                    .rgb
                    .chunks_exact(3)
                    .map(|c| {
                        0xff00_0000 | ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
                    })
                    .collect();
                let r = PageRaster {
                    dpi,
                    w: raster.w,
                    h: raster.h,
                    px,
                };
                self.strip_done(path, page, r);
            }
            Done::Detect(path, page, gen, r) => self.targets_done(path, page, gen, r),
            Done::Words(path, r) => {
                self.words_done(path, r);
                if std::mem::take(&mut self.pending_markup) {
                    let t = self.tool;
                    if self.apply_markup(t) {
                        self.text_sel = None;
                    }
                }
            }
            Done::Wallpaper(path, r) => match r {
                Ok(()) => self.flash(&format!("{} is the wallpaper now", name_of(&path)), false),
                Err(e) => self.flash(&format!("Wallpaper not set: {e}"), true),
            },
            Done::Page(path, page, dpi, gen, r) => {
                if let Doc::Pdf(d) = &mut self.doc {
                    if d.is_mine(&path) && d.gen == gen {
                        match r {
                            Ok(raster) => {
                                let px = raster
                                    .rgb
                                    .chunks_exact(3)
                                    .map(|c| {
                                        0xff00_0000
                                            | ((c[0] as u32) << 16)
                                            | ((c[1] as u32) << 8)
                                            | c[2] as u32
                                    })
                                    .collect();
                                d.pages.insert(
                                    page,
                                    PageRaster {
                                        dpi,
                                        w: raster.w,
                                        h: raster.h,
                                        px,
                                    },
                                );
                            }
                            Err(e) => self.flash(&format!("page {}: {e}", page + 1), true),
                        }
                    }
                }
            }
            Done::Thumb(path, img) => {
                // Fitted to the gallery's cell once, not on every frame.
                let cell = self.gallery_cell().0 as u32;
                let t = img.map(|i| {
                    let f = (cell as f64 / i.width().max(i.height()) as f64).min(1.0);
                    let (w, h) = (
                        ((i.width() as f64 * f).round() as u32).max(1),
                        ((i.height() as f64 * f).round() as u32).max(1),
                    );
                    if (w, h) == i.dimensions() {
                        (w, h, picture::argb(&i))
                    } else {
                        (w, h, picture::reduce(&i, w, h))
                    }
                });
                self.thumbs.insert(path, t);
            }
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------ editing

    fn ink_rgba(&self) -> [u8; 4] {
        let c = INKS[self.ink].0;
        [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
    }

    pub fn edit(&mut self, f: impl FnOnce(&RgbaImage) -> Option<RgbaImage>) {
        if let Doc::Pic(d) = &mut self.doc {
            if let Some(next) = f(&d.image) {
                d.change(next);
                self.scaled = None;
                self.full = None;
            }
        }
        self.refit();
        self.dirty = true;
    }

    fn undo(&mut self, redo: bool) {
        if matches!(self.doc, Doc::Pdf(_)) {
            if redo {
                self.pdf_redo();
            } else {
                self.pdf_undo();
            }
            return;
        }
        if let Doc::Pic(d) = &mut self.doc {
            let (from, to) = if redo {
                (&mut d.redo, &mut d.undo)
            } else {
                (&mut d.undo, &mut d.redo)
            };
            if let Some(img) = from.pop() {
                to.push(std::mem::replace(&mut d.image, img));
                d.generation += 1;
                d.modified = !d.undo.is_empty();
                self.scaled = None;
                self.full = None;
                self.refit();
            } else {
                let m = if redo {
                    "Nothing to redo"
                } else {
                    "Nothing to undo"
                };
                self.flash(m, false);
            }
        }
        self.dirty = true;
    }

    fn finish_drag(&mut self) {
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        let ink = self.ink_rgba();
        let width = self.width / self.zoom.max(0.01);
        match drag {
            Drag::Line(points) if self.tool == Tool::Pen => {
                self.edit(|img| {
                    let mut n = img.clone();
                    picture::stroke(&mut n, &points, ink, width);
                    Some(n)
                });
            }
            Drag::Rect(a, b) => match self.tool {
                Tool::Crop => {
                    self.crop = Some((a, b));
                    self.flash("Enter crops to the frame, Esc cancels", false);
                }
                Tool::Arrow => {
                    if (a.0 - b.0).abs() + (a.1 - b.1).abs() > 3.0 {
                        self.edit(|img| {
                            let mut n = img.clone();
                            for line in picture::arrow_lines(a, b, width) {
                                picture::stroke(&mut n, &line, ink, width);
                            }
                            Some(n)
                        });
                    }
                }
                Tool::Box => {
                    self.edit(|img| {
                        picture::clamp_rect(img, a, b)?;
                        let mut n = img.clone();
                        picture::stroke(&mut n, &picture::rect_lines(a, b), ink, width);
                        Some(n)
                    });
                }
                Tool::Blur => {
                    self.edit(|img| {
                        let r = picture::clamp_rect(img, a, b)?;
                        let mut n = img.clone();
                        let block = (img.width().max(img.height()) / 80).max(8);
                        picture::pixelate(&mut n, r, block);
                        Some(n)
                    });
                }
                _ => {}
            },
            Drag::Move { idx, .. } | Drag::Resize { idx } => {
                // A step to undo when it moved; a click on a text edits it.
                if let Some((snap, u, v, w)) = self.drag_snap.take() {
                    let now = self
                        .pdf()
                        .and_then(|d| d.stamps.get(idx))
                        .map(|s| (s.u, s.v, s.w));
                    let moved = now.is_some_and(|n| {
                        (n.0 - u).abs() > 0.01 || (n.1 - v).abs() > 0.01 || (n.2 - w).abs() > 0.01
                    });
                    if moved {
                        self.push_snap(snap);
                    } else if matches!(self.drag_kind_text(idx), Some(true)) {
                        let (x, y) = self.mouse;
                        self.edit_click(idx, x, y);
                    }
                }
                self.dirty = true;
            }
            Drag::Press { x, y, .. } => self.click(x, y),
            _ => {}
        }
        self.dirty = true;
    }

    /// A click that did not move: in a picture, the left and right edges turn
    /// the page; a double click goes full screen.
    fn click(&mut self, x: i32, y: i32) {
        let now = Instant::now();
        let double = self.last_click.is_some_and(|(t, lx, ly)| {
            now.duration_since(t) < Duration::from_millis(400)
                && (lx - x).abs() < 6
                && (ly - y).abs() < 6
        });
        self.last_click = Some((now, x, y));
        if double && !self.form {
            self.last_click = None;
            self.win.toggle_fullscreen();
            return;
        }
        if self.form && self.tool == Tool::None {
            if let Some((page, u, v)) = self.pdf().and_then(|d| self.page_at(d, x, y)) {
                self.type_at(page, u, v);
                return;
            }
        }
        if matches!(self.doc, Doc::Pdf(_)) && self.tool == Tool::None {
            if self.follow_link(x, y) {
                return;
            }
            if let Some(a) = self.annot_at(x, y) {
                let i = self
                    .pdf()
                    .and_then(|d| d.model.as_ref())
                    .and_then(|m| m.annots.iter().position(|b| b.id == a.id));
                if let Some(i) = i {
                    self.edit_annot(i);
                }
                return;
            }
        }
        if matches!(self.doc, Doc::Pic(_)) && self.tool == Tool::None {
            let v = self.view();
            if x < v.x + v.w / 7 {
                self.step(-1);
            } else if x > v.x + v.w * 6 / 7 {
                self.step(1);
            }
        }
    }

    // ------------------------------------------------------------ saving

    pub fn save_copy(&mut self) -> bool {
        match &mut self.doc {
            Doc::Pic(d) => {
                let to = picture::edited_path(&d.path);
                match picture::save(&d.image, &to) {
                    Ok(()) => {
                        let name = name_of(&to);
                        d.path = to.clone();
                        d.modified = false;
                        d.undo.clear();
                        d.redo.clear();
                        self.after_save(to);
                        self.flash(
                            &format!("Saved as {name}; the original is unchanged"),
                            false,
                        );
                        true
                    }
                    Err(e) => {
                        self.flash(&format!("Not saved: {e}"), true);
                        false
                    }
                }
            }
            Doc::Pdf(_) => self.save_pdf(),
            _ => false,
        }
    }

    /// Save the picture (as it is now) in another format: `jpg 85`, `png`
    /// or `webp`. A copy; the original stays.
    fn save_as(&mut self, text: &str) {
        let Some((ext, q)) = picture::parse_save_as(text) else {
            self.flash(
                "Write jpg, png or webp, and for jpg a quality: jpg 85",
                true,
            );
            return;
        };
        let Doc::Pic(d) = &mut self.doc else { return };
        let to = picture::converted_path(&d.path, ext);
        match picture::save_with(&d.image, &to, q) {
            Ok(()) => {
                let name = name_of(&to);
                d.path = to.clone();
                d.modified = false;
                d.undo.clear();
                d.redo.clear();
                self.after_save(to);
                let how = match ext {
                    "jpg" => format!(" at quality {q}"),
                    "webp" => " (lossless)".into(),
                    _ => String::new(),
                };
                self.flash(
                    &format!("Saved as {name}{how}; the original is unchanged"),
                    false,
                );
            }
            Err(e) => self.flash(&format!("Not saved: {e}"), true),
        }
    }

    /// A copy without where it was taken and without the camera details;
    /// the picture is the same (and stays upright).
    fn save_private(&mut self) {
        let Doc::Pic(d) = &self.doc else { return };
        let to = pdf::copy_path(&d.path, "private");
        let r = if d.modified {
            // Edited pixels are written anew, and nothing of the EXIF goes along.
            picture::save(&d.image, &to)
        } else if matches!(picture::ext(&d.path).as_deref(), Some("gif" | "bmp")) {
            self.flash(
                "A GIF or BMP picture has no camera details to remove",
                false,
            );
            return;
        } else {
            picture::save_private(&d.path, &d.image, &to)
        };
        match r {
            Ok(()) => {
                let name = name_of(&to);
                self.after_save(to);
                if let Doc::Pic(d) = &mut self.doc {
                    d.modified = false;
                }
                self.load_current();
                self.flash(
                    &format!("Saved as {name}, without location and camera details"),
                    false,
                );
            }
            Err(e) => self.flash(&format!("Not saved: {e}"), true),
        }
    }

    fn set_wallpaper(&mut self) {
        let Doc::Pic(d) = &self.doc else { return };
        if d.modified {
            self.flash(
                "Save the picture first (Ctrl+S), then make it the wallpaper",
                false,
            );
            return;
        }
        let path = d.path.clone();
        self.jobs.ask(Job::Wallpaper { path });
        self.flash("Setting the wallpaper…", false);
    }

    fn start_adjust(&mut self, a: Adjust) {
        if !matches!(self.doc, Doc::Pic(_)) {
            return;
        }
        self.tool = Tool::None;
        self.crop = None;
        if let Doc::Pic(d) = &mut self.doc {
            d.next_frame = None;
        }
        self.adjust = Some(a);
        self.flash(adjust_hint(a), false);
    }

    /// Keys while adjusting: arrows change it, Enter makes it, Esc leaves it.
    fn adjust_key(&mut self, sym: u32, shift: bool) {
        let Some(a) = self.adjust else { return };
        let step = if shift { 1 } else { 5 };
        let next = match (a, sym) {
            (_, keys::ESCAPE) => {
                self.adjust = None;
                self.wm_layer = None;
                return;
            }
            (_, keys::RETURN | keys::KP_ENTER) => {
                self.adjust = None;
                match a {
                    Adjust::Light {
                        brightness: 0,
                        contrast: 0,
                    } => {}
                    Adjust::Light {
                        brightness,
                        contrast,
                    } => self.edit(|i| Some(picture::light(i, brightness, contrast))),
                    Adjust::Straighten { deg } if deg.abs() < 0.01 => {}
                    Adjust::Straighten { deg } => {
                        self.edit(|i| Some(picture::straighten(i, deg)));
                        self.fit = true;
                        self.refit();
                    }
                    Adjust::Colour { sat: 0, warm: 0 } | Adjust::Detail { amount: 0 } => {}
                    Adjust::Colour { sat, warm } => {
                        self.edit(|i| Some(picture::colour(i, sat, warm)))
                    }
                    Adjust::Detail { amount } => self.edit(|i| Some(picture::detail(i, amount))),
                    Adjust::Watermark {
                        place,
                        size,
                        opacity,
                    } => self.apply_watermark(place, size, opacity),
                    Adjust::Border { width, colour } => {
                        let rgb = FRAMES[colour % FRAMES.len()].0;
                        self.edit(|i| Some(picture::border(i, width, rgb)));
                        self.fit = true;
                        self.refit();
                    }
                }
                self.wm_layer = None;
                return;
            }
            (Adjust::Light { .. }, keys::BACKSPACE | 0x30) => Adjust::Light {
                brightness: 0,
                contrast: 0,
            },
            (
                Adjust::Light {
                    brightness,
                    contrast,
                },
                keys::UP | keys::DOWN | keys::LEFT | keys::RIGHT,
            ) => {
                let (db, dc) = match sym {
                    keys::UP => (step, 0),
                    keys::DOWN => (-step, 0),
                    keys::RIGHT => (0, step),
                    _ => (0, -step),
                };
                Adjust::Light {
                    brightness: (brightness + db).clamp(-100, 100),
                    contrast: (contrast + dc).clamp(-100, 100),
                }
            }
            (Adjust::Straighten { .. }, keys::BACKSPACE | 0x30) => Adjust::Straighten { deg: 0.0 },
            (Adjust::Straighten { deg }, keys::LEFT | keys::RIGHT) => {
                let d = if shift { 0.1 } else { 0.5 };
                let d = if sym == keys::RIGHT { d } else { -d };
                Adjust::Straighten {
                    deg: ((deg + d) * 10.0).round() / 10.0,
                }
                .clamp()
            }
            (Adjust::Colour { .. }, keys::BACKSPACE | 0x30) => Adjust::Colour { sat: 0, warm: 0 },
            (Adjust::Colour { sat, warm }, keys::UP | keys::DOWN | keys::LEFT | keys::RIGHT) => {
                let (ds, dw) = match sym {
                    keys::UP => (step, 0),
                    keys::DOWN => (-step, 0),
                    keys::RIGHT => (0, step),
                    _ => (0, -step),
                };
                Adjust::Colour {
                    sat: sat + ds,
                    warm: warm + dw,
                }
                .clamp()
            }
            (Adjust::Detail { .. }, keys::BACKSPACE | 0x30) => Adjust::Detail { amount: 0 },
            (Adjust::Detail { amount }, keys::LEFT | keys::RIGHT) => Adjust::Detail {
                amount: amount + if sym == keys::RIGHT { step } else { -step },
            }
            .clamp(),
            (
                Adjust::Watermark {
                    place,
                    size,
                    opacity,
                },
                keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN | keys::PRIOR | keys::NEXT,
            ) => {
                let (dp, ds, dop): (i32, i32, i32) = match sym {
                    keys::RIGHT => (1, 0, 0),
                    keys::LEFT => (4, 0, 0),
                    keys::UP => (0, step, 0),
                    keys::DOWN => (0, -step, 0),
                    keys::PRIOR => (0, 0, 10),
                    _ => (0, 0, -10),
                };
                Adjust::Watermark {
                    place: ((place as i32 + dp) % 5) as u8,
                    size: (size as i32 + ds).max(1) as u32,
                    opacity: (opacity as i32 + dop).max(1) as u32,
                }
                .clamp()
            }
            (
                Adjust::Border { width, colour },
                keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN,
            ) => {
                let (dw, dc): (i32, usize) = match sym {
                    keys::UP => (1, 0),
                    keys::DOWN => (-1, 0),
                    keys::RIGHT => (0, 1),
                    _ => (0, FRAMES.len() - 1),
                };
                Adjust::Border {
                    width: (width as i32 + dw).max(1) as u32,
                    colour: colour + dc,
                }
                .clamp()
            }
            _ => return,
        };
        self.adjust = Some(next);
        self.flash(&next.label(), false);
    }

    pub fn after_save(&mut self, to: PathBuf) {
        if let Some(dir) = to.parent() {
            self.list = files::list(dir, self.sort);
        }
        self.index = self.list.iter().position(|p| *p == to).unwrap_or(0);
        self.win
            .set_title(&format!("{} · NIRUEDITVIEW", name_of(&to)));
        self.thumbs.remove(&to);
    }

    fn overwrite(&mut self) {
        if let Doc::Pic(d) = &mut self.doc {
            match picture::save(&d.image, &d.path) {
                Ok(()) => {
                    d.modified = false;
                    d.undo.clear();
                    d.redo.clear();
                    let p = d.path.clone();
                    self.thumbs.remove(&p);
                    self.flash(&format!("Saved {}", name_of(&p)), false);
                }
                Err(e) => self.flash(&format!("Not saved: {e}"), true),
            }
        }
    }

    fn trash_current(&mut self) {
        let Some(p) = self.current().cloned() else {
            return;
        };
        match files::trash(&p) {
            Ok(()) => {
                self.flash(&format!("{} is in the trash", name_of(&p)), false);
                self.list.remove(self.index);
                self.thumbs.remove(&p);
                if self.index >= self.list.len() {
                    self.index = self.list.len().saturating_sub(1);
                }
                if let Doc::Pic(d) = &mut self.doc {
                    d.modified = false;
                }
                self.load_current();
            }
            Err(e) => self.flash(&format!("Not moved to the trash: {e}"), true),
        }
    }

    pub fn copy_to_clipboard(&mut self) {
        if matches!(self.doc, Doc::Pdf(_)) {
            self.copy_text();
            return;
        }
        if let Doc::Pic(d) = &self.doc {
            self.clip_text.clear();
            self.clip_png = picture::png_bytes(d.shown());
            self.win.claim_clipboard = true;
            self.flash("The picture is on the clipboard", false);
        }
    }

    // ------------------------------------------------------------ PDF

    fn data_file(name: &str) -> PathBuf {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| files::home().join(".local/share"))
            .join("nirueditview")
            .join(name)
    }

    pub fn signature_path() -> PathBuf {
        Self::data_file("signature.png")
    }

    pub fn initials_path() -> PathBuf {
        Self::data_file("initials.png")
    }

    /// The saved signature (or initials) to put down, or the pad to draw
    /// one (`fresh`, or none saved yet).
    pub fn start_pad(&mut self, initials: bool, fresh: bool) {
        if !matches!(self.doc, Doc::Pdf(_)) {
            return;
        }
        self.stop_edit(false);
        self.start_filling();
        let path = if initials {
            Self::initials_path()
        } else {
            Self::signature_path()
        };
        if !fresh {
            if let Ok(img) = image::open(&path) {
                let role = if initials {
                    pdf::Role::Initials
                } else {
                    pdf::Role::Signature
                };
                self.place_picture(img.into_rgba8(), role);
                return;
            }
        }
        self.pad_initials = initials;
        self.pad = Some(Vec::new());
        self.dirty = true;
    }

    fn place_picture(&mut self, img: RgbaImage, role: pdf::Role) {
        let (w, h) = img.dimensions();
        // Initials are small; a signature about as long as a signing line.
        let pw = match role {
            pdf::Role::Initials => 44.0,
            _ => 150.0,
        };
        let mut ph = pw * h as f64 / w.max(1) as f64;
        let mut pw = pw;
        let most = if role == pdf::Role::Initials {
            26.0
        } else {
            52.0
        };
        if ph > most {
            pw *= most / ph;
            ph = most;
        }
        self.placing = Some(Placing {
            stamp: pdf::Stamp {
                page: 0,
                u: 0.0,
                v: 0.0,
                w: pw,
                h: ph,
                kind: pdf::Kind::Picture {
                    w,
                    h,
                    rgba: Arc::new(img.into_raw()),
                    role,
                },
                color: [0.0; 3],
            },
        });
        let m = if role == pdf::Role::Initials {
            "Click where your initials go; then Ctrl+E puts them on every page"
        } else {
            "Click where it goes (it settles on a line under the pointer); drag the corner to resize"
        };
        self.flash(m, false);
        self.follow_pointer(self.mouse.0, self.mouse.1);
    }

    /// Move the stamp being placed under the pointer (onto the line or
    /// into the box there).
    pub fn follow_pointer(&mut self, x: i32, y: i32) {
        let Doc::Pdf(d) = &self.doc else { return };
        let hit = self.page_at(d, x, y);
        if let (Some(pl), Some((page, u, v))) = (self.placing.as_mut(), hit) {
            pl.stamp.page = page;
            pl.stamp.u = u - pl.stamp.w / 2.0;
            pl.stamp.v = v - pl.stamp.h / 2.0;
            self.want_targets(page);
            self.snap_placing();
        }
        self.dirty = true;
    }

    /// The signature pad, drawn into a picture: dark ink, trimmed to the
    /// strokes, transparent around them.
    pub fn pad_rect(&self) -> Rect {
        let (w, h) = (640.min(self.cv.tile.w - 40), 240.min(self.cv.tile.h - 120));
        Rect::new((self.cv.tile.w - w) / 2, (self.cv.tile.h - h) / 2, w, h)
    }

    fn finish_pad(&mut self) {
        let Some(strokes) = self.pad.take() else {
            return;
        };
        if strokes.iter().all(|s| s.is_empty()) {
            self.flash("Sign in the box first", false);
            self.pad = Some(strokes);
            return;
        }
        let scale = 3.0;
        let pts: Vec<(f64, f64)> = strokes.iter().flatten().copied().collect();
        let (minx, maxx) = pts
            .iter()
            .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (miny, maxy) = pts
            .iter()
            .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        let pad = 6.0;
        let w = ((maxx - minx + 2.0 * pad) * scale).ceil().max(4.0) as u32;
        let h = ((maxy - miny + 2.0 * pad) * scale).ceil().max(4.0) as u32;
        let mut img = RgbaImage::new(w, h);
        for s in &strokes {
            let line: Vec<(f64, f64)> = smooth(s)
                .iter()
                .map(|p| ((p.0 - minx + pad) * scale, (p.1 - miny + pad) * scale))
                .collect();
            if !line.is_empty() {
                ink_stroke(&mut img, &line, [20, 24, 60], 2.6 * scale);
            }
        }
        let initials = self.pad_initials;
        let path = if initials {
            Self::initials_path()
        } else {
            Self::signature_path()
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if picture::save(&img, &path).is_ok() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        let role = if initials {
            pdf::Role::Initials
        } else {
            pdf::Role::Signature
        };
        self.place_picture(img, role);
    }

    /// A dropped picture as the signature: a white ground turns transparent.
    fn signature_from(&mut self, p: &Path) {
        match picture::load(p) {
            Ok(pic) => {
                let mut img = pic.image;
                for px in img.pixels_mut() {
                    let [r, g, b, a] = px.0;
                    let light = r.min(g).min(b);
                    if light > 200 {
                        let keep = (255 - light) as u32 * 255 / 55;
                        px.0[3] = ((a as u32 * keep.min(255)) / 255) as u8;
                    }
                }
                let initials = self.pad_initials;
                let path = if initials {
                    Self::initials_path()
                } else {
                    Self::signature_path()
                };
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if picture::save(&img, &path).is_ok() {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
                self.pad = None;
                let role = if initials {
                    pdf::Role::Initials
                } else {
                    pdf::Role::Signature
                };
                self.place_picture(img, role);
            }
            Err(e) => self.flash(&format!("Not a picture: {e}"), true),
        }
    }

    fn stamp_at(&self, d: &PdfDoc, x: i32, y: i32) -> Option<(usize, bool)> {
        let (page, u, v) = self.page_at(d, x, y)?;
        let grip = 10.0 / self.zoom;
        d.stamps.iter().enumerate().rev().find_map(|(i, s)| {
            if s.page != page {
                return None;
            }
            let corner = (u - (s.u + s.w)).abs() < grip && (v - (s.v + s.h)).abs() < grip;
            let inside = u >= s.u && v >= s.v && u <= s.u + s.w && v <= s.v + s.h;
            (corner || inside).then_some((i, corner))
        })
    }

    // ------------------------------------------------------------ slideshow

    pub fn toggle_slides(&mut self) {
        if let Some(s) = self.slides.take() {
            if self.win.fullscreen && !s.was_fullscreen {
                self.win.toggle_fullscreen();
            }
            self.fit = true;
            self.refit();
            self.flash("Slideshow stopped", false);
            return;
        }
        if !self.list.iter().any(|p| picture::is_picture(p)) {
            self.flash("No pictures here for a slideshow", false);
            return;
        }
        let was = self.win.fullscreen;
        if !was {
            self.win.toggle_fullscreen();
        }
        self.gallery = false;
        self.slides = Some(Slides {
            every: Duration::from_secs(4),
            next: Instant::now() + Duration::from_secs(4),
            paused: false,
            was_fullscreen: was,
        });
        self.fit = true;
        self.refit();
        self.flash(
            "Slideshow: Space pauses, + and - change the pace, Esc stops",
            false,
        );
    }

    fn slide_next(&mut self) {
        let n = self.list.len();
        for k in 1..=n {
            let i = (self.index + k) % n;
            if picture::is_picture(&self.list[i]) {
                self.index = i;
                break;
            }
        }
        if let Doc::Pic(d) = &mut self.doc {
            d.modified = false;
        }
        self.load_current();
        self.fit = true;
        if let Some(s) = &mut self.slides {
            s.next = Instant::now() + s.every;
        }
    }

    // ------------------------------------------------------------ loop

    /// When the next timer is due: a GIF frame, the next slide, a message
    /// to take down. None while there is nothing to wait for: no wake-up.
    fn due(&self) -> Option<Instant> {
        let mut t: Option<Instant> = None;
        let mut at = |n: Instant| t = Some(t.map_or(n, |t| t.min(n)));
        if let Doc::Pic(d) = &self.doc {
            if let Some(n) = d.next_frame {
                at(n);
            }
        }
        if let Some(s) = &self.slides {
            if !s.paused {
                at(s.next);
            }
        }
        if let Some((_, shown, _)) = &self.message {
            at(*shown + Duration::from_secs(4) + Duration::from_millis(1));
        }
        t
    }

    fn redraw(&self) -> Redraw {
        if self.dirty {
            Redraw::Full
        } else {
            Redraw::None
        }
    }

    /// Timers, and the PDF pages on screen asked for: after every event,
    /// finished job and timer.
    fn advance(&mut self) {
        let now = Instant::now();
        if let Doc::Pic(d) = &mut self.doc {
            if !d.frames.is_empty() && d.next_frame.is_none() && self.tool == Tool::None {
                d.next_frame = Some(now + Duration::from_millis(d.first_delay as u64));
            }
            if d.next_frame.is_some_and(|n| n <= now) {
                d.frame = (d.frame + 1) % (d.frames.len() + 1);
                let delay = if d.frame == 0 {
                    d.first_delay
                } else {
                    d.frames[d.frame - 1].1
                };
                d.next_frame = Some(now + Duration::from_millis(delay.max(20) as u64));
                d.generation += 1;
                self.dirty = true;
            }
        }
        if self
            .slides
            .as_ref()
            .is_some_and(|s| !s.paused && s.next <= now)
        {
            self.slide_next();
        }
        if self
            .message
            .as_ref()
            .is_some_and(|(_, at, _)| now.duration_since(*at) > Duration::from_secs(4))
        {
            self.message = None;
            self.dirty = true;
        }
        if self.pages_view {
            self.pages_tick();
            return;
        }
        let dpi = self.dpi();
        let v = self.view();
        if let Doc::Pdf(d) = &mut self.doc {
            // Pages on screen are asked for at this zoom; far ones are let go.
            let mut wanted = Vec::new();
            for i in 0..d.info.pages.len() {
                let (_, h) = d.info.pages[i].shown();
                let top = v.y as f64 + 20.0 + d.tops[i] * self.zoom - self.scroll;
                let bottom = top + h * self.zoom;
                if bottom >= v.y as f64 - v.h as f64 && top <= (v.y + 2 * v.h) as f64 {
                    wanted.push(i);
                }
            }
            for &i in &wanted {
                if d.pages.get(&i).is_none_or(|r| r.dpi != dpi) {
                    self.jobs.ask(Job::Page {
                        path: d.src.clone(),
                        page: i,
                        dpi,
                        gen: d.gen,
                    });
                }
            }
            // Links, the outline and the annotations, once a page is up.
            if !d.model_asked && !d.pages.is_empty() {
                d.model_asked = true;
                self.jobs.ask(Job::Model {
                    path: d.src.clone(),
                    gen: d.gen,
                });
            }
            if d.pages.len() > 16 {
                d.pages.retain(|k, _| wanted.contains(k));
            }
        }
    }

    // ------------------------------------------------------------ events

    /// The X events NIRUKIT's shell leaves to the app: keys with their raw
    /// state, the mouse, closing, drops and pastes of a picture.
    fn event(&mut self, x: &mut X, ev: &Event) -> Option<Redraw> {
        let ext = self.ext?;
        if let Some(d) = self.drop.handle(x, ev) {
            match d {
                // Every drop is welcome (copy).
                DropEv::Position { .. } => self.drop.status(x, true, false, ext.xdnd_copy),
                // Ask for the files and say it is done at once, as always;
                // the data still comes.
                DropEv::Drop { time } => {
                    self.drop.fetch(x, ext.uri_list, time);
                    self.drop.finish(x, true, ext.xdnd_copy);
                }
                DropEv::Data { data, .. } => {
                    let paths = clip::parse_uri_list(&data.unwrap_or_default()).0;
                    self.dropped(paths);
                }
                DropEv::Enter { .. } | DropEv::Leave => {}
            }
            self.advance();
            return Some(self.redraw());
        }
        match ev {
            Event::ClientMessage(e) => {
                let d = e.data.as_data32();
                if e.type_ == x.atoms.wm_protocols && d[0] == x.atoms.wm_delete {
                    self.want_quit();
                }
            }
            Event::KeyPress(e) => {
                let sym = crate::x::keysym(x, e.detail, e.state);
                self.typed = x.keysym(e.detail, e.state);
                self.key(sym, e.state);
            }
            Event::ButtonPress(e) => self.press(*e),
            Event::ButtonRelease(e) => {
                if e.detail == 1 {
                    self.release(e.event_x as i32, e.event_y as i32);
                }
            }
            Event::MotionNotify(e) => self.motion(e.event_x as i32, e.event_y as i32),
            _ => return None,
        }
        self.advance();
        Some(self.redraw())
    }

    /// Files dropped on the window: a signature picture, PDF pages to
    /// merge, or what to open.
    fn dropped(&mut self, paths: Vec<PathBuf>) {
        if let Some(p) = paths.first() {
            let wm = matches!(self.adjust, Some(Adjust::Watermark { .. }))
                || self
                    .prompt
                    .as_ref()
                    .is_some_and(|q| matches!(q.ask, Ask::Watermark));
            if wm && picture::is_picture(p) && matches!(self.doc, Doc::Pic(_)) {
                match picture::load(p) {
                    Ok(logo) => {
                        self.prompt = None;
                        self.wm_logo = Some(logo.image);
                        self.wm_layer = None;
                        let a = match self.adjust {
                            Some(a @ Adjust::Watermark { .. }) => a,
                            _ => Adjust::Watermark {
                                place: 0,
                                size: 20,
                                opacity: 85,
                            },
                        };
                        self.start_adjust(a);
                        self.flash(&a.label(), false);
                    }
                    Err(e) => self.flash(&format!("Not a logo: {e}"), true),
                }
                self.dirty = true;
                return;
            }
            let picking = self
                .prompt
                .as_ref()
                .is_some_and(|q| matches!(q.ask, Ask::Picture));
            if self.pad.is_some() && picture::is_picture(p) {
                let p = p.clone();
                self.signature_from(&p);
            } else if (picking || self.form)
                && picture::is_picture(p)
                && matches!(self.doc, Doc::Pdf(_))
            {
                self.prompt = None;
                let p = p.clone();
                self.picture_from(&p);
            } else if self.pages_view && picture::is_pdf(p) {
                for p in paths.clone() {
                    self.merge(&p);
                }
            } else if !self.doc.modified() {
                self.open_paths(paths);
                self.refit();
            } else {
                self.flash("Save or undo the changes first", true);
            }
        }
        self.dirty = true;
    }

    pub fn want_quit(&mut self) {
        if self.doc.modified() {
            self.ask(
                Ask::Unsaved(After::Quit),
                "Unsaved changes: S saves a copy, D discards, Esc stays",
            );
        } else {
            self.quit = true;
        }
    }

    fn key(&mut self, sym: u32, state: KeyButMask) {
        let ctrl = state.contains(KeyButMask::CONTROL);
        let shift = state.contains(KeyButMask::SHIFT);
        self.dirty = true;
        if self.prompt.is_some() {
            self.prompt_key(sym);
            return;
        }
        if self.pad.is_some() {
            match sym {
                keys::RETURN | keys::KP_ENTER => self.finish_pad(),
                keys::BACKSPACE | keys::DELETE => self.pad = Some(Vec::new()),
                keys::ESCAPE => self.pad = None,
                _ => {}
            }
            return;
        }
        if self.menu.is_some() && self.menu_key(sym) {
            return;
        }
        if self.edit.is_some() && self.edit_key(sym, ctrl, shift) {
            return;
        }
        if self.help && sym != 0x3f && sym != keys::F1 {
            self.help = false;
            if sym == keys::ESCAPE {
                return;
            }
        }
        if let Some(s) = &mut self.slides {
            match sym {
                0x20 => {
                    s.paused = !s.paused;
                    s.next = Instant::now() + s.every;
                    let m = if s.paused { "Paused" } else { "Playing" };
                    self.flash(m, false);
                    return;
                }
                0x2b | 0x3d | keys::KP_ADD => {
                    s.every = (s.every + Duration::from_secs(1)).min(Duration::from_secs(60));
                    let m = format!("A picture every {} s", s.every.as_secs());
                    self.flash(&m, false);
                    return;
                }
                0x2d | keys::KP_SUBTRACT => {
                    s.every = s
                        .every
                        .saturating_sub(Duration::from_secs(1))
                        .max(Duration::from_secs(1));
                    let m = format!("A picture every {} s", s.every.as_secs());
                    self.flash(&m, false);
                    return;
                }
                keys::RIGHT | keys::NEXT => {
                    self.slide_next();
                    return;
                }
                keys::LEFT | keys::PRIOR => {
                    self.step(-1);
                    self.fit = true;
                    if let Some(s) = &mut self.slides {
                        s.next = Instant::now() + s.every;
                    }
                    return;
                }
                keys::ESCAPE | 0x73 | 0x71 | 0xffc2 => {
                    self.toggle_slides();
                    return;
                }
                _ => return,
            }
        }
        if self.adjust.is_some() {
            self.adjust_key(sym, shift);
            return;
        }
        if self.panel.is_some() && self.panel_key(sym, ctrl, shift) {
            return;
        }
        if self.gallery && ctrl && sym == 0x61 {
            self.mark_all();
            return;
        }
        if self.find_key(sym, shift) {
            return;
        }
        if self.gallery && self.gallery_key(sym) {
            return;
        }
        if self.pages_view {
            if self.pages_key(sym, ctrl, shift) {
                return;
            }
            // Only saving, quitting, help and full screen go on from here.
            let on = (ctrl && matches!(sym, 0x73 | 0x53 | 0x71 | 0x77))
                || (!ctrl && matches!(sym, 0x3f | 0x71 | 0x66 | keys::F1 | keys::F11));
            if !on {
                self.dirty = false;
                return;
            }
        }
        if matches!(self.doc, Doc::Pdf(_)) && self.field_count() > 0 && !self.pages_view {
            let tab = matches!(sym, crate::fill::TAB | crate::fill::ISO_LEFT_TAB);
            if tab || (ctrl && matches!(sym, keys::RETURN | keys::KP_ENTER)) {
                if tab {
                    self.tab(shift || sym == crate::fill::ISO_LEFT_TAB, false);
                } else {
                    self.tab(false, true);
                }
                return;
            }
        }
        let is_pdf = matches!(self.doc, Doc::Pdf(_));
        let is_pic = matches!(self.doc, Doc::Pic(_));
        if matches!(sym, keys::RIGHT | keys::LEFT | keys::UP | keys::DOWN) {
            if self.nudge(sym, shift) {
                return;
            }
        } else {
            self.nudging = false;
        }
        let ev = crate::keymap::event(sym, ctrl, shift);
        let map = if is_pdf {
            &self.keys_pdf
        } else {
            &self.keys_pic
        };
        let Some(act) = crate::keymap::lookup(map, &ev) else {
            self.dirty = false;
            return;
        };
        if !self.act(act, sym, is_pic, is_pdf) {
            self.dirty = false;
        }
    }

    /// Do what a key of the table means; false when it means nothing here.
    fn act(&mut self, act: Act, sym: u32, is_pic: bool, is_pdf: bool) -> bool {
        match act {
            Act::Find if is_pdf => self.open_find(),
            Act::Highlight if is_pdf => self.markup_key(Tool::Highlight),
            Act::Underline if is_pdf => self.markup_key(Tool::Underline),
            Act::Strike if is_pdf => self.markup_key(Tool::Strike),
            Act::Note if is_pdf => self.set_pdf_tool(Tool::Note),
            Act::DrawInk if is_pdf => self.set_pdf_tool(Tool::Draw),
            Act::Redact if is_pdf => self.redact_key(),
            Act::Annots if is_pdf => self.toggle_annots(),
            Act::Outline if is_pdf => self.toggle_outline(),
            Act::Spread if is_pdf => self.toggle_spread(),
            Act::Tools if is_pdf => self.open_tools(),
            Act::Print => self.open_print(),
            Act::Recent => self.open_recent(),
            Act::Enhance if is_pic => {
                self.edit(|i| Some(picture::enhance(i)));
                self.flash("Enhanced: light, contrast and colour; Ctrl+Z undoes", false);
            }
            Act::Colour if is_pic => self.start_adjust(Adjust::Colour { sat: 0, warm: 0 }),
            Act::Detail if is_pic => self.start_adjust(Adjust::Detail { amount: 0 }),
            Act::Frame if is_pic => self.start_adjust(Adjust::Border {
                width: 3,
                colour: 0,
            }),
            Act::Watermark if is_pic => {
                let last = crate::state::load_watermark();
                self.ask_with(
                    Ask::Watermark,
                    "Watermark text (or drop a logo picture on the window):",
                    last,
                );
            }
            Act::Picker if is_pic => {
                self.set_tool(Tool::Pick);
                let (x, y) = self.mouse;
                self.pick_at(x, y);
            }
            Act::Mark => self.toggle_mark(self.index),
            Act::MarkAll => self.mark_all(),
            Act::Batch => self.open_batch(None),
            Act::SavePrivate if is_pic => self.save_private(),
            Act::Light if is_pic => self.start_adjust(Adjust::Light {
                brightness: 0,
                contrast: 0,
            }),
            Act::Straighten if is_pic => self.start_adjust(Adjust::Straighten { deg: 0.0 }),
            Act::SaveAs if is_pic => {
                let now = match self.doc.path().and_then(picture::ext).as_deref() {
                    Some("jpg" | "jpeg" | "jpe" | "jfif") => "jpg 90",
                    Some("webp") => "webp",
                    _ => "png",
                };
                self.ask_with(
                    Ask::SaveAs,
                    "Save as jpg, png or webp (jpg with a quality from 1 to 100):",
                    now.to_string(),
                );
            }
            Act::Form if is_pdf => self.toggle_form(),
            Act::Wallpaper if is_pic => self.set_wallpaper(),
            Act::Pages if is_pdf => self.toggle_pages(),
            Act::Overwrite if is_pic && self.doc.path().is_some_and(picture::read_only) => self.flash(
                "This format is only read here: Ctrl+S saves an edited copy as JPEG",
                false,
            ),
            Act::Overwrite if is_pic => self.ask(
                Ask::Overwrite,
                "Replace the original? Camera details (EXIF) are not kept. Y replaces, Esc keeps it",
            ),
            Act::SaveCopy | Act::Overwrite => {
                self.save_copy();
            }
            Act::Undo => self.undo(false),
            Act::Redo => self.undo(true),
            Act::Copy => self.copy_to_clipboard(),
            Act::Resize if is_pic => self.ask(Ask::Resize, "New size (50%, 1920x1080 or a width):"),
            Act::Quit => self.want_quit(),
            Act::Close => {
                if let Some(t) = &self.task {
                    t.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    self.flash("Stopping after this file…", false);
                } else if self.placing.take().is_some()
                    || self.crop.take().is_some()
                    || self.text_sel.take().is_some()
                    || self.find.take().is_some()
                {
                } else if !matches!(self.drag, Drag::None) {
                    self.drag = Drag::None;
                } else if self.tool != Tool::None {
                    self.tool = Tool::None;
                } else if self.info {
                    self.info = false;
                } else if let Doc::Pdf(d) = &mut self.doc {
                    if d.sel.take().is_none() {
                        if self.form {
                            self.toggle_form();
                        } else {
                            self.leave_or_quit();
                        }
                    }
                } else {
                    self.leave_or_quit();
                }
            }
            Act::Enter => {
                if let (Some((a, b)), true) = (self.crop, self.tool == Tool::Crop) {
                    self.crop = None;
                    self.edit(|img| picture::clamp_rect(img, a, b).map(|r| picture::crop(img, r)));
                    self.fit = true;
                    self.refit();
                } else if self.gallery {
                    self.gallery = false;
                }
            }
            Act::Help => self.help = !self.help,
            Act::Info => {
                self.info = !self.info;
                if let Doc::Pic(d) = &mut self.doc {
                    if self.info && d.xmp_gps.is_none() && d.facts.place.is_none() {
                        d.xmp_gps = Some(picture::xmp_location(&d.path));
                    }
                }
            }
            Act::Fullscreen => {
                self.win.toggle_fullscreen();
            }
            Act::Gallery => self.toggle_gallery(),
            Act::Slides if is_pic || sym == 0xffc2 => self.toggle_slides(),
            Act::Sign if is_pdf => self.start_pad(false, false),
            Act::NewSign if is_pdf => self.start_pad(false, true),
            Act::Initials if is_pdf => self.start_pad(true, false),
            Act::PdfText if is_pdf => {
                self.start_filling();
                self.tool = Tool::None;
                self.flash("Click where the text goes and type", false);
            }
            Act::Date if is_pdf => self.put_date(self.date_fmt),
            Act::Cross if is_pdf => {
                use crate::pdf::Mark;
                self.start_filling();
                let next = match self.tool {
                    Tool::Mark(Mark::Check) => Tool::Mark(Mark::Cross),
                    Tool::Mark(Mark::Cross) => Tool::Mark(Mark::Dot),
                    Tool::Mark(Mark::Dot) => Tool::None,
                    _ => Tool::Mark(Mark::Check),
                };
                self.tool = next;
                if let Tool::Mark(m) = next {
                    let s = m.symbol();
                    self.flash(&format!("{s}: click a box to tick it (again clears it), or anywhere; X next mark"), false);
                }
            }
            Act::Details if is_pdf => {
                self.start_filling();
                let (x, y) = self.mouse;
                self.open_details(x, y);
            }
            Act::FillDetails if is_pdf => self.fill_from_details(),
            Act::EveryPage if is_pdf => self.every_page(),
            Act::Picture if is_pdf => self.bar_press(crate::fill::Btn::Picture, 0, 0),
            Act::Style if is_pdf => {
                self.start_filling();
                let (x, y) = self.mouse;
                self.open_style(x, y);
            }
            Act::SaveLocked if is_pdf => {
                if !self.save_filled(true) {
                    self.flash("Nothing filled in yet", false);
                }
            }
            Act::Sort => self.resort(),
            Act::Delete => {
                let sel = self.pdf().and_then(|d| d.sel);
                let removed = if let Some(i) = sel {
                    self.checkpoint();
                    if let Doc::Pdf(d) = &mut self.doc {
                        d.sel = None;
                        if i < d.stamps.len() {
                            d.stamps.remove(i);
                        }
                    }
                    true
                } else {
                    false
                };
                if !removed && self.current().is_some() {
                    let name = name_of(self.current().unwrap());
                    self.ask(Ask::Trash, &format!("Move {name} to the trash? Y moves it, Esc keeps it"));
                }
            }
            Act::Next if is_pdf => self.page_step(1, sym == keys::RIGHT),
            Act::Prev if is_pdf => self.page_step(-1, sym == keys::LEFT),
            Act::Down if is_pdf => self.scroll_by(60.0),
            Act::Up if is_pdf => self.scroll_by(-60.0),
            Act::Next | Act::NextFile => self.step(1),
            Act::Prev | Act::PrevFile => self.step(-1),
            Act::First if is_pdf => self.scroll_to_page(0),
            Act::Last if is_pdf => self.scroll_to_page(usize::MAX),
            Act::First => self.go(0),
            Act::Last => self.go(usize::MAX),
            Act::ZoomIn => self.set_zoom(self.zoom * 1.25),
            Act::ZoomOut => self.set_zoom(self.zoom / 1.25),
            Act::Fit => {
                self.fit = true;
                self.refit();
            }
            Act::Actual => self.set_zoom(1.0),
            Act::FitWidth if is_pdf => {
                self.fit = true;
                self.refit();
            }
            Act::RotateRight if is_pic => self.edit(|i| Some(picture::rotate(i, 1))),
            Act::RotateLeft if is_pic => self.edit(|i| Some(picture::rotate(i, 3))),
            Act::Mirror if is_pic => self.edit(|i| Some(picture::flip(i, true))),
            Act::Flip if is_pic => self.edit(|i| Some(picture::flip(i, false))),
            Act::Crop if is_pic => self.set_tool(Tool::Crop),
            Act::Pen if is_pic => self.set_tool(Tool::Pen),
            Act::Arrow if is_pic => self.set_tool(Tool::Arrow),
            Act::Box if is_pic => self.set_tool(Tool::Box),
            Act::TextTool if is_pic => self.set_tool(Tool::Text),
            Act::Blur if is_pic => self.set_tool(Tool::Blur),
            Act::Ink if is_pdf && self.tool.annotates() => {
                self.mark_ink = (self.mark_ink + 1) % MARKS.len();
                let m = format!("Colour: {}", MARKS[self.mark_ink].1);
                self.flash(&m, false);
            }
            Act::Ink => {
                self.ink = (self.ink + 1) % INKS.len();
                let m = format!("Ink: {}", INKS[self.ink].1);
                self.flash(&m, false);
            }
            Act::Thinner => {
                self.width = (self.width - 1.0).max(1.0);
                let m = format!("Line {} px", self.width);
                self.flash(&m, false);
            }
            Act::Thicker => {
                self.width = (self.width + 1.0).min(40.0);
                let m = format!("Line {} px", self.width);
                self.flash(&m, false);
            }
            _ => return false,
        }
        true
    }

    fn leave_or_quit(&mut self) {
        if self.gallery {
            self.gallery = false;
        } else if self.win.fullscreen {
            self.win.toggle_fullscreen();
        } else {
            self.want_quit();
        }
    }

    fn set_tool(&mut self, t: Tool) {
        self.tool = if self.tool == t { Tool::None } else { t };
        self.crop = None;
        if let Doc::Pic(d) = &mut self.doc {
            d.next_frame = None;
        }
        if self.tool != Tool::None {
            let m = format!(
                "{}  (K ink, comma and period line width, Esc done)",
                self.tool.label()
            );
            self.flash(&m, false);
        }
    }

    /// Arrows move a selected stamp (Shift: ten times as far).
    fn nudge(&mut self, sym: u32, shift: bool) -> bool {
        let Doc::Pdf(d) = &mut self.doc else {
            return false;
        };
        let Some(i) = d.sel else { return false };
        if d.acts.last() != Some(&PdfAct::Fill) || !self.nudging {
            self.checkpoint();
        }
        self.nudging = true;
        let Doc::Pdf(d) = &mut self.doc else {
            return false;
        };
        let step = if shift { 10.0 } else { 1.0 };
        let s = &mut d.stamps[i];
        match sym {
            keys::RIGHT => s.u += step,
            keys::LEFT => s.u -= step,
            keys::UP => s.v -= step,
            keys::DOWN => s.v += step,
            _ => return false,
        }
        true
    }

    fn page_step(&mut self, d: i64, arrow: bool) {
        let Doc::Pdf(doc) = &self.doc else { return };
        let n = doc.info.pages.len() as i64;
        let cur = self.current_page(doc) as i64;
        // The next page on another row (two side by side share a row).
        let mut next = cur + d;
        while next >= 0 && next < n && doc.tops[next as usize] == doc.tops[cur as usize] {
            next += d;
        }
        if next < 0 || next >= n {
            // Past the ends, the arrows go on to the next file.
            if arrow {
                self.step(d);
            }
            return;
        }
        self.scroll_to_page(next as usize);
    }

    fn scroll_by(&mut self, dy: f64) {
        self.scroll += dy;
        self.clamp_pan();
        self.dirty = true;
    }

    fn prompt_key(&mut self, sym: u32) {
        let Some(mut p) = self.prompt.take() else {
            return;
        };
        let yes_no = matches!(
            p.ask,
            Ask::Overwrite | Ask::Trash | Ask::Redact | Ask::BatchReplace
        );
        if let Ask::Unsaved(after) = p.ask {
            match sym {
                0x73 | 0x53 => {
                    if self.save_copy() {
                        self.continue_after(after);
                    }
                }
                0x64 | 0x44 => {
                    match &mut self.doc {
                        Doc::Pic(d) => d.modified = false,
                        Doc::Pdf(d) => d.discard(),
                        _ => {}
                    }
                    self.continue_after(after);
                }
                _ => {}
            }
            return;
        }
        if yes_no {
            if matches!(sym, 0x79 | 0x59 | 0x6a | 0x4a) {
                match p.ask {
                    Ask::Overwrite => self.overwrite(),
                    Ask::Trash => self.trash_current(),
                    Ask::Redact => self.start_redaction(),
                    Ask::BatchReplace => {
                        if let Some(crate::panels::Panel::Batch(bp)) = self.panel.clone() {
                            self.start_batch(bp);
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        match sym {
            keys::ESCAPE => {}
            keys::RETURN | keys::KP_ENTER => self.submit(p),
            keys::BACKSPACE => {
                p.text.pop();
                self.prompt = Some(p);
            }
            _ => {
                if let Some(c) = keysym_char(self.typed).or_else(|| keysym_char(sym)) {
                    p.text.push(c);
                }
                self.prompt = Some(p);
            }
        }
    }

    fn continue_after(&mut self, after: After) {
        match after {
            After::Quit => self.quit = true,
            After::LeavePages => {
                if self.pages_view {
                    self.leave_pages();
                }
            }
            After::Open(i) => {
                self.index = i.min(self.list.len().saturating_sub(1));
                self.load_current();
                self.refit();
            }
        }
    }

    fn submit(&mut self, p: Prompt) {
        let text = p.text.trim().to_string();
        match p.ask {
            Ask::Resize => {
                let Doc::Pic(d) = &self.doc else { return };
                match picture::parse_size(&text, d.image.width(), d.image.height()) {
                    Some((w, h)) => {
                        self.edit(|i| Some(picture::resize(i, w, h)));
                        self.fit = true;
                        self.refit();
                        self.flash(&format!("Now {w} x {h}"), false);
                    }
                    None => self.flash("Write 50%, 1920x1080 or a width", true),
                }
            }
            Ask::PicText { at } if !text.is_empty() => {
                let ink = self.ink_rgba();
                let px = (self.width * 6.0 + 12.0) / self.zoom.max(0.05);
                let size = self.sans.size(px as f32);
                let mut img = match &self.doc {
                    Doc::Pic(d) => d.image.clone(),
                    _ => return,
                };
                crate::text::draw_rgba(
                    &mut self.sans,
                    &mut img,
                    at.0 as i32,
                    at.1 as i32 - size.ascent / 2,
                    &text,
                    size,
                    ink,
                );
                self.edit(|_| Some(img));
            }
            Ask::Detail(key) => self.detail_submit(key, &text),
            Ask::Picture if !text.is_empty() => self.picture_from(Path::new(&text)),
            Ask::SaveAs => self.save_as(&text),
            Ask::Merge if !text.is_empty() => self.merge(Path::new(&text)),
            Ask::Extract if !text.is_empty() => self.extract(&text),
            Ask::Password { .. } => {
                if let Some(path) = self.current().cloned() {
                    self.open_pdf(path, Some(p.text.clone()));
                    self.refit();
                }
            }
            Ask::Lock if !p.text.is_empty() => {
                self.ask(Ask::LockAgain(p.text.clone()), "The same password again:")
            }
            Ask::LockAgain(first) => {
                if first == p.text {
                    self.start_lock(first);
                } else {
                    self.flash("The passwords differ; nothing locked", true);
                }
            }
            Ask::Note { page, u, v } if !text.is_empty() => {
                self.add_note(page, u, v, p.text.clone())
            }
            Ask::Comment(id) => self.comment_submit(id, p.text.trim_end()),
            Ask::Watermark if !text.is_empty() => {
                self.wm_text = text;
                self.wm_logo = None;
                self.wm_layer = None;
                self.start_adjust(Adjust::Watermark {
                    place: 0,
                    size: 30,
                    opacity: 70,
                });
            }
            Ask::BatchValue(row) => {
                if let Some(crate::panels::Panel::Batch(bp)) = &mut self.panel {
                    match row {
                        0 if !text.is_empty() => bp.custom = text,
                        2 => bp.rename = (!text.is_empty()).then_some(text),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn toggle_gallery(&mut self) {
        self.gallery = !self.gallery;
        if !self.gallery {
            self.jobs.drop_where(|j| matches!(j, Job::Thumb { .. }));
        }
        self.dirty = true;
    }

    /// Keys of the gallery; false when the key is not one of them.
    fn gallery_key(&mut self, sym: u32) -> bool {
        let cols = self.gallery_cols() as i64;
        let n = self.list.len() as i64;
        if n == 0 {
            return false;
        }
        let i = self.index as i64;
        let to = match sym {
            keys::RIGHT => i + 1,
            keys::LEFT => i - 1,
            keys::DOWN => i + cols,
            keys::UP => i - cols,
            keys::NEXT => i + cols * 3,
            keys::PRIOR => i - cols * 3,
            keys::HOME => 0,
            keys::END => n - 1,
            keys::RETURN | keys::KP_ENTER | 0x20 => {
                self.gallery = false;
                self.refit();
                return true;
            }
            keys::ESCAPE | 0x67 => {
                self.gallery = false;
                return true;
            }
            0x6d => {
                self.toggle_mark(self.index);
                return true;
            }
            0x62 => {
                self.open_batch(None);
                return true;
            }
            _ => return false,
        };
        let to = to.clamp(0, n - 1) as usize;
        if to != self.index {
            self.go(to);
        }
        self.gallery_follow();
        true
    }

    pub fn gallery_cell(&self) -> (i32, i32) {
        let th = self.ui.size(self.font_px).height;
        (176, 176 + th + 8)
    }

    pub fn gallery_cols(&self) -> i32 {
        let (cw, _) = self.gallery_cell();
        ((self.view().w - 16) / (cw + 12)).max(1)
    }

    fn gallery_follow(&mut self) {
        let (_, ch) = self.gallery_cell();
        let row = self.index as i32 / self.gallery_cols();
        let v = self.view();
        let top = row * (ch + 12);
        if top < self.gallery_scroll {
            self.gallery_scroll = top;
        } else if top + ch + 24 > self.gallery_scroll + v.h {
            self.gallery_scroll = top + ch + 24 - v.h;
        }
    }

    fn gallery_hit(&self, x: i32, y: i32) -> Option<usize> {
        let (cw, ch) = self.gallery_cell();
        let v = self.view();
        let cols = self.gallery_cols();
        let left = v.x + (v.w - cols * (cw + 12) + 12) / 2;
        let (gx, gy) = (x - left, y - v.y - 12 + self.gallery_scroll);
        if gx < 0 || gy < 0 {
            return None;
        }
        let (c, r) = (gx / (cw + 12), gy / (ch + 12));
        if c >= cols || gx % (cw + 12) >= cw {
            return None;
        }
        let i = (r * cols + c) as usize;
        (i < self.list.len()).then_some(i)
    }

    fn press(&mut self, e: ButtonPressEvent) {
        let (x, y) = (e.event_x as i32, e.event_y as i32);
        let ctrl = e.state.contains(KeyButMask::CONTROL);
        self.mouse = (x, y);
        self.dirty = true;
        if self.help {
            self.help = false;
            return;
        }
        match e.detail {
            4 | 5 => {
                let up = e.detail == 4;
                if self.panel_scroll(up) {
                    return;
                }
                if self.pages_view {
                    self.strip_scroll = (self.strip_scroll + if up { -80 } else { 80 }).max(0);
                } else if self.gallery {
                    self.gallery_scroll = (self.gallery_scroll + if up { -80 } else { 80 }).max(0);
                } else if matches!(self.doc, Doc::Pdf(_)) && !ctrl {
                    self.scroll_by(if up { -80.0 } else { 80.0 });
                } else if self.slides.is_some() {
                    self.step(if up { -1 } else { 1 });
                } else {
                    self.zoom_at(if up { 1.15 } else { 1.0 / 1.15 }, (x, y));
                }
                return;
            }
            8 => {
                self.step(-1);
                return;
            }
            9 => {
                self.step(1);
                return;
            }
            3 => {
                self.tool = Tool::None;
                self.placing = None;
                self.crop = None;
                return;
            }
            1 => {}
            _ => return,
        }
        if self.menu.is_some() && self.menu_click(x, y) {
            return;
        }
        if self.bar_click(x, y) {
            return;
        }
        if let Some(r) = self.suggest_hit {
            if r.contains(x, y) && self.edit.is_some() {
                self.fill_suggestion();
                return;
            }
        }
        if self.panel_click(x, y) {
            return;
        }
        if self.pad.is_some() {
            let r = self.pad_rect();
            if r.contains(x, y) {
                if let Some(p) = &mut self.pad {
                    p.push(vec![((x - r.x) as f64, (y - r.y) as f64)]);
                }
                self.drag = Drag::Pad;
            }
            return;
        }
        if self.gallery {
            if let Some(i) = self.gallery_hit(x, y) {
                if ctrl {
                    self.toggle_mark(i);
                } else if i == self.index {
                    self.gallery = false;
                    self.refit();
                } else {
                    self.go(i);
                }
            }
            return;
        }
        if self.pages_view {
            self.pages_click(x, y);
            return;
        }
        if self.placing.is_some() {
            self.follow_pointer(x, y);
            if matches!(self.doc, Doc::Pdf(_)) {
                self.put_down();
            }
            return;
        }
        if let (Tool::Mark(m), Some(at)) =
            (self.tool, self.pdf().and_then(|d| self.page_at(d, x, y)))
        {
            self.place_mark(at.0, at.1, at.2, m);
            return;
        }
        let on_stamp = self.pdf().and_then(|d| self.stamp_at(d, x, y));
        if on_stamp.is_none() && self.tool == Tool::None && self.field_click(x, y) {
            return;
        }
        if matches!(self.doc, Doc::Pdf(_)) && self.tool != Tool::None && self.pdf_press(x, y) {
            return;
        }
        if self.tool == Tool::Pick && matches!(self.doc, Doc::Pic(_)) {
            self.pick_at(x, y);
            self.pick_copy();
            return;
        }
        match &self.doc {
            Doc::Pdf(d) => {
                let hit = self.stamp_at(d, x, y);
                let at = self.page_at(d, x, y);
                let press = Drag::Press {
                    x,
                    y,
                    ox: self.ox,
                    oy: self.oy,
                    scroll: self.scroll,
                };
                if hit.is_none() && e.state.contains(KeyButMask::SHIFT) {
                    if let Some((page, u, v)) = at {
                        self.start_select(page, u, v);
                        return;
                    }
                }
                self.text_sel = None;
                // Typing in this text: the click moves the cursor.
                let editing = match (hit, self.edit.as_ref().map(|e| e.on)) {
                    (Some((i, false)), Some(crate::fill::Target2::Stamp(k))) => i == k,
                    _ => false,
                };
                if editing {
                    if let Some((i, _)) = hit {
                        self.edit_click(i, x, y);
                    }
                    return;
                }
                if hit.is_some() || !self.form {
                    self.stop_edit(false);
                }
                let snap = self.pdf().map(|d| crate::fill::Snap {
                    stamps: d.stamps.clone(),
                    fields: d.fields.clone(),
                });
                let Doc::Pdf(d) = &mut self.doc else { return };
                if let Some((i, corner)) = hit {
                    d.sel = Some(i);
                    let s = &d.stamps[i];
                    if let Some(snap) = snap {
                        self.drag_snap = Some((snap, s.u, s.v, s.w));
                    }
                    if corner {
                        self.drag = Drag::Resize { idx: i };
                    } else if let Some((_, u, v)) = at {
                        self.drag = Drag::Move {
                            idx: i,
                            du: u - s.u,
                            dv: v - s.v,
                        };
                    }
                } else {
                    d.sel = None;
                    self.drag = press;
                }
            }
            Doc::Pic(_) => {
                let p = self.to_image(x, y);
                self.drag = match self.tool {
                    Tool::None => Drag::Press {
                        x,
                        y,
                        ox: self.ox,
                        oy: self.oy,
                        scroll: self.scroll,
                    },
                    Tool::Pen => Drag::Line(vec![p]),
                    Tool::Text => {
                        self.ask(Ask::PicText { at: p }, "Text:");
                        Drag::None
                    }
                    _ => Drag::Rect(p, p),
                };
            }
            _ => {}
        }
    }

    fn motion(&mut self, x: i32, y: i32) {
        self.mouse = (x, y);
        if self.placing.is_some() {
            self.follow_pointer(x, y);
            return;
        }
        if matches!(self.drag, Drag::None) && (self.form || self.menu.is_some()) {
            // Buttons and the place under the pointer light up.
            self.dirty = true;
        }
        if matches!(self.drag, Drag::PdfLine { .. } | Drag::PdfRect { .. }) {
            self.pdf_motion(x, y);
            return;
        }
        if matches!(self.drag, Drag::None) {
            if self.tool == Tool::Pick && matches!(self.doc, Doc::Pic(_)) {
                self.pick_at(x, y);
            } else if matches!(self.doc, Doc::Pdf(_)) && !self.gallery && !self.pages_view {
                self.hover_at(x, y);
            }
        }
        let zoom = self.zoom;
        match &mut self.drag {
            Drag::None | Drag::PdfLine { .. } | Drag::PdfRect { .. } => return,
            Drag::Select => {
                self.select_to(x, y);
                return;
            }
            Drag::Press {
                x: px,
                y: py,
                ox,
                oy,
                scroll,
            } => {
                if (x - *px).abs() + (y - *py).abs() > 4 {
                    self.drag = Drag::Pan {
                        x: *px,
                        y: *py,
                        ox: *ox,
                        oy: *oy,
                        scroll: *scroll,
                    };
                    self.motion(x, y);
                }
                return;
            }
            Drag::Pan {
                x: px,
                y: py,
                ox,
                oy,
                scroll,
            } => {
                let (dx, dy) = ((x - *px) as f64, (y - *py) as f64);
                let (nx, ny, ns) = (*ox + dx, *oy + dy, *scroll - dy);
                self.fit = false;
                match self.doc {
                    Doc::Pdf(_) => {
                        self.scroll = ns;
                        self.ox = nx;
                    }
                    _ => {
                        self.ox = nx;
                        self.oy = ny;
                    }
                }
                self.clamp_pan();
            }
            Drag::Line(points) => {
                let p = ((x as f64 - self.ox) / zoom, (y as f64 - self.oy) / zoom);
                if points
                    .last()
                    .is_none_or(|l| (l.0 - p.0).abs() + (l.1 - p.1).abs() > 0.5 / zoom)
                {
                    points.push(p);
                }
            }
            Drag::Rect(_, b) => {
                *b = ((x as f64 - self.ox) / zoom, (y as f64 - self.oy) / zoom);
            }
            Drag::Pad => {
                let r = self.pad_rect();
                if let Some(s) = self.pad.as_mut().and_then(|p| p.last_mut()) {
                    s.push((
                        (x - r.x).clamp(0, r.w) as f64,
                        (y - r.y).clamp(0, r.h) as f64,
                    ));
                }
            }
            Drag::Move { idx, du, dv } => {
                let (idx, du, dv) = (*idx, *du, *dv);
                let hit = match &self.doc {
                    Doc::Pdf(d) => self.page_at(d, x, y),
                    _ => None,
                };
                if let (Doc::Pdf(d), Some((page, u, v))) = (&mut self.doc, hit) {
                    let s = &mut d.stamps[idx];
                    s.page = page;
                    s.u = u - du;
                    s.v = v - dv;
                }
            }
            Drag::Resize { idx } => {
                let idx = *idx;
                let hit = match &self.doc {
                    Doc::Pdf(d) => self.page_at(d, x, y),
                    _ => None,
                };
                if let (Doc::Pdf(d), Some((_, u, v))) = (&mut self.doc, hit) {
                    let s = &mut d.stamps[idx];
                    let w = (u - s.u).max(6.0);
                    match &mut s.kind {
                        pdf::Kind::Picture { w: iw, h: ih, .. } => {
                            s.w = w;
                            s.h = w * *ih as f64 / (*iw).max(1) as f64;
                        }
                        pdf::Kind::Mark(_) => {
                            let side = w.max(v - s.v).clamp(4.0, 120.0);
                            s.w = side;
                            s.h = side;
                        }
                        pdf::Kind::Text(t) => {
                            // The height sets the size (a line's, or all lines').
                            let lines = t.lines().len().max(1) as f64;
                            let h = (v - s.v).max(5.0);
                            let k = if t.cells.is_empty() {
                                h / (lines * pdf::TEXT_HEIGHT * t.size)
                            } else {
                                1.0 + (h - s.h) / s.h.max(1.0)
                            };
                            t.size = (t.size * k).clamp(4.0, 96.0);
                            s.refit();
                        }
                    }
                }
            }
        }
        self.dirty = true;
    }

    fn release(&mut self, _x: i32, _y: i32) {
        if self.pdf_release() {
            return;
        }
        if matches!(self.drag, Drag::Select) {
            self.drag = Drag::None;
            if self.tool.markup().is_some() {
                let t = self.tool;
                if self.text_sel.is_some() && !self.apply_markup(t) {
                    let words = self.pdf().is_some_and(|d| d.words.is_some());
                    if words {
                        self.text_sel = None;
                        self.flash("No text there (a scan? M then O reads it)", false);
                    } else {
                        self.pending_markup = true;
                    }
                } else {
                    self.text_sel = None;
                }
                return;
            }
            self.end_select();
            return;
        }
        if matches!(self.drag, Drag::Pad) {
            self.drag = Drag::None;
            return;
        }
        if matches!(self.drag, Drag::Pan { .. }) {
            self.drag = Drag::None;
            return;
        }
        self.finish_drag();
    }
}

fn pic_doc(path: PathBuf, pic: picture::Picture) -> PicDoc {
    PicDoc {
        path,
        image: pic.image,
        frames: pic.frames,
        first_delay: pic.first_delay,
        frame: 0,
        next_frame: None,
        facts: pic.facts,
        undo: Vec::new(),
        redo: Vec::new(),
        modified: false,
        generation: 1,
        xmp_gps: None,
    }
}

/// A pen line with the soft edge of ink, onto a transparent picture.
fn ink_stroke(img: &mut RgbaImage, line: &[(f64, f64)], rgb: [u8; 3], width: f64) {
    let mut cover: HashMap<(i32, i32), f32> = HashMap::new();
    let segs: Vec<((f64, f64), (f64, f64))> = if line.len() == 1 {
        vec![(line[0], line[0])]
    } else {
        line.windows(2).map(|w| (w[0], w[1])).collect()
    };
    for (a, b) in segs {
        picture::brush_segment(a, b, width / 2.0, |x, y, c| {
            let e = cover.entry((x, y)).or_insert(0.0);
            if c > *e {
                *e = c;
            }
        });
    }
    for ((x, y), c) in cover {
        if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
            let p = img.get_pixel_mut(x as u32, y as u32);
            let a = (c * 255.0) as u8;
            if a > p.0[3] {
                *p = image::Rgba([rgb[0], rgb[1], rgb[2], a]);
            }
        }
    }
}

/// A drawn line, its jitter taken out (a pen or a finger shakes): each
/// point the mean of its neighbours, the ends kept.
fn smooth(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    if line.len() < 4 {
        return line.to_vec();
    }
    let mut out = Vec::with_capacity(line.len());
    for i in 0..line.len() {
        if i == 0 || i + 1 == line.len() {
            out.push(line[i]);
            continue;
        }
        let a = i.saturating_sub(2);
        let b = (i + 2).min(line.len() - 1);
        let n = (b - a + 1) as f64;
        let (sx, sy) = line[a..=b]
            .iter()
            .fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        out.push((sx / n, sy / n));
    }
    out
}

pub fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// The character a keysym types (Latin-1 and Unicode keysyms).
pub fn keysym_char(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(sym),
        0x0100_0000..=0x0110_ffff => char::from_u32(sym - 0x0100_0000),
        _ => None,
    }
}

/// NIRUKIT's shell runs the window. NIRUEDITVIEW draws a whole frame into
/// its own canvas when something changed (`prepare`), and each tile the
/// shell sends is copied from it (`paint`), so the look is the same as
/// when it sent the frame itself.
impl nirukit::shell::App for App {
    fn paint(&mut self, f: &mut nirukit::shell::Frame) {
        let t = self.cv.tile;
        f.cv.blit(Rect::new(0, 0, t.w, t.h), self.cv.pixels());
    }

    fn dirty(&mut self, out: &mut Vec<Rect>) {
        out.push(Rect::new(0, 0, self.cv.tile.w, self.cv.tile.h));
    }

    fn resize(&mut self, w: i32, h: i32) {
        if w != self.cv.tile.w || h != self.cv.tile.h {
            self.cv = Canvas::new(w, h);
            self.scaled = None;
            self.refit();
            self.dirty = true;
        }
    }

    fn prepare(&mut self, _text: &mut Text, th: &nirukit::theme::Theme) {
        let pal = theme::from_kit(&th.palette);
        if pal != self.pal {
            self.pal = pal;
            self.dirty = true;
        }
        if *th != self.kit_theme {
            self.kit_theme = th.clone();
        }
        // HiDPI: the text and everything sized by it follow the scale.
        let font_px = self.font_base * nirukit::look::scale();
        if font_px != self.font_px {
            self.font_px = font_px;
            self.dirty = true;
        }
        if self.dirty {
            // The pages on screen at this size and zoom are asked for
            // before the frame, as the old loop did on every turn.
            self.advance();
            self.draw();
            self.dirty = false;
        }
    }

    fn key(&mut self, _k: &nirukit::shell::KeyEv) -> Redraw {
        Redraw::None
    }

    fn mouse(&mut self, _m: nirukit::shell::Mouse) -> Redraw {
        Redraw::None
    }

    fn poll(&mut self) -> Redraw {
        while let Ok(done) = self.jobs.rx.try_recv() {
            self.job_done(done);
        }
        self.task_tick();
        self.advance();
        self.redraw()
    }

    fn next_tick(&self) -> Option<Instant> {
        self.due()
    }

    fn tick(&mut self) -> Redraw {
        self.advance();
        self.redraw()
    }

    fn visible(&mut self, _v: bool) {}

    fn title(&self) -> &str {
        &self.win.title
    }

    fn wants_quit(&self) -> bool {
        self.quit
    }

    fn opened(&mut self, x: &mut X) {
        self.ext = Some(x.ext());
        let _ = x.set_xdnd_aware(x.win);
    }

    fn take_fullscreen(&mut self) -> Option<bool> {
        let w = &mut self.win;
        (w.fullscreen != w.sent_fullscreen).then(|| {
            w.sent_fullscreen = w.fullscreen;
            w.fullscreen
        })
    }

    /// The clipboard: the PNG bytes of a picture, or text from a PDF when
    /// there is text. A picture larger than one request goes with INCR.
    fn update(&mut self, x: &mut X) -> Redraw {
        if std::mem::take(&mut self.win.claim_clipboard) {
            if let Some(ext) = self.ext {
                let offer = if self.clip_text.is_empty() {
                    Offer::png(&ext, std::mem::take(&mut self.clip_png))
                } else {
                    Offer::text(&ext, &self.clip_text)
                };
                let _ = x.own_selection(x.atoms.clipboard, offer);
            }
        }
        Redraw::None
    }

    fn event(&mut self, x: &mut X, ev: &Event) -> Option<Redraw> {
        App::event(self, x, ev)
    }
}

/// Open the window (two thirds of the screen wide, three quarters high)
/// and run until the app quits.
pub fn run(paths: Vec<PathBuf>, batch: bool, started: Instant) -> Result<(), String> {
    let (c, screen) = x11rb::connect(None).map_err(|e| format!("no X display: {e}"))?;
    let (sw, sh) = nirukit::x::screen_of(&c, screen);
    let (w, h) = ((sw * 2 / 3).max(640).min(sw), (sh * 3 / 4).max(480).min(sh));
    let files: Vec<PathBuf> = paths
        .iter()
        .filter(|p| p.is_file() && picture::is_picture(p))
        .cloned()
        .collect();
    let mut app = App::new(paths)?;
    if batch {
        app.open_batch((files.len() > 1).then_some(files));
    }
    let opts = nirukit::shell::Opts {
        title: "NIRUEDITVIEW",
        class: "nirueditview\0NIRUEDITVIEW",
        size: (w as u16, h as u16),
        pos: (0, 0),
        min: (1, 1),
        kind: nirukit::x::Kind::Normal,
        icon: |_| Vec::new(),
        watch: Vec::new(),
        claim: None,
        conn: Some((c, screen)),
    };
    let r = nirukit::shell::run(&mut app, opts, started).map_err(|e| e.to_string());
    app.remember_here();
    r
}
