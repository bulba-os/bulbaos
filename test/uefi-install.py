#!/usr/bin/env python3
"""Install BulbaOS in QEMU and boot the installed disk with the same UEFI NVRAM."""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from bench import connect, read_until  # noqa: E402

QEMU = "qemu-system-x86_64"
OVMF_CODE = Path("/usr/share/edk2/x64/OVMF_CODE.4m.fd")
OVMF_VARS = Path("/usr/share/edk2/x64/OVMF_VARS.4m.fd")
PASSWORD = "BulbaUefiTest123"


def run_command(sock, command, timeout=120):
    token = f"{os.getpid()}_{int(time.monotonic() * 1000)}"
    marker = f"BULBA_DONE_{token}"
    payload = f'{command}; R=$?; M="BULBA_DONE_""{token}"; echo "$M:$R"\n'
    sock.sendall(payload.encode())
    output, hit = read_until(sock, [marker.encode()], time.monotonic() + timeout)
    text = output.decode("utf-8", "replace")
    match = re.search(rf"{marker}:(\d+)", text)
    if hit is None or match is None:
        raise RuntimeError(f"command timed out: {command}\n{text[-4000:]}")
    rc = int(match.group(1))
    if rc != 0:
        raise RuntimeError(f"command failed ({rc}): {command}\n{text[-4000:]}")
    return text


def wait_for_shell(sock, timeout=90):
    output, hit = read_until(sock, [b"~# ", b"~$ ", b"# ", b"$ "], time.monotonic() + timeout)
    if hit is None:
        raise RuntimeError(f"shell prompt not found\n{output[-4000:].decode('utf-8', 'replace')}")


def login(sock, username, password, timeout=90):
    output, hit = read_until(sock, [b"login:"], time.monotonic() + timeout)
    if hit is None:
        raise RuntimeError(f"login prompt not found\n{output[-4000:].decode('utf-8', 'replace')}")
    sock.sendall((username + "\n").encode())
    output, hit = read_until(sock, [b"Password:"], time.monotonic() + 20)
    if hit is None:
        raise RuntimeError(f"password prompt not found\n{output[-2000:].decode('utf-8', 'replace')}")
    sock.sendall((password + "\n").encode())
    wait_for_shell(sock, 20)


def start_vm(run_dir, name, disk, vars_file, iso=None):
    serial = run_dir / f"{name}.serial"
    serial_log = run_dir / f"{name}.serial.log"
    qemu_log = run_dir / f"{name}.qemu.log"
    cmd = [
        QEMU,
        "-enable-kvm",
        "-machine", "pc",
        "-m", "2048",
        "-smp", "4",
        "-vga", "virtio-vga-gl",
        "-display", "egl-headless,gl=on",
        "-nic", "user,model=virtio-net-pci",
        "-monitor", "none",
        "-no-reboot",
        "-drive", f"file={disk},if=virtio,format=raw,cache=writeback",
        "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={OVMF_CODE}",
        "-drive", f"if=pflash,unit=1,format=raw,file={vars_file}",
        "-serial", f"unix:{serial},server=on,wait=on,logfile={serial_log}",
    ]
    if iso:
        cmd += ["-cdrom", str(iso), "-boot", "once=d"]
    else:
        cmd += ["-boot", "c"]
    log = qemu_log.open("wb")
    proc = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT)
    try:
        sock = connect(serial, timeout=30)
    except Exception:
        proc.terminate()
        proc.wait(timeout=5)
        log.close()
        raise
    return proc, sock, log


def stop_vm(proc, sock, log):
    try:
        sock.sendall(b"sync; systemctl poweroff\n")
        proc.wait(timeout=60)
    except Exception:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
    finally:
        sock.close()
        log.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", type=Path, default=ROOT / "build/bulbaos.iso")
    parser.add_argument("--disk-size-gb", type=int, default=24)
    parser.add_argument("--install-timeout", type=int, default=1200)
    args = parser.parse_args()

    iso = args.iso.resolve()
    if not iso.is_file():
        parser.error(f"ISO not found: {iso}")
    for tool in (QEMU, "truncate"):
        if shutil.which(tool) is None:
            parser.error(f"missing host tool: {tool}")
    for firmware in (OVMF_CODE, OVMF_VARS):
        if not firmware.is_file():
            parser.error(f"missing firmware: {firmware}")

    base = Path("/tmp/opencode") if Path("/tmp/opencode").is_dir() else None
    run_dir = Path(tempfile.mkdtemp(prefix="bulba-uefi-test-", dir=base))
    disk = run_dir / "disk.raw"
    vars_file = run_dir / "OVMF_VARS.fd"
    with disk.open("wb") as image:
        image.truncate(args.disk_size_gb * 1024**3)
    shutil.copy(OVMF_VARS, vars_file)
    print(f"artifacts: {run_dir}", flush=True)

    proc = sock = log = None
    try:
        proc, sock, log = start_vm(run_dir, "live", disk, vars_file, iso)
        wait_for_shell(sock)
        run_command(sock, f"bulba-install --disk /dev/vda --yes --user bulba --hostname bulba-uefi --password '{PASSWORD}'", args.install_timeout)
        run_command(sock, "efibootmgr -v | tee /tmp/efibootmgr.live && grep -q BulbaOS /tmp/efibootmgr.live", 60)
        run_command(
            sock,
            """mkdir -p /mnt/check && mount -o ro /dev/vda3 /mnt/check &&
            test "$(cat /etc/machine-id)" != "$(cat /mnt/check/etc/machine-id)" &&
            test "$(stat -c %a /mnt/check/home/bulba)" = 700 &&
            test -f /mnt/check/etc/bulba/oobe-done &&
            test ! -e /mnt/check/etc/bulba/live &&
            test ! -e /mnt/check/usr/bin/cage &&
            test ! -e /mnt/check/usr/bin/bulba-installer &&
            test -x /mnt/check/usr/bin/bulba-oobe &&
            test -f /mnt/check/usr/lib/booster/init &&
            test "$(stat -c %a /mnt/check/usr/bin/sudo)" = 4755 &&
            umount /mnt/check""",
            120,
        )
        stop_vm(proc, sock, log)
        proc = sock = log = None

        proc, sock, log = start_vm(run_dir, "installed", disk, vars_file)
        login(sock, "bulba", PASSWORD)
        run_command(
            sock,
            """efibootmgr -v | tee /tmp/efibootmgr.installed &&
            current=$(efibootmgr | sed -n 's/^BootCurrent: //p') &&
            efibootmgr | grep -q "^Boot${current}\\*[[:space:]]*BulbaOS$" &&
            grep -q 'root=PARTUUID=' /proc/cmdline &&
            test -z "$(systemctl --failed --no-legend --no-pager)" &&
            systemctl is-active --quiet bulba-session seatd NetworkManager &&
            sleep 10 &&
            { found=0; for s in /run/bulba-session/wayland-*; do [ -S "$s" ] && found=1; done; test "$found" = 1; } &&
            pidof bulba-comp >/dev/null && pidof bulba-shell >/dev/null &&
            timeout 30 zen --version""",
            180,
        )
        run_command(sock, "cat /proc/cmdline; systemctl --failed --no-legend --no-pager; free -m; zen --version", 60)
        print("PASS: live install and persistent-NVRAM installed boot", flush=True)
        stop_vm(proc, sock, log)
        proc = sock = log = None
        return 0
    except Exception as error:
        print(f"FAIL: {error}", file=sys.stderr)
        if proc is not None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        if sock is not None:
            sock.close()
        if log is not None:
            log.close()
        return 1


if __name__ == "__main__":
    sys.exit(main())
