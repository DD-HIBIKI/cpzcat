#!/usr/bin/env python3
"""Generate 4x-supersampled KuroCat BT Keyboard app icons (100x100 & 256x256).

Renders at 1024x1024 RGBA using KuroCat's exact BODY_SLICES silhouette, rounded
cubic-bezier ears, chartreuse eyes, red collar + golden bell, mini mechanical
keyboard with glowing pressed keycap, and a crisp Bluetooth emblem, then
LANCZOS-downsamples to icon-100.png and packaging/icon-256.png.
"""
from __future__ import annotations

import math
from pathlib import Path
from PIL import Image, ImageDraw


def cubic_pts(p0, p1, p2, p3, n=24):
    pts = []
    for k in range(n + 1):
        t = k / n
        mt = 1.0 - t
        x = mt**3 * p0[0] + 3 * mt**2 * t * p1[0] + 3 * mt * t**2 * p2[0] + t**3 * p3[0]
        y = mt**3 * p0[1] + 3 * mt**2 * t * p1[1] + 3 * mt * t**2 * p2[1] + t**3 * p3[1]
        pts.append((x, y))
    return pts


def quad_pts(p0, p1, p2, n=16):
    pts = []
    for k in range(n + 1):
        t = k / n
        mt = 1.0 - t
        x = mt**2 * p0[0] + 2 * mt * t * p1[0] + t**2 * p2[0]
        y = mt**2 * p0[1] + 2 * mt * t * p1[1] + t**2 * p2[1]
        pts.append((x, y))
    return pts


def draw_thick_curve(draw: ImageDraw.ImageDraw, pts, width: float, fill):
    r = width * 0.5
    w_int = max(1, int(round(width)))
    for i in range(len(pts) - 1):
        draw.line([pts[i], pts[i + 1]], fill=fill, width=w_int)
    for x, y in pts:
        draw.ellipse([x - r, y - r, x + r, y + r], fill=fill)


def rot_pt(x, y, cx, cy, ang):
    s, c = math.sin(ang), math.cos(ang)
    dx, dy = x - cx, y - cy
    return (cx + dx * c - dy * s, cy + dx * s + dy * c)


