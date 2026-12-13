#!/usr/bin/env python3
"""Boot-timeline harness (M08): screendump cadence + serial anchors -> black-gap gate.

Boots a BulbaOS ISO in QEMU (UEFI insertion point: bulba-boot is BOOTX64 on
build/bulbaos-uefi.iso, the zero-black critical chain) and captures frames
from launch: 100 ms scheduled cadence until the first non-pure-black frame,
then 250 ms (r17 refinement). Frames are monitor `screendump` PPMs over a
unix socket (bench.py pattern) on the uefi-install.py display config
(-vga virtio -display egl-headless,gl=on), which is proven on this host to
capture firmware and loader GOP frames (VNC framebuffer updates time out on
this QEMU build; vncdotool is not installed). QEMU writes PPM regardless of
the requested extension.

Serial anchors (firmware boot line, GRUB entry, kernel banner, graphical
target, login, shell prompt) are stamped on the same monotonic clock as
frames when their bytes are first pumped from the serial socket, so the
timeline table correlates both clocks by wall-time offset from launch.

Per-frame classification (stated heuristics, deliberately simple):
- pure_black: fraction of exact (0,0,0) pixels >= 0.999 (full-res histogram).
- logo-like: not pure_black and unique colours in a 96x60 downscale >= 100.
- text-suspect: not pure_black, 2 <= unique colours (96x60) <= 99 and
  black fraction >= 0.80 (sparse glyphs on a dark background).

First-logo anchoring: the first-logo search starts at/after the first
loader-chain serial anchor present, preferring grub_entry, then
firmware_starting, then firmware_loading (on the UEFI ISO the bulba-boot
logo follows firmware_starting; on the GRUB ISO the TianoCore firmware
frame precedes grub_entry and must not be labelled first_logo). Logo-like
frames before that anchor are reported separately as pre_loader_logo_like
(count / first-t). If no loader anchor ever appears, first_logo is
labelled unanchored (source=logo_like_unanchored). The gap/text anchor is
the anchored first logo-like frame, else the first anchored non-black
frame, else (no anchor) the first non-black frame.

Black-gap verdict algebra (cadence uncertainty is a band, not a point):
for a black run between non-black samples the true black duration lies in
(last_black - first_black, next_nonblack - prev_nonblack): the observed
black span is the lower bound, the inter-nonblack interval the upper
bound. For an open-ended run reaching capture end the eventual gap must
exceed last_black - prev_nonblack (lower-bound interval), so its upper
bound is unbounded and it can never PASS. Verdict: FAIL only if the lower
bound exceeds the gate, PASS only if the upper bound is <= the gate, else
INCONCLUSIVE (distinct from PASS/FAIL). Any FAIL run fails the verdict;
verdicts combine over all runs after the anchor. Gate: 0.5 s (QEMU) /
1.0 s (HW reference).

Text-after-logo detector: a post-anchor non-black frame counts as
text-suspect when (a) it matches the text band above (including
unique96 81-99, black>=0.80, which the old <=80 band missed), or (b) it is
logo_like with a coarse signature differing from the first-logo frame.
Signature = sha256 prefix of a 16x10 downscale quantized in 32-level
channel steps (stored frames without a signature fall back to a
(width,height,unique96,black_fraction) bucket). An identical held logo
repeats the same signature and never counts; an animated/changed splash
(e.g. Plymouth gradient frames replacing the logo) does count. This is a
changed-frame/text-band suspect detector, not OCR: it cannot prove a
changed logo_like frame contains no text, and animation counts as suspect
(fail-safe direction).

Progress series (M06 splash): a root shell prompt anchor (~# ) is the only
safe point to write to the serial console, so from the first such anchor the
harness sends a read-only sampler (`printf 'P%s\n' "$(cat
/run/bulba/splash-progress ...)"`) once per screendump cadence. P-line
payloads are stamped on the monotonic clock at arrival; the per-frame series
holds the last valid stage, never regresses, and ignores missing/garbage
readings (same clamp as the renderer). report.json carries the series
(t_s, progress, black_fraction), the raw samples, stage first-reach markers,
a 40-column ASCII plot and its markdown table; the plot is printed too. No
shell prompt (e.g. the current UEFI ISO) means no samples: every frame is a
None gap ('-'), not a fabricated stage. `--replot report.json` renders the
plot without booting; `--selftest` runs the synthetic fixtures.

Exit status: 0 when the harness measured successfully (FAIL and
INCONCLUSIVE verdicts on the current ISO are honest measurements, not
harness failures); 2 only on harness failure (no ISO, zero frames, or
QEMU exiting before any desktop anchor). On that guest-exit path
report.json is still written from the captured frames first, with
verdict=GUEST_EXITED and the measured verdict preserved separately.
"""
import argparse
import hashlib
import json
import math
import re
import select
import shutil
import socket
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from bench import connect  # noqa: E402  (same socket helper as uefi-install.py)

QEMU = "qemu-system-x86_64"
OVMF_CODE = Path("/usr/share/edk2/x64/OVMF_CODE.4m.fd")
OVMF_VARS = Path("/usr/share/edk2/x64/OVMF_VARS.4m.fd")
GATE_QEMU_S = 0.5
GATE_HW_S = 1.0
PURE_BLACK_MIN = 0.999
LOGO_UNIQ_MIN = 100
TEXT_UNIQ_MAX = 99
# Loader-chain anchors in preference order for first-logo anchoring.
LOADER_ANCHOR_PREFERENCE = ("grub_entry", "firmware_starting", "firmware_loading")
TEXT_BLACK_MIN = 0.80

