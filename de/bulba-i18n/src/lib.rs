//! Shared i18n for BulbaOS apps: locale detection, TOML catalogs, CLDR plurals.
//!
//! Catalogs are flat key/value TOML-subset files at
//! `catalogs/<app>/<locale>.toml` (deployed under [`DEFAULT_CATALOGS_ROOT`]).
//! Placeholders are sequential `{}` exactly as in `bulba-oobe`'s
//! `Language::format` (de/bulba-oobe/src/i18n.rs): args are consumed in
//! order, `{}` inside an argument is not re-substituted, and a missing arg
//! leaves `{}` in place (debug_assert in debug builds).
//!
//! Locale config is read and written at [`DEFAULT_LOCALE_CONF`]
//! (`/etc/bulba/locale.conf`, `LANG=` line); the path is overridable with
//! the `BULBA_LOCALE_CONF` env var (fixtures/tests). Note the older
//! bulba-oobe-apply writes `/etc/locale.conf` instead; migrating app
//! writers/readers to this crate is a later task, not done here.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const DEFAULT_LOCALE_CONF: &str = "/etc/bulba/locale.conf";
pub const DEFAULT_CATALOGS_ROOT: &str = "/usr/share/bulba-i18n";
pub const LOCALE_CONF_ENV: &str = "BULBA_LOCALE_CONF";

const PLURAL_SUFFIXES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];
const ENV_PRECEDENCE: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

/// Normalize a locale string to BCP47-ish form (`ru_RU.UTF-8` -> `ru-RU`,
/// `zh_hant_tw` -> `zh-Hant-TW`). Returns `None` for empty input and for
/// the `C`/`POSIX` locales, which carry no language information.
pub fn normalize_locale(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches('"').trim_matches('\'');
    let head = raw.split(['.', '@']).next()?;
    let mut parts = head.split(['-', '_']).filter(|p| !p.is_empty());
    let language = parts.next()?.to_ascii_lowercase();
    if language.is_empty()
        || !language.bytes().all(|b| b.is_ascii_alphabetic())
        || language == "c"
        || language == "posix"
    {
        return None;
    }
    let mut out = language;
    for part in parts {
        out.push('-');
        if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            // Script subtag: Titlecase.
            let lower = part.to_ascii_lowercase();
            out.push_str(&lower[..1].to_ascii_uppercase());
            out.push_str(&lower[1..]);
        } else {
            out.push_str(&part.to_ascii_uppercase());
        }
    }
    Some(out)
}

/// Language subtag of a locale (`ru-RU` -> `ru`), lowercase.
pub fn language_of(locale: &str) -> String {
    normalize_locale(locale)
        .and_then(|n| n.split('-').next().map(str::to_string))
        .or_else(|| {
            let l = locale
                .trim()
                .split(['-', '_', '.', '@'])
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            (!l.is_empty()).then_some(l)
        })
        .unwrap_or_default()
}

/// Fallback chain for a locale: progressively shorter forms, then `en`,
/// deduplicated. `zh-Hant-TW` -> `[zh-Hant-TW, zh-Hant, zh, en]`;
/// `pt_BR.UTF-8` -> `[pt-BR, pt, en]`; `C.UTF-8` -> `[en]`.
pub fn fallback_chain(locale: &str) -> Vec<String> {
    let Some(normalized) = normalize_locale(locale) else {
        return vec!["en".to_string()];
    };
    let parts: Vec<&str> = normalized.split('-').collect();
    let mut chain: Vec<String> = (1..=parts.len())
        .rev()
        .map(|n| parts[..n].join("-"))
        .collect();
    if !chain.iter().any(|c| c == "en") {
        chain.push("en".to_string());
    }
    chain
}

/// Parse the `LANG=` value from locale.conf content, normalized.
pub fn parse_locale_conf(content: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let value = line.trim().strip_prefix("LANG=")?;
        normalize_locale(value)
    })
}