def render_icon(size: int = 1024) -> Image.Image:
    S = size
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))

    # 1) Rounded squircle tile with ocean-teal vertical gradient (KuroCat signature backdrop)
    margin = int(S * 0.045)
    rad = int(S * 0.22)
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [margin, margin, S - margin, S - margin], radius=rad, fill=255
    )

    grad = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(grad)
    top_col = (46, 146, 180)
    mid_col = (33, 114, 144)
    bot_col = (21, 74, 96)
    for y in range(margin, S - margin + 1):
        u = (y - margin) / max(1, (S - 2 * margin))
        if u < 0.55:
            t = u / 0.55
            col = tuple(int(top_col[i] + (mid_col[i] - top_col[i]) * t) for i in range(3))
        else:
            t = (u - 0.55) / 0.45
            col = tuple(int(mid_col[i] + (bot_col[i] - mid_col[i]) * t) for i in range(3))
        gd.line([(margin, y), (S - margin, y)], fill=col + (255,))
    img.paste(grad, (0, 0), mask)

    # Subtle glossy inner rim & crisp outer frame
    d = ImageDraw.Draw(img, "RGBA")
    d.rounded_rectangle(
        [margin + 8, margin + 8, S - margin - 8, S - margin - 8],
        radius=rad - 8,
        outline=(176, 232, 248, 82),
        width=10,
    )
    d.rounded_rectangle(
        [margin, margin, S - margin, S - margin],
        radius=rad,
        outline=(12, 34, 46, 235),
        width=14,
    )

    # 2) Subtle crisp Bluetooth rune in top-right corner
    bx, by, bs = S * 0.825, S * 0.178, S * 0.056
    bt_col = (214, 244, 255, 225)
    bt_pts = [
        (bx - bs * 0.55, by - bs * 0.48),
        (bx + bs * 0.58, by + bs * 0.46),
        (bx, by + bs * 0.96),
        (bx, by - bs * 0.96),
        (bx + bs * 0.58, by - bs * 0.46),
        (bx - bs * 0.55, by + bs * 0.48),
    ]
    draw_thick_curve(d, bt_pts, S * 0.015, bt_col)

    # 3) KuroCat silhouette (clipped neatly to the rounded tile!)
    cat_layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    cd = ImageDraw.Draw(cat_layer, "RGBA")

    # Scale KuroCat logical coords (catCenterX=196, catTopY=82, catHeight=226)
    sc = 3.25
    ox = S * 0.49 - 196.0 * sc
    oy = S * 0.45 - 200.0 * sc
    tilt = -0.045  # slight charming head tilt

    def to_px(x, y):
        return (ox + x * sc, oy + y * sc)

    # Tail curving playfully from lower-right hip up along the right side
    tail_pts = cubic_pts(
        to_px(252, 272),
        to_px(292, 274),
        to_px(300, 234),
        to_px(322, 224),
        n=28,
    )
    draw_thick_curve(cd, tail_pts, 17.5 * sc, (20, 19, 20, 255))

    # Exact KuroCat BODY_SLICES (chubby sitting pear silhouette)
    slices = [
        (0.12, 49.0),
        (0.21, 56.0),
        (0.30, 60.0),
        (0.38, 52.0),
        (0.47, 54.0),
        (0.57, 62.0),
        (0.68, 70.0),
        (0.79, 73.0),
        (0.90, 69.0),
        (0.97, 58.0),
        (1.00, 46.0),
    ]
    hcx, hcy = 196.0, 82.0 + 0.24 * 226.0
    left_ctrl, right_ctrl = [], []
    for t, hw in slices:
        y = 82.0 + t * 226.0
        lx, rx = 196.0 - hw, 196.0 + hw
        if t <= 0.38:
            tw = 1.0 if t <= 0.30 else (0.42 - t) / 0.12
            ang = tilt * tw
            lx, ly = rot_pt(lx, y, hcx, hcy, ang)
            rx, ry = rot_pt(rx, y, hcx, hcy, ang)
            left_ctrl.append(to_px(lx, ly))
            right_ctrl.append(to_px(rx, ry))
        else:
            left_ctrl.append(to_px(lx, y))
            right_ctrl.append(to_px(rx, y))

    def smooth_chain(ctrl):
        out = [ctrl[0]]
        prev = ctrl[0]
        for i in range(len(ctrl) - 1):
            p0, p1 = ctrl[i], ctrl[i + 1]
            mid = ((p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5)
            out.extend(quad_pts(prev, p0, mid, n=8)[1:])
            prev = mid
        out.append(ctrl[-1])
        return out

    r_chain = smooth_chain(right_ctrl)
    l_chain = smooth_chain(left_ctrl)
    crown_x, crown_y = rot_pt(196.0, 82.0 + 0.11 * 226.0 - 2.0, hcx, hcy, tilt)
    crown_arc = quad_pts(left_ctrl[0], to_px(crown_x, crown_y), right_ctrl[0], n=16)
    bot_arc = quad_pts(right_ctrl[-1], to_px(196.0, 314.0), left_ctrl[-1], n=16)
    body_poly = crown_arc + r_chain[1:] + bot_arc[1:] + list(reversed(l_chain[:-1]))
    cd.polygon(body_poly, fill=(20, 19, 20, 255))

    # Compact rounded cubic-bezier cat ears (exact catEngine.ts coordinates)
    for side in (-1.0, 1.0):
        ex0 = hcx + side * 33.0
        ey0 = hcy - 28.0
        ear_ang = tilt + side * 0.08
        ear_local = (
            cubic_pts((side * 19, 20), (side * 19, -8), (side * 12, -23), (side * 3, -21), n=20)
            + cubic_pts((side * 3, -21), (side * -8, -18), (side * -16, -6), (side * -21, 8), n=20)[1:]
        )
        ear_world = []
        for lx, ly in ear_local:
            wx, wy = rot_pt(lx, ly, 0.0, 0.0, ear_ang)
            hx, hy = rot_pt(ex0, ey0, hcx, hcy, tilt)
            ear_world.append(to_px(hx + wx, hy + wy))
        cd.polygon(ear_world, fill=(20, 19, 20, 255))

    # Cheek whiskers (3 per side)
    whisk_col = (212, 216, 224, 160)
    for side in (-1.0, 1.0):
        for i in range(3):
            wy = 16.0 + i * 5.2
            slant = 2.0 + i * 1.1
            p0 = rot_pt(hcx + side * 34.0, hcy + wy, hcx, hcy, tilt)
            p1 = rot_pt(hcx + side * 47.0, hcy + wy + slant, hcx, hcy, tilt)
            draw_thick_curve(cd, [to_px(*p0), to_px(*p1)], 1.6 * sc, whisk_col)

    # Big iconic lemon-chartreuse eyes + expressive vertical oval pupils
    iris_col = (212, 240, 68, 255)
    pupil_col = (14, 14, 16, 255)
    for idx, side in enumerate((-1.0, 1.0)):
        ecx, ecy = rot_pt(hcx + side * 23.0, hcy - 1.0, hcx, hcy, tilt)
        e_ang = tilt + (-0.06 if idx == 0 else 0.06)
        rx, ry = 15.6, 14.2
        iris_poly = []
        for k in range(48):
            a = k / 48.0 * math.tau
            px, py = rot_pt(math.cos(a) * rx, math.sin(a) * ry, 0.0, 0.0, e_ang)
            iris_poly.append(to_px(ecx + px, ecy + py))
        cd.polygon(iris_poly, fill=iris_col)

        prx, pry = 6.6, 9.2
        pupil_poly = []
        for k in range(40):
            a = k / 40.0 * math.tau
            px, py = rot_pt(math.cos(a) * prx + 0.8, math.sin(a) * pry + 1.2, 0.0, 0.0, e_ang)
            pupil_poly.append(to_px(ecx + px, ecy + py))
        cd.polygon(pupil_poly, fill=pupil_col)

    # Signature red collar + gleaming golden bell
    neck_x, neck_y = 196.0, 82.0 + 0.38 * 226.0 - 1.0
    col_rx = 50.5
    col_dip = 11.5
    col_ang = tilt * 0.35

    def collar_curve(dy_off, dip_extra):
        pts_l = [
            rot_pt(-col_rx, dy_off, 0.0, 0.0, col_ang),
            rot_pt(0.0, col_dip + dip_extra, 0.0, 0.0, col_ang),
            rot_pt(col_rx, dy_off, 0.0, 0.0, col_ang),
        ]
        return quad_pts(
            to_px(neck_x + pts_l[0][0], neck_y + pts_l[0][1]),
            to_px(neck_x + pts_l[1][0], neck_y + pts_l[1][1]),
            to_px(neck_x + pts_l[2][0], neck_y + pts_l[2][1]),
            n=24,
        )

    draw_thick_curve(cd, collar_curve(2.0, 7.0), 8.2 * sc, (0, 0, 0, 80))
    draw_thick_curve(cd, collar_curve(0.0, 5.4), 7.2 * sc, (141, 31, 24, 255))
    draw_thick_curve(cd, collar_curve(-0.5, 4.5), 5.0 * sc, (206, 56, 46, 255))

    # Golden bell centered right below collar
    bx_c, by_c = to_px(neck_x + 1.5, neck_y + col_dip + 10.5)
    br_out = 6.8 * sc
    br_in = 5.4 * sc
    cd.ellipse([bx_c - br_out, by_c - br_out + 4, bx_c + br_out, by_c + br_out + 4], fill=(0, 0, 0, 80))
    cd.ellipse([bx_c - br_out, by_c - br_out, bx_c + br_out, by_c + br_out], fill=(115, 80, 18, 255))
    cd.ellipse([bx_c - br_in, by_c - br_in, bx_c + br_in, by_c + br_in], fill=(236, 188, 66, 255))
    cd.rectangle([bx_c - 3.2 * sc, by_c + 0.8 * sc, bx_c + 3.2 * sc, by_c + 2.5 * sc], fill=(51, 34, 8, 255))
    cd.ellipse([bx_c - 1.6 * sc, by_c + 0.6 * sc, bx_c + 1.6 * sc, by_c + 3.8 * sc], fill=(51, 34, 8, 255))
    cd.ellipse([bx_c - 3.4 * sc, by_c - 3.6 * sc, bx_c - 0.2 * sc, by_c - 0.4 * sc], fill=(255, 248, 220, 245))

    # 4) Compact tactile mechanical keyboard tucked at the bottom + cute paws resting on it!
    kb_x0, kb_y0, kb_x1, kb_y1 = S * 0.145, S * 0.725, S * 0.855, S * 0.905
    cd.rounded_rectangle([kb_x0, kb_y0 + 10, kb_x1, kb_y1 + 12], radius=26, fill=(14, 16, 22, 165))
    cd.rounded_rectangle([kb_x0, kb_y0, kb_x1, kb_y1], radius=26, fill=(36, 38, 44, 255), outline=(66, 70, 82, 255), width=7)
    cd.rounded_rectangle([kb_x0 + 16, kb_y0 + 16, kb_x1 - 16, kb_y1 - 18], radius=14, fill=(210, 212, 206, 255))

    # 3 crisp rows of miniature keycaps with orange accents + 1 glowing chartreuse pressed key!
    cols = 8
    rows = 3
    ix0, iy0 = kb_x0 + 24, kb_y0 + 24
    iw = (kb_x1 - kb_x0) - 48
    ih = (kb_y1 - kb_y0) - 48
    cw = iw / cols
    ch = ih / rows
    for r in range(rows):
        for c in range(cols):
            if r == 0 and c in (2, 3, 4, 5):
                if c > 2:
                    continue
                kx0 = ix0 + 2 * cw + 4
                kx1 = ix0 + 6 * cw - 4
            else:
                kx0 = ix0 + c * cw + 4
                kx1 = ix0 + (c + 1) * cw - 4
            ky0 = iy0 + r * ch + 4
            ky1 = iy0 + (r + 1) * ch - 5
            if (r, c) == (1, 6):
                top_c, side_c = (210, 242, 68, 255), (140, 176, 20, 255)  # lit key!
            elif (r, c) in ((1, 0), (1, 5), (2, 5), (2, 6)):
                top_c, side_c = (244, 165, 36, 255), (194, 122, 16, 255)  # orange accents
            else:
                top_c, side_c = (248, 248, 245, 255), (206, 208, 202, 255)
            cd.rounded_rectangle([kx0, ky0 + 5, kx1, ky1 + 4], radius=8, fill=side_c)
            cd.rounded_rectangle([kx0, ky0, kx1, ky1], radius=8, fill=top_c)

    # Two adorable chubby black paws resting on top of the keyboard edge!
    for px, py, prx, pry in (
        (S * 0.34, S * 0.725, S * 0.068, S * 0.052),
        (S * 0.67, S * 0.775, S * 0.068, S * 0.052),
    ):
        cd.ellipse([px - prx, py - pry + 6, px + prx, py + pry + 6], fill=(0, 0, 0, 90))
        cd.ellipse([px - prx, py - pry, px + prx, py + pry], fill=(20, 19, 20, 255))

    # Composite cat+keyboard cleanly inside the rounded squircle mask
    inner_mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(inner_mask).rounded_rectangle(
        [margin + 6, margin + 6, S - margin - 6, S - margin - 6], radius=rad - 6, fill=255
    )
    img.alpha_composite(Image.composite(cat_layer, Image.new("RGBA", (S, S), (0, 0, 0, 0)), inner_mask))

    # Crisp outer bezel ring on top so edges stay razor-clean after LANCZOS
    d = ImageDraw.Draw(img, "RGBA")
    d.rounded_rectangle(
        [margin, margin, S - margin, S - margin],
        radius=rad,
        outline=(12, 34, 46, 235),
        width=14,
    )
    return img


def main():
    here = Path(__file__).resolve().parent
    hi = render_icon(1024)

    pkg_dir = here / "packaging"
    pkg_dir.mkdir(parents=True, exist_ok=True)

    icon256 = hi.resize((256, 256), Image.LANCZOS)
    icon100 = hi.resize((100, 100), Image.LANCZOS)

    icon256.save(pkg_dir / "icon-256.png")
    icon100.save(here / "icon-100.png")

    tmp_out = Path("/tmp/cpzcat.png")
    if tmp_out.parent.exists():
        icon100.save(tmp_out)

    print("wrote", here / "icon-100.png", "and", pkg_dir / "icon-256.png")


if __name__ == "__main__":
    main()
