#!/usr/bin/env python3
"""Regenerates the binary fixtures of tests/fixtures/ (T004). The text fixtures are written by hand.

    python3 tests/fixtures/tools/generate.py

- docs/sample.pdf: written by hand-rolled PDF code using only the Python standard library. No timestamps or IDs,
  so the output is byte-for-byte reproducible.
- images/sample.{png,jpg,gif,webp,bmp}: drawn with Pillow (tested with Pillow 11.1.0). Shapes only, no fonts,
  so the output depends only on the Pillow/libjpeg/libwebp versions.

All output is original work made for this project. See tests/fixtures/README.md for the license.
"""

from pathlib import Path

FIXTURES = Path(__file__).resolve().parent.parent

# --------------------------------------------------------------------------------------------- PDF

PDF_PAGES = [
    (
        "Sample PDF - Page 1",
        [
            "This is a three-page PDF fixture for the PDF renderer (T056, adr/0010).",
            "It uses the standard Helvetica font, so no font file is embedded.",
            "",
            "The text is plain ASCII and is laid out one line per text operator,",
            "so text extraction should return these lines in order.",
        ],
    ),
    (
        "Page 2 - Lists",
        [
            "1. First numbered item",
            "2. Second numbered item",
            "- A bullet with (parentheses) and a backslash \\ to test escaping",
            "",
            "Search target: the word NEEDLE appears exactly once in this document.",
        ],
    ),
    (
        "Page 3 - End",
        [
            "Last page. The :page command should be able to jump here directly.",
            "End of document.",
        ],
    ),
]


def pdf_escape(text: str) -> str:
    return text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def page_stream(title: str, lines: list[str]) -> bytes:
    ops = ["BT", "/F1 20 Tf", "72 720 Td", f"({pdf_escape(title)}) Tj", "/F1 12 Tf", "0 -36 Td"]
    for line in lines:
        ops.append(f"({pdf_escape(line)}) Tj")
        ops.append("0 -18 Td")
    ops.append("ET")
    return ("\n".join(ops) + "\n").encode("ascii")


def build_pdf(pages: list[tuple[str, list[str]]]) -> bytes:
    # Object numbers: 1 catalog, 2 page tree, 3 font, then (page, content) pairs.
    n = len(pages)
    page_ids = [4 + 2 * i for i in range(n)]
    objects: dict[int, bytes] = {
        1: b"<< /Type /Catalog /Pages 2 0 R >>",
        2: f"<< /Type /Pages /Kids [{' '.join(f'{p} 0 R' for p in page_ids)}] /Count {n} >>".encode(),
        3: b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    }
    for i, (title, lines) in enumerate(pages):
        page_id, content_id = page_ids[i], page_ids[i] + 1
        objects[page_id] = (
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
            f"/Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ).encode()
        stream = page_stream(title, lines)
        objects[content_id] = b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"endstream"

    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = {}
    for num in sorted(objects):
        offsets[num] = len(out)
        out += b"%d 0 obj\n" % num + objects[num] + b"\nendobj\n"
    xref_at = len(out)
    size = max(objects) + 1
    out += b"xref\n0 %d\n0000000000 65535 f \n" % size
    for num in range(1, size):
        out += b"%010d 00000 n \n" % offsets[num]
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (size, xref_at)
    return bytes(out)


# ------------------------------------------------------------------------------------------ images


def gradient(size, alpha=False):
    from PIL import Image

    w, h = size
    img = Image.new("RGBA" if alpha else "RGB", size)
    px = img.load()
    for y in range(h):
        for x in range(w):
            r, g, b = 40 + 180 * x // w, 60 + 150 * y // h, 200 - 120 * x // w
            px[x, y] = (r, g, b, 255) if alpha else (r, g, b)
    return img


def make_images(out_dir: Path) -> None:
    from PIL import Image, ImageDraw

    # PNG: landscape with an alpha channel (transparent corners, semi-transparent disc).
    png = gradient((320, 200), alpha=True)
    d = ImageDraw.Draw(png)
    d.rectangle([0, 0, 40, 40], fill=(0, 0, 0, 0))
    d.rectangle([280, 160, 319, 199], fill=(0, 0, 0, 0))
    d.ellipse([110, 50, 210, 150], fill=(255, 255, 255, 128), outline=(0, 0, 0, 255), width=3)
    png.save(out_dir / "sample.png", optimize=True)

    # JPEG: portrait, to exercise aspect-ratio fitting in the image modal.
    jpg = gradient((200, 320))
    ImageDraw.Draw(jpg).polygon([(100, 40), (170, 280), (30, 280)], fill=(250, 200, 40), outline=(0, 0, 0))
    jpg.save(out_dir / "sample.jpg", quality=85, optimize=True)

    # GIF: three-frame animation (renderers show the first frame).
    frames = []
    for i, color in enumerate([(220, 40, 40), (40, 180, 60), (40, 80, 220)]):
        f = Image.new("RGB", (160, 120), (245, 245, 245))
        ImageDraw.Draw(f).rectangle([20 + 40 * i, 30, 60 + 40 * i, 90], fill=color)
        frames.append(f.convert("P", palette=Image.Palette.ADAPTIVE, colors=16))
    frames[0].save(out_dir / "sample.gif", save_all=True, append_images=frames[1:], duration=300, loop=0)

    # WebP: square, lossy.
    webp = gradient((256, 256))
    ImageDraw.Draw(webp).ellipse([48, 48, 208, 208], outline=(255, 255, 255), width=8)
    webp.save(out_dir / "sample.webp", quality=80, method=6)

    # BMP: small, uncompressed 24-bit.
    bmp = gradient((96, 64))
    ImageDraw.Draw(bmp).line([(0, 0), (95, 63)], fill=(0, 0, 0), width=2)
    bmp.save(out_dir / "sample.bmp")


def main() -> None:
    (FIXTURES / "docs").mkdir(exist_ok=True)
    (FIXTURES / "images").mkdir(exist_ok=True)
    (FIXTURES / "docs" / "sample.pdf").write_bytes(build_pdf(PDF_PAGES))
    make_images(FIXTURES / "images")
    for p in sorted([FIXTURES / "docs" / "sample.pdf", *(FIXTURES / "images").iterdir()]):
        print(f"{p.relative_to(FIXTURES)}: {p.stat().st_size} bytes")


if __name__ == "__main__":
    main()
