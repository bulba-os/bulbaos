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
    deadline = time.monotonic() + timeout
    output, hit = read_until(sock, [(marker + ":").encode()], deadline)
    if hit is not None:
        tail, _ = read_until(sock, [b"\n"], deadline)
        output += tail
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
        "-vga", "virtio",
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
        sock = connect(str(serial), timeout=30)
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
    parser.add_argument("--bootloader", choices=("systemd-boot", "refind"), default="systemd-boot")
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

    base = ROOT / "build/test-tmp"
    base.mkdir(parents=True, exist_ok=True)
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
        run_command(sock, f"bulba-install --disk /dev/vda --yes --user bulba --hostname bulba-uefi --password '{PASSWORD}' --bootloader {args.bootloader}", args.install_timeout)
        run_command(sock, "efibootmgr -v | tee /tmp/efibootmgr.live && grep -q BulbaOS /tmp/efibootmgr.live", 60)
        run_command(
            sock,
            """mkdir -p /mnt/check /mnt/esp &&
            mount -o ro,subvol=@root /dev/vda3 /mnt/check && mount -o ro,subvol=@home /dev/vda3 /mnt/check/home && mount -o ro /dev/vda1 /mnt/esp &&
            test "$(cat /etc/machine-id)" != "$(cat /mnt/check/etc/machine-id)" &&
            test "$(stat -c %%a /mnt/check/home/bulba)" = 700 &&
            test -f /mnt/check/etc/bulba/oobe-done &&
            grep -q "subvol=@root" /mnt/check/etc/fstab &&
            grep -q "subvol=@home" /mnt/check/etc/fstab &&
            test ! -e /mnt/check/etc/bulba/live &&
            test ! -e /mnt/check/usr/bin/cage &&
            test ! -e /mnt/check/usr/bin/bulba-installer &&
            test -x /mnt/check/usr/bin/bulba-oobe &&
            test -f /mnt/check/usr/lib/booster/init &&
            case '%s' in
                systemd-boot) test -f /mnt/esp/loader/entries/bulba.conf ;;
                refind) test -f /mnt/esp/EFI/refind/refind.conf && test -f /mnt/esp/EFI/refind/refind_x64.efi ;;
            esac &&
            test "$(stat -c %%a /mnt/check/usr/bin/sudo)" = 4755 &&
            umount /mnt/esp && umount /mnt/check/home && umount /mnt/check""" % args.bootloader,
            120,
        )
        stop_vm(proc, sock, log)
        proc = sock = log = None

        proc, sock, log = start_vm(run_dir, "installed", disk, vars_file)
        login(sock, "bulba", PASSWORD)
        report = run_command(
            sock,
            """M=U$RANDOM
            SUDO() { printf '%s\\n' '""" + PASSWORD + """' | sudo -S "$@"; }
            SUDO efibootmgr -v > /tmp/efibootmgr.installed 2>/dev/null
            SUDO efibootmgr | grep -qE '^Boot[0-9A-Fa-f]{4}[*] BulbaOS'; echo "$M:entry=$?"
            grep -q 'root=LABEL=BULBAOS-A' /proc/cmdline; echo "$M:cmdline=$?"
            echo "$M:failed=$(systemctl --failed --no-legend --no-pager | wc -l)"
            systemctl is-active --quiet bulba-session; echo "$M:session=$?"
            systemctl is-active --quiet seatd; echo "$M:seatd=$?"
            systemctl is-active --quiet NetworkManager; echo "$M:nm=$?"
            wl=0; comp=1; attempt=0
            while [ "$attempt" -lt 30 ]; do
                attempt=$((attempt+1))
                found=0; for s in /run/bulba-session/wayland-*; do [ -S "$s" ] && found=1; done
                pidof bulba-comp >/dev/null; comp=$?
                wl=$found
                [ "$wl" = 1 ] && [ "$comp" = 0 ] && break
                [ "$attempt" -lt 30 ] && sleep 2
            done; echo "$M:wl=$wl"; echo "$M:comp=$comp"
            pidof bulba-shell >/dev/null; echo "$M:shell=$?"
            timeout 120 zen --version >/tmp/zen.out 2>&1; echo "$M:zen=$?"; cat /tmp/zen.out""",
            240,
        ).encode()
        needed = (b"entry=0", b"cmdline=0", b"failed=0", b"session=0", b"seatd=0", b"nm=0", b"wl=1", b"comp=0", b"shell=0", b"zen=0")
        missing = [item.decode() for item in needed if item not in report]
        if missing:
            raise RuntimeError("installed system checks failed: " + ", ".join(missing) + "\n" + report[-2500:].decode("utf-8", "replace"))
        run_command(sock, "cat /proc/cmdline; systemctl --failed --no-legend --no-pager; free -m; zen --version", 60)
        print(f"PASS: live install and persistent-NVRAM installed boot ({args.bootloader})", flush=True)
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
