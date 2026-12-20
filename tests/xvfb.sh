#!/bin/sh
# End to end in a private Xvfb: pictures shown, turned and saved as a copy,
# the gallery and the slideshow, and on a PDF a signature, text and the
# date put where they were clicked, on a plain and on a rotated page, and
# saved as a signed copy that keeps the original bytes. Then: light and
# straighten, save as another format, a copy without location, the
# wallpaper; a picture copied and read back by xclip (also one larger
# than one X request, over INCR); on PDFs find, select and copy text, the
# pages view (turn, remove, add a PDF, save, save a range) and filling in
# a form.
# Needs Xvfb, xdotool, xclip, ffmpeg (ffprobe), poppler (pdftoppm, pdfinfo,
# pdftotext) and python3. Usage: tests/xvfb.sh PATH/TO/nirueditview [SHOTS-DIR]
# (XVFB_DISPLAY=N picks the display number).
# Everything runs with HOME and every XDG folder in a temporary sandbox.
set -eu
BIN=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
HERE=$(cd "$(dirname "$0")" && pwd)
SHOTS=${2:-}
SB=$(mktemp -d)
PIDS=""
cleanup() {
  for p in $PIDS; do kill "$p" 2>/dev/null || true; done
  if [ -n "${KEEP:-}" ]; then echo "sandbox $SB"; else rm -rf "$SB"; fi
}
trap cleanup EXIT INT TERM
export HOME=$SB/home XDG_CONFIG_HOME=$SB/home/.config XDG_CACHE_HOME=$SB/home/.cache \
  XDG_DATA_HOME=$SB/home/.local/share XDG_STATE_HOME=$SB/home/.local/state XDG_RUNTIME_DIR=$SB/run
mkdir -p "$HOME/Pictures" "$HOME/Documents" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
# NIRUWALLPAPER stand-in: it writes down what it was asked.
printf '#!/bin/sh\necho "$@" >> "%s/wallpaper.log"\n' "$SB" > "$SB/niruwallpaper"
chmod +x "$SB/niruwallpaper"
export NIRUEDITVIEW_NIRUWALLPAPER=$SB/niruwallpaper
P=$HOME/Pictures D=$HOME/Documents
ffmpeg -loglevel error -f lavfi -i testsrc=size=1200x800 -frames:v 1 "$P/a1.jpg"
ffmpeg -loglevel error -f lavfi -i testsrc2=size=640x480 -frames:v 1 "$P/a2.png"
ffmpeg -loglevel error -f lavfi -i "color=c=blue:size=300x200" -frames:v 1 "$P/a10.jpg"
python3 "$HERE/make-pdf.py" "$D/form.pdf"
cp "$D/form.pdf" "$SB/original.pdf"

D_NUM=${XVFB_DISPLAY:-$((60 + $$ % 20))}
Xvfb ":$D_NUM" -screen 0 1280x900x24 -nolisten tcp >/dev/null 2>&1 &
PIDS="$PIDS $!"
export DISPLAY=:$D_NUM
sleep 1
fail() { echo "FAIL: $*" >&2; [ -f "$SB/out.log" ] && tail -20 "$SB/out.log" >&2; exit 1; }
shot() { [ -n "$SHOTS" ] && ffmpeg -loglevel error -y -f x11grab -video_size 1280x900 -i "$DISPLAY" -frames:v 1 "$SHOTS/$1.png" || true; }
grab() { ffmpeg -loglevel error -y -f x11grab -video_size 1280x900 -i "$DISPLAY" -frames:v 1 -f image2 -c:v ppm "$1"; }
wait_for() { n=$(( $1 * 10 )); shift; while [ $n -gt 0 ]; do "$@" && return 0; sleep 0.1; n=$((n - 1)); done; return 1; }
dims() { ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of csv=s=x:p=0 "$1"; }
start() {
  "$BIN" "$@" >"$SB/out.log" 2>&1 &
  APP=$!
  PIDS="$PIDS $APP"
  W=$(xdotool search --sync --onlyvisible --class nirueditview | head -1)
  xdotool windowmove "$W" 0 0 windowsize "$W" 1200 860
  xdotool windowfocus --sync "$W" 2>/dev/null || true
  sleep 0.8
}
key() { xdotool windowfocus --sync "$W"; xdotool key "$@"; sleep 0.25; }
type_text() { xdotool windowfocus --sync "$W"; xdotool type --delay 40 "$1"; sleep 0.3; }
gone() { ! xdotool search --onlyvisible --class nirueditview >/dev/null 2>&1; }
# The window is gone before the next one opens, so keys go to the new one.
stop() { kill "$APP" 2>/dev/null || true; wait "$APP" 2>/dev/null || true; wait_for 5 gone || true; }

