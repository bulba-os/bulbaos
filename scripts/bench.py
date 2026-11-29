#!/usr/bin/env python3
"""Boot a QEMU image over a unix serial socket, measure boot time, run
commands, take a framebuffer screenshot and print a JSON result."""
import argparse
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time

QEMU = "qemu-system-x86_64"


def connect(path, timeout=30.0):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            s = socket.socket(socket.AF_UNIX)
            s.settimeout(0.2)
            s.connect(path)
            return s
        except OSError:
            time.sleep(0.01)
    raise RuntimeError(f"cannot connect to {path}")


def read_until(sock, patterns, deadline):
    """Read until any pattern (bytes) appears. Returns (buffer, matched)."""
    buf = b""
    while time.monotonic() < deadline:
        try:
            chunk = sock.recv(65536)
        except socket.timeout:
            continue
        if not chunk:
            break
        buf += chunk
        for p in patterns:
            if p in buf:
                return buf, p
    return buf, None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--name", required=True)
    ap.add_argument("--kernel")
    ap.add_argument("--initrd")
    ap.add_argument("--cdrom")
    ap.add_argument("--append", default="console=ttyS0,115200")
    ap.add_argument("--ram", type=int, default=2048)
    ap.add_argument("--cpus", type=int, default=2)
    ap.add_argument("--prompt", default="bulba:")
    ap.add_argument("--cmd", default="grep -E 'MemTotal|MemFree|Buffers|^Cached|SReclaimable|Shmem' /proc/meminfo; cut -d' ' -f1 /proc/uptime; ls /proc | grep -c '^[0-9]'")
    ap.add_argument("--login-user")
    ap.add_argument("--login-pass")
    ap.add_argument("--login-prompt", default="assword:")
    ap.add_argument("--shot")
    ap.add_argument("--drive", action="append", default=[])
    ap.add_argument("--uefi", action="store_true")
    ap.add_argument("--timeout", type=float, default=120.0)
    ap.add_argument("--boot-timeout", type=float, default=90.0)
    args = ap.parse_args()

    serial = tempfile.mktemp(prefix="bulba-serial-", suffix=".sock")
    monitor = tempfile.mktemp(prefix="bulba-mon-", suffix=".sock")
    cmd = [
        QEMU, "-enable-kvm", "-m", str(args.ram), "-smp", str(args.cpus),
        "-machine", "pc", "-display", "none", "-vga", "std",
        "-serial", f"unix:{serial},server=on,wait=off",
        "-monitor", f"unix:{monitor},server=on,wait=off",
        "-no-reboot",
    ]
    if args.kernel:
        cmd += ["-kernel", args.kernel]
    if args.initrd:
        cmd += ["-initrd", args.initrd]
    if args.cdrom:
        cmd += ["-cdrom", args.cdrom]
    if args.append:
        cmd += ["-append", args.append]
    vars_copy = None
    if args.uefi:
        code = "/usr/share/edk2/x64/OVMF_CODE.4m.fd"
        vars_src = "/usr/share/edk2/x64/OVMF_VARS.4m.fd"
        vars_copy = tempfile.mktemp(prefix="bulba-ovmf-vars-", suffix=".fd")
        shutil.copy(vars_src, vars_copy)
        cmd += [
            "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
            "-drive", f"if=pflash,format=raw,file={vars_copy}",
        ]
    for d in args.drive:
        fmt = "qcow2" if d.endswith(".qcow2") else "raw"
        cmd += ["-drive", f"file={d},if=virtio,format={fmt}"]

    t0 = time.monotonic()
    proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    result = {"name": args.name, "ok": False}
    try:
        try:
            s = connect(serial, timeout=20)
        except Exception:
            rc = proc.poll()
            err = ""
            if rc is not None:
                err = proc.stderr.read().decode("utf-8", "replace")[-2000:]
            print(json.dumps({"qemu_rc": rc, "qemu_stderr": err}, indent=2), file=sys.stderr)
            raise
        buf, hit = read_until(s, [args.prompt.encode()], t0 + args.boot_timeout)
        boot_ms = int((time.monotonic() - t0) * 1000)
        result["boot_ms"] = boot_ms
        result["prompt"] = args.prompt
        result["boot_log_tail"] = buf[-400:].decode("utf-8", "replace")
        if hit is None:
            result["error"] = "prompt not found"
            print(json.dumps(result, indent=2))
            return 1

        if args.login_user:
            s.sendall((args.login_user + "\n").encode())
            if args.login_pass:
                _, ph = read_until(s, [args.login_prompt.encode()], time.monotonic() + 15)
                if ph is None:
                    result["error"] = "password prompt not found"
                    print(json.dumps(result, indent=2))
                    return 1
                s.sendall((args.login_pass + "\n").encode())
            shell, sh = read_until(s, [b"$ ", b"# "], time.monotonic() + 15)
            result["logged_in"] = sh is not None
            result["login_tail"] = shell[-300:].decode("utf-8", "replace")

        marker = "BENCH_END_7f3a"
        payload = args.cmd + '; M="BENCH_END_""7f3a"; echo "$M"\n'
        s.sendall(payload.encode())
        out, hit = read_until(s, [marker.encode()], time.monotonic() + args.timeout)
        result["ok"] = hit is not None
        text = out.decode("utf-8", "replace")
        result["output"] = text[-4000:]
        result["uptime_s"] = None
        m = re.search(r"MemTotal:\s+(\d+) kB", text)
        if m:
            result["mem_total_mb"] = int(m.group(1)) / 1024
        m = re.search(r"MemFree:\s+(\d+) kB", text)
        if m:
            result["mem_free_mb"] = int(m.group(1)) / 1024
        m = re.search(r"Buffers:\s+(\d+) kB", text)
        if m:
            result["buffers_mb"] = int(m.group(1)) / 1024
        m = re.search(r"^Cached:\s+(\d+) kB", text, re.M)
        if m:
            result["cached_mb"] = int(m.group(1)) / 1024
        m = re.search(r"SReclaimable:\s+(\d+) kB", text)
        if m:
            result["sreclaim_mb"] = int(m.group(1)) / 1024
        m = re.search(r"Shmem:\s+(\d+) kB", text)
        if m:
            result["shmem_mb"] = int(m.group(1)) / 1024
        m = re.search(r"^([0-9]+\.[0-9]+)\s*$", text, re.M)
        if m:
            result["uptime_s"] = float(m.group(1))
        m = re.search(r"^(\d+)\s*$", text, re.M)
        if m:
            result["processes"] = int(m.group(1))
        if all(k in result for k in ("mem_total_mb", "mem_free_mb")):
            used = result["mem_total_mb"] - result["mem_free_mb"]
            used -= result.get("buffers_mb", 0) + result.get("cached_mb", 0)
            used -= result.get("sreclaim_mb", 0)
            used += result.get("shmem_mb", 0)
            result["used_mb"] = round(used, 1)

        if args.shot:
            try:
                m = connect(monitor, timeout=5)
                m.sendall(f"screendump {args.shot}\n".encode())
                time.sleep(1.0)
                m.close()
                result["screenshot"] = args.shot
                if args.shot.endswith(".ppm"):
                    png = args.shot[:-4] + ".png"
                    subprocess.run(
                        ["ffmpeg", "-y", "-loglevel", "error", "-i", args.shot, png],
                        check=False,
                    )
                    result["screenshot_png"] = png
            except Exception as e:  # noqa: BLE001
                result["screenshot_error"] = str(e)

        try:
            s.sendall(b"poweroff -f\n")
            time.sleep(0.5)
        except OSError:
            pass
    finally:
        try:
            proc.terminate()
            proc.wait(timeout=5)
        except Exception:  # noqa: BLE001
            proc.kill()
        for p in (serial, monitor, vars_copy):
            if not p:
                continue
            try:
                os.unlink(p)
            except OSError:
                pass

    print(json.dumps(result, indent=2))
    return 0 if result.get("ok") else 1


if __name__ == "__main__":
    sys.exit(main())
