#!/usr/bin/env python3
"""Render and verify the README's real spacemap workflow demo.

    python3 scripts/render_demo.py
    python3 scripts/render_demo.py --check
    python3 scripts/render_demo.py --selftest

Recapture the real binary output and rebuild the deterministic GIF:

    python3 scripts/render_demo.py --capture

Requires Pillow and DejaVu Sans Mono. Set SPACEMAP_DEMO_FONT to use another
monospace font. Capture uses target/release/spacemap and a temporary fixture.
"""

import argparse
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from PIL import Image, ImageDraw, ImageFont, ImageSequence

ROOT = Path(__file__).resolve().parents[1]
TRANSCRIPT = ROOT / "scripts" / "demo_transcript.json"
GIF = ROOT / "docs" / "assets" / "demo.gif"
COMMAND = "spacemap -d 3 -w 4 -n 5 ./demo-fixture"
FIXTURE_FILES = (
    ("notes.txt", 4096),
    ("assets/logo.bin", 49152),
    ("assets/icons/icon.bin", 12288),
    ("docs/report.bin", 32768),
    ("media/movie.bin", 196608),
    ("media/audio/song.bin", 65536),
)

WIDTH, HEIGHT = 960, 500
BAR, PAD, LINE = 34, 20, 24
FONT = ImageFont.truetype(os.environ.get("SPACEMAP_DEMO_FONT", "DejaVuSansMono.ttf"), 16)
SMALL = ImageFont.truetype(os.environ.get("SPACEMAP_DEMO_FONT", "DejaVuSansMono.ttf"), 13)
BG, CHROME, FG, MUTED, GREEN = (13, 17, 23), (22, 27, 34), (201, 209, 217), (125, 133, 144), (63, 185, 80)
PALETTE = Image.new("P", (1, 1))
PALETTE.putpalette([component for color in (BG, CHROME, FG, MUTED, GREEN) for component in color] + [0] * (768 - 15))
FINAL_HOLD_MS = 2600


def load_transcript():
    data = json.loads(TRANSCRIPT.read_text(encoding="utf-8"))
    files = data["fixture"]["files"]
    sizes = [item["bytes"] for item in files]
    if len(files) != 6 or len(set(sizes)) != 6:
        raise ValueError("the demo fixture must contain six distinct file sizes")
    if data["command"] != COMMAND:
        raise ValueError("transcript command does not match the capture command")
    output = data["output"]
    if not output.startswith("\n== ./demo-fixture ") or "\nBiggest files:\n" not in output:
        raise ValueError("transcript is missing the real tree or largest-file report")
    largest = sorted(FIXTURE_FILES, key=lambda item: item[1], reverse=True)[:5]
    for path, _ in largest:
        if Path(path).name not in output:
            raise ValueError(f"transcript is missing largest fixture file {path}")
    return data


def sanitize_output(output, temporary_parent):
    output = output.replace(str(temporary_parent), ".")
    return re.sub(r"(in \d+ files, )\d+\.\d+(s,)", r"\g<1>0.0\g<2>", output)


