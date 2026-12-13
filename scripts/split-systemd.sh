#!/bin/sh
# Split the Buildroot systemd install into installable .bulb packages.
set -eu
ROOT=${ROOT:-buildroot/output/target}
OUT=${OUT:-repo/systemd}
TOOL=${TOOL:-build/bulb-dev}
VERSION=${VERSION:-258}

[ -x "$TOOL" ] || { echo "missing $TOOL" >&2; exit 1; }
mkdir -p "$OUT"

pack() {
    group=$1
    shift
    stage="$OUT/stage-$group"
    rm -rf "$stage"
    mkdir -p "$stage"
    for path in "$@"; do
        [ -e "$ROOT/$path" ] || [ -L "$ROOT/$path" ] || continue
        mkdir -p "$stage/$(dirname "$path")"
        cp -a "$ROOT/$path" "$stage/$path"
    done
    cat > "$OUT/meta-$group.json" <<JSON
{
  "name": "systemd-$group",
  "version": "$VERSION",
  "arch": "x86_64",
  "desc": "systemd $group component for BulbaOS",
  "deps": $(case "$group" in core) echo '[]';; *) echo '["systemd-core"]';; esac)
}
JSON
    "$TOOL" pack --stage "$stage" --meta "$OUT/meta-$group.json" --out "$OUT/systemd-$group-$VERSION.bulb"
}

# PID 1, journald, udev, tmpfiles, sysusers and the basic tools.
pack core \
    usr/lib/systemd/systemd \
    usr/lib/systemd/systemd-journald \
    usr/lib/systemd/systemd-udevd \
    usr/lib/systemd/systemd-tmpfiles \
    usr/lib/systemd/systemd-sysusers \
    usr/lib/systemd/systemd-modules-load \
    usr/lib/systemd/systemd-random-seed \
    usr/lib/systemd/systemd-remount-fs \
    usr/lib/systemd/systemd-update-utmp \
    usr/lib/systemd/systemd-timedated \
    usr/lib/systemd/systemd-hostnamed \
    usr/lib/systemd/systemd-user-sessions \
    usr/lib/systemd/systemd-machine-id-setup \
    usr/lib/systemd/systemd-cgroups-agent \
    usr/lib/systemd/systemd-ask-password \
    usr/bin/systemctl \
    usr/bin/journalctl \
    usr/lib/libsystemd.so \
    usr/lib/libsystemd.so.0 \
    usr/lib/systemd/libsystemd-shared-*.so \
    usr/lib/udev \
    usr/share/dbus-1/system.d/org.freedesktop.systemd1.conf \
    usr/share/polkit-1/actions/org.freedesktop.systemd1.policy \
    usr/share/dbus-1/system-services/org.freedesktop.timedate1.service \
    usr/share/dbus-1/system.d/org.freedesktop.timedate1.conf \
    usr/share/dbus-1/system-services/org.freedesktop.hostname1.service \
    usr/share/dbus-1/system.d/org.freedesktop.hostname1.conf \
    etc/systemd \
    usr/lib/tmpfiles.d \
    usr/lib/sysusers.d
# Basic units belong to core; component units are removed below.
mkdir -p "$OUT/stage-core/usr/lib/systemd/system"
for unit in "$ROOT"/usr/lib/systemd/system/*; do
    base=$(basename "$unit")
    case "$base" in
        systemd-logind.service|systemd-networkd.service|systemd-networkd.socket|systemd-resolved.service|systemd-timesyncd.service|systemd-oomd.service|systemd-coredump.service|systemd-coredump.socket) continue ;;
    esac
    cp -a "$unit" "$OUT/stage-core/usr/lib/systemd/system/$base"
done
"$TOOL" pack --stage "$OUT/stage-core" --meta "$OUT/meta-core.json" --out "$OUT/systemd-core-$VERSION.bulb"

pack logind \
    usr/lib/systemd/systemd-logind \
    usr/bin/loginctl \
    usr/lib/security/pam_systemd.so \
    usr/lib/systemd/system/systemd-logind.service \
    usr/lib/systemd/system/systemd-user-sessions.service \
    usr/share/dbus-1/system-services/org.freedesktop.login1.service \
    usr/share/dbus-1/system.d/org.freedesktop.login1.conf

pack networkd \
    usr/lib/systemd/systemd-networkd \
    usr/bin/networkctl \
    usr/lib/systemd/system/systemd-networkd.service \
    usr/lib/systemd/system/systemd-networkd.socket \
    usr/lib/systemd/system/systemd-networkd-wait-online.service

pack resolved \
    usr/lib/systemd/systemd-resolved \
    usr/bin/resolvectl \
    usr/lib/systemd/system/systemd-resolved.service \
    usr/share/dbus-1/system-services/org.freedesktop.resolve1.service \
    usr/share/dbus-1/system.d/org.freedesktop.resolve1.conf

pack timesyncd \
    usr/lib/systemd/systemd-timesyncd \
    usr/bin/timedatectl \
    usr/lib/systemd/system/systemd-timesyncd.service

pack oomd usr/lib/systemd/systemd-oomd usr/lib/systemd/system/systemd-oomd.service
pack coredump usr/lib/systemd/systemd-coredump usr/lib/systemd/system/systemd-coredump.service usr/lib/systemd/system/systemd-coredump.socket
pack tools \
    usr/bin/systemd-analyze usr/bin/systemd-cat usr/bin/systemd-cgls usr/bin/systemd-cgtop \
    usr/bin/systemd-creds usr/bin/systemd-delta usr/bin/systemd-detect-virt usr/bin/systemd-escape \
    usr/bin/systemd-id128 usr/bin/systemd-mount usr/bin/systemd-notify usr/bin/systemd-path \
    usr/bin/systemd-run usr/bin/systemd-socket-activate usr/bin/systemd-stdio-bridge \
    usr/bin/systemd-tty-ask-password-agent usr/bin/systemd-umount

echo "systemd split packages in $OUT"
