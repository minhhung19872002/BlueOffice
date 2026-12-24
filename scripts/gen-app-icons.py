"""Window / executable icons of BlueSheet and BlueSlide (own drawings, same family as the
BlueDoc icon in apps/desktop/src-tauri/icons: a white page on a rounded tile).

    python scripts/gen-app-icons.py        # needs Pillow; writes icons/sheet and icons/slide
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent / "apps/desktop/src-tauri/icons"
UNIT = 64  # drawing grid, as in apps/web/public/favicon.svg
SCALE = 16  # drawn at 1024 px and reduced for each size
ICO = [16, 24, 32, 48, 64, 256]


def base(tile, fold):
    im = Image.new("RGBA", (UNIT * SCALE,) * 2, (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    s = SCALE
    d.rounded_rectangle((0, 0, 64 * s - 1, 64 * s - 1), 14 * s, fill=tile)
    d.rounded_rectangle((14 * s, 14 * s, 48 * s, 54 * s), 4 * s, fill="#ffffff")
    # The folded corner of the page.
    d.polygon([(38 * s, 13 * s), (49 * s, 13 * s), (49 * s, 24 * s)], fill=tile)
    d.polygon([(38 * s, 14 * s), (48 * s, 24 * s), (38 * s, 24 * s)], fill=fold)
    return im, d


def sheet():
    im, d = base("#0b6b58", "#c9ebe2")
    s = SCALE
    # A table: a filled heading row and column, two rows of cells.
    for row in range(3):
        for col in range(3):
            x, y = 19 + col * 8.5, 29 + row * 7
            fill = "#14a085" if row == 0 or col == 0 else "#a6dccf"
            d.rounded_rectangle((x * s, y * s, (x + 7) * s, (y + 5.5) * s), s, fill=fill)
    return im


def slide():
    im, d = base("#b0154f", "#fad3e0")
    s = SCALE
    # A screen with a play mark.
    d.rounded_rectangle((19 * s, 29 * s, 43 * s, 46 * s), 2 * s, fill="#e0457b")
    d.polygon([(28 * s, 32.5 * s), (28 * s, 42.5 * s), (36.5 * s, 37.5 * s)], fill="#ffffff")
    return im


for name, image in (("sheet", sheet()), ("slide", slide())):
    out = ROOT / name
    out.mkdir(parents=True, exist_ok=True)

    def at(size, image=image):
        return image.resize((size, size), Image.LANCZOS)

    for file, size in (("32x32", 32), ("128x128", 128), ("128x128@2x", 256), ("icon", 512)):
        at(size).save(out / f"{file}.png", optimize=True)
    at(256).save(out / "icon.ico", sizes=[(n, n) for n in ICO], append_images=[at(n) for n in ICO])
    at(512).save(out / "icon.icns")
