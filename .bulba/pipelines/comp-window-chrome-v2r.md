# comp-window-chrome reverify v2 (post-fix) — behaviour

No blocking findings All five prior v2 issues hold code added tests:
- press/release right/middle tablet element.rs:51-53 requires BTN_LEFT+Pressed applied pointer (element.rs:227) tablet side buttons (:467) each handler exactly one clicked call (:232,:472) release early return Tablet tip down/up (input_handler.rs:1389-1414) not button path side buttons inert.
- maximized/fullscreen ring element.rs:595 only ring gate border redraw:602-604 render:623-629 inside it WindowBorder no other caller focus_ring_visible tested (:650) is_maximized_or_fullscreen (shell/mod.rs:506) code-read only no seat/renderer pixel probe.
- theme ssd.rs:69-87 mirrors shell main.rs:388-405 hours6,7,18,19 tested ssd.rs:920-923 (06:59 dark07:00 light18:59 light19:00 dark) BULBA_THEME=light override:900 user/etc precedence:907-918.
- light accent ssd.rs:39 ff8a00 equals shell fallback_palette light accent main.rs:1477 test:927.
- tiny ring thickness min(w,h) top offset capped height (ssd.rs:331-337) test:968 1x1 2x1 3x3 CSD+SSD every rect inside.
- narrow header visible_button_rect every row inside rounded header (ssd.rs:258-267) exhaustive width1..=80 all-pixel painted↔hittable test:937 passes.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-comp79 passed0 failed0 ignored (lib79/main0/doc0) shell::ssd::tests16 passed shell::element::tests2 passed shell::24 passed rustfmt --check exit0 git diff d81d4a4^..d81d4a4 adds exactly6 tests removes no test line no #[ignore]/should_panic shell/ only pre-existing udev.rs:1276 NoRenderNode warning.
Issues: none