# --- pictures ---------------------------------------------------------------
start "$P/a1.jpg"
shot picture
rss=$(awk '/VmRSS/ {print $2}' /proc/$APP/status)
[ "$rss" -lt 120000 ] || fail "memory $rss kB"
echo "picture shown, ${rss} kB"
key Right; sleep 0.3
xdotool getwindowname "$W" | grep -q "a2.png" || fail "Right did not go to a2.png (natural order)"
key Right
xdotool getwindowname "$W" | grep -q "a10.jpg" || fail "Right did not go to a10.jpg"
key Home
key g; sleep 1.5; shot gallery
[ -n "$(ls "$XDG_CACHE_HOME/thumbnails/large/" 2>/dev/null)" ] || fail "no shared thumbnails"
key Escape
key r; key ctrl+s
wait_for 5 test -f "$P/a1-edited.jpg" || fail "Ctrl+S made no copy"
[ "$(dims "$P/a1-edited.jpg")" = "800x1200" ] || fail "the copy is not turned: $(dims "$P/a1-edited.jpg")"
[ "$(dims "$P/a1.jpg")" = "1200x800" ] || fail "the original changed"
echo "rotate and save a copy ok"
key s; sleep 0.5; shot slideshow; key Escape
key i; sleep 0.3; shot info; key i
stop

# --- PDF: signature, text, date ----------------------------------------------
start "$D/form.pdf"
sleep 1.5; shot pdf
grab "$SB/screen1.ppm"
# Sign: a new signature drawn in the pad, then put on page 1.
key shift+s; sleep 0.3
eval "$(python3 "$HERE/geometry.py" pad "$SB/screen1.ppm")"
xdotool mousemove "$PX" "$PY" mousedown 1
for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
  xdotool mousemove $((PX + i * 18)) $((PY + (i % 3) * 14 - 10)); sleep 0.02
done
xdotool mouseup 1; sleep 0.2; shot pad
key Return
[ -f "$XDG_DATA_HOME/nirueditview/signature.png" ] || fail "the signature was not kept"
eval "$(python3 "$HERE/geometry.py" page1 "$SB/screen1.ppm")"
xdotool mousemove "$CX" "$CY"; sleep 0.3; xdotool click 1; sleep 0.3
# Text, placed lower on the same page.
key t; type_text "Hello NIRU"; key Return
xdotool mousemove "$CX" $((CY + 120)); sleep 0.3; xdotool click 1; sleep 0.3
# The date on page 2 (rotated 90 in the file).
key Next; sleep 1.5
grab "$SB/screen2.ppm"
eval "$(python3 "$HERE/geometry.py" page2 "$SB/screen2.ppm")"
key d; xdotool mousemove "$C2X" "$C2Y"; sleep 0.3; xdotool click 1; sleep 0.3
shot stamped
key ctrl+s
wait_for 8 test -f "$D/form-signed.pdf" || fail "no signed copy"
cmp -s "$D/form.pdf" "$SB/original.pdf" || fail "the original PDF changed"
python3 - "$SB/original.pdf" "$D/form-signed.pdf" <<'EOF' || fail "the original bytes are not kept in the copy"
import sys
a = open(sys.argv[1], 'rb').read(); b = open(sys.argv[2], 'rb').read()
sys.exit(0 if b.startswith(a) and len(b) > len(a) else 1)
EOF
pdftotext "$D/form-signed.pdf" - | grep -q "Hello NIRU" || fail "the text is not in the PDF"
pdftotext "$D/form-signed.pdf" - | grep -q "$(date +%Y-%m-%d)" || fail "the date is not in the PDF"
# Where it landed: the same place on the page as on the screen.
python3 "$HERE/geometry.py" check "$SB/original.pdf" "$D/form-signed.pdf" "$SB" \
  "$REL1X" "$REL1Y" "$REL2X" "$REL2Y" || fail "a stamp is not where it was clicked"
