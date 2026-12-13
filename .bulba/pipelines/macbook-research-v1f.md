# macbook-research final v1 (general) — claims against code tests tampering

- r24:62-63 Correction relabels EDK2 rejection "BULBA DECISION PENDING R04 … not an Asahi-sourced fact", opened U-Boot sources "never mention EDK2"; matches TASKS:385 R04 m1n1-vs-EDK2 gate.
- r24:64 + r25:24 main.rs refs corrected both: fefe6e3 490 lines boot::load_image:381 boot::start_image:397 fn initrd_options:441; f9377c9 522 lines 413/429/473; 497-536/570-576 beyond EOF both commits.
- r25:25 Mesa path corrected buildroot/dl/mesa3d/mesa-25.3.5.tar.xz; dl/... alone absent buildroot/dl/... present (42M) tar -tf grep -c src/asahi=224.
- Append-only reports already committed git diff HEAD --numstat both empty (method stated); verified git show 82bf89c --numstat scoped 4/0 r24 + 4/0 r25 deletions=0 diff only appended Correction sections originals untouched.

Agent: v1
Status: PASS
Evidence: grep Correction=1 each (r24:1 r25:1); git show fefe6e3:main.rs wc=490 grep load_image:381/start_image:397/initrd_options:441, f9377c9 wc=522 413/429/473; tar -tf buildroot/dl/mesa3d/mesa-25.3.5.tar.xz src/asahi=224 PASS; git diff HEAD empty committed + git show82bf89c numstat4/0+4/0 deletions0 PASS; 0 builds/edits/tests skipped/run read-only.
Issues: none
