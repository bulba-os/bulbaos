# comp-ipc-displays final reverify v1 (post-f3) — claims

1 ipc.rs:9-10 "max refresh progressive-first; mode-selected source auto" matches uncommitted working-tree udev.rs (pick_initial_mode353-357 calls pick_auto_id returns source auto) not HEAD76cf0bb committed udev.rs still falls back preferred_id/source preferred (HEAD:299-304) f3 discloses risk udev.rs outside docs-only diff not defect f3 wording must revert only if mode-pin change rejected.
2 ipc.rs:14-15 scale application honestly documented code-read boot test follow-up udev.rs:1582-1585 (HEAD:1524-1526) apply saved scale saved hit1.0 stale miss no boot test asserts it Disclosed not hidden.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-comp de/ EXIT0 50 passed0 failed0 ignored doc-tests0 3 binaries git show76cf0bb --numstat -- ipc.rs=21/12 read all hunks every changed line comment (//! /// //) no code/test line commit otherwise only .bulba bookkeeping Third leg consistent ipc.rs:9,13,393,465,1010 ("auto at EDID-preferred size" max-refresh/progressive detail module docs only no contradiction) Parent c6b62a9 confirms pre-edit real ranges452-456 (load_saved_display doc)996-1003 (#[test]+note) citations452-455/995-1002 stale Commit-history note present ipc.rs:19-21 (c6b62a9=923 ipc+113 state lines no udev.rs amendment comment-only v1f preserved-backup classification) Scale note ipc.rs:11-15 matches code sha256sum build/bulbaos.iso=b608fad4…6350==ipc-proof-f2b/iso.sha256 f1 proof dir intact p1-p5 (sha4b6b9977… older build) f2b p1 source=current fb0 1280x800@0 saved=false p2 source=saved saved=true reply counts output1/1 unknown-mode1/1 unknown-output1/1 ok2/1 cargo fmt --check EXIT1 pre-existing code positions only (19 ipc.rs hunks none 1-21/386-395/461-465/1007-1012).
Issues: none
