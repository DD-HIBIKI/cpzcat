#!/usr/bin/env python3
"""Throwaway feasibility mock: what a KuroCat-style pet would look like inside
cpzbtkbd's 320x170 terminal (~51x13 cells, Monospace 10 / LiberationMono).

It renders half-block art (2 vertical "pixels" per cell) with the ANSI-16
palette and saves a 1:1 PNG mock, plus the genuine ANSI escape stream.

    python ansi_cat_mock.py            -> mock_typing.png / mock_idle.png
"""
from PIL import Image, ImageDraw, ImageFont
import os

CELL_W, CELL_H = 6, 13
COLS, ROWS = 51, 13
W, H = 320, 170
X0 = (W - COLS * CELL_W) // 2
Y0 = (H - ROWS * CELL_H) // 2

# ANSI 16 palette (lxterminal defaults)
PAL = {
    "0": (0, 0, 0), "1": (170, 0, 0), "2": (0, 170, 0), "3": (170, 85, 0),
    "4": (0, 0, 170), "5": (170, 0, 170), "6": (0, 170, 170), "7": (170, 170, 170),
    "8": (85, 85, 85), "9": (255, 85, 85), "a": (85, 255, 85), "b": (255, 255, 85),
    "c": (85, 85, 255), "d": (255, 85, 255), "e": (85, 255, 255), "f": (255, 255, 255),
}
# sprite legend -> palette key
LEGEND = {
    ".": None, "K": "8", "H": "7", "W": "f", "E": "b", "P": "0",
    "N": "9", "G": "8", "g": "0", "L": "7",
}

# 20 wide x 16 tall: ears, head, chest, body (paws + keyboard are overlays)
CAT_BODY = [
    "....................",
    "..K..............K..",
    "..KKK..........KKK..",
    ".HHKKKKKKKKKKKKKKKK.",
    ".HKKKKKKKKKKKKKKKKK.",
    ".KKEEKKKKKKKKKKEEKK.",
    ".KKEPKKKKKKKKKKPEKK.",
    ".KKKKKKKKNNKKKKKKKK.",
    "KKKKKKKKKKNNKKKKKKKK",
    "..KKKKKKKKKKKKKKKK..",
    "...KKKKKKKKKKKKKK...",
    "...KHHKKKKKKKKKKK...",
    "...KHKKKKKKKKKKKK...",
    "...KKKKKKKKKKKKKK...",
    "...KKKKKKKKKKKKKK...",
    "...KKKKKKKKKKKKKK...",
]
KEYBOARD = [
    ".gggggggggggggggggg.",
    "gGgGgGgGgGgGgGgGgGgG",
]
# one paw raised = typing; two frames alternate pixels
PAW_LEFT_UP = [(13, ["..HH................", "..HH................"])]
PAW_RIGHT_UP = [(13, ["................HH..", "................HH.."])]
PAW_DOWN = [(14, ["..HH............HH..", "..HH............HH.."])]


def blit(pix, rows, cx, cy):
    for j, line in enumerate(rows):
        for i, ch in enumerate(line):
            col = LEGEND.get(ch)
            if col is None:
                continue
            y, x = cy + j, cx + i
            if 0 <= y < len(pix) and 0 <= x < COLS:
                pix[y][x] = col


def screen(pix):
    """-> per-cell (char, fg, bg)"""
    out = []
    for r in range(ROWS):
        row = []
        for c in range(COLS):
            top = pix[2 * r][c]
            bot = pix[2 * r + 1][c]
            if top is None and bot is None:
                row.append((" ", None, None))
            elif top == bot:
                row.append(("\u2588", top, None))
            elif bot is None:
                row.append(("\u2580", top, None))
            elif top is None:
                row.append(("\u2584", bot, None))
            else:
                row.append(("\u2580", top, bot))
        out.append(row)
    return out


def ansi_stream(grid, text_overlay):
    lines = []
    for r, row in enumerate(grid):
        buf, cur = [], (None, None)
        for c, (ch, fg, bg) in enumerate(row):
            want = (fg, bg)
            if want != cur:
                seq = "\x1b[0m"
                if fg:
                    seq += "\x1b[%sm" % ("3" + fg if fg < "8" else "9" + fg[-1])
                if bg:
                    seq += "\x1b[%sm" % ("4" + bg if bg < "8" else "10" + bg[-1])
                buf.append(seq)
                cur = want
            buf.append(ch)
        lines.append("".join(buf) + "\x1b[0m")
    return "\r\n".join(lines)


