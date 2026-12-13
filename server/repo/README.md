# Repo server — static layout and atomic publish

Plain static HTTPS (any dumb file server) for `.bulb` packages plus a
signed `index.json` per channel. Decision: `docs/HOSTING.md` §1/§4
(Q02 in `docs/TASKS-100.md`). This directory contains only the publish
script and this layout doc; the served tree itself is a deployment
artifact and must live **outside git** (pick a `<repo-root>` such as
`/srv/bulba-repo`). `*.bulb` is gitignored in this repo, but
`index.json` is not — never use a tracked directory as `<repo-root>`.

## Layout

```
<repo-root>/                     # any static host docroot/prefix
  official/
    x86_64/
      index.json                 # {version:2, packages:[...]}, <=16 MiB
      index.json.sig             # 128 hex chars, Ed25519 over index.json
      bulb-0.2.0.bulb            # immutable files, names as built
      hello-1.0.0-r1-x86_64.bulb
    aarch64/
      index.json
      index.json.sig
      ...
  community/
    x86_64/
      ...
```

Channels are exactly `official` and `community`. One index per
`<channel>/<arch>/`, matching the client URL shape
`https://packages.example.org/core/x86_64` with `index.json` /
`index.json.sig` at that path (`rust/README.md:16,40`).

## Publish

```sh
BULBA_REPO_KEY=/srv/keys/official.key \
  server/repo/publish.sh /srv/bulba-repo official x86_64 ./out-packages
BULBA_REPO_KEY=/srv/keys/community.key \
  server/repo/publish.sh /srv/bulba-repo community x86_64 ./out-packages
server/repo/publish.sh --dry-run /srv/bulba-repo official x86_64 ./out-packages
```

- Positional form: `publish.sh [--dry-run] [--break-lock] <repo-root>
  <channel> <arch> <incoming>...`, where each `<incoming>` is a directory of `.bulb`
  files or a single `.bulb` file. Packages already live in the channel
  dir are carried forward; every publish regenerates the full index.
- `BULBA_REPO_KEY` (required unless `--dry-run`): path to the 32-byte
  Ed25519 seed as 64 hex chars, written by `bulb-dev keygen`. Never
  hardcoded, never committed, and a key path inside `<repo-root>` is
  refused. Missing/bad key exits nonzero before anything is written
  (not even an empty `<channel>/` dir).
- `BULBA_DEV` (optional): bulb-dev path. Default `$PATH`, then
  `../../build/bulb-dev`, then `rust/target/{release,debug}/bulb-dev`
  relative to this script.
- `--dry-run` prints the plan (incoming files with sizes/hashes, live
  count, key/bulb-dev status) and performs zero writes. The
  name+version immutable check needs a generated index, so it runs
  only on a real publish.

### How a publish works

1. Preflight (read-only): channel/arch shape, incoming `.bulb` files
   exist and are non-empty, key present and 64-hex, bulb-dev found.
   Any failure exits nonzero with the live dir untouched.
2. Lock: create `<repo-root>/<channel>/.<arch>.publish.lock`
   (atomic `mkdir`) and record the owner pid in `<lock>/pid`; a second
   concurrent publisher is refused. If the lock already exists, the
   holder pid and lock age are reported: a live pid means a publisher
   is running; a dead pid (SIGKILL/power loss) is reported as stale
   with exact recovery commands (see below).
3. Stage: `mktemp -d` a `<channel>/.<arch>.tmp.XXXXXX` dir on the same
   filesystem as the live dir. Copy all live files, then incoming
   `.bulb` files under their existing names. Same name + same bytes =
   idempotent no-op; same name + different bytes = refused here.
4. Index + sign (existing tooling, no reimplementation):
   `bulb-dev repo-add --key $BULBA_REPO_KEY <staging> <every staged
   .bulb>` (`rust/src/repo.rs:430` `repo_add`). It reads each
   package's `meta.json` — corrupt `.bulb` files fail here — recomputes
   BLAKE3 + size (`util::sha256_file` is BLAKE3 despite the name,
   `rust/src/util.rs:52`), sorts by name/version, and writes
   `index.json` plus `index.json.sig` (hex Ed25519 over the exact
   index bytes, `rust/src/repo.rs:421`). bulb-dev has no standalone
   `verify` for `.bulb` (`validate` is recipe-only), so `repo-add`'s
   meta parse is the corrupt check; full payload integrity is
   enforced by the client on download (size + BLAKE3 vs the index,
   `rust/src/repo.rs:360`).
5. Immutable check: the staged index is compared with the live index
   (JSON read only). Same `name+version+arch` with a different BLAKE3
   — in the candidate itself or versus live — is refused. Entry
   files/sizes/BLAKE3 shape are also cross-checked against staging.
