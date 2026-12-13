# Bulb recipes

A recipe is a declarative TOML file, not a shell script with metadata glued on.
Every source is pinned by BLAKE3, builds happen in a disposable directory, and
installation goes into a staging tree (`DESTDIR`) that `bulb-dev` turns into a
deterministic `.bulb` package plus an SBOM.

## Layout

```
recipes/<pkg>/recipe.toml
recipes/<pkg>/...          # local sources or patches
```

## Format

```toml
[package]
name = "hello"
version = "1.0.0"
release = 1                 # default 1
arch = "x86_64"             # default x86_64
desc = "hello"
license = "MIT"
deps = ["libc"]
provides = ["hello"]
conflicts = []

[[source]]
url = "https://example.org/hello-1.0.0.tar.xz"
blake3 = "…64 hex chars…"
strip = 1                   # archive path components to strip
extract = true

[[source]]
path = "fix-build.patch"    # relative to the recipe
blake3 = "…"
extract = false

[build]
env = { CFLAGS = "-O3 -pipe" }
prepare = ["patch -p1 < \"$RECIPE_DIR/fix-build.patch\""]
build = ["./configure --prefix=/usr && make"]
check = ["make check"]
install = ["make DESTDIR=\"$DESTDIR\" install"]
```

Defined phases run in this order: `prepare`, `build`, `check`, `install`. The
`check` phase is optional. Each entry is one `sh -c` command. The build directory
is the extracted first source, or an empty `src` when a recipe has no sources.

Provided environment:

- `DESTDIR` — staging root; install here, never to `/`
- `PREFIX=/usr`
- `SRC_DIR`, `STAGE_DIR`, `RECIPE_DIR`, `CACHE_DIR`
- `SOURCE_DATE_EPOCH=0`, `MAKEFLAGS=-j<n>`
- `CC`, `CXX`, `SYSROOT`, `PKG_CONFIG_*` when `--toolchain <dir>` is given

## Commands

```sh
bulb-dev hash hello-1.0.0.tar.xz
bulb-dev build recipes/hello/recipe.toml --out repo/x86_64 --cache .cache
bulb-dev build-all recipes --out repo/x86_64 --cache .cache --toolchain buildroot/output/host
bulb-dev build recipes/hello/recipe.toml --out repo/x86_64 --cache .cache --no-sandbox
```

Host builds need a C toolchain, `make`, `cmake`, `unzip`, `bsdtar`, `strip`, and `bwrap`.

Builds run under `bwrap` by default: read-only binds for host toolchains and loader
configuration, no network, private `/tmp` and PID/IPC/UTS namespaces. The source
and staging trees are writable binds. `bulb-dev build --no-sandbox` exists for trusted
bootstrap recipes that genuinely need host access. The runtime `bulb build` command
does not expose that flag and rejects recipes with `sandbox = false`.

Built packages are cached by the recipe BLAKE3 in `<cache>/packages/`; a second
build is a copy. Every output also gets `<pkg>.lock.json` with the package hash,
size, recipe hash and source hashes.

`build-all` resolves dependencies between recipes in the tree and builds them in
topological order; external dependencies are left to the repository.

Output:

```
repo/x86_64/hello-1.0.0-r1-x86_64.bulb
repo/x86_64/hello-1.0.0-r1-x86_64.sbom.json
```

Then sign the repository index:

```sh
bulb-dev repo-add --key keys/repo.key repo/x86_64 repo/x86_64/*.bulb
```

## Why this is stricter than PKGBUILD

- Sources are BLAKE3-pinned; a mismatch aborts before anything is built.
- Builds run in a throw-away directory; no state from a previous package leaks in.
- Install is always staged with `DESTDIR`; the package format records every file,
  hash, mode and symlink, and install preflights all of it before writing.
- `.bulb` is deterministic: sorted entries, `mtime=0`, zstd-22, BLAKE3 manifest.
- Every package gets an SBOM with the recipe hash, source hashes and file hashes.
- The repository index is ed25519-signed, and `bulb` verifies packages by BLAKE3.
- No `fakeroot`, no package-manager-specific shell functions, no implicit `$pkgdir`.

