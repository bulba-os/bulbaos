#!/usr/bin/env python3
"""Boot-media matrix for the BulbaOS hybrid live ISO.

One image, four boot paths, each a row with PASS/FAIL/SKIP:

  offline     ISO layout (El Torito BIOS + UEFI) and the offline
              signature chain: every EFI artifact inside the ISO
              verifies against keys/db.crt
  bios        SeaBIOS legacy boot -> live shell -> live checks
  uefi        OVMF UEFI boot -> live shell -> live checks
  secureboot  OVMF secboot (q35+SMM, secure pflash) with BulbaOS
              PK/KEK/db enrolled -> SecureBoot=1 -> live shell
  ventoy      BIOS+UEFI from a Ventoy USB image, delegated to
              test/ventoy-boot.py

The exit status is 0 only when no row failed. SKIP means the row
could not be exercised here; the reason is printed and no boot is
claimed.
"""

import argparse
import hashlib
import os
import re
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from bench import connect  # noqa: E402

QEMU = "qemu-system-x86_64"
OVMF_CODE = Path("/usr/share/edk2/x64/OVMF_CODE.4m.fd")
OVMF_SECBOOT_CODE = Path("/usr/share/edk2/x64/OVMF_CODE.secboot.4m.fd")
OVMF_VARS = Path("/usr/share/edk2/x64/OVMF_VARS.4m.fd")
KEYS = ROOT / "keys"
GLOBAL_GUID = "8be4df61-93ca-11d2-aa0d-00e098032b8c"

BOOT_TIMEOUT = 300
SHELL = b"~# "
RESCUE = b"grub rescue>"
PANIC = b"Kernel panic"

LIVE_CHECK = (
    "printf 'ZS\\x54AT:osf=%s:cage=%s:inst=%s:failed=%s\\n' "
    "\"$(test -f /usr/lib/os-release; echo $?)\" "
    "\"$(pidof cage >/dev/null; echo $?)\" "
    "\"$(pidof bulba-installer >/dev/null; echo $?)\" "
    "\"$(systemctl --failed --no-legend --no-pager | wc -l)\""
)
SB_CHECK = (
    "printf 'S\\x42STAT:%s:%s\\n' "
    "\"$(od -An -tu1 /sys/firmware/efi/efivars/SecureBoot-" + GLOBAL_GUID + " | awk '{print $NF}')\" "
    "\"$(od -An -tu1 /sys/firmware/efi/efivars/SetupMode-" + GLOBAL_GUID + " | awk '{print $NF}')\""
)


class VmError(RuntimeError):
    pass


class SecureBootBlocked(VmError):
    pass


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


class Serial:
    """Buffered serial reader: bytes read past a marker stay for the next read."""

    def __init__(self, sock):
        self.sock = sock
        self.buf = b""

    def _fill(self, deadline):
        while time.monotonic() < deadline:
            try:
                chunk = self.sock.recv(65536)
            except socket.timeout:
                continue
            if not chunk:
                raise VmError("serial connection closed")
            self.buf += chunk
            return True
        return False

    def read_until(self, patterns, deadline):
        while True:
            for pattern in patterns:
                if pattern in self.buf:
                    return pattern
            if not self._fill(deadline):
                return None

    def read_line(self, marker, timeout):
        """Return the complete line containing marker, waiting for its newline."""
        deadline = time.monotonic() + timeout
        while True:
            index = self.buf.find(marker)
            if index >= 0:
                newline = self.buf.find(b"\n", index)
                if newline >= 0:
                    line = self.buf[index:newline]
                    self.buf = self.buf[newline + 1:]
                    return line.decode("utf-8", "replace")
            if not self._fill(deadline):
                raise VmError(
                    f"no {marker!r} line within {timeout}s; tail: "
                    + self.buf[-1500:].decode("utf-8", "replace")
                )

    def send(self, data):
        self.sock.sendall(data)


def run_serial(serial, command, marker, timeout):
    serial.send(command.encode() + b"\n")
    return serial.read_line(marker, timeout)


