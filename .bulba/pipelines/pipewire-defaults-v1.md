# pipewire-defaults v1 — claims against code tests tampering

No blocking findings. Partition matches claims rerun: defconfig:118-122 exactly SBC/FDK_AAC/LIBLC3/OPUS/LIBSNDFILE=y after BLUEZ5_UTILS:117; 99-bulba-lowlatency:3,7,8 allowed-rates/power-of-two/quantum-limit; client:2-3 + pulse:2-3,7 resample.quality=10/dither/pulse.min.quantum; jack:2 node.lock-quantum; 51-bluetooth:6 codecs [ldac aptx_hd aptx aptx_ll aac sbc_xq sbc]; 50-alsa:27 suspend=0. Non-blocking deferred: 51 lists ldac/aptx* while pipewire.mk aptx/ldac opts grep 0 lines → negotiated codec/.so HW/build gate not proven.

Agent: v1
Status: PASS
Evidence: grep Config.in 5/5 symbols (sbc:1, fdk-aac:12 ARCH x86_64+LIBSTDCPP satisfied defconfig:1 x86_64 :4 CXX, liblc3:1, opus:1, libsndfile:1) 0 missing; python grep-assert 24/24 (allowed exact, power-of-two, qlimit8192, 48000/q128/min32/max2048 kept, resample10+dither0 both, pulse.min.quantum=128/48000, lock-quantum true, codec order, sbc-xq/msbc, ldac auto, autoswitch, suspend0, ucm/acp, multirate, quantum-fps absent grep exit1, 5 symbols); host pw-config merge RAN 1.6.12 PIPEWIRE_CONFIG_DIR=/tmp/opencode/pwv1 seeded /usr/share/pipewire/*.conf + target jack.conf + overlay, 5 merges exit0 merged allowed [44100 48000 88200 96000 176400 192000] quantum128/32/2048/8192 power-of-two true resample10 dither0 pulse.min "128/48000" lock true; python parse 6/6 (4 PW+2 WP); git diff HEAD defconfig+overlay 2 tracked +8 +5 untracked =7 partition files total no tests touched; no builds 0 skipped.
Issues: none