def make_frames(data):
    command = data["command"]
    lines = [("$ ", "", FG)]
    frames, durations = [], []

    def snap(duration, cursor=False):
        image = Image.new("RGB", (WIDTH, HEIGHT), BG)
        draw = ImageDraw.Draw(image)
        draw.rectangle((0, 0, WIDTH, BAR), fill=CHROME)
        draw.text((PAD, BAR / 2), "spacemap / real allocated-size scan", font=SMALL, fill=MUTED, anchor="lm")
        draw.text((WIDTH - PAD, BAR / 2), "6-file fixture", font=SMALL, fill=MUTED, anchor="rm")
        visible = lines[-((HEIGHT - BAR - 2 * PAD) // LINE):]
        for row, (prompt, text, color) in enumerate(visible):
            y = BAR + PAD + row * LINE
            if prompt:
                draw.text((PAD, y), prompt, font=FONT, fill=GREEN)
                x = PAD + FONT.getlength(prompt)
            else:
                x = PAD
            draw.text((x, y), text, font=FONT, fill=color)
        if cursor and visible:
            prompt, text, _ = visible[-1]
            x = PAD + FONT.getlength(prompt + text) + 2
            y = BAR + PAD + (len(visible) - 1) * LINE
            draw.rectangle((x, y + 2, x + FONT.getlength("M") - 1, y + 19), fill=FG)
        frames.append(image.quantize(palette=PALETTE, dither=Image.Dither.NONE))
        durations.append(duration)

    snap(350, cursor=True)
    typed = ""
    for end in range(2, len(command) + 1, 2):
        typed = command[:end]
        lines[-1] = ("$ ", typed, FG)
        snap(45, cursor=True)
    if len(typed) != len(command):
        lines[-1] = ("$ ", command, FG)
        snap(45, cursor=True)
    snap(250, cursor=True)

    for text in data["output"].splitlines():
        color = GREEN if text == "Biggest files:" else FG
        lines.append(("", text, color))
        if not text:
            duration = 60
        elif text.startswith("== "):
            duration = 160
        elif text == "Biggest files:":
            duration = 180
        elif "KiB" in text:
            duration = 120
        else:
            duration = 100
        snap(duration)
    snap(FINAL_HOLD_MS)
    return frames, durations


def render_gif(data):
    frames, durations = make_frames(data)
    buffer = io.BytesIO()
    frames[0].save(
        buffer,
        format="GIF",
        save_all=True,
        append_images=frames[1:],
        duration=durations,
        loop=0,
        optimize=True,
        disposal=1,
    )
    return buffer.getvalue()


def inspect_gif(source):
    with Image.open(source) as image:
        width, height = image.size
        durations = []
        pixels = []
        for frame in ImageSequence.Iterator(image):
            frame.load()
            durations.append(frame.info.get("duration", 0))
            pixels.append(frame.convert("RGB").tobytes())
        return width, height, durations, pixels


def check_gif(path):
    width, height, durations, _ = inspect_gif(path)
    size = path.stat().st_size
    total = sum(durations)
    final_hold = durations[-1]
    if not 800 <= width <= 1000:
        raise ValueError(f"GIF width must be 800-1000 px, got {width}")
    if not 5000 <= total <= 15000:
        raise ValueError(f"GIF duration must be 5-15 seconds, got {total / 1000:.2f}s")
    if size >= 2 * 1024 * 1024:
        raise ValueError(f"GIF must be under 2 MiB, got {size} bytes")
    if not 2000 <= final_hold <= 3000:
        raise ValueError(f"final result hold must be 2-3 seconds, got {final_hold / 1000:.2f}s")
    return width, height, len(durations), total, final_hold, size


def capture():
    binary = ROOT / "target" / "release" / "spacemap"
    if not binary.is_file():
        raise SystemExit("target/release/spacemap is missing; build the release binary first")
    with tempfile.TemporaryDirectory(prefix="spacemap-demo-") as temporary:
        parent = Path(temporary)
        fixture = parent / "demo-fixture"
        fixture.mkdir()
        for index, (name, size) in enumerate(FIXTURE_FILES, start=1):
            path = fixture / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(bytes([index]) * size)
        env = os.environ.copy()
        env["PATH"] = str(binary.parent) + os.pathsep + env.get("PATH", "")
        result = subprocess.run(
            COMMAND,
            shell=True,
            cwd=parent,
            env=env,
            text=True,
            capture_output=True,
            timeout=10,
            check=True,
        )
        output = sanitize_output(result.stdout, parent)
    data = {
        "capture_command": "python3 scripts/render_demo.py --capture",
        "render_command": "python3 scripts/render_demo.py",
        "binary": "target/release/spacemap",
        "fixture": {
            "root": "./demo-fixture",
            "action": "Create six nonempty regular files with distinct byte sizes in a temporary parent directory, then scan the fixture root.",
            "files": [{"path": name, "bytes": size} for name, size in FIXTURE_FILES],
        },
        "command": COMMAND,
        "output": output,
        "sanitization": [
            "The scan runs from a temporary parent directory and prints only ./demo-fixture and fixture-relative paths.",
            "No host paths, usernames, tokens, or unrelated process output are stored.",
        ],
    }
    TRANSCRIPT.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    GIF.parent.mkdir(parents=True, exist_ok=True)
    GIF.write_bytes(render_gif(data))


def selftest():
    data = load_transcript()
    parent = str(ROOT / "not-recorded")
    dirty = f"== {parent}/demo-fixture  1.0 KiB in 1 files, 0.003s, 0 unreadable =="
    assert sanitize_output(dirty, parent) == "== ./demo-fixture  1.0 KiB in 1 files, 0.0s, 0 unreadable =="
    frames, durations = make_frames(data)
    assert frames[-1].tobytes() == frames[-2].tobytes()
    assert durations[-1] == FINAL_HOLD_MS
    _, _, decoded_durations, _ = inspect_gif(io.BytesIO(render_gif(data)))
    assert 2000 <= decoded_durations[-1] <= 3000
    assert 5000 <= sum(decoded_durations) <= 15000
    print("selftest: ok (fixture sizes, path sanitization, final hold, full GIF decode)")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--capture", action="store_true", help="recapture real binary output and rebuild the GIF")
    action.add_argument("--check", action="store_true", help="fully decode and verify the committed GIF")
    action.add_argument("--selftest", action="store_true", help="run plain renderer assertions")
    args = parser.parse_args()
    if args.selftest:
        selftest()
        return
    if args.capture:
        capture()
        data = load_transcript()
    else:
        data = load_transcript()
        if not args.check:
            GIF.parent.mkdir(parents=True, exist_ok=True)
            GIF.write_bytes(render_gif(data))
    if args.check:
        width, height, count, total, hold, size = check_gif(GIF)
        if GIF.read_bytes() != render_gif(data):
            raise ValueError("GIF does not match the deterministic transcript render")
        print("check: ok (full decode and deterministic renderer match)")
        print(f"gif: {width}x{height}, {count} frames, {total / 1000:.2f}s, {size / 1024:.1f} KiB")
        print(f"final hold: {hold / 1000:.2f}s")
    else:
        width, height, count, total, hold, size = check_gif(GIF)
        action = "captured with the real release binary" if args.capture else "rendered from the transcript"
        print(f"demo: {len(FIXTURE_FILES)} files, {action}")
        print(f"gif: {width}x{height}, {count} frames, {total / 1000:.2f}s, {size / 1024:.1f} KiB; final hold {hold / 1000:.2f}s")


if __name__ == "__main__":
    main()
