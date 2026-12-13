# docs-architecture fix f1 (general) — implementer report

Fixed all four issues docs/ARCHITECTURE.md (18+/14- no other file touched):
1 Stale-count paragraph (:455-460) all four sources flagged stale README.md:125 (43) docs/ROADMAP.md:306-309 (55) docs/MODERN-STACK.md:15 (43) catalog itself (recipes/INDEX.toml recipes/README.md:113 both55) States tree65 recipe directories10 untracked running recipes wave catalog updates when work commits No recipes/ files edited.
2 test/ enumeration (:380-382) added mkiso-rootfs.sh present-scripts list.
3 :175-177 kernel note corrected "the config files (kernel/config kernel/arch-config) and the generator are tracked" git ls-files kernel/ lists three files.
4 Citation nudges applied mkiso.sh:97→98 mkiso.sh:143→146 build-uki.sh:73→74 build-uki.sh:74-81→82 boot-cmdline.sh:24-32→33 os.rs:1828→1839 Each new target re-read source in range.
Note .bulba/pipelines/docs-architecture-v2.md does not exist disk worked from issue summary dispatch plus docs-architecture-v1.md.
Agent: f1
Status: PASS
Evidence: markdown parse PASS (python-markdown tables+fenced_code) recipes dirs65 (ls -d recipes/*/) INDEX packages55 (grep -c '^\[\[package\]\]') recipes/README.md:113 says55 git ls-files kernel/=kernel/arch-config kernel/config kernel/mkconfig.sh ls test/*.sh test/*.py=boot-timeline.py e2e.sh mkiso-rootfs.sh secureboot.sh uefi-install.py ventoy-boot.py changed line refs all within file lengths (mkiso.sh150 build-uki.sh174 boot-cmdline.sh44 os.rs3538) git diff --numstat docs/ARCHITECTURE.md=18/14.
Report Files docs/ARCHITECTURE.md only Risks v2 verifier report missing disk findings taken dispatch summary line numbers tied 2026-12-13 snapshot tree still moving (10 untracked recipe dirs shift counts65/65 once committed) No git operations.
