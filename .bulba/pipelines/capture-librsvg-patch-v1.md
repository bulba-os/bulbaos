# capture-librsvg-patch v1 — claims against code tests tampering

None blocking. 0008:1-4 headers uniform a/package/librsvg/librsvg.mk :9-10 HOST --disable-tools :19-23 LIBRSVG_DISABLE_CONVERT sed/endef+both LIBRSVG_/HOST_LIBRSVG_POST_PATCH_HOOKS fold verbatim to buildroot/package/librsvg/librsvg.mk:16,34-38 tree blank lines :32-33,39 (patch:17-18,24). Expected non-librsvg drift only pristine package/mesa3d/0004-*.patch,0005-*.patch absent tree (pre-existing not patch-touched) package/nvidia-driver/0001-use-LDFLAGS.patch both-absent (deleted by0002).

Agent: v1
Status: PASS
Evidence: fresh /tmp/opencode/v1-librsvg-plx34gix extract dl/buildroot-2026.08.2.tar.xz diff -rq pristine/package/librsvg tree/package/librsvg rc1 only librsvg.mk pristine git apply --check/apply0008 rc0 cmp vs tree rc0 diff -r rc0 sha e9e3bcc48af4c8908a69193daffcfea329c51fadfa1ec3693b64cf06a77b0ccc reverse --check/--reverse rc0 cmp vs pristine rc0 sha fd4efaf2424837ec73600d3fdd1e756c2e1ea1060d73b8ebbd74f19725395859 Real-tree GIT_CEILING_DIRECTORIES=/home/sehaxe/bulbaos git -C buildroot apply --reverse --check0008 rc0 (forward rc1 expected tree sha unchanged e9e3bcc4) Loop-equivalent (no real make configure instruction) pristine copy all-9 patches sorted apply rc0 9/9 pass0 fail0 skip librsvg cmp rc0 touched scope29 paths=28 identical/1 both-absent nvidia/0 differ/0 one-side-absent Tamper git status only ?? 0008 git diff HEAD empty.
Issues: none