echo "signature, text and date ok, also on a rotated page"
stop

# --- pictures: light, straighten, save as, private copy, wallpaper -----------
mean() {
  ffmpeg -loglevel error -y -i "$1" -f image2 -c:v ppm "$SB/m.ppm"
  python3 - "$SB/m.ppm" <<'EOF'
import sys
d = open(sys.argv[1], 'rb').read()
parts, i = [], 0
while len(parts) < 4:
    while d[i:i + 1].isspace():
        i += 1
    j = i
    while not d[j:j + 1].isspace():
        j += 1
    parts.append(d[i:j]); i = j
px = d[i + 1:]
print(sum(px) // len(px))
EOF
}
start "$P/a2.png"
before=$(mean "$P/a2.png")
key l; key Up; key Up; key Up; key Up; shot light; key Return
key e; key BackSpace BackSpace BackSpace; type_text "jpg 80"; key Return
wait_for 5 test -f "$P/a2.jpg" || fail "E (save as jpg 80) made no a2.jpg"
after=$(mean "$P/a2.jpg")
[ "$after" -gt $((before + 10)) ] || fail "not brighter after L: $before -> $after"
key z; key Right; key Right; key Right; key Right; sleep 0.3; shot straighten; key Return
key ctrl+s
wait_for 5 test -f "$P/a2-edited.jpg" || fail "no copy after straightening"
d=$(dims "$P/a2-edited.jpg"); w=${d%x*}; h=${d#*x}
{ [ "$w" -lt 640 ] && [ "$w" -gt 560 ] && [ "$h" -lt 480 ]; } || fail "the straightened copy is $d, not cut a little smaller"
echo "light ($before -> $after), save as jpg 80, straighten ($d) ok"
stop

python3 "$HERE/add-gps.py" "$P/a10.jpg" "$P/phone.jpg"
start "$P/phone.jpg"
key i; sleep 0.3; shot location; key i
key ctrl+l
wait_for 5 test -f "$P/phone-private.jpg" || fail "Ctrl+L made no private copy"
python3 - "$P/phone.jpg" "$P/phone-private.jpg" <<'EOF' || fail "the private copy still has EXIF or another picture"
import sys
a = open(sys.argv[1], 'rb').read(); b = open(sys.argv[2], 'rb').read()
assert b"Exif" in a and b"PhoneCo" in a
assert b"Exif" not in b and b"PhoneCo" not in b, "metadata left"
sos = lambda d: d.index(b"\xff\xda")
assert a[sos(a):] == b[sos(b):], "the picture changed"
EOF
[ "$(dims "$P/phone-private.jpg")" = "300x200" ] || fail "the private copy has other pixels"
echo "private copy without location ok"
key W
wait_for 5 test -f "$SB/wallpaper.log" || fail "Shift+W did not call niruwallpaper"
grep -qx "set $P/phone-private.jpg" "$SB/wallpaper.log" || fail "wallpaper: $(cat "$SB/wallpaper.log")"
echo "wallpaper via niruwallpaper set ok"
stop

# --- a picture on the clipboard, read back by xclip; a large one over INCR ---
# NIRUEDITVIEW offers TARGETS and image/png; other programs read the same
# pixels. A picture larger than one X request (16 MiB) goes with INCR.
raw() { ffmpeg -loglevel error -i "$1" -f rawvideo -pix_fmt rgb24 - | md5sum; }
targets() { xclip -o -selection clipboard -t TARGETS 2>/dev/null | tr '\n' ' '; }
start "$P/a2.png"
key ctrl+c
wait_for 5 sh -c '[ "$(xclip -o -selection clipboard -t TARGETS 2>/dev/null | tr "\n" " ")" = "TARGETS image/png " ]' \
  || fail "picture targets: $(targets)"
xclip -o -selection clipboard -t image/png > "$SB/clip.png" || fail "xclip read no picture"
[ "$(raw "$SB/clip.png")" = "$(raw "$P/a2.png")" ] || fail "the pasted picture differs"
stop
# Noise does not compress: about 17 MB as RGB, more as the RGBA copy.
python3 - "$SB/big.png" <<'PY'
import os, struct, sys, zlib
w, h = 2600, 2200
def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
rows = b"".join(b"\0" + os.urandom(w * 3) for _ in range(h))
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b""))
PY
start "$SB/big.png"
sleep 1
key ctrl+c
wait_for 15 sh -c '[ "$(xclip -o -selection clipboard -t TARGETS 2>/dev/null | tr "\n" " ")" = "TARGETS image/png " ]' \
  || fail "large picture targets: $(targets)"