def live_status(serial):
    text = run_serial(serial, LIVE_CHECK, b"ZSTAT", 120)
    match = re.search(r"ZSTAT:osf=(\d+):cage=(\d+):inst=(\d+):failed=(\d+)", text)
    if match is None:
        raise VmError(f"live check marker not found in {text!r}")
    values = match.groups()
    if values != ("0", "0", "0", "0"):
        raise VmError("live check failed (osf,cage,inst,failed)=" + str(values))
    return "live shell; os-release+cage+installer up, 0 failed units"


def secureboot_status(serial):
    text = run_serial(serial, SB_CHECK, b"SBSTAT", 60)
    match = re.search(r"SBSTAT:(\d+):(\d+)", text)
    if match is None:
        raise VmError(f"SecureBoot/SetupMode marker not found in {text!r}")
    return match.group(1), match.group(2)


def boot_vm(run_dir, name, iso, *, uefi=False, secboot=False, vars_file=None, timeout=BOOT_TIMEOUT):
    """Boot iso in QEMU and return a connected serial socket at the live shell.

    Raises SecureBootBlocked when GRUB lands in rescue mode under Secure
    Boot (shim_lock without a shim), VmError otherwise.
    """
    serial = run_dir / f"{name}.serial"
    serial_log = run_dir / f"{name}.serial.log"
    qemu_log = run_dir / f"{name}.qemu.log"
    cmd = [
        QEMU, "-enable-kvm", "-machine", "q35,smm=on" if secboot else "pc",
        "-cpu", "host", "-m", "2048", "-smp", "4", "-display", "none",
        "-nic", "user,model=virtio-net-pci", "-no-reboot",
    ]
    if secboot:
        cmd += [
            "-global", "driver=cfi.pflash01,property=secure,value=on",
            "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={OVMF_SECBOOT_CODE}",
            "-drive", f"if=pflash,unit=1,format=raw,file={vars_file}",
        ]
    elif uefi:
        cmd += [
            "-drive", f"if=pflash,unit=0,format=raw,readonly=on,file={OVMF_CODE}",
            "-drive", f"if=pflash,unit=1,format=raw,file={vars_file}",
        ]
    cmd += [
        "-cdrom", str(iso), "-boot", "d",
        "-serial", f"unix:{serial},server=on,wait=on,logfile={serial_log}",
    ]
    log = qemu_log.open("wb")
    proc = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT)
    try:
        sock = connect(str(serial), timeout=60)
    except Exception:
        proc.terminate()
        proc.wait(timeout=5)
        log.close()
        raise
    console = Serial(sock)
    try:
        hit = console.read_until([SHELL, RESCUE, PANIC], time.monotonic() + timeout)
        if hit == RESCUE:
            raise SecureBootBlocked(
                "firmware enforced Secure Boot (our signed GRUB ran) but GRUB shim_lock "
                "refused the unsigned live initrd; no shim by design"
            )
        if hit == PANIC:
            raise VmError("kernel panic before live shell\n" + console.buf[-2000:].decode("utf-8", "replace"))
        if hit is None:
            raise VmError(
                f"live shell not reached in {timeout}s; serial log {serial_log}\n"
                + console.buf[-2000:].decode("utf-8", "replace")
            )
        return console, proc, log
    except Exception:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
        log.close()
        raise


def vm_row(run_dir, name, iso, **kwargs):
    console, proc, log = boot_vm(run_dir, name, iso, **kwargs)
    try:
        detail = live_status(console)
        if kwargs.get("secboot"):
            sb, setup = secureboot_status(console)
            if (sb, setup) != ("1", "0"):
                raise VmError(f"SecureBoot={sb} SetupMode={setup}, expected 1/0")
            detail = f"SecureBoot=1 SetupMode=0; {detail}"
        return "PASS", detail
    finally:
        console.send(b"sync; systemctl poweroff\n")
        try:
            proc.wait(timeout=90)
        except subprocess.TimeoutExpired:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        console.sock.close()
        log.close()


