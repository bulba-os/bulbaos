# docs-architecture reverify v1 (post-fix) — claims

No blocking findings.
- docs/ARCHITECTURE.md:458-463 matches tree 65 recipe dirs=55 tracked+10 untracked catalog55.
- Non-blocking note commit fe4b1b9 also contains three .bulba/pipelines/ records besides docs/ARCHITECTURE.md f1 "no other file touched" loose no product file other than doc changed.

Agent: v1
Status: PASS
Evidence: Markdown parse PASS python-markdown tables+fenced_code 33293 bytes HTML5 tables rendered Stale counts ls -d recipes/*/=65 untracked ?? recipes/=10 (ccache cmake git gperftools ltrace meson ninja pkgconf sqlite valgrind) tracked dirs=55 (57 second-level names minus top-level INDEX.toml/README.md) grep -c '^\[\[package\]\]' recipes/INDEX.toml=55 recipes/README.md:113 says55 Sources read README.md:125 says43 ROADMAP.md:306-309 says55 working-tree recount MODERN-STACK.md:15 says43 catalog55 All four flagged stale paragraph test/ list ls test/*.sh test/*.py=boot-timeline.py e2e.sh mkiso-rootfs.sh secureboot.sh uefi-install.py ventoy-boot.py Doc:380-382 names all six git show --numstat fe4b1b9 -- test/ empty git status test/ clean no deletions HEAD~1..HEAD no tampering Kernel note git ls-files kernel/=kernel/arch-config kernel/config kernel/mkconfig.sh matching:175-177 Citations50 distinct cited paths241 citations0 missing0 out range Spot-read mkiso.sh:98 (kernel copy) mkiso.sh:146 (sign-iso) build-uki.sh:82 (initramfs refusal) boot-cmdline.sh:33 (subvol=@root-next slot B) os.rs:1839 (pub fn update) all match doc claims Commit fe4b1b9 docs/ARCHITECTURE.md18/14 plus pipeline records12/0,70/0,3/3.
Issues: none
