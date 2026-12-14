# shortcuts-doc fix3 f3 (manager) — header snapshot semantics

docs/KEYBINDINGS.md:3 rewritten from a rolling `HEAD 2f02ca3` pin to snapshot semantics: "snapshot 2026-12-14: the hash of the revision that last changed this file is in `git log -- docs/KEYBINDINGS.md`; later commits shift line numbers, so re-run the checker after touching the cited files". This addresses v2r issue1 structurally (a HEAD hash goes stale with every unrelated commit) while v1 confirmed all 45 rows and 82 citations resolve at current HEAD and the cited files are byte-identical between 2f02ca3 and HEAD.
Agent: f3
Status: PASS
Evidence: edit +1/-1 line3 only; markdown parse; grep "HEAD 2f02ca3" = 0 after.
Report: no row changes needed.
