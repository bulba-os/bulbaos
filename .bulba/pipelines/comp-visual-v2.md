# comp-visual v2 — behaviour under no damage pending callbacks policy

- render.rs:228-240 helper behaviour matches i1 report Probe verbatim bodies frame_has_damage(None)=false Some(&[])=false Some([8x8])=true should_schedule_next_frame (false,false)=false (false,true)=true (true,false)=true (true,true)=true All four combinations covered three tests render.rs:272-290.
- Zero-area rect frame_has_damage(Some([0x0])) returns true Rectangle w0 h0 counts damage Expectation decided acceptable matches upstream Smithay render_output skips only self.damage.is_empty() (damage/mod.rs:365-368 checkout46643d2) same semantics zero-size damage filtered protocol input (wl_surface.damage handlers.rs:213 damage_buffer:309 wl_region.add:398) Worst case reached one extra present not loop tracker clears damage each frame.
- Integration "policy only" claim honest Grep frame_has_damage|should_schedule_next_frame every .rs /home/sehaxe/bulbaos 10 matches all render.rs (2 definitions1 test import7 test assertions) Zero production call sites udev.rs:2307 still reschedule=!has_rendered idle poll loop untouched.
- Test tampering commit7aba881 render.rs+56/-3 three deletions rustfmt rewraps (import line space_render_elements call warn! line) no test removed/weakened Note HEAD moved verification7aba881→664f9d2 concurrent commits render.rs identical both.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-comp twice (before/after concurrent HEAD move)50 passed0 failed0 ignored3 binaries Probe /tmp/probe_frame_policy.rs rustc all assertions held values above Smithay checkout46643d2 inspected skip gate damage/mod.rs:365-368 protocol damage filters compositor/handlers.rs:213,309,398 Grep10 matches1 file all render.rs.
Issues: none
