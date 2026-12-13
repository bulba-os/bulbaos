# uki-first-installer reverify v2 — behaviour under live UKI wrong-label fallback unsigned artifact (test angle)

Test-behaviour only; no ISO/QEMU rerun (v1 owns gates):
- test:186-194 polling bounded claimed: attempts1..30 (attempt<30 increment first) sleep2 only attempt<30 =29 sleeps58s+overhead inside unchanged240s run_command (:197). Break both same attempt [ wl=1 ]&&[ comp=0 ]&&break (:192). Timeout emits last wl/comp (:194) fail unchanged needed wl=1 comp=0 (:199). Initial [ -S "$s" ] glob /run/bulba-session/wayland-* (:189) same HEAD unexpanded-glob safe.
- test:181 cmdline only searched string changed root=PARTUUID=→root=LABEL=BULBAOS-A matching build-uki:64. Marker cmdline=$? + required cmdline=0 needed (:199) unchanged absent label still cmdline=1 FAIL. Verified live grep fixture no-label exit1 with-label exit0.
- No check dropped/duplicated/reordered beyond polling internals. Marker order HEAD vs WT identical entry,cmdline,failed,session,seatd,nm,wl,comp,shell,zen. needed byte-identical HEAD. Shell (:195) zen (:196 timeout120 zen --version) text-identical HEAD after loop before zen=0.
- Residual note not weakening: wl/comp already up loop breaks attempt1 shell check earlier than old fixed sleep10 (stricter timing same check). bulba-session:62 shell execs immediately after socket discovery doesn't drop/soften shell=0.
- f1 disclosure confirmed. bulba-session.service:20-21 Restart=on-failure RestartSec=1. bulba-session:30-53 retries compositor30 then exit1 systemd restarts whole session1s later. Guest first instance burns retries can come up after poll starts consistent rEFInd attempt1 wl1 comp0 shell0 past ~58s attempt2 pass same ISO.

Agent: v2
Status: PASS
Evidence: git diff HEAD test/uefi-install.py only cmdline swap + sleep10/single-shot→30-attempt loop (stat14 lines). PYTHONPYCACHEPREFIX=/tmp/v2probe/pyc py_compile OK 0 errors. Stub probe (loop extracted verbatim /tmp fixture dir substituted pidof/sleep stubbed 5 cases 0 skipped): timeout no-socket attempt30 pidof30 sleep29 emits wl0 comp1; socket+pidof-ok-3rd attempt3 pidof3 sleep2 wl1 comp0; ok-1st attempt1 sleep0; socket-only+pidof-only partial attempt30 no break emit wl1 comp1 / wl0 comp0. Python HEAD-vs-WT marker order identical True needed identical True shell identical True zen identical True 240s both. Cmdline grep absent1 present0. Overlay unit+session read cited lines. Repo untouched status only 5 pre-existing modified probe fixtures /tmp/v2probe only.
Issues: none
