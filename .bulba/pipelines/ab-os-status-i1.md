# ab-os-status i1 (general) — implementer report

Implemented read-only bulb os status (also bulb os alone). Files new rust/src/os.rs (820 lines inc tests) rust/src/bin/bulb.rs+2 (help line+"os" dispatch arm only) rust/src/lib.rs+1 (pub mod os;) No mutation paths no git ops pre-existing/parallel dirty untouched Branch develop disk48G.
A/B readiness logic (render_status rust/src/os.rs:310) observed subvols=union cmdline subvol= /proc/mounts subvol= options (leading / normalized e.g. subvol=/@root) btrfs subvolume list paths plus labels BULBAOS-A/B. A=present if @root observed or label BULBAOS-A else absent if any slot data exists else unknown. B=present if @root-next observed or label BULBAOS-B else absent (not yet created) only when subvolumes enumerated (mounts or btrfs list present) else unknown (no subvolume enumeration). External binaries (blkid btrfs sbverify lookup) probed only host --root / fixture roots state not probed for non-host --root instead leaking host devices. No unwrap/expect/panic non-test code (grep-verified) unknowns labelled exit0 only usage errors nonzero.
Fixture smoke verbatim (bulb --root /tmp/opencode/os-fixture os status exit0):
os status (root: /tmp/opencode/os-fixture)
root-slot: @root (cmdline rootflags=subvol=@root)
root: LABEL=BULBAOS-A (/ mount source: /dev/nvme0n1p2; resolution not probed beyond /proc/mounts)
labels: unavailable (not probed for non-host --root)
esp: mounted (/boot/efi)
  bulbaos.efi 17
secure-boot: unknown (sbverify present, no certificate configured)
setup-mode: 0 (off)
subvolumes: unavailable (not probed for non-host --root)
slots: A present (@root), B absent (not yet created)
Host smoke verbatim (bulb os status exit0 dev host CachyOS uid1000 blkid prints nothing btrfs list fails permission honestly labelled):
os status (root: /)
root-slot: @ (cmdline rootflags=subvol=@)
root: UUID=c9e388dc-4946-419c-aa54-aaaca707367a (/ mount source: /dev/nvme0n1p2; resolution not probed beyond /proc/mounts)
labels: unavailable (blkid produced no labels)
esp: not mounted
secure-boot: unknown (sbverify present, no certificate configured)
setup-mode: unknown (efivar not readable)
subvolumes: unavailable (btrfs subvolume list failed)
slots: A present (@root), B absent (not yet created)

Agent: i1
Status: PASS
Evidence: baseline cargo test --manifest-path rust/Cargo.toml 76 passed (67+6+3 0 failed) after 86 passed 0 failed 0 ignored (77 lib incl10 new os:: tests cmdline variants blkid both formats mounts/btrfs parse SetupMode ESP fixture dir status assembly A/B-present/absent blkid root resolution mounts-label fallback no-data/garbage no-panic 6 bulb bin 3 bulb-dev) rustfmt --edition2021 --check os.rs bulb.rs lib.rs clean CLI smokes above fixture --root (os status and bare os identical exit0 os bogus exit1 usage) host run exit0 --help shows bulb os status Two real bugs found by tests fixed parsers not tests subvol=/@root leading slash normalized btrfs parser restricted ID...path... lines.
Report Read-only slice complete per partition Risks (1) guest without sbverify prints secure-boot: unknown (no sbverify) as specified dev host has sbverify line differs here (no cert configured nothing verified) (2) blkid/btrfs probing gated host root only --root fixtures report unavailable by design (3) Root LABEL/PARTUUID/UUID resolution matches parsed blkid entries only otherwise stated parse-only against /proc/mounts no device probing (4) bulb os update/rollback (E15) not scope remains unimplemented.
