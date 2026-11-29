pub const HOLD_MS: u64 = 1_500;
const MAX_REPEAT_GAP_MS: u64 = 750;

#[derive(Default)]
pub struct RecoveryHold {
    first_ms: Option<u64>,
    last_ms: u64,
}

impl RecoveryHold {
    pub fn update(&mut self, now_ms: u64, r_pressed: bool) -> bool {
        if !r_pressed {
            return false;
        }

        match self.first_ms {
            None => {
                self.first_ms = Some(now_ms);
                self.last_ms = now_ms;
                false
            }
            Some(_first_ms) if now_ms.saturating_sub(self.last_ms) > MAX_REPEAT_GAP_MS => {
                self.first_ms = Some(now_ms);
                self.last_ms = now_ms;
                false
            }
            Some(first_ms) => {
                self.last_ms = now_ms;
                now_ms.saturating_sub(first_ms) >= HOLD_MS
            }
        }
    }
}

pub fn is_efi(name: &[u16]) -> bool {
    name.len() >= 4 && eq_ascii_case(&name[name.len() - 4..], b".efi")
}

pub fn is_recovery(name: &[u16]) -> bool {
    eq_ascii_case(name, b"bulbaos-recovery.efi")
}

fn eq_ascii_case(name: &[u16], expected: &[u8]) -> bool {
    name.len() == expected.len()
        && name
            .iter()
            .zip(expected)
            .all(|(actual, expected)| ascii_lower(*actual) == u16::from(*expected))
}

fn ascii_lower(code: u16) -> u16 {
    match code {
        0x41..=0x5a => code + 0x20,
        _ => code,
    }
}
