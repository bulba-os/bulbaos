# BulbaOS hardware coverage audit (agent i1)

Scope: exhaustive per device class, evidence from THIS repo only:
`kernel/config` (12415 lines, sha256 d7b16e55), `kernel/linux-7.3.6/.config`,
`config/bulba_defconfig` (192 lines), `config/bulba_v3_defconfig`,
`config/bulba_minimal_defconfig`, `buildroot/output/target/` (3.0G tree,
4384 `*.ko.zst` under usr/lib/modules/7.3.6-bulba, 832M firmware),
`overlay/`, `scripts/`, `nvidia/`.
Verdicts: supported / partial / absent. Counts use `find -type f`
unless noted "walk" (files+symlinks+dirs walked recursively).

## Matrix

| Class | Device family | Verdict | Evidence |
|---|---|---|---|
| 1 CPU | x86-64 baseline kernel | supported | kernel/config:377 CONFIG_X86_64=y; X86_MINIMUM_CPU_FAMILY=64 in Processor section (kernel/config ~453); no MCORE2/GENERIC_CPU/MATOM subarch symbol set |
| 1 CPU | x86-64 baseline userspace | supported | config/bulba_defconfig:1 BR2_x86_64=y, no BR2_TARGET_OPTIMIZATION; readelf on target/usr/bin/busybox: "x86 ISA needed: x86-64-baseline", "x86-64-v2 used" |
| 1 CPU | x86-64-v2/v3/v4 runtime selection | partial | overlay/usr/bin/bulba-hwdetect:10-12 detects isa=v4/v3/v2 from /proc/cpuinfo flags, written by overlay/etc/systemd/system/bulba-hw.service:7 and installer/bulba-install.sh:562-563; grep shows NO consumer of `isa=` anywhere (only hwdetect itself + hw-prune reading hardware.conf). Detection only, binaries stay baseline |
| 1 CPU | x86-64-v3 image variant | partial | config/bulba_v3_defconfig:82 `-march=x86-64-v3 -mtune=generic` exists as separate defconfig; main defconfig does not select it |
| 1 CPU | intel_pstate / amd-pstate | supported | kernel/config:753 CONFIG_X86_INTEL_PSTATE=y, :755 CONFIG_X86_AMD_PSTATE=y, :757 AMD_PSTATE_UT=m; cmdline amd_pstate=active scripts/build-uki.sh:107-108, scripts/mkiso-uefi.sh:31; overlay/usr/bin/bulba-power:29-35 writes EPP + intel_pstate/no_turbo |
| 1 CPU | cpufreq governors | supported | kernel/config:735 CPU_FREQ=y, :742 DEFAULT_GOV_SCHEDUTIL=y, :743-748 PERFORMANCE/POWERSAVE/USERSPACE/ONDEMAND/CONSERVATIVE/SCHEDUTIL=y; acpi-cpufreq.ko.zst target cpufreq dir |
| 1 CPU | Microcode AMD | supported | kernel/config:499 CONFIG_MICROCODE=y; config/bulba_defconfig:128 LINUX_FIRMWARE_AMD_UCODE=y; target/lib/firmware/amd-ucode/ = 6 bins (microcode_amd{,_fam15h,_fam16h,_fam17h,_fam19h,_fam1ah}.bin) + README |
| 1 CPU | Microcode Intel | absent | No intel-ucode dir in target/lib/firmware (find=0); no LINUX_FIRMWARE_INTEL_UCODE in bulba_defconfig; buildroot/output/images/intel/ (153 files) is Bluetooth ibt-* staging, not ucode |
| 2 GPU | Intel i915 (GL) | supported | kernel/config:7109 DRM_I915=m; target i915.ko.zst; target/usr/lib/dri/iris_dri.so + i915_dri.so; fw i915=126 files; kernel/config:7550 SND_HDA_I915=y |
| 2 GPU | Intel Xe (Arc/Lunar/Arrow iGPU+dGPU) | absent | kernel/config:7190 "# CONFIG_DRM_XE is not set" (same in linux-7.3.6/.config:7190); no xe.ko.zst (drm dir has no xe/), no xe_dri.so in target/usr/lib/dri; BUT config/bulba_defconfig:129 LINUX_FIRMWARE_XE=y and target/lib/firmware/xe=10 files (bmg/lnl/nvl/ptl guc+huc+gsc) ship without driver/userland |
| 2 GPU | AMD amdgpu + radeon | supported | kernel/config:7064 DRM_AMDGPU=m (:7065-66 SI/CIK=y), :7151 DRM_RADEON=m; amdgpu.ko.zst + radeon.ko.zst; radeonsi_dri.so; libvulkan_radeon.so + radeon_icd.x86_64.json; fw amdgpu=677, radeon=247 files; defconfig:77 RADEONSI, :81 VULKAN AMD |
| 2 GPU | NVIDIA NVK (nouveau) | supported | kernel/config:7128 DRM_NOUVEAU=m; nouveau.ko.zst target; target/usr/lib/libvulkan_nouveau.so VERIFIED PRESENT (1 file) + nouveau_icd.x86_64.json -> /usr/lib/libvulkan_nouveau.so; nouveau_dri.so; config/bulba_defconfig:83 MESA3D_VULKAN_DRIVER_NOUVEAU=y |
| 2 GPU | NVIDIA proprietary 620 open | supported | config/bulba_defconfig:90-95 NVIDIA_DRIVER/MODULE/CUDA/OPENCL/CUDA_PROGS=y; source nvidia/NVIDIA-Linux-x86_64-620.73.04.run (549727763 bytes); target usr/lib/modules/7.3.6-bulba/updates/{nvidia,nvidia-drm,nvidia-modeset,nvidia-uvm}.ko.zst; libGLX_nvidia.so.620.73.04, libEGL_nvidia.so.620.73.04; nvidia_icd.json; scripts/build-uki.sh:107-108 `nvidia-drm.modeset=1`; overlay/etc/modprobe.d/nvidia.conf:1-2 modeset=1 fbdev=1 |
| 2 GPU | Hybrid / switcheroo / PRIME | partial | overlay/usr/bin/prime-run:5-9 exports __NV_PRIME_RENDER_OFFLOAD/__VK_LAYER_NV_optimus if /dev/nvidiactl else DRI_PRIME=1; hwdetect lists all GPUs (gpus=); NO switcherooctl in target (find=0), no vga_switcheroo handling in repo grep. Manual prime-run only |
| 2 GPU | VM virtio / lavapipe | supported | kernel/config:7185 DRM_VIRTIO_GPU=y (builtin, no ko); virtio_gpu_dri.so; libvulkan_lvp.so + lvp_icd.x86_64.json (lavapipe); config/bulba_defconfig:159 VIRGL=y, :80 SWRAST; DRM_BOCHS=y :7169, DRM_QXL=m :7150. No virtio Vulkan ICD (virtio_icd=0) |
| 3 Wi-Fi | cfg80211/mac80211 stack | supported | kernel/config:2171 CFG80211=m, :2180 MAC80211=m; wpa_supplicant + NetworkManager in target; iwd absent (find usr/bin/iwd=0) - wpa_supplicant path only |
| 3 Wi-Fi | Intel iwlwifi | supported | kernel/config:4056 IWLWIFI=m; iwlwifi.ko.zst + iwlmvm.ko.zst; fw intel/iwlwifi=194 files (+194 top-level symlinks); defconfig:131-134 selects only 9XXX/6E/7/QUZ (see drift risk) |
| 3 Wi-Fi | Broadcom brcmfmac | supported | kernel/config:4025 BRCMFMAC=m, :4028-4030 SDIO/USB/PCIE=y; brcmfmac ko present; fw brcm=56 files find (118 walk incl symlinks) |
| 3 Wi-Fi | Qualcomm ath10k/ath11k/ath12k | supported | kernel/config:3964 ATH10K=m (PCI/SDIO/USB=m :3966-68), :3976 ATH11K=m (PCI=m :3978), :3984 ATH12K=m; ath10k_pci/ath11k_pci.ko.zst present; fw ath10k=46, ath11k=85, ath12k=19 files; defconfig:135-136 selects only QCA9377 + WCN6855 |
| 3 Wi-Fi | MediaTek mt76 MT7921/22 | supported | kernel/config:4095+ MT76_CORE/USB/SDIO=m series, :4117-4120 MT7921_COMMON/E/S/U=m, :4121 MT7996E=m; mt7921e.ko.zst present; fw mediatek=120 files |
| 3 Wi-Fi | MediaTek MT7925 | absent | kernel/config:4122 "# CONFIG_MT7925E is not set", :4123 MT7925U not set; no mt7925e.ko.zst; yet fw mediatek/mt7925=4 files present and defconfig:141 LINUX_FIRMWARE_MEDIATEK_MT7925=y |
| 3 Wi-Fi | Realtek rtlwifi/rtw88/rtw89 | supported | kernel/config:4181 RTLWIFI=m, :4191 RTW88=m, :4220 RTW89=m (8852A/B/C sub-chips :4223-4234); rtw88_core/rtw89_core.ko.zst; fw rtlwifi=38, rtw88=12, rtw89=19 files; defconfig:137-138 RTW88/RTW89 fw |
| 4 Bluetooth | btusb Intel/BCM/Atheros/Realtek/MediaTek/Qualcomm | supported | kernel/config:2090 BT=m, :2115 BT_HCIBTUSB=m; modules btusb/btintel/btbcm/ath3k/btrtl/btqca/btmtk* .ko.zst all present (drivers/bluetooth/ listing); fw intel/ibt-*=126, brcm/*.hcd in brcm dir, mediatek BT_RAM_CODE_* files, rtl_bt=34 files, qca=145 files |
| 4 Bluetooth | BlueZ userspace | partial | defconfig:117 BR2_PACKAGE_BLUEZ5_UTILS=y; target usr/libexec/bluetooth/bluetoothd=1, bluetooth.service present; BUT bluetoothctl absent (0 files), rfkill absent (0) - no CLI pairing/RF-kill tooling in target |
| 5 Ethernet | e1000/e1000e/igc/igb/ixgbe/r8169 | supported | kernel/config:3432 E1000=m, :3433 E1000E=m, :3435 IGB=m, :3439 IXGBE=m, :3455 IGC=m, :3583 R8169=m; e1000e/igc/r8169.ko.zst present; rtl_nic fw dir present in target/lib/firmware |
| 5 Ethernet | virtio_net + insmod service equivalent | supported | kernel/config:3240 VIRTIO_NET=m; virtio_net.ko.zst present; overlay/etc/modules-load.d/90-bulba-net.conf = "virtio_net" (systemd-modules-load, not insmod service) |
| 5 Ethernet | USB RTL8152/8150 | supported | kernel/config:3879 USB_RTL8150=m, :3880 USB_RTL8152=m; r8152.ko.zst + usbnet.ko.zst present. Out-of-tree r8168 absent (not needed, r8169 in-tree) |
| 6 Storage | NVMe / SATA AHCI / SCSI / virtio-blk | supported | kernel/config:2744 BLK_DEV_NVME=y, :3003 SATA_AHCI=y, :2849 SCSI=y, :2857 BLK_DEV_SD=y, :2730 VIRTIO_BLK=y - all builtin (=y, no module needed; ahci_platform/nvme-auth modules also present) |
| 6 Storage | USB xHCI/EHCI/OHCI | supported | kernel/config:8518 USB_XHCI_HCD=y (:8520 XHCI_PCI=y), :8524 EHCI=y, :8533 OHCI=y - builtin |
| 6 Storage | SD/MMC host | supported | kernel/config:8913 MMC=m, :8924 MMC_SDHCI=m, :8927 MMC_SDHCI_PCI=m; sdhci-pci.ko.zst present |
| 6 Storage | Filesystems btrfs/ext4/xfs/vfat/exfat/ntfs3 | supported (kernel) | kernel/config:11048 BTRFS_FS=y, :11012 EXT4_FS=y, :11025 XFS_FS=m, :11136 VFAT_FS=y, :11140 EXFAT_FS=m, :11143 NTFS3_FS=m (+LZ/Xpress :11145) - ntfs3 YES; F2FS=m :11055 |
| 6 Storage | Filesystem tools | partial | mkfs.btrfs=1, mkfs.ext4=1, mkfs.vfat=1, fsck.btrfs=1 in target usr/sbin/bin; mkfs.xfs=0, fsck.xfs=0 (XFS mountable, not creatable/repairable); mkntfs=0, mount.ntfs*=0 (no ntfs-3g tools; kernel ntfs3 only) |
| 7 Audio | HDA Intel/AMD generic codecs | supported | kernel/config:7489 SND_HDA=m, :7498 SND_HDA_INTEL=m, codec family :7501-7528 (Analog/Sigmatel/VIA/Conexant/CA0132/Cmedia/Realtek ALCxxx/Cirrus/CS42xx) =m, :7512 GENERIC=m; snd-hda-intel.ko.zst present |
| 7 Audio | HDMI/DP audio | supported | kernel/config:7529 SND_HDA_CODEC_HDMI=m (+GENERIC/SIMPLE/INTEL/NVIDIA/ATI variants :7530-7537); snd-hda-codec-hdmi.ko.zst present |
| 7 Audio | USB audio | supported | kernel/config:7560 SND_USB_AUDIO=m; snd-usb-audio.ko.zst present |
| 7 Audio | Intel SOF (DSP) driver | supported | kernel/config:7872 SND_SOC_SOF=m, :7885 SND_SOC_SOF_INTEL_TOPLEVEL=y, :7865-7926 full PCI/ACPI/HDA/SoundWire series; modules snd-sof-pci-intel-{tgl,mtl,lnl,...}.ko.zst + snd-sof-intel-hda*.ko.zst present in target |
| 7 Audio | Intel SOF firmware + topologies | absent | find target/lib/firmware -iname '*sof*': only mediatek/sof* (13 entries, sof-mt8186/8195/8188 .ri/.ldc) + mediatek/sof-tplg (5 .tplg) + 1 qcom .bin; NO intel/sof*, NO sof-*.toml, tplg total=5 (all MediaTek). Modern Intel I2S/SoundWire laptops: driver present, firmware missing |
| 7 Audio | PipeWire/WirePlumber/ALSA stack | supported | defconfig:108-114 ALSA_LIB/UTILS/PLUGINS + PIPEWIRE + PIPEWIRE_V4L2; target usr/bin/{pipewire,pipewire-pulse,wireplumber,wpctl}, 214 systemd services incl pipewire/wireplumber; overlay/etc/wireplumber/*, pipewire/*.conf.d |
| 8 Input | USB HID / generic HID | supported | kernel/config:8285 HID=y, :8289 HID_GENERIC=y, :8484 USB_HID=y; HID family 169 enabled symbols counted (:8295-8440s A4Tech..Xbox etc) |
| 8 Input | I2C-HID touchpads, multitouch | supported | kernel/config:8448 I2C_HID=m, :8449 I2C_HID_ACPI=m, :8375 HID_MULTITOUCH=m; i2c-hid.ko.zst, i2c-hid-acpi.ko.zst, hid-multitouch.ko.zst present |
| 8 Input | Synaptics / ELAN touchpads | supported | kernel/config:4363 MOUSE_PS2=m with :4367 PS2_SYNAPTICS=y, :4372 PS2_ELANTECH=y (SMBus variants y); :4383 MOUSE_ELAN_I2C=m (elan_i2c.ko.zst), :4388 MOUSE_SYNAPTICS_I2C=m; :8321 HID_ELAN=m, :4477 TOUCHSCREEN_ELAN=m. HID_SYNAPTICS symbol absent - covered via PS2-SMBus/I2C-HID paths |
| 8 Input | Wacom pen/touch | supported | kernel/config:8427 HID_WACOM=m (wacom.ko.zst present), :4479 TOUCHSCREEN_WACOM_W8001=m, :4480 TOUCHSCREEN_WACOM_I2C=m, :4435 TABLET_SERIAL_WACOM4=m |
| 9 Sensors/misc | hwmon + I2C | supported | kernel/config:5349 HWMON=y, :4803 I2C=y, :4840 I2C_I801=m; SENSORS_* series =m (e.g. LIS3LV02D :2770, ABITUGURU :5356); NVMe/IGB/IXGBE hwmon=y |
| 9 Sensors/misc | RTC | supported | kernel/config:9177 RTC_CLASS=y, :9275 RTC_DRV_CMOS=y (+ ~80 RTC_DRV_*=m :9197-9300s) |
| 9 Sensors/misc | Watchdog | supported (driver) / disabled (cmdline) | kernel/config:5714 WATCHDOG=y, :5715 CORE=y, :712 ACPI_WATCHDOG=y; but all UKI/mkiso cmdlines carry `nowatchdog` (build-uki.sh:107-108, mkiso-uefi.sh:31) |
| 9 Sensors/misc | Fingerprint | absent (verified) | find target fprintd=0, service fprintd=[], no BR2_PACKAGE_FPRINT* in any defconfig, no fprint in kernel/config grep |
| 9 Sensors/misc | Camera UVC | partial | kernel/config:6278 USB_VIDEO_CLASS=m, uvcvideo.ko.zst present, :6161 MEDIA_CAMERA_SUPPORT=y; PipeWire V4L2 enabled (defconfig:113). libcamera ABSENT: target libcamera*=0, cam=0, gst-launch*=0. USB webcams work raw; MIPI/IPU6 cameras (intel/ipu fw dir exists) have no libcamera pipeline |
| 9 Sensors/misc | Serial / parallel legacy | supported | kernel/config:4667 SERIAL_8250=y, :4671 SERIAL_8250_CONSOLE=y (+USB_SERIAL=y :8654), :2683 PARPORT=m, :2684 PARPORT_PC=m; lp.ko.zst + ppdev.ko.zst present; console=ttyS0 in all cmdlines |
| 10 Power/chassis | ACPI battery/button/lid/video | supported | kernel/config:653 ACPI=y, :668 ACPI_BATTERY=y, :669 ACPI_BUTTON=y, :670 ACPI_VIDEO=m (video.ko.zst present); overlay bulba-battery.service, bulba-power (ASPM/WiFi power), etc/bulba/battery.conf LIMIT=80 |
| 10 Power/chassis | Thunderbolt / USB4 | supported | kernel/config:10886 USB4=m, :4302 USB4_NET=m, :9718 INTEL_WMI_THUNDERBOLT=m (THUNDERBOLT core symbol renamed USB4 in 7.3); thunderbolt.ko.zst present at drivers/thunderbolt/ |
| 10 Power/chassis | Suspend S3 / s2idle | partial (forced deep) | kernel/config:625 SUSPEND=y, :628 HIBERNATION=y, :395 ARCH_SUSPEND_POSSIBLE=y, :663 ACPI_SLEEP=y; BUT scripts/build-uki.sh:107-108 (live+installed+recovery) forces `mem_sleep_default=deep`; scripts/mkiso-uefi.sh:31 has no mem_sleep (auto). overlay/etc/bulba/sleep.conf MEM_SLEEP=auto, sleep.conf.d SuspendState=mem. Deep-forced on S3-capable, risky on s2idle-only firmware |
| 10 Power/chassis | Chassis detection | supported | overlay/usr/bin/bulba-hwdetect chassis from DMI chassis_type (8/9/10/14/31=laptop) |

## Firmware counts (target/lib/firmware, find -type f)

Total walk = 6860 files, top-level entries=750 (100 dirs), du=832M.
iwlwifi=194 (intel/iwlwifi), brcm=56 (+.hcd BT), ath10k=46, ath11k=85,
ath12k=19, ath9k_htc=2, mediatek=120, rtlwifi=38, rtw88=12, rtw89=19,
rtl_bt=34, qca=145, qcom=376 walk, intel=384 (ibt=126 of them),
amdgpu=677, radeon=247, i915=126, xe=10, nvidia fw dir=311 files,
cirrus=784, ti=302 walk. amd-ucode=6 bins. intel-ucode=0. sof*=MediaTek only.

## TOP GAPS ranked

### Shippable config/firmware enables (no new hardware needed)

1. **Intel SOF firmware absent** (driver fully in). Add linux-firmware
   sof/intel + sof-tplg selection. Breaks audio on most modern Intel
   laptops (I2S/SoundWire-only machines). Class 7.
2. **DRM_XE not set** while XE firmware ships. Enable CONFIG_DRM_XE=m +
   Mesa xe gallium driver (xe_dri.so absent) or drop fw. Arc/Lunar/Arrow
   Lake iGPU+dGPU gap. Class 2.
3. **MT7925E/U not set** (kernel/config:4122-4123) while fw + defconfig
   select present. One-symbol enable. Class 3.
4. **Intel microcode firmware absent** (AMD present). Enable
   LINUX_FIRMWARE_INTEL_UCODE. Class 1.
5. **Firmware reproducibility drift**: buildroot/output/.config MISSING,
   buildroot/.defconfig (2026-11-17) has 0 LINUX_FIRMWARE selects,
   bulba_defconfig has only 18 firmware selects (defconfig:125-142),
   yet target (2026-12-13) carries full upstream linux-firmware
   (linux-firmware-20260810 build dir). A clean rebuild from
   bulba_defconfig as-is may silently lose most firmware above marked
   "supported" from target evidence. Pin/save the real output config.
6. **bluetoothctl + rfkill absent** despite bluetoothd present.
   Userspace gap, shippable. Class 4.
7. **xfs tools absent** (mkfs.xfs/fsck.xfs=0) with XFS_FS=m; **ntfs tools
   absent** (ntfs-3g) with NTFS3_FS=m. Shippable packages. Class 6.
8. **x86-64-v3/v4 selection is detect-only**: isa written to
   hardware.conf, never consumed; main image is baseline (busybox
   readelf). Decide: ship v3 variant (bulba_v3_defconfig:82 exists) or
   drop detection claim. Class 1.

### Hardware/ecosystem-only (not a config flip)

9. Fingerprint: needs libfprint/fprintd + per-model drivers. Absent verified.
10. libcamera/MIPI camera pipeline: needs libcamera + per-sensor IPA.
    UVC raw works today.
11. Switcheroo GUI: needs switcherooctl/DE integration; prime-run manual only.
12. S3 availability on s2idle-only laptops: firmware property; forced
    `mem_sleep_default=deep` cannot create S3 where BIOS lacks it.

## Misconfiguration risks

- **XE firmware without driver** (fw/xe=10, hw-prune even keeps xe/ for
  Intel GPUs): wasted  (small) but signals intent mismatch.
- **MT7925 firmware without driver**: same pattern.
- **nouveau=m AND proprietary nvidia both loadable**: overlay/etc/
  modprobe.d/nvidia.conf:1-2 sets modeset/fbdev but does NOT blacklist
  nouveau. NVK and proprietary cannot co-bind one GPU; whichever loads
  first wins silently. Needs blacklist or explicit choice.
- **mem_sleep_default=deep forced** on all UKI entries
  (build-uki.sh:107-108,117) vs auto in mkiso-uefi.sh:31: inconsistent;
  s2idle-only machines risk failed suspend.
- **hw-prune firmware holes**: when wifi=none it removes fw/mediatek
  wholesale (also removes MediaTek BT + SOF fw) and fw/intel/iwlwifi
  leaving dangling top-level iwlwifi-*.ucode symlinks; rtlwifi/ dir is
  never pruned. Prune logic: overlay/usr/bin/bulba-hw-prune tail.
- **NetworkManager + systemd-networkd both enabled**
  (defconfig:104-105 + :155): two network managers present; overlay
  wait-online drop-ins for both. Coordination/conflict risk.
- **nowatchdog on every cmdline** nullifies WATCHDOG=y/ACPI_WATCHDOG=y
  until removed; intentional for live, questionable for installed UKI.
- **i915-only Intel GPU path on Xe-era hardware**: kernel falls back to
  i915 for some newer iGPUs with force-probe="*" (kernel/config:7110)
  - partial graphics on Lunar/Arrow Lake until DRM_XE enabled.
