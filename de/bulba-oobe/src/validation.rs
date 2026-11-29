use std::{fs, path::PathBuf};

use crate::i18n::{Key, Language};

pub fn valid_username(username: &str) -> bool {
    let mut chars = username.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_lowercase() || first == '_')
        && chars.count() <= 31
        && username
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '-'))
}

pub fn valid_full_name(full_name: &str) -> bool {
    !full_name.trim().is_empty()
        && full_name.len() <= 128
        && !full_name.contains(':')
        && !full_name.chars().any(char::is_control)
}

pub fn valid_password(password: &str) -> bool {
    (8..=128).contains(&password.len())
        && !password.contains(':')
        && !password.chars().any(char::is_control)
}

pub fn valid_hostname(hostname: &str) -> bool {
    !hostname.is_empty()
        && hostname.len() <= 64
        && hostname.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !label.starts_with('-')
                && !label.ends_with('-')
        })
}

pub fn valid_timezone(timezone: &str) -> bool {
    !timezone.is_empty()
        && timezone.len() <= 255
        && !timezone.starts_with('/')
        && timezone.split('/').all(|part| {
            !part.is_empty()
                && !matches!(part, "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+'))
        })
}

pub fn validate_timezone(timezone: &str, language: Language) -> Result<PathBuf, String> {
    if !valid_timezone(timezone) {
        return Err(language.text(Key::TimezoneInvalid).into());
    }
    let root = fs::canonicalize("/usr/share/zoneinfo")
        .map_err(|error| language.format(Key::TimezoneReadFailed, &[&error]))?;
    let zoneinfo = fs::canonicalize(root.join(timezone))
        .map_err(|_| language.text(Key::TimezoneUnknown).to_string())?;
    if !zoneinfo.starts_with(&root) || !zoneinfo.is_file() {
        return Err(language.text(Key::TimezoneUnknown).into());
    }
    Ok(zoneinfo)
}
