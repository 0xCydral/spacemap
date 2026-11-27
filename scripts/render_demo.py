#!/usr/bin/env python3
"""Render docs/assets/demo.gif from the recorded output of a real spacemap run.

    python3 scripts/render_demo.py          # write docs/assets/demo.gif
    python3 scripts/render_demo.py --check  # verify the GIF, transcript and README

The renderer executes no product code and touches no network. Every number,
path and label on screen is parsed from the recorded stdout in
scripts/demo_transcript.json. Needs Pillow.
"""

import argparse
import hashlib
import io
import json
import re
import sys
from functools import lru_cache
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
TRANSCRIPT = ROOT / "scripts" / "demo_transcript.json"
GIF = ROOT / "docs" / "assets" / "demo.gif"
POSTER = ROOT / "docs" / "assets" / "demo-poster.png"
README = ROOT / "README.md"

W, H = 1040, 660
STEP_MS = 50  # 20 fps
T_END = 6.4  # seconds until every element is in place
HOLD_MS = 3000  # final frame stays on screen
MAX_BYTES = 3 * 1024 * 1024
REQUIRED_KEYS = (
    "schema_version", "captured_at", "command", "exit_code", "stdout",
    "stderr", "network", "provenance", "rebuild_command",
)

# Amber Ops on dark graphite: amber = data, blue = actions, gray = secondary.
GROUND = (19, 21, 25)
PANEL = (27, 30, 35)
BORDER = (46, 51, 59)
TRACK = (38, 42, 49)
TEXT = (230, 232, 235)
MUTED = (138, 145, 155)
AMBER = (245, 165, 36)
BLUE = (90, 169, 255)

HEADER_BOX = (14, 14, 1026, 92)
LEFT_BOX = (14, 104, 659, 624)  # 645 px = 62% of the canvas
RIGHT_BOX = (672, 104, 1026, 624)  # 354 px = 34%

FONTS = (
    ("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
     "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"),
    ("/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
     "/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf"),
    ("/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
     "/usr/share/fonts/truetype/noto/NotoSansMono-Bold.ttf"),
)

UNITS = {"B": 1, "KiB": 1024, "MiB": 1024**2, "GiB": 1024**3}
HEADER_RE = re.compile(r"^== (.+?)  ([\d.]+ \w+) in (\d+) files, [\d.]+s, (\d+) unreadable")
ROW_RE = re.compile(r"^\s*([\d.]+) (B|KiB|MiB|GiB)\s+[█·]+\s+([\d.]+)%  (.*)$")
FILE_RE = re.compile(r"^\s*([\d.]+) (B|KiB|MiB|GiB)  (\./.+)$")


def font(size, bold=False):
    return _font(size, bold)


@lru_cache(maxsize=None)
def _font(size, bold):
    for regular, heavy in FONTS:
        path = heavy if bold else regular
        if Path(path).exists():
            return ImageFont.truetype(path, size)
    return ImageFont.load_default(size)  # deterministic fallback, bundled with Pillow


# ---------------------------------------------------------------- parsing

def parse(stdout):
    """Turn the recorded stdout into the numbers the picture needs."""
    head, tree, files, in_files = None, [], [], False
    for line in stdout.split("\n"):
        if line.startswith("== "):
            m = HEADER_RE.match(line)
            if m:
                head = {"root": m.group(1), "total": m.group(2),
                        "files": m.group(3), "unreadable": m.group(4)}
        elif line == "Biggest files:":
            in_files = True
        elif not in_files and (m := ROW_RE.match(line)):
            text = m.group(4)
            idx = next((i for i, c in enumerate(text) if c in "├└"), -1)
            tree.append({
                "size": f"{m.group(1)} {m.group(2)}",
                "bytes": float(m.group(1)) * UNITS[m.group(2)],
                "pct": m.group(3) + "%",
                "label": text[idx:] if idx >= 0 else text,
                "depth": 0 if idx < 0 else 1 + idx // 3,
            })
        elif in_files and (m := FILE_RE.match(line)):
            path = m.group(3)
            name = path.rsplit("/", 1)[1]
            files.append({
                "size": f"{m.group(1)} {m.group(2)}",
                "bytes": float(m.group(1)) * UNITS[m.group(2)],
                "dir": path[: -len(name)], "name": name,
            })
    if not head or not tree or not files:
        raise ValueError("transcript stdout does not look like spacemap output")
    return head, tree, files


def load_transcript():
    data = json.loads(TRANSCRIPT.read_text(encoding="utf-8"))
    missing = [k for k in REQUIRED_KEYS if k not in data]
    if missing:
        raise ValueError(f"transcript is missing keys: {missing}")
    return data


# ---------------------------------------------------------------- drawing

def mix(a, b, k):
    return tuple(round(a[i] + (b[i] - a[i]) * k) for i in range(3))


def lin(t, start, dur):
    return min(max((t - start) / dur, 0.0), 1.0)


def ease(x):
    return 1 - (1 - x) ** 3


