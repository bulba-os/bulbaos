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
use std::fmt::{self, Display};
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

/// Language subtags normally written right-to-left.
const RTL_LANGUAGES: [&str; 14] = [
    "ar", "ckb", "dv", "fa", "he", "iw", "khw", "ks", "ps", "sd", "syr", "ug", "ur", "yi",
];

/// Script subtags written right-to-left, in normalized Titlecase form.
const RTL_SCRIPTS: [&str; 6] = ["Adlm", "Arab", "Hebr", "Nkoo", "Syrc", "Thaa"];

/// Whether `locale` is normally written right-to-left: by language subtag
/// (ar, he, fa, ur, ...) or by an explicit script subtag (`az-Arab`).
/// Region subtags do not matter (`ar-EG` is RTL). Unparseable and
/// `C`/`POSIX` locales are not RTL.
pub fn is_rtl(locale: &str) -> bool {
    let Some(normalized) = normalize_locale(locale) else {
        return false;
    };
    let mut parts = normalized.split('-');
    let language = parts.next().unwrap_or_default();
    RTL_LANGUAGES.contains(&language) || parts.any(|part| RTL_SCRIPTS.contains(&part))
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

/// CLDR cardinal plural rule family. Integer operands only: `n` is a
/// `u64`, so categories that CLDR reserves for fractions (`many` in
/// cs/sk, `other` in ru/uk/pl) are unreachable here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PluralRule {
    /// Every count is `other` (ja, ko, zh, id, th).
    OtherOnly,
    /// `one` for 1 (en, de, nl, sv, hu, el, da, fi, nb, tr).
    OneOther,
    /// `one` for 0 and 1 (hi, fa, vi: CLDR `i = 0 or n = 1`).
    OneZeroOther,
    /// `one` for 1 (and 0 when `zero_is_one`: fr, pt), `many` for exact
    /// millions (fr, es, it, pt).
    MillionMany { zero_is_one: bool },
    /// East Slavic: `one` for 1/21/31..., `few` for 2-4/22-24..., else
    /// `many` (ru, uk).
    EastSlavic,
    /// Croatian: same `one`/`few` modulo rule as East Slavic, but the
    /// remainder is `other` (hr has no `many`).
    Croatian,
    /// Polish: `one` only for 1, `few` for 2-4/22-24..., else `many`.
    Polish,
    /// Czech/Slovak: `one` for 1, `few` for 2-4, else `other`.
    CzechSlovak,
    /// Romanian: `one` for 1, `few` for 0 and 1-19 modulo 100, else `other`.
    Romanian,
    /// Hebrew: `one` 1, `two` 2, else `other`.
    Hebrew,
    /// Slovenian: `one`/`two`/`few` on 1/2/3-4 modulo 100, else `other`.
    Slovenian,
    /// Arabic: all six categories.
    Arabic,
}

impl PluralRule {
    fn category(self, n: u64) -> &'static str {
        match self {
            PluralRule::OtherOnly => "other",
            PluralRule::OneOther => {
                if n == 1 {
                    "one"
                } else {
                    "other"
                }
            }
            PluralRule::OneZeroOther => {
                if n <= 1 {
                    "one"
                } else {
                    "other"
                }
            }
            PluralRule::MillionMany { zero_is_one } => {
                if n == 1 || (zero_is_one && n == 0) {
                    "one"
                } else if n != 0 && n.is_multiple_of(1_000_000) {
                    "many"
                } else {
                    "other"
                }
            }
            PluralRule::EastSlavic | PluralRule::Croatian => {
                let (mod10, mod100) = (n % 10, n % 100);
                if mod10 == 1 && mod100 != 11 {
                    "one"
                } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                    "few"
                } else if self == PluralRule::EastSlavic {
                    "many"
                } else {
                    "other"
                }
            }
            PluralRule::Polish => {
                let (mod10, mod100) = (n % 10, n % 100);
                if n == 1 {
                    "one"
                } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                    "few"
                } else {
                    "many"
                }
            }
            PluralRule::CzechSlovak => match n {
                1 => "one",
                2..=4 => "few",
                _ => "other",
            },
            PluralRule::Romanian => {
                if n == 1 {
                    "one"
                } else if n == 0 || (1..=19).contains(&(n % 100)) {
                    "few"
                } else {
                    "other"
                }
            }
            PluralRule::Hebrew => match n {
                1 => "one",
                2 => "two",
                _ => "other",
            },
            PluralRule::Slovenian => match n % 100 {
                1 => "one",
                2 => "two",
                3..=4 => "few",
                _ => "other",
            },
            PluralRule::Arabic => match n {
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
        }
    }

    /// Categories this rule can produce for integer counts.
    fn suffixes(self) -> &'static [&'static str] {
        match self {
            PluralRule::OtherOnly => &["other"],
            PluralRule::OneOther | PluralRule::OneZeroOther => &["one", "other"],
            PluralRule::MillionMany { .. } => &["one", "many", "other"],
            PluralRule::EastSlavic | PluralRule::Polish => &["one", "few", "many"],
            PluralRule::Croatian => &["one", "few", "other"],
            PluralRule::CzechSlovak | PluralRule::Romanian => &["one", "few", "other"],
            PluralRule::Hebrew => &["one", "two", "other"],
            PluralRule::Slovenian => &["one", "two", "few", "other"],
            PluralRule::Arabic => &["zero", "one", "two", "few", "many", "other"],
        }
    }
}

