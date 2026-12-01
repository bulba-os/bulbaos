# Verify

## systemd-boot install, end to end
```
python3 test/uefi-install.py --iso build/bulbaos.iso --bootloader systemd-boot
PASS: live install and persistent-NVRAM installed boot (systemd-boot)
```
Checks passed inside the booted install: `entry=0 cmdline=0 failed=0 session=0
seatd=0 nm=0 wl=1 comp=0 shell=0 zen=0`.

## rEFInd install
```
python3 test/uefi-install.py --iso build/bulbaos.iso --bootloader refind
```
History on this branch (`/tmp/t20.log`, `/tmp/t21.log`):
- first run: firmware entry pointed at `\EFI\BOOT\BOOTX64.EFI`, rEFInd printed
  `Configuration file 'refind.conf' missing!` → config now copied next to it.
- second run: entry boots `\EFI\refind\refind_x64.efi`, rEFInd starts
  `vmlinuz-linux` but the kernel receives only `initrd=...`, so it never mounts
  root. Fix under test: initrd path moved inside `options`.
- current run: `/tmp/t22.log` (result appended when it finishes).

## Session fix
`overlay/usr/bin/bulba-session` retries the compositor 30 × 0.5 s. Covered by the
`wl=1 comp=0 shell=0` checks in the pass above.
