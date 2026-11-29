# CPU variants

## Baseline

`x86_64` is the baseline architecture level, called v1 in this document. It is
the only architecture value in the official recipe tree and the default for
official packages. A baseline package must run on any x86_64 CPU supported by
BulbaOS. Builds must not add `-march=native` or require instructions above the
baseline.

The optimized levels are:

| Level | Required CPU features | Repository |
| --- | --- | --- |
| `x86_64` (v1) | Baseline x86_64 | Official |
| `x86_64-v2` | SSE4.2, POPCNT | Separate optimized repository |
| `x86_64-v3` | AVX2, BMI2, FMA | Separate optimized repository |
| `x86_64-v4` | AVX-512 family | Separate optimized repository |

V2, v3 and v4 packages are never mixed into the official repository. V4 is
rare and is never a default.

## Recipe portability

Every recipe keeps `arch = "x86_64"`, regardless of the selected CPU level.
The recipe does not contain a variant field, CPU flags, repository name or
official/community marker. The same recipe can be copied unchanged between the
official tree and BUR.

CPU selection belongs to the builder. The planned interface is:

```sh
bulb-dev build recipes/ripgrep/recipe.toml --variant x86_64-v3 \
  --out /tmp/recipe-out-v3 --cache /tmp/recipe-cache-v3
```

The current builder emits baseline packages. Optimized builders and repositories
must implement the flag without changing recipe files.

## Install-time selection

The target `bulb` behavior is to detect CPUID, choose the highest supported
variant available in the configured optimized repository, and fall back to the
next lower level when a package or feature set is missing. The fallback order is
v4, v3, v2, then baseline v1. A CPU without the required features must never
receive a higher-level package.

Official repositories expose only v1, so an official-only installation always
uses the baseline. Optimized repositories are opt-in and must keep their package
metadata and signing keys separate from the official repository.
