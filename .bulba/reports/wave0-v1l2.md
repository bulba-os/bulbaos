# wave0 final2 v1 (general) — claims against code tests tampering

- r8:29 round-3 correct superseded r8:8 orange-rect; HEAD main:111 draw_embedded_logo first :124 BltPixel(255,140,0) fallback only.
- r17:44 correct superseded r17:7 black-fill/orange-band/~95%black same HEAD :111/:124; existing 2.709s correction r17:3 untouched. Same-file restatements r17:8 "behind band" r17:23 "Band black-dominant (report fraction)" restatements errata'd class not separate file.
- r12:35 correct superseded r12:30 center0; HEAD center:300,308,316 three #[test].
- r18:37 correct superseded r18:3 README5s; HEAD README:9 "1.2 seconds (1200 ms)" logic:4 MENU_TIMEOUT_MS=1_200.
- Exhaustive scan r1-r23 (+r20-addendum) orange-band-only/center-0/README-5s: no other-file uncovered. Other hits covered earlier errata: r11:4,21→r11:26 round2 (4f90595 :111/:124); r2:21,40→r2:46 wave0-v1 (abae4b2 0→3); r13:7,44→r13:55 round2; r1:3,23→r1:33 round2 (README1.2s). r8:14 orange entry border shell UI not boot band excluded.
- No tampering reports errata 0e6fe87 append-only r8/r12/r17/r18. HEAD moved ae2e6a4 during verify pipeline-only code refs unchanged current HEAD.

Agent: v1
Status: PASS
Evidence: grep -c "round 3" r8/r12/r17/r18=1/1/1/1 PASS4/4; git show --numstat0e6fe87 scoped r-files4/0x4 deletions0 PASS (unscoped also pipeline-state4/4 not reports); scoped git diff0e6fe87~1 0e6fe87 --check r8/r12/r17/r18 exit0 PASS (unscoped exit2 only prompts txt blank-EOF outside reports); git show --stat4f90595 exit0 abae4b2 exit0 PASS; HEAD greps main:111/:124 logic:4 README:9 center300/308/316 count3 PASS; r1-r23 scan other-file covered uncovered0; builds/tests0 light read-only.
Issues: none
