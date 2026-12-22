//! The key table: what each key does, for a picture and for a PDF, and the
//! help drawn from it (NIRUKIT's key standard: `?`/`F1` help, `Esc` closes
//! the top layer and then the window, `Ctrl+Q`/`Ctrl+W` quit, `/`/`Ctrl+F`
//! find in a PDF). The modal layers (a question, the signature pad, the
//! slideshow, light and straighten, the find bar, the gallery, the pages
//! view, the form) read their few keys themselves, before this table.
use nirukit::keys::{Keymap, Standard};
use nirukit::shell::KeyEv;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Help,
    Close,
    Quit,
    Find,
    Next,
    Prev,
    NextFile,
    PrevFile,
    Up,
    Down,
    First,
    Last,
    ZoomIn,
    ZoomOut,
    Fit,
    Actual,
    FitWidth,
    Fullscreen,
    Gallery,
    Slides,
    Info,
    Sort,
    Delete,
    Copy,
    Wallpaper,
    Enter,
    RotateRight,
    RotateLeft,
    Mirror,
    Flip,
    Crop,
    Pen,
    Arrow,
    Box,
    TextTool,
    Blur,
    Ink,
    Thinner,
    Thicker,
    Resize,
    Light,
    Straighten,
    Undo,
    Redo,
    SaveCopy,
    Overwrite,
    SaveAs,
    SavePrivate,
    Sign,
    NewSign,
    PdfText,
    Date,
    Cross,
    Form,
    Initials,
    Details,
    FillDetails,
    EveryPage,
    Picture,
    Style,
    SaveLocked,
    Pages,
    Highlight,
    Underline,
    Strike,
    Note,
    DrawInk,
    Redact,
    Annots,
    Outline,
    Spread,
    Tools,
    Print,
    Recent,
    Colour,
    Enhance,
    Detail,
    Watermark,
    Frame,
    Picker,
    Mark,
    MarkAll,
    Batch,
}

