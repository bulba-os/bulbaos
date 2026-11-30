#!/usr/bin/env python3
"""Boot the BulbaOS ISO from a rootless Ventoy USB image in BIOS and UEFI QEMU."""

import argparse
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from bench import connect, read_until  # noqa: E402

VENTOY = Path(os.environ.get("VENTOY", "/opt/ventoy"))
OVMF_CODE = Path("/usr/share/edk2/x64/OVMF_CODE.4m.fd")
OVMF_VARS = Path("/usr/share/edk2/x64/OVMF_VARS.4m.fd")
QEMU = "qemu-system-x86_64"


def run(cmd, **kwargs):
    return subprocess.run(cmd, check=True, **kwargs)


def make_usb_image(run_dir, iso):
    image = run_dir / "ventoy-usb.raw"
    sectors = 8192 * 2048
    part1_start = 2048
    part1_end = sectors - 65536 - 34
    if part1_end % 8:
        part1_end -= part1_end % 8
    part2_start = part1_end + 1
    fat = run_dir / "ventoy-data.fat32"

    with image.open("wb") as out:
        out.truncate(sectors * 512)
    run(["sfdisk", "--quiet", str(image)], input=(
        "label: dos\nunit: sectors\n"
        f"start={part1_start}, size={part1_end - part1_start + 1}, type=7, bootable\n"
        f"start={part2_start}, size=65536, type=ef\n"
    ).encode())
    run(["dd", f"if={VENTOY / 'boot/boot.img'}", f"of={image}", "bs=446", "count=1", "conv=notrunc", "status=none"])
    with (VENTOY / "boot/core.img.xz").open("rb") as src:
        core = subprocess.run(["xz", "-dc"], stdin=src, stdout=subprocess.PIPE, check=True).stdout
    with image.open("r+b") as out:
        out.seek(512)
        out.write(core)
    with (VENTOY / "ventoy/ventoy.disk.img.xz").open("rb") as src:
        decompressed = subprocess.run(["xz", "-dc"], stdin=src, stdout=subprocess.PIPE, check=True).stdout
    with image.open("r+b") as out:
        out.seek(part2_start * 512)
        out.write(decompressed)

    part1_sectors = part1_end - part1_start + 1
    with fat.open("wb") as out:
        out.truncate(part1_sectors * 512)
    run(["mkfs.vfat", "-F", "32", "-s", "64", "-n", "VENTOY", str(fat)], stdout=subprocess.DEVNULL)
    run(["mcopy", "-i", str(fat), str(iso), "::/bulbaos.iso"])
    control = run_dir / "ventoy.json"
    control.write_text('{"control":[{"type":"menu_timeout","value":"1"}]}\n')
    run(["mmd", "-i", str(fat), "::/ventoy"])
    run(["mcopy", "-i", str(fat), str(control), "::/ventoy/ventoy.json"])
    run([
        "dd", f"if={fat}", f"of={image}", "bs=1M", "seek=1",
        "conv=notrunc,sparse", "status=none",
    ])
    fat.unlink()
    with image.open("r+b") as out:
        out.seek(384)
        out.write(uuid.uuid4().bytes)
        out.seek(440)
        out.write(os.urandom(4))
    return image


def monitor_command(path, command):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.connect(str(path))
        sock.settimeout(2)
        time.sleep(0.1)
        try:
            sock.recv(4096)
        except socket.timeout:
            pass
        sock.sendall((command + "\n").encode())
        time.sleep(0.1)
        try:
            return sock.recv(4096).decode("utf-8", "replace")
        except socket.timeout:
            return ""