xclip -o -selection clipboard -t image/png > "$SB/big-clip.png" || fail "xclip read no large picture"
n=$(wc -c < "$SB/big-clip.png")
[ "$n" -gt 16777216 ] || fail "the large picture is only $n bytes (not over INCR)"
[ "$(raw "$SB/big-clip.png")" = "$(raw "$SB/big.png")" ] || fail "the large pasted picture differs"
echo "picture on the clipboard ok (small, and $n bytes over INCR)"
stop

# --- PDF: find, select and copy ----------------------------------------------
cp "$SB/original.pdf" "$D/text.pdf"
start "$D/text.pdf"
sleep 1.5
key ctrl+f; type_text "page two"; sleep 1.5; shot find
grab "$SB/find.ppm"
python3 "$HERE/geometry.py" found "$SB/find.ppm" || fail "Ctrl+F did not light up the text"
key Escape; key Home; sleep 1.2
grab "$SB/top.ppm"
eval "$(python3 "$HERE/geometry.py" title "$SB/top.ppm")"
xdotool mousemove "$TX0" "$TY"; sleep 0.2
xdotool keydown shift mousedown 1
xdotool mousemove $(( (TX0 + TX1) / 2 )) "$TY"; sleep 0.1
xdotool mousemove "$TX1" "$TY"; sleep 0.2
xdotool mouseup 1 keyup shift; sleep 0.3; shot selected
key ctrl+c; sleep 0.5
got=$(xclip -o -selection clipboard 2>/dev/null || true)
[ "$got" = "Test form" ] || fail "Ctrl+C copied '$got', not 'Test form'"
echo "find and copy text ok"
stop

# --- PDF: pages --------------------------------------------------------------
start "$D/text.pdf"
sleep 1
key p; sleep 1.5; shot pages
key r; key Right; key Delete
key m; type_text "text.pdf"; key Return; sleep 0.5; shot pages-merged
key ctrl+s
wait_for 8 test -f "$D/text-pages.pdf" || fail "Ctrl+S in the pages view made no copy"
cmp -s "$D/text.pdf" "$SB/original.pdf" || fail "the original PDF changed"
pdfinfo "$D/text-pages.pdf" | grep -q "^Pages: *3$" || fail "not 3 pages: $(pdfinfo "$D/text-pages.pdf" | grep Pages)"
rots=$(pdfinfo -f 1 -l 3 "$D/text-pages.pdf" | awk '/ rot:/ {printf "%s ", $4}')
[ "$rots" = "90 0 90 " ] || fail "the pages are turned '$rots'"
pdftotext "$D/text-pages.pdf" - | tr '\n' ' ' | grep -q "Test form.*Test form.*Page two" || fail "the pages are not in the new order"
xdotool getwindowname "$W" | grep -q "text-pages.pdf" || fail "the new file is not shown"
key p; sleep 1; key e; key BackSpace; type_text "2-3"; key Return
wait_for 5 test -f "$D/text-pages-pages-2-3.pdf" || fail "E made no file of pages 2-3"
pdfinfo "$D/text-pages-pages-2-3.pdf" | grep -q "^Pages: *2$" || fail "the range is not 2 pages"
echo "pages: turn, remove, add a PDF, save, save a range ok"
stop

