# BulbaOS hardware coverage audit (agent i1)

Scope: exhaustive per device class, evidence from THIS repo only:
`kernel/config` (12416 lines, sha256 330d0704), `kernel/linux-7.3.6/.config`,
`config/bulba_defconfig` (201 lines), `config/bulba_v3_defconfig`,
`config/bulba_minimal_defconfig`, `buildroot/output/target/` (3.0G tree,
5681 `*.ko.zst` under usr/lib/modules/7.3.6-bulba — recounted
2026-12-13T09:47Z by `find buildroot/output/target/usr/lib/modules -name '*.ko.zst' -type f` (=5681; usr/lib path only, no double-count of the lib/modules symlink), 906M firmware),
`overlay/`, `scripts/`, `nvidia/`.
Verdicts: supported / partial / absent. Counts use `find -type f`
unless noted "walk" (files+symlinks+dirs walked recursively).
defconfig refs pin HEAD (`git show HEAD:config/bulba_defconfig`, 201 lines;
working tree identical at recount 2026-12-13, `git diff HEAD` empty):
AMD_UCODE:131, SYSTEMD_NETWORKD:105, LINUX_FIRMWARE_XE:135,
MT7925:147, NETWORK_MANAGER:164, NFTABLES:49, INTEL_MICROCODE:132,
SOF_FIRMWARE:133, XFSPROGS:149, SYSTEMD_RFKILL:110. WT-divergence
footnote removed: earlier WT inserts (`BR2_PACKAGE_NFTABLES=y` etc.)
are committed in HEAD. Snapshot split (as-of qualifier): config verdicts = HEAD kernel/config+defconfig; target-module presence = buildroot/output at recount timestamp 2026-12-13T09:47Z (own finds).
`kernel/linux-7.3.6/.config` is a pre-rebuild snapshot and still
shows pre-flip values (e.g. XE/force-probe) where it differs.

## Matrix

