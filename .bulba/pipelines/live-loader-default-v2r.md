# live-loader-default reverify v2 — behaviour under entry rename glob fallback

- Standard ISO mkiso:110-111 GRUB set default=0 ISO9660 boot/grub/grub.cfg :106 mksquashfs passive :120-121 GRUB loads ISO /boot/vmlinuz-linux+initrd rootfs /boot/loader never read.
- UEFI ISO mkiso-uefi:84-88 ESP only BOOTX64+3 UKIs \EFI\Linux no loader/ bulba-boot main:30,153-165 enumerates \EFI\Linux\*.efi logic:107-131 filters .efi/sorts zero loader hits boot/bulba-boot/src/.
- Installed bulba-install:272-277 extracts squashfs $TARGET (@root) mounts ESP $TARGET/boot/efi :326 BOOT=$TARGET/boot/efi shadows rootfs ESP loader/loader.conf (default bulba.conf:360-361)+entries (:368,:374) written:355-374 binary copied:358-359 ESP unmounted:530 NVRAM:546 INSTALL_DONE:550. No bootable installed system before:374 pre-removal rootfs copy landed @root never ESP removal cannot regress first boot/interrupted install. rEFInd/bulba-boot branches (:376-411) write no loader tree test:217 asserts absence bulba-boot :215,:336 assert installed-ESP default bulba.conf prior ISSUE2 literal tie exists consumed path ISSUE1 resolved removal re-scoping.
- Stale TARGET post-build:95 rm -rf "$TARGET/boot/loader" required incremental Buildroot builds (no target clean) old writer file persist mkiso:106 squashfs despite writer removal.
- Binary retention post-build:90-94 (also mkiso:57) copies systemd-bootx64.efi usr/lib/systemd/boot/efi/ consumed bulba-install:110 pre-check+:356-359 ESP copy sign-secureboot:122 required-file+:407 signing loop untouched removal.
- Residual pre-existing not change buildroot/output/images/efi-part/loader/loader.conf (default buildroot) zero scripts copy efi-part/loader ESP/ISO staging.

Agent: v2
Status: PASS
Evidence: bash -n post-build/mkiso/mkiso-uefi/bulba-install/sign-secureboot 5/5 OK repo sweep boot/loader|loader.conf|loader/entries (excl build/buildroot/.bulba) hits only post-build:95 rm bulba-install:355-374 ESP writes test:215,336 installed-ESP asserts 0 rootfs consumers grep loader boot/bulba-boot/src/ 0 unsquashfs -cat rootfs.squashfs boot/loader/loader.conf rc2 absent squashfs /boot bzImage+initramfs only usr/lib/systemd/boot/efi/systemd-bootx64.efi present buildroot/output/target/boot/loader absent binary142016B present git diff post-build writer block replaced rm -rf only (+comment) binary copy kept:90-94.
Issues: none