/// Detect the locale: `LC_ALL` > `LC_MESSAGES` > `LANG` env vars
/// (skipping empty and `C`/`POSIX` values), then the `LANG=` line of
/// locale.conf content, then `en`. Returns a normalized locale such as
/// `ru-RU`; callers pass `fallback_chain(&detect())` to [`Catalog::load`].
/// Pure: takes the env as `(name, value)` pairs plus file content.
pub fn detect_from(env: &[(&str, &str)], locale_conf: Option<&str>) -> String {
    for name in ENV_PRECEDENCE {
        if let Some((_, value)) = env.iter().find(|(k, _)| *k == name) {
            if let Some(locale) = normalize_locale(value) {
                return locale;
            }
        }
    }
    locale_conf
        .and_then(parse_locale_conf)
        .unwrap_or_else(|| "en".to_string())
}

/// Path of the locale config file: `$BULBA_LOCALE_CONF` if set and
/// non-empty, else [`DEFAULT_LOCALE_CONF`].
pub fn locale_conf_path() -> PathBuf {
    match std::env::var_os(LOCALE_CONF_ENV) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(DEFAULT_LOCALE_CONF),
    }
}

/// Detect using the process environment and [`locale_conf_path`].
pub fn detect() -> String {
    let owned: Vec<(String, String)> = ENV_PRECEDENCE
        .iter()
        .filter_map(|name| std::env::var(name).ok().map(|v| (name.to_string(), v)))
        .collect();
    let pairs: Vec<(&str, &str)> = owned
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let content = fs::read_to_string(locale_conf_path()).ok();
    detect_from(&pairs, content.as_deref())
}

/// POSIX form of a locale for `LANG=`, e.g. `ru-RU` -> `ru_RU.UTF-8`,
/// `en` -> `en.UTF-8`. Unparseable input falls back to `en.UTF-8`.
pub fn posix_locale(lang: &str) -> String {
    let normalized = normalize_locale(lang).unwrap_or_else(|| "en".to_string());
    format!("{}.UTF-8", normalized.replace('-', "_"))
}

/// Persist `lang` to [`locale_conf_path`] atomically (tmp file + rename,
/// parent directories created): writes `LANG=<posix locale>\n`.
pub fn persist(lang: &str) -> io::Result<()> {
    persist_to(&locale_conf_path(), lang)
}

