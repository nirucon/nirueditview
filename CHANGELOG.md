# NIRUEDITVIEW 0.8.0 (2026-12-22)

PDF forms filled in as easily as with a web "fill and sign" tool, entirely
on your own computer.

Fill in and sign
- **Forms open ready to fill:** the fields are softly lit up, required ones
  in red with a red corner. Click a field and type where it is (`E` shows or
  hides the fill bar). `Tab` and `Shift+Tab` follow the PDF's own order,
  `Ctrl+Enter` goes to the next empty field; check boxes and radio buttons
  tick with a click or `Space`, lists open under the field. Multi-line
  fields wrap and shrink to fit; comb fields put each character in its box;
  a field's length limit is kept.
- **Click and type on flat PDFs and scans:** with the fill bar, a click
  anywhere puts a text cursor there; `Enter` starts a new line. The page's
  lines and boxes are found in the background the first time it is clicked
  (from the page as drawn, so scanned forms work too): text sits on the
  line, fits inside a box, gets one box per character in a row of boxes,
  and a click in a small square box ticks it. The place under the pointer
  is outlined first.
- **Marks:** ✓ ✗ ● from the bar or `X` (again for the next), one click
  each, centred in the box under the pointer; a second click clears it.
- **Everything stays editable:** click a text to change it, drag to move,
  the corner resizes, arrows nudge, `Delete` removes; `Ctrl+Z` and `Ctrl+Y`
  undo and redo every filling step, form values included.
- **My details** (`Ctrl+D`): name, address, postcode, city, phone, e-mail,
  personnummer, organisation and number, kept only on this computer
  (`~/.config/nirueditview/details.toml`, mode 600). Put one in from the
  picker; a field asking for one shows it underneath (click or
  `Ctrl+Space`); `Ctrl+Shift+D` fills every empty field that fits.
- **Signature and initials:** `Shift+I` draws and keeps initials like the
  signature; both are put with one click, settled on the signing line under
  the pointer, and pen or finger strokes are smoothed. `Ctrl+E` puts the
  chosen stamp on every page.
- **Date** (`D`): Swedish `2026-12-22` by default; `D` on a placed date
  switches format (`22 december 2026`, `22/12/2026`, `22.12.2026`,
  `12/22/2026`, `December 22, 2026`).
- **Picture** (`Shift+P` or drop one): a photo, logo or ID scan, moved and
  scaled like the signature (photos are stored as JPEG).
- **Text style** (`Shift+T`, `Ctrl+Up`/`Ctrl+Down`): Sans, Serif or Mono
  (Liberation; a handwriting face only when one is installed), size, black
  or blue, alignment; remembered.
- **Saving:** `Ctrl+S` writes `name (filled).pdf` (still fillable, an
  incremental update); `Ctrl+Shift+S` writes `name (filled, locked).pdf`
  with the values drawn into the pages and the fields removed. The original
  is never changed; empty required fields are named when saving. Fonts are
  embedded as subsets with a ToUnicode map, so å, ä and ö look the same in
  every viewer and can be copied and searched.
- **Make a flat form fillable** (Save menu): real AcroForm fields where its
  lines, boxes, combs and check boxes are, named after their labels
  (`name (fillable).pdf`).
- XFA forms are recognised and said to be unsupported (type on the page
  instead); encrypted PDFs that allow form filling open and are filled
  without a password.

Changed
- A signed, typed or filled copy is now `name (filled).pdf` (was
  `name-signed.pdf` or `name-filled.pdf`); filling a filled copy again
  gives `name (filled 2).pdf`.
- `T` no longer asks for the text: click where it goes and type. `X` puts
  marks instead of a cross that follows the pointer.
- Text typed into the window understands AltGr (`@`, `{`) and dead keys
  (é, ü, ñ).

Tests
- Unit tests for embedded fonts (subset, widths, ToUnicode), line and box
  detection, snapping, comb layout, åäö through `pdftotext`, flattening,
  `qpdf --check`, my details matching and their private file.
- `tests/xvfb.sh` fills an AcroForm with every kind of field, a vector flat
  form and the same form scanned (checking that text sits on the line and
  digits land in their boxes), makes a flat form fillable, and fills an
  encrypted form. CI installs `qpdf`.

# NIRUEDITVIEW 0.7.0 (2026-12-20)

Everyday picture and PDF work without another program: notes and marks on
PDFs, true redaction, OCR, smaller and locked copies, printing; more picture
edits, HEIC and camera RAW, and batches of many pictures at once.

PDF
- **Notes and marks:** `H` highlight, `U` underline, `Shift+X` strike out
  (drag over the text, or choose it first), `N` a sticky note, `Shift+D`
  freehand ink, `K` their colour. Standard annotations with appearances,
  written as an incremental update (`form-annotated.pdf`), so every viewer
  shows them. `A` lists them: `Enter` goes there, `E` changes the text,
  `Delete` removes; a click on a note changes it. `Ctrl+Z` and `Ctrl+Y`
  undo and redo them.
