# live-loader-default i1 (general) — implementer report

Agent: i1
Status: PASS
Evidence: bash -n post-build/mkiso/mkiso-uefi OK3/3 whole-line grep default bulba scripts/ 0 matches (NO_BARE_DEFAULT_BULBA:PASS) only hit post-build:95 default bulba.conf; git diff post-build 1 file +1/-1. ISO rebuilt osirrox extract /bulba/rootfs.squashfs unsquashfs -cat boot/loader/loader.conf = default bulba.conf/timeout1 grep -qx PASS bare default bulba absent PASS. Gate python3 test/uefi-install.py --bootloader systemd-boot exit0 B03 PASS PASS live install+persistent-NVRAM (systemd-boot) PASS recovery rescue mode Artifacts bulba-uefi-test-jhln6sgh.
Report grep all scripts exactly one live loader.conf writer:
post-build:94-97 yes $TARGET/boot/loader/loader.conf FIXED default bulba→bulba.conf (exact entry id incl .conf same installed bulba-install:338 entries dir still empty timeout1 unchanged no other behaviour)
mkiso.sh no (GRUB grub.cfg set default=0 :85-103) untouched
mkiso-uefi.sh no (ESP bulba-boot BOOTX64+UKIs :80-95) untouched
test/uefi-install.py untouched no live-ESP default assertion (default bulba.conf checks :215,:291 target installed ESP already correct).
Rebuild note make iso failed pre-existing configure step (patches/buildroot/0005-plymouth.patch neither applies nor reverse-applies plymouth package already present tree buildroot/.config intact). Ran remaining Makefile recipe steps verbatim order cargo bulb (make bulb OK) host-finalize OK build-de-target OK make -C buildroot base OK (reran post-build TARGET loader.conf verified) mkinitramfs OK mkiso OK (bulbaos.iso1.8G signed+verified). Standard ISO boot path GRUB loader.conf extracted inside rootfs.squashfs boot/loader/loader.conf file post-build writes.
Risks: (1) Buildroot-generated buildroot/output/images/efi-part/loader/loader.conf still default buildroot vs entry buildroot.conf (upstream generator not scripts/ writer outside partition flag Buildroot-side follow-up if efi-part ever booted directly). (2) make iso configure patch check broken pre-existing (Makefile/patches outside partition) MANAGER QUEUE follow-up task. (3) Concurrent uncommitted changes other agents tree (de/ installer/ test/ boot/) only post-build mine no git ops.
