# center-ideal reverify v2 (post-f1) — behaviour

1 Updates check/install async race still unfixed main:497-548 check callback :560-593 install callback Both callbacks write same widgets (status apply apply_row spinner log rows) no shared generation/ordering guard Check button re-enabled:545 even while install runs Install pill not disabled while check runs so check started during install delivers afterwards overwrites install result Reproduced after install row "Updates installed" Install pill gone (0 accent px) stale check restored "2 update(s) available" pill identical bbox(604,253)-(710,296)3929 accent px Store search has generation guard (:642,:653-654,:675-677) updates page none.
2 Spinner second show PASS first check completed toast expired second check animated same in-region deltas first (103/120 changed px) all inside x696-711 y151-166.
3 Install after check PASS (3/3 frame pairs116/123/62 px spinner region install finished "Updates installed").
4 Opacity-0 idle slot reservation PASS search entry background right edge x532 idle busy done busy spinner ink reserved slot right (up to x556) box centred (window880→1000 moved entry exactly+60px) hidden spinner would shift entry+11px does not move.
5 No UI thread block PASS window resized880x620→1000x700 during running4s check 1000x700 content rendered while check in flight.

Agent: v2
Status: ISSUES
Evidence: cargo test -p bulba-center13 passed0 failed0 ignored cargo build clean Own Xvfb:87 GSK_RENDERER=cairo880x620 dark palette stub bulb per-command delays Second show check1 pairs103/120 check2 pairs103/120 all spinner region (2/2 each) Install after check3/3 pairs spinner region ends "Updates installed" Layout entry bg x325-532 constant idle/busy/done spinner ink slot resize test+60px +120 window width UI block1000x700 screenshot 1s into4s check Race accent pill3929px→0px→3929px OCR "2 update(s) available"→"Updates installed"→"2 update(s) available" Screenshots/scripts /tmp/opencode/v2-probe/.
Issues: 1 Updates page stale check result overwrites completed install (no guard between two async operations check stays clickable during install Install stays clickable during check) main:497-548,560-593.