/// CLDR cardinal rules for the 33 shipped wave locales (r16 grouping),
/// keyed by language subtag. `zh-Hans`/`zh-Hant` share `zh`. Any other
/// language gets the CLDR root rule, `other` only.
const PLURAL_RULES: &[(&str, PluralRule)] = &[
    // other-only
    ("ja", PluralRule::OtherOnly),
    ("ko", PluralRule::OtherOnly),
    ("th", PluralRule::OtherOnly),
    ("id", PluralRule::OtherOnly),
    ("zh", PluralRule::OtherOnly),
    // one/other (hi/fa/vi: one for 0-1)
    ("da", PluralRule::OneOther),
    ("de", PluralRule::OneOther),
    ("el", PluralRule::OneOther),
    ("en", PluralRule::OneOther),
    ("fi", PluralRule::OneOther),
    ("hu", PluralRule::OneOther),
    ("nb", PluralRule::OneOther),
    ("nl", PluralRule::OneOther),
    ("sv", PluralRule::OneOther),
    ("tr", PluralRule::OneOther),
    ("fa", PluralRule::OneZeroOther),
    ("hi", PluralRule::OneZeroOther),
    ("vi", PluralRule::OneZeroOther),
    // one/many/other (many = exact millions)
    ("es", PluralRule::MillionMany { zero_is_one: false }),
    ("it", PluralRule::MillionMany { zero_is_one: false }),
    ("fr", PluralRule::MillionMany { zero_is_one: true }),
    ("pt", PluralRule::MillionMany { zero_is_one: true }),
    // one/few/other (Croatian has no `many`)
    ("hr", PluralRule::Croatian),
    // one/few/many
    ("ru", PluralRule::EastSlavic),
    ("uk", PluralRule::EastSlavic),
    ("pl", PluralRule::Polish),
    ("cs", PluralRule::CzechSlovak),
    ("sk", PluralRule::CzechSlovak),
    // single-locale families
    ("ro", PluralRule::Romanian),
    ("he", PluralRule::Hebrew),
    ("sl", PluralRule::Slovenian),
    ("ar", PluralRule::Arabic),
];

fn plural_rule(locale: &str) -> PluralRule {
    let language = language_of(locale);
    PLURAL_RULES
        .iter()
        .find_map(|(code, rule)| (*code == language).then_some(*rule))
        .unwrap_or(PluralRule::OtherOnly)
}

/// CLDR plural category for integer `n` in `locale`, one of
/// `zero`/`one`/`two`/`few`/`many`/`other`, from the static table for the
/// 33 shipped wave locales ([`PLURAL_RULES`]). Unknown languages get the
/// CLDR root rule (`other`); fractions are out of scope (`n` is `u64`).
pub fn plural_category(locale: &str, n: u64) -> &'static str {
    plural_rule(locale).category(n)
}

/// Plural suffixes a complete catalog for `locale` must provide
/// (directly, or via an `_other` alias accepted by [`validate`]).
pub fn required_plural_suffixes(locale: &str) -> &'static [&'static str] {
    plural_rule(locale).suffixes()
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

/// Error from [`format_checked`]: a template problem the lenient
/// [`format_template`] would silently render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// `{name}` with a non-empty name; only sequential `{}` is supported.
    /// `position` is the byte offset of the opening `{`.
    UnknownPlaceholder { position: usize, name: String },
    /// `{` with no closing `}`.
    UnclosedBrace { position: usize },
    /// `}` without an opening `{`.
    UnmatchedBrace { position: usize },
    /// Fewer arguments than `{}` placeholders; `found` is `args.len()`.
    MissingArgument { position: usize, found: usize },
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormatError::UnknownPlaceholder { position, name } => write!(
                f,
                "unknown placeholder {{{name}}} at byte {position} (only sequential {{}} is supported)"
            ),
            FormatError::UnclosedBrace { position } => {
                write!(f, "unclosed '{{' at byte {position}")
            }
            FormatError::UnmatchedBrace { position } => {
                write!(f, "unmatched '}}' at byte {position}")
            }
            FormatError::MissingArgument { position, found } => write!(
                f,
                "missing argument for {{}} at byte {position} ({found} given)"
            ),
        }
    }
}

