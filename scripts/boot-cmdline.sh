# Single source of truth for the kernel command lines BulbaOS builds.
# Sourced, never executed: build-uki.sh (signed UKIs), mkiso.sh (GRUB
# live menu) and mkiso-uefi.sh (live UKI) all read their tokens from
# here. Every token is load-bearing (M06: no splash, Plymouth stays
# disabled); add one only when every site that should carry it is
# updated in the same change.
# shellcheck disable=SC2034 # every variable here is consumed by a sourcing script

# Shared token runs. Sites compose them in their original order, so a
# centralised cmdline stays token-for-token identical to the literal it
# replaced.
BULBA_CMDLINE_CONSOLE='console=tty0 console=ttyS0,115200'
BULBA_CMDLINE_FBCON_LOGO='fbcon=logo-pos:center'
BULBA_CMDLINE_FBCON="$BULBA_CMDLINE_FBCON_LOGO fbcon=nodefer"
BULBA_CMDLINE_QUIET0='quiet loglevel=0 plymouth.enable=0'
BULBA_CMDLINE_QUIET3='quiet loglevel=3 plymouth.enable=0'
BULBA_CMDLINE_STATUS='systemd.show_status=0 vt.global_cursor_default=0'
BULBA_CMDLINE_ZSWAP='zswap.enabled=0'
BULBA_CMDLINE_CPU='split_lock_detect=off nowatchdog amd_pstate=active'
# Tokens every site carries; only their position differs per site.
BULBA_CMDLINE_COMMON="$BULBA_CMDLINE_ZSWAP $BULBA_CMDLINE_CPU"
BULBA_CMDLINE_SLEEP='mem_sleep_default=deep'
BULBA_CMDLINE_RESUME='resume=LABEL=BULBAOS-SWAP'
BULBA_CMDLINE_RW='rw'
BULBA_CMDLINE_ROOT_INSTALLED='root=LABEL=BULBAOS-A'
BULBA_CMDLINE_ROOTFLAGS_INSTALLED='rootflags=subvol=@root'

# build-uki.sh: signed UKIs.
BULBA_CMDLINE_UKI_LIVE="root=LABEL=BULBAOS-ROOT $BULBA_CMDLINE_RW $BULBA_CMDLINE_QUIET3 $BULBA_CMDLINE_CONSOLE $BULBA_CMDLINE_FBCON_LOGO rootflags=compress=zstd:15,ssd,discard=async $BULBA_CMDLINE_ZSWAP nvidia-drm.modeset=1 $BULBA_CMDLINE_CPU $BULBA_CMDLINE_SLEEP $BULBA_CMDLINE_RESUME"
BULBA_CMDLINE_UKI_INSTALLED_COMMON="$BULBA_CMDLINE_RW $BULBA_CMDLINE_QUIET0 $BULBA_CMDLINE_STATUS $BULBA_CMDLINE_FBCON nvidia-drm.modeset=1 $BULBA_CMDLINE_CONSOLE $BULBA_CMDLINE_COMMON $BULBA_CMDLINE_SLEEP $BULBA_CMDLINE_RESUME"
BULBA_CMDLINE_UKI_INSTALLED="$BULBA_CMDLINE_ROOT_INSTALLED $BULBA_CMDLINE_ROOTFLAGS_INSTALLED $BULBA_CMDLINE_UKI_INSTALLED_COMMON"
# Slot B (A/B updates): same system, subvolume the update stages into.
BULBA_CMDLINE_UKI_INSTALLED_B="$BULBA_CMDLINE_ROOT_INSTALLED rootflags=subvol=@root-next $BULBA_CMDLINE_UKI_INSTALLED_COMMON"
# Recovery: installed root plus the rescue target.
BULBA_CMDLINE_UKI_RECOVERY="$BULBA_CMDLINE_ROOT_INSTALLED $BULBA_CMDLINE_ROOTFLAGS_INSTALLED systemd.unit=rescue.target $BULBA_CMDLINE_UKI_INSTALLED_COMMON"

# mkiso.sh: GRUB live-menu entries. The live entry repeats the fbcon run
# on purpose: it is the pre-centralisation literal, kept verbatim.
BULBA_CMDLINE_GRUB_LIVE="$BULBA_CMDLINE_CONSOLE $BULBA_CMDLINE_FBCON $BULBA_CMDLINE_QUIET0 $BULBA_CMDLINE_STATUS $BULBA_CMDLINE_FBCON $BULBA_CMDLINE_COMMON"
BULBA_CMDLINE_GRUB_SAFE="$BULBA_CMDLINE_CONSOLE nomodeset $BULBA_CMDLINE_QUIET3 $BULBA_CMDLINE_COMMON"
BULBA_CMDLINE_GRUB_CONSOLE="$BULBA_CMDLINE_CONSOLE bulba.console=1 $BULBA_CMDLINE_QUIET3 $BULBA_CMDLINE_COMMON"

# mkiso-uefi.sh: live UKI.
BULBA_CMDLINE_UEFI_LIVE="root=LABEL=BULBAOS ro $BULBA_CMDLINE_QUIET0 plymouth.ignore-serial-consoles $BULBA_CMDLINE_STATUS $BULBA_CMDLINE_FBCON $BULBA_CMDLINE_COMMON $BULBA_CMDLINE_CONSOLE"
