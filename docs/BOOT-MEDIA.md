# Boot media

One hybrid image, `build/bulbaos.iso`, carries both firmware paths:
El Torito BIOS (`/boot/grub/i386-pc/eltorito.img`) and UEFI
(`/efi.img`). Every EFI artifact inside is signed with the BulbaOS db
key: the three ESP loaders, `bulba-boot.efi`, both UKIs and the kernel.

| path | how it was run | result |
|---|---|---|
| BIOS legacy | SeaBIOS, El Torito BIOS entry | PASS: live shell |
| UEFI | OVMF, El Torito UEFI entry | PASS: live shell |
| UEFI Secure Boot | OVMF secboot, q35+SMM, PK/KEK/db enrolled | BLOCKED: signed GRUB runs, then refuses the unsigned live initrd |
| Ventoy BIOS+UEFI | `test/ventoy-boot.py` | PASS: both modes reach live |
| layout + signatures | xorriso; sbverify vs `keys/db.crt` | PASS: BIOS+UEFI entries, 7/7 artifacts |

The rows come from `test/boot-media.py`; SKIP is never a boot.

## Secure Boot

Firmware trusts this image only after the BulbaOS PK, KEK and db are
enrolled once per machine (`keys/*.auth`, or the firmware key UI).
There is no Microsoft shim by design, so stock firmware holding only
the Microsoft keys refuses it.

With our keys enrolled, OVMF enforces Secure Boot and starts the signed
GRUB, but GRUB's shim_lock verifier then refuses the unsigned live
initramfs without a shim. The hybrid live ISO reaches no session under
Secure Boot; the installed system boots signed UKIs through signed
bootloaders and is the Secure Boot path.

In-guest enrollment (`bulba-secureboot-enroll`) is unusable in OVMF:
writing `PK.auth` through efivarfs returns EINVAL, so the QEMU row
enrolls the certs into the OVMF varstore host-side (`virt-fw-vars`).

## BIOS fallback and Ventoy

SeaBIOS boots the same image from the El Torito BIOS entry, so
machines without UEFI still reach the live system. Ventoy copies the
ISO to its USB filesystem and chainloads it; both its BIOS and UEFI
modes reach live.
