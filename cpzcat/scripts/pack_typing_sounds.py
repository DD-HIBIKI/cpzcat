#!/usr/bin/env python3
"""Pack upstream KuroCat mechanical keyboard WAV clips into a compact 48 kHz mono S16_LE blob.

Output format (little-endian):
  - 4 bytes magic: b"KTPS"
  - u32 clip_count (18)
  - clip_count * u32 sample_counts
  - concatenated i16 samples at 48000 Hz mono

Slot order:
  0..8   : k0..k7       (normal key-down)
  8..12  : up0..up3     (normal key-up)
  12..14 : space0..1    (spacebar down)
  14     : space_up     (spacebar up)
  15     : enter        (enter down)
  16     : enter_up     (enter up)
  17     : backspace    (backspace down)
"""
from __future__ import annotations

import argparse
import base64
import math
import os
import re
import struct
from pathlib import Path

DEFAULT_OUT_BIN = Path(__file__).resolve().parent.parent / "src" / "typing_sounds.bin"
TARGET_SR = 48000

SLOTS = [
    "k0", "k1", "k2", "k3", "k4", "k5", "k6", "k7",
    "up0", "up1", "up2", "up3",
    "space0", "space1", "space_up",
    "enter", "enter_up", "backspace",
]


def parse_wav_mono16(raw: bytes) -> tuple[int, list[int]]:
    if len(raw) < 44 or raw[:4] != b"RIFF" or raw[8:12] != b"WAVE":
        raise ValueError("Not a RIFF WAVE file")
    pos = 12
    fmt = ch = bps = 0
    sr = 0
    pcm_bytes = b""
    while pos + 8 <= len(raw):
        cid = raw[pos:pos + 4]
        sz = struct.unpack_from("<I", raw, pos + 4)[0]
        body = raw[pos + 8:pos + 8 + sz]
        if cid == b"fmt " and len(body) >= 16:
            fmt, ch, sr, _br, _ba, bps = struct.unpack_from("<HHIIHH", body, 0)
        elif cid == b"data":
            pcm_bytes = body
        pos += 8 + sz + (sz & 1)
    if fmt != 1 or bps != 16 or ch not in (1, 2) or sr <= 0:
        raise ValueError(f"Unsupported WAV format: fmt={fmt} ch={ch} sr={sr} bps={bps}")
    n = len(pcm_bytes) // (2 * ch)
    samples = list(struct.unpack(f"<{n * ch}h", pcm_bytes[:n * 2 * ch]))
    if ch == 2:
        samples = [(samples[i * 2] + samples[i * 2 + 1]) // 2 for i in range(n)]
    return sr, samples


def resample_cubic(src: list[int], src_sr: int, dst_sr: int) -> list[int]:
    if src_sr == dst_sr or not src:
        return list(src)
    n_src = len(src)
    n_dst = max(1, int(round(n_src * dst_sr / src_sr)))
    out: list[int] = [0] * n_dst
    ratio = src_sr / dst_sr
    for i in range(n_dst):
        x = i * ratio
        i1 = int(math.floor(x))
        t = x - i1
        p0 = src[max(0, min(n_src - 1, i1 - 1))]
        p1 = src[max(0, min(n_src - 1, i1))]
        p2 = src[max(0, min(n_src - 1, i1 + 1))]
        p3 = src[max(0, min(n_src - 1, i1 + 2))]
        # Catmull-Rom spline interpolation
        a0 = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3
        a1 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3
        a2 = -0.5 * p0 + 0.5 * p2
        a3 = p1
        v = ((a0 * t + a1) * t + a2) * t + a3
        out[i] = max(-32767, min(32767, int(round(v))))
    return out


def resolve_src_path(cli_src: str | None) -> Path:
    raw = cli_src or os.environ.get("KUROCAT_SRC", "").strip()
    if not raw:
        raise SystemExit(
            "Missing KuroCat source path. Pass --src <path/to/typingSoundData.ts or KuroCat repo> "
            "or set environment variable KUROCAT_SRC."
        )
    p = Path(raw).expanduser()
    if p.is_dir():
        cand = p / "src" / "typingSoundData.ts"
        if cand.is_file():
            return cand
        cand2 = p / "typingSoundData.ts"
        if cand2.is_file():
            return cand2
        raise SystemExit(f"Could not find typingSoundData.ts under directory: {p}")
    if not p.is_file():
        raise SystemExit(f"Source file not found: {p}")
    return p


def main() -> None:
    ap = argparse.ArgumentParser(
        description="Pack KuroCat typingSoundData.ts WAV clips into 48 kHz mono S16_LE typing_sounds.bin."
    )
    ap.add_argument(
        "src_pos",
        nargs="?",
        default=None,
        help="Path to KuroCat typingSoundData.ts or KuroCat repo directory (overrides KUROCAT_SRC)",
    )
    ap.add_argument(
        "--src",
        dest="src_opt",
        default=None,
        help="Path to KuroCat typingSoundData.ts or KuroCat repo directory (overrides KUROCAT_SRC)",
    )
    ap.add_argument(
        "--out",
        type=Path,
        default=DEFAULT_OUT_BIN,
        help=f"Output binary path (default: {DEFAULT_OUT_BIN})",
    )
    args = ap.parse_args()
    src_ts = resolve_src_path(args.src_opt or args.src_pos)
    out_bin: Path = args.out

    txt = src_ts.read_text(encoding="utf-8")
    raw_map = dict(re.findall(r'(\w+):\s*"([A-Za-z0-9+/=]+)"', txt))
    clips: list[list[int]] = []
    for slot in SLOTS:
        if slot not in raw_map:
            raise SystemExit(f"Missing slot {slot} in {src_ts}")
        sr, samples = parse_wav_mono16(base64.b64decode(raw_map[slot]))
        rs = resample_cubic(samples, sr, TARGET_SR)
        peak = max(abs(s) for s in rs) if rs else 0
        rms = math.sqrt(sum(s * s for s in rs) / max(1, len(rs)))
        print(f"  {slot:10s}: {len(rs):4d} frames ({len(rs)/TARGET_SR*1000:5.1f} ms)  peak={peak/32767:.3f}  rms={rms/32767:.3f}")
        clips.append(rs)

    buf = bytearray()
    buf.extend(b"KTPS")
    buf.extend(struct.pack("<I", len(clips)))
    for c in clips:
        buf.extend(struct.pack("<I", len(c)))
    for c in clips:
        buf.extend(struct.pack(f"<{len(c)}h", *c))

    out_bin.write_bytes(bytes(buf))
    print(f"Wrote {out_bin} ({len(buf):,} bytes, {len(buf)/1024:.1f} KB)")


if __name__ == "__main__":
    main()