impl std::error::Error for FormatError {}

/// Strict [`format_template`]: same sequential `{}` substitution (args are
/// not re-substituted, extra args are ignored) but malformed templates are
/// reported instead of rendered. Errors on `{name}` placeholders, stray
/// `{`/`}`, and missing arguments. `position`s are byte offsets.
pub fn format_checked(template: &str, args: &[&dyn Display]) -> Result<String, FormatError> {
    let mut out = String::with_capacity(template.len());
    let mut next_arg = 0usize;
    let mut chars = template.char_indices();
    while let Some((position, c)) = chars.next() {
        match c {
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for (_, next) in chars.by_ref() {
                    if next == '}' {
                        closed = true;
                        break;
                    }
                    name.push(next);
                }
                if !closed {
                    return Err(FormatError::UnclosedBrace { position });
                }
                if !name.is_empty() {
                    return Err(FormatError::UnknownPlaceholder { position, name });
                }
                let Some(arg) = args.get(next_arg) else {
                    return Err(FormatError::MissingArgument {
                        position,
                        found: args.len(),
                    });
                };
                out.push_str(&arg.to_string());
                next_arg += 1;
            }
            '}' => return Err(FormatError::UnmatchedBrace { position }),
            other => out.push(other),
        }
    }
    Ok(out)
}