def test_mode(run_dir, name, image, uefi):
    serial = run_dir / f"{name}.serial"
    serial_log = run_dir / f"{name}.serial.log"
    monitor = run_dir / f"{name}.monitor"
    qemu_log = run_dir / f"{name}.qemu.log"
    vars_file = run_dir / f"{name}.vars.fd"
    cmd = [
        QEMU, "-enable-kvm", "-machine", "pc", "-cpu", "host",
        "-m", "2048", "-smp", "4", "-vga", "virtio",
        "-display", "egl-headless,gl=on",
        "-nic", "user,model=virtio-net-pci",
        "-drive", f"file={image},format=raw,if=none,id=ventoy,snapshot=on",
        "-device", "qemu-xhci,id=usb0",
        "-device", "usb-storage,drive=ventoy,bus=usb0.0,bootindex=1,removable=on",
        "-boot", "order=c", "-no-reboot",
        "-serial", f"unix:{serial},server=on,wait=on,logfile={serial_log}",
        "-monitor", f"unix:{monitor},server=on,wait=off",
    ]
    if uefi:
        shutil.copy(OVMF_VARS, vars_file)
        cmd += [
            "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={OVMF_CODE}",
            "-drive", f"if=pflash,unit=1,format=raw,file={vars_file}",
        ]
    log = qemu_log.open("wb")
    proc = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT)
    sock = None
    try:
        sock = connect(str(serial), timeout=30)
        # Ventoy shows a graphical menu that can take tens of seconds to appear
        # and needs up to two confirms (ISO, then normal mode). Press Enter
        # periodically until the live init appears instead of guessing delays.
        output = b""
        hit = None
        deadline = time.monotonic() + 180
        while time.monotonic() < deadline:
            monitor_command(monitor, "sendkey ret")
            chunk, hit = read_until(
                sock,
                [b"[bulba-init] switching root", b"bulba:", b"~# "],
                min(deadline, time.monotonic() + 3),
            )
            output += chunk
            if hit is not None:
                break
        if hit is None:
            sock.sendall(
                b"echo VENTOY_DIAG_BEGIN; ls -l /dev/sr* /dev/sd* /dev/vd* 2>/dev/null; "
                b"blkid; cat /proc/partitions; dmesg | tail -80; printf 'VENTOY_DIAG_END:%s\\n' ok\n"
            )
            diagnostic, _ = read_until(sock, [b"VENTOY_DIAG_END:ok"], time.monotonic() + 20)
            output += diagnostic
            raise RuntimeError(f"{name}: did not reach BulbaOS live init\n{output[-8000:].decode('utf-8', 'replace')}")
        wait_until = time.monotonic() + 90
        while time.monotonic() < wait_until:
            if re.search(rb"(~# |\n# )", output):
                break
            chunk, hit = read_until(sock, [b"~# ", b"\n# "], wait_until)
            output += chunk
            if hit is not None:
                break
        command = (
            "printf 'ZS\\x54AT%s:osf=%s:cage=%s:inst=%s:failed=%s\\n' \"$$\" "
            "\"$(test -f /usr/lib/os-release; echo $?)\" "
            "\"$(pidof cage >/dev/null; echo $?)\" "
            "\"$(pidof bulba-installer >/dev/null; echo $?)\" "
            "\"$(systemctl --failed --no-legend --no-pager | wc -l)\"\n"
        )
        sock.sendall(command.encode())
        output, hit = read_until(sock, [b"ZSTAT"], time.monotonic() + 90)
        status_line = b""
        if hit is not None:
            status_line, _ = read_until(sock, [b"\n"], time.monotonic() + 10)
            output += status_line
        report = (hit or b"") + status_line
        match = re.search(rb"ZSTAT\d+:osf=(\d+):cage=(\d+):inst=(\d+):failed=(\d+)", report)
        if match is None or match.groups() != (b"0", b"0", b"0", b"0"):
            sock.sendall(
                b"echo VENTOY_DIAG_BEGIN; ls -l /dev/sr* /dev/sd* /dev/vd* 2>/dev/null; "
                b"blkid; cat /proc/partitions; dmesg | tail -80; printf 'VENTOY_DIAG_END:%s\\n' ok\n"
            )
            diagnostic, _ = read_until(sock, [b"VENTOY_DIAG_END:ok"], time.monotonic() + 20)
            output += diagnostic
            raise RuntimeError(f"{name}: live checks failed\n{output[-8000:].decode('utf-8', 'replace')}")
        sync_until = time.monotonic() + 30
        sock.sendall(b"sync; systemctl poweroff\n")
        while time.monotonic() < sync_until and proc.poll() is None:
            time.sleep(0.5)
        try:
            proc.wait(timeout=120)
        except subprocess.TimeoutExpired:
            print(f"note: {name}: guest did not power off in 120s; terminating", flush=True)
        print(f"PASS: Ventoy {name}", flush=True)
    finally:
        if sock is not None:
            sock.close()
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        log.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", type=Path, default=ROOT / "build/bulbaos.iso")
    parser.add_argument("--mode", choices=("bios", "uefi", "both"), default="both")
    args = parser.parse_args()
    iso = args.iso.resolve()
    if not iso.is_file():
        parser.error(f"ISO not found: {iso}")
    for tool in (QEMU, "sfdisk", "mkfs.vfat", "mcopy", "mmd", "xz", "dd"):
        if shutil.which(tool) is None:
            parser.error(f"missing host tool: {tool}")
    for firmware in (OVMF_CODE, OVMF_VARS):
        if args.mode != "bios" and not firmware.is_file():
            parser.error(f"missing firmware: {firmware}")
    for asset in ("boot/boot.img", "boot/core.img.xz", "ventoy/ventoy.disk.img.xz"):
        if not (VENTOY / asset).is_file():
            parser.error(f"missing Ventoy asset: {VENTOY / asset}")
    base = ROOT / "build/test-tmp"
    base.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="bulba-ventoy-test-", dir=base))
    print(f"artifacts: {run_dir}", flush=True)
    image = make_usb_image(run_dir, iso)
    modes = ("bios", "uefi") if args.mode == "both" else (args.mode,)
    for mode in modes:
        test_mode(run_dir, mode, image, mode == "uefi")
    print("PASS: BulbaOS boots from Ventoy", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