Not yet: a syscall sandbox for build scripts or automatic patch stacks. The
recipe format does not hide those limitations.

## Included recipes

`INDEX.toml` is the machine-readable catalog. The current tree contains 65
recipes: 9 official and 56 community. It records each package name, version,
description, SPDX license and channel. All recipes pin their sources and declare an
SPDX license; 58 define a check phase. `INDEX.toml` is not a signed package or
remote recipe repository index.

| Package | Version | SPDX license |
| --- | --- | --- |
| bat | 0.27.0 | MIT OR Apache-2.0 |
| bottom | 0.15.0 | MIT |
| bzip2 | 1.0.8 | BSD-4-Clause |
| ccache | 4.11.3 | GPL-3.0-or-later |
| cmake | 4.5.1 | BSD-3-Clause |
| colordiff | 1.0.22 | GPL-2.0-or-later |
| curl | 8.23.0 | curl |
| delta | 0.23.0 | MIT |
| detox | 1.4.5 | BSD-3-Clause |
| dos2unix | 7.5.7 | BSD-2-Clause |
| duf | 0.9.1 | MIT |
| dust | 1.2.8 | Apache-2.0 |
| ed | 1.22.6 | GPL-2.0-or-later |
| entr | 5.8 | ISC |
| fastfetch | 2.72.0 | MIT |
| fd | 10.5.2 | MIT OR Apache-2.0 |
| fdupes | 2.5.2 | MIT |
| file | 5.45 | BSD-2-Clause |
| fzf | 0.75.0 | MIT |
| git | 2.56.1 | GPL-2.0-or-later |
| gperftools | 2.16 | BSD-3-Clause |
| gzip | 1.13 | GPL-3.0-or-later AND LGPL-2.1-or-later |
| hello | 1.0.0 | MIT |
| htop | 3.5.3 | GPL-2.0-or-later |
| hyperfine | 2.0.0 | MIT OR Apache-2.0 |
| iperf3 | 3.21 | BSD-3-Clause |
| jq | 1.7.1 | MIT |
| just | 1.59.0 | CC0-1.0 |
| lazygit | 0.66.3 | MIT |
| less | 710 | GPL-3.0-or-later |
| lsof | 4.99.5 | BSD-4-Clause |
| ltrace | 0.7.3 | GPL-2.0-or-later |
| lz4 | 1.11.1 | BSD-2-Clause |
| meson | 1.5.2 | Apache-2.0 |
| micro | 2.0.15 | MIT |
| mtr | 0.95 | GPL-2.0-or-later |
| nano | 9.3 | GPL-3.0-or-later |
| ncdu | 1.22 | MIT |
| ninja | 1.13.0 | Apache-2.0 |
| p7zip | 17.06 | LGPL-2.1-or-later |
| parallel | 20261122 | GPL-3.0-or-later |
| pkgconf | 2.5.1 | ISC |
| procs | 0.14.12 | MIT |
| pv | 1.9.27 | GPL-3.0-or-later |
| ripgrep | 16.0.0 | MIT OR Apache-2.0 |
| rsync | 3.5.2 | GPL-3.0-or-later |
| screen | 5.0.1 | GPL-3.0-or-later |
| sd | 1.1.0 | MIT |
| socat | 1.8.1.3 | GPL-2.0-or-later |
| sqlite | 3.50.4 | blessing |
| starship | 1.27.0 | ISC |
| strace | 6.15 | LGPL-2.1-or-later |
| task-spooler | 1.0.4 | GPL-2.0-or-later |
| tmux | 3.8 | ISC |
| tree | 2.2.1 | GPL-2.0-or-later |
| unzip | 6.0 | Info-ZIP |
| valgrind | 3.28.1 | GPL-2.0-or-later |
| wget | 1.25.0 | GPL-3.0-or-later |
| which | 2.23 | GPL-3.0-or-later AND GPL-2.0-or-later AND LGPL-2.0-or-later |
| xz | 5.8.1 | 0BSD AND GPL-2.0-or-later AND LGPL-2.1-or-later |
| yazi | 26.9.1 | MIT |
| zellij | 0.46.1 | ISC |
| zip | 3.0 | Info-ZIP |
| zoxide | 0.10.0 | MIT |
| zstd | 1.6.0 | BSD-3-Clause |