# --- PDF: a form -------------------------------------------------------------
python3 "$HERE/make-form.py" "$D/apply.pdf"
cp "$D/apply.pdf" "$SB/apply.pdf"
start "$D/apply.pdf"
sleep 1
key e; key Tab; key Return; type_text "Ada"; key Return
key Tab; key space
key Tab; key Return; type_text "2"; key Return
sleep 0.3; shot form
key ctrl+s
wait_for 8 test -f "$D/apply-filled.pdf" || fail "no filled copy"
cmp -s "$D/apply.pdf" "$SB/apply.pdf" || fail "the original form changed"
python3 - "$SB/apply.pdf" "$D/apply-filled.pdf" <<'EOF' || fail "the values are not in the filled copy"
import re, sys
a = open(sys.argv[1], 'rb').read(); b = open(sys.argv[2], 'rb').read()
assert b.startswith(a), "not an incremental update"
new = b[len(a):]
assert re.search(rb"/V\s*\(Ada\)", new), "name"
assert re.search(rb"/V\s*/Yes", new) and re.search(rb"/AS\s*/Yes", new), "check box"
assert re.search(rb"/V\s*\(Green\)", new), "colour"
EOF
# Poppler draws the values where the fields are.
pdftoppm -r 40 -singlefile "$SB/apply.pdf" "$SB/f0"
pdftoppm -r 40 -singlefile "$D/apply-filled.pdf" "$SB/f1"
cmp -s "$SB/f0.ppm" "$SB/f1.ppm" && fail "the filled form looks the same"
echo "form filled in: text, check box, choice ok"
stop
# --- PDF: highlight, a note, ink undone; the annotations panel --------------
cp "$SB/original.pdf" "$D/notes.pdf"
start "$D/notes.pdf"
sleep 1.5
grab "$SB/notes.ppm"
eval "$(python3 "$HERE/geometry.py" title "$SB/notes.ppm")"
xdotool mousemove "$TX0" "$TY"; sleep 0.2
xdotool keydown shift mousedown 1
xdotool mousemove $(( (TX0 + TX1) / 2 )) "$TY"; sleep 0.1
xdotool mousemove "$TX1" "$TY"; sleep 0.2
xdotool mouseup 1 keyup shift; sleep 0.8
key h; sleep 1
key n
xdotool mousemove "$TX1" $((TY + 160)); sleep 0.2; xdotool click 1; sleep 0.3
type_text "Check this"; key Return; sleep 0.5
key Escape
key shift+d
xdotool mousemove "$TX0" $((TY + 240)) mousedown 1
for i in 1 2 3 4 5 6 7 8; do xdotool mousemove $((TX0 + i * 20)) $((TY + 240 + (i % 2) * 12)); sleep 0.02; done
xdotool mouseup 1; sleep 0.5; shot annotated
key ctrl+z; sleep 0.5
key Escape
key ctrl+s
wait_for 8 test -f "$D/notes-annotated.pdf" || fail "no annotated copy"
cmp -s "$D/notes.pdf" "$SB/original.pdf" || fail "the original PDF changed"
python3 - "$SB/original.pdf" "$D/notes-annotated.pdf" <<'EOF' || fail "the annotations are not in the copy"
import re, sys
a = open(sys.argv[1], 'rb').read(); b = open(sys.argv[2], 'rb').read()
assert b.startswith(a), "not an incremental update"
assert re.search(rb"/Subtype\s*/Highlight", b), "no highlight"
assert re.search(rb"/QuadPoints", b), "no quads"
assert re.search(rb"/Subtype\s*/Text", b) and b"Check this" in b, "no note"
# The ink was undone: it is in no revision of the copy.
assert not re.search(rb"/Subtype\s*/Ink", b), "the undone ink is still there"
EOF
pdftoppm -r 40 -singlefile "$SB/original.pdf" "$SB/n0"
pdftoppm -r 40 -singlefile "$D/notes-annotated.pdf" "$SB/n1"
cmp -s "$SB/n0.ppm" "$SB/n1.ppm" && fail "the annotations are not drawn"
sleep 1; key a; sleep 1; shot annots
key Escape
key m; sleep 0.3; shot tools; key Escape
key 2; sleep 1.2; shot spread; key 2
key b; sleep 0.5; shot outline; key Escape
echo "highlight, note, ink undone, saved as notes-annotated.pdf ok"
stop