| Class | Device family | Verdict | Evidence |
|---|---|---|---|
| 1 CPU | x86-64 baseline kernel | supported | kernel/config:377 CONFIG_X86_64=y; X86_MINIMUM_CPU_FAMILY=64 in Processor section (kernel/config ~453); no MCORE2/GENERIC_CPU/MATOM subarch symbol set |
| 1 CPU | x86-64 baseline userspace | supported | config/bulba_defconfig:1 BR2_x86_64=y, no BR2_TARGET_OPTIMIZATION; readelf on target/usr/bin/busybox: "x86 ISA needed: x86-64-baseline", "x86-64-v2 used" |
| 1 CPU | x86-64-v2/v3/v4 runtime selection | partial | overlay/usr/bin/bulba-hwdetect:10-12 detects isa=v4/v3/v2 from /proc/cpuinfo flags, written by overlay/etc/systemd/system/bulba-hw.service:7 and installer/bulba-install.sh:562-563; grep shows NO consumer of `isa=` anywhere (only hwdetect itself + hw-prune reading hardware.conf). Detection only, binaries stay baseline |
| 1 CPU | x86-64-v3 image variant | partial | config/bulba_v3_defconfig:82 `-march=x86-64-v3 -mtune=generic` exists as separate defconfig; main defconfig does not select it |
| 1 CPU | intel_pstate / amd-pstate | supported | kernel/config:753 CONFIG_X86_INTEL_PSTATE=y, :755 CONFIG_X86_AMD_PSTATE=y, :757 AMD_PSTATE_UT=m; cmdline amd_pstate=active scripts/build-uki.sh:107-108, scripts/mkiso-uefi.sh:31; overlay/usr/bin/bulba-power:29-35 writes EPP + intel_pstate/no_turbo |
| 1 CPU | cpufreq governors | supported | kernel/config:735 CPU_FREQ=y, :742 DEFAULT_GOV_SCHEDUTIL=y, :743-748 PERFORMANCE/POWERSAVE/USERSPACE/ONDEMAND/CONSERVATIVE/SCHEDUTIL=y; acpi-cpufreq.ko.zst target cpufreq dir |
| 1 CPU | Microcode AMD | supported | kernel/config:499 CONFIG_MICROCODE=y; config/bulba_defconfig:131 LINUX_FIRMWARE_AMD_UCODE=y (HEAD pin; see header note); target/lib/firmware/amd-ucode/ = 6 bins (microcode_amd{,_fam15h,_fam16h,_fam17h,_fam19h,_fam1ah}.bin) + README |
| 1 CPU | Microcode Intel | supported-config | config/bulba_defconfig:132 BR2_PACKAGE_INTEL_MICROCODE=y; target/lib/firmware/intel-ucode/ = 156 files (`find buildroot/output/target/lib/firmware/intel-ucode -type f` =156, own recount 2026-12-13) present in current target; buildroot/output/images/intel/ (153 files) is Bluetooth ibt-* staging, not ucode |
| 2 GPU | Intel i915 (GL) | supported | kernel/config:7110 DRM_I915=m; target i915.ko.zst; target/usr/lib/dri/iris_dri.so + i915_dri.so; fw i915=126 files; kernel/config:7551 SND_HDA_I915=y |
| 2 GPU | Intel Xe (Arc/Lunar/Arrow iGPU+dGPU) | config supported / image modules pending rebuild | kernel/config:7191 CONFIG_DRM_XE=m (HEAD config); current target no xe.ko.zst (find usr/lib/modules -name 'xe.ko*' =0; drivers/gpu/drm/ has no xe/, only xen/) and no xe_dri.so in target/usr/lib/dri =0 (pending rebuild); config/bulba_defconfig:135 LINUX_FIRMWARE_XE=y and target/lib/firmware/xe=10 files (bmg/lnl/nvl/ptl guc+huc+gsc) ship in current target; kernel/linux-7.3.6/.config:7190 still "# CONFIG_DRM_XE is not set" (pre-rebuild snapshot) |
| 2 GPU | AMD amdgpu + radeon | supported | kernel/config:7065 DRM_AMDGPU=m (:7066-67 SI/CIK=y), :7152 DRM_RADEON=m; amdgpu.ko.zst + radeon.ko.zst; radeonsi_dri.so; libvulkan_radeon.so + radeon_icd.x86_64.json; fw amdgpu=677, radeon=247 files; defconfig:79 RADEONSI, :83 VULKAN AMD |
| 2 GPU | NVIDIA NVK (nouveau) | supported | kernel/config:7129 DRM_NOUVEAU=m; nouveau.ko.zst target; target/usr/lib/libvulkan_nouveau.so VERIFIED PRESENT (1 file) + nouveau_icd.x86_64.json -> /usr/lib/libvulkan_nouveau.so; nouveau_dri.so; config/bulba_defconfig:85 MESA3D_VULKAN_DRIVER_NOUVEAU=y |
| 2 GPU | NVIDIA proprietary 620 open | supported | config/bulba_defconfig:92-96 NVIDIA_DRIVER/MODULE/CUDA/OPENCL/CUDA_PROGS=y; source nvidia/NVIDIA-Linux-x86_64-620.73.04.run (549727763 bytes); target usr/lib/modules/7.3.6-bulba/updates/{nvidia,nvidia-drm,nvidia-modeset,nvidia-uvm}.ko.zst; libGLX_nvidia.so.620.73.04, libEGL_nvidia.so.620.73.04; nvidia_icd.json; scripts/build-uki.sh:107-108 `nvidia-drm.modeset=1`; overlay/etc/modprobe.d/nvidia.conf:1-2 modeset=1 fbdev=1 |
| 2 GPU | Hybrid / switcheroo / PRIME | partial | overlay/usr/bin/prime-run:5-9 exports __NV_PRIME_RENDER_OFFLOAD/__VK_LAYER_NV_optimus if /dev/nvidiactl else DRI_PRIME=1; hwdetect lists all GPUs (gpus=); NO switcherooctl in target (find=0), no vga_switcheroo handling in repo grep. Manual prime-run only |
| 2 GPU | VM virtio / lavapipe | supported | kernel/config:7186 DRM_VIRTIO_GPU=y (builtin, no ko); virtio_gpu_dri.so; libvulkan_lvp.so + lvp_icd.x86_64.json (lavapipe); config/bulba_defconfig:168 VIRGL=y, :82 SWRAST; DRM_BOCHS=y :7170, DRM_QXL=m :7151. No virtio Vulkan ICD (virtio_icd=0) |
| 3 Wi-Fi | cfg80211/mac80211 stack | supported | kernel/config:2171 CFG80211=m, :2180 MAC80211=m; wpa_supplicant + NetworkManager in target; iwd absent (find usr/bin/iwd=0) - wpa_supplicant path only |
| 3 Wi-Fi | Intel iwlwifi | supported | kernel/config:4056 IWLWIFI=m; iwlwifi.ko.zst + iwlmvm.ko.zst; fw intel/iwlwifi=194 files (+194 top-level symlinks); defconfig:137-140 selects only 9XXX/6E/7/QUZ (see drift risk) |
| 3 Wi-Fi | Broadcom brcmfmac | supported | kernel/config:4025 BRCMFMAC=m, :4028-4030 SDIO/USB/PCIE=y; brcmfmac ko present; fw brcm=56 files find (118 walk incl symlinks) |
| 3 Wi-Fi | Qualcomm ath10k/ath11k/ath12k | supported | kernel/config:3964 ATH10K=m (PCI/SDIO/USB=m :3966-68), :3976 ATH11K=m (PCI=m :3978), :3984 ATH12K=m; ath10k_pci/ath11k_pci.ko.zst present; fw ath10k=46, ath11k=85, ath12k=19 files; defconfig:141-142 selects only QCA9377 + WCN6855 |
| 3 Wi-Fi | MediaTek mt76 MT7921/22 | supported | kernel/config:4095+ MT76_CORE/USB/SDIO=m series, :4117-4120 MT7921_COMMON/E/S/U=m, :4121 MT7996E=m; mt7921e.ko.zst present; fw mediatek=120 files |
| 3 Wi-Fi | MediaTek MT7925 | config supported / image modules pending rebuild | kernel/config:4122 CONFIG_MT7925_COMMON=m, :4123 CONFIG_MT7925E=m, :4124 CONFIG_MT7925U=m (HEAD config); current target no mt7925*.ko.zst (find usr/lib/modules -iname '*mt7925*' =0, pending rebuild); fw mediatek/mt7925=3 files present (find -type f) and defconfig:147 LINUX_FIRMWARE_MEDIATEK_MT7925=y |
| 3 Wi-Fi | Realtek rtlwifi/rtw88/rtw89 | supported | kernel/config:4182 RTLWIFI=m, :4192 RTW88=m, :4221 RTW89=m (8852A/B/C sub-chips :4224-4235); rtw88_core/rtw89_core.ko.zst; fw rtlwifi=38, rtw88=12, rtw89=19 files; defconfig:143-144 RTW88/RTW89 fw |
| 4 Bluetooth | btusb Intel/BCM/Atheros/Realtek/MediaTek/Qualcomm | supported | kernel/config:2090 BT=m, :2115 BT_HCIBTUSB=m; modules btusb/btintel/btbcm/ath3k/btrtl/btqca/btmtk* .ko.zst all present (drivers/bluetooth/ listing); fw intel/ibt-*=126, brcm/*.hcd in brcm dir, mediatek BT_RAM_CODE_* files, rtl_bt=34 files, qca=145 files |
| 4 Bluetooth | BlueZ userspace | partial | defconfig:120 BR2_PACKAGE_BLUEZ5_UTILS=y; target usr/libexec/bluetooth/bluetoothd=1, bluetooth.service present; BUT bluetoothctl absent (0 files), rfkill absent (0) - no CLI pairing/RF-kill tooling in target |
| 5 Ethernet | e1000/e1000e/igc/igb/ixgbe/r8169 | supported | kernel/config:3432 E1000=m, :3433 E1000E=m, :3435 IGB=m, :3439 IXGBE=m, :3455 IGC=m, :3583 R8169=m; e1000e/igc/r8169.ko.zst present; rtl_nic fw dir present in target/lib/firmware |
| 5 Ethernet | virtio_net + insmod service equivalent | supported | kernel/config:3240 VIRTIO_NET=m; virtio_net.ko.zst present; overlay/etc/modules-load.d/90-bulba-net.conf = "virtio_net" (systemd-modules-load, not insmod service) |
| 5 Ethernet | USB RTL8152/8150 | supported | kernel/config:3879 USB_RTL8150=m, :3880 USB_RTL8152=m; r8152.ko.zst + usbnet.ko.zst present. Out-of-tree r8168 absent (not needed, r8169 in-tree) |
| 6 Storage | NVMe / SATA AHCI / SCSI / virtio-blk | supported | kernel/config:2744 BLK_DEV_NVME=y, :3003 SATA_AHCI=y, :2849 SCSI=y, :2857 BLK_DEV_SD=y, :2730 VIRTIO_BLK=y - all builtin (=y, no module needed; ahci_platform/nvme-auth modules also present) |
| 6 Storage | USB xHCI/EHCI/OHCI | supported | kernel/config:8519 USB_XHCI_HCD=y (:8521 XHCI_PCI=y), :8525 EHCI=y, :8534 OHCI=y - builtin |
| 6 Storage | SD/MMC host | supported | kernel/config:8914 MMC=m, :8925 MMC_SDHCI=m, :8928 MMC_SDHCI_PCI=m; sdhci-pci.ko.zst present |
| 6 Storage | Filesystems btrfs/ext4/xfs/vfat/exfat/ntfs3 | supported (kernel) | kernel/config:11049 BTRFS_FS=y, :11013 EXT4_FS=y, :11026 XFS_FS=m, :11137 VFAT_FS=y, :11141 EXFAT_FS=m, :11144 NTFS3_FS=m (+LZ/Xpress :11146) - ntfs3 YES; F2FS=m :11056 |
| 6 Storage | Filesystem tools | partial | mkfs.btrfs=1, mkfs.ext4=1, mkfs.vfat=1, fsck.btrfs=1 in target usr/sbin/bin; mkfs.xfs=0, fsck.xfs=0 (XFS mountable, not creatable/repairable); mkntfs=0, mount.ntfs*=0 (no ntfs-3g tools; kernel ntfs3 only) |
| 7 Audio | HDA Intel/AMD generic codecs | supported | kernel/config:7490 SND_HDA=m, :7499 SND_HDA_INTEL=m, codec family :7502-7529 (Analog/Sigmatel/VIA/Conexant/CA0132/Cmedia/Realtek ALCxxx/Cirrus/CS42xx) =m, :7513 GENERIC=m; snd-hda-intel.ko.zst present |
| 7 Audio | HDMI/DP audio | supported | kernel/config:7530 SND_HDA_CODEC_HDMI=m (+GENERIC/SIMPLE/INTEL/NVIDIA/ATI variants :7531-7538); snd-hda-codec-hdmi.ko.zst present |
| 7 Audio | USB audio | supported | kernel/config:7561 SND_USB_AUDIO=m; snd-usb-audio.ko.zst present |
| 7 Audio | Intel SOF (DSP) driver | supported | kernel/config:7873 SND_SOC_SOF=m, :7886 SND_SOC_SOF_INTEL_TOPLEVEL=y, :7866-7927 full PCI/ACPI/HDA/SoundWire series; modules snd-sof-pci-intel-{tgl,mtl,lnl,...}.ko.zst + snd-sof-intel-hda*.ko.zst present in target |
| 7 Audio | Intel SOF firmware + topologies | supported-config | config/bulba_defconfig:133 BR2_PACKAGE_SOF_FIRMWARE=y (sof-firmware 2026.09.2, sof-bin-2026.09.2 tarball); target/lib/firmware/intel/sof=28 files, sof-ipc4=30, sof-ipc4-lib=11, sof-ipc4-tplg=247, sof-tplg=295 (intel sof* dirs total 611 files by path; own find 2026-12-13); mediatek/sof=6 + sof-tplg=5 also present. Modern Intel I2S/SoundWire laptops: driver (row above) + firmware/topologies present in config and current target |
| 7 Audio | PipeWire/WirePlumber/ALSA stack | supported | defconfig:111-116 ALSA_LIB/UTILS/PLUGINS + PIPEWIRE + PIPEWIRE_V4L2; target usr/bin/{pipewire,pipewire-pulse,wireplumber,wpctl}, 214 systemd services incl pipewire/wireplumber; overlay/etc/wireplumber/*, pipewire/*.conf.d |
| 8 Input | USB HID / generic HID | supported | kernel/config:8286 HID=y, :8290 HID_GENERIC=y, :8485 USB_HID=y; HID family 169 enabled symbols counted (:8296-8441s A4Tech..Xbox etc) |
| 8 Input | I2C-HID touchpads, multitouch | supported | kernel/config:8449 I2C_HID=m, :8450 I2C_HID_ACPI=m, :8376 HID_MULTITOUCH=m; i2c-hid.ko.zst, i2c-hid-acpi.ko.zst, hid-multitouch.ko.zst present |
| 8 Input | Synaptics / ELAN touchpads | supported | kernel/config:4364 MOUSE_PS2=m with :4368 PS2_SYNAPTICS=y, :4373 PS2_ELANTECH=y (SMBus variants y); :4384 MOUSE_ELAN_I2C=m (elan_i2c.ko.zst), :4389 MOUSE_SYNAPTICS_I2C=m; :8322 HID_ELAN=m, :4478 TOUCHSCREEN_ELAN=m. HID_SYNAPTICS symbol absent - covered via PS2-SMBus/I2C-HID paths |
| 8 Input | Wacom pen/touch | supported | kernel/config:8428 HID_WACOM=m (wacom.ko.zst present), :4480 TOUCHSCREEN_WACOM_W8001=m, :4481 TOUCHSCREEN_WACOM_I2C=m, :4436 TABLET_SERIAL_WACOM4=m |
| 9 Sensors/misc | hwmon + I2C | supported | kernel/config:5350 HWMON=y, :4804 I2C=y, :4841 I2C_I801=m; SENSORS_* series =m (e.g. LIS3LV02D :2770, ABITUGURU :5357); NVMe/IGB/IXGBE hwmon=y |
| 9 Sensors/misc | RTC | supported | kernel/config:9178 RTC_CLASS=y, :9276 RTC_DRV_CMOS=y (+ ~80 RTC_DRV_*=m :9198-9301s) |
| 9 Sensors/misc | Watchdog | supported (driver) / disabled (cmdline) | kernel/config:5715 WATCHDOG=y, :5716 CORE=y, :712 ACPI_WATCHDOG=y; but all UKI/mkiso cmdlines carry `nowatchdog` (build-uki.sh:107-108, mkiso-uefi.sh:31) |
| 9 Sensors/misc | Fingerprint | absent (verified) | find target fprintd=0, service fprintd=[], no BR2_PACKAGE_FPRINT* in any defconfig, no fprint in kernel/config grep |
| 9 Sensors/misc | Camera UVC | partial | kernel/config:6279 USB_VIDEO_CLASS=m, uvcvideo.ko.zst present, :6162 MEDIA_CAMERA_SUPPORT=y; PipeWire V4L2 enabled (defconfig:116). libcamera ABSENT: target libcamera.so*=0 (WirePlumber monitor scripts dir usr/share/wireplumber/scripts/monitors/libcamera/ exists, lua only), cam=0, gst-launch*=0. USB webcams work raw; MIPI/IPU6 cameras (intel/ipu fw dir exists) have no libcamera pipeline. DVB/V4L2 tuner stack is present but is tuner capture, not camera: see class 11 DVB row (67 dvb/tuner modules + dvb firmware). IPU3 note: STAGING_MEDIA=y (kernel/config:9551), VIDEO_IPU3_IMGU=m (:9557), ipu3-imgu module present, still partial with no libcamera pipeline; VIDEO_INTEL_IPU6/IPU7 not set (:6438,9558). Kernel refs pin current kernel/config (12416 lines, WT==HEAD; hw-gaps MT7925 +1-line edit included) |
| 9 Sensors/misc | Serial / parallel legacy | supported | kernel/config:4668 SERIAL_8250=y, :4672 SERIAL_8250_CONSOLE=y (+USB_SERIAL=y :8655), :2683 PARPORT=m, :2684 PARPORT_PC=m; lp.ko.zst + ppdev.ko.zst present; console=ttyS0 in all cmdlines |
| 10 Power/chassis | ACPI battery/button/lid/video | supported | kernel/config:653 ACPI=y, :668 ACPI_BATTERY=y, :669 ACPI_BUTTON=y, :670 ACPI_VIDEO=m (video.ko.zst present); overlay bulba-battery.service, bulba-power (ASPM/WiFi power), etc/bulba/battery.conf LIMIT=80 |
| 10 Power/chassis | Thunderbolt / USB4 | supported | kernel/config:10887 USB4=m, :4303 USB4_NET=m, :9719 INTEL_WMI_THUNDERBOLT=m (THUNDERBOLT core symbol renamed USB4 in 7.3); thunderbolt.ko.zst present at drivers/thunderbolt/ |
| 10 Power/chassis | Suspend S3 / s2idle | partial (forced deep) | kernel/config:625 SUSPEND=y, :628 HIBERNATION=y, :395 ARCH_SUSPEND_POSSIBLE=y, :663 ACPI_SLEEP=y; BUT scripts/build-uki.sh:107-108 (live+installed+recovery) forces `mem_sleep_default=deep`; scripts/mkiso-uefi.sh:31 has no mem_sleep (auto). overlay/etc/bulba/sleep.conf MEM_SLEEP=auto, sleep.conf.d SuspendState=mem. Deep-forced on S3-capable, risky on s2idle-only firmware |
| 10 Power/chassis | Chassis detection | supported | overlay/usr/bin/bulba-hwdetect chassis from DMI chassis_type (8/9/10/14/31=laptop) |
| 11 (v2 appendix) Misc/bus | FireWire / IEEE1394 | supported | kernel/config:3192 CONFIG_FIREWIRE=m, :3193-3195 FIREWIRE_OHCI/SBP2/NET=m, :7578 SND_FIREWIRE=y; modules firewire-ohci/sbp2/net/core + snd-firewire-{lib,digi00x,tascam,motu} (8 total; firewire-ohci.ko.zst verified in target 2026-12-13); no firmware needed (OHCI) |
| 11 (v2 appendix) Misc/bus | CAN bus | partial (kernel supported / partial-userspace) | kernel/config:2084 CAN=m, :2085-2089 CAN_RAW/BCM/GW/J1939/ISOTP=m, :3746 CAN_DEV=m, :3747 CAN_VCAN=m, :3801-3808 GS_USB/PEAK_USB/ESD_USB/KVASER_USB=m; modules can/can-raw/can-bcm/can-gw/can-dev/can-j1939/can-isotp/vcan/gs_usb/peak_usb.ko.zst (can-raw/gs_usb/peak_usb verified 2026-12-13); no firmware generally; no cansend in target (find=0, 2026-12-13) -> partial userspace |
| 11 (v2 appendix) Misc/bus | DVB / V4L2 tuners | supported-kernel+fw/partial-userspace | kernel/config:6173 DVB_CORE=m, :6313-6357 DVB_USB_V2=m + dozens USB/PCI frontends, :6398,6408 VIDEO_CX23885/SAA7134=m; 67 dvb/tuner modules incl dvb-usb-rtl28xxu.ko.zst (dvb-usb-v2/) + cx23885/dvb-core (rtl28xxu/cx23885 verified 2026-12-13); firmware dvb-fe-xc4000/xc5000*, dvb-usb-dib0700/it9135*, sms1xxx-*dvbt*, v4l-cx23885-avcore-01.fw.zst (dvb-fe-xc4000/dib0700 found in target/lib/firmware 2026-12-13); no dvb tools/tvheadend in target (find=0) -> partial userspace |
| 11 (v2 appendix) Misc/bus | Thermal throttling | Intel supported / AMD partial | kernel/config:5695 X86_PKG_TEMP_THERMAL=m, :5692 INTEL_POWERCLAMP=m, :5702 INT340X_THERMAL=m, :10867 INTEL_RAPL=m, :709 ACPI_DPTF=y, :682 ACPI_THERMAL=y; 17 modules x86_pkg_temp_thermal/int340*/processor_thermal_* (x86_pkg_temp_thermal.ko.zst verified 2026-12-13); no firmware; AMD only AMD_PMC=m (:9643), AMD_HSMP_* not set (:9636-9637), no amd_energy symbol -> AMD partial |
| 11 (v2 appendix) Misc/bus | Platform / x86 vendors | supported | kernel/config:9748 IDEAPAD_LAPTOP=m, :9753 THINKPAD_ACPI=m, :9668-9683 DELL_LAPTOP/SMBIOS/WMI=m, :9655 ASUS_WMI=m, :9631 ACER_WMI=m, :9691 HP_WMI=m, :9769 MSI_WMI=m, :9777-9785 Toshiba/Panasonic/Sony=m; 24 modules ideapad-laptop/thinkpad_acpi/dell-wmi*/asus-wmi/acer-wmi.ko.zst (thinkpad_acpi verified 2026-12-13); no firmware; hotkeys/rfkill/charge-limit/privacy drivers |
| 11 (v2 appendix) Misc/bus | LED / backlight | supported (common) / partial-exotic | kernel/config:7276 BACKLIGHT_CLASS_DEVICE=y, :7283 BACKLIGHT_PWM=m (+~30 chip drivers :7278-7312), :8976 LEDS_CLASS=y, :8977+ LEDS_* series; ~85 led/backlight modules incl gpio_backlight/leds-gpio/dell-wmi-led (gpio_backlight.ko.zst verified 2026-12-13); no firmware; DRM_PANEL_BACKLIGHT_QUIRKS=m (:7063), PANEL_ORIENTATION_QUIRKS=y (:7194) |
| 11 (v2 appendix) Misc/bus | MEI (Intel ME) | supported | kernel/config:2817 INTEL_MEI=m, :2818-2824 INTEL_MEI_ME/TXE/GSC/HDCP/PXP=m; mei.ko.zst + mei-me.ko.zst verified in target 2026-12-13; ME firmware on-device, none needed |
| 11 (v2 appendix) Misc/bus | SPI / GPIO / PWM | supported | kernel/config:4912 SPI_MASTER=y, :4933-4935 SPI_INTEL_PCI/PLATFORM=m, SPI_DW_PCI=m, :5068 GPIOLIB=y, :5073 GPIO_CDEV=y, :5090 GPIO_ICH=m, :5084 GPIO_AMDPT=m (76 enabled GPIO symbols), :10805 PWM=y, :10817-10818 PWM_LPSS_PCI/PLATFORM=m; modules spi-intel-pci/platform, gpio-ich/amdpt, pwm-lpss-* verified in target 2026-12-13 (spi-intel-pci/gpio-ich/pwm-lpss-pci found); no firmware (SMBus alone was covered at class 9, I2C_I801=m) |
| 11 (v2 appendix) Misc/bus | IIO accelerometers / rotation | partial | kernel/config:10030 IIO=m, :10088 HID_SENSOR_ACCEL_3D=m, :10653 HID_SENSOR_DEVICE_ROTATION=m, :10074 BMC150_ACCEL=m, :10077 BMI088_ACCEL=m; modules bmc150-accel-core + hid-sensor-rotation.ko.zst present (both verified 2026-12-13), dozens accel drivers; no iio-sensor-proxy in target (find=0) -> rotation-lock partial userspace |
| 11 (v2 appendix) Misc/bus | USB-C Type-C / PD / altmode | supported-core+DP / partial-TBT | kernel/config:8868 TYPEC=m, :8869-8877 TCPM/TCPCI/UCSI=m, :8895 TYPEC_MUX_INTEL_PMC=m, :8907 TYPEC_DP_ALTMODE=m; modules typec/typec_ucsi+ucsi_acpi/typec_displayport.ko.zst (typec_ucsi/typec_displayport verified 2026-12-13); TYPEC_TBT_ALTMODE not set (:8909), several muxes not set (:8896-8901); no firmware (Thunderbolt class-10 row != PD/DP-altmode row) |
| 11 (v2 appendix) Misc/bus | DisplayLink dock (UDL) | partial-UDL | kernel/config:7183 DRM_UDL=m; udl.ko.zst verified in target 2026-12-13 (drivers/gpu/drm/udl/); no evdi module/userspace in target (find=0) -> DL-41xx/DL-5xxx docks unsupported, earlier DL-3xxx kernel-udl path supported |

