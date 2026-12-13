# ab-os-status reverify v2 — behaviour under label mismatch live medium missing UKI

No defects angle. Issue1 fixed os.rs:488-489 gates slots btrfs fstype or parsed subvolumes os.rs:438,549-553 ESP unknown only0 parsed mounts Live squashfs/overlay parses slots unknown esp: not mounted garbage/empty mounts slots unknown esp: unknown missing root all unknowns. Issue2 fixed os.rs:480-487 removes cmdline subvol present-evidence os.rs:319-321 still prints root-slot: @root (cmdline rootflags=subvol=@root) overlay fixture A unknown not A present. Issue3 fixed os.rs:490-497,509-511 cmdline LABEL=BULBAOS-B counts UUID-mount fixture B present (label BULBAOS-B). Regressions intact @root-next mounted B present (@root-next) enumerated btrfs mount only @home/@root-next no @root/BULBAOS-A label A absent.

Agent: v2
Status: PASS
Evidence: Built own fixtures /tmp/opencode/v2-reverify2 (proc/cmdline proc/mounts per os.rs:522-523) ran rust/target/debug/bulb --root <fixture> os status 9 times all exit0 programmatic asserts31 checks TOTAL_FAILS0 (1-live 1-garbage 1-empty 1-missing 2-subvol 3-labelB regB regAabsent regAabsent2) cargo test --manifest-path rust/Cargo.toml os:: 14 passed full cargo test90 passed (81 lib+6 bulb+3 bulb-dev).
Issues: none