# M06 splash progress: bulba-session writes integer stages 10/30/60/90/100
# to /run/bulba/splash-progress; the sampler below reads it back over the
# serial shell once one is up (never earlier: typed bytes would hit GRUB or
# the kernel console).
SPLASH_PROGRESS_PATH = "/run/bulba/splash-progress"
PROGRESS_CMD = (
    f"printf 'P%s\\n' \"$(cat {SPLASH_PROGRESS_PATH} 2>/dev/null)\"\n"
).encode()
PROGRESS_LINE = re.compile(rb"P(.*?)\r?")
# Terminal decoration the sampled shell interleaves with the P output
# (OSC 3008 prompts end with ST right before the command output on the
# same line: b"...cwd=/root\x1b\\P\r").
ANSI_ESCAPE = re.compile(
    rb"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)"  # OSC ... BEL/ST
    rb"|\x1b\[[0-?]*[ -/]*[@-~]"            # CSI
    rb"|\x1b[@-Z\\-_]"                     # other two-byte escapes
)
STAGES = (10, 30, 60, 90, 100)
PLOT_WIDTH = 40

# Serial anchor patterns, first match wins, stamped at pump time.
ANCHORS = [
    ("firmware_loading", b"loading Boot"),
    ("firmware_starting", b"starting Boot"),
    ("grub_entry", b"Booting `BulbaOS"),
    ("kernel_start", b"Linux version"),
    ("systemd_graphical", b"Reached target graphical.target"),
    ("systemd_graphical_any", b"graphical.target"),
    ("getty_login", b"login:"),
    ("shell_prompt", b"~# "),
    ("session_socket_hint", b"bulba-session"),
]
DESKTOP_ANCHORS = ("shell_prompt", "getty_login")


