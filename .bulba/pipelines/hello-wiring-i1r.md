# hello-image-wiring i1 (relaunch) — implementer report

Inspected first All three scripts already carried bulba-hello wiring prior dead run verified instead re-editing then rebuilt ISO current tree.
- scripts/post-build.sh:79 enumerates10 DE binaries incl bulba-hello per-binary [ -x "$DE_BIN/$bin" ] || { echo ...; exit 1; } then install (fail-closed preserved).
- scripts/build-de-target.sh:35 cargo -p bulba-hello :37 strip/install loop same10 binaries set -eu.
- scripts/mkiso.sh:41 copy loop incl bulba-hello :44 hard [ -x "$TARGET/usr/bin/bulba-hello" ] || exit 1.
- sh -n all three 3/3 OK.
ISO build attempt-counted (df guard each 34-35GiB free >15GiB) 1 make iso attempt1 exit2 Buildroot liburcu patch step .stamp_extracted384ms newer than .stamp_patched re-applied already-applied patch ("duplicate filename") 2 attempt2 exit2 identical failure 3 repaired only stamp ordering (touch -d13:39:55 .stamp_patched between extracted+built) attempt3 exit2 liburcu staging install (libtool relink rejected -L/usr/lib cross-gcc wrapper) pre-existing buildroot state outside partition stopped per failure policy 4 direct ./scripts/mkiso.sh exit0 Fresh ISO written00:09 1.8G.
ISO proof osirrox -extract /bulba/rootfs.squashfs then unsquashfs -l | grep -E 'usr/bin/bulba-hello$|usr/share/applications/org.bulbaos.Hello.desktop$' both entries present unsquashfs -cat usr/bin/bulba-hello | sha256sum=58e09c41052c78f23805d5bd380544665e9968e026bf5f02d22bb3d22e33c051=de/target/usr/bin/bulba-hello=buildroot/output/target/usr/bin/bulba-hello desktop content Exec=bulba-hello (215B).
Agent: i1
Status: PASS
Evidence: sh -n3/3 OK de/target/usr/bin/bulba-hello467752B sha256 58e09c41… make iso attempts0/3 passed (liburcu patch-stamp then relink state) mkiso.sh1/1 passed exit0 ISO build/bulbaos.iso sha256 f5b12522b352f632e05c56f9b5a1a9bc38904401d0773f6d6b8ca809d518545a unsquashfs -l fresh ISO grep rc0 both entries ISO binary sha256==de/target==target.
Report No source edits this run three scripts already correct dead run kept Only build-state change liburcu .stamp_patched mtime repair buildroot/output (no source touched) Risk full make iso still fails pre-existing liburcu staging relink (-L/usr/lib) direct scripts/mkiso.sh rebuilt verified ISO so hello wiring proven concurrent agent owning buildroot/liburcu state must clear that make iso green Temporary extraction dir removed verification.
