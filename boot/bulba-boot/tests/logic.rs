#[path = "../src/logic.rs"]
mod logic;

fn utf16(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}

#[test]
fn efi_suffix_is_case_insensitive() {
    assert!(logic::is_efi(&utf16("vmlinuz.efi")));
    assert!(logic::is_efi(&utf16("VMLINUZ.EFI")));
    assert!(!logic::is_efi(&utf16("vmlinuz.efi.bak")));
    assert!(!logic::is_efi(&utf16("kernel")));
}

#[test]
fn recovery_name_is_exact_and_case_insensitive() {
    assert!(logic::is_recovery(&utf16("bulbaos-recovery.efi")));
    assert!(logic::is_recovery(&utf16("BULBAOS-RECOVERY.EFI")));
    assert!(!logic::is_recovery(&utf16("other-recovery.efi")));
}

#[test]
fn recovery_hold_requires_repeats_and_resets_after_a_gap() {
    let mut hold = logic::RecoveryHold::default();
    assert!(!hold.update(0, false));
    assert!(!hold.update(0, true));
    let mut selected = false;
    for now_ms in (10..=1_600).step_by(10) {
        if hold.update(now_ms, true) {
            assert!(now_ms >= logic::HOLD_MS);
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