# --- PDF: true redaction -------------------------------------------------------
start "$D/notes.pdf"
sleep 1.5
xdotool mousemove "$TX0" "$TY"; sleep 0.2
xdotool keydown shift mousedown 1
xdotool mousemove $(( (TX0 + TX1) / 2 )) "$TY"; sleep 0.1
xdotool mousemove "$TX1" "$TY"; sleep 0.2
xdotool mouseup 1 keyup shift; sleep 0.8
key r; sleep 0.3; shot redact
key ctrl+s; sleep 0.3; shot redact-ask
key y
wait_for 60 test -f "$D/notes-redacted.pdf" || fail "no redacted copy"
sleep 0.5
pdftotext "$D/notes-redacted.pdf" - | grep -q "Test form" && fail "the redacted text is still in the PDF"
pdftotext "$D/notes-redacted.pdf" - | grep -q "Page two" || fail "the other page lost its text"
cmp -s "$D/notes.pdf" "$SB/original.pdf" || fail "the original PDF changed"
echo "redaction ok: the text is gone, page two keeps its text"
stop

# --- PDF: lock with a password, open it with the password ---------------------
start "$D/notes.pdf"
sleep 1
key m; key l; type_text "s3cret"; key Return; type_text "s3cret"; key Return
wait_for 15 test -f "$D/notes-locked.pdf" || fail "no locked copy"
sleep 0.5
pdftotext "$D/notes-locked.pdf" - >/dev/null 2>&1 && fail "the locked copy opens without a password"
pdftotext -upw s3cret "$D/notes-locked.pdf" - | grep -q "Test form" || fail "the locked copy does not open with the password"
stop
start "$D/notes-locked.pdf"
sleep 0.8; shot password
type_text "wrong"; key Return; sleep 0.5
type_text "s3cret"; key Return; sleep 1.5
key ctrl+f; type_text "page two"; sleep 1.5
grab "$SB/locked.ppm"
python3 "$HERE/geometry.py" found "$SB/locked.ppm" || fail "the locked PDF did not open with its password"
echo "lock and open with a password ok"
stop

# --- PDF: a scan made searchable (OCR) -----------------------------------------
pdftoppm -r 100 -f 1 -l 1 -singlefile -png "$SB/original.pdf" "$D/scan"
"$BIN" topdf "$D/scan.png" -o "$D/scan.pdf" >/dev/null || fail "topdf"
pdftotext "$D/scan.pdf" - | grep -q "Test form" && fail "the scan has text already"
if command -v tesseract >/dev/null && tesseract --list-langs 2>/dev/null | grep -qx eng; then
  start "$D/scan.pdf"
  sleep 1
  key m; key o
  wait_for 60 test -f "$D/scan-searchable.pdf" || fail "no searchable copy"
  sleep 0.5
  pdftotext "$D/scan-searchable.pdf" - | grep -qi "test form" || fail "OCR did not find the text"
  echo "OCR ok"
  stop
else
  echo "no tesseract: OCR skipped"
fi

# --- recent files and the page a PDF was left on -------------------------------
start "$D/text.pdf"
sleep 1
key Next; sleep 0.5
key q
wait_for 5 gone || fail "q did not quit"
grep -q "	1	$D/text.pdf\$" "$XDG_STATE_HOME/nirueditview/recent.tsv" || fail "the page is not kept: $(cat "$XDG_STATE_HOME/nirueditview/recent.tsv")"
start
sleep 0.5; shot recent
key Return; sleep 1
xdotool getwindowname "$W" | grep -q "text.pdf" || fail "Enter in the recent list did not open text.pdf"
echo "recent files and the last page ok"
stop

