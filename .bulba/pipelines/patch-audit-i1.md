# patch-audit i1 (general) — implementer report

Implemented scripts/patch-audit.sh (new executable) + patch-audit phony target Makefile only. Script extracts pristine tarball mktemp fakerepo (git init dummy parent GIT_CEILING_DIRECTORIES=$FAKEREPO mirroring Makefile configure loop Makefile:18-36 same --check/--reverse --check/Skipped patch logic) applies all9 patches diffs vs buildroot/ excluding output/ dl/ build/ .git __pycache__ *.log .config* ..config* *.pyc. Env overrides ROOT BUILDROOT_DIR PATCH_DIR TARBALL (BUILDROOT_TARBALL alias). One deviation spawn text configs/bulba_defconfig added KNOWN_ONLY_IN_TREE alongside named minimal/v3 defconfigs comment citing configure cp Makefile:17 without it audit never PASS configured tree.
Real-tree audit verbatim summary (make patch-audit exit0 ~20s no comm warnings after LC_ALL=C fix):
summary: identical=15286 only-in-tree=3 only-in-pristine=2 different=0 known=5
== KNOWN (allowlisted drift) ==
[only-in-tree] configs/bulba_defconfig
[only-in-tree] configs/bulba_minimal_defconfig
[only-in-tree] configs/bulba_v3_defconfig
[only-in-pristine] package/mesa3d/0004-src-util-u_math.c-do-not-use-arm-fpu-instructions-if.patch
[only-in-pristine] package/mesa3d/0005-src-intel-compiler-jay-jay_ir.h-do-not-used-typed-en.patch
RESULT: PASS

Agent: i1
Status: PASS
Evidence: bash -n scripts/patch-audit.sh ok make patch-audit exit0 (identical15286 only-in-tree3 only-in-pristine2 different0 known5 patches9) tamper proof fake tarball/tree via BUILDROOT_DIR/PATCH_DIR/TARBALL overrides exit1 DIFFERENT lists file.txt (identical1 different1) missing tarball exit2 clear no-network error df48G before/after git status M Makefile ?? scripts/patch-audit.sh no git ops.
Report Files scripts/patch-audit.sh (new) Makefile (patch-audit .PHONY+target only check hunk working-tree diff concurrent work untouched) Risks any-depth build/ and *.log excludes could theoretically mask legit drift (pristine no build/ dirs one .log fixture excluded both sides equally) newline-in-filename not handled (none buildroot).
