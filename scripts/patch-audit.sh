#!/usr/bin/env bash
# patch-audit.sh - drift check: pristine buildroot + patches/buildroot/*.patch
# vs the real buildroot/ tree.
#
# Evidence: patch-integrity pipeline findings (mesa3d upstream patch files
# absent in tree, librsvg lesson) - manual audits kept rediscovering drift,
# so this makes it repeatable. Exits 0 iff there is no drift beyond the
# KNOWN allowlists below.
#
# Env overrides (defaults are repo paths relative to this script):
#   ROOT          repo root            (default: script dir/..)
#   BUILDROOT_DIR tree under audit     (default: $ROOT/buildroot)
#   PATCH_DIR     patch directory      (default: $ROOT/patches/buildroot)
#   TARBALL       pristine tarball     (default: $ROOT/dl/buildroot-2026.08.2.tar.xz)
#   BUILDROOT_TARBALL  alias for TARBALL
# No network access is attempted; a missing tarball is a hard error.
set -u

SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=${ROOT:-$(dirname "$SCRIPT_DIR")}
BUILDROOT_DIR=${BUILDROOT_DIR:-$ROOT/buildroot}
PATCH_DIR=${PATCH_DIR:-$ROOT/patches/buildroot}
TARBALL=${TARBALL:-${BUILDROOT_TARBALL:-$ROOT/dl/buildroot-2026.08.2.tar.xz}}

# KNOWN drift: real-only files that are expected in the tree.
# - bulba_minimal_defconfig / bulba_v3_defconfig: untracked local defconfigs.
# - bulba_defconfig: copied into buildroot/configs/ by the Makefile
#   `configure` target from config/bulba_defconfig.
KNOWN_ONLY_IN_TREE=(
  "configs/bulba_defconfig"
  "configs/bulba_minimal_defconfig"
  "configs/bulba_v3_defconfig"
)

# KNOWN drift: pristine-only files absent from the tree.
# - mesa3d 0004/0005: upstream patches present in buildroot-2026.08.2 but
#   absent in the tree (patch-integrity finding). Reported under KNOWN so
#   the absence stays visible without failing the audit.
KNOWN_ONLY_IN_PRISTINE=(
  "package/mesa3d/0004-src-util-u_math.c-do-not-use-arm-fpu-instructions-if.patch"
  "package/mesa3d/0005-src-intel-compiler-jay-jay_ir.h-do-not-used-typed-en.patch"
)

fail() {
  printf 'patch-audit: error: %s\n' "$*" >&2
  exit 2
}

[ -f "$TARBALL" ] || fail "tarball not found: $TARBALL (place buildroot-2026.08.2.tar.xz there; no network access attempted)"
[ -d "$BUILDROOT_DIR" ] || fail "buildroot tree not found: $BUILDROOT_DIR"
[ -d "$PATCH_DIR" ] || fail "patch directory not found: $PATCH_DIR"

TMP=$(mktemp -d) || fail "mktemp failed"
trap 'rm -rf "$TMP"' EXIT

# Dummy parent repo mirrors the real layout (repo root is the parent of
# buildroot/) so git apply sees the same discovery/ceiling behaviour as
# the Makefile patch loop.
FAKEREPO="$TMP/repo"
mkdir -p "$FAKEREPO" || fail "cannot create $FAKEREPO"
git init -q "$FAKEREPO" || fail "git init failed in $FAKEREPO"
tar -xf "$TARBALL" -C "$FAKEREPO" || fail "failed to extract $TARBALL"

PRISTINE=$(find "$FAKEREPO" -mindepth 1 -maxdepth 1 -type d ! -name .git -print -quit)
[ -n "$PRISTINE" ] || fail "no pristine directory extracted from $TARBALL"
[ -d "$PRISTINE" ] || fail "extracted pristine directory missing: $PRISTINE"

