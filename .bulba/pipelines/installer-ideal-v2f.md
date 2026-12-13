# installer-ideal final reverify v2 (post-f2) — behaviour

1 main:718 Welcome arm primary handler double-click Continue starts install First click switches Confirm second lands Erase & Install same footer position runs bulba-install --yes Reproduced3/3 with40ms+250ms between clicks two Return presses (xdotool key --repeat2 Return) Confirm page visible only gap between clicks so consent skipped Severity HIGH irreversible disk erase.
2 main:815 startup focus two stub disks nothing selected first Down selects second disk (4/4 runs) Up then first Keyboard user Down once gets /dev/vdb Severity low-medium Confirm page names disk.
3 main:649 Back idle with:457 row_selected row click sent0-50ms after Back discarded (10/10) at600ms works Pending idle/suppression consumes selection Severity low second click works.
4 Idle-grab-not-mapped risk not reproduced After Back row0 focus Down selects row1 Space selects row0 Return reaches Confirm no Tab (5/5 cases10/10 Down runs) if grab ever missed fallback Tab severity low but not observed.
5 Busy Esc blocked install (2x Esc progress page app alive install still completed/failed after result Esc Back failure closes success) No issue.
6 Install failure Back retry error hidden Back+Confirm re-entry second failure own message (not first) success retry finished No issue.
7 Zero disks No physical disks found Continue/Erase insensitive click/Down/Space/Return nothing no backend invocation no crash incl BULBA_INSTALLER_PAGE=2 start Esc returns Welcome No issue.
8 Missing bulba-install "Could not start bulba-install: No such file or directory (os error 2)" shown cleared re-entry No issue.

Agent: v2
Status: ISSUES
Evidence: cargo test -p bulba-installer8 passed0 failed0 ignored cargo build finished ok Fresh binary61d4754 Xvfb:78 1280x800 stub lsblk/bulba-install probes /tmp/opencode/v2inst-probe/ (p3_busy.sh p4_error_retry.sh p5_backend_missing.sh p6_zero.sh p9_double.sh p16_behaviour.sh p17_race.sh p19_startup.sh p20_busyfail.sh) Counts double-click Continue started install3/3 double-click Erase & Install single invocation1/1 click0-50ms after Back discarded10/10 works600ms1/1 keyboard Down/Space/Return after Back5/5 plus10/10 startup Down selects second disk4/4 busy Esc blocked2/2 zero-disk launches2/2 missing backend1/1 failure-retry1/1 No test/fixture modified.
Issues: 1 Double-click (or repeated Return) Continue starts destructive install Confirm page (main:718-750) HIGH Needs short re-arm/debounce after page switch. 2 First Down launch selects second disk (main:815-824) low-medium. 3 Row click within0-50ms after Back discarded (main:649-664,457-469) low.
