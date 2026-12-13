#!/usr/bin/env bash
# Publish .bulb packages to a static repo tree: repo-root/<channel>/<arch>/
#
# The new channel dir is built completely in a staging dir on the same
# filesystem, the index is regenerated and signed there with bulb-dev
# repo-add (Ed25519, hex signature in index.json.sig), and only then is
# the staging dir swapped into place. Any failure before the swap leaves
# the live channel dir byte-identical. See README.md in this directory.
set -euo pipefail

usage() {
    cat <<'EOF'
usage:
  publish.sh [--dry-run] [--break-lock] <repo-root> <channel> <arch> <incoming>...

  <repo-root>   static tree root; live dir is <repo-root>/<channel>/<arch>/
  <channel>     official | community
  <arch>        package arch token, e.g. x86_64 (no path separators)
  <incoming>    a directory of .bulb files and/or individual .bulb files;
                already-published packages in the live dir are carried
                forward and stay in the index

environment:
  BULBA_REPO_KEY  path to the Ed25519 signing key (64 hex chars, as written
                  by `bulb-dev keygen`). Required unless --dry-run.
                  Never commit this key, and never point it inside
                  <repo-root> (refused).
  BULBA_DEV       path to bulb-dev. Default: $PATH, then
                  ../../build/bulb-dev relative to this script, then
                  ../../rust/target/{release,debug}/bulb-dev.

  --dry-run     print the publish plan; performs zero writes.
  --break-lock  if the publish lock is stale (its recorded holder pid is
                not running), remove it and leftover staging dirs, then
                publish. Refuses while the holder pid is alive.

example:
  BULBA_REPO_KEY=/srv/keys/official.key \
    server/repo/publish.sh /srv/bulba-repo official x86_64 ./out-packages
EOF
}

die() {
    printf 'publish.sh: %s\n' "$*" >&2
    exit 1
}

sha256_of() {
    sha256sum -- "$1" | cut -d' ' -f1
}

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)

find_bulb_dev() {
    if [ -n "${BULBA_DEV:-}" ]; then
        [ -x "$BULBA_DEV" ] && { printf '%s\n' "$BULBA_DEV"; return 0; }
        return 1
    fi
    local cand
    if cand=$(command -v bulb-dev 2>/dev/null) && [ -x "$cand" ]; then
        printf '%s\n' "$cand"
        return 0
    fi
    for cand in \
        "$SCRIPT_DIR/../../build/bulb-dev" \
        "$SCRIPT_DIR/../../rust/target/release/bulb-dev" \
        "$SCRIPT_DIR/../../rust/target/debug/bulb-dev"; do
        if [ -x "$cand" ]; then
            printf '%s\n' "$cand"
            return 0
        fi
    done
    return 1
}

dry_run=0
break_lock=0
positional=()
seen_dd=0
for arg in "$@"; do
    if [ "$seen_dd" -eq 0 ]; then
        case "$arg" in
            --dry-run) dry_run=1 ;;
            --break-lock) break_lock=1 ;;
            -h | --help) usage; exit 0 ;;
            --) seen_dd=1 ;;
            -*) die "unknown option: $arg (see --help)" ;;
            *) positional+=("$arg") ;;
        esac
    else
        positional+=("$arg")
    fi
done

[ "${#positional[@]}" -ge 4 ] || { usage >&2; die "need <repo-root> <channel> <arch> <incoming>..."; }

repo_root=${positional[0]}
channel=${positional[1]}
arch=${positional[2]}
incoming_args=("${positional[@]:3}")

case "$channel" in
    official | community) ;;
    *) die "invalid channel '$channel' (want official|community)" ;;
esac

if ! [[ $arch =~ ^[A-Za-z0-9][A-Za-z0-9._+-]*$ ]] || [[ $arch == *".."* ]]; then
    die "invalid arch '$arch' (want a plain token like x86_64)"
fi

# --- expand and validate incoming packages (read-only) -------------------
shopt -s nullglob

declare -a incoming_files=()
add_incoming() {
    local f=$1 base
    [ -f "$f" ] && [ ! -L "$f" ] || die "incoming package is not a regular file: $f"
    [ -s "$f" ] || die "incoming package is empty (corrupt .bulb?): $f"
    base=$(basename -- "$f")
    case "$base" in
        *.bulb) ;;
        *) die "incoming package does not end in .bulb: $f" ;;
    esac
    case "$base" in
        "" | "." | ".." | *"/"* | *"\\"* | *$'\n'*) die "unsafe package file name: $base" ;;
    esac
    incoming_files+=("$f")
}

