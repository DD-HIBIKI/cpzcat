#!/usr/bin/env python3
"""Generate the 100x100 pixel keyboard icon for the BT Keyboard app."""
from PIL import Image, ImageDraw

G = (46, 204, 113, 255)   # green
D = (18, 28, 22, 255)     # dark body
W = (240, 240, 240, 255)  # key glyph

N = 25
img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
d = ImageDraw.Draw(img)

# body
d.rectangle([1, 6, 23, 18], fill=D, outline=G)
# screen strip on top of the body (a thin line, hints at the device)
d.line([3, 7, 21, 7], fill=G)

# three key rows
for row, y in enumerate((9, 12, 15)):
    x = 3
    while x <= 20:
        w = 2
        d.rectangle([x, y, x + w - 1, y + 1], fill=W if (row + x) % 3 else G)
        x += w + 1

# spacebar
d.rectangle([8, 17, 16, 17], fill=W)

img = img.resize((100, 100), Image.NEAREST)
img.save("/tmp/btkbd.png")
print("ok")
