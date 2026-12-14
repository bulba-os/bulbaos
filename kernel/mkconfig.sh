#!/bin/sh
# Generate the BulbaOS kernel config from the upstream x86_64 baseline.
# The baseline is a broad hardware-coverage config; every BulbaOS-specific
# choice is applied explicitly below.
set -eu
cd "$(dirname "$0")/linux-7.3.6"
cp ../config.orig .config
C=./scripts/config

$C --file .config \
	--set-val HZ_1000 y \
	--set-val NTSYNC y --set-val SCHED_CLASS_EXT y --set-val DEBUG_INFO_DWARF4 y --set-val DEBUG_INFO_BTF y \
	--set-val TCP_CONG_BBR y --set-str DEFAULT_TCP_CONG bbr \
	--set-val DEBUG_INFO_NONE y \
	--set-val DEBUG_INFO n --set-val DEBUG_INFO_DWARF5 n \
	--set-val DEBUG_INFO_BTF_MODULES n \
	--set-str LOCALVERSION "-bulba" \
	--set-val IKCONFIG y --set-val IKCONFIG_PROC y \
	--set-val WERROR n \
	--set-val GCC_PLUGINS n \
	--set-val LTO_NONE y \
	--set-val MODULE_SIG y --set-val MODULE_SIG_FORCE y --set-val MODULE_SIG_ALL y \
	--set-val MODULE_SIG_SHA512 y \
	--set-str MODULE_SIG_KEY "certs/db.pem" \
	--set-val SYSTEM_TRUSTED_KEYRING y \
	--set-str SYSTEM_TRUSTED_KEYS "certs/db.crt" \
	--set-str SYSTEM_REVOCATION_KEYS "" \
	--set-val MODULE_SIG_KEY_TYPE_RSA y --set-val MODULE_SIG_KEY_TYPE_ECDSA n \
	--set-val EFI y --set-val EFI_STUB y \
	--set-val X86_USER_SHADOW_STACK y \
	--set-val EFIVAR_FS y \
	--set-val EXT4_FS y \
	--set-val VIRTIO_BLK y --set-val VIRTIO_PCI y --set-val VIRTIO_NET m \
	--set-val NVME_CORE y --set-val BLK_DEV_NVME y \
	--set-val SCSI y --set-val BLK_DEV_SD y --set-val ATA y --set-val SATA_AHCI y \
	--set-val USB y --set-val USB_SUPPORT y \
	--set-val USB_XHCI_HCD y --set-val USB_EHCI_HCD y --set-val USB_OHCI_HCD y \
	--set-val USB_STORAGE y --set-val USB_HID y \
	--set-val HID y --set-val HID_GENERIC y --set-val INPUT y --set-val INPUT_EVDEV y \
	--set-val OVERLAY_FS y --set-val SQUASHFS y \
	--set-val SQUASHFS_ZSTD y --set-val SQUASHFS_XZ y \
	--set-val ISO9660_FS y --set-val BLK_DEV_LOOP y \
	--set-val CDROM y --set-val BLK_DEV_SR y --set-val CHR_DEV_SG y \
	--set-val FAT_FS y --set-val VFAT_FS y --set-val MSDOS_FS y \
	--set-val DEVTMPFS y --set-val DEVTMPFS_MOUNT y --set-val TMPFS y \
	--set-val FB y --set-val FB_EFI y --set-val FB_VESA y \
	--set-val FRAMEBUFFER_CONSOLE y --set-val VT y --set-val VT_CONSOLE y \
	--set-val SYSFB_SIMPLEFB y --set-val DRM y --set-val DRM_FBDEV_EMULATION y \
	--set-val DRM_I915 m --set-val DRM_AMDGPU m --set-val DRM_NOUVEAU m \
	--set-val DRM_VIRTIO_GPU y --set-val DRM_BOCHS y --set-str DRM_I915_FORCE_PROBE "" --set-val MT7925E m --set-val MT7925U m \
	--set-val SND y --set-val SND_HDA_INTEL m --set-val SND_USB_AUDIO m \
	--set-val BLK_DEV_INITRD y --set-val RD_GZIP y --set-val RD_ZSTD y \
	--set-val SERIAL_8250 y --set-val SERIAL_8250_CONSOLE y \
	--set-val PRINTK y --set-val PRINTK_TIME y \
	--set-val BINFMT_ELF y --set-val BINFMT_SCRIPT y \
	--set-val MODULE_COMPRESS y --set-val MODULE_COMPRESS_ZSTD y \
	--set-val ZRAM m --set-val ZSWAP y \
	--set-val BLK_DEV_DM y --set-val DM_CRYPT m \
	--set-val CRYPTO_XTS m --set-val CRYPTO_AES m --set-val CRYPTO_SHA256 y \
	--set-val EXT4_FS_POSIX_ACL y --set-val TMPFS_POSIX_ACL y \
	--set-val CGROUPS y --set-val NAMESPACES y --set-val SECCOMP y \
	--set-val KALLSYMS y

make ARCH=x86_64 olddefconfig >/dev/null

# kernel/config ships DRM_XE=m without the XE sub-options; olddefconfig would
# materialise them, so pin XE after normalisation.
$C --file .config --set-val DRM_XE m

cp .config ../config
echo "kernel config written: $(grep -c '^CONFIG_' ../config) symbols"
grep -E '^CONFIG_(HZ|NTSYNC|DEFAULT_TCP_CONG|LOCALVERSION|EFI_STUB|SQUASHFS|OVERLAY_FS|EXT4_FS|VIRTIO_BLK|BLK_DEV_NVME|SATA_AHCI|USB_XHCI_HCD|FB_EFI|FRAMEBUFFER_CONSOLE|DEBUG_INFO)=' ../config | head -20