/// The keys for a picture (also the empty window) or a PDF.
pub fn keymap(pdf: bool) -> Keymap<Act> {
    let m = Keymap::new()
        .standard(Standard {
            help: Act::Help,
            close: Act::Close,
            quit: None,
            close_window: None,
            find: pdf.then_some(Act::Find),
        })
        .bind(
            "Ctrl+Q, Ctrl+W, q",
            Act::Quit,
            "Quit (asks first with unsaved changes)",
        )
        .section("Browse")
        .bind(
            "Right, Space, PgDn",
            Act::Next,
            if pdf { "Next page" } else { "Next picture" },
        )
        .bind(
            "Left, Backspace, PgUp",
            Act::Prev,
            if pdf {
                "Previous page"
            } else {
                "Previous picture"
            },
        );
    let m = if pdf {
        m.bind("Down", Act::Down, "Scroll down")
            .bind("Up", Act::Up, "Scroll up")
    } else {
        m
    };
    let m = m
        .bind("]", Act::NextFile, "Next file")
        .bind("[", Act::PrevFile, "Previous file")
        .bind("Home", Act::First, "First")
        .bind("End", Act::Last, "Last")
        .bind("+, =", Act::ZoomIn, "Zoom in")
        .bind("-", Act::ZoomOut, "Zoom out")
        .bind("0", Act::Fit, "Fit")
        .bind("1", Act::Actual, "Actual size");
    let m = if pdf {
        m.bind("w", Act::FitWidth, "Fit the width")
    } else {
        m
    };
    let m = m
        .bind("f, F11", Act::Fullscreen, "Full screen")
        .bind("g", Act::Gallery, "Gallery")
        .bind(
            if pdf { "F5" } else { "s, F5" },
            Act::Slides,
            "Slideshow (Space pauses, + - pace)",
        )
        .bind("i", Act::Info, "Details: size, date, camera")
        .bind("o", Act::Sort, "Sort by name, date or size")
        .bind(
            "Delete",
            Act::Delete,
            if pdf {
                "Remove the chosen stamp, else move to the trash (asks first)"
            } else {
                "Move to the trash (asks first)"
            },
        )
        .bind(
            "Ctrl+C",
            Act::Copy,
            if pdf {
                "Copy the text chosen"
            } else {
                "Copy the picture"
            },
        )
        .bind(
            "Enter, ~KP_Enter",
            Act::Enter,
            "Cut the crop frame; open from the gallery",
        );
    if pdf {
        m.section("Fill in and sign")
            .bind(
                "e",
                Act::Form,
                "The fill bar: click a field or anywhere on the page and type",
            )
            .bind("t", Act::PdfText, "Type on the page: click where it goes")
            .bind(
                "x",
                Act::Cross,
                "Marks: X again for ✓ ✗ ●, click a box to tick it",
            )
            .bind(
                "d",
                Act::Date,
                "Today's date (D on a date: the next format)",
            )
            .bind("s", Act::Sign, "Put your signature")
            .bind("Shift+S", Act::NewSign, "Draw a new signature")
            .bind(
                "Shift+I",
                Act::Initials,
                "Put your initials (drawn the first time)",
            )
            .bind(
                "Ctrl+E",
                Act::EveryPage,
                "Put the stamp chosen on every page",
            )
            .bind("Shift+P", Act::Picture, "Put a picture (photo, logo, ID)")
            .bind(
                "Ctrl+D",
                Act::Details,
                "My details: put one in, or change them",
            )
            .bind(
                "Ctrl+Shift+D",
                Act::FillDetails,
                "Fill every field that asks for my details",
            )
            .bind(
                "Shift+T",
                Act::Style,
                "Text style: font, size, colour, alignment",
            )
            .section("PDF")
            .bind(
                "p",
                Act::Pages,
                "Pages: R turn, Delete, Shift+arrows move, M add a PDF, E save apart",
            )
            .bind(
                "k",
                Act::Ink,
                "Ink colour (with H, U, N, Shift+D: their colour)",
            )
            .bind("Comma", Act::Thinner, "Thinner line")
            .bind(".", Act::Thicker, "Thicker line")
            .section("Notes and marks")
            .bind(
                "h",
                Act::Highlight,
                "Highlight: drag over text (or the text chosen)",
            )
            .bind("u", Act::Underline, "Underline text")
            .bind("Shift+X", Act::Strike, "Strike out text")
            .bind("n", Act::Note, "Sticky note: click where it goes")
            .bind("Shift+D", Act::DrawInk, "Draw freehand on the page")
            .bind(
                "a",
                Act::Annots,
                "Notes and marks: Enter shows, E changes, Delete removes",
            )
            .bind(
                "r",
                Act::Redact,
                "Redact: drag a box (or the text chosen); removed for real when saved",
            )
            .section("Read")
            .bind("b", Act::Outline, "Outline (bookmarks)")
            .bind("2", Act::Spread, "Two pages side by side")
            .bind("Ctrl+O", Act::Recent, "Recent files")
            .bind(
                "m",
                Act::Tools,
                "Tools: searchable (OCR), smaller, lock, pages as pictures",
            )
            .bind("Ctrl+P", Act::Print, "Print")
            .section("Save")
            .bind("Ctrl+Z", Act::Undo, "Undo")
            .bind("Ctrl+Y, Ctrl+Shift+Z", Act::Redo, "Redo")
            .bind(
                "Ctrl+S",
                Act::SaveCopy,
                "Save a copy: \"name (filled).pdf\", annotated or redacted",
            )
            .bind(
                "Ctrl+Shift+S",
                Act::SaveLocked,
                "Save the filled form locked (flattened)",
            )
    } else {
        m.bind("Shift+W", Act::Wallpaper, "Make the picture the wallpaper")
            .section("Edit the picture")
            .bind("r", Act::RotateRight, "Rotate right")
            .bind("Shift+R", Act::RotateLeft, "Rotate left")
            .bind("h", Act::Mirror, "Mirror")
            .bind("v", Act::Flip, "Flip upside down")
            .bind("c", Act::Crop, "Crop: drag a frame, Enter")
            .bind("p", Act::Pen, "Pen")
            .bind("a", Act::Arrow, "Arrow")
            .bind("b", Act::Box, "Box")
            .bind("t", Act::TextTool, "Text")
            .bind("x", Act::Blur, "Pixelate (faces, numbers)")
            .bind("k", Act::Ink, "Ink colour")
            .bind("Comma", Act::Thinner, "Thinner line")
            .bind(".", Act::Thicker, "Thicker line")
            .bind("Ctrl+R", Act::Resize, "Resize")
            .bind(
                "l",
                Act::Light,
                "Light: brightness (Up Down), contrast (Left Right)",
            )
            .bind(
                "z",
                Act::Straighten,
                "Straighten: Left Right turn, Enter cuts",
            )
            .bind(
                "Shift+A",
                Act::Enhance,
                "Auto-enhance (light, contrast, colour)",
            )
            .bind(
                "Shift+L",
                Act::Colour,
                "Colour: saturation (Up Down), warmth (Left Right)",
            )
            .bind("d", Act::Detail, "Detail: Left blurs, Right sharpens")
            .bind("w", Act::Watermark, "Watermark: text, or drop a logo")
            .bind("Shift+F", Act::Frame, "Frame around the picture")
            .bind(
                "Shift+C",
                Act::Picker,
                "Colour picker: a click copies #rrggbb",
            )
            .section("Many pictures")
            .bind(
                "m",
                Act::Mark,
                "Mark for a batch (also Ctrl+click in the gallery)",
            )
            .bind("Ctrl+A", Act::MarkAll, "Mark all")
            .bind(
                "Ctrl+B",
                Act::Batch,
                "Batch: resize, convert, rename, strip location, a PDF",
            )
            .bind("Ctrl+O", Act::Recent, "Recent files")
            .bind("Ctrl+P", Act::Print, "Print")
            .section("Save")
            .bind("Ctrl+Z", Act::Undo, "Undo")
            .bind("Ctrl+Y, Ctrl+Shift+Z", Act::Redo, "Redo")
            .bind("Ctrl+S", Act::SaveCopy, "Save a copy (name-edited)")
            .bind(
                "Ctrl+Shift+S",
                Act::Overwrite,
                "Replace the original (asks first)",
            )
            .bind(
                "e",
                Act::SaveAs,
                "Save as jpg (with a quality), png or webp",
            )
            .bind(
                "Ctrl+L",
                Act::SavePrivate,
                "Save a copy without location and camera",
            )
    }
}