def text(d, xy, s, size, color, bold=False, anchor="ls"):
    d.text(xy, s, font=font(size, bold), fill=color, anchor=anchor)


@lru_cache(maxsize=None)
def base(command, exit_code, stats, bar_note, top_n):
    """Static layer: ground, panels and every label that never moves."""
    big = Image.new("RGB", (W * 2, H * 2), GROUND)
    bd = ImageDraw.Draw(big)
    for box in (HEADER_BOX, LEFT_BOX, RIGHT_BOX):
        bd.rounded_rectangle([c * 2 for c in box], radius=16, fill=PANEL, outline=BORDER, width=2)
    pill_w = round(font(12).getlength(f"exit {exit_code}")) + 18
    pill_x = 34 + round(font(13).getlength("$ " + command)) + 16
    bd.rounded_rectangle([pill_x * 2, 60 * 2, (pill_x + pill_w) * 2, 78 * 2], radius=18,
                         outline=BLUE, width=2)
    for x in (835, 925):
        bd.line([(x * 2, 30 * 2), (x * 2, 76 * 2)], fill=BORDER, width=2)
    img = big.resize((W, H), Image.LANCZOS)

    d = ImageDraw.Draw(img)
    text(d, (34, 46), "spacemap", 24, AMBER, bold=True)
    text(d, (34, 74), "$", 13, BLUE, bold=True)
    text(d, (50, 74), command, 13, BLUE)
    text(d, (pill_x + 9, 74), f"exit {exit_code}", 12, BLUE)
    for x, (value, label) in zip((690, 855, 940), stats):
        text(d, (x, 56), value, 26, AMBER, bold=True)
        text(d, (x, 76), label, 11, MUTED)
    text(d, (34, 134), "Allocated size by folder", 12, MUTED)
    text(d, (639, 134), bar_note, 11, MUTED, anchor="rs")
    text(d, (690, 134), "Largest files", 12, MUTED)
    text(d, (1008, 134), f"top {top_n}", 11, MUTED, anchor="rs")
    return img


def frame(t, command, exit_code, head, tree, files, captured):
    total = head["total"]
    stats = ((total, "total size"), (head["files"], "files"), (head["unreadable"], "unreadable"))
    img = base(command, exit_code, stats, f"bar width = share of {total}", len(files)).copy()
    d = ImageDraw.Draw(img)
    text(d, (34, 644), f"Recorded real output, captured {captured}. Live results can change.",
         11, MUTED)
    text(d, (1006, 644), "rendered from scripts/demo_transcript.json", 11, MUTED, anchor="rs")

    # Left: nested allocation bars, widths from the recorded sizes.
    indent, track_w = 18, 605 - 3 * 18
    root_bytes = tree[0]["bytes"]
    for i, row in enumerate(tree):
        start = 0.5 + 0.5 * i
        a_label = lin(t, start, 0.25)
        if a_label == 0:
            continue
        a_value = lin(t, start + 0.3, 0.3)
        x = 34 + row["depth"] * indent
        top = 152 + 80 * i
        text(d, (x, top + 16), row["label"], 13, mix(PANEL, TEXT, a_label))
        if a_value > 0:
            text(d, (639, top + 16), row["pct"], 12, mix(PANEL, MUTED, a_value), anchor="rs")
            text(d, (577, top + 16), row["size"], 13, mix(PANEL, AMBER, a_value), bold=True,
                 anchor="rs")
        d.rectangle([x, top + 24, x + track_w, top + 44], fill=mix(PANEL, TRACK, a_label))
        fill_w = round(ease(lin(t, start, 0.9)) * row["bytes"] / root_bytes * track_w)
        if fill_w > 0:
            d.rectangle([x, top + 24, x + fill_w - 1, top + 44], fill=AMBER)

    # Right: ranked largest files, bars relative to the biggest.
    biggest = files[0]["bytes"]
    for j, f in enumerate(files):
        start = 4.2 + 0.4 * j
        a = lin(t, start, 0.35)
        if a == 0:
            continue
        top = 152 + 90 * j + round((1 - ease(a)) * 8)
        text(d, (690, top + 16), f["size"], 15, mix(PANEL, AMBER, a), bold=True)
        text(d, (1008, top + 16), f"#{j + 1}", 12, mix(PANEL, MUTED, a), anchor="rs")
        d.rectangle([690, top + 24, 1007, top + 29], fill=mix(PANEL, TRACK, a))
        fill_w = round(ease(lin(t, start + 0.1, 0.5)) * f["bytes"] / biggest * 318)
        if fill_w > 0:
            d.rectangle([690, top + 24, 690 + fill_w - 1, top + 29], fill=AMBER)
        text(d, (690, top + 46), f["dir"], 11, mix(PANEL, MUTED, a))
        text(d, (690, top + 64), f["name"], 12, mix(PANEL, TEXT, a))
    return img


# ---------------------------------------------------------------- encoding