/// [`persist`] with an explicit target path (tests/fixtures).
pub fn persist_to(path: &Path, lang: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut tmp_os = path.as_os_str().to_os_string();
    tmp_os.push(format!(".tmp{}", std::process::id()));
    let tmp = PathBuf::from(tmp_os);
    fs::write(&tmp, format!("LANG={}\n", posix_locale(lang)))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// CLDR plural category for integer `n` in `locale`, one of
/// `zero`/`one`/`two`/`few`/`many`/`other`. Exact rules for the shipped
/// sets (en/de: one/other; ru/uk: one/few/many; ar: all six; ja/ko/zh/th/
/// id/vi: other-only); pl/cs/sk/hr/sl use the one/few/many integer
/// approximation grouped in r13. Default: one/other.
pub fn plural_category(locale: &str, n: u64) -> &'static str {
    match language_of(locale).as_str() {
        "ar" => match n {
            0 => "zero",
            1 => "one",
            2 => "two",
            _ => {
                let r = n % 100;
                if (3..=10).contains(&r) {
                    "few"
                } else if (11..=99).contains(&r) {
                    "many"
                } else {
                    "other"
                }
            }
        },
        "ru" | "uk" => {
            let mod10 = n % 10;
            let mod100 = n % 100;
            if mod10 == 1 && mod100 != 11 {
                "one"
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                "few"
            } else if mod10 == 0 || (5..=9).contains(&mod10) || (11..=14).contains(&mod100) {
                "many"
            } else {
                "other"
            }
        }
        "pl" | "cs" | "sk" | "hr" | "sl" => {
            let mod10 = n % 10;
            let mod100 = n % 100;
            if n == 1 {
                "one"
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                "few"
            } else {
                "many"
            }
        }
        "ja" | "ko" | "zh" | "th" | "id" | "vi" => "other",
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

/// Plural suffixes a complete catalog for `locale` must provide
/// (directly, or via an `_other` alias accepted by [`validate`]).
pub fn required_plural_suffixes(locale: &str) -> &'static [&'static str] {
    match language_of(locale).as_str() {
        "ar" => &["zero", "one", "two", "few", "many", "other"],
        "ru" | "uk" | "pl" | "cs" | "sk" | "hr" | "sl" => &["one", "few", "many"],
        "en" | "de" => &["one", "other"],
        "ja" | "ko" | "zh" | "th" | "id" | "vi" => &["other"],
        _ => &["other"],
    }
}

/// Sequential `{}` substitution, mirroring bulba-oobe `Language::format`:
/// each `{}` in `template` consumes the next arg; `{}` inside an arg is
/// not re-substituted; a missing arg leaves `{}` (debug_asserts).
pub fn format_template(template: &str, args: &[&dyn Display]) -> String {
    let mut args = args.iter();
    let mut parts = template.split("{}");
    let mut text = parts.next().unwrap_or_default().to_string();
    let mut missing = false;
    for part in parts {
        if let Some(arg) = args.next() {
            text.push_str(&arg.to_string());
        } else {
            missing = true;
            text.push_str("{}");
        }
        text.push_str(part);
    }
    debug_assert!(!missing, "unfilled translation placeholder");
    text
}

/// Parse a flat TOML-subset catalog: `key = "value"` lines, `#` comments
/// and blank lines skipped, `\" \\ \n \t \r \uXXXX` escapes in values.
/// Malformed lines are skipped (no panic); later keys override earlier.
pub fn parse_catalog(text: &str) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            continue;
        }
        if let Some(value) = parse_basic_string(value.trim()) {
            entries.insert(key.to_string(), value);
        }
    }
    entries
}

fn parse_basic_string(value: &str) -> Option<String> {
    let mut chars = value.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&hex, 16).ok()?;
                    out.push(char::from_u32(code)?);
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
}

/// A merged catalog for one app: fallback locales loaded least-specific
/// first, so a key in a more specific locale overrides the parent's.
#[derive(Debug, Clone)]
pub struct Catalog {
    app: String,
    locale: String,
    entries: BTreeMap<String, String>,
}

impl Catalog {
    /// Load `<catalogs_root>/<app>/<locale>.toml` for each locale in
    /// `chain` (most specific first, e.g. from [`fallback_chain`]),
    /// merging least-specific first. Missing files yield an empty
    /// catalog for that locale (no panic).
    pub fn load(app: &str, chain: &[String], catalogs_root: &Path) -> Self {
        let mut entries = BTreeMap::new();
        for locale in chain.iter().rev() {
            let path = catalogs_root.join(app).join(format!("{locale}.toml"));
            if let Ok(text) = fs::read_to_string(&path) {
                entries.extend(parse_catalog(&text));
            }
        }
        Catalog {
            app: app.to_string(),
            locale: chain.first().cloned().unwrap_or_else(|| "en".to_string()),
            entries,
        }
    }

    /// Empty catalog (no entries) for `locale`.
    pub fn empty(locale: &str) -> Self {
        Catalog {
            app: String::new(),
            locale: locale.to_string(),
            entries: BTreeMap::new(),
        }
    }

    pub fn app(&self) -> &str {
        &self.app
    }

    /// Primary (most specific) locale this catalog was loaded for.
    pub fn locale(&self) -> &str {
        &self.locale
    }

