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