## Firmware counts (target/lib/firmware, find -type f)

Total walk = 7706 (files+symlinks: `find \( -type f -o -type l \)`), top-level entries=751 (101 dirs excl. root), du=906M (own recount 2026-12-13).
iwlwifi=194 (intel/iwlwifi), brcm=56 (+.hcd BT), ath10k=46, ath11k=85,
ath12k=19, ath9k_htc=2, mediatek=120, rtlwifi=38, rtw88=12, rtw89=19,
rtl_bt=34, qca=145, qcom=376 walk, intel=995 (ibt=126 walk of them; intel sof* dirs=611 files),
amdgpu=677, radeon=247, i915=126, xe=10, nvidia fw dir=311 files,
cirrus=784, ti=302 walk. amd-ucode=6 bins. intel-ucode=156 files.
sof (find -type f by dir): intel/sof=28, intel/sof-ipc4=30,
intel/sof-ipc4-lib=11, intel/sof-ipc4-tplg=247, intel/sof-tplg=295;
mediatek/sof=6, mediatek/sof-tplg=5.

## TOP GAPS ranked

### Shippable config/firmware enables (no new hardware needed)

1. **Intel SOF firmware — closed.** BR2_PACKAGE_SOF_FIRMWARE=y
   (defconfig:133; sof-firmware 2026.09.2 / sof-bin-2026.09.2) installs
   intel/sof*=611 files (sof=28, sof-ipc4-tplg=247, sof-tplg=295, plus
   sof-ipc4=30, sof-ipc4-lib=11; see counts). Was driver-in/firmware-
   missing. Class 7.
