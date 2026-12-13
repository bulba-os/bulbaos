# hw-gaps-config reverify v1 — claims against code tests tampering

No defects scoped hunks git diff HEAD empty both files concurrent pipelines already committed hunks (57ff809 0b328d9 6eff60a) judged recorded fixes against commit diffs current file contents fresh builds.
- config/bulba_defconfig 57ff809 adds exactly +BR2_PACKAGE_SYSTEMD_RFKILL=y 6eff60a adds exactly CAN_UTILS LIBV4L LIBV4L_UTILS 0b328d9 adds SOF/microcode/rfkill/bluez client lines No test or script file touched any commits.
- kernel/config single FORCE_PROBE entry7111 now "" single CONFIG_DRM_XE=m7191 MT7925_COMMON/E/U=m4122-4124 no duplicates.
- i915/xe claims hold kernel7.3.6 source i915_pci.c:743-747 ats_m_info only .require_force_probe=1 xe_pci.c:1161 gates -ENODEV names xe.force_probe/i915.force_probe i915/Kconfig:76 recommends "" :81-82 "*" not recommended.
- Mesa honesty Mesa25.3.5 no xe gallium driver dir target no xe_dri.so iris_dri.so present iris/xe/iris_kmd_backend.c ANV present (libvulkan_intel.so intel_icd.x86_64.json).
- SOF buildroot/output/target/lib/firmware/intel/{sof,sof-tplg,sof-ipc4,sof-ipc4-lib,sof-ipc4-tplg,sof-ace-tplg} all exist.

Agent: v1
Status: PASS
Evidence: make configure rc0 (fresh log /tmp/opencode/v1-configure.log) buildroot/.config10/10 required=y (SYSTEMD_RFKILL:3648 CAN_UTILS:3058 LIBV4L:2418 LIBV4L_UTILS:2419 INTEL_MICROCODE:1655 SOF_FIRMWARE:1572 XFSPROGS:885 NTFS_3G:870 BLUEZ5_UTILS_CLIENT:3036 UTIL_LINUX_RFKILL:3722) make -C buildroot linux-configure rc0 linux-custom/.config16/16 resolved (MT7925E/U/COMMON=m MT792x_LIB/USB=m MT76_CONNAC_LIB=m DRM_XE=m XE_DISPLAY/DP_TUNNEL/GPUSVM/PAGEMAP=y DRM_EXEC/GPUVM/TTM/SCHED=m I915_FORCE_PROBE="") 0 failed0 skipped no test/fixture weakened.
Issues: none
