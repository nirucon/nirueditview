# NIRUEDITVIEW

Pictures and PDFs for [NIRUX](https://github.com/nirucon/nirux): a fast viewer
with a gallery and a slideshow, picture edits (colour, auto-enhance, sharpen,
watermark, frame) and batches of many pictures at once; on PDFs form filling
as easy as a web "fill and sign" tool but on your own computer, highlights,
notes and freehand ink, true redaction, signatures, OCR for scans,
smaller and password-locked copies, an outline, links, printing, and pages
turned, moved, removed, merged and split. Rust and X11, in the NIRU theme, a
few megabytes of memory. No other program to install for everyday picture and
PDF work.

It is the default viewer for photos and PDFs in NIRUX.

## What it does

- **Look through a folder.** Open one picture and the whole folder follows, in
  natural order (`img2` before `img10`), or by date or size (`O`). The next
  and previous pictures are decoded in the background, so turning is instant.
  Photos are shown upright from their EXIF orientation; animated GIFs play.
- **Gallery** (`G`) with thumbnails shared with NIRUFM and other file
  managers (`~/.cache/thumbnails/large`).
- **Slideshow** (`S` or `F5`): full screen, `Space` pauses, `+` and `-` set
  the pace.
- **Details** (`I`): size, pixels, when the photo was taken, the camera and
  the exposure. When a photo tells where it was taken (GPS in its EXIF or
  XMP), the details say so in the warning colour.
- **Simple edits:** rotate, mirror, crop, resize, a pen, arrows, boxes, text,
  and pixelate (faces, number plates). **Light** (`L`): brightness with `Up`
  and `Down`, contrast with `Left` and `Right`, shown before it is made.
  **Straighten** (`Z`): `Left` and `Right` turn the picture by half a degree
  (with `Shift` a tenth) over a grid, and `Enter` cuts it to the largest
  straight rectangle. `Ctrl+Z` undoes every edit. `Ctrl+S` saves a copy next
  to the original (`photo-edited.jpg`); `Ctrl+Shift+S` replaces the original
  after asking.
- **Save as** (`E`): JPG with a quality from 1 to 100 (`jpg 85`), PNG or
  WebP (written lossless), as a copy (`photo.png`, or `photo-edited.png` when
  that name is taken).
- **Privacy** (`Ctrl+L`): a copy without the location and the camera details
  (`photo-private.jpg`). EXIF, XMP, comments and embedded previews are left
  out; JPEG, PNG and WebP are copied without recompressing, and a turned
  photo stays upright.
- **More edits:** **auto-enhance** (`Shift+A`: light, contrast and colour in
  one key), **colour** (`Shift+L`: saturation with `Up` and `Down`, cooler or
  warmer with `Left` and `Right`), **detail** (`D`: `Left` blurs, `Right`
  sharpens), a **watermark** (`W`: a text, or drop a logo picture on the
  window; `Left` and `Right` choose the corner, `Up` and `Down` the size,
  `PgUp` and `PgDn` the strength) and a **frame** (`Shift+F`: width and
  colour). Each is shown before `Enter` makes it. The **colour picker**
  (`Shift+C`) shows the colour under the pointer; a click copies it as
  `#rrggbb`.
- **HEIC, HEIF, AVIF and camera RAW** (DNG, CR2, CR3, NEF, ARW, ORF, RW2,
  RAF, PEF, SRW and more) open like any photo. HEIF and AVIF are decoded
  by libheif's `heif-dec` only when such a file is opened; a RAW file shows
  the full-size preview the camera put in it, or is developed by LibRaw
  (`dcraw_emu`, `simple_dcraw`) when the preview is small. Edits of these
  are saved as JPEG.
- **Batch** (`Ctrl+B`, or `B` in the gallery): mark pictures with `M`
  (`Ctrl+A` all, `Ctrl+click` in the gallery), or take the whole folder.
  Resize (`50%`, a width, or a box the pictures fit within), convert to JPEG
  with a quality, PNG or WebP, rename by a pattern (`{name}`, `{n}`,
  `{n:3}`, `{date}`), leave out the location, write turned photos upright,
  or make one PDF of them. It runs in the background with its progress in
  the bottom bar (`Esc` stops it). The originals are never changed unless
  you choose to replace them (asked first): by default the results go to a
  new folder `batch-DATE` beside them, so undoing a batch is removing that
  folder. NIRUFM and other file managers offer it as "Batch edit pictures"
  (`nirueditview --batch FILES`).
- **Recent files** (`Ctrl+O`, and shown when NIRUEDITVIEW starts without a
  file), and a PDF opens on the page it was left on.
- **Print** (`Ctrl+P`): printer, pages (`all`, `3`, `2-5`, `1,4`) and
  copies, through CUPS (`lp`).
- **Wallpaper** (`Shift+W`): the picture becomes the desktop wallpaper
  through NIRUWALLPAPER (`niruwallpaper set`).
- **PDF:** pages drawn by Poppler, scrolled as one long document.
- **Fill in and sign** (everything stays on your computer):
  - A PDF form opens with its fields softly lit up (required ones in red,
    with a small red corner). Click a field and type; `Tab` and
    `Shift+Tab` go on in the PDF's own order, `Ctrl+Enter` goes to the next
    empty field. Check boxes and radio buttons tick with a click or
    `Space`; lists open under the field. Long text in a multi-line field
    wraps and shrinks to fit; a comb field (one box per character) puts
    each character in its box.
  - On a flat PDF or a scan, `E` shows the fill bar: click anywhere and
    type, `Enter` for a new line. The lines and boxes of the page are found
    when you first click it (in the background, from the page as drawn, so
    scans work too): text sits on the line you clicked, fits inside a box,
    and in a row of boxes each character gets its own box. A click in a
    small square box ticks it.
  - Marks: `X` (again for the next one) or the bar's ✓ ✗ ● buttons, then a
    click puts the mark in the box under the pointer; a second click
    takes it away.
  - Everything put on a page stays editable: click a text to change it,
    drag to move, drag the corner to resize, arrows nudge, `Delete`
    removes. `Ctrl+Z` and `Ctrl+Y` undo and redo every step, the form's
    values included.
  - **My details** (`Ctrl+D`): name, address, postcode, city, phone,
    e-mail, personnummer, organisation and its number, written once and
    kept only on this computer (`~/.config/nirueditview/details.toml`, mode
    600, never synced or logged). Pick one to put it in. A field whose name
    asks for one of them shows it under the field (a click or
    `Ctrl+Space` puts it in), and `Ctrl+Shift+D` (or the bar's "Fill from
    my details") fills every empty field that fits at once.
  - **Signature and initials** (`S`, `Shift+I`): drawn once with the mouse,
    the touchpad, a pen or a finger (the line is smoothed), or dropped as a
    picture; then put with one click, settled onto the signing line under
    the pointer. `Ctrl+E` puts the initials (or any chosen stamp) on every
    page at the same place.
  - **Date** (`D`): today's date, Swedish style (`2026-12-22`) by default;
    `D` on a date put on the page switches to the next format (`22
    december 2026`, `22/12/2026`, `22.12.2026`, `12/22/2026`, `December 22,
    2026`). The bar's Date button lists them.
  - **Picture** (`Shift+P`, or drop one on the window): a photo, a logo or
    an ID scan, moved and scaled like a signature.
  - **Text style** (`Shift+T`): Sans, Serif, Mono (Liberation fonts; a
    handwriting face is offered when one is installed), the size, black or
    blue, left, centre or right. It changes the text chosen too, and is
    remembered.
  - **Saving:** `Ctrl+S` saves `name (filled).pdf`, still fillable;
    `Ctrl+Shift+S` saves `name (filled, locked).pdf`, where the values are
    drawn into the pages and the fields are gone. The original is never
    changed. Saving says which required fields are still empty. Fonts are
    embedded (a subset), so å, ä and ö show the same in every viewer and
    can be copied and searched.
  - **Make fillable** (the bar's Save menu): a copy of a flat form with
    real form fields where its lines, boxes, combs and check boxes are,
    named after the words beside them (`name (fillable).pdf`).
  - XFA forms (made for Adobe Reader only) are recognised and said to be
    unsupported; you can still type on their pages. An encrypted PDF that
    allows filling in opens without a password and is filled the same way.
- **Find** (`Ctrl+F`): type, and every place is lit up while the view goes to
  the first one; `Enter` goes to the next, `Shift+Enter` to the one before,
  `Esc` closes. **Copy text:** hold `Shift` and drag over it, then `Ctrl+C`.
  The text is read with Poppler (`pdftotext`) the first time it is needed.
- **Pages** (`P`): every page as a thumbnail. `R` and `Shift+R` turn a page,
  `Delete` removes it, `Shift` and the arrows move it, `M` adds the pages of
  another PDF at the end (or drop a PDF on the window), `E` saves some pages
  as a file of their own (`3`, `2-5` or `1,4`), `Ctrl+Z` undoes, `Ctrl+S`
  saves the new order as `form-pages.pdf`. A removed page is not in the new
  file.
- **Notes and marks:** `H` highlights, `U` underlines and `Shift+X` strikes
  out text (drag over it, or choose it first with `Shift` and a drag), `N`
  puts a sticky note where you click, `Shift+D` draws freehand ink. `K`
  picks their colour. They are standard PDF annotations, so every viewer
  shows them and can edit them. `A` lists them: `Enter` goes to one, `E`
  changes its text, `Delete` removes it; a click on a note changes it too.
  `Ctrl+Z` undoes, and `Ctrl+S` saves `form-annotated.pdf` (an incremental
  update: the original bytes are kept).
- **Redaction** (`R`): drag a box over what must go, or choose text and
  press `R`, or remove every place found with `Ctrl+F` (`M`, then `R`).
  `Ctrl+S` asks, then writes `form-redacted.pdf` where the text, pictures
  and drawings under the boxes are really gone, not covered: the pages with
  a box become pictures with black boxes burnt in (the other pages are kept
  as they are), and when Tesseract is installed their remaining text is
  read again so it can still be found and copied. Form fields on those pages
  are removed.
- **Tools** (`M`): make a scan searchable (OCR with Tesseract, Swedish and
  English; an invisible text layer over the page, pages that have text are
  left alone), a smaller copy (large pictures scaled down and recompressed),
  a copy locked with a password (AES-256), every page as a PNG or JPEG
  picture. A locked PDF asks for its password when it opens (the unlocked
  copy lives only in your private runtime folder while it is shown), and
  what you save from it is locked with the same password.
- **Reading:** the outline (`B`, bookmarks), links (a click follows a link
  inside the PDF; web and mail links open in your browser through
  `xdg-open`, and the bottom bar shows where a link goes first), and two
  pages side by side (`2`).
- **Trash** (`Delete`, asks first) puts a file in the freedesktop trash, from
  where a file manager can restore it. `Ctrl+C` copies a picture.

A signature added here is a picture on the page, the way a scanned signature
is. It is not a cryptographic (digital) signature.

Nothing of this is done before the first page is on screen: a PDF's form is
read with its links and outline in the background after that, and its words,
the lines and boxes of a page and the page thumbnails are read the first
time they are asked for, so opening a picture or a PDF is as quick as
before.

## Keys

| Key | What it does |
|---|---|
| `Right`, `Space`, `PgDn` | next picture, or next page of a PDF |
| `Left`, `Backspace`, `PgUp` | previous |
| `[` `]` | previous and next file |
| `Home`, `End` | first and last |
| wheel, `+`, `-` | zoom at the pointer (PDF: the wheel scrolls, `Ctrl` and the wheel zoom) |
| `0`, `1`, `W` | fit, actual size, fit the width |
| drag | move around; a click at the left or right edge turns the page |
| double click, `F`, `F11` | full screen |
| `G` | gallery |
| `S`, `F5` | slideshow |
| `I` | details |
| `O` | sort by name, date or size |
| `Delete` | move to the trash |
| `Ctrl+C` | copy the picture |
| `Shift+W` | make the picture the wallpaper |
| `R`, `Shift+R` | rotate right, left |
| `H`, `V` | mirror, flip upside down |
| `C` | crop: drag a frame, `Enter` |
| `P`, `A`, `B`, `T`, `X` | pen, arrow, box, text, pixelate |
| `K`, `,`, `.` | ink colour, thinner, thicker |
| `Ctrl+R` | resize (`50%`, `1920x1080` or a width) |
| `L` | light: `Up` `Down` brightness, `Left` `Right` contrast, `Enter` |
| `Z` | straighten: `Left` `Right` turn, `Enter` cuts |
| `Ctrl+Z`, `Ctrl+Y` | undo, redo |
| `Ctrl+S` | save a copy |
| `E` | save as JPG (with a quality), PNG or WebP |
| `Ctrl+L` | save a copy without location and camera details |
| `Ctrl+Shift+S` | replace the original |
| PDF `E` | the fill bar: click a field or anywhere on the page and type |
| PDF `Tab`, `Shift+Tab`, `Ctrl+Enter` | next field, previous field, next empty field |
| PDF `T`, `X`, `D` | type on the page, marks (✓ ✗ ●), today's date (`D` on a date: next format) |
| PDF `S`, `Shift+S`, `Shift+I` | put your signature, draw a new one, your initials |
| PDF `Ctrl+E`, `Shift+P` | the stamp chosen on every page, put a picture |
| PDF `Ctrl+D`, `Ctrl+Shift+D`, `Ctrl+Space` | my details, fill every field they fit, the one this field asks for |
| PDF `Shift+T`, `Ctrl+Up`, `Ctrl+Down` | text style, text larger, smaller |
| PDF drag, corner, arrows | move, resize, nudge; `Delete` removes; a click on a text edits it |
| PDF `Ctrl+S`, `Ctrl+Shift+S` | save a copy (`name (filled).pdf`), save the form locked (flattened) |
| PDF `/`, `Ctrl+F` | find: `Enter` next, `Shift+Enter` previous, `Esc` closes |
| PDF `Shift` and drag, `Ctrl+C` | choose text, copy it |
| PDF `P` | pages view |
| Pages: arrows, `R`, `Shift+R` | choose, turn right, turn left |
| Pages: `Delete`, `Shift` and arrows | remove, move earlier or later |
| Pages: `M`, `E` | add a PDF at the end, save pages as a new file |
| Pages: `Ctrl+Z`, `Ctrl+S`, `Esc` | undo, save the new order, back |
| `Shift+A` | auto-enhance |
| `Shift+L`, `D` | colour (saturation, warmth), detail (blur, sharpen) |
| `W`, `Shift+F` | watermark (text, or drop a logo), frame |
| `Shift+C` | colour picker: a click copies `#rrggbb` |
| `M`, `Ctrl+A`, `Ctrl+B` | mark a picture, mark all, batch (`B` in the gallery) |
| `Ctrl+O`, `Ctrl+P` | recent files, print |
| PDF `H`, `U`, `Shift+X` | highlight, underline, strike out text |
| PDF `N`, `Shift+D`, `K` | sticky note, freehand ink, their colour |
| PDF `A` | notes and marks: `Enter` shows, `E` changes, `Delete` removes |
| PDF `R` | redact: drag a box (or the text chosen), `Ctrl+S` removes it for real |
| PDF `B`, `2` | outline, two pages side by side |
| PDF `M` | tools: `O` searchable (OCR), `C` smaller, `L` lock, `I` `J` pages as pictures, `R` redact all found |
| `?`, `F1` | all keys (the help is drawn from the same table the keys are read with) |
| `Esc` | close the top layer (a tool, the find bar, details, the gallery, full screen), then quit |
| `Ctrl+Q`, `Ctrl+W`, `Q` | quit (asks first with unsaved changes) |

The keys follow the NIRUX key standard (`?`/`F1` help, `Esc` closes the
top layer, `Ctrl+Q`/`Ctrl+W` quit, `/`/`Ctrl+F` find), from NIRUKIT's
`keys`.

## Install

NIRUEDITVIEW comes with NIRUX and is set as the viewer for photos and PDFs.
On its own, from a release: put `nirueditview` in your `PATH`, and
`nirueditview.desktop` and `nirueditview.svg` where your desktop finds
entries and icons. PDF pages need Poppler (`pdftoppm`, `pdfinfo` and, to
find and copy text, `pdftotext`; the package is `poppler` on Arch,
`poppler-utils` on Debian and Void). `Shift+W` needs NIRUWALLPAPER, which
comes with NIRUX. NIRUX also installs what the other tools use; each is
looked for only when it is needed:

| For | Arch | Debian | Void |
|---|---|---|---|
| OCR | `tesseract`, `tesseract-data-swe`, `tesseract-data-eng` | `tesseract-ocr`, `tesseract-ocr-swe`, `tesseract-ocr-eng` | `tesseract-ocr`, `tesseract-ocr-swe`, `tesseract-ocr-eng` |
| HEIC, HEIF, AVIF | `libheif` | `libheif-examples` | `libheif-tools` |
| camera RAW (small previews) | `libraw` | `libraw-bin` | `libraw-progs` |
| printing | `cups` | `cups-client` | `cups` |
| fonts put into filled PDFs | `ttf-liberation` | `fonts-liberation` | `liberation-fonts-ttf` |

## Command line

The same tools without the window. Each writes a new file or folder and
prints where; the original is never changed (`batch --replace` excepted).

```
nirueditview batch [--resize 50%|1920x1080|1920] [--format jpg|png|webp] [--quality N]
                   [--rename PATTERN] [--strip-location] [--upright]
                   [--out DIR | --beside | --replace] FILE|FOLDER...
nirueditview topdf PICTURE... [-o OUT.pdf]
nirueditview pages FILE.pdf [--jpg] [--dpi N]
nirueditview ocr FILE.pdf [-o OUT.pdf]
nirueditview compress FILE.pdf [-o OUT.pdf]
nirueditview lock FILE.pdf [-o OUT.pdf]          (the password is read from stdin)
nirueditview redact FILE.pdf --find TEXT... [--box PAGE:X0,Y0,X1,Y1]... [-o OUT.pdf]
nirueditview print FILE [--printer NAME] [--pages 1-3] [--copies N]
nirueditview --batch FILE...                      (the window with the batch panel)
```

```sh
cargo build --release
sh tests/xvfb.sh target/release/nirueditview   # end to end in a private Xvfb (needs xclip too)
```

## Files

- `~/.local/share/nirueditview/signature.png` and `initials.png`: your
  signature and initials (mode 600).
- `~/.config/nirueditview/details.toml`: my details (mode 600, in a 700
  folder); only on this computer.
- `~/.cache/thumbnails/large/`: thumbnails, shared with other programs.
- `~/.local/state/nirueditview/recent.tsv`: recent files and the page each
  PDF was left on; `watermark.txt`: the last watermark text; `fill.txt`:
  the text style and date format used last.
- `$XDG_RUNTIME_DIR/nirueditview/`: working copies while a PDF is annotated
  or unlocked (private to you, removed when it closes).

Colours follow the NIRU theme (`~/.config/niruwm/config.toml` and the
`_NIRUWM_THEME` root property), and change live with it.

## Licence

MIT.
