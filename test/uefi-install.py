#!/usr/bin/env python3
"""Install BulbaOS in QEMU and boot the installed disk with the same UEFI NVRAM."""

import argparse
import hashlib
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


def b03_expected_hashes(iso, run_dir):
    """(uki_sha256 | None, initrd_sha256) for the installed UKI in the ISO (B03).

    Primary source is the /EFI/Linux/bulbaos-installed.efi file staged in
    the ISO tree, extracted with osirrox: those bytes are what the live
    installer copies to the ESP, so the whole-file hash returned for this
    source can be tied to the ESP copy over the serial shell. Fallback is
    the buildroot images copy (whole_file hash then None): mkiso re-signs
    the images/target UKI copies after staging, so their whole-file bytes
    differ from the ISO/ESP ones, but the embedded .initrd section that B03
    compares is identical across sources. Extraction runs objcopy on a
    copy in run_dir with an explicit output file - objcopy called without
    an output argument rewrites its input PE in place.
    """
    objcopy = shutil.which("objcopy")
    if objcopy is None:
        candidate = ROOT / "buildroot/output/host/bin/x86_64-linux-objcopy"
        if candidate.is_file():
            objcopy = str(candidate)
    if objcopy is None:
        raise RuntimeError("B03: host objcopy not found (PATH or buildroot/output/host/bin/x86_64-linux-objcopy)")
    uki = run_dir / "bulbaos-installed.efi"
    whole_file = True
    osirrox = shutil.which("osirrox")
    images_uki = ROOT / "buildroot/output/images/bulbaos-installed.efi"
    if osirrox is not None:
        subprocess.run(
            [osirrox, "-indev", str(iso), "-extract", "/EFI/Linux/bulbaos-installed.efi", str(uki)],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
    elif images_uki.is_file():
        shutil.copyfile(images_uki, uki)
        whole_file = False
    else:
        raise RuntimeError(
            "B03: no installed-UKI source (osirrox missing and " + str(images_uki) + " absent); cannot verify embedded .initrd"
        )
    uki.chmod(0o644)  # osirrox extracts read-only
    uki_hash = hashlib.sha256(uki.read_bytes()).hexdigest() if whole_file else None
    initrd = run_dir / "uki-initrd.img"
    subprocess.run(
        [objcopy, "-O", "binary", "--only-section=.initrd", str(uki), str(initrd)],
        check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    if initrd.stat().st_size == 0:
        raise RuntimeError(f"B03: objcopy extracted an empty .initrd section from {uki}")
    return uki_hash, hashlib.sha256(initrd.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--iso", type=Path, default=ROOT / "build/bulbaos.iso")
    parser.add_argument("--disk-size-gb", type=int, default=24)
    parser.add_argument("--install-timeout", type=int, default=1200)
    parser.add_argument("--bootloader", choices=("systemd-boot", "refind", "bulba-boot"), default="systemd-boot")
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
    iso_sha256 = hashlib.sha256()
    with iso.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            iso_sha256.update(chunk)
    iso_sha256 = iso_sha256.hexdigest()
    print(f"ISO: sha256={iso_sha256} path={iso}", flush=True)
    (run_dir / "iso.sha256").write_text(f"{iso_sha256}  {iso}\n")

    proc = sock = log = None
    try:
        uki_sha256, initrd_sha256 = b03_expected_hashes(iso, run_dir)
        print(f"B03: ISO installed UKI sha256={uki_sha256} embedded .initrd sha256={initrd_sha256}", flush=True)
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
                systemd-boot) test -f /mnt/esp/loader/entries/bulba.conf && test -f /mnt/esp/loader/entries/bulba-recovery.conf && grep -qx 'default bulba.conf' /mnt/esp/loader/loader.conf && grep -qx 'linux /EFI/Linux/bulbaos-recovery.efi' /mnt/esp/loader/entries/bulba-recovery.conf && test -s /mnt/esp/EFI/Linux/bulbaos-recovery.efi && ! grep -qE '^(initrd|options) ' /mnt/esp/loader/entries/bulba-recovery.conf ;;
                refind) test -f /mnt/esp/EFI/refind/refind.conf && test -f /mnt/esp/EFI/refind/refind_x64.efi && test -s /mnt/esp/EFI/Linux/bulbaos-recovery.efi && grep -q 'default_selection bulbaos.efi' /mnt/esp/EFI/refind/refind.conf && grep -q 'menuentry "BulbaOS recovery"' /mnt/esp/EFI/refind/refind.conf && grep -q 'loader /EFI/Linux/bulbaos-recovery.efi' /mnt/esp/EFI/refind/refind.conf && ! grep -q 'options' /mnt/esp/EFI/refind/refind.conf ;;
                bulba-boot) test -s /mnt/esp/EFI/BOOT/BOOTX64.EFI && test -s /mnt/esp/EFI/Linux/bulbaos.efi && test -s /mnt/esp/EFI/Linux/bulbaos-recovery.efi && test ! -e /mnt/esp/loader/loader.conf ;;
            esac &&
            test "$(stat -c %%a /mnt/check/usr/bin/sudo)" = 4755 &&
            umount /mnt/esp && umount /mnt/check/home && umount /mnt/check""" % args.bootloader,
            120,
        )
        # B03 tie-in: the UKI the installer copied to the ESP must be the
        # ISO UKI whose .initrd was hashed host-side above. Whole-file
        # sha256 over the serial shell (small output, no binary transfer).
        if uki_sha256 is not None:
            esp_text = run_command(
                sock,
                "mkdir -p /mnt/espchk && mount -o ro /dev/vda1 /mnt/espchk && sha256sum /mnt/espchk/EFI/Linux/bulbaos.efi && umount /mnt/espchk",
                120,
            )
            esp_match = re.search(r"([0-9a-f]{64})\s+/mnt/espchk/EFI/Linux/bulbaos\.efi", esp_text)
            if esp_match is None or esp_match.group(1) != uki_sha256:
                got = esp_match.group(1) if esp_match else None
                raise RuntimeError(f"B03: ESP UKI sha256 mismatch (serial={got} iso={uki_sha256})")
            print(f"B03: ESP UKI sha256 == ISO UKI sha256 == {uki_sha256}", flush=True)
        if args.bootloader == "bulba-boot":
            # B10 tie-in: the BOOTX64.EFI on the ESP must be byte-equal
            # to the bulba-boot.efi staged in the ISO tree (the file the
            # installer reads from /bulba/bootmnt/EFI/Linux/).
            bb_file = run_dir / "bulba-boot.efi"
            osirrox = shutil.which("osirrox")
            if osirrox is not None:
                subprocess.run(
                    [osirrox, "-indev", str(iso), "-extract", "/EFI/Linux/bulba-boot.efi", str(bb_file)],
                    check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                )
                bb_expected = hashlib.sha256(bb_file.read_bytes()).hexdigest()
            else:
                bb_src = ROOT / "boot/bulba-boot/target/x86_64-unknown-uefi/release/bulba-boot.efi"
                if not bb_src.is_file():
                    raise RuntimeError("B10: osirrox missing and host bulba-boot.efi absent; cannot verify ESP BOOTX64.EFI")
                bb_expected = hashlib.sha256(bb_src.read_bytes()).hexdigest()
            bb_text = run_command(
                sock,
                "mkdir -p /mnt/espbb && mount -o ro /dev/vda1 /mnt/espbb && sha256sum /mnt/espbb/EFI/BOOT/BOOTX64.EFI && umount /mnt/espbb",
                120,
            )
            bb_match = re.search(r"([0-9a-f]{64})\s+/mnt/espbb/EFI/BOOT/BOOTX64\.EFI", bb_text)
            if bb_match is None or bb_match.group(1) != bb_expected:
                got = bb_match.group(1) if bb_match else None
                raise RuntimeError(f"B10: ESP BOOTX64.EFI sha256 mismatch (serial={got} expected={bb_expected})")
            print(f"B10 PASS: ESP BOOTX64.EFI sha256 == ISO bulba-boot.efi sha256 == {bb_expected}", flush=True)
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
            SUDO sha256sum /boot/initramfs-linux.img 2>/dev/null | awk '{print $1}' > /tmp/initrd.hash; echo "$M:initrdhash=$(cat /tmp/initrd.hash)"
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
        needed = (b"entry=0", b"cmdline=0", b"failed=0", b"session=0", b"seatd=0", b"nm=0", b"wl=1", b"comp=0", b"shell=0", b"zen=0", f"initrdhash={initrd_sha256}".encode())
        missing = [item.decode() for item in needed if item not in report]
        if missing:
            raise RuntimeError("installed system checks failed: " + ", ".join(missing) + "\n" + report[-2500:].decode("utf-8", "replace"))
        print(f"B03 PASS: installed /boot/initramfs-linux.img sha256 == embedded .initrd sha256 == {initrd_sha256}", flush=True)
        run_command(sock, "cat /proc/cmdline; systemctl --failed --no-legend --no-pager; free -m; zen --version", 60)
        print(f"PASS: live install and persistent-NVRAM installed boot ({args.bootloader})", flush=True)

        if args.bootloader == "bulba-boot":
            # B10 recovery selection is NOT gated here: bulba-boot
            # recovery needs R held through firmware key-repeat for
            # ~1.5 s during its 1200 ms GOP menu window
            # (boot/bulba-boot/src/logic.rs RecoveryHold; a recovery
            # scan-code key selects immediately). This serial harness
            # has no keyboard input path to hold R in that window, so
            # the gate proves the normal installed boot only.
            # Selection preference is code-read evidence:
            # logic.rs sort_entries puts bulbaos.efi first among
            # non-recovery names and bulbaos-recovery.efi last, and
            # MenuState starts at index 0.
            stop_vm(proc, sock, log)
            proc = sock = log = None
            print("SKIP: bulba-boot hold-R recovery selection (not scriptable via serial; code-read only)", flush=True)
            return 0

        # B07: prove the recovery entry boots and its password gate works.
        # Switch the boot default on the ESP from the running installed
        # system (bulba + sudo over the serial shell): systemd-boot via
        # loader.conf `default`, rEFInd via `default_selection`
        # (documented in the shipped sample refind.conf). Root stays
        # locked; rescue.service runs bulba-recovery-gate.sh, which
        # prompts for a wheel user's password (max 3 attempts, read -s)
        # and only then execs a root shell. Below: one wrong password
        # must fail with no shell, the harness password must unlock a
        # uid=0 shell, and neither password may echo to the serial log.
        # ESP is mounted umask=0077 at /boot/efi in the installed system
        # (fstab), so every ESP read/write here goes through sudo and the
        # existing mount is reused; /tmp/espcheck is only a fallback mount
        # if /boot/efi is not the ESP (avoid double-mounting the vfat ESP).
        # systemd-boot `default` is a glob matched against the entry id
        # including the .conf suffix (loader.conf(5)), hence
        # bulba-recovery.conf below; the installer's own `default bulba.conf`
        # line is left as installed until this test switches it.
        if args.bootloader == "systemd-boot":
            switch_chain = (
                "SUDO grep -qx 'default bulba.conf' \"$ESP/loader/loader.conf\" && "
                "SUDO test -f \"$ESP/loader/entries/bulba-recovery.conf\" && "
                "SUDO grep -qx 'linux /EFI/Linux/bulbaos-recovery.efi' \"$ESP/loader/entries/bulba-recovery.conf\" && "
                "! SUDO grep -qE '^(initrd|options) ' \"$ESP/loader/entries/bulba-recovery.conf\" && "
                "SUDO sed -i 's/^default bulba\\.conf$/default bulba-recovery.conf/' \"$ESP/loader/loader.conf\" && "
                "SUDO grep -qx 'default bulba-recovery.conf' \"$ESP/loader/loader.conf\""
            )
        else:
            # Stage the appended line in /tmp first: piping it into
            # `SUDO tee` loses it, because SUDO feeds the password to
            # `sudo -S` on stdin and tee then inherits that spent pipe.
            switch_chain = (
                "SUDO grep -q 'menuentry \"BulbaOS recovery\"' \"$ESP/EFI/refind/refind.conf\" && "
                "SUDO grep -q 'loader /EFI/Linux/bulbaos-recovery.efi' \"$ESP/EFI/refind/refind.conf\" && "
                "printf '%s\\n' 'default_selection \"BulbaOS recovery\"' > /tmp/refind-default && "
                "SUDO sh -c 'cat /tmp/refind-default >> \"$1\" && cat /tmp/refind-default >> \"$2\"' _ \"$ESP/EFI/refind/refind.conf\" \"$ESP/EFI/BOOT/refind.conf\" && "
                "SUDO grep -q 'default_selection \"BulbaOS recovery\"' \"$ESP/EFI/refind/refind.conf\" && "
                "SUDO grep -q 'default_selection \"BulbaOS recovery\"' \"$ESP/EFI/BOOT/refind.conf\""
            )
        run_command(
            sock,
            "SUDO() { printf '%s\\n' '" + PASSWORD + "' | sudo -S \"$@\"; }\n"
            "ESP=/boot/efi; MOUNTED=0; "
            "SUDO test -s \"$ESP/EFI/Linux/bulbaos-recovery.efi\" || { ESP=/tmp/espcheck; SUDO mkdir -p \"$ESP\" && SUDO mount -o rw /dev/vda1 \"$ESP\" && MOUNTED=1; }; "
            + switch_chain + " && { [ \"$MOUNTED\" = 0 ] || SUDO umount \"$ESP\"; } && sync",
            120,
        )
        stop_vm(proc, sock, log)
        proc = sock = log = None

        proc, sock, log = start_vm(run_dir, "recovery", disk, vars_file)
        # Recovery gate prompt on the serial console proves rescue.target
        # reached bulba-recovery-gate.sh (root stays locked; the gate
        # verifies a wheel password with read -s, so passwords never echo).
        wrong_password = "wrong-token"
        output, hit = read_until(sock, [b"BulbaOS recovery password:"], time.monotonic() + 180)
        if hit is None:
            raise RuntimeError("recovery boot: no recovery gate prompt on serial\n" + output[-4000:].decode("utf-8", "replace"))
        # One wrong password: failure line, next prompt, and no shell.
        sock.sendall((wrong_password + "\n").encode())
        output, hit = read_until(sock, [b"BulbaOS recovery password:"], time.monotonic() + 60)
        if hit is None or b"authentication failure (attempt 1/3)" not in output:
            raise RuntimeError("recovery boot: wrong password did not fail (attempt 1/3) on serial\n" + output[-4000:].decode("utf-8", "replace"))
        if b"shell unlocked" in output or b"bulba-recovery#" in output or b"uid=0(root)" in output:
            raise RuntimeError("recovery boot: wrong password yielded a shell on serial\n" + output[-4000:].decode("utf-8", "replace"))
        # Correct harness (wheel) password unlocks the root rescue shell.
        sock.sendall((PASSWORD + "\n").encode())
        output, hit = read_until(sock, [b"bulba-recovery# "], time.monotonic() + 60)
        if hit is None or b"shell unlocked" not in output:
            raise RuntimeError("recovery boot: correct password did not unlock shell on serial\n" + output[-4000:].decode("utf-8", "replace"))
        id_output = run_command(sock, "id", 60)
        if "uid=0(root)" not in id_output:
            raise RuntimeError("recovery boot: rescue shell id is not uid=0(root)\n" + id_output[-2000:])
        # Power off from the rescue shell: systemctl may lack a scope bus
        # in rescue.target, so fall through to busybox poweroff (reboot
        # syscall) and finally the sysrq poweroff (kernel.sysrq=1).
        sock.sendall(b"sync; systemctl poweroff; sync; busybox poweroff; sync; echo o > /proc/sysrq-trigger\n")
        try:
            rc = proc.wait(timeout=60)
        except subprocess.TimeoutExpired:
            raise RuntimeError("recovery boot: poweroff from rescue shell timed out")
        sock.close()
        log.close()
        sock = log = None
        if rc != 0:
            raise RuntimeError(f"recovery boot: poweroff exited {rc}")
        # Neither password may appear in the recovery serial log (read -s).
        serial_log = (run_dir / "recovery.serial.log").read_bytes()
        echoed = serial_log.count(PASSWORD.encode()) + serial_log.count(wrong_password.encode())
        proc = None
        if echoed:
            raise RuntimeError(f"recovery boot: password echoed to recovery serial log ({echoed} occurrences)")
        print("PASS: recovery entry reached gate prompt, wrong password rejected with no shell, correct password unlocked uid=0(root) shell, clean poweroff; recovery serial password occurrences=0", flush=True)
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