# --- pictures: enhance, colour, detail, watermark, frame, colour picker -------
start "$P/a10.jpg"
key shift+a; sleep 0.3
key shift+l; key Up; key Up; key Left; sleep 0.3; shot colour; key Return
key d; key Right; key Right; sleep 0.3; shot detail; key Return
key w; type_text "NIRU"; key Return; key Up; key Up; sleep 0.3; shot watermark; key Return
key shift+f; key Up; sleep 0.3; shot frame; key Return
key ctrl+s
wait_for 5 test -f "$P/a10-edited.jpg" || fail "no copy after the picture edits"
[ "$(dims "$P/a10-edited.jpg")" = "324x224" ] || fail "the frame is not there: $(dims "$P/a10-edited.jpg")"
key shift+c
xdotool mousemove 600 430; sleep 0.3; shot picker
xdotool click 1; sleep 0.5
got=$(xclip -o -selection clipboard 2>/dev/null || true)
echo "$got" | grep -Eq '^#[0-9a-f]{6}$' || fail "the colour picker copied '$got'"
echo "enhance, colour, detail, watermark, frame, colour picker ($got) ok"
stop

# --- batch from the gallery -----------------------------------------------------
start "$P/a1.jpg"
key g; sleep 1
key ctrl+a; key b; sleep 0.3; shot batch
key Right; key Down; key Right
key Down; key Down; key Down; key Down; key Down
key Return
wait_for 30 sh -c "ls -d '$P'/batch-* >/dev/null 2>&1" || fail "no batch folder"
B=$(ls -d "$P"/batch-* | head -1)
wait_for 30 test -f "$B/a1.jpg" || fail "a1.jpg is not in $B"
sleep 1
[ "$(dims "$B/a1.jpg")" = "600x400" ] || fail "the batch did not halve a1: $(dims "$B/a1.jpg")"
[ -f "$B/a2.jpg" ] || fail "a2.png was not converted to JPEG: $(ls "$B")"
[ "$(dims "$P/a1.jpg")" = "1200x800" ] || fail "the original changed"
echo "batch from the gallery ok ($(ls "$B" | wc -l) pictures in $(basename "$B"))"
stop

# --- the command line ------------------------------------------------------------
"$BIN" batch --resize 50% --format png --rename "{name}-{n:3}" --out "$SB/cli" "$P/a1.jpg" "$P/a10.jpg" >/dev/null || fail "batch on the command line"
[ "$(dims "$SB/cli/a1-001.png")" = "600x400" ] || fail "cli batch: $(ls "$SB/cli")"
printf 'pw\n' | "$BIN" lock "$D/text.pdf" -o "$SB/l.pdf" >/dev/null || fail "lock on the command line"
pdftotext -upw pw "$SB/l.pdf" - | grep -q "Test form" || fail "cli lock"
"$BIN" redact "$D/text.pdf" --find "Test form" -o "$SB/r.pdf" >/dev/null || fail "redact on the command line"
pdftotext "$SB/r.pdf" - | grep -q "Test form" && fail "cli redact left the text"
"$BIN" compress "$D/scan.pdf" -o "$SB/c.pdf" >/dev/null || fail "compress on the command line"
pdfinfo "$SB/c.pdf" >/dev/null || fail "the smaller copy is not a PDF"
echo "command line: batch, lock, redact, compress ok"
# HEIC from heif-enc, else AVIF from ffmpeg (whichever encoder there is);
# read back through heif-dec or heif-convert.
ffmpeg -loglevel error -f lavfi -i testsrc=size=640x360 -frames:v 1 "$SB/h.png"
HP=""
if command -v heif-enc >/dev/null && heif-enc -q 80 -o "$P/photo.heic" "$SB/h.png" >/dev/null 2>&1; then
  HP=$P/photo.heic
elif ffmpeg -loglevel error -y -i "$SB/h.png" -c:v libaom-av1 -still-picture 1 "$P/photo.avif" 2>/dev/null; then
  HP=$P/photo.avif
fi
if [ -n "$HP" ] && { command -v heif-dec >/dev/null || command -v heif-convert >/dev/null; }; then
  "$BIN" batch --format jpg --out "$SB/heic" "$HP" >/dev/null || fail "$(basename "$HP") batch"
  [ "$(dims "$SB/heic/photo.jpg")" = "640x360" ] || fail "$(basename "$HP"): $(ls "$SB/heic")"
  start "$HP"; sleep 1; shot heic; stop
  echo "$(basename "$HP") opened and converted ok"
else
  echo "no HEIC or AVIF encoder or decoder: skipped"
fi
echo "PASS"
