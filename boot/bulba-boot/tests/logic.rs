extern crate alloc;

#[path = "../src/logic.rs"]
mod logic;

fn utf16(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}

fn entry(value: &str) -> logic::BootEntry {
    logic::BootEntry::from_name(&utf16(value)).unwrap()
}

#[test]
fn efi_suffix_is_case_insensitive_and_requires_a_stem() {
    assert!(logic::is_efi(&utf16("vmlinuz.efi")));
    assert!(logic::is_efi(&utf16("VMLINUZ.EFI")));
    assert!(!logic::is_efi(&utf16("vmlinuz.efi.bak")));
    assert!(!logic::is_efi(&utf16("kernel")));
    assert!(!logic::is_efi(&utf16(".efi")));
}

#[test]
fn entry_names_reject_paths_and_the_manager() {
    assert!(logic::BootEntry::from_name(&utf16("kernel.efi")).is_some());
    assert!(logic::BootEntry::from_name(&utf16("bulba-boot.efi")).is_none());
    assert!(logic::BootEntry::from_name(&utf16(".hidden.efi")).is_none());
    assert!(logic::BootEntry::from_name(&utf16("dir\\kernel.efi")).is_none());
    assert!(logic::BootEntry::from_name(&utf16("dir/kernel.efi")).is_none());
}

#[test]
fn recovery_name_is_exact_and_case_insensitive() {
    assert!(logic::is_recovery(&utf16("bulbaos-recovery.efi")));
    assert!(logic::is_recovery(&utf16("BULBAOS-RECOVERY.EFI")));
    assert!(!logic::is_recovery(&utf16("other-recovery.efi")));
}

#[test]
fn entries_are_sorted_deduplicated_and_put_recovery_last() {
    let mut entries = vec![
        entry("z.efi"),
        entry("BULBAOS-RECOVERY.EFI"),
        entry("bulbaos.efi"),
        entry("alpha.efi"),
        entry("ALPHA.EFI"),
    ];
    logic::sort_entries(&mut entries);
    let names = entries
        .iter()
        .map(|entry| String::from_utf16(&entry.name).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["bulbaos.efi", "ALPHA.EFI", "z.efi", "BULBAOS-RECOVERY.EFI"]
    );
    assert!(!entries[..3].iter().any(|entry| entry.recovery));
    assert!(entries[3].recovery);
}

#[test]
fn live_uki_is_preferred_over_the_installed_one() {
    // Live ISO ESP: bulbaos-live.efi, bulbaos-installed.efi, recovery.
    let mut entries = vec![
        entry("bulbaos-installed.efi"),
        entry("bulbaos-recovery.efi"),
        entry("bulbaos-live.efi"),
    ];
    logic::sort_entries(&mut entries);
    let names = entries
        .iter()
        .map(|entry| String::from_utf16(&entry.name).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["bulbaos-live.efi", "bulbaos-installed.efi", "bulbaos-recovery.efi"]
    );
    assert_eq!(logic::pick_entry(&entries, false), Some(0));
}

#[test]
fn initrd_sidecar_replaces_only_the_efi_suffix() {
    assert_eq!(
        logic::initrd_name(&utf16("vmlinuz.efi")),
        Some(utf16("vmlinuz.initrd"))
    );
    assert_eq!(logic::initrd_name(&utf16("kernel")), None);
}

#[test]
fn recovery_hold_requires_repeats_and_resets_after_a_gap_or_other_key() {
    let mut hold = logic::RecoveryHold::default();
    assert!(!hold.update(0, true));
    assert!(!hold.update(100, false));
    assert!(!hold.update(200, true));
    let mut selected = false;
    for now_ms in (200..=1_700).step_by(10) {
        if hold.update(now_ms, true) {
            assert!(now_ms >= 200 + logic::HOLD_MS);
            selected = true;
            break;
        }
    }
    assert!(selected, "sustained R repeats did not select recovery");

    let mut hold = logic::RecoveryHold::default();
    assert!(!hold.update(0, true));
    assert!(!hold.update(100, true));
    assert!(!hold.update(2_000, true));
    assert!(!hold.update(2_100, true));
    assert!(!hold.update(3_000, true));
}

#[test]
fn menu_navigation_wraps_and_supports_home_end_and_enter() {
    let mut menu = logic::MenuState::new(3, logic::MENU_TIMEOUT_MS);
    assert_eq!(menu.key(logic::MenuKey::Up, 3), None);
    assert_eq!(menu.selected(), 2);
    assert_eq!(menu.key(logic::MenuKey::Down, 3), None);
    assert_eq!(menu.selected(), 0);
    menu.key(logic::MenuKey::End, 3);
    assert_eq!(menu.selected(), 2);
    menu.key(logic::MenuKey::Home, 3);
    assert_eq!(menu.selected(), 0);
    assert_eq!(menu.key(logic::MenuKey::Enter, 3), Some(0));
}

