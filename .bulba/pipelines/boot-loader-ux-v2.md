# boot-loader-ux v2 — behaviour under all entries bad hold-r no recovery counters

No findings break behaviour this angle Probe notes:
- Empty entry list pick_entry None both hold_R values run returns NOT_FOUND src/main.rs:65 before MenuState::new (asserts entry_count>0) zero-entry case never reaches menu % entry_count path Safe.
- All entries bad recovery bad pick_entry still returns recovery index (probe Some(1) also hold_R) Note recovery.bad unreachable production exact recovery filename can never carry counter suffix probe set directly main indexes valid entry no panic.
- All entries bad no recovery entry returns Some(0) boots first bad entry after timeout If boot fails run disables timeout shows error menu (src/main.rs:90-93) cannot hang hold_R this state None menu stays interactive no hang.
- hold_R good entries recovery index when recovery entry exists (Some(1)) None when none menu stays visible usable.
- Counter suffixes +0 bad +3-0 good +3-2 good plain good +x good +4294967296 (overflow) good +3- good Only tries_left==0 marks bad matching systemd semantics.
- Progress draw_logo paints0% src/main.rs:150-155 boot_entry paints100% once immediately before start_image (src/main.rs:498-499) repaints0% any failure block (src/main.rs:502-504) No other progress writes Hold constants1500ms vs1600ms.

Agent: v2
Status: PASS
Evidence: cargo test --manifest-path boot/bulba-boot/Cargo.toml31 passed0 failed0 ignored (16 decoder+15 logic) /tmp probe rustc1.100.0 against boot/bulba-boot/src/logic.rs empty None/None all-bad-incl-recovery Some(1)/Some(1) hold all-bad-no-recovery Some(0)/None hold hold-R good+recovery Some(1) hold-R good-no-recovery None counters +0=true +3-0=false +3-2=false plain=false +x=false.
Issues: none