- **Redaction** (`R`): boxes dragged, text chosen, or every place found
  (`M`, `R`). `Ctrl+S` asks, then the text, pictures and drawings under the
  boxes are removed for real: the pages concerned become pictures with the
  boxes burnt in (checked with `pdftotext`), their remaining text read again
  by OCR when Tesseract is installed, and their form fields removed.
- **Tools** (`M`): OCR (Tesseract, Swedish and English, an invisible text
  layer, pages with text left alone), a smaller copy, a copy locked with a
  password (AES-256), every page as PNG or JPEG.
- **Locked PDFs** open after a password prompt (shown as dots); the
  unlocked copy stays in the private runtime folder; what is saved from it
  is locked again with the same password.
- **Outline** (`B`), **links** (a click follows them; web and mail links
  open in the browser, the bottom bar shows where a link goes), **two pages
  side by side** (`2`).
- **Print** (`Ctrl+P`, pictures too): printer, pages and copies, through
  CUPS `lp`.
- **Recent files** (`Ctrl+O`, shown when started without a file); a PDF
  opens on the page it was left on.

Pictures
- **Auto-enhance** (`Shift+A`), **colour** (`Shift+L`: saturation and
  warmth), **detail** (`D`: blur or sharpen), **watermark** (`W`: a text or
  a dropped logo, placed in a corner or the middle, sized and faded),
  **frame** (`Shift+F`), each previewed before `Enter`. **Colour picker**
  (`Shift+C`): a click copies `#rrggbb`.