def sha256_of(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(8 * 1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def _frame_signature(rgb):
    import hashlib as _hashlib

    thumb = rgb.resize((16, 10))
    raw = bytes(v // 32 for v in thumb.tobytes())
    return _hashlib.sha256(raw).hexdigest()[:16]


def _analyze_ppm_full(path):
    from PIL import Image

    with Image.open(path) as im:
        im.load()
        width, height = im.size
        rgb = im.convert("RGB")
    total = width * height
    # Exact pure-black (0,0,0) pixel fraction: per-band zero mask combined
    # with min (darker), counted via histogram. (Summing per-channel zero
    # counts from one histogram would give a value in [0, 3], not a fraction.)
    from PIL import ImageChops

    zero = lambda v: 255 if v == 0 else 0  # noqa: E731
    r, g, b = rgb.split()
    mask = ImageChops.darker(
        ImageChops.darker(r.point(zero), g.point(zero)), b.point(zero)
    )
    black_frac = mask.histogram()[255] / total if total else 1.0
    small = rgb.resize((96, 60))
    colors = small.getcolors(96 * 60)
    uniq = len(colors) if colors is not None else 96 * 60
    return width, height, black_frac, uniq, _frame_signature(rgb)


def analyze_ppm(path):
    width, height, black_frac, uniq, _sig = _analyze_ppm_full(path)
    return width, height, black_frac, uniq


def classify(black_frac, uniq):
    if black_frac >= PURE_BLACK_MIN:
        return "pure_black"
    if uniq >= LOGO_UNIQ_MIN:
        return "logo_like"
    if 2 <= uniq <= TEXT_UNIQ_MAX and black_frac >= TEXT_BLACK_MIN:
        return "text_suspect"
    return "other_nonblack"


def parse_progress(raw):
    """Stage value from splash-progress content, or None.

    Mirrors the renderer (de/bulba-comp/src/splash.rs parse_progress): trim,
    finite float, clamp 0..100. A missing file (empty) or garbage is None;
    the series then holds the last valid value.
    """
    if raw is None:
        return None
    try:
        value = float(raw.strip())
    except ValueError:
        return None
    if not math.isfinite(value):
        return None
    value = min(max(value, 0.0), 100.0)
    return int(value) if value.is_integer() else round(value, 1)


def strip_ansi(data):
    """Remove terminal escape sequences from a serial line."""
    return ANSI_ESCAPE.sub(b"", data)


def scan_progress_lines(buf, start):
    """Consume complete serial lines from offset `start`.

    Returns (new_start, raws): raws are the payloads of P<...> lines (the
    shell sampler prints P<stage>; the echoed command line starts with
    printf, not P) after terminal escapes are stripped. A partial trailing
    line is left for the next pump.
    """
    raws = []
    while True:
        nl = buf.find(b"\n", start)
        if nl < 0:
            return start, raws
        line = strip_ansi(bytes(buf[start:nl]))
        start = nl + 1
        match = PROGRESS_LINE.fullmatch(line)
        if match:
            raws.append(match.group(1).decode("ascii", "replace"))


def build_series(frames, samples):
    """Per-frame (t_s, progress, black_fraction) with a monotonic hold.

    `samples` are serial readings [{"t_s", "raw", "value"}] in arrival
    order. Each frame gets the last valid stage at or before its timestamp;
    a lower reading never regresses the series and no reading yet is None
    (a gap, plotted as '-').
    """
    series = []
    last = None
    i = 0
    for frame in frames:
        while i < len(samples) and samples[i]["t_s"] <= frame["t_s"]:
            value = samples[i].get("value")
            if value is None:
                value = parse_progress(samples[i].get("raw"))
            if value is not None and (last is None or value > last):
                last = value
            i += 1
        series.append(
            {
                "t_s": frame["t_s"],
                "progress": last,
                "black_fraction": frame["black_fraction"],
            }
        )
    return series


def stage_markers(series):
    """First t_s at which each contract stage is reached (None if never)."""
    markers = {str(stage): None for stage in STAGES}
    for entry in series:
        progress = entry["progress"]
        if progress is None:
            continue
        for stage in STAGES:
            if markers[str(stage)] is None and progress >= stage:
                markers[str(stage)] = entry["t_s"]
    return markers


def series_buckets(series, width=PLOT_WIDTH):
    """Max progress per time bucket; None when the bucket has no reading."""
    if not series:
        return []
    t0, t1 = series[0]["t_s"], series[-1]["t_s"]
    span = t1 - t0
    buckets = [None] * width
    for entry in series:
        bucket = 0 if span <= 0 else min(
            int((entry["t_s"] - t0) / span * width), width - 1
        )
        progress = entry["progress"]
        if progress is not None and (
            buckets[bucket] is None or progress > buckets[bucket]
        ):
            buckets[bucket] = progress
    return buckets


def render_progress_plot(series, width=PLOT_WIDTH):
    """ASCII progress-vs-time plot (bar rows at the contract stage levels)."""
    if not series:
        return ["no series"]
    buckets = series_buckets(series, width)
    markers = stage_markers(series)
    readings = sum(1 for entry in series if entry["progress"] is not None)
    lines = [
        "progress-vs-time: "
        f"{readings}/{len(series)} frames with a reading, "
        f"t={series[0]['t_s']:.2f}..{series[-1]['t_s']:.2f}s, '-' = no reading"
    ]
    for level in (100, 90, 60, 30, 10, 0):
        row = "".join(
            "-" if progress is None and level == 0
            else "#" if progress is not None and progress >= level
            else " "
            for progress in buckets
        )
        lines.append(f"{level:3d} |{row}")
    lines.append("    +" + "-" * width)
    left = f"{series[0]['t_s']:.1f}s"
    right = f"{series[-1]['t_s']:.1f}s"
    lines.append("     " + left + " " * max(1, width - len(left) - len(right)) + right)
    if any(value is not None for value in markers.values()):
        lines.append(
            "stages: "
            + " ".join(
                f"{stage}@{markers[str(stage)]:.2f}s"
                if markers[str(stage)] is not None
                else f"{stage}@-"
                for stage in STAGES
            )
        )
    return lines


def progress_markdown(series):
    """Markdown table of contiguous progress runs (report rendition)."""
    if not series:
        return "| t (s) | progress | frames |\n|---:|---:|---:|\n| - | no series | 0 |"
    runs = []
    for entry in series:
        progress = entry["progress"]
        if runs and runs[-1][2] == progress:
            runs[-1][1] = entry["t_s"]
            runs[-1][3] += 1
        else:
            runs.append([entry["t_s"], entry["t_s"], progress, 1])
    lines = ["| t (s) | progress | frames |", "|---:|---:|---:|"]
    for start, end, progress, count in runs:
        span = f"{start:.2f}" if start == end else f"{start:.2f}-{end:.2f}"
        lines.append(f"| {span} | {'-' if progress is None else progress} | {count} |")
    return "\n".join(lines)


def run_selftest():
    """Synthetic fixtures for the series/plot code (no QEMU, no ISO)."""
    passed = failed = 0

    def check(name, cond):
        nonlocal passed, failed
        if cond:
            passed += 1
        else:
            failed += 1
            print(f"selftest FAIL: {name}")

    def frames(times):
        return [
            {"index": i, "t_s": t, "black_fraction": 0.5}
            for i, t in enumerate(times)
        ]

    def samples(readings):
        return [
            {"t_s": t, "raw": raw, "value": parse_progress(raw)}
            for t, raw in readings
        ]

    check("parse stage", parse_progress("60") == 60)
    check("parse clamp", parse_progress("150") == 100)
    check("parse garbage", parse_progress("abc") is None)
    check("parse empty (missing file)", parse_progress("") is None)
    check("parse nan", parse_progress("nan") is None)

    series = build_series(
        frames([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
        samples([(0.5, "10"), (1.5, "30"), (2.5, "60"), (3.5, "90"), (4.5, "100")]),
    )
    check(
        "monotonic stages",
        [entry["progress"] for entry in series] == [10, 30, 60, 90, 100, 100],
    )
    check("black fraction carried", all(entry["black_fraction"] == 0.5 for entry in series))

    series = build_series(
        frames([1.0, 2.0, 3.0]),
        samples([(0.5, "60"), (1.5, "30"), (2.5, "10")]),
    )
    check("regression ignored", [entry["progress"] for entry in series] == [60, 60, 60])

    series = build_series(frames([1.0, 2.0, 3.0]), samples([(2.5, "30")]))
    check("missing gap", [entry["progress"] for entry in series] == [None, None, 30])
    gap_row = render_progress_plot(series, width=8)[6].split("|", 1)[1]
    check("gap plotted as -", gap_row == "-------#")

    series = build_series(
        frames([1.0, 2.0, 3.0, 4.0]),
        samples([(0.5, "60"), (1.5, "garbage"), (2.5, ""), (3.5, "nan")]),
    )
    check("garbage ignored", [entry["progress"] for entry in series] == [60, 60, 60, 60])

    check("no frames", render_progress_plot([]) == ["no series"])
    check("no frames markdown", "no series" in progress_markdown([]))

    # The real shell wraps its P output in OSC/CSI escapes on the same line.
    decorated = b"\x1b]3008;end=abc;exit=success\x1b\\P60\r\n"
    start, raws = scan_progress_lines(decorated, 0)
    check("ansi decorated sample", raws == ["60"] and start == len(decorated))
    start, raws = scan_progress_lines(b"partial P6", 0)
    check("partial line kept", raws == [] and start == 0)

    series = build_series(
        frames([1.0, 2.0, 3.0]),
        samples([(0.5, "10"), (1.5, "60"), (2.5, "100")]),
    )
    markers = stage_markers(series)
    check(
        "stage markers",
        markers == {"10": 1.0, "30": 2.0, "60": 2.0, "90": 3.0, "100": 3.0},
    )

    series = [
        {"t_s": i * 0.1, "progress": 100, "black_fraction": 0.0}
        for i in range(11)
    ]
    plot = render_progress_plot(series, width=10)
    rows = [line.split("|", 1)[1] for line in plot[1:7]]
    check("plot width", all(len(row) == 10 for row in rows))
    check("plot full bar", all(row == "#" * 10 for row in rows))

    markdown = progress_markdown(
        build_series(frames([1.0, 2.0]), samples([(0.5, "60")]))
    )
    check("markdown run", "| 1.00-2.00 | 60 | 2 |" in markdown)

    print(f"selftest: {passed} passed, {failed} failed")
    return 0 if failed == 0 else 1


class HarnessFailure(RuntimeError):
    pass


def start_qemu(run_dir, iso, vars_file):
    serial = run_dir / "serial.sock"
    serial_log = run_dir / "serial.log"
    monitor = run_dir / "monitor.sock"
    qemu_log = run_dir / "qemu.log"
    cmd = [
        QEMU,
        "-enable-kvm",
        "-machine", "pc",
        "-m", "2048",
        "-smp", "4",
        "-vga", "virtio",
        "-display", "egl-headless,gl=on",
        "-nic", "user,model=virtio-net-pci",
        "-no-reboot",
        "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={OVMF_CODE}",
        "-drive", f"if=pflash,unit=1,format=raw,file={vars_file}",
        "-cdrom", str(iso),
        "-boot", "once=d",
        "-serial", f"unix:{serial},server=on,wait=on,logfile={serial_log}",
        "-monitor", f"unix:{monitor},server=on,wait=off",
    ]
    log = qemu_log.open("wb")
    proc = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT)
    return proc, log, serial, monitor, serial_log, qemu_log


def connect_unix(path, timeout=30):
    sock = connect(str(path), timeout=timeout)
    sock.setblocking(False)
    return sock


def pump(sock, buf):
    try:
        chunk = sock.recv(65536)
    except (BlockingIOError, socket.timeout):
        return False
    except OSError:
        return False
    if chunk:
        buf.extend(chunk)
        return True
    return False


def ppm_expected_size(path):
    """Exact byte size of a complete QEMU PPM (P6 raster), or None if the
    header is not fully written yet."""
    try:
        with path.open("rb") as f:
            head = f.read(64)
    except OSError:
        return None
    m = re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\n", head)
    if not m:
        return None
    width, height = int(m.group(1)), int(m.group(2))
    return m.end() + width * height * 3


def screendump(monitor, ppm_path, deadline_s=5.0):
    ppm_path.unlink(missing_ok=True)
    monitor.sendall(f"screendump {ppm_path}\n".encode())
    start = time.monotonic()
    while time.monotonic() - start < deadline_s:
        # Drain monitor echo so its buffer never stalls the next command.
        try:
            while monitor.recv(65536):
                pass
        except (BlockingIOError, socket.timeout, OSError):
            pass
        expected = ppm_expected_size(ppm_path) if ppm_path.exists() else None
        if expected is not None and ppm_path.stat().st_size >= expected:
            return time.monotonic() - start
        time.sleep(0.005)
    raise HarnessFailure(f"screendump did not complete: {ppm_path}")


def measure(iso, run_dir, timeout_s, post_anchor_s):
    run_dir.mkdir(parents=True, exist_ok=True)
    frames_dir = run_dir / "frames"
    frames_dir.mkdir(exist_ok=True)
    vars_file = run_dir / "OVMF_VARS.fd"
    shutil.copy(OVMF_VARS, vars_file)
    proc = log = serial_sock = monitor_sock = None
    frames = []
    anchors = {}
    progress_samples = []
    progress_scan_from = 0
    guest_exited = False
    qemu_exit_code = None
    serial_buf = bytearray()
    anchor_search_from = 0
    started_wall = datetime.now(timezone.utc).isoformat()
    t0 = time.monotonic()
    try:
        proc, log, serial_path, monitor_path, serial_log, qemu_log = start_qemu(
            run_dir, iso, vars_file
        )
        serial_sock = connect_unix(serial_path)
        monitor_sock = connect_unix(monitor_path)
        cadence = 0.10
        next_shot = t0
        desktop_seen_at = None
        while True:
            now = time.monotonic()
            elapsed = now - t0
            if proc.poll() is not None:
                break
            if elapsed > timeout_s:
                break
            if desktop_seen_at is not None and now - desktop_seen_at >= post_anchor_s:
                break
            timeout = max(0.0, min(0.05, next_shot - now))
            if timeout == 0.0 and now < next_shot:
                timeout = 0.01
            readable, _, _ = select.select(
                [s for s in (serial_sock, monitor_sock) if s is not None], [], [], timeout
            )
            for sock in readable:
                if sock is serial_sock:
                    pump(serial_sock, serial_buf)
                else:
                    try:
                        monitor_sock.recv(65536)
                    except (BlockingIOError, socket.timeout, OSError):
                        pass
            # Stamp anchors at first observation in the pumped stream.
            for name, pat in ANCHORS:
                if name not in anchors:
                    idx = serial_buf.find(pat, anchor_search_from)
                    if idx >= 0:
                        anchors[name] = round(time.monotonic() - t0, 3)
                        if name in DESKTOP_ANCHORS and desktop_seen_at is None:
                            desktop_seen_at = time.monotonic()
            anchor_search_from = max(0, len(serial_buf) - 64)
            progress_scan_from, progress_raws = scan_progress_lines(
                serial_buf, progress_scan_from
            )
            for raw in progress_raws:
                progress_samples.append(
                    {
                        "t_s": round(time.monotonic() - t0, 3),
                        "raw": raw,
                        "value": parse_progress(raw),
                    }
                )
            now = time.monotonic()
            if now >= next_shot:
                shot_start = time.monotonic()
                idx = len(frames)
                ppm_path = frames_dir / f"f{idx:04d}.ppm"
                dump_dt = screendump(monitor_sock, ppm_path)
                capture_ts = time.monotonic() - t0
                width, height, black_frac, uniq, signature = _analyze_ppm_full(ppm_path)
                cls = classify(black_frac, uniq)
                frames.append(
                    {
                        "index": idx,
                        "t_s": round(capture_ts, 3),
                        "width": width,
                        "height": height,
                        "black_fraction": round(black_frac, 4),
                        "unique96": uniq,
                        "signature": signature,
                        "class": cls,
                        "screendump_s": round(dump_dt, 3),
                        "ppm": ppm_path.name,
                    }
                )
                if cls != "pure_black" and cadence < 0.25:
                    cadence = 0.25
                # Sample the splash stage only once a root shell prompt is
                # up: earlier, typed bytes would reach GRUB or the kernel
                # console instead of a shell. Non-blocking send, read-only
                # cat; P-lines are parsed on the next pump.
                if "shell_prompt" in anchors and serial_sock is not None:
                    try:
                        serial_sock.sendall(PROGRESS_CMD)
                    except OSError:
                        pass
                # Overhead-compensated schedule: cadence is between shot
                # starts, so screendump+analyze time does not inflate the
                # achieved interval (measured mean/max are reported).
                next_shot = shot_start + cadence
        rc = proc.poll() if proc is not None else None
        if rc is not None and not any(a in anchors for a in DESKTOP_ANCHORS):
            # Guest exited before any desktop anchor: do not discard the
            # captured frames. Return them flagged; main() writes
            # report.json (verdict=GUEST_EXITED) before exiting 2, so a
            # guest panic is distinguishable from harness death.
            guest_exited = True
            qemu_exit_code = rc
        if not frames and not guest_exited:
            raise HarnessFailure("zero frames captured (QEMU produced no screendump)")
    finally:
        for sock in (serial_sock, monitor_sock):
            if sock is not None:
                try:
                    sock.close()
                except OSError:
                    pass
        if proc is not None:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()
        if log is not None:
            log.close()
    return {
        "started_wall_utc": started_wall,
        "frames": frames,
        "progress_samples": progress_samples,
        "anchors_s": anchors,
        "ended_t_s": round(time.monotonic() - t0, 3),
        "serial_bytes": len(serial_buf),
        "guest_exited": guest_exited,
        "qemu_exit_code": qemu_exit_code,
    }


def summarize(result, gate=GATE_QEMU_S):
    frames = result["frames"]
    anchors = result.get("anchors_s") or result.get("anchors") or {}
    loader_name = loader_t = None
    for name in LOADER_ANCHOR_PREFERENCE:
        if name in anchors:
            loader_name, loader_t = name, anchors[name]
            break
    pre_logo = [
        f for f in frames
        if f["class"] == "logo_like" and loader_t is not None and f["t_s"] < loader_t
    ]
    pre_loader = {
        "count": len(pre_logo),
        "first_t_s": pre_logo[0]["t_s"] if pre_logo else None,
        "last_t_s": pre_logo[-1]["t_s"] if pre_logo else None,
    }

    def eligible(f):
        return loader_t is None or f["t_s"] >= loader_t

    first_nonblack = next((f for f in frames if f["class"] != "pure_black"), None)
    first_logo = next(
        (f for f in frames if f["class"] == "logo_like" and eligible(f)), None
    )
    eligible_nonblack = next(
        (f for f in frames if f["class"] != "pure_black" and eligible(f)), None
    )
    anchor_frame = first_logo or eligible_nonblack or first_nonblack
    if first_logo:
        first_logo_source = (
            f"logo_like_after_{loader_name}" if loader_name else "logo_like_unanchored"
        )
    elif anchor_frame is not None and anchor_frame is eligible_nonblack:
        first_logo_source = f"first_nonblack_after_{loader_name}"
    elif anchor_frame is not None:
        first_logo_source = (
            "first_nonblack_fallback_unanchored" if loader_name is None
            else "first_nonblack_fallback"
        )
    else:
        first_logo_source = None

    def sig(f):
        if f.get("signature"):
            return f["signature"]
        return (
            f.get("width"), f.get("height"),
            f.get("unique96"), round(f.get("black_fraction") or 0.0, 4),
        )

    def make_run(prev_t, first_t, last_t, next_t):
        span = round(last_t - first_t, 3)
        lower_interval = round(last_t - prev_t, 3)
        if next_t is None:
            true_lower, true_upper, gap = lower_interval, None, lower_interval
        else:
            true_lower = span
            true_upper = round(next_t - prev_t, 3)
            gap = true_upper
        return {
            "gap_s": round(gap, 3),
            "open_ended": next_t is None,
            "prev_nonblack_t": prev_t,
            "first_black_t": first_t,
            "last_black_t": last_t,
            "next_nonblack_t": next_t,
            "observed_black_span_s": span,
            "lower_bound_interval_s": lower_interval,
            "true_gap_lower_s": true_lower,
            "true_gap_upper_s": true_upper,
        }

    runs = []
    if anchor_frame is not None:
        prev_nonblack_t = anchor_frame["t_s"]
        run_first = run_last = None
        for f in frames[anchor_frame["index"] + 1:]:
            if f["class"] == "pure_black":
                if run_first is None:
                    run_first = f["t_s"]
                run_last = f["t_s"]
            else:
                if run_first is not None:
                    runs.append(make_run(prev_nonblack_t, run_first, run_last, f["t_s"]))
                    run_first = run_last = None
                prev_nonblack_t = f["t_s"]
        if run_first is not None:
            runs.append(make_run(prev_nonblack_t, run_first, run_last, None))
    elif frames:
        # No non-black frame ever: whole capture is one open-ended run
        # (prev is the first frame time, as before, disclosed by the band:
        # observed span == lower-bound interval here).
        runs.append(make_run(frames[0]["t_s"], frames[0]["t_s"], frames[-1]["t_s"], None))

    zero_run = {
        "gap_s": 0.0, "open_ended": False, "prev_nonblack_t": None,
        "first_black_t": None, "last_black_t": None, "next_nonblack_t": None,
        "observed_black_span_s": 0.0, "lower_bound_interval_s": 0.0,
        "true_gap_lower_s": 0.0, "true_gap_upper_s": 0.0,
    }
    worst = max(runs, key=lambda r: r["gap_s"]) if runs else zero_run

    def run_verdict(r):
        if r["true_gap_lower_s"] > gate:
            return "FAIL"
        if r["true_gap_upper_s"] is not None and r["true_gap_upper_s"] <= gate:
            return "PASS"
        return "INCONCLUSIVE"

    if not frames:
        measured_verdict = "INCONCLUSIVE"
    elif any(run_verdict(r) == "FAIL" for r in runs):
        measured_verdict = "FAIL"
    elif any(run_verdict(r) == "INCONCLUSIVE" for r in runs):
        measured_verdict = "INCONCLUSIVE"
    else:
        measured_verdict = "PASS"

    guest_exited = bool(result.get("guest_exited"))
    verdict_note = None
    if guest_exited:
        verdict = "GUEST_EXITED"
        verdict_note = (
            f"guest-exited: QEMU exited rc={result.get('qemu_exit_code')} before "
            f"any desktop anchor; measured verdict from captured frames: "
            f"{measured_verdict}"
        )
    else:
        verdict = measured_verdict

    text_indices = []
    if anchor_frame is not None:
        anchor_sig = sig(anchor_frame)
        for f in frames:
            if f["index"] <= anchor_frame["index"] or f["class"] == "pure_black":
                continue
            if sig(f) == anchor_sig:
                continue
            uniq = f.get("unique96")
            black = f.get("black_fraction") or 0.0
            text_band = (
                uniq is not None and 2 <= uniq <= TEXT_UNIQ_MAX
                and black >= TEXT_BLACK_MIN
            )
            if f["class"] == "text_suspect" or text_band or f["class"] == "logo_like":
                text_indices.append(f["index"])

    intervals = [round(b["t_s"] - a["t_s"], 3) for a, b in zip(frames, frames[1:])]
    return {
        "frame_count": len(frames),
        "first_frame_t_s": frames[0]["t_s"] if frames else None,
        "first_nonblack_t_s": first_nonblack["t_s"] if first_nonblack else None,
        "first_logo_t_s": first_logo["t_s"] if first_logo else None,
        "first_logo_source": first_logo_source,
        "first_logo_anchored": bool(first_logo and loader_name),
        "loader_anchor_name": loader_name,
        "loader_anchor_t_s": loader_t,
        "pre_loader_logo_like": pre_loader,
        "worst_black_gap_s": worst["gap_s"],
        "worst_black_gap_open_ended": worst["open_ended"],
        "worst_black_gap_detail": worst,
        "worst_observed_black_span_s": worst["observed_black_span_s"],
        "worst_lower_bound_interval_s": worst["lower_bound_interval_s"],
        "worst_true_gap_lower_s": worst["true_gap_lower_s"],
        "worst_true_gap_upper_s": worst["true_gap_upper_s"],
        "black_runs": runs,
        "text_frames_after_first_logo": len(text_indices),
        "text_suspect_frames_after_first_logo": len(text_indices),
        "text_suspect_frame_indices": text_indices,
        "cadence_intervals_s": {
            "mean": round(sum(intervals) / len(intervals), 3) if intervals else None,
            "max": max(intervals) if intervals else None,
            "count": len(intervals),
        },
        "gate_qemu_s": GATE_QEMU_S,
        "gate_hw_s": GATE_HW_S,
        "verdict_gate_s": gate,
        "verdict": verdict,
        "measured_verdict": measured_verdict,
        "verdict_note": verdict_note,
    }



def save_samples(run_dir, result, summary, keep_frames):
    frames = result["frames"]
    wanted = set()
    def add(frame):
        if frame is not None:
            wanted.add(frame["index"])
    add(frames[0] if frames else None)
    add(next((f for f in frames if f["class"] != "pure_black"), None))
    loader_t = summary.get("loader_anchor_t_s")
    add(next((f for f in frames if f["class"] == "logo_like"
              and (loader_t is None or f["t_s"] >= loader_t)), None))
    pre = summary.get("pre_loader_logo_like") or {}
    if pre.get("count"):
        add(next((f for f in frames if f["class"] == "logo_like"
                  and f["t_s"] == pre.get("first_t_s")), None))
    add(next((f for f in frames if f["class"] == "text_suspect"), None))
    text_idx = summary.get("text_suspect_frame_indices") or []
    if text_idx and frames:
        add(frames[text_idx[0]] if text_idx[0] < len(frames) else None)
    detail = summary["worst_black_gap_detail"]
    for t_key in ("prev_nonblack_t", "first_black_t", "last_black_t", "next_nonblack_t"):
        t_val = detail.get(t_key)
        if t_val is not None:
            add(min(frames, key=lambda f: abs(f["t_s"] - t_val)) if frames else None)
    add(frames[-1] if frames else None)
    samples_dir = run_dir / "samples"
    samples_dir.mkdir(exist_ok=True)
    from PIL import Image

    saved = []
    for idx in sorted(wanted):
        ppm = run_dir / "frames" / frames[idx]["ppm"]
        if ppm.exists():
            out = samples_dir / f"f{idx:04d}_t{frames[idx]['t_s']:.2f}s.png"
            with Image.open(ppm) as im:
                im.convert("RGB").save(out)
            saved.append(out.name)
    if not keep_frames:
        for f in frames:
            (run_dir / "frames" / f["ppm"]).unlink(missing_ok=True)
    result["samples"] = saved
    result["frames_kept"] = bool(keep_frames)


def print_report(iso, iso_sha, run_dir, result, summary):
    f = summary
    print(f"boot-timeline: iso={iso} sha256={iso_sha}")
    print(f"boot-timeline: artifacts={run_dir}")
    print(f"boot-timeline: mechanism=monitor screendump PPM (virtio + egl-headless,gl=on), cadence 100ms->first-nonblack then 250ms scheduled")
    print(f"frames={f['frame_count']} first_frame={f['first_frame_t_s']}s first_nonblack={f['first_nonblack_t_s']}s first_logo={f['first_logo_t_s']}s(source={f['first_logo_source']})")
    print(f"loader_anchor={f.get('loader_anchor_name')}@{f.get('loader_anchor_t_s')}s pre_loader_logo_like={json.dumps(f.get('pre_loader_logo_like'), sort_keys=True)}")
    print(f"anchors_s={json.dumps(result['anchors_s'], sort_keys=True)}")
    print(f"cadence mean={f['cadence_intervals_s']['mean']}s max={f['cadence_intervals_s']['max']}s intervals={f['cadence_intervals_s']['count']}")
    d = f['worst_black_gap_detail']
    print(f"worst_black_gap={f['worst_black_gap_s']}s open_ended={f['worst_black_gap_open_ended']} observed_black_span={f.get('worst_observed_black_span_s')}s (first_black={d.get('first_black_t')}s..last_black={d.get('last_black_t')}s) lower_bound_interval={f.get('worst_lower_bound_interval_s')}s (prev_nonblack={d.get('prev_nonblack_t')}s..last_black={d.get('last_black_t')}s) true_gap_band=({f.get('worst_true_gap_lower_s')}, {f.get('worst_true_gap_upper_s')}) detail={json.dumps(d, sort_keys=True)}")
    print(f"text_frames_after_first_logo={f['text_frames_after_first_logo']} text_suspect_frames_after_first_logo={f.get('text_suspect_frames_after_first_logo')} indices={f.get('text_suspect_frame_indices')}")
    gate = f.get("gate_applied_s", f.get("verdict_gate_s", GATE_QEMU_S))
    if f['verdict'] == "GUEST_EXITED":
        print(f"GATE: GUEST_EXITED ({f.get('verdict_note')}; HW gate {GATE_HW_S}s)")
    else:
        print(f"GATE: {f['verdict']} vs {gate}s QEMU (true_gap_band=({f.get('worst_true_gap_lower_s')}, {f.get('worst_true_gap_upper_s')}); HW gate {GATE_HW_S}s)")
    print("timeline (t_s black_frac uniq class):")
    for fr in result["frames"]:
        print(f"  f{fr['index']:04d} t={fr['t_s']:7.2f} {fr['width']}x{fr['height']} black={fr['black_fraction']:.4f} uniq96={fr['unique96']:5d} {fr['class']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--iso", type=Path, default=ROOT / "build/bulbaos-uefi.iso",
                        help="ISO to boot (default: build/bulbaos-uefi.iso, bulba-boot path)")
    parser.add_argument("--timeout", type=float, default=90.0,
                        help="max capture seconds from launch (default 90)")
    parser.add_argument("--post-anchor-seconds", type=float, default=2.0,
                        help="keep capturing this long after desktop anchor (default 2.0)")
    parser.add_argument("--out-dir", type=Path, default=None,
                        help="artifact dir (default build/test-tmp/boot-timeline-<timestamp>)")
    parser.add_argument("--keep-frames", action="store_true",
                        help="keep every PPM frame (default: samples only, PPMs deleted)")
    parser.add_argument("--gate", type=float, default=GATE_QEMU_S,
                        help="black-gap gate seconds for the printed verdict (default 0.5)")
    parser.add_argument("--replot", type=Path, default=None,
                        help="render the progress plot from a stored report.json and exit")
    parser.add_argument("--selftest", action="store_true",
                        help="run the synthetic series/plot fixtures and exit")
    args = parser.parse_args()

    if args.selftest:
        return run_selftest()
    if args.replot is not None:
        try:
            stored = json.loads(args.replot.read_text())
        except (OSError, ValueError) as error:
            print(f"HARNESS FAILURE: cannot read report: {error}", file=sys.stderr)
            return 2
        series = stored.get("series") or build_series(
            stored.get("frames", []), stored.get("progress_samples", [])
        )
        print("\n".join(render_progress_plot(series)))
        print(progress_markdown(series))
        return 0

    iso = args.iso.resolve()
    if not iso.is_file():
        print(f"HARNESS FAILURE: ISO not found: {iso}", file=sys.stderr)
        return 2
    for tool in (QEMU,):
        if shutil.which(tool) is None:
            print(f"HARNESS FAILURE: missing host tool: {tool}", file=sys.stderr)
            return 2
    for firmware in (OVMF_CODE, OVMF_VARS):
        if not firmware.is_file():
            print(f"HARNESS FAILURE: missing firmware: {firmware}", file=sys.stderr)
            return 2
    try:
        import PIL  # noqa: F401
    except ImportError:
        print("HARNESS FAILURE: Pillow (PIL) not installed", file=sys.stderr)
        return 2

    run_dir = args.out_dir or (
        ROOT / "build/test-tmp"
        / f"boot-timeline-{datetime.now().strftime('%Y%m%d-%H%M%S')}"
    )
    run_dir = run_dir.resolve()
    iso_sha = sha256_of(iso)
    try:
        result = measure(iso, run_dir, args.timeout, args.post_anchor_seconds)
    except HarnessFailure as error:
        print(f"HARNESS FAILURE: {error}", file=sys.stderr)
        return 2
    summary = summarize(result, gate=args.gate)
    summary["gate_applied_s"] = args.gate
    save_samples(run_dir, result, summary, args.keep_frames)
    series = build_series(result["frames"], result.get("progress_samples", []))
    plot_lines = render_progress_plot(series)
    report = {
        "task": "M08 boot timeline harness",
        "iso": str(iso),
        "iso_sha256": iso_sha,
        "started_wall_utc": result["started_wall_utc"],
        "timeout_s": args.timeout,
        "post_anchor_s": args.post_anchor_seconds,
        "anchors_s": result["anchors_s"],
        "serial_bytes_captured": result["serial_bytes"],
        "ended_t_s": result["ended_t_s"],
        "progress_samples": result.get("progress_samples", []),
        "series": series,
        "progress_stages": stage_markers(series),
        "progress_plot": plot_lines,
        "progress_plot_markdown": progress_markdown(series),
        "summary": summary,
        "samples": result.get("samples", []),
        "frames_kept": result.get("frames_kept", False),
        "frames": result["frames"],
        "mechanism": "QEMU monitor screendump PPM over unix socket; -vga virtio -display egl-headless,gl=on (uefi-install.py config); VNC rejected: FramebufferUpdateRequest times out on this QEMU build",
        "frame_timestamp": "monotonic seconds from QEMU launch at screendump completion; serial anchors stamped at pump time on the same clock",
        "guest_exited": result.get("guest_exited", False),
        "qemu_exit_code": result.get("qemu_exit_code"),
        "heuristics": {
            "pure_black": f"black_fraction >= {PURE_BLACK_MIN}",
            "logo_like": f"non-pure-black and unique96 >= {LOGO_UNIQ_MIN}",
            "text_suspect": f"non-pure-black, 2 <= unique96 <= {TEXT_UNIQ_MAX}, black_fraction >= {TEXT_BLACK_MIN}; or a post-anchor logo_like frame whose coarse signature differs from the first-logo frame (changed-splash suspect detector, not OCR); identical-signature repeats never count",
            "first_logo_anchoring": "first logo_like at/after loader anchor (preference grub_entry > firmware_starting > firmware_loading); earlier logo_like frames reported as pre_loader_logo_like; no anchor => source logo_like_unanchored",
            "worst_gap": "band per run: bounded true gap in (observed span=last_black-first_black, upper=next_nonblack-prev_nonblack); open-ended true gap > lower-bound interval=last_black-prev_nonblack, upper unbounded; verdict FAIL only if lower>gate, PASS only if upper<=gate, else INCONCLUSIVE",
        },
    }
    (run_dir / "report.json").write_text(json.dumps(report, indent=2) + "\n")
    print_report(iso, iso_sha, run_dir, result, summary)
    print()
    print("\n".join(plot_lines))
    print(f"report={run_dir / 'report.json'} samples={result.get('samples', [])}")
    if result.get("guest_exited"):
        print(f"HARNESS FAILURE: {summary.get('verdict_note')}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