def render(pix, texts, path):
    img = Image.new("RGB", (W, H), PAL["0"])
    d = ImageDraw.Draw(img)
    grid = screen(pix)
    for r, row in enumerate(grid):
        for c, (ch, fg, bg) in enumerate(row):
            x, y = X0 + c * CELL_W, Y0 + r * CELL_H
            if bg:
                d.rectangle([x, y, x + CELL_W - 1, y + CELL_H - 1], fill=PAL[bg])
            if ch != " " and fg:
                if ch == "\u2588":
                    d.rectangle([x, y, x + CELL_W - 1, y + CELL_H - 1], fill=PAL[fg])
                elif ch in "\u2580\u2584":
                    hh = CELL_H / 2
                    top = ch == "\u2580"
                    d.rectangle([x, y + (0 if top else hh), x + CELL_W - 1,
                                 y + (hh if top else CELL_H) - 1], fill=PAL[fg])
    font = ImageFont.truetype("C:/Windows/Fonts/consola.ttf", 11)
    for (col, row, s, fg, bg) in texts:
        x, y = X0 + col * CELL_W, Y0 + row * CELL_H
        if bg:
            d.rectangle([x, y, x + len(s) * CELL_W - 1, y + CELL_H - 1], fill=PAL[bg])
        d.text((x, y + 1), s, font=font, fill=PAL[fg])
    img.save(path)
    return grid


def build(typing=True, frame=0):
    pix = [[None] * COLS for _ in range(ROWS * 2)]
    cx, cy = COLS - 22, 4                        # sprite pixel coords
    blit(pix, CAT_BODY, cx, cy)
    blit(pix, KEYBOARD, cx, cy + 16)
    if typing:
        dy, rows = (PAW_LEFT_UP if frame == 0 else PAW_RIGHT_UP)[0]
        blit(pix, rows, cx, cy + dy)
        for i in ((1, 3, 5, 8) if frame == 0 else (11, 13, 15, 18)):
            pix[cy + 17][cx + i] = "b"           # lit keys
    else:
        dy, rows = PAW_DOWN[0]
        blit(pix, rows, cx, cy + dy)
    return pix


TEXT_COMMON = [
    (1, 0, "BT Keyboard", "f", None),
    (14, 0, "CPZ Keyboard", "8", None),
    (1, 2, "CONNECTED  notify: yes", "a", None),
    (1, 3, "host: iPhone", "7", None),
]

texts_typing = TEXT_COMMON + [
    (1, 6, "sent 1284", "f", None),
    (1, 7, "wpm   62", "b", None),
    (1, 9, "  n i c e !", "e", None),
    (1, 12, "quit: Ctrl+\\", "8", None),
]
texts_idle = TEXT_COMMON + [
    (1, 6, "sent 1284", "f", None),
    (1, 7, "wpm    0", "8", None),
    (1, 9, "  z z z ...", "8", None),
    (1, 12, "quit: Ctrl+\\", "8", None),
]

if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    shots = []
    for typing, name in ((True, "mock_typing"), (False, "mock_idle")):
        pix = build(typing)
        grid = render(pix, texts_typing if typing else texts_idle,
                      os.path.join(here, name + ".png"))
        with open(os.path.join(here, name + ".ans"), "w", encoding="utf-8") as f:
            f.write(ansi_stream(grid, None))
        shots.append((Image.open(os.path.join(here, name + ".png")), name))
        print("wrote", name)

    sheet = Image.new("RGB", (2 * W + 30, H + 34), (18, 18, 20))
    d = ImageDraw.Draw(sheet)
    f = ImageFont.truetype("C:/Windows/Fonts/consola.ttf", 14)
    labels = {"mock_typing": "typing (anim 2 frames)", "mock_idle": "idle / disconnected"}
    for i, (im, name) in enumerate(shots):
        x = 10 + i * (W + 10)
        d.text((x, 9), labels[name], font=f, fill=(220, 220, 220))
        sheet.paste(im, (x, 30))
    sheet.save(os.path.join(here, "mock_compare.png"))
    print("wrote mock_compare")
