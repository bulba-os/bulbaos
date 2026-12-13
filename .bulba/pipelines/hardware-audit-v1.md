# hardware-coverage-audit v1 — claims against code evidence file line accuracy

PASS rows substance verified independently:
- DRM_XE absent kernel/config:7190 # CONFIG_DRM_XE is not set (WT=HEAD) xe.ko.zst count0 target modules (only xen-* false hits) xe_dri.so absent target/lib/firmware/xe=10 files HARDWARE:25 correct.
- MT7925 absent kernel/config:4122-4123 MT7925E/U not set no mt7925e.ko.zst HARDWARE:36 correct.
- P-state/microcode kernel/config:753 INTEL_PSTATE=y :755 AMD_PSTATE=y :757 UT=m :499 MICROCODE=y amd-ucode/=6 bins+README.zst intel-ucode dir count0 HARDWARE:20-23 correct.
- Firmware counts (type f) iwlwifi194 amdgpu677 xe10 i915126 mediatek120 radeon247 intel total384 all exact HARDWARE:69-76.
- Mesa/modules target/usr/lib/libvulkan_nouveau.so present ICD points to it iris_dri.so/radeonsi_dri.so present nouveau.ko.zst/i915.ko.zst/amdgpu.ko.zst present HARDWARE:24-30 correct.
- SOF firmware find firmware -iname '*sof*'=13 mediatek entries (sof-mt8186/8188/8195+5 tplg.zst)+1 qcom no intel/sof* HARDWARE:52 correct driver present (kernel/config:7865+).
- Defconfig selects HEAD LINUX_FIRMWARE_XE=y:129 MEDIATEK_MT7925=y:141 18 LINUX_FIRMWARE grep hits HARDWARE:25,36,82-99 correct.
- Userspace gaps type-f bluetoothctl0 rfkill binary0 bluetoothd1 mkfs.xfs/fsck.xfs0 (naive find hits only kernel/net/rfkill/ dir) HARDWARE:39,47 correct.
- hw-prune overlay/usr/bin/bulba-hw-prune:45-47 wifi=none rm -rf …/mediatek …/intel/iwlwifi …/intel/ibt no rtlwifi file 194 top-level iwlwifi symlinks would dangle HARDWARE:129-132 correct.
- Suspend/cmdline scripts/build-uki.sh:107,108,117 mem_sleep_default=deep scripts/mkiso-uefi.sh:31 no mem_sleep both+nowatchdog vs kernel/config:5714 WATCHDOG=y HARDWARE:60,66 correct.
- NM+networkd both enabled HEAD config/bulba_defconfig:103 NETWORKD=y :155 NETWORK_MANAGER=y Substance HARDWARE:133-135 correct.

FAIL rows:
- HARDWARE:7 claims4384 *.ko.zst own find target/usr/lib/modules -name '*.ko.zst'=5681 auditor own /tmp/opencode/audit_raw.txt:980 total_ko=5681 Header count wrong audit time too not drift.
- HARDWARE:22 defconfig:128 AMD_UCODE HEAD/raw:127 (128=I915) HARDWARE:134 defconfig:104-105 networkd HEAD/raw:103 (104=RESOLVED105=HWDB) Both verified via git show HEAD:config/bulba_defconfig+audit_raw:820,830 Transcription errors XE:129/MT7925:141/NM:155 refs same pages HEAD-correct pinning internally inconsistent.
Drift noted (not counted audit failure pin must not read as current WT truth) WT config/bulba_defconfig uncommitted +BR2_PACKAGE_NFTABLES=y:48 shifting later lines+1 (XE now:130 MT7925:142 NM:156 WT) Nouveau blacklist at HEAD-tracked overlay absent (git grep HEAD overlay/ empty only overlay/etc/modprobe.d/nvidia.conf:1-2 modeset/fbdev) claim passes pin But WT drift adds untracked overlay/etc/modprobe.d/bulba-nvidia.conf:8 blacklist nouveau built target already contains target/etc/modprobe.d/bulba-nvidia.conf:1 blacklist nouveau (mtime2026-11-30 predates audit_raw11:43) HARDWARE:122-125 "first binder wins silently" unproven/false target image auditor only read nvidia.conf.

Agent: v1
Status: ISSUES
Evidence: own greps/finds/git-show — kernel symbols (DRM_XE/MT7925E-U/PSTATE/MICROCODE/WATCHDOG/FORCE_PROBE) firmware type-f counts (7 dirs) module finds (xe0 nouveau/iris/radeonsi present) SOF find (13 mediatek+1 qcom) intel-ucode0 defconfig HEAD lines103/127/129/141/155+WT diff bluetoothctl/rfkill/mkfs.xfs type-f finds (0/0/0 bluetoothd1) bulba-hw-prune full read (58 lines) modprobe greps (HEAD empty WT/target blacklist found) cmdline greps build-uki:107,108,117 vs mkiso-uefi:31 Result14 row-groups PASS3 defects FAIL below Skipped hardware measurements+rebuild (read-only no hardware target gitignored build output).
Issues: 1 HARDWARE:7 ko.zst count4384 wrong actual5681 (own find+audit_raw total_ko=5681) Fix header count or state counting method. 2 HARDWARE:22,134 defconfig line refs wrong HEAD pin AMD_UCODE:127 not:128 SYSTEMD_NETWORKD:103 not:104-105 Substance (both selected/enabled) unaffected. 3 HARDWARE:122-125 "no nouveau blacklist/first binder wins" holds only HEAD-tracked overlay nvidia.conf target/etc/modprobe.d/bulba-nvidia.conf:1 blacklists nouveau WT overlay same:8 (untracked) Qualify claim HEAD source or correct target re-check after concurrent hw-gaps work lands.