2. **DRM_XE config enabled, image pending rebuild.**
   kernel/config:7191 CONFIG_DRM_XE=m while XE firmware ships
   (defconfig:135); current target xe.ko=0 / xe_dri.so=0 until rebuild.
   Arc/Lunar/Arrow Lake iGPU+dGPU. Class 2.
3. **MT7925 config enabled, image pending rebuild.**
   kernel/config:4122-4124 MT7925_COMMON/E/U=m while fw + defconfig:147
   present; current target mt7925.ko=0 until rebuild. Class 3.
4. **Intel microcode — closed.** defconfig:132
   BR2_PACKAGE_INTEL_MICROCODE=y; target intel-ucode=156 files (AMD
   ucode also present). Class 1.
5. **Firmware reproducibility drift**: buildroot/output/.config MISSING,
   buildroot/.defconfig (2026-11-17) has 0 LINUX_FIRMWARE selects,
   bulba_defconfig has only 20 firmware-select lines (defconfig:128-147),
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

- **XE firmware, driver config-only until rebuild** (fw/xe=10, hw-prune
  even keeps xe/ for Intel GPUs; kernel/config:7191 CONFIG_DRM_XE=m but
  xe.ko/xe_dri.so absent in current target): small waste until rebuild.
- **MT7925 firmware, driver config-only until rebuild**: same pattern
  (kernel/config:4122-4124 =m, mt7925.ko absent in current target).