- **HEIC, HEIF, AVIF** (libheif's `heif-dec`, run only for such a file) and
  **camera RAW** (the embedded preview, or LibRaw when it is small). Edits
  of them are saved as JPEG.
- **Batch** (`Ctrl+B`, `B` in the gallery; `M` marks, `Ctrl+A` all,
  `Ctrl+click`): resize, convert with a quality, rename by a pattern, leave
  out the location, write upright, or one PDF. In the background with
  progress, `Esc` stops. Originals are never changed unless chosen (asked
  first); by default a new folder `batch-DATE`, so undo is removing it.
  `nirueditview --batch FILES` opens the panel (NIRUFM's "Batch edit
  pictures").

Command line
- `nirueditview batch`, `topdf`, `pages`, `ocr`, `compress`, `lock`
  (password on stdin), `redact`, `print`: the same tools without a window.

Other
- The desktop entry lists HEIC, HEIF, AVIF and RAW types and has a "Batch
  edit pictures" action.
- Opening a picture or a PDF does no more work than before: the outline,
  links and annotations are read in the background after the first page is
  drawn, and every decoder and tool is looked for only when needed.
- Measured against 0.6.0 (static musl builds, private Xvfb on othala,
  median of 7 interleaved runs): first frame unchanged within noise (a
  12 MP photo about 64 ms, a PDF about 72 to 77 ms for both); memory +0.8
  MB for a photo and +1.2 MB for a PDF (its outline, links and notes).
  Binary 5.0 MB (was 4.2 MB).
- Golden images: of the 15 views both versions show, 10 are identical
  pixel for pixel; 5 differ only in the key hints of the bottom bar.

# NIRUEDITVIEW 0.6.0 (2026-12-12)

Nirufont via NIRUKIT 0.11.0; old fonts remain the fallback. The text is
drawn in Nirufont Mono (NIRUKIT's font pattern: Nirufont Mono,
JetBrainsMono Nerd Font, JetBrains Mono, DejaVu Sans Mono) when Nirufont
is installed; without it the app looks as before. A `font_path` the user
set still wins.

- The window text is Nirufont Mono. Text stamped on PDFs and form fields
  is unchanged: it is still drawn in a sans-serif with Helvetica's
  measures (Liberation Sans) and written as Helvetica, so documents stay
  portable.

# NIRUEDITVIEW 0.5.0 (2026-12-07)

- The NIRUX key standard (NIRUKIT 0.6.0 `keys`): the keys are read from
  one key table per file kind (a picture or a PDF), and the help (`?`,
  `F1`) is drawn from the same table, so the help and the keys can no
  longer drift apart. The help now has sections (General, Browse, Edit the
  picture or PDF, Save, Mouse) and shows the keys of the open file only.
- New: `/` opens find in a PDF (as `Ctrl+F`). Every key works as before:
  `Q` and `Esc` still quit (after closing a tool, the find bar, details,
  the gallery or full screen), `Ctrl+Q` and `Ctrl+W` quit, and keys that
  are not letters still work with Ctrl or Shift held (`Ctrl+Right`,
  `Shift+Space`); the keypad's `+` and `-` zoom as before.
- The message shown over the picture in full screen and in the slideshow
  is NIRUKIT's toast: the same place (bottom centre) and look (a card with
  a coloured dot) as in the other NIRUX apps.
- HiDPI: the text and everything sized by it follow NIRUKIT's scale
  (`NIRU_UI_SCALE`, `ui_scale` in `~/.config/niruwm/appearance.toml`, or
  `Xft.dpi`); at scale 1 nothing changes.
- Golden images: 36 of 42 identical pixel for pixel; the help (three
  themes) and the slideshow toast (three themes) changed as intended.

# NIRUEDITVIEW 0.4.0

- Built on the X layer of NIRUKIT: files dropped on the window (XDND), the
  picture and PDF text on the clipboard and full screen now use the shared
  toolkit's code, and NIRUEDITVIEW's own copy of it is gone (about 190
  lines fewer). The keys are read as before (Caps Lock and AltGr do not
  change the bindings).
- A picture larger than one X request (16 MiB, a big photo copied with
  Ctrl+C) now goes to other programs with INCR, so it pastes; before, it
  was refused and nothing arrived. Long PDF text goes the same way.
- Same look: the 42 golden images (pictures, the gallery, the slideshow,
  light, straighten and crop, PDFs, find, the pages view and a form, in
  three themes) are identical pixel for pixel. The clipboard offers the
  same targets (`image/png`, or `UTF8_STRING` and `STRING` for text), and
  drops answer as before.
- First frame of a picture (median of 12 starts each, interleaved with
  0.3.0 in Xvfb) 30.9 ms, was 31.5 ms; resident memory about 16.8 MB, was
  16.7 MB. The binary is 4,069,528 bytes (was 4,077,976).
- Tests: `tests/xvfb.sh` copies a picture and reads it back with xclip,
  also a 22 MB one over INCR; the new `tests/drop.sh` drops a file on the
  window from another program (XDND 5) and checks that it opens.

# NIRUEDITVIEW 0.3.0

- Built on NIRUKIT (the toolkit shared by the NIRUX GUI apps): its canvas,
  text, theme, window and event loop replace NIRUEDITVIEW's own copies.
  Same look (the golden images of 14 views in three themes match the
  0.2.0 ones pixel for pixel), same keys, same features.
- Faster first frame (median of 25 starts, interleaved with 0.2.0 on a
  busy build host): a picture 19.8 ms to 8.2 ms, a PDF 28.0 ms to 19.9 ms.
- Frames go to the X server through shared memory (MIT-SHM); the window
  does no work while it is hidden, and no longer wakes up once a minute
  while idle.
- The theme also follows changes of the NIRUWM configuration files, not
  only the theme NIRUWM publishes; user theme files are read the way
  NIRUWM and the other NIRUX apps read them.
- Memory: about 2 MB more after the start (a picture 19.0 MB to 20.9 MB,
  a PDF 22.7 MB to 24.3 MB), mostly the 1 MiB shared-memory tile the frames
  go through. The binary grows by under 2 %.
- `tests/xvfb.sh`: `XVFB_DISPLAY` picks the display number.

# NIRUEDITVIEW 0.2.0

- PDF text: `Ctrl+F` finds text (every place lit up, `Enter` and
  `Shift+Enter` go to the next and the previous one, the view scrolls to
  it); `Shift` and a drag choose text, `Ctrl+C` copies it. The words are
  read with Poppler (`pdftotext`) only when they are first needed.
- PDF pages (`P`): a view of every page where pages are turned, removed,
  moved, another PDF is added at the end (`M` or a dropped PDF) and pages
  are saved as a file of their own (`E`, `2-5`); `Ctrl+S` saves the new
  order as `name-pages.pdf`. Undo with `Ctrl+Z`. The original is kept.
- PDF forms (`E`): text fields, check boxes, radio buttons, lists and
  drop-downs are filled in and saved as `name-filled.pdf`, an incremental
  update with an appearance for each value.
- Privacy: the details (`I`) warn when a photo has a GPS location;
  `Ctrl+L` saves a copy without location, camera and other EXIF and XMP
  details, without recompressing, upright as before.
- Save as (`E`): JPG with a quality, PNG or WebP (lossless).
- Wallpaper (`Shift+W`): through NIRUWALLPAPER (`niruwallpaper set`).
- Edits: light (`L`, brightness and contrast) and straighten (`Z`, a small
  turn with a grid, cut to a straight rectangle), with undo.
- The help (`?`) goes to two columns in a small window.
- Start-up is unchanged: nothing new is read or set up when a file opens.

# NIRUEDITVIEW 0.1.0

- First release: a fast picture and PDF viewer for NIRUX with a gallery, a
  slideshow, details from the camera, the trash and the clipboard.
- Picture edits: rotate, mirror, crop, resize, pen, arrow, box, text and
  pixelate, with undo; saved as a copy unless you choose to replace.
- PDF: pages drawn by Poppler; a signature drawn once (or a picture of it),
  text, the date and a cross put on any page, also a rotated one, and saved
  as a signed copy that keeps the original bytes (an incremental update).