# Apply patches in glob (loop) order, same mechanism as the Makefile
# `configure` loop: GIT_CEILING_DIRECTORIES=<repo root> git -C <tree> apply,
# --check first, reverse --check means already applied, "Skipped patch" is
# a hard failure.
shopt -s nullglob
patch_files=("$PATCH_DIR"/*.patch)
shopt -u nullglob
PATCH_COUNT=0
for p in "${patch_files[@]}"; do
  PATCH_COUNT=$((PATCH_COUNT + 1))
  if GIT_CEILING_DIRECTORIES="$FAKEREPO" git -C "$PRISTINE" apply --check "$p" 2>/dev/null; then
    out=$(GIT_CEILING_DIRECTORIES="$FAKEREPO" git -C "$PRISTINE" apply --verbose "$p" 2>&1) || {
      printf '%s\n' "$out" >&2
      fail "failed to apply patch: $p"
    }
  elif ! out=$(GIT_CEILING_DIRECTORIES="$FAKEREPO" git -C "$PRISTINE" apply --reverse --check --verbose "$p" 2>&1); then
    printf '%s\n' "$out" >&2
    fail "cannot apply or verify already-applied patch: $p"
  else
    printf 'patch-audit: already applied (reverse-check ok): %s\n' "$p"
  fi
  case "$out" in
    *"Skipped patch"*)
      printf '%s\n' "$out" >&2
      fail "patch was skipped, refusing hollow audit: $p"
      ;;
  esac
done

# List relative file/symlink paths, excluding build artifacts:
# output/, dl/, build/ and .git dirs (any depth), __pycache__, *.log,
# .config* (plus ..config*), *.pyc.
list_files() {
  local dir=$1 out_file=$2
  (cd "$dir" && find . \
      -type d \( -name output -o -name dl -o -name build -o -name .git -o -name __pycache__ \) -prune \
      -o \( -type f -o -type l \) ! -name '*.log' ! -name '.config*' ! -name '..config*' ! -name '*.pyc' -print) \
    | sed 's|^\./||' | LC_ALL=C sort > "$out_file"
}

list_files "$PRISTINE" "$TMP/pristine.txt"
list_files "$BUILDROOT_DIR" "$TMP/tree.txt"

LC_ALL=C comm -23 "$TMP/tree.txt" "$TMP/pristine.txt" > "$TMP/only_in_tree.txt"
LC_ALL=C comm -13 "$TMP/tree.txt" "$TMP/pristine.txt" > "$TMP/only_in_pristine.txt"
LC_ALL=C comm -12 "$TMP/tree.txt" "$TMP/pristine.txt" > "$TMP/common.txt"

is_known() {
  local needle=$1; shift
  local item
  for item in "$@"; do
    [ "$item" = "$needle" ] && return 0
  done
  return 1
}

known_tree="$TMP/known_tree.txt";   : > "$known_tree"
unknown_tree="$TMP/unknown_tree.txt"; : > "$unknown_tree"
while IFS= read -r f; do
  if is_known "$f" "${KNOWN_ONLY_IN_TREE[@]}"; then
    printf '%s\n' "$f" >> "$known_tree"
  else
    printf '%s\n' "$f" >> "$unknown_tree"
  fi
done < "$TMP/only_in_tree.txt"

known_pristine="$TMP/known_pristine.txt";     : > "$known_pristine"
unknown_pristine="$TMP/unknown_pristine.txt"; : > "$unknown_pristine"
while IFS= read -r f; do
  if is_known "$f" "${KNOWN_ONLY_IN_PRISTINE[@]}"; then
    printf '%s\n' "$f" >> "$known_pristine"
  else
    printf '%s\n' "$f" >> "$unknown_pristine"
  fi
done < "$TMP/only_in_pristine.txt"

different="$TMP/different.txt"; : > "$different"
identical_count=0
different_count=0
while IFS= read -r f; do
  real_path="$BUILDROOT_DIR/$f"
  pristine_path="$PRISTINE/$f"
  if [ -L "$real_path" ] || [ -L "$pristine_path" ]; then
    if [ -L "$real_path" ] && [ -L "$pristine_path" ] && \
       [ "$(readlink "$real_path")" = "$(readlink "$pristine_path")" ]; then
      identical_count=$((identical_count + 1))
    else
      different_count=$((different_count + 1))
      printf '%s\n' "$f" >> "$different"
    fi
  elif cmp -s -- "$real_path" "$pristine_path"; then
    identical_count=$((identical_count + 1))
  else
    different_count=$((different_count + 1))
    printf '%s\n' "$f" >> "$different"
  fi
done < "$TMP/common.txt"

count_lines() { wc -l < "$1" | tr -d ' '; }

known_total=$(( $(count_lines "$known_tree") + $(count_lines "$known_pristine") ))
unknown_tree_count=$(count_lines "$unknown_tree")
unknown_pristine_count=$(count_lines "$unknown_pristine")

printf 'patch-audit: tarball=%s\n' "$TARBALL"
printf 'patch-audit: patches applied=%s (dir=%s)\n' "$PATCH_COUNT" "$PATCH_DIR"
printf 'patch-audit: tree=%s\n' "$BUILDROOT_DIR"
printf 'summary: identical=%s only-in-tree=%s only-in-pristine=%s different=%s known=%s\n' \
  "$identical_count" \
  "$(( $(count_lines "$known_tree") + unknown_tree_count ))" \
  "$(( $(count_lines "$known_pristine") + unknown_pristine_count ))" \
  "$different_count" "$known_total"

printf '\n== KNOWN (allowlisted drift) ==\n'
if [ "$known_total" -eq 0 ]; then
  printf '(none)\n'
else
  while IFS= read -r f; do printf '[only-in-tree] %s\n' "$f"; done < "$known_tree"
  while IFS= read -r f; do printf '[only-in-pristine] %s\n' "$f"; done < "$known_pristine"
fi

printf '\n== DIFFERENT ==\n'
if [ "$different_count" -eq 0 ]; then printf '(none)\n'; else cat "$different"; fi

printf '\n== ONLY-IN-TREE (unknown) ==\n'
if [ "$unknown_tree_count" -eq 0 ]; then printf '(none)\n'; else cat "$unknown_tree"; fi

printf '\n== ONLY-IN-PRISTINE (unknown) ==\n'
if [ "$unknown_pristine_count" -eq 0 ]; then printf '(none)\n'; else cat "$unknown_pristine"; fi

if [ "$different_count" -eq 0 ] && [ "$unknown_tree_count" -eq 0 ] && [ "$unknown_pristine_count" -eq 0 ]; then
  printf '\nRESULT: PASS\n'
  exit 0
fi

printf '\nRESULT: FAIL (different=%s only-in-tree-unknown=%s only-in-pristine-unknown=%s)\n' \
  "$different_count" "$unknown_tree_count" "$unknown_pristine_count"
exit 1
