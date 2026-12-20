# NIRUEDITVIEW

Pictures and PDFs for [NIRUX](https://github.com/nirucon/nirux): a fast viewer
with a gallery and a slideshow, picture edits (colour, auto-enhance, sharpen,
watermark, frame) and batches of many pictures at once; on PDFs highlights,
notes and freehand ink, true redaction, signatures, forms, OCR for scans,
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
- **PDF:** pages drawn by Poppler, scrolled as one long document. Put your
  signature on a page (draw it once with the mouse or the touchpad, or drop a
  picture of it), add text, today's date or a cross, move and resize them, and
  save a signed copy (`form-signed.pdf`). The copy is an incremental update:
  the original bytes are kept and the additions follow them.
- **Find** (`Ctrl+F`): type, and every place is lit up while the view goes to
  the first one; `Enter` goes to the next, `Shift+Enter` to the one before,
  `Esc` closes. **Copy text:** hold `Shift` and drag over it, then `Ctrl+C`.
  The text is read with Poppler (`pdftotext`) the first time it is needed.
- **Forms** (`E`): fill in the fields of a PDF form (AcroForm): text, check
  boxes, radio buttons, lists and drop-downs. Click a field or go to it with
  `Tab`, `Enter` or `Space` fills it in. `Ctrl+S` saves `form-filled.pdf`
  (an incremental update, each value with its own appearance, so every
  viewer shows it).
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

Nothing of this is done when a file opens: the words of a PDF, its form and
the page thumbnails are read the first time they are asked for, so opening
a picture or a PDF is as quick as before.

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
| PDF `S`, `Shift+S` | put your signature, draw a new one |
| PDF `T`, `D`, `X` | text, today's date, a cross |
| PDF drag, corner, arrows | move, resize, nudge; `Delete` removes |
| PDF `Ctrl+S` | save a signed (or filled) copy |
| PDF `/`, `Ctrl+F` | find: `Enter` next, `Shift+Enter` previous, `Esc` closes |
| PDF `Shift` and drag, `Ctrl+C` | choose text, copy it |
| PDF `E` | fill in the form: click or `Tab`, then `Enter` or `Space` |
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

- `~/.local/share/nirueditview/signature.png`: your signature (mode 600).
- `~/.cache/thumbnails/large/`: thumbnails, shared with other programs.
- `~/.local/state/nirueditview/recent.tsv`: recent files and the page each
  PDF was left on; `watermark.txt`: the last watermark text.
- `$XDG_RUNTIME_DIR/nirueditview/`: working copies while a PDF is annotated
  or unlocked (private to you, removed when it closes).

Colours follow the NIRU theme (`~/.config/niruwm/config.toml` and the
`_NIRUWM_THEME` root property), and change live with it.

## Licence

MIT.