    pub fn entries(&self) -> &BTreeMap<String, String> {
        &self.entries
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Translate `key` through the merged (already fallback-resolved)
    /// entries, then sequential `{}` substitution. A key missing in
    /// every locale of the chain renders as the key itself.
    pub fn t(&self, key: &str, args: &[&dyn Display]) -> String {
        match self.get(key) {
            Some(template) => format_template(template, args),
            None => key.to_string(),
        }
    }

    /// Translate a pluralized `key` for count `n`: picks
    /// `{key}_{category}` by CLDR category of this catalog's locale,
    /// falling back to `{key}_other`, then `{key}`, then the key itself.
    /// `n` is not auto-inserted; pass it in `args` if the template has
    /// a `{}` for it.
    pub fn plural(&self, key: &str, n: u64, args: &[&dyn Display]) -> String {
        let category = plural_category(&self.locale, n);
        let suffixed = format!("{key}_{category}");
        let other = format!("{key}_other");
        let template = self
            .get(&suffixed)
            .or_else(|| self.get(&other))
            .or_else(|| self.get(key));
        match template {
            Some(template) => format_template(template, args),
            None => key.to_string(),
        }
    }
}

fn plural_base(key: &str) -> (&str, bool) {
    for suffix in PLURAL_SUFFIXES {
        if let Some(base) = key.strip_suffix(&format!("_{suffix}")) {
            if !base.is_empty() {
                return (base, true);
            }
        }
    }
    (key, false)
}

/// Parity gate over a set of catalogs (`(locale, entries)` pairs, one
/// locale's map per locale). `en` is the reference. Returns one error
/// string per violation (empty = pass):
/// - a non-plural `en` key missing or empty in another locale;
/// - a key present in a locale whose base is not an `en` base (extra key);
/// - `{}` placeholder count differing from the `en` reference (for
///   plural variants absent in `en`, the `{base}_other`/`{base}_one`
///   `en` variant is the reference);
/// - a plural group missing a suffix required for that locale by
///   [`required_plural_suffixes`], unless `{base}_other` is present
///   (the `_other` alias satisfies any required suffix).
pub fn validate(catalogs: &[(String, BTreeMap<String, String>)]) -> Vec<String> {
    let Some(en_index) = catalogs
        .iter()
        .position(|(locale, _)| language_of(locale) == "en")
    else {
        return vec!["missing en catalog (reference locale)".to_string()];
    };
    let en = &catalogs[en_index].1;
    let en_bases: BTreeSet<&str> = en.keys().map(|k| plural_base(k).0).collect();
    let en_plural_bases: BTreeSet<&str> = en
        .keys()
        .filter_map(|k| {
            let (base, plural) = plural_base(k);
            plural.then_some(base)
        })
        .collect();

    let mut errors = Vec::new();
    for (locale, entries) in catalogs {
        // Empty values are missing translations.
        for (key, value) in entries {
            if value.is_empty() {
                errors.push(format!("{locale}: empty value for {key}"));
            }
        }
        // Extra keys: base unknown to en.
        for key in entries.keys() {
            let (base, _) = plural_base(key);
            if !en_bases.contains(base) {
                errors.push(format!("{locale}: unexpected key {key} (not in en)"));
            }
        }
        // Missing non-plural en keys.
        for key in en.keys() {
            let (_, plural) = plural_base(key);
            if !plural && !entries.contains_key(key) {
                errors.push(format!("{locale}: missing key {key} (in en)"));
            }
        }
        // Plural completeness per locale rules (or _other alias).
        for base in &en_plural_bases {
            let other_key = format!("{base}_other");
            for suffix in required_plural_suffixes(locale) {
                let wanted = format!("{base}_{suffix}");
                if !entries.contains_key(&wanted) && !entries.contains_key(&other_key) {
                    errors.push(format!(
                        "{locale}: missing plural {wanted} (and no {other_key} alias)"
                    ));
                }
            }
        }
        // Placeholder parity against the en reference for this key.
        for (key, value) in entries {
            let (base, _) = plural_base(key);
            let reference = en
                .get(key)
                .or_else(|| en.get(&format!("{base}_other")))
                .or_else(|| en.get(&format!("{base}_one")));
            if let Some(reference) = reference {
                let want = reference.matches("{}").count();
                let got = value.matches("{}").count();
                if want != got {
                    errors.push(format!(
                        "{locale}: placeholder mismatch for {key}: en has {want} {{}}, found {got}"
                    ));
                }
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn pairs<'a>(items: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        items.to_vec()
    }

    fn tempdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bulba-i18n-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_catalogs() -> Vec<(String, BTreeMap<String, String>)> {
        ["en", "ru", "de"]
            .iter()
            .map(|locale| {
                let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("catalogs/sample")
                    .join(format!("{locale}.toml"));
                let text = fs::read_to_string(&path).unwrap();
                (locale.to_string(), parse_catalog(&text))
            })
            .collect()
    }

    #[test]
    fn fallback_chain_cases() {
        assert_eq!(
            fallback_chain("zh-Hant-TW"),
            ["zh-Hant-TW", "zh-Hant", "zh", "en"]
        );
        assert_eq!(fallback_chain("pt_BR.UTF-8"), ["pt-BR", "pt", "en"]);
        assert_eq!(fallback_chain("ru_RU.UTF-8"), ["ru-RU", "ru", "en"]);
        assert_eq!(fallback_chain("en-US"), ["en-US", "en"]);
        assert_eq!(fallback_chain("en"), ["en"]);
        assert_eq!(fallback_chain("C.UTF-8"), ["en"]);
        assert_eq!(fallback_chain(""), ["en"]);
        assert_eq!(fallback_chain("de"), ["de", "en"]);
    }

    #[test]
    fn normalize_locale_cases() {
        assert_eq!(normalize_locale("ru_RU.UTF-8").as_deref(), Some("ru-RU"));
        assert_eq!(
            normalize_locale("zh_hant_tw").as_deref(),
            Some("zh-Hant-TW")
        );
        assert_eq!(
            normalize_locale("en_US.UTF-8@euro").as_deref(),
            Some("en-US")
        );
        assert_eq!(normalize_locale("C.UTF-8"), None);
        assert_eq!(normalize_locale("POSIX"), None);
        assert_eq!(normalize_locale(""), None);
    }

    #[test]
    fn detect_precedence_env_over_conf_over_en() {
        let conf = Some("LANG=de_DE.UTF-8\n");
        // LC_ALL beats LC_MESSAGES, LANG and conf.
        assert_eq!(
            detect_from(
                &pairs(&[
                    ("LANG", "en_US.UTF-8"),
                    ("LC_MESSAGES", "fr_FR.UTF-8"),
                    ("LC_ALL", "ru_RU.UTF-8"),
                ]),
                conf,
            ),
            "ru-RU"
        );
        assert_eq!(
            detect_from(
                &pairs(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "fr_FR.UTF-8")]),
                conf,
            ),
            "fr-FR"
        );
        assert_eq!(
            detect_from(&pairs(&[("LANG", "es_ES.UTF-8")]), conf),
            "es-ES"
        );
        // No (usable) env -> locale.conf.
        assert_eq!(detect_from(&pairs(&[]), conf), "de-DE");
        assert_eq!(
            detect_from(&pairs(&[("LANG", "C.UTF-8"), ("LC_ALL", "")]), conf),
            "de-DE"
        );
        // Nothing anywhere -> en.
        assert_eq!(detect_from(&pairs(&[]), None), "en");
        assert_eq!(detect_from(&pairs(&[("LANG", "C.UTF-8")]), Some("")), "en");
    }

    #[test]
    fn parse_locale_conf_reads_lang_line() {
        assert_eq!(
            parse_locale_conf("# comment\nLANG=ru_RU.UTF-8\nLC_TIME=de_DE.UTF-8\n"),
            Some("ru-RU".to_string())
        );
        assert_eq!(parse_locale_conf("LC_TIME=de_DE.UTF-8\n"), None);
        assert_eq!(parse_locale_conf("LANG=\n"), None);
        assert_eq!(
            parse_locale_conf("  LANG=\"de_DE.UTF-8\"  \n"),
            Some("de-DE".to_string())
        );
    }

    #[test]
    fn format_sequential_and_arg_not_resubstituted() {
        assert_eq!(format_template("{} and {}!", &[&"a", &42]), "a and 42!");
        // Precedent from bulba-oobe tests: {} inside an argument stays.
        assert_eq!(
            format_template("Enter the password for “{}”.", &[&"{}"]),
            "Enter the password for “{}”."
        );
        assert_eq!(format_template("plain", &[]), "plain");
        // Extra args are ignored (macro semantics consume lazily).
        assert_eq!(format_template("{}", &[&"x", &"y"]), "x");
    }

    #[test]
    fn plural_category_en_de() {
        assert_eq!(plural_category("en", 1), "one");
        assert_eq!(plural_category("en", 0), "other");
        assert_eq!(plural_category("en", 2), "other");
        assert_eq!(plural_category("en-US", 1), "one");
        assert_eq!(plural_category("de", 1), "one");
        assert_eq!(plural_category("de", 5), "other");
    }

    #[test]
    fn plural_category_ru() {
        for (n, want) in [
            (1, "one"),
            (2, "few"),
            (3, "few"),
            (4, "few"),
            (5, "many"),
            (11, "many"),
            (12, "many"),
            (14, "many"),
            (21, "one"),
            (22, "few"),
            (25, "many"),
            (101, "one"),
            (111, "many"),
            (112, "many"),
        ] {
            assert_eq!(plural_category("ru", n), want, "ru n={n}");
        }
        assert_eq!(plural_category("ru-RU", 2), "few");
        assert_eq!(plural_category("uk", 5), "many");
    }

    #[test]
    fn plural_category_ar_and_other_only() {
        for (n, want) in [
            (0, "zero"),
            (1, "one"),
            (2, "two"),
            (3, "few"),
            (10, "few"),
            (11, "many"),
            (99, "many"),
            (100, "other"),
            (102, "other"),
            (103, "few"),
        ] {
            assert_eq!(plural_category("ar", n), want, "ar n={n}");
        }
        assert_eq!(plural_category("ar-EG", 2), "two");
        for locale in ["ja", "ko", "zh", "zh-Hant", "th", "id", "vi"] {
            assert_eq!(plural_category(locale, 1), "other", "{locale}");
            assert_eq!(plural_category(locale, 7), "other", "{locale}");
        }
    }

    #[test]
    fn parse_catalog_subset() {
        let parsed = parse_catalog(
            "# comment\n\
             title = \"A \\\"quoted\\\" title\"\n\
             tabs = \"a\\tb\"\n\
             empty = \"\"\n\
             unquoted = bare\n\
             bad line without equals\n\
             spaced_key = \"v\" # trailing text stays out of the quote\n",
        );
        assert_eq!(parsed.get("title").unwrap(), "A \"quoted\" title");
        assert_eq!(parsed.get("tabs").unwrap(), "a\tb");
        assert_eq!(parsed.get("empty").unwrap(), "");
        assert!(!parsed.contains_key("unquoted"));
        assert_eq!(parsed.get("spaced_key").unwrap(), "v");
    }

    #[test]
    fn sample_catalogs_parse_and_plurals() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("catalogs");
        let en = Catalog::load("sample", &fallback_chain("en"), &root);
        assert_eq!(en.t("welcome", &[]), "Welcome");
        assert_eq!(en.plural("files", 1, &[&1]), "1 file");
        assert_eq!(en.plural("files", 3, &[&3]), "3 files");
        assert_eq!(en.t("greeting", &[&"Ada"]), "Hello, Ada!");

        let ru = Catalog::load("sample", &fallback_chain("ru_RU.UTF-8"), &root);
        assert_eq!(ru.locale(), "ru-RU");
        assert_eq!(ru.t("greeting", &[&"Аня"]), "Здравствуйте, Аня!");
        assert_eq!(ru.plural("files", 1, &[&1]), "1 файл");
        assert_eq!(ru.plural("files", 2, &[&2]), "2 файла");
        assert_eq!(ru.plural("files", 5, &[&5]), "5 файлов");
        assert_eq!(ru.plural("files", 21, &[&21]), "21 файл");

        let de = Catalog::load("sample", &fallback_chain("de"), &root);
        assert_eq!(de.plural("files", 1, &[&1]), "1 Datei");
        assert_eq!(de.plural("files", 2, &[&2]), "2 Dateien");

        // Sample catalogs pass the full parity gate.
        assert_eq!(validate(&sample_catalogs()), Vec::<String>::new());
    }