The official channel contains jq, ripgrep, fd, fzf, nano, htop, tmux, zoxide and
bat. These are baseline-safe, simple and smoke-tested. All nine define check
commands. Every other recipe is in the community channel.

Developer-toolchain candidates not added in this wave, with reasons:
`bear`, `cppcheck`, `mold` and `universal-ctags` wait for a later wave;
`scc`, `shfmt`, `gh` and `tokei` need the vendored Go/Rust source decision
first; `rustc`/`cargo`, `clang`/LLVM and `nodejs`/`npm` are too large for a
recipe and `gcc`/`binutils` belong to the toolchain image
(`TOOLCHAIN_DIR`), not the package catalog; `shellcheck` and `hadolint` need a
Haskell toolchain; `python3` waits on the base Python decision.

Build every recipe, including dependency ordering and the sandbox, with:

```sh
./rust/target/release/bulb-dev build-all recipes --out /tmp/recipe-out --cache /tmp/recipe-cache
```

Build one recipe with:

```sh
./rust/target/release/bulb-dev build recipes/ripgrep/recipe.toml --out /tmp/recipe-out --cache /tmp/recipe-cache
```

## Channel policy

Official recipes use upstream release sources, pin the downloaded BLAKE3, build
without network access, install only through `DESTDIR`, and pass a version smoke
test. They must not contain package scripts or repository-specific fields.

Community recipes use the same format and safety rules, but have not met the
official review bar. Optimized v2, v3 and v4 builds are never official.

## Remote recipe repositories

Package and recipe repositories are configured in `/etc/bulb/repos.json`. Add a
remote recipe repository with its trust level and ed25519 public key:

```sh
bulb repo add bur https://example.org/recipes \
  --kind recipe --trust community --key "<64-hex-public-key>"
bulb recipe search jq
bulb build jq --allow-community --out /tmp/recipe-out
```

`bulb repo add` records the key fingerprint. A recipe repository publishes
`recipes.json` and `recipes.json.sig`; `bulb` verifies the catalog signature with
the configured key. It rejects a recipe repository without a key unless
`--insecure` is set. Each downloaded `recipe.toml` must match the size and BLAKE3
hash in the signed catalog, and its package identity must match the catalog
entry. Remote recipes may use only HTTP(S) sources, not local source paths.

Community recipes require `--allow-community` or interactive confirmation.
`bulb build` requires `--allow-local` for local recipe files. When
`/etc/bulb/repos.json` is absent,
`bulb` reads the legacy `/etc/bulb/repos.conf` as official package repositories.

## BUR and official portability

BUR consumes this native format directly; do not translate a recipe into a
PKGBUILD. Copy the package directory unchanged into the BUR checkout and build
it with the same command:

```sh
cp -a recipes/jq /path/to/bur/recipes/
/path/to/bulb-dev build-all /path/to/bur/recipes --out /tmp/bur-out --cache /tmp/bur-cache
```

After review, the BUR maintainer regenerates repository metadata from the recipes
and `INDEX.toml`, builds the accepted set, and signs the resulting repository
with `bulb-dev repo-add`.

## CPU variant policy

Every recipe keeps `arch = "x86_64"`. Baseline v1 is the official default.
`x86_64-v2`, `x86_64-v3` and `x86_64-v4` builds live in separate optimized
repositories and are selected by the builder, not by recipe fields. See
[`docs/VARIANTS.md`](../docs/VARIANTS.md) for CPU requirements, CPUID selection
and fallback rules.

## Adding a recipe

Download the official upstream release, compute its BLAKE3 with
`bulb-dev hash <file>`, and pin that value in `recipe.toml`. Build the recipe in
the sandbox and run its check phase when one is defined. Official recipes must
define a smoke check. Use the community channel until the official review
requirements are met.