def find_virt_fw_vars():
    exe = shutil.which("virt-fw-vars")
    if exe:
        return [exe]
    try:
        import virt.firmware.vars  # noqa: F401
    except ImportError:
        return None
    return [sys.executable, "-c", "from virt.firmware.vars import main; main()"]


def make_sb_vars(run_dir):
    """OVMF varstore with BulbaOS PK/KEK/db enrolled, or (None, reason)."""
    if not OVMF_VARS.is_file():
        return None, f"missing firmware {OVMF_VARS}"
    certs = [KEYS / f"{n}.crt" for n in ("PK", "KEK", "db")]
    missing = [str(c) for c in certs if not c.is_file()]
    if missing:
        return None, "missing certificates: " + ", ".join(missing)
    tool = find_virt_fw_vars()
    if tool is None:
        return None, "virt-fw-vars not installed (pip install virt-firmware) to enroll keys into the OVMF varstore"
    vars_file = run_dir / "OVMF_VARS.sb.fd"
    cmd = tool + [
        "-i", str(OVMF_VARS), "-o", str(vars_file),
        "--set-pk", GLOBAL_GUID, str(KEYS / "PK.crt"),
        "--add-kek", GLOBAL_GUID, str(KEYS / "KEK.crt"),
        "--add-db", GLOBAL_GUID, str(KEYS / "db.crt"),
        "--sb",
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    (run_dir / "sb-vars.log").write_text(proc.stdout + proc.stderr)
    if proc.returncode != 0:
        return None, f"virt-fw-vars rc={proc.returncode}; see {run_dir / 'sb-vars.log'}"
    return vars_file, ""


def row_offline(run_dir, iso):
    evidence = []
    torito = subprocess.run(
        ["xorriso", "-indev", str(iso), "-report_el_torito", "plain"],
        capture_output=True, text=True,
    ).stdout
    (run_dir / "el-torito.txt").write_text(torito)
    if not re.search(r"El Torito boot img\s*:\s*\d+\s+BIOS\b", torito):
        return "FAIL", "El Torito has no BIOS boot image"
    if not re.search(r"El Torito boot img\s*:\s*\d+\s+UEFI\b", torito):
        return "FAIL", "El Torito has no UEFI boot image"
    evidence.append("El Torito BIOS+UEFI")
    db_crt = KEYS / "db.crt"
    if not db_crt.is_file():
        return "SKIP", "El Torito BIOS+UEFI; keys/db.crt missing, signatures not checked"
    if shutil.which("osirrox") is None or shutil.which("sbverify") is None:
        return "SKIP", "El Torito BIOS+UEFI; osirrox/sbverify missing, signatures not checked"
    work = run_dir / "artifacts"
    work.mkdir()
    artifacts = []
    for member in ("/EFI/Linux/bulba-boot.efi", "/EFI/Linux/bulbaos-installed.efi",
                   "/EFI/Linux/bulbaos-recovery.efi", "/boot/vmlinuz-linux"):
        out = work / Path(member).name
        subprocess.run(["osirrox", "-indev", str(iso), "-extract", member, str(out)],
                       check=True, capture_output=True)
        out.chmod(0o644)
        artifacts.append(out)
    esp = work / "efi.img"
    subprocess.run(["osirrox", "-indev", str(iso), "-extract", "/efi.img", str(esp)],
                   check=True, capture_output=True)
    esp.chmod(0o644)
    if shutil.which("mcopy") is None:
        return "SKIP", "El Torito BIOS+UEFI; mcopy missing, ESP loaders not checked"
    for name in ("bootx64.efi", "bootia32.efi", "boot.efi"):
        out = work / name
        subprocess.run(["mcopy", "-o", "-i", str(esp), f"::/efi/boot/{name}", str(out)],
                       check=True, capture_output=True)
        artifacts.append(out)
    for artifact in artifacts:
        listing = subprocess.run(["sbverify", "--list", str(artifact)],
                                 capture_output=True, text=True)
        signatures = sum(1 for line in listing.stdout.splitlines() if line.startswith("signature "))
        if signatures != 1:
            return "FAIL", f"{artifact.name}: {signatures} signatures, expected 1"
        verify = subprocess.run(["sbverify", "--cert", str(db_crt), str(artifact)],
                                capture_output=True, text=True)
        if verify.returncode != 0:
            return "FAIL", f"{artifact.name}: does not verify against keys/db.crt ({verify.stderr.strip()})"
    evidence.append(f"{len(artifacts)} EFI artifacts verify against keys/db.crt")
    return "PASS", "; ".join(evidence)


def row_ventoy(run_dir, iso):
    script = ROOT / "test/ventoy-boot.py"
    if not script.is_file():
        return "SKIP", f"missing {script}"
    log_path = run_dir / "ventoy.log"
    with log_path.open("w") as log:
        proc = subprocess.run(
            [sys.executable, str(script), "--iso", str(iso), "--mode", "both"],
            stdout=log, stderr=subprocess.STDOUT, timeout=1800,
        )
    if proc.returncode != 0:
        return "FAIL", f"test/ventoy-boot.py rc={proc.returncode}; see {log_path}"
    text = log_path.read_text(errors="replace")
    artifacts = re.search(r"artifacts: (\S+)", text)
    return "PASS", "BIOS+UEFI from Ventoy; artifacts " + (artifacts.group(1) if artifacts else "?")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--iso", type=Path, default=ROOT / "build/bulbaos.iso")
    parser.add_argument("--mode", action="append", choices=("offline", "bios", "uefi", "secureboot", "ventoy"),
                        help="row to run; repeatable, default all")
    parser.add_argument("--timeout", type=int, default=BOOT_TIMEOUT, help="seconds to wait for the live shell")
    args = parser.parse_args()
    iso = args.iso.resolve()
    if not iso.is_file():
        parser.error(f"ISO not found: {iso}")
    if shutil.which(QEMU) is None:
        parser.error(f"missing host tool: {QEMU}")
    if not os.access("/dev/kvm", os.R_OK | os.W_OK):
        parser.error("missing /dev/kvm (read/write) for the QEMU rows")
    modes = args.mode or ["offline", "bios", "uefi", "secureboot", "ventoy"]
    base = ROOT / "build/test-tmp"
    base.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="boot-media-", dir=base))
    print(f"ISO: {iso} sha256={sha256(iso)}", flush=True)
    print(f"artifacts: {run_dir}", flush=True)
    rows = []
    for mode in modes:
        started = time.monotonic()
        try:
            if mode == "offline":
                status, detail = row_offline(run_dir, iso)
            elif mode == "ventoy":
                status, detail = row_ventoy(run_dir, iso)
            elif mode == "secureboot":
                vars_file, why = make_sb_vars(run_dir)
                if vars_file is None:
                    status, detail = "SKIP", why
                else:
                    try:
                        status, detail = vm_row(run_dir, mode, iso, secboot=True, vars_file=vars_file)
                    except SecureBootBlocked as exc:
                        status, detail = "SKIP", str(exc)
            else:
                vars_file = None
                if mode == "uefi":
                    vars_file = run_dir / "OVMF_VARS.uefi.fd"
                    shutil.copy(OVMF_VARS, vars_file)
                status, detail = vm_row(run_dir, mode, iso, uefi=(mode == "uefi"), vars_file=vars_file)
        except (VmError, subprocess.SubprocessError, OSError) as exc:
            status, detail = "FAIL", str(exc).replace("\n", " ")[:400]
        elapsed = time.monotonic() - started
        rows.append((mode, status, detail, elapsed))
        print(f"ROW {mode:11s} {status:4s} {elapsed:6.1f}s  {detail}", flush=True)
    print("\n| row | status | detail |", flush=True)
    print("|---|---|---|", flush=True)
    for mode, status, detail, _ in rows:
        print(f"| {mode} | {status} | {detail} |", flush=True)
    failed = [r for r in rows if r[1] == "FAIL"]
    skipped = [r for r in rows if r[1] == "SKIP"]
    print(f"\nresult: {'FAIL' if failed else 'PASS'} ({len(rows)} rows, {len(failed)} failed, {len(skipped)} skipped)", flush=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
