# launcher-polish reverify v2 (post-fix) — behaviour

All non-blocking no acceptance failure.
- main:1880-1897 second destructive row armed first row keeps "Press Enter again to restart" label timer generation-suppressed nothing resets old label OCR both labels pixel diff frame before/after stale timer fired0 Pressing that row again only re-arms never runs cosmetic wart not wrong action.
- main:1199-1201 > (empty terminal command) returns empty item list before clear-search fallback list shows "No results" placeholder footer says "Enter runs in terminal" Enter nothing No crash.
Agent: v2
Status: PASS
Evidence: cargo test -p bulba-launcher (de/Cargo.toml)22 passed0 failed0 ignored (21 baseline+new recent_files_keep_newest_first_order_and_cap) cargo build no warnings Xvfb GUI probes de/target/debug/bulba-launcher (HEAD592f0fc launcher source da5f9c4) confirm stub systemctl/loginctl log0 lines +3.5s after one Enter (timeout no action label restored) double Enter exactly1 line systemctl reboot generation arm Restart then2.4s later arm Shut Down +3.6s (old timer fired) log0 lines next Enter exactly1 line systemctl poweroff recent4-file xbel recent-4/3/2 newest-first capped3 deleting newest before Enter error footer "...No such file or directory" process alive no panic malformed palette pill #FFA62B19906px vs valid ff3b6b control #FF3B6B19906px process alive combining query renders "Café Notes" 24-char query longer than name "No results" alive both no panic empty env hint row "Type to search apps, files, or math" failed systemctl spawn footer "Failed to restart: No such file or directory" stays alive No repo files edited Headless-env noise only Adwaita schema CRITICAL MESA DRI3 warnings.
Issues: none
