"""Generate crates/lime-tsf/assets/limee.ico (a lime cross-section).

Usage: python scripts/make-icon.py [output.ico] [--preview preview.png]
Requires Pillow. The .ico is committed, so building LIMEE does not need Python.
"""

import argparse
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

SIZES = (16, 20, 24, 32, 40, 48, 64, 256)
SUPERSAMPLE = 8

RIND = (36, 122, 52, 255)
PITH = (240, 247, 226, 255)
FLESH = (160, 214, 60, 255)
SEGMENT_LINE = (240, 247, 226, 255)

# Drawn per size class because shrinking the large drawing blurs thin lines
# into mush. Radii are fractions of the half-width; widths are in output px.
# (segments, rind outer, rind inner, pith inner, line width px)
SMALL = (6, 0.97, 0.72, 0.62, 1.7)
MEDIUM = (8, 0.97, 0.80, 0.70, 1.4)
LARGE = (10, 0.97, 0.84, 0.76, 1.8)
SMALL_MAX = 24
MEDIUM_MAX = 40
HUB_FRACTION = 0.10


def style_for(size):
    if size <= SMALL_MAX:
        return SMALL
    if size <= MEDIUM_MAX:
        return MEDIUM
    return LARGE


def draw_lime(size):
    segments, rind_out, rind_in, pith_in, line_px = style_for(size)
    big = size * SUPERSAMPLE
    center = big / 2
    half = big / 2
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    def disc(fraction, color):
        r = half * fraction
        draw.ellipse((center - r, center - r, center + r, center + r), fill=color)

    disc(rind_out, RIND)
    disc(rind_in, PITH)
    disc(pith_in, FLESH)

    line_w = max(1, round(line_px * SUPERSAMPLE))
    reach = half * pith_in
    for i in range(segments):
        angle = math.tau * i / segments - math.pi / 2
        end = (center + reach * math.cos(angle), center + reach * math.sin(angle))
        draw.line((center, center, *end), fill=SEGMENT_LINE, width=line_w)
    hub = half * HUB_FRACTION
    draw.ellipse((center - hub, center - hub, center + hub, center + hub), fill=SEGMENT_LINE)

    return image.resize((size, size), Image.LANCZOS)


def write_preview(images, path):
    shown = [s for s in (16, 20, 24, 32)]
    scale = 8
    pad = 8
    backgrounds = ((0x20, 0x20, 0x20), (0xF3, 0xF3, 0xF3))
    cell = 32 * scale + pad * 2
    sheet = Image.new("RGB", (cell * len(shown), cell * len(backgrounds)))
    for row, bg in enumerate(backgrounds):
        for col, size in enumerate(shown):
            tile = Image.new("RGBA", (size, size), bg + (255,))
            tile.alpha_composite(images[size])
            tile = tile.resize((size * scale, size * scale), Image.NEAREST)
            cell_img = Image.new("RGB", (cell, cell), bg)
            cell_img.paste(tile.convert("RGB"), (pad, pad))
            sheet.paste(cell_img, (col * cell, row * cell))
    path.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(path)


def main():
    root = Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser()
    parser.add_argument("output", nargs="?", default=root / "crates/lime-tsf/assets/limee.ico")
    parser.add_argument("--preview", type=Path)
    args = parser.parse_args()

    images = {size: draw_lime(size) for size in SIZES}
    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    # Pillow resamples append_images only for sizes it is told about, so pass
    # each prerendered frame explicitly instead of letting it rescale one.
    largest = images[max(SIZES)]
    largest.save(
        output,
        format="ICO",
        sizes=[(s, s) for s in SIZES],
        append_images=[images[s] for s in SIZES if s != max(SIZES)],
    )
    if args.preview:
        write_preview(images, args.preview)
    return 0


if __name__ == "__main__":
    sys.exit(main())