6. `sync`, then swap: `rename` cannot replace a non-empty dir, so the
   script renames live → `.<arch>.old.$$`, staging → live (rollback
   renames `.old` back if that fails), removes `.old`, and `sync`s
   again. Files-first/index-last from `docs/HOSTING.md` §4 holds
   inside staging: the live index stays served until the complete new
   dir replaces it in one directory rename. The script prints a
   manifest: package count and `sha256(index.json)` (plus its size
   and the sig's sha256).

### Refusals (all exit nonzero, live dir byte-identical)

| Case | Where caught |
|---|---|
| No/invalid `BULBA_REPO_KEY`, key inside repo-root | preflight |
| bulb-dev not found | preflight |
| Bad channel (not `official`/`community`) or arch with path separators/`..` | args |
| Empty/missing/non-`.bulb` incoming path | expansion |
| Same file name, different bytes (vs live or within batch) | staging copy |
| Same `name+version+arch`, different BLAKE3 (vs live index or in batch) | step 5 |
| Corrupt `.bulb` (unreadable meta) | `bulb-dev repo-add` |
| Another publisher holds the lock (stale lock: use `--break-lock`); leftover `.old` from a killed swap | lock/swap |
| Live dir contains a subdir or symlink | preflight |

### Recovery after SIGKILL / power loss mid-publish

`cleanup` (trap) removes staging + lock on normal errors and on
SIGINT/SIGTERM. SIGKILL and power loss cannot run the trap, so
leftovers are possible; none of them is ever served. The next publish
detects them and refuses with the holder pid, the lock age, and exact
recovery commands:

- Preferred: rerun the same command with `--break-lock`. It removes
  the lock and any leftover `.<arch>.tmp.*` staging dirs, but only
  after re-checking that the recorded holder pid is not running. It
  refuses while that pid is alive (stop the publisher first) and when
  the lock has no recorded pid (confirm with `ps`, then remove it
  manually).
- Manual: after confirming no publisher is running,
  `rm -rf <channel>/.<arch>.publish.lock <channel>/.<arch>.tmp.*` and
  republish.

Leftover-specific notes:

- Killed before the swap: live dir is intact; the staging + lock
  leftovers are inert.
- Killed between the two swap renames: `<arch>` is missing and
  `.<arch>.old.$$` holds the previous complete dir. Restore with
  `mv <channel>/.<arch>.old.$$ <channel>/<arch>`, remove the lock and
  any `.<arch>.tmp.*` staging, then republish. (Or, if the staging
  dir contains a complete `index.json` + `index.json.sig`, it can be
  renamed into place instead — but restoring `.old` is the safe path.)
- A leftover `.<arch>.old.*` blocks new publishes until removed or
  restored, by design; `--break-lock` never touches it because it may
  hold the only complete copy of the channel.

## Serving

Any static file server rooted at `<repo-root>` — no directory
listing, no CGI, no TLS termination logic in the script (terminate
HTTPS at the host). For local tests only:

```sh
python3 -m http.server 8080 --bind 127.0.0.1 --directory /srv/bulba-repo
```

Client contract (`rust/src/repo.rs`, the wire format this layout
matches exactly):

- `GET {url}/index.json`, capped at 16 MiB; must parse as
  `{version:2, packages:[{name,version,arch,...,file,size,blake3}]}`
  (`load_index`, `rust/src/repo.rs:274`). Entries are filtered to the
  repo arch (`any`/`all`/`noarch` always pass).
- `GET {url}/index.json.sig`: the file is `index.json` + `.sig`
  appended — **not** `index.sig`. Hex text (128 chars + optional
  whitespace), Ed25519 signature over the exact `index.json` bytes,
  verified against the configured repo pubkey
  (`verify_signature`, `rust/src/repo.rs:242`).
- `GET {url}/<file>` per entry; size + BLAKE3 checked before use.
- Keyless repos are fail-closed: without a configured pubkey the
  client refuses unless `--insecure` (`rust/src/repo.rs:275`).
  `http://` URLs work in tests (`read_url_limited`,
  `rust/src/repo.rs:219`); production must be HTTPS.

Configure a client root like this (pubkey hex from `bulb-dev keygen`
stdout; the secret half stays on the publisher):

```sh
bulb --root /path/to/root repo add official \
  https://repo.example.org/official/x86_64 \
  --kind package --trust official --arch x86_64 --key <pubkey-hex>
bulb --root /path/to/root sync
bulb --root /path/to/root install hello
```

`--trust official|verified` installs need no extra flag; `community`
packages need `--allow-community` (`rust/src/install.rs:20`).

## Out of scope

- `recipes.json` recipe catalogs: a separate repo *kind*, published
  with `bulb-dev recipe-repo-add` into its own dir. This script never
  regenerates it (a pre-existing `recipes.json` in a package dir is
  carried forward untouched by the staging copy).
- Shipped repo URL/pubkey in the image (`overlay/etc/bulb` does not
  exist yet, `docs/HOSTING.md` §4) and the real production key/host:
  Q02 follow-ups once a host exists.
- Pruning old `.bulb` versions: files are immutable and only ever
  added by this script; retention/pruning is a separate policy.