def build(data):
    """Return the GIF as bytes. Pure function of the transcript, Pillow and the font."""
    head, tree, files = parse(data["stdout"])
    args = (data["command"], data["exit_code"], head, tree, files, data["captured_at"])
    count = round(T_END * 1000 / STEP_MS) + 1
    frames = [frame(i * STEP_MS / 1000, *args) for i in range(count)]

    samples = [frames[i] for i in range(0, count, 14)] + [frames[-1]]
    mosaic = Image.new("RGB", (W, H * len(samples)))
    for k, im in enumerate(samples):
        mosaic.paste(im, (0, H * k))
    pal = mosaic.quantize(256, Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
    out = [f.quantize(palette=pal, dither=Image.Dither.NONE) for f in frames]

    buf = io.BytesIO()
    out[0].save(buf, "GIF", save_all=True, append_images=out[1:], loop=0, optimize=False,
                duration=[STEP_MS] * (count - 1) + [HOLD_MS])
    return buf.getvalue()


# ---------------------------------------------------------------- checking

def fail(msg):
    print(f"FAIL {msg}")
    print("RESULT fail")
    sys.exit(1)


def write_poster():
    with Image.open(GIF) as gif:
        gif.seek(gif.n_frames - 1)
        gif.convert("RGB").save(POSTER, optimize=True)


def check_poster(expected):
    if not POSTER.exists():
        fail("docs/assets/demo-poster.png is missing; run without --check first")
    with Image.open(POSTER) as poster:
        if poster.convert("RGB").tobytes() != expected:
            fail("demo-poster.png differs from the GIF's final frame")


def check():
    try:
        data = load_transcript()
        head, tree, files = parse(data["stdout"])
    except (OSError, ValueError) as e:
        fail(f"transcript: {e}")
    if data["exit_code"] != 0 or data["stderr"] != "":
        fail("transcript must record a clean run (exit 0, empty stderr)")
    sha = data["provenance"].get("stdout_sha256")
    if sha != hashlib.sha256(data["stdout"].encode("utf-8")).hexdigest():
        fail("provenance.stdout_sha256 does not match stdout")
    print(f"ok transcript: {head['total']} in {head['files']} files, "
          f"{len(tree)} tree rows, {len(files)} files, exit 0")

    readme = README.read_text(encoding="utf-8")
    for needle, why in (
        ("docs/assets/demo.gif", "image link"),
        ("demo-poster.png", "reduced-motion poster"),
        ("<details>", "details block"),
        ("Text equivalent", "text equivalent summary"),
        (data["captured_at"], "capture date"),
        ("Live results can change", "live-results note"),
        (data["stdout"].strip("\n"), "verbatim stdout"),
    ):
        if needle not in readme:
            fail(f"README is missing {why}")
    if "demo-fixture" in readme:
        fail("README still refers to the old demo-fixture example")
    print("ok README: link, date, note and verbatim stdout present")

    if not GIF.exists():
        fail(f"{GIF} does not exist; run without --check first")
    raw = GIF.read_bytes()
    if len(raw) >= MAX_BYTES:
        fail(f"GIF is {len(raw)} bytes, limit is {MAX_BYTES}")
    seen, total, last = set(), 0, 0
    final_frame = None
    with Image.open(io.BytesIO(raw)) as im:
        if im.format != "GIF":
            fail("demo.gif is not a GIF")
        n = im.n_frames
        for i in range(n):
            im.seek(i)
            if im.size != (W, H):
                fail(f"frame {i} is {im.size}, expected {(W, H)}")
            rgb = im.convert("RGB")
            final_frame = rgb.tobytes()
            rgb.load()  # fully decodes the frame
            seen.add(hashlib.sha1(rgb.tobytes()).hexdigest())
            last = im.info.get("duration", 0)
            total += last
    if not 8000 <= total <= 10000:
        fail(f"duration {total} ms is outside 8000-10000 ms")
    if last < 2500:
        fail(f"final hold is {last} ms, need at least 2500 ms")
    if len(seen) < 20:
        fail(f"only {len(seen)} distinct frames; the animation barely moves")
    check_poster(final_frame)
    print(f"ok decode: {n} frames at {W}x{H}, {len(seen)} distinct, {total} ms, "
          f"final hold {last} ms, {len(raw)} bytes")

    if build(data) != raw:
        fail("regenerated GIF differs from docs/assets/demo.gif "
             "(a different Pillow or monospace font changes the bytes; "
             f"this run used Pillow {Image.__version__}); rerun without --check")
    print("ok determinism: regenerated GIF is byte-identical")
    print("RESULT pass")


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--check", action="store_true", help="verify instead of writing")
    if p.parse_args().check:
        check()
        return
    try:
        raw = build(load_transcript())
    except (OSError, ValueError) as e:
        sys.exit(f"render failed: {e}")
    GIF.parent.mkdir(parents=True, exist_ok=True)
    GIF.write_bytes(raw)
    write_poster()
    print(f"wrote {GIF.relative_to(ROOT)} ({len(raw)} bytes)")


if __name__ == "__main__":
    main()
