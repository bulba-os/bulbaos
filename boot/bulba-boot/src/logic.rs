use alloc::vec::Vec;

pub const HOLD_MS: u64 = 1_500;
pub const MENU_TIMEOUT_MS: u64 = 1_200;
const MAX_REPEAT_GAP_MS: u64 = 750;

#[derive(Default)]
pub struct RecoveryHold {
    first_ms: Option<u64>,
    last_ms: u64,
}

impl RecoveryHold {
    pub fn reset(&mut self) {
        self.first_ms = None;
        self.last_ms = 0;
    }

    pub fn update(&mut self, now_ms: u64, r_pressed: bool) -> bool {
        if !r_pressed {
            self.reset();
            return false;
        }

        match self.first_ms {
            None => {
                self.first_ms = Some(now_ms);
                self.last_ms = now_ms;
                false
            }
            Some(_) if now_ms.saturating_sub(self.last_ms) > MAX_REPEAT_GAP_MS => {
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MenuKey {
    Up,
    Down,
    Home,
    End,
    Enter,
    Other,
}

pub struct MenuState {
    selected: usize,
    timeout_ms: u64,
    interactive: bool,
}

impl MenuState {
    pub fn new(entry_count: usize, timeout_ms: u64) -> Self {
        assert!(entry_count > 0);
        Self {
            selected: 0,
            timeout_ms,
            interactive: timeout_ms == 0,
        }
    }

    pub const fn selected(&self) -> usize {
        self.selected
    }

    pub fn disable_timeout(&mut self) {
        self.interactive = true;
    }

    pub fn key(&mut self, key: MenuKey, entry_count: usize) -> Option<usize> {
        self.interactive = true;
        match key {
            MenuKey::Up => self.selected = (self.selected + entry_count - 1) % entry_count,
            MenuKey::Down => self.selected = (self.selected + 1) % entry_count,
            MenuKey::Home => self.selected = 0,
            MenuKey::End => self.selected = entry_count - 1,
            MenuKey::Enter => return Some(self.selected),
            MenuKey::Other => {}
        }
        None
    }

    pub fn tick(&self, now_ms: u64) -> Option<usize> {
        (!self.interactive && now_ms >= self.timeout_ms).then_some(self.selected)
    }

    pub fn remaining_secs(&self, now_ms: u64) -> u64 {
        self.timeout_ms.saturating_sub(now_ms).div_ceil(1_000)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootEntry {
    pub name: Vec<u16>,
    pub recovery: bool,
}

impl BootEntry {
    pub fn from_name(name: &[u16]) -> Option<Self> {
        if !is_valid_file_name(name)
            || !is_efi(name)
            || is_manager(name)
            || name.first() == Some(&u16::from(b'.'))
        {
            return None;
        }

        Some(Self {
            name: name.to_vec(),
            recovery: is_recovery(name),
        })
    }
}

pub fn sort_entries(entries: &mut Vec<BootEntry>) {
    entries.sort_by(|left, right| {
        left.recovery
            .cmp(&right.recovery)
            .then_with(|| is_preferred(&right.name).cmp(&is_preferred(&left.name)))
            .then_with(|| cmp_names(&left.name, &right.name))
    });
    entries.dedup_by(|left, right| eq_names_case(&left.name, &right.name));
}

/// Pinned GOP mode (M04): largest advertised area not exceeding
/// 3840x2160, first advertised wins ties. If every advertised mode
/// exceeds the cap, the largest advertised mode overall wins. GOP
/// exposes no refresh rate, so resolution is the whole pin; the
/// kernel fbcon inherits this framebuffer mode and the compositor
/// then prefers the CRTC's current mode over EDID preferred.
pub fn pick_gop_mode(modes: &[(u32, u32)]) -> Option<usize> {
    fn best(modes: &[(u32, u32)], capped: bool) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut best_area: u64 = 0;
        for (index, &(width, height)) in modes.iter().enumerate() {
            if capped && (width > 3840 || height > 2160) {
                continue;
            }
            let area = u64::from(width) * u64::from(height);
            if best.is_none() || area > best_area {
                best = Some(index);
                best_area = area;
            }
        }
        best
    }
    best(modes, true).or_else(|| best(modes, false))
}

pub fn initrd_name(name: &[u16]) -> Option<Vec<u16>> {
    is_efi(name).then(|| {
        let mut initrd = name[..name.len() - 4].to_vec();
        initrd.extend(".initrd".encode_utf16());
        initrd
    })
}

pub fn is_efi(name: &[u16]) -> bool {
    name.len() > 4 && eq_ascii_case(&name[name.len() - 4..], b".efi")
}

pub fn is_recovery(name: &[u16]) -> bool {
    eq_ascii_case(name, b"bulbaos-recovery.efi")
}

fn is_manager(name: &[u16]) -> bool {
    eq_ascii_case(name, b"bulba-boot.efi")
}

fn is_preferred(name: &[u16]) -> bool {
    eq_ascii_case(name, b"bulbaos.efi")
}

fn is_valid_file_name(name: &[u16]) -> bool {
    !name.is_empty()
        && !eq_ascii_case(name, b".")
        && !eq_ascii_case(name, b"..")
        && !name.iter().any(|code| matches!(*code, 0 | 0x2f | 0x5c))
}

fn cmp_names(left: &[u16], right: &[u16]) -> core::cmp::Ordering {
    left.iter()
        .map(|code| ascii_lower(*code))
        .cmp(right.iter().map(|code| ascii_lower(*code)))
        .then_with(|| left.cmp(right))
}

fn eq_names_case(left: &[u16], right: &[u16]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| ascii_lower(*left) == ascii_lower(*right))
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
