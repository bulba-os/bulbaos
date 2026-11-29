# Native package recipes

Official repositories and BUR use the same `recipe.toml` schema and the same
`bulb-dev` commands. A recipe moved from BUR to an official repository needs
review and signing, not conversion. Repository trust is stored in repository
metadata and is never added to a recipe.

## Folder layout

```text
hello/
├── recipe.toml
├── README.md
├── .gitignore
└── src/
    └── README
```

`recipe.toml` declares `[package]`, one or more `[[source]]` entries, `[build]`
commands, and optional `[[subpackage]]` entries. Every source is pinned by a
64-character hexadecimal BLAKE3 hash. Build commands run with `DESTDIR`,
`PREFIX`, `SRC_DIR`, `STAGE_DIR`, and `SOURCE_DATE_EPOCH` set.

## Scaffold

```sh
bulb-dev new hello --name hello --version 1.0.0 --desc "Hello package" --license MIT
```

The generated recipe is immediately valid. It packages `src/README` into
`/usr/share/doc/hello/README`. Replace the placeholder source and install
command with the real package inputs. To add another local source, uncomment
the example and fill in its hash:

```sh
bulb-dev hash hello/src/example.txt
```

Optional dependencies can be repeated:

```sh
bulb-dev new hello --name hello --version 1.0.0 --dep glibc --dep zlib
```

## Validate

```sh
bulb-dev validate hello
bulb-dev validate hello/recipe.toml
```

Validation uses the same recipe loader as the build command. It prints the
package name, version, and source count, and fails if a source hash is missing,
not 64 characters, or not hexadecimal.

## Build

Repository maintainers can build with `bulb-dev`:

```sh
bulb-dev build hello/recipe.toml --out repo/x86_64 --cache .cache
bulb-dev hash repo/x86_64/hello-1.0.0-r1-x86_64.bulb
```

The runtime exposes the same build engine for local recipes:

```sh
bulb build hello/recipe.toml --allow-local --out build
```

`bulb build` always requires the recipe sandbox and rejects `sandbox = false`.
The sandbox uses `bubblewrap` (`bwrap`), which must be installed. Builds emit a
native `.bulb`, an SBOM, and a lock file. Recipe signatures are not implemented;
repository index signing remains the trust boundary for published packages.

There is no `PKGBUILD` execution path and no AUR-helper integration. Use a native
recipe for packages that are not already available as signed `.bulb` packages.