- **nouveau=m AND proprietary nvidia both loadable — qualified (v1)**:
  HEAD-tracked overlay lacked a blacklist (`git grep HEAD overlay/`
  empty for nouveau blacklist; only overlay/etc/modprobe.d/nvidia.conf:1-2
  modeset/fbdev tracked at HEAD, git ls-files confirms). But the TARGET
  image already had a bulba-nvidia.conf blacklist at v1 audit time
  (then buildroot-generated; historical leg, now superseded by the
  current overlay-identical target copy below, blacklist at :8), so
  "first binder wins silently" did not hold for the shipped target
  image. Overlay now
  ships bulba-nvidia.conf superset (nvidia-conflict pipeline): verified
  2026-12-13, overlay/etc/modprobe.d/bulba-nvidia.conf:8 `blacklist
  nouveau` (+ options nouveau modeset=0 :9, blacklist nvidiafb :10,
  options nvidia-drm modeset=1 :11), identical 589-byte copy in
  buildroot/output/target/etc/modprobe.d/bulba-nvidia.conf. Residual:
  bulba-nvidia.conf is untracked at HEAD (WT only) — commit it so a
  clean rebuild keeps the blacklist; NVK/proprietary still cannot
  co-bind one GPU, the file forces the proprietary default.
- **mem_sleep_default=deep forced** on all UKI entries
  (build-uki.sh:107-108,117) vs auto in mkiso-uefi.sh:31: inconsistent;
  s2idle-only machines risk failed suspend.