    #[test]
    fn fallback_merge_child_overrides_parent() {
        let root = tempdir("merge");
        let app = root.join("app");
        fs::create_dir_all(&app).unwrap();
        fs::write(
            app.join("en.toml"),
            "title = \"English title\"\ngreeting = \"Hello, {}!\"\nfiles_one = \"{} file\"\nfiles_other = \"{} files\"\n",
        )
        .unwrap();
        fs::write(app.join("ru.toml"), "greeting = \"Privet, {}!\"\n").unwrap();
        fs::write(app.join("ru-RU.toml"), "title = \"RU-RU title\"\n").unwrap();

        let chain = fallback_chain("ru_RU.UTF-8");
        let catalog = Catalog::load("app", &chain, &root);
        // Child (ru-RU) overrides parent (en) for its own key...
        assert_eq!(catalog.t("title", &[]), "RU-RU title");
        // ...parent (ru) wins over en where present...
        assert_eq!(catalog.t("greeting", &[&"Ada"]), "Privet, Ada!");
        // ...and en fills keys neither ru-RU nor ru define.
        assert_eq!(catalog.plural("files", 1, &[&1]), "1 file");
        // ru category many has no files_many here -> _other alias (en text).
        assert_eq!(catalog.plural("files", 5, &[&5]), "5 files");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_catalog_and_key_do_not_panic() {
        let root = tempdir("missing");
        let catalog = Catalog::load("nope", &fallback_chain("ru"), &root);
        assert!(catalog.entries().is_empty());
        assert_eq!(catalog.t("some.key", &[]), "some.key");
        assert_eq!(catalog.plural("some.key", 3, &[]), "some.key");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn persist_roundtrips_through_detect() {
        let dir = tempdir("persist");
        let path = dir.join("nested/deeper/locale.conf");
        persist_to(&path, "ru-RU").unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content, "LANG=ru_RU.UTF-8\n");
        assert_eq!(detect_from(&pairs(&[]), Some(&content)), "ru-RU");
        // Overwrite via rename replaces the previous value.
        persist_to(&path, "de").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "LANG=de.UTF-8\n");
        // Tmp file was renamed away, not left behind.
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "tmp leftovers: {leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_reports_missing_placeholder_and_plural() {
        let mut catalogs = sample_catalogs();
        {
            let ru = &mut catalogs[1].1;
            ru.remove("greeting"); // missing key vs en
            ru.insert("title".into(), "{} title".into()); // placeholder mismatch
            ru.remove("files_many"); // still ok via files_other alias...
        }
        assert!(
            validate(&catalogs)
                .iter()
                .all(|e| !e.contains("files_many")),
            "files_other alias should satisfy ru many"
        );
        {
            let ru = &mut catalogs[1].1;
            ru.remove("files_other"); // ...now few/many are incomplete
            ru.remove("files_few");
        }
        let errors = validate(&catalogs);
        assert!(
            errors.iter().any(|e| e.contains("missing key greeting")),
            "{errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|e| e.contains("placeholder mismatch for title")),
            "{errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|e| e.contains("missing plural files_few")),
            "{errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|e| e.contains("missing plural files_many")),
            "{errors:?}"
        );
    }

    #[test]
    fn validate_requires_en_reference() {
        let catalogs = vec![("ru".to_string(), parse_catalog("title = \"x\"\n"))];
        assert_eq!(
            validate(&catalogs),
            vec!["missing en catalog (reference locale)".to_string()]
        );
    }
}
