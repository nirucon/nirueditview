#!/usr/bin/env python3
"""A flat A4 form (no fields) drawn with lines and boxes: "Namn" on a line,
a "Personnummer" comb of ten boxes, a "Ja" check box and a "Meddelande"
box. With --scan JPG, a one-page PDF of that picture (a scanned form).
Usage: make-flat.py OUT.pdf [--scan PAGE.jpg]"""
import sys

def stream(dict_body, body):
    return b"<< %s /Length %d >>\nstream\n" % (dict_body, len(body)) + body + b"\nendstream"

def write(path, objs):
    out = bytearray(b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for i, o in enumerate(objs, 1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % i + o + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    for off in offsets:
        out += b"%010d 00000 n \n" % off
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
    open(path, "wb").write(out)

if len(sys.argv) > 3 and sys.argv[2] == "--scan":
    jpg = open(sys.argv[3], "rb").read()
    # Width and height from the JPEG's SOF marker.
    i = 2
    while True:
        marker, size = jpg[i + 1], int.from_bytes(jpg[i + 2:i + 4], "big")
        if marker in (0xC0, 0xC1, 0xC2):
            h, w = int.from_bytes(jpg[i + 5:i + 7], "big"), int.from_bytes(jpg[i + 7:i + 9], "big")
            break
        i += 2 + size
    write(sys.argv[1], [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /XObject << /Im 5 0 R >> >> >>",
        stream(b"", b"q 595 0 0 842 0 0 cm /Im Do Q"),
        stream(b"/Type /XObject /Subtype /Image /Width %d /Height %d /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode" % (w, h), jpg),
    ])
    sys.exit(0)

body = (b"BT /F1 20 Tf 72 770 Td (Ansokan) Tj ET"
        b" BT /F1 11 Tf 72 700 Td (Namn:) Tj ET 0.8 w 130 696 m 420 696 l S"
        b" BT /F1 11 Tf 72 640 Td (Personnummer) Tj ET")
for i in range(10):
    body += b" 0.8 w %d 610 20 22 re S" % (72 + 20 * i)
body += (b" 0.8 w 72 570 12 12 re S BT /F1 11 Tf 90 572 Td (Ja) Tj ET"
         b" BT /F1 11 Tf 72 545 Td (Meddelande) Tj ET 0.8 w 72 450 448 85 re S")
write(sys.argv[1], [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    stream(b"", body),
    b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
])