- **hw-prune firmware holes**: when wifi=none it removes fw/mediatek
  wholesale (also removes MediaTek BT + SOF fw) and fw/intel/iwlwifi
  leaving dangling top-level iwlwifi-*.ucode symlinks; rtlwifi/ dir is
  never pruned. Prune logic: overlay/usr/bin/bulba-hw-prune tail.
- **NetworkManager + systemd-networkd both enabled**
  (HEAD defconfig:105 SYSTEMD_NETWORKD + :164 NETWORK_MANAGER; see
  header HEAD-pin note): two network managers present; overlay
  wait-online drop-ins for both. Coordination/conflict risk.
- **nowatchdog on every cmdline** nullifies WATCHDOG=y/ACPI_WATCHDOG=y
  until removed; intentional for live, questionable for installed UKI.
- **Intel GPU i915/xe split on Xe-era hardware**:
  kernel/config:7111 CONFIG_DRM_I915_FORCE_PROBE="" (empty, no "*";
  "*" would only force-claim/taint ATS-M and block xe-first), DRM_XE=m
  in config but xe.ko pending rebuild (class-2 Xe row). ATS-M manual
  path: xe.force_probe=<id> + i915.force_probe='!<id>', or
  i915.force_probe=<id> alone (tainted). Partial graphics on
  Lunar/Arrow Lake until the xe module is rebuilt into the image.
