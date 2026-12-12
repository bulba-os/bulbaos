# pipewire-defaults v2 — behaviour under VM quantum override bluetooth absence suspend

Findings:
- QEMU caveat honest: i1.md:8 "QEMU still forces min-quantum=1024 so 2.67ms proves nothing there". Verified pipewire-1.6.6 pipewire.conf.in:61-65 cpu.vm.name!=null → min-quantum=1024 overrides drop-in 32 under VM. 2.67ms only negated caveat, never VM result.
- aptX/LDAC honestly deferred: i1.md:8 deferred HW gate, pipewire.mk no -Dbluez5-codec-aptx/ldac (fresh grep 0 matches, only opus/aac/lc3 :120-135). Codec list in 51-bluetooth.conf:6 config input only, not built/negotiated proof. BT absence: rules match no device, inert, no failure claimed/introduced.
- resample.quality=10 unmeasured fallback noted i1.md:8 (fallback 6). No CPU claim anywhere; quality10 client+pulse config presence only.
- suspend=0: 50-alsa.conf:27 session.suspend-timeout-seconds=0 alsa_input/output node rule matches pinned alsa.conf:125-126 "0 disables". i1.md:8 AC idle deferred HW gate. Tradeoff stated tersely only as deferral; no AC measured claim — wording terseness not false claim.
- Key paths verified vs pinned examples: LDAC bluetooth.conf:88-114 monitor.bluez.rules ~bluez_card.* (overlay 51:11,15,20 outside properties :5); autoswitch bluetooth.autoswitch-to-headset-profile under wireplumber.settings (example :3-8; overlay :1-2 identical); ALSA use-acp/use-ucm alsa.conf:33,40,44 card rule, multirate+suspend :120,126 node rule (overlay 50:5,10-11 card, :18,26-27 node). All match.
- No invented keys: grep quantum-fps all 6 overlay files + defconfig ABSENT 0 hits.
- Scoped diff vs HEAD exactly 7 partitioned files (defconfig +5 :118-122, one modified drop-in, five new overlay). No builds by verifier.

Agent: v2
Status: PASS
Evidence: git diff HEAD scoped defconfig+overlay (7 files); full reads pinned bluetooth.conf (183 lines) alsa.conf (131), sed pipewire.conf.in:61-65 jack.conf.in:67-71; grep quantum-fps ABSENT; grep pipewire.mk aptx/ldac 0; python assertion script i1 caveats+overlay key-paths+pinned examples 15/15 pass 0 fail 0 skipped. No builds.
Issues: none