/// What the mouse does, shown under the keys.
pub fn mouse_help(pdf: bool) -> &'static [(&'static str, &'static str)] {
    if pdf {
        &[
            ("Wheel", "scroll; Ctrl+wheel zooms"),
            ("Drag", "move around; a click at the edge turns the page"),
            ("Drag, corner", "move, resize a stamp"),
            ("Shift+drag", "choose text; Ctrl+C copies it"),
            ("Click a link", "follow it (web links open in the browser)"),
            ("Click a note", "change its text"),
            ("Click a field", "type in it (fill bar on: E)"),
            (
                "Click the page",
                "with the fill bar: type there, snapped to a line or box",
            ),
            ("Double click", "full screen (not while filling)"),
        ]
    } else {
        &[
            ("Wheel", "zoom"),
            ("Drag", "move around"),
            ("Ctrl+click", "mark in the gallery"),
            ("Double click", "full screen"),
        ]
    }
}

/// A key as the table reads it. Alt is left out (the keys never looked at
/// it), and the keypad's plus and minus are the main ones.
pub fn event(sym: u32, ctrl: bool, shift: bool) -> KeyEv {
    let sym = match sym {
        crate::x::keys::KP_ADD => 0x2b,
        crate::x::keys::KP_SUBTRACT => 0x2d,
        s => s,
    };
    KeyEv {
        sym,
        ctrl,
        shift,
        alt: false,
        logo: false,
        base: if (0x41..=0x5a).contains(&sym) {
            sym + 0x20
        } else {
            sym
        },
        ch: crate::app::keysym_char(sym),
    }
}