for p in "${incoming_args[@]}"; do
    if [ -d "$p" ] && [ ! -L "$p" ]; then
        files=("$p"/*.bulb)
        [ "${#files[@]}" -gt 0 ] || die "no .bulb files in incoming dir: $p"
        for f in "${files[@]}"; do
            add_incoming "$f"
        done
    elif [ -e "$p" ]; then
        add_incoming "$p"
    else
        die "incoming path not found: $p"
    fi
done

# Dedupe by basename; same basename with different bytes is refused here
# even in dry-run (read-only hash compare).
declare -A seen_base=()
declare -a incoming_dedup=()
for f in "${incoming_files[@]}"; do
    base=$(basename -- "$f")
    sum=$(sha256_of "$f")
    if [ -n "${seen_base[$base]:-}" ]; then
        [ "${seen_base[$base]}" = "$sum" ] || die "duplicate incoming file $base with different bytes (immutable violation)"
        continue
    fi
    seen_base[$base]=$sum
    incoming_dedup+=("$f")
done
incoming_files=("${incoming_dedup[@]}")

live="$repo_root/$channel/$arch"
parent="$repo_root/$channel"

if [ -e "$live" ] && { [ ! -d "$live" ] || [ -L "$live" ]; }; then
    die "live path exists and is not a plain directory: $live"
fi

# --- dry-run: plan only, zero writes --------------------------------------
if [ "$dry_run" -eq 1 ]; then
    live_count=0
    if [ -d "$live" ]; then
        live_files=("$live"/*)
        [ "${#live_files[@]}" -gt 0 ] || live_files=()
        for f in "${live_files[@]}"; do
            [ -f "$f" ] && [ ! -L "$f" ] || die "live dir contains a non-regular entry: $f"
            case "$(basename -- "$f")" in *.bulb) live_count=$((live_count + 1)) ;; esac
        done
    fi
    dev=$(find_bulb_dev || true)
    printf 'dry-run: no writes will be performed\n'
    printf 'repo-root: %s\nchannel: %s\narch: %s\nlive: %s (%s, %d current .bulb)\n' \
        "$repo_root" "$channel" "$arch" "$live" \
        "$([ -d "$live" ] && printf exists || printf 'does not exist yet')" "$live_count"
    printf 'incoming (%d):\n' "${#incoming_files[@]}"
    for f in "${incoming_files[@]}"; do
        printf '  %s (%s bytes, sha256 %s)\n' "$(basename -- "$f")" "$(stat -c %s -- "$f")" "$(sha256_of "$f")"
    done
    if [ -n "${BULBA_REPO_KEY:-}" ] && [ -f "${BULBA_REPO_KEY:-}" ]; then
        printf 'signing key: %s (present; content checked at publish time)\n' "$BULBA_REPO_KEY"
    else
        printf 'signing key: MISSING (BULBA_REPO_KEY required for a real publish)\n'
    fi
    printf 'bulb-dev: %s\n' "${dev:-not found (required for a real publish)}"
    printf 'plan:\n'
    printf '  1. stage complete new dir in %s/.%s.tmp.XXXXXX (same filesystem)\n' "$parent" "$arch"
    printf '  2. copy live files, then incoming .bulb files (%d total .bulb)\n' \
        $((live_count + ${#incoming_files[@]}))
    printf '  3. bulb-dev repo-add --key <BULBA_REPO_KEY> <staging> <all .bulb> -> index.json + index.json.sig\n'
    printf '  4. refuse duplicate name+version+arch with a different hash vs the live index\n'
    printf '  5. sync, swap staging into place (old live dir removed after), sync\n'
    exit 0
fi

# --- preflight (read-only; failures here leave everything untouched) ------
for cmd in python3 sha256sum sync realpath; do
    command -v "$cmd" >/dev/null 2>&1 || die "required command not found: $cmd"
done

dev=$(find_bulb_dev) || die "bulb-dev not found (set BULBA_DEV=/path/to/bulb-dev)"

[ -n "${BULBA_REPO_KEY:-}" ] || die "BULBA_REPO_KEY is not set (refusing unsigned publish)"
[ -f "$BULBA_REPO_KEY" ] || die "signing key not found: $BULBA_REPO_KEY"
key_hex=$(tr -d '[:space:]' <"$BULBA_REPO_KEY")
[[ $key_hex =~ ^[0-9a-fA-F]{64}$ ]] || die "signing key must be 64 hex chars (32-byte Ed25519 seed from bulb-dev keygen)"

if [ -e "$repo_root" ] && [ ! -d "$repo_root" ]; then
    die "repo-root exists and is not a directory: $repo_root"
fi

# The signing key must never live inside the tree being served. Resolved
# and checked before any mkdir so a key error performs zero writes.
repo_abs=$(realpath -m -- "$repo_root") || die "cannot resolve repo-root: $repo_root"
key_abs=$(realpath -m -- "$BULBA_REPO_KEY") || die "cannot resolve signing key: $BULBA_REPO_KEY"
case "$key_abs" in
    "$repo_abs"/*) die "signing key is inside repo-root (refused): $key_abs" ;;
esac

mkdir -p -- "$parent" || die "cannot create $parent"

if [ -d "$live" ]; then
    stray=$(find "$live" -mindepth 1 ! -type f -print -quit)
    [ -z "$stray" ] || die "live dir contains a non-regular entry (subdir/symlink): $stray"
fi

# --- lock + staging ---------------------------------------------------------
STAGING=""
LOCK_DIR=""
cleanup() {
    if [ -n "$STAGING" ] && [ -d "$STAGING" ]; then
        rm -rf -- "$STAGING" 2>/dev/null || true
    fi
    if [ -n "$LOCK_DIR" ] && [ -d "$LOCK_DIR" ]; then
        rm -f -- "$LOCK_DIR/pid" 2>/dev/null || true
        rmdir -- "$LOCK_DIR" 2>/dev/null || true
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

lock_path="$parent/.${arch}.publish.lock"
lock_age_seconds() {
    local mtime
    mtime=$(stat -c %Y -- "$lock_path" 2>/dev/null) || mtime=0
    if [ "$mtime" -gt 0 ]; then
        printf '%s' $(( $(date +%s) - mtime ))
    else
        printf '0'
    fi
}
lock_pid_of() {
    [ -f "$lock_path/pid" ] || return 0
    tr -dc '0-9' <"$lock_path/pid" 2>/dev/null || true
}

if ! mkdir -- "$lock_path" 2>/dev/null; then
    [ -d "$lock_path" ] || die "cannot create lock dir: $lock_path"
    held_pid=$(lock_pid_of)
    held_age=$(lock_age_seconds)
    held_alive=0
    if [ -n "$held_pid" ] && kill -0 "$held_pid" 2>/dev/null; then
        held_alive=1
    fi
    # nullglob is on: no staging leftovers -> empty array.
    leftover_dirs=("$parent"/."$arch".tmp.*)
    if [ "$held_alive" -eq 1 ]; then
        die "publish lock held by running pid $held_pid (age ${held_age}s): $lock_path
  another publisher is running; if it is hung, stop it first (kill $held_pid), then rerun with --break-lock
  (--break-lock never removes a lock whose holder pid is still running)"
    fi
    if [ -z "$held_pid" ]; then
        holder="no holder pid recorded"
    else
        holder="holder pid $held_pid is not running"
    fi
    if [ "$break_lock" -eq 1 ]; then
        [ -n "$held_pid" ] || die "--break-lock refused: lock has no holder pid: $lock_path (if no publisher runs, remove it manually: rm -rf -- $lock_path)"
        # Re-check right before removing: never break a lock that just came alive.
        now_pid=$(lock_pid_of)
        if [ "$now_pid" != "$held_pid" ] || kill -0 "$now_pid" 2>/dev/null; then
            die "--break-lock aborted: lock changed while checking; retry when no publisher is running"
        fi
        rm -rf -- "$lock_path" || die "cannot remove stale lock: $lock_path"
        for d in "${leftover_dirs[@]}"; do
            rm -rf -- "$d" || die "cannot remove stale staging dir: $d"
            printf 'removed stale staging dir: %s\n' "$d"
        done
        printf 'removed stale publish lock: %s (%s, age %ss)\n' "$lock_path" "$holder" "$held_age"
        mkdir -- "$lock_path" 2>/dev/null || die "cannot create lock dir after --break-lock: $lock_path"
    else
        printf 'publish.sh: stale publish lock: %s (%s, age %ss)\n' "$lock_path" "$holder" "$held_age" >&2
        printf 'publish.sh: if no publisher is running, recover with one of:\n' >&2
        printf 'publish.sh:   publish.sh --break-lock <same arguments>\n' >&2
        printf 'publish.sh:   rm -rf -- %q' "$lock_path" >&2
        if [ "${#leftover_dirs[@]}" -gt 0 ]; then
            printf ' %q' "${leftover_dirs[@]}" >&2
        fi
        printf '\n' >&2
        die "refusing to publish while the lock exists: $lock_path"
    fi
fi

# Only record ownership after a successful mkdir: cleanup must never
# remove a lock held by another publisher.
LOCK_DIR=$lock_path
printf '%s\n' "$$" >"$lock_path/pid" || die "cannot record lock owner pid in $lock_path"

for old_candidate in "$parent"/."$arch".old.*; do
    [ -e "$old_candidate" ] && die "leftover old dir from an interrupted swap: $old_candidate (see README recovery)"
done

STAGING=$(mktemp -d "$parent/.${arch}.tmp.XXXXXX") || die "cannot create staging dir in $parent"

if [ -d "$live" ]; then
    cp -a -- "$live/." "$STAGING/" || die "failed to copy live dir into staging"
fi

for f in "${incoming_files[@]}"; do
    base=$(basename -- "$f")
    dest="$STAGING/$base"
    if [ -e "$dest" ]; then
        if [ "$(sha256_of "$dest")" = "$(sha256_of "$f")" ]; then
            printf 'unchanged (already published): %s\n' "$base"
            continue
        fi
        die "immutable violation: $base already published with different bytes"
    fi
    cp -p -- "$f" "$dest" || die "failed to copy $f into staging"
done

shopt -s nullglob
staged_bulbs=("$STAGING"/*.bulb)
[ "${#staged_bulbs[@]}" -gt 0 ] || die "no .bulb packages to publish (staging is empty)"

# --- regenerate + sign the index with the existing tooling ----------------
# bulb-dev repo-add reads each .bulb's meta.json (corrupt packages fail
# here), recomputes BLAKE3+size, sorts entries, and writes index.json
# plus a hex Ed25519 index.json.sig. It does not copy packages or merge
# an old index, which is why every staged file is passed explicitly.
if ! repo_add_out=$("$dev" repo-add --key "$BULBA_REPO_KEY" "$STAGING" "${staged_bulbs[@]}" 2>&1); then
    printf '%s\n' "$repo_add_out" >&2
    die "bulb-dev repo-add failed (corrupt .bulb or bad key); live dir untouched"
fi
printf '%s\n' "$repo_add_out"

[ -s "$STAGING/index.json" ] || die "repo-add produced no index.json; live dir untouched"
[ -s "$STAGING/index.json.sig" ] || die "repo-add produced no index.json.sig; live dir untouched"
sig_hex=$(tr -d '[:space:]' <"$STAGING/index.json.sig")
[[ $sig_hex =~ ^[0-9a-fA-F]{128}$ ]] || die "index.json.sig is not a 128-char hex Ed25519 signature; live dir untouched"

# Static tree: world-readable files in a world-traversable dir.
chmod 0755 "$STAGING" || die "chmod staging dir failed"
find "$STAGING" -maxdepth 1 -type f -exec chmod 0644 {} + || die "chmod staged files failed"

# --- immutable name+version+arch check (JSON read only; format is
# generated by bulb-dev, never reimplemented here) ---------------------------
live_index=""
[ -f "$live/index.json" ] && live_index="$live/index.json"
if ! python3 - "$STAGING" "$live_index" <<'PYEOF'
import json
import os
import re
import sys

staging, live_index = sys.argv[1], sys.argv[2]

def die(msg):
    print(f"publish.sh: {msg}", file=sys.stderr)
    sys.exit(1)

try:
    with open(os.path.join(staging, "index.json")) as fh:
        cand = json.load(fh)
except Exception as exc:
    die(f"staged index.json does not parse: {exc}")

if cand.get("version") != 2:
    die(f"staged index version is {cand.get('version')!r}, want 2")

packages = cand.get("packages") or []
on_disk = sorted(f for f in os.listdir(staging) if f.endswith(".bulb"))
if len(packages) != len(on_disk):
    die(f"staged index lists {len(packages)} packages but staging holds {len(on_disk)} .bulb files")

seen = {}
seen_files = set()
for entry in packages:
    name, version = entry.get("name", ""), entry.get("version", "")
    arch = entry.get("arch", "")
    fname = entry.get("file", "")
    if not fname or "/" in fname or "\\" in fname:
        die(f"unsafe file name in staged index: {fname!r}")
    if fname in seen_files:
        die(f"duplicate file in staged index: {fname}")
    seen_files.add(fname)
    if not re.fullmatch(r"[0-9a-fA-F]{64}", entry.get("blake3", "")):
        die(f"{fname}: invalid BLAKE3 hash in staged index")
    fpath = os.path.join(staging, fname)
    if not os.path.isfile(fpath):
        die(f"staged index entry has no file: {fname}")
    if os.path.getsize(fpath) != entry.get("size"):
        die(f"{fname}: size mismatch between staged index and file")
    key = (name, version, arch)
    if key in seen:
        if seen[key] != entry["blake3"]:
            die(f"immutable violation: {name} {version} ({arch}) appears twice with different hashes")
        die(f"duplicate package {name} {version} ({arch}) in staged index")
    seen[key] = entry["blake3"]

if live_index:
    try:
        with open(live_index) as fh:
            live = json.load(fh)
    except Exception as exc:
        die(f"live index.json does not parse ({exc}); refusing to overwrite it")
    for entry in live.get("packages") or []:
        key = (entry.get("name", ""), entry.get("version", ""), entry.get("arch", ""))
        if key in seen and seen[key] != entry.get("blake3"):
            die(
                f"immutable violation: {key[0]} {key[1]} ({key[2]}) already published "
                f"with blake3 {entry.get('blake3')}, refusing different hash {seen[key]}"
            )
PYEOF
then
    die "immutable/index check failed; live dir untouched"
fi

sync || die "sync failed before swap; live dir untouched"

index_sha=$(sha256_of "$STAGING/index.json")
index_size=$(stat -c %s -- "$STAGING/index.json")
pkg_count=${#staged_bulbs[@]}

# --- atomic swap ------------------------------------------------------------
# rename(2) cannot replace a non-empty dir, so: live -> .<arch>.old.$$,
# staging -> live, then remove old. If the second rename fails, roll
# back. A kill between the two renames leaves .old + staging + lock
# behind; live is only ever missing in that window and README
# documents the one-command recovery.
old_path=""
if [ -e "$live" ]; then
    old_path="$parent/.${arch}.old.$$"
    mv -- "$live" "$old_path" || die "cannot move live dir aside; staging discarded, live untouched"
fi

if ! mv -- "$STAGING" "$live"; then
    if [ -n "$old_path" ] && [ -d "$old_path" ]; then
        mv -- "$old_path" "$live" 2>/dev/null || true
        printf 'publish.sh: swap failed; previous live dir restored\n' >&2
    fi
    die "cannot move staging into place"
fi
STAGING=""

if [ -n "$old_path" ]; then
    rm -rf -- "$old_path" || printf 'publish.sh: warning: could not remove %s\n' "$old_path" >&2
fi

sync || die "sync failed after swap (publish is live; check storage)"

# --- manifest ----------------------------------------------------------------
live_index_sha=$(sha256_of "$live/index.json")
live_sig_sha=$(sha256_of "$live/index.json.sig")
[ "$live_index_sha" = "$index_sha" ] || die "internal error: live index hash differs from staged hash"

printf 'published channel=%s arch=%s packages=%d incoming=%d\n' "$channel" "$arch" "$pkg_count" "${#incoming_files[@]}"
printf 'index.json sha256=%s size=%s\n' "$live_index_sha" "$index_size"
printf 'index.json.sig sha256=%s\n' "$live_sig_sha"
printf 'live: %s\n' "$live"
for f in "$live"/*.bulb; do
    printf '  %s (%s bytes)\n' "$(basename -- "$f")" "$(stat -c %s -- "$f")"
done
