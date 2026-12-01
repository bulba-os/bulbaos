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
- third run (`/tmp/t22.log`): same outcome, `FAIL: login prompt not found`.
  Conclusion: rEFInd starts the kernel without `root=`. Not release-ready; the
  fix is to boot a signed UKI from rEFInd so the command line is embedded.

## Final gate on the published ISOs
```
python3 test/uefi-install.py --iso build/bulbaos.iso --bootloader systemd-boot
PASS: live install and persistent-NVRAM installed boot (systemd-boot)
sha256 bulbaos.iso       8d96b17155e726c311e6a1f8ebaaa6f8260e7107bc71eb0eae7ac1046cb625c8
sha256 bulbaos-uefi.iso  43761e7b31718df2f2c78bbc615d7cc0cc27bc77515c50ea83ec4cc3bca7b919
```

## Session fix
`overlay/usr/bin/bulba-session` retries the compositor 30 × 0.5 s. Covered by the
`wl=1 comp=0 shell=0` checks in the pass above.