#[test]
fn menu_timeout_boots_the_default_until_the_user_interacts() {
    let mut menu = logic::MenuState::new(2, 5_000);
    assert_eq!(menu.tick(4_999), None);
    assert_eq!(menu.tick(5_000), Some(0));
    assert_eq!(menu.remaining_secs(4_001), 1);

    menu.disable_timeout();
    menu.key(logic::MenuKey::Other, 2);
    assert_eq!(menu.tick(5_000), None);
    menu.key(logic::MenuKey::Down, 2);
    assert_eq!(menu.key(logic::MenuKey::Enter, 2), Some(1));
}

#[test]
fn gop_pin_picks_largest_mode_at_or_under_4k_first_wins_ties() {
    let modes = [
        (640, 480),
        (2560, 1440),
        (3840, 2160),
        (1920, 1080),
        (3840, 2160),
    ];
    assert_eq!(logic::pick_gop_mode(&modes), Some(2));
    // Over-cap modes are skipped even when larger.
    let modes = [(5120, 2880), (1920, 1080), (3840, 2160)];
    assert_eq!(logic::pick_gop_mode(&modes), Some(2));
    // Area decides, not width: 2560x1440 (3.69Mpx) beats 3840x900 (3.46Mpx).
    let modes = [(3840, 900), (2560, 1440)];
    assert_eq!(logic::pick_gop_mode(&modes), Some(1));
}

#[test]
fn gop_pin_falls_back_to_largest_when_all_modes_exceed_cap() {
    let modes = [(5120, 2160), (7680, 4320)];
    assert_eq!(logic::pick_gop_mode(&modes), Some(1));
    assert_eq!(logic::pick_gop_mode(&[]), None);
    assert_eq!(logic::pick_gop_mode(&[(800, 600)]), Some(0));
}

#[test]
fn progress_is_honest_about_what_the_loader_can_observe() {
    assert_eq!(logic::progress_for_phase(logic::BootPhase::Loading), 0);
    assert_eq!(logic::progress_for_phase(logic::BootPhase::Loaded), 100);
    assert!(
        logic::progress_for_phase(logic::BootPhase::Loading)
            < logic::progress_for_phase(logic::BootPhase::Loaded)
    );
}

#[test]
fn menu_timeout_outlasts_the_recovery_hold_window() {
    let mut hold = logic::RecoveryHold::default();
    let mut selected = false;
    for now_ms in (0..=logic::MENU_TIMEOUT_MS).step_by(10) {
        if hold.update(now_ms, true) {
            selected = true;
            break;
        }
    }
    assert!(
        selected,
        "a hold must complete before the menu timeout fires"
    );
}

#[test]
fn boot_counters_mark_entries_with_no_tries_left_as_bad() {
    assert!(entry("bulbaos+0-1.efi").bad);
    assert!(entry("bulbaos+0.efi").bad);
    assert!(!entry("bulbaos+3.efi").bad);
    assert!(!entry("bulbaos+2-0.efi").bad);
    assert!(!entry("bulbaos.efi").bad);
    // Malformed or mid-name counters are not boot counting.
    assert!(!entry("bulbaos+abc.efi").bad);
    assert!(!entry("bulbaos+1-x.efi").bad);
    assert!(!entry("bulbaos+1-2-3.efi").bad);
    assert!(!entry("bulbaos+x-0.efi").bad);
    assert!(!entry("bulbaos+99999999999-1.efi").bad);
}

#[test]
fn pick_entry_raises_recovery_when_every_normal_entry_is_bad() {
    let good = entry("bulbaos.efi");
    let bad = entry("bulbaos+0-1.efi");
    let recovery = entry("bulbaos-recovery.efi");

    let entries = vec![good.clone(), recovery.clone()];
    assert_eq!(logic::pick_entry(&entries, false), Some(0));

    let entries = vec![bad.clone(), recovery.clone()];
    assert_eq!(logic::pick_entry(&entries, false), Some(1));

    let entries = vec![bad.clone(), bad.clone(), recovery.clone()];
    assert_eq!(logic::pick_entry(&entries, false), Some(2));
    // Holding R asks for recovery directly.
    assert_eq!(logic::pick_entry(&entries, true), Some(2));

    // A good normal entry still wins over recovery.
    let entries = vec![bad.clone(), good, recovery];
    assert_eq!(logic::pick_entry(&entries, false), Some(1));

    // No recovery staged: fall back to the first entry, or nothing at all.
    let entries = vec![bad];
    assert_eq!(logic::pick_entry(&entries, false), Some(0));
    assert_eq!(logic::pick_entry(&entries, true), None);
    assert_eq!(logic::pick_entry(&[], false), None);
    assert_eq!(logic::pick_entry(&[], true), None);
}

#[test]
fn menu_selection_can_be_preseeded() {
    let mut menu = logic::MenuState::new(3, logic::MENU_TIMEOUT_MS);
    menu.select(2);
    assert_eq!(menu.selected(), 2);
    assert_eq!(menu.tick(logic::MENU_TIMEOUT_MS), Some(2));
    menu.key(logic::MenuKey::Down, 3);
    assert_eq!(menu.selected(), 0);
}
