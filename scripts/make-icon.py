"""Draws Knowlify's icon: a pen on the blue of the tablet app's icon, flat and square."""

from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
# The pen of android/app/src/main/res/drawable/icon.xml, enlarged, on a field of 108.
PEN = [(36, 72), (40, 58), (68, 30), (78, 40), (50, 68)]


def point(x, y):
    return ((x - 54) * 1.45 + 52) * SIZE / 108, ((y - 54) * 1.45 + 57) * SIZE / 108


image = Image.new("RGBA", (SIZE, SIZE), "#005C80")
draw = ImageDraw.Draw(image)
draw.polygon([point(*p) for p in PEN], fill="white")
draw.polygon([point(36, 72), point(38.3, 64), point(44.2, 69.7)], fill="#FFD250")
draw.rectangle([point(36, 77), point(80, 80.5)], fill="#2F9CC4")

out = Path(__file__).parent.parent / "crates/knowlify-app/assets"
image.resize((256, 256), Image.LANCZOS).save(out / "icon-256.png")
image.save(out / "icon.ico", sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
