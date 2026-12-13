# macbook-research fix f1 — implementer report

Files changed: .bulba/pipelines/macbook-research-r24.md (+4/-0), macbook-research-r25.md (+4/-0), append-only correction sections, original lines untouched. No builds, no git ops.

Agent: f1
Status: PASS
Evidence: df 73G avail, wc pre-edit 60/21 lines, develop; git diff --numstat scoped 4/0 + 4/0 deletions=0; grep -c "Correction (macbook verify v1" r24:1 r25:1; grep -n "381" 1 hit each in correction lines (r24:64, r25:24): load_image:381 start_image:397 initrd_options:441 @fefe6e3 (490 lines); 413/429/473 @f9377c9 (522 lines); refs 497-536/570-576 never valid beyond EOF substance verified correct. Scoped git diff tail only appended ## Correction (macbook verify v1 ISSUES, 2026-12-13) sections.
Report: r24 correction EDK2 relabel BULBA DECISION PENDING R04 (TASKS R04 gate) not Asahi-sourced fact; opened U-Boot sources U-Boot-default only never EDK2. r25 correction Mesa path buildroot/dl/mesa3d/mesa-25.3.5.tar.xz (224 src/asahi verifier reproduced). Risks HEAD observed f65d9ff pre-edit after verifier pinned f9377c9 correction cites instructed f9377c9 refs not re-derived current HEAD. Deliberately not done rewriting originals builds git plan edits.
