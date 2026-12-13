# capture-librsvg-patch v2 — behaviour under clean tree remaining drift audit

/tmp only real tree untouched:
- Necessity proven pristine package/librsvg/librsvg.mk:16 (HOST_LIBRSVG_CONF_OPTS=--enable-introspection=no sha fd4efaf2...) lacks tree hand edits buildroot/package/librsvg/librsvg.mk:16 (--disable-tools) :34-38 (LIBRSVG_DISABLE_CONVERT hook). Reverting only that file /tmp copy rerunning loop recreated tree file byte-identical 0008 required reproduce.
- Sufficiency pristine tarball extract + verbatim repo Makefile:16-37 loop (cmp vs repo Makefile identical) all9 patches /tmp/opencode/v2-librsvg-clean/fake librsvg.mk sha e9e3bcc4... cmp vs real tree rc0. Explicit sequential git apply --check/--verbose second fresh pristine 9/9 rc0 0 fail 0 skip 0008 last no conflicts same final sha.
- Idempotence applied fake forward --check rc1 (expected) --reverse --check rc0 second make configure rc0 sha unchanged hook count3 (no double-apply).
- Configure proven not skipped all three make configure runs /tmp ended bulba_defconfig writing .config rc0 BR2_PACKAGE_LIBRSVG=y generated config.
- Residual drift (manifests excl top output/ dl/ .git __pycache__ pristine15248/fake15266/real15279 files) patch-touched scope29 paths=28 identical fake-vs-real 1 both-absent (package/nvidia-driver/0001-use-LDFLAGS.patch deleted by0002) 0 content diffs. Real-vs-fake residual only 2 only-in-pristine/fake mesa3d upstream patches (package/mesa3d/0004-src-util-u_math.c-...patch 0005-src-intel-compiler-jay-jay_ir.h-...patch pre-existing outside0008 scope) +15 only-in-real artifacts (..config.tmp build.log build2.log build3.log buildroot/output/.br2-external.* configs/bulba_minimal_defconfig configs/bulba_v3_defconfig) +2 generated diffs (.config .config.old). No unexplained source drift clean build reproduces tree librsvg.mk byte-identical.

Agent: v2
Status: PASS
Evidence: fake pristine make configure run1 rc0 (fd4efaf2->e9e3bcc4 cmp real rc0 defconfig written BR2_PACKAGE_LIBRSVG=y) explicit seq apply9/9 rc0 0fail0skip incl0008 sequence applied fwd-check rc1/rev-check rc0 run2 idempotent rc0 sha unchanged delete-check fake-only revert fd4efaf2 fwd-check rc0 other8 applied run3 rc0 cmp identical rc0 real mk sha e9e3bcc4 unchanged before/after drift manifests above (28 identical/1 both-absent/0 diff touched residual only mesa3d0004+0005+artifacts)
Issues: none