/// Wrap an interpolated value in a Unicode bidi isolate (FSI U+2068 ...
/// PDI U+2069) so an external token (SSID, path, device model, `user@host`)
/// cannot reorder the surrounding sentence. The value itself is unchanged.
pub fn bidi_isolate(value: &str) -> String {
    format!("\u{2068}{value}\u{2069}")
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

    /// [`format_checked`] for `key`: a missing key is not a format error,
    /// it renders as the key itself (same contract as [`Catalog::t`]).
    pub fn t_checked(&self, key: &str, args: &[&dyn Display]) -> Result<String, FormatError> {
        match self.get(key) {
            Some(template) => format_checked(template, args),
            None => Ok(key.to_string()),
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
        for locale in ["ja", "ko", "zh", "zh-Hant", "th", "id"] {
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

    /// Generic fallback gate: for a locale with no catalog file at all, every
    /// key of the fixture en catalog still resolves to the en value (the
    /// chain ends in en, so nothing renders as a bare key).
    #[test]
    fn missing_locale_falls_back_to_en_for_every_key() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("catalogs");
        let en = Catalog::load("sample", &fallback_chain("en"), &root);
        assert!(!en.entries().is_empty(), "fixture en catalog is empty");
        let missing = Catalog::load("sample", &fallback_chain("xx_XX.UTF-8"), &root);
        assert_eq!(missing.locale(), "xx-XX");
        for (key, value) in en.entries() {
            assert_eq!(
                missing.get(key),
                Some(value.as_str()),
                "key {key} did not fall back to en"
            );
        }
    }

    const PLURAL_SAMPLES: [u64; 11] = [0, 1, 2, 5, 21, 22, 25, 100, 101, 102, 105];

    fn assert_plural_group(locales: &[&str], expected: [&str; 11]) {
        for &locale in locales {
            for (n, want) in PLURAL_SAMPLES.iter().zip(expected) {
                assert_eq!(plural_category(locale, *n), want, "{locale} n={n}");
            }
        }
    }

    /// The 33 shipped wave locales, grouped by CLDR rule family (r16).
    #[test]
    fn plural_category_cldr_wave_locales() {
        let other = ["other"; 11];
        assert_plural_group(&["ja", "ko", "zh-Hans", "zh-Hant", "id", "th"], other);
        assert_plural_group(
            &["en", "de", "nl", "sv", "hu", "el", "da", "fi", "nb", "tr"],
            [
                "other", "one", "other", "other", "other", "other", "other", "other", "other",
                "other", "other",
            ],
        );
        assert_plural_group(
            &["hi", "fa", "vi"],
            [
                "one", "one", "other", "other", "other", "other", "other", "other", "other",
                "other", "other",
            ],
        );
        assert_plural_group(
            &["es", "it"],
            [
                "other", "one", "other", "other", "other", "other", "other", "other", "other",
                "other", "other",
            ],
        );
        assert_plural_group(
            &["fr", "pt"],
            [
                "one", "one", "other", "other", "other", "other", "other", "other", "other",
                "other", "other",
            ],
        );
        assert_plural_group(
            &["ru", "uk"],
            [
                "many", "one", "few", "many", "one", "few", "many", "many", "one", "few", "many",
            ],
        );
        assert_plural_group(
            &["hr"],
            [
                "other", "one", "few", "other", "one", "few", "other", "other", "one", "few",
                "other",
            ],
        );
        assert_plural_group(
            &["pl"],
            [
                "many", "one", "few", "many", "many", "few", "many", "many", "many", "few", "many",
            ],
        );
        assert_plural_group(
            &["cs", "sk"],
            [
                "other", "one", "few", "other", "other", "other", "other", "other", "other",
                "other", "other",
            ],
        );
        assert_plural_group(
            &["ro"],
            [
                "few", "one", "few", "few", "other", "other", "other", "other", "few", "few", "few",
            ],
        );
        assert_plural_group(
            &["he"],
            [
                "other", "one", "two", "other", "other", "other", "other", "other", "other",
                "other", "other",
            ],
        );
        assert_plural_group(
            &["sl"],
            [
                "other", "one", "two", "other", "other", "other", "other", "other", "one", "two",
                "other",
            ],
        );
        assert_plural_group(
            &["ar"],
            [
                "zero", "one", "two", "few", "many", "many", "many", "other", "other", "other",
                "few",
            ],
        );

        // `many` in fr/es/it/pt is the exact-million rule.
        for locale in ["fr", "es", "it", "pt"] {
            assert_eq!(plural_category(locale, 1_000_000), "many", "{locale}");
        }
        assert_eq!(plural_category("en", 1_000_000), "other");
        assert_eq!(plural_category("ru", 1_000_000), "many");
        // Region/script subtags do not change the language rule.
        assert_eq!(plural_category("ru-RU", 21), "one");
        assert_eq!(plural_category("ar-EG", 0), "zero");
        assert_eq!(plural_category("pt-BR", 0), "one");
        assert_eq!(plural_category("fa-IR", 0), "one");
    }

    /// CLDR 50 boundary values for the locales corrected against the
    /// chart: hr and he have no `many`, tr has `one` for 1, vi has `one`
    /// for 0 and 1.
    #[test]
    fn plural_category_cldr_boundaries() {
        let samples = [0, 1, 2, 3, 5, 10, 11, 21, 100, 101, 111];
        let cases: [(&str, [&str; 11]); 4] = [
            (
                "hr",
                [
                    "other", "one", "few", "few", "other", "other", "other", "one", "other", "one",
                    "other",
                ],
            ),
            (
                "he",
                [
                    "other", "one", "two", "other", "other", "other", "other", "other", "other",
                    "other", "other",
                ],
            ),
            (
                "tr",
                [
                    "other", "one", "other", "other", "other", "other", "other", "other", "other",
                    "other", "other",
                ],
            ),
            (
                "vi",
                [
                    "one", "one", "other", "other", "other", "other", "other", "other", "other",
                    "other", "other",
                ],
            ),
        ];
        for (locale, expected) in cases {
            for (n, want) in samples.iter().zip(expected) {
                assert_eq!(plural_category(locale, *n), want, "{locale} n={n}");
            }
        }
    }

    #[test]
    fn plural_category_defaults_to_other() {
        for locale in ["xx", "xx-XX", "", "C", "POSIX"] {
            for n in [0, 1, 2, 5, 21] {
                assert_eq!(plural_category(locale, n), "other", "{locale} n={n}");
            }
        }
    }

    #[test]
    fn required_plural_suffixes_follow_cldr_rules() {
        assert_eq!(
            required_plural_suffixes("ar"),
            ["zero", "one", "two", "few", "many", "other"]
        );
        assert_eq!(required_plural_suffixes("ru"), ["one", "few", "many"]);
        assert_eq!(required_plural_suffixes("pl"), ["one", "few", "many"]);
        assert_eq!(required_plural_suffixes("cs"), ["one", "few", "other"]);
        assert_eq!(
            required_plural_suffixes("sl"),
            ["one", "two", "few", "other"]
        );
        assert_eq!(required_plural_suffixes("he"), ["one", "two", "other"]);
        assert_eq!(required_plural_suffixes("hr"), ["one", "few", "other"]);
        assert_eq!(required_plural_suffixes("tr"), ["one", "other"]);
        assert_eq!(required_plural_suffixes("vi"), ["one", "other"]);
        assert_eq!(required_plural_suffixes("fr"), ["one", "many", "other"]);
        assert_eq!(required_plural_suffixes("en"), ["one", "other"]);
        assert_eq!(required_plural_suffixes("zh-Hant"), ["other"]);
        assert_eq!(required_plural_suffixes("xx"), ["other"]);
    }

    #[test]
    fn format_checked_substitutes_sequentially() {
        assert_eq!(
            format_checked("{} and {}!", &[&"a", &42]).unwrap(),
            "a and 42!"
        );
        assert_eq!(format_checked("plain", &[]).unwrap(), "plain");
        // {} inside an argument is not re-substituted.
        assert_eq!(
            format_checked("Enter “{}”.", &[&"{}"]).unwrap(),
            "Enter “{}”."
        );
        // Extra args are ignored, matching format_template.
        assert_eq!(format_checked("{}", &[&"x", &"y"]).unwrap(), "x");
        assert_eq!(
            format_checked("Привет, {}!", &[&"Аня"]).unwrap(),
            "Привет, Аня!"
        );
    }

    #[test]
    fn format_checked_reports_malformed_templates() {
        assert_eq!(
            format_checked("Hello {name}", &[&"Ada"]),
            Err(FormatError::UnknownPlaceholder {
                position: 6,
                name: "name".to_string()
            })
        );
        assert_eq!(
            format_checked("a {", &[]),
            Err(FormatError::UnclosedBrace { position: 2 })
        );
        assert_eq!(
            format_checked("a }", &[]),
            Err(FormatError::UnmatchedBrace { position: 2 })
        );
        assert_eq!(
            format_checked("{} {}", &[&"x"]),
            Err(FormatError::MissingArgument {
                position: 3,
                found: 1
            })
        );
        // Extra braces are rejected, not silently consumed.
        assert!(matches!(
            format_checked("{{}}", &[]),
            Err(FormatError::UnknownPlaceholder { position: 0, .. })
        ));
    }

    #[test]
    fn format_error_messages_are_descriptive() {
        let err = format_checked("Hi {user}", &[]).unwrap_err();
        let message = err.to_string();
        assert!(message.contains("user"), "{message}");
        assert!(message.contains("placeholder"), "{message}");
        let err = format_checked("{}", &[]).unwrap_err();
        assert!(err.to_string().contains("missing argument"), "{err}");
    }

    #[test]
    fn catalog_t_checked_keeps_missing_key_contract() {
        let empty = Catalog::empty("en");
        // A missing key is not a format error: the key itself, as in t().
        assert_eq!(empty.t_checked("some.key", &[]), Ok("some.key".to_string()));
        let entries = BTreeMap::from([
            ("greeting".to_string(), "Hi {} from {place}".to_string()),
            ("pair".to_string(), "{} of {}".to_string()),
        ]);
        let catalog = Catalog {
            app: "app".to_string(),
            locale: "en".to_string(),
            entries,
        };
        assert_eq!(
            catalog.t_checked("greeting", &[&"Ada"]),
            Err(FormatError::UnknownPlaceholder {
                position: 11,
                name: "place".to_string()
            })
        );
        assert_eq!(
            catalog.t_checked("pair", &[&1]),
            Err(FormatError::MissingArgument {
                position: 6,
                found: 1
            })
        );
    }

    #[test]
    fn is_rtl_by_language_and_script() {
        for locale in [
            "ar", "ar-EG", "he", "he-IL", "fa", "fa-IR", "ur", "ur-PK", "ps", "sd", "ug", "yi",
            "dv", "ckb",
        ] {
            assert!(is_rtl(locale), "{locale}");
        }
        for locale in [
            "en", "en-US", "ru-RU", "de", "zh-Hant", "ja", "tr", "", "C", "POSIX",
        ] {
            assert!(!is_rtl(locale), "{locale}");
        }
        // An explicit RTL script wins over a Latin-default language.
        assert!(is_rtl("az-Arab"));
        assert!(is_rtl("ku-Arab"));
        assert!(!is_rtl("az-Latn"));
    }

    #[test]
    fn bidi_isolate_wraps_fsi_pdi() {
        assert_eq!(bidi_isolate("WiFi-42"), "\u{2068}WiFi-42\u{2069}");
        let isolated = bidi_isolate("مقهى (Home) 5G");
        assert!(isolated.starts_with('\u{2068}'));
        assert!(isolated.ends_with('\u{2069}'));
        assert_eq!(isolated.matches('\u{2068}').count(), 1);
        assert_eq!(isolated.matches('\u{2069}').count(), 1);
        assert!(isolated.contains("مقهى (Home) 5G"));
        // Balanced pair even for an empty value.
        assert_eq!(bidi_isolate(""), "\u{2068}\u{2069}");
    }
}
