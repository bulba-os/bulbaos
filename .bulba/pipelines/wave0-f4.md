# wave0 fix4 f4 — implementer report

Appended round 3 errata to r8.md, r12.md, r17.md, r18.md only. No builds, no git ops beyond read-only checks, plan not ticked.

Agent: f4
Status: PASS
Evidence: df 73G avail develop; git show --stat exit0 4f90595 (boot README decoder.rs main.rs tests) abae4b2 (bulba-center/main.rs); HEAD reads main:111 draw_embedded_logo first :124 BltPixel(255,140,0) fallback center tests main:300,308,316 README:9 "1.2 seconds" logic:4 MENU_TIMEOUT_MS=1_200; tests scoped git diff --numstat 4/0 x4 deletions0 PASS grep -c "round 3" 1 each PASS4/4 status scoped only 4 files PASS diff --check clean; builds/tests 0 docs append-only per instruction.
Report: r8:8 orange-rect superseded 4f90595 accurate report-time embedded first main:111 orange fallback:124; r17:7 black-fill+orange-band/~95%black superseded 4f90595 same refs existing 2.709s correction unchanged; r12:30 center0 superseded abae4b2 HEAD3 main:300,308,316; r18:3 README5s superseded 4f90595 HEAD README1.2s matching logic1200. Risks none beyond line drift HEAD moves. Follow-ups not done manager review commit tick.
