# btrfs-scrub reverify v2 — behaviour under battery low disk full scrub running

No defects requested re-verification matrix.
- fd restore/lock-open (bulba-scrub:116-126) subshell pre-check fires before exec9> unwritable lock dir lock-as-directory read-only lock file all exit1 cannot open lock stderr marker rc=1 no scrub start under both /bin/sh+bash Minimal repro confirmed /bin/sh exits failed exec before any || handler exactly why pre-check load-bearing After successful lock open start failure (rc=3) shows scrub of / failed rc=3 stderr proving stderr restored.
- Marker matrix (:16-18,85,96-105,118,123,132-137 vs :71-74,141-144) start-path failures (missing binary status-command failure unparseable status lock-open start -B) all write reason rc=N markers never start where applicable success clears pre-existing marker battery/running/flock skips write nothing preserve pre-existing marker untouched Missing-binary status+cancel exit1 marker absent pre-existing marker preserved as required.
- AC table (:35-68) online=1 proceeds10% Discharging Unknown missing BAT status offline/no-AC Charging+Full count AC proceed offline+Unknown offline+Discharging no-AC<30% skip 29% skips exactly30% proceeds both Discharging+Unknown --force overrides battery only.
- Parse fail-safe (:25-33,96-106) garbage empty whitespace-only status-command failure exit1 marker no start Recognized idle formats proceed including exact host btrfs scrub status / text (no stats available/Total to scrub/Error summary) Running formats (scrub status: running Status: running in progress: yes uppercase) skip rc0 running precedence over summary lines verified.
- Flock held (:124-126) stderr restored before flock -n9 flock diagnostics not suppressed transient2>/dev/null held-lock contention silent stderr logs skip stdout exits0 does not start preserves marker.
- Timer (bulba-scrub.timer:5-8) unchanged Sun03:00 RandomizedDelaySec=1h Persistent=true Per systemd.timer missed activations trigger once immediately activation (subject randomized delay) multiple dropped weeks collapse single catch-up no per-week replay matching previously documented semantics.

Agent: v2
Status: PASS
Evidence: python3 /tmp/opencode/v2probe.py63 pass/0 fail/0 skipped (fd/lock probes sh+bash marker matrix AC/boundary cases parse formats flock-held) /bin/sh -n+bash -n bulba-scrub ok shellcheck -s sh rc0 systemd-analyze verify --root=overlay rc0 exact real host btrfs scrub status / text fed stub start path rc0 scrub start -B / called marker absent.
Issues: none
