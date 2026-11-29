#!/usr/bin/env python3
"""Prune the vendored zed workspace to the crate graph needed by GPUI on Linux.

Cargo resolves every workspace member, which makes it fetch unrelated git
dependencies (tree-sitter, livekit, ...). This script keeps only the
transitive path-dependency closure of the GPUI crates.
"""
import os
import re
import sys
import tomllib

ZED = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "installer", "vendor", "zed"))
ROOTS = ["gpui", "gpui_platform", "gpui_linux", "gpui_wgpu", "bulba-installer"]
# Non-Linux platform backends are irrelevant here and pull extra dependencies.
DROP_TARGETS = ("macos", "ios", "windows", "wasm")


def norm(p):
    return os.path.normpath(p).replace(os.sep, "/")


def load(rel):
    with open(os.path.join(ZED, rel, "Cargo.toml"), "rb") as f:
        return tomllib.load(f)


def main():
    with open(os.path.join(ZED, "Cargo.toml"), "rb") as f:
        ws = tomllib.load(f)
    wsdeps = ws["workspace"]["dependencies"]

    # name -> workspace-relative path for internal crates
    internal = {}
    for name, spec in wsdeps.items():
        if isinstance(spec, dict) and "path" in spec:
            internal[name] = norm(spec["path"])

    # crate dir -> package name
    pkgname = {}
    for rel in set(internal.values()) | {"crates/bulba-installer"}:
        try:
            pkgname[rel] = load(rel)["package"]["name"]
        except FileNotFoundError:
            pass

    # reverse: package name -> dir
    byname = {v: k for k, v in pkgname.items()}

    def deps(rel):
        m = load(rel)
        out = []
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            out.extend(m.get(section, {}).items())
        for target, tbl in m.get("target", {}).items():
            if any(d in target for d in DROP_TARGETS):
                continue
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                out.extend(tbl.get(section, {}).items())
        return out

    def resolve(depname, spec):
        if isinstance(spec, dict):
            if "path" in spec:
                return norm(os.path.join(rel_dir, spec["path"]))
            if spec.get("workspace"):
                return internal.get(depname)
        return None

    # BFS
    todo = []
    for root in ROOTS:
        todo.append(byname.get(root, f"crates/{root}"))
    seen = set()
    while todo:
        rel = todo.pop()
        if rel in seen or rel not in pkgname:
            continue
        seen.add(rel)
        global rel_dir
        rel_dir = rel
        for depname, spec in deps(rel):
            p = resolve(depname, spec)
            if p and p not in seen:
                todo.append(p)

    members = sorted(seen)
    print("members:", len(members))
    for m in members:
        print(" ", m)

    path = os.path.join(ZED, "Cargo.toml")
    text = open(path).read()
    block = "members = [\n" + "".join(f'    "{m}",\n' for m in members) + "]"
    new, n = re.subn(r"members = \[.*?\]", block, text, count=1, flags=re.S)
    if n != 1:
        sys.exit("could not replace members")
    open(path, "w").write(new)
    print("workspace pruned")


if __name__ == "__main__":
    main()