/// The action of a key: the exact keys first; a key that is not a letter
/// also works with Ctrl or Shift held, as it always did (Ctrl+Right,
/// Shift+Space, Ctrl+?).
pub fn lookup(map: &Keymap<Act>, k: &KeyEv) -> Option<Act> {
    map.lookup(k).or_else(|| {
        let letter = k.ch.is_some_and(|c| c.is_ascii_alphabetic());
        (!letter && (k.ctrl || k.shift)).then(|| {
            let plain = KeyEv {
                ctrl: false,
                shift: false,
                ..k.clone()
            };
            map.lookup(&plain)
        })?
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::x::keys;

    #[test]
    fn tables_are_sound() {
        for pdf in [false, true] {
            let m = keymap(pdf);
            assert!(m.problems().is_empty(), "{pdf}: {:?}", m.problems());
        }
    }

    #[test]
    fn keys_as_before() {
        let pic = keymap(false);
        let pdf = keymap(true);
        let k = |s: u32, c: bool, sh: bool| event(s, c, sh);
        // The standard keys.
        assert_eq!(lookup(&pic, &k(0x3f, false, true)), Some(Act::Help));
        assert_eq!(lookup(&pic, &k(keys::F1, false, false)), Some(Act::Help));
        assert_eq!(
            lookup(&pic, &k(keys::ESCAPE, false, false)),
            Some(Act::Close)
        );
        assert_eq!(lookup(&pic, &k(0x71, true, false)), Some(Act::Quit));
        assert_eq!(lookup(&pic, &k(0x77, true, false)), Some(Act::Quit));
        assert_eq!(lookup(&pic, &k(0x71, false, false)), Some(Act::Quit));
        assert_eq!(lookup(&pdf, &k(0x66, true, false)), Some(Act::Find));
        assert_eq!(lookup(&pdf, &k(0x2f, false, false)), Some(Act::Find));
        // No find on pictures; plain F is full screen there and in PDFs.
        assert_eq!(lookup(&pic, &k(0x66, true, false)), None);
        assert_eq!(lookup(&pic, &k(0x66, false, false)), Some(Act::Fullscreen));
        assert_eq!(lookup(&pdf, &k(0x66, false, false)), Some(Act::Fullscreen));
        // Letters that mean another thing in a PDF.
        assert_eq!(lookup(&pic, &k(0x73, false, false)), Some(Act::Slides));
        assert_eq!(lookup(&pdf, &k(0x73, false, false)), Some(Act::Sign));
        assert_eq!(lookup(&pdf, &k(0x53, false, true)), Some(Act::NewSign));
        assert_eq!(lookup(&pic, &k(0x52, false, true)), Some(Act::RotateLeft));
        assert_eq!(lookup(&pic, &k(0x57, false, true)), Some(Act::Wallpaper));
        assert_eq!(lookup(&pdf, &k(0x77, false, false)), Some(Act::FitWidth));
        assert_eq!(lookup(&pic, &k(0x53, true, true)), Some(Act::Overwrite));
        assert_eq!(lookup(&pdf, &k(0x53, true, true)), Some(Act::SaveLocked));
        assert_eq!(lookup(&pdf, &k(0x73, true, false)), Some(Act::SaveCopy));
        assert_eq!(lookup(&pdf, &k(0x49, false, true)), Some(Act::Initials));
        assert_eq!(lookup(&pdf, &k(0x64, true, false)), Some(Act::Details));
        assert_eq!(lookup(&pdf, &k(0x65, true, false)), Some(Act::EveryPage));
        assert_eq!(lookup(&pic, &k(0x5a, true, true)), Some(Act::Redo));
        assert_eq!(lookup(&pic, &k(0x79, true, false)), Some(Act::Redo));
        // Keys that are not letters keep working with Ctrl or Shift.
        assert_eq!(lookup(&pic, &k(keys::RIGHT, true, false)), Some(Act::Next));
        assert_eq!(lookup(&pic, &k(0x20, false, true)), Some(Act::Next));
        assert_eq!(
            lookup(&pic, &k(keys::KP_ADD, false, false)),
            Some(Act::ZoomIn)
        );
        assert_eq!(lookup(&pic, &k(0x3d, false, false)), Some(Act::ZoomIn));
        assert_eq!(
            lookup(&pic, &k(keys::KP_ENTER, false, false)),
            Some(Act::Enter)
        );
        assert_eq!(lookup(&pic, &k(0xffc2, false, false)), Some(Act::Slides));
        assert_eq!(lookup(&pdf, &k(0xffc2, false, false)), Some(Act::Slides));
        assert_eq!(lookup(&pic, &k(0x2c, false, false)), Some(Act::Thinner));
        // Letters with Ctrl that mean nothing stay nothing.
        assert_eq!(lookup(&pic, &k(0x67, true, false)), None);
        // The new tools.
        assert_eq!(lookup(&pdf, &k(0x68, false, false)), Some(Act::Highlight));
        assert_eq!(lookup(&pic, &k(0x68, false, false)), Some(Act::Mirror));
        assert_eq!(lookup(&pdf, &k(0x58, false, true)), Some(Act::Strike));
        assert_eq!(lookup(&pdf, &k(0x78, false, false)), Some(Act::Cross));
        assert_eq!(lookup(&pdf, &k(0x44, false, true)), Some(Act::DrawInk));
        assert_eq!(lookup(&pdf, &k(0x32, false, false)), Some(Act::Spread));
        assert_eq!(lookup(&pdf, &k(0x70, true, false)), Some(Act::Print));
        assert_eq!(lookup(&pic, &k(0x6f, true, false)), Some(Act::Recent));
        assert_eq!(lookup(&pic, &k(0x41, false, true)), Some(Act::Enhance));
        assert_eq!(lookup(&pic, &k(0x61, false, false)), Some(Act::Arrow));
        assert_eq!(lookup(&pic, &k(0x46, false, true)), Some(Act::Frame));
        assert_eq!(lookup(&pic, &k(0x66, false, false)), Some(Act::Fullscreen));
        assert_eq!(lookup(&pic, &k(0x61, true, false)), Some(Act::MarkAll));
    }

    #[test]
    fn help_lists_the_table() {
        let h = keymap(false).help();
        assert_eq!(h[0].rows[0].0, "?, F1");
        assert!(h.iter().any(|s| s.name == "Edit the picture"));
        let h = keymap(true).help();
        assert!(h.iter().any(|s| s.rows.iter().any(|r| r.0 == "/, Ctrl+F")));
    }
}
