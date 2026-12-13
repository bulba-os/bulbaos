# t0-boot-picker v2 (retry) — behaviour under single all interlaced no preferred

No findings All angle behaviours match code spec order.
Code-read de/bulba-comp/src/udev.rs pick_auto_id264-302 refresh compared before preferred tie-break preferred then lower pixel clock Interlaced dropped only progressive exists native (284) all-interlaced keeps max refresh Empty list None (269-271) pick_initial_mode315-359 saved checked first regardless size/refresh (322-326) exact current (328-330) current-size best progressive-first/max-refresh (331-351) Caller1555-1559 no PREFERRED flag preferred_id=0 native first mode's size No-mode guard1588-1591 skips connector.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-comp initial_pick (de)5 passed0 failed0 ignored45 filtered main binary0 tests /tmp/opencode/picker_probe.rs (picker fns copied verbatim ModeSpec shim) rustc --edition2024 run14/14 probes passed single progressive single interlaced kept all-interlaced max refresh no-PREFERRED native=first preferred_id out of range largest area 0 modes guard max refresh beats lower-refresh preferred refresh tie preferred refresh tie lower pixel clock saved different size wins stale saved falls through current current-size progressive beats higher-refresh interlaced current-size all-interlaced max refresh Non-blocking multi-interlaced max refresh no repo unit test covered only probe.
Issues: none
