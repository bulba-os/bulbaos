//! Bulba Launcher: a compact, Spotlight-like launcher in GTK4 + libadwaita.
//!
//! One process per invocation (rofi model): the window presents, and the
//! process exits when the window closes on Escape or loses focus.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{self, Command},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use gtk::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;

const APP_ID: &str = "org.bulbaos.Launcher";
const FALLBACK_ICON: &str = "application-x-executable-symbolic";
const CALC_ICON: &str = "accessories-calculator-symbolic";
const USAGE_LIMIT: usize = 20;
const VISIBLE_ROWS: i32 = 8;
const ROW_HEIGHT: i32 = 36;
/// How long a destructive action waits for the second Enter.
const CONFIRM_TIMEOUT_SECS: u32 = 3;
/// Recent files kept for query matching, and how many rows show at once.
const RECENT_FILE_LIMIT: usize = 12;
const RECENT_FILE_ROWS: usize = 3;
const ACCENT_FALLBACK: &str = "ffa62b";

const LAUNCHER_CSS: &str = r#"
window.launcher-window {
    background-color: transparent;
}

.launcher-card {
    background-color: @window_bg_color;
    border-radius: 14px;
    border: 1px solid @borders;
    box-shadow: 0 10px 28px alpha(black, 0.35);
    padding: 12px;
}

.launcher-search-box {
    background-color: alpha(@window_fg_color, 0.06);
    border-radius: 10px;
    padding: 2px 10px;
}

.launcher-search-box image {
    color: alpha(@window_fg_color, 0.55);
}

entry.launcher-search {
    background: transparent;
    box-shadow: none;
    border: none;
    padding: 6px 0;
}

entry.launcher-search > image {
    opacity: 0;
}

.launcher-list {
    background: transparent;
}

.launcher-list > row {
    background: transparent;
    border-radius: 10px;
    padding: 2px 8px;
}

.launcher-list > row.launcher-row {
    min-height: 26px;
}

.launcher-list > row.launcher-row:selected {
    background-color: @accent_bg_color;
}

.launcher-list > row.launcher-row:selected label {
    color: @accent_fg_color;
}

.launcher-list > row.launcher-row:selected .launcher-kind {
    color: alpha(@accent_fg_color, 0.8);
}

.launcher-header {
    padding: 0 8px;
}

.launcher-section-header {
    font-size: 0.75em;
    font-weight: bold;
    color: alpha(@window_fg_color, 0.55);
    margin-top: 6px;
}

.launcher-kind {
    font-size: 0.8em;
}

.launcher-footer {
    font-size: 0.8em;
}
"#;

#[derive(Clone, Debug, PartialEq, Eq)]
struct DesktopEntry {
    /// Resolved desktop file path: the one the XDG precedence picked, used
    /// for Gio lookups and the %k field code.
    path: Option<PathBuf>,
    /// Desktop file id (file name), the frecency key.
    id: String,
    name: String,
    generic_name: Option<String>,
    keywords: Vec<String>,
    categories: Vec<String>,
    exec: String,
    icon: Option<String>,
    terminal: bool,
}

/// Parse the [Desktop Entry] group of a .desktop file. Returns None for
/// NoDisplay entries and for anything that is not an application (or has no
/// Name/Exec).
fn parse_desktop(text: &str) -> Option<DesktopEntry> {
    let mut in_entry = false;
    let mut name = None;
    let mut generic_name = None;
    let mut keywords = Vec::new();
    let mut categories = Vec::new();
    let mut exec = None;
    let mut icon = None;
    let mut terminal = false;
    let mut no_display = false;
    let mut app_type = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(value) = line.strip_prefix("Name=") {
            name.get_or_insert_with(|| value.to_string());
        } else if let Some(value) = line.strip_prefix("GenericName=") {
            if !value.is_empty() {
                generic_name.get_or_insert_with(|| value.to_string());
            }
        } else if let Some(value) = line.strip_prefix("Keywords=") {
            keywords = split_semicolon_list(value);
        } else if let Some(value) = line.strip_prefix("Categories=") {
            categories = split_semicolon_list(value);
        } else if let Some(value) = line.strip_prefix("Exec=") {
            exec.get_or_insert_with(|| value.to_string());
        } else if let Some(value) = line.strip_prefix("Icon=") {
            if !value.is_empty() {
                icon.get_or_insert_with(|| value.to_string());
            }
        } else if let Some(value) = line.strip_prefix("Type=") {
            app_type = Some(value.to_string());
        } else if let Some(value) = line.strip_prefix("NoDisplay=") {
            no_display = value.trim() == "true";
        } else if let Some(value) = line.strip_prefix("Terminal=") {
            terminal = value.trim() == "true";
        }
    }

    if no_display
        || app_type
            .as_deref()
            .is_some_and(|kind| kind != "Application")
    {
        return None;
    }

    Some(DesktopEntry {
        path: None,
        id: String::new(),
        name: name?,
        generic_name,
        keywords,
        categories,
        exec: exec?,
        icon,
        terminal,
    })
}

fn split_semicolon_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match env::var_os("XDG_DATA_HOME").filter(|home| !home.is_empty()) {
        Some(home) => dirs.push(PathBuf::from(home).join("applications")),
        None => {
            if let Some(home) = env::var_os("HOME") {
                dirs.push(PathBuf::from(home).join(".local/share/applications"));
            }
        }
    }
    let data_dirs =
        env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(
        env::split_paths(&data_dirs)
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(|dir| dir.join("applications")),
    );
    dirs
}

fn load_entries() -> Vec<DesktopEntry> {
    load_entries_from(&application_dirs())
}

fn load_entries_from(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        let Ok(read_dir) = fs::read_dir(dir) else {
            continue;
        };
        for file in read_dir.flatten() {
            let path = file.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            // Mark the id seen before parsing: a NoDisplay or non-Application
            // file in a higher-priority directory masks the same id lower down.
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(mut entry) = parse_desktop(&text) {
                entry.path = Some(path);
                entry.id = id;
                entries.push(entry);
            }
        }
    }
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// One launch record: how many times and when it was last opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Usage {
    count: u32,
    last_used: u64,
}

/// Frecency store for desktop ids, persisted as TSV:
/// `id<TAB>count<TAB>unix_secs`, one line per id, at most 20 kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UsageStore {
    entries: HashMap<String, Usage>,
}

impl UsageStore {
    fn parse(text: &str) -> Self {
        let mut entries = HashMap::new();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let (Some(id), Some(count), Some(last_used)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if id.is_empty() || fields.next().is_some() {
                continue;
            }
            let (Ok(count), Ok(last_used)) = (count.parse::<u32>(), last_used.parse::<u64>())
            else {
                continue;
            };
            entries
                .entry(id.to_string())
                .and_modify(|usage: &mut Usage| {
                    usage.count = usage.count.max(count);
                    usage.last_used = usage.last_used.max(last_used);
                })
                .or_insert(Usage { count, last_used });
        }
        Self { entries }
    }

    /// Serialize the top 20 records, newest/frequent first. The trim keeps
    /// the file small and the ranking cheap.
    fn serialize(&self, _now: u64) -> String {
        let mut records: Vec<(&String, &Usage)> = self.entries.iter().collect();
        records.sort_by(|(left_id, left), (right_id, right)| {
            right
                .count
                .cmp(&left.count)
                .then_with(|| right.last_used.cmp(&left.last_used))
                .then_with(|| left_id.cmp(right_id))
        });
        records.truncate(USAGE_LIMIT);
        let mut text = String::new();
        for (id, usage) in records {
            text.push_str(&format!("{id}\t{}\t{}\n", usage.count, usage.last_used));
        }
        text
    }

    fn record(&mut self, id: &str, now: u64) {
        let usage = self.entries.entry(id.to_string()).or_default();
        usage.count = usage.count.saturating_add(1);
        usage.last_used = now;
    }

    fn frecency(&self, id: &str, now: u64) -> i64 {
        self.entries
            .get(id)
            .map(|usage| frecency_boost(usage.count, usage.last_used, now))
            .unwrap_or(0)
    }

    fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Atomic write: the full file goes to a per-process unique sibling tmp
    /// path, then renames over the real one so a crash never leaves a
    /// half-written store and concurrent launchers never share a tmp file.
    fn save(&self, path: &Path, now: u64) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = usage_tmp_path(path);
        // O_EXCL is best effort: a stale tmp from a crashed process that had
        // our pid falls back to a truncating create.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .or_else(|_| fs::File::create(&tmp))?;
        if let Err(error) = file.write_all(self.serialize(now).as_bytes()) {
            drop(file);
            let _ = fs::remove_file(&tmp);
            return Err(error);
        }
        drop(file);
        if let Err(error) = fs::rename(&tmp, path) {
            eprintln!("bulba-launcher: failed to save usage: {error}");
            let _ = fs::remove_file(&tmp);
            return Err(error);
        }
        Ok(())
    }
}

/// Unique sibling tmp path per save: two launcher processes saving at once
/// must never write through the same tmp file.
fn usage_tmp_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(format!(".tmp.{}.{counter}", process::id()));
    PathBuf::from(tmp)
}

fn usage_path() -> Option<PathBuf> {
    if let Some(config) = env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(config).join("bulba").join("launcher-usage"));
    }
    env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("bulba")
            .join("launcher-usage")
    })
}

/// Frecency boost: logarithmic on the launch count plus an exponential
/// recency decay with a 14-day half-life-ish curve. Capped below one match
/// tier so a very frequent app cannot outrank a much better fuzzy match.
fn frecency_boost(count: u32, last_used: u64, now: u64) -> i64 {
    let count_part = 120.0 * ((count.min(1000) as f64) + 1.0).ln();
    let age_days = now.saturating_sub(last_used) as f64 / 86_400.0;
    let recency_part = 100.0 * (-age_days / 14.0).exp();
    (count_part + recency_part) as i64
}

/// Match quality, lower is better. `tier` is the fuzzy class, `field` says
/// which desktop field matched (name first), `penalty` breaks ties inside a
/// tier by skipped characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Score {
    tier: u8,
    field: u8,
    penalty: usize,
}

const TIER_EXACT: u8 = 0;
const TIER_PREFIX: u8 = 1;
const TIER_WORD: u8 = 2;
const TIER_SUBSEQUENCE: u8 = 3;

fn match_field(query: &str, field: &str) -> Option<Score> {
    if query.is_empty() {
        return Some(Score {
            tier: TIER_EXACT,
            field: 0,
            penalty: 0,
        });
    }
    let query = query.to_lowercase();
    let field = field.to_lowercase();
    let query_chars = query.chars().count();
    let field_chars = field.chars().count();
    let tier = if field == query {
        TIER_EXACT
    } else if field.starts_with(&query) {
        TIER_PREFIX
    } else if let Some(index) = word_prefix_index(&field, &query) {
        return Some(Score {
            tier: TIER_WORD,
            field: 0,
            penalty: index + field_chars.saturating_sub(query_chars),
        });
    } else {
        TIER_SUBSEQUENCE
    };
    let penalty = match tier {
        TIER_EXACT => 0,
        TIER_PREFIX => field_chars.saturating_sub(query_chars),
        _ => subsequence_penalty(&field, &query)?,
    };
    Some(Score {
        tier,
        field: 0,
        penalty,
    })
}

fn word_prefix_index(field: &str, query: &str) -> Option<usize> {
    let mut boundary = true;
    for (index, character) in field.char_indices() {
        if boundary && field[index..].starts_with(query) {
            return Some(index);
        }
        boundary = !character.is_alphanumeric();
    }
    None
}

fn subsequence_penalty(field: &str, query: &str) -> Option<usize> {
    let field_chars: Vec<char> = field.chars().collect();
    let mut position = 0;
    let mut gaps = 0;
    for wanted in query.chars() {
        let found = field_chars[position..].iter().position(|c| *c == wanted)?;
        gaps += found;
        position += found + 1;
    }
    Some(gaps + field_chars.len().saturating_sub(query.chars().count()))
}

/// Byte ranges of `name` matched by `query`, for result-row emphasis.
/// Case-insensitive: a prefix or word-prefix match marks that whole run,
/// otherwise a greedy subsequence marks each matched character (adjacent
/// hits merge into one span). Empty when nothing matches.
fn highlight_spans(name: &str, query: &str) -> Vec<(usize, usize)> {
    let query = query.trim();
    if query.is_empty() || name.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = name
        .char_indices()
        .map(|(index, character)| {
            (
                index,
                character.to_lowercase().next().unwrap_or(character),
            )
        })
        .collect();
    let wanted: Vec<char> = query
        .chars()
        .map(|character| character.to_lowercase().next().unwrap_or(character))
        .collect();
    // End byte offset of a run starting at char position `start`.
    let matches_at = |start: usize| -> Option<usize> {
        let mut position = start;
        for wanted_char in &wanted {
            let (_, character) = chars.get(position)?;
            if character != wanted_char {
                return None;
            }
            position += 1;
        }
        chars
            .get(position - 1)
            .map(|(index, character)| index + character.len_utf8())
    };
    if let Some(end) = matches_at(0) {
        return vec![(0, end)];
    }
    for position in 1..chars.len() {
        if chars[position - 1].1.is_alphanumeric() {
            continue;
        }
        if let Some(end) = matches_at(position) {
            return vec![(chars[position].0, end)];
        }
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut position = 0;
    for wanted_char in wanted {
        let Some(found) = chars[position..]
            .iter()
            .position(|(_, character)| *character == wanted_char)
        else {
            return Vec::new();
        };
        let index = position + found;
        let (start, character) = chars[index];
        match spans.last_mut() {
            Some((_, end)) if *end == start => *end = start + character.len_utf8(),
            _ => spans.push((start, start + character.len_utf8())),
        }
        position = index + 1;
    }
    spans
}

fn markup_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// Pango markup for a result title: matched spans bold, everything escaped so
/// an app or file name can never inject markup.
fn highlight_markup(name: &str, query: &str) -> String {
    let spans = highlight_spans(name, query);
    if spans.is_empty() {
        return markup_escape(name);
    }
    let mut markup = String::new();
    let mut cursor = 0;
    for (start, end) in spans {
        if start > cursor {
            markup.push_str(&markup_escape(&name[cursor..start]));
        }
        markup.push_str("<b>");
        markup.push_str(&markup_escape(&name[start..end]));
        markup.push_str("</b>");
        cursor = end;
    }
    markup.push_str(&markup_escape(&name[cursor..]));
    markup
}

fn exec_basename(exec: &str) -> Option<String> {
    let program = split_exec(exec).into_iter().next()?;
    Path::new(&program)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// Best match across the searchable desktop fields. The name is field 0,
/// GenericName 1, Keywords/Categories/Exec basename 2. Metadata fields only
/// accept exact, prefix and word-prefix hits: a loose subsequence over a
/// keyword list would match almost everything.
fn match_entry(query: &str, entry: &DesktopEntry) -> Option<Score> {
    let mut best = match_field(query, &entry.name);
    let mut consider = |score: Option<Score>, field: u8| {
        if let Some(mut score) = score {
            if score.tier >= TIER_SUBSEQUENCE {
                return;
            }
            score.field = field;
            if best.is_none_or(|current| score < current) {
                best = Some(score);
            }
        }
    };
    consider(
        match_field(query, entry.generic_name.as_deref().unwrap_or("")),
        1,
    );
    for keyword in &entry.keywords {
        consider(match_field(query, keyword), 2);
    }
    for category in &entry.categories {
        consider(match_field(query, category), 2);
    }
    if let Some(basename) = exec_basename(&entry.exec) {
        consider(match_field(query, &basename), 2);
    }
    best
}

#[cfg(test)]
fn filter_entries(entries: &[DesktopEntry], query: &str) -> Vec<DesktopEntry> {
    let mut scored: Vec<(Score, &DesktopEntry)> = entries
        .iter()
        .filter_map(|entry| match_entry(query, entry).map(|score| (score, entry)))
        .collect();
    scored.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.name.to_lowercase().cmp(&right.1.name.to_lowercase()))
    });
    scored.into_iter().map(|(_, entry)| entry.clone()).collect()
}

fn base_points(score: Score) -> i64 {
    let tier = match score.tier {
        TIER_EXACT => 10_000,
        TIER_PREFIX => 8_000,
        TIER_WORD => 6_000,
        _ => 4_000,
    };
    tier - (score.penalty.min(1_500) as i64) - (score.field as i64 * 100)
}

fn ranked_entries<'a>(
    entries: &'a [DesktopEntry],
    query: &str,
    usage: &UsageStore,
    now: u64,
) -> Vec<&'a DesktopEntry> {
    let mut scored: Vec<(i64, &'a DesktopEntry)> = entries
        .iter()
        .filter_map(|entry| {
            let score = match_entry(query, entry)?;
            Some((base_points(score) + usage.frecency(&entry.id, now), entry))
        })
        .collect();
    scored.sort_by(|(left_score, left), (right_score, right)| {
        right_score
            .cmp(left_score)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    scored.into_iter().map(|(_, entry)| entry).collect()
}

fn recent_entries<'a>(
    entries: &'a [DesktopEntry],
    usage: &UsageStore,
    now: u64,
    limit: usize,
) -> Vec<&'a DesktopEntry> {
    let mut scored: Vec<(i64, &'a DesktopEntry)> = entries
        .iter()
        .filter_map(|entry| {
            usage
                .entries
                .get(&entry.id)
                .map(|record| (frecency_boost(record.count, record.last_used, now), entry))
        })
        .collect();
    scored.sort_by(|(left_score, left), (right_score, right)| {
        right_score
            .cmp(left_score)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, entry)| entry)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CalcError {
    Empty,
    Invalid,
    Unbalanced,
    DivisionByZero,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Number(f64),
    Operator(char),
    LeftParen,
    RightParen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Neg,
}

impl Op {
    /// (precedence, right-associative)
    fn precedence(self) -> (u8, bool) {
        match self {
            Op::Neg => (5, true),
            Op::Pow => (4, true),
            Op::Mul | Op::Div | Op::Rem => (3, false),
            Op::Add | Op::Sub => (2, false),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StackOp {
    LeftParen,
    Operator(Op),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Rpn {
    Number(f64),
    Operator(Op),
}

fn tokenize(expression: &str) -> Result<Vec<Token>, CalcError> {
    let mut tokens = Vec::new();
    let mut chars = expression.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            ' ' | '\t' => {}
            '(' => tokens.push(Token::LeftParen),
            ')' => tokens.push(Token::RightParen),
            '+' | '-' | '*' | '/' | '%' | '^' => tokens.push(Token::Operator(character)),
            character if character.is_ascii_digit() || character == '.' => {
                let mut number = String::new();
                number.push(character);
                let mut dot = character == '.';
                while let Some(next) = chars.peek().copied() {
                    if next.is_ascii_digit() {
                        number.push(next);
                        chars.next();
                    } else if next == '.' && !dot {
                        dot = true;
                        number.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if number == "." {
                    return Err(CalcError::Invalid);
                }
                let value = number.parse::<f64>().map_err(|_| CalcError::Invalid)?;
                tokens.push(Token::Number(value));
            }
            _ => return Err(CalcError::Invalid),
        }
    }
    Ok(tokens)
}

/// Shunting-yard evaluator: + - * / % ^, parentheses and unary minus.
/// Unary minus binds tighter than `^`, so `-2^2` is `(-2)^2 = 4`.
fn eval_expression(expression: &str) -> Result<f64, CalcError> {
    let tokens = tokenize(expression)?;
    if tokens.is_empty() {
        return Err(CalcError::Empty);
    }

    let mut output: Vec<Rpn> = Vec::new();
    let mut stack: Vec<StackOp> = Vec::new();
    let mut expect_operand = true;

    for token in tokens {
        match token {
            Token::Number(value) => {
                output.push(Rpn::Number(value));
                expect_operand = false;
            }
            Token::LeftParen => {
                stack.push(StackOp::LeftParen);
                expect_operand = true;
            }
            Token::RightParen => {
                loop {
                    match stack.pop() {
                        Some(StackOp::LeftParen) => break,
                        Some(StackOp::Operator(op)) => output.push(Rpn::Operator(op)),
                        None => return Err(CalcError::Unbalanced),
                    }
                }
                while matches!(stack.last(), Some(StackOp::Operator(Op::Neg))) {
                    stack.pop();
                    output.push(Rpn::Operator(Op::Neg));
                }
                expect_operand = false;
            }
            Token::Operator(character) => {
                if expect_operand {
                    match character {
                        '-' => {
                            stack.push(StackOp::Operator(Op::Neg));
                            continue;
                        }
                        '+' => continue,
                        _ => return Err(CalcError::Invalid),
                    }
                }
                let op = match character {
                    '+' => Op::Add,
                    '-' => Op::Sub,
                    '*' => Op::Mul,
                    '/' => Op::Div,
                    '%' => Op::Rem,
                    '^' => Op::Pow,
                    _ => return Err(CalcError::Invalid),
                };
                let (precedence, right_associative) = op.precedence();
                while let Some(StackOp::Operator(top)) = stack.last().copied() {
                    let (top_precedence, _) = top.precedence();
                    if top_precedence > precedence
                        || (top_precedence == precedence && !right_associative)
                    {
                        stack.pop();
                        output.push(Rpn::Operator(top));
                    } else {
                        break;
                    }
                }
                stack.push(StackOp::Operator(op));
                expect_operand = true;
            }
        }
    }

    while let Some(top) = stack.pop() {
        match top {
            StackOp::LeftParen => return Err(CalcError::Unbalanced),
            StackOp::Operator(op) => output.push(Rpn::Operator(op)),
        }
    }

    evaluate_rpn(&output)
}

fn evaluate_rpn(tokens: &[Rpn]) -> Result<f64, CalcError> {
    let mut stack: Vec<f64> = Vec::new();
    for token in tokens {
        match token {
            Rpn::Number(value) => stack.push(*value),
            Rpn::Operator(Op::Neg) => {
                let value = stack.pop().ok_or(CalcError::Invalid)?;
                stack.push(-value);
            }
            Rpn::Operator(operator) => {
                let right = stack.pop().ok_or(CalcError::Invalid)?;
                let left = stack.pop().ok_or(CalcError::Invalid)?;
                let value = match operator {
                    Op::Add => left + right,
                    Op::Sub => left - right,
                    Op::Mul => left * right,
                    Op::Div => {
                        if right == 0.0 {
                            return Err(CalcError::DivisionByZero);
                        }
                        left / right
                    }
                    Op::Rem => {
                        if right == 0.0 {
                            return Err(CalcError::DivisionByZero);
                        }
                        left % right
                    }
                    Op::Pow => left.powf(right),
                    Op::Neg => unreachable!(),
                };
                stack.push(value);
            }
        }
    }
    match stack.as_slice() {
        [value] if value.is_finite() => Ok(*value),
        _ => Err(CalcError::Invalid),
    }
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        return format!("{}", value as i64);
    }
    let rounded = (value * 1.0e10).round() / 1.0e10;
    let text = format!("{rounded}");
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

/// A query is arithmetic when it is only digits, operators, parentheses,
/// dots and spaces, and contains at least one digit. A leading `=` is
/// accepted as the explicit "calculate this" prefix.
fn calculator_expression(query: &str) -> Option<&str> {
    let expression = query.strip_prefix('=').unwrap_or(query).trim();
    if expression.is_empty()
        || !expression.chars().any(|c| c.is_ascii_digit())
        || !expression
            .chars()
            .all(|c| c.is_ascii_digit() || "+-*/%^(). ".contains(c))
    {
        return None;
    }
    Some(expression)
}

fn normalize_url(query: &str) -> Option<String> {
    let query = query.trim();
    if query.starts_with("http://") || query.starts_with("https://") {
        let rest = query
            .strip_prefix("http://")
            .or_else(|| query.strip_prefix("https://"))?;
        return (!rest.is_empty()).then(|| query.to_string());
    }
    if let Some(rest) = query.strip_prefix("www.") {
        return (!rest.is_empty()).then(|| format!("https://{query}"));
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum QueryMode {
    Apps,
    Terminal(String),
    Open(String),
}

fn classify_query(query: &str) -> QueryMode {
    let query = query.trim();
    if let Some(command) = query.strip_prefix('>') {
        return QueryMode::Terminal(command.trim().to_string());
    }
    if let Some(url) = normalize_url(query) {
        return QueryMode::Open(url);
    }
    QueryMode::Apps
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Recent,
    RecentFiles,
    Apps,
    Actions,
    Calculator,
    Command,
    Open,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Recent => "Recently used",
            Section::RecentFiles => "Recent",
            Section::Apps => "Apps",
            Section::Actions => "Actions",
            Section::Calculator => "Calculator",
            Section::Command => "Command",
            Section::Open => "Open",
        }
    }
}

/// System actions offered in the Actions section. Restart and Shut Down are
/// destructive and need a second Enter within `CONFIRM_TIMEOUT_SECS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActionKind {
    Lock,
    Suspend,
    Restart,
    Shutdown,
}

impl ActionKind {
    const ALL: [ActionKind; 4] = [
        ActionKind::Lock,
        ActionKind::Suspend,
        ActionKind::Restart,
        ActionKind::Shutdown,
    ];

    fn title(self) -> &'static str {
        match self {
            ActionKind::Lock => "Lock",
            ActionKind::Suspend => "Suspend",
            ActionKind::Restart => "Restart",
            ActionKind::Shutdown => "Shut Down",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            ActionKind::Lock => "system-lock-screen-symbolic",
            ActionKind::Suspend => "system-suspend-symbolic",
            ActionKind::Restart => "system-reboot-symbolic",
            ActionKind::Shutdown => "system-shutdown-symbolic",
        }
    }

    fn command(self) -> (&'static str, &'static [&'static str]) {
        match self {
            ActionKind::Lock => ("loginctl", &["lock-session"]),
            ActionKind::Suspend => ("systemctl", &["suspend"]),
            ActionKind::Restart => ("systemctl", &["reboot"]),
            ActionKind::Shutdown => ("systemctl", &["poweroff"]),
        }
    }

    fn destructive(self) -> bool {
        matches!(self, ActionKind::Restart | ActionKind::Shutdown)
    }

    /// Footer wording for an exec failure.
    fn error_label(self) -> &'static str {
        match self {
            ActionKind::Lock => "lock the session",
            ActionKind::Suspend => "suspend",
            ActionKind::Restart => "restart",
            ActionKind::Shutdown => "shut down",
        }
    }

    fn confirm_label(self) -> &'static str {
        match self {
            ActionKind::Restart => "Press Enter again to restart",
            ActionKind::Shutdown => "Press Enter again to shut down",
            _ => "",
        }
    }
}

/// Words that reveal the Actions section as the user types. `logout` has no
/// row of its own; typing it shows the power actions.
const ACTION_TRIGGERS: &[&str] = &[
    "lock", "suspend", "sleep", "power", "shutdown", "restart", "logout",
];

/// Actions show for an empty query, or once the query is at least two chars
/// and lines up with a trigger word (so "l" stays a plain app search).
fn actions_visible(query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let query = query.to_lowercase();
    query.chars().count() >= 2
        && ACTION_TRIGGERS
            .iter()
            .any(|word| word.starts_with(&query) || query.starts_with(word))
}

fn action_item(kind: ActionKind) -> Item {
    Item {
        section: Section::Actions,
        title: kind.title().to_string(),
        kind: "Action",
        icon: Some(kind.icon().to_string()),
        completion: kind.title().to_lowercase(),
        action: Action::RunAction(kind),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Launch(DesktopEntry),
    OpenFile(PathBuf),
    RunAction(ActionKind),
    CopyResult(String),
    OpenUrl(String),
    Terminal(String),
    ClearSearch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    section: Section,
    title: String,
    kind: &'static str,
    icon: Option<String>,
    completion: String,
    action: Action,
}

fn app_item(entry: &DesktopEntry, section: Section) -> Item {
    Item {
        section,
        title: entry.name.clone(),
        kind: "App",
        icon: entry.icon.clone(),
        completion: entry.name.clone(),
        action: Action::Launch(entry.clone()),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn file_item(path: &Path, section: Section) -> Item {
    let name = file_name(path);
    Item {
        section,
        title: name.clone(),
        kind: "File",
        icon: Some("text-x-generic-symbolic".to_string()),
        completion: name,
        action: Action::OpenFile(path.to_path_buf()),
    }
}

fn clear_search_item() -> Item {
    Item {
        section: Section::Actions,
        title: "Clear search".to_string(),
        kind: "Action",
        icon: Some("edit-clear-symbolic".to_string()),
        completion: String::new(),
        action: Action::ClearSearch,
    }
}

/// Assemble the visible rows for a query: calculator first, URL, terminal
/// command, then app matches. Empty query shows recents then all apps.
#[cfg(test)]
fn build_items(query: &str, entries: &[DesktopEntry], usage: &UsageStore, now: u64) -> Vec<Item> {
    build_items_with_files(query, entries, usage, now, &[])
}

fn build_items_with_files(
    query: &str,
    entries: &[DesktopEntry],
    usage: &UsageStore,
    now: u64,
    recent_files: &[PathBuf],
) -> Vec<Item> {
    let mut items = Vec::new();
    let trimmed = query.trim();

    // Nothing installed and nothing recent: the ui draws the empty-state hint
    // instead, so keep the clear-search fallback as the only item.
    if trimmed.is_empty() && entries.is_empty() && recent_files.is_empty() {
        return vec![clear_search_item()];
    }

    match classify_query(query) {
        QueryMode::Terminal(command) => {
            if command.is_empty() {
                return Vec::new();
            }
            items.push(Item {
                section: Section::Command,
                title: format!("Run in terminal: {command}"),
                kind: "Command",
                icon: Some("utilities-terminal-symbolic".to_string()),
                completion: command.clone(),
                action: Action::Terminal(command),
            });
            return items;
        }
        QueryMode::Open(url) => items.push(Item {
            section: Section::Open,
            title: format!("Open {url}"),
            kind: "URL",
            icon: Some("web-browser-symbolic".to_string()),
            completion: url.clone(),
            action: Action::OpenUrl(url),
        }),
        QueryMode::Apps => {}
    }

    if let Some(expression) = calculator_expression(query) {
        if let Ok(value) = eval_expression(expression) {
            let result = format_number(value);
            items.insert(
                0,
                Item {
                    section: Section::Calculator,
                    title: format!("= {result}"),
                    kind: "Calculator",
                    icon: Some(CALC_ICON.to_string()),
                    completion: result.clone(),
                    action: Action::CopyResult(result),
                },
            );
        }
    }

    let actions: Vec<Item> = if actions_visible(trimmed) {
        ActionKind::ALL.into_iter().map(action_item).collect()
    } else {
        Vec::new()
    };

    if trimmed.is_empty() {
        let recent = recent_entries(entries, usage, now, 3);
        let recent_ids: HashSet<&str> = recent.iter().map(|entry| entry.id.as_str()).collect();
        for entry in &recent {
            items.push(app_item(entry, Section::Recent));
        }
        for path in recent_files.iter().take(RECENT_FILE_ROWS) {
            items.push(file_item(path, Section::RecentFiles));
        }
        for entry in ranked_entries(entries, "", usage, now) {
            if !recent_ids.contains(entry.id.as_str()) {
                items.push(app_item(entry, Section::Apps));
            }
        }
        items.extend(actions);
    } else {
        items.extend(actions);
        for entry in ranked_entries(entries, query, usage, now) {
            items.push(app_item(entry, Section::Apps));
        }
        for path in filter_recent_files(recent_files, trimmed, RECENT_FILE_ROWS) {
            items.push(file_item(&path, Section::RecentFiles));
        }
    }

    if items.is_empty() {
        items.push(clear_search_item());
    }
    items
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingConfirm {
    kind: ActionKind,
    deadline: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfirmDecision {
    Run,
    Confirm,
}

/// Two-Enter guard for destructive actions: the first press arms a
/// `CONFIRM_TIMEOUT_SECS` window, a second press for the same action inside it
/// runs, anything else re-arms. Non-destructive actions always run.
fn confirm_decision(
    pending: Option<PendingConfirm>,
    kind: ActionKind,
    now: u64,
) -> (Option<PendingConfirm>, ConfirmDecision) {
    if !kind.destructive() {
        return (None, ConfirmDecision::Run);
    }
    if let Some(pending) = pending {
        if pending.kind == kind && now <= pending.deadline {
            return (None, ConfirmDecision::Run);
        }
    }
    (
        Some(PendingConfirm {
            kind,
            deadline: now + u64::from(CONFIRM_TIMEOUT_SECS),
        }),
        ConfirmDecision::Confirm,
    )
}

/// Footer text for the current query mode.
fn footer_hint(query: &str) -> &'static str {
    match classify_query(query) {
        QueryMode::Terminal(_) => "Enter runs in terminal · Esc close",
        QueryMode::Open(_) => "Enter opens the link · Esc close",
        QueryMode::Apps => {
            if calculator_expression(query).is_some() {
                "Enter copies the result · Esc close"
            } else if !query.trim().is_empty() && actions_visible(query.trim()) {
                "Enter activates · ↑↓ navigate · Esc close"
            } else {
                "↑↓ navigate · Ctrl+P/N · Enter open · Esc close"
            }
        }
    }
}

/// Friendly empty state: nothing installed and nothing recent to list.
fn empty_state_hint(
    query: &str,
    app_count: usize,
    recent_file_count: usize,
) -> Option<&'static str> {
    (query.trim().is_empty() && app_count == 0 && recent_file_count == 0)
        .then_some("Type to search apps, files, or math")
}

/// Split an Exec value into arguments following the Desktop Entry spec:
/// double quotes group one argument, and inside them a backslash escapes
/// `"`, `` ` ``, `$` and `\`. Outside quotes a backslash escapes the next
/// character, matching the shell-style parsing Gio uses for Exec.
fn split_exec(exec: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut argument = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(character) = chars.next() {
        if quoted {
            match character {
                '"' => quoted = false,
                '\\' => match chars.next() {
                    Some(escaped @ ('"' | '`' | '$' | '\\')) => argument.push(escaped),
                    Some(other) => {
                        argument.push('\\');
                        argument.push(other);
                    }
                    None => argument.push('\\'),
                },
                _ => argument.push(character),
            }
        } else {
            match character {
                ' ' | '\t' => {
                    if started {
                        arguments.push(std::mem::take(&mut argument));
                        started = false;
                    }
                }
                '"' => {
                    quoted = true;
                    started = true;
                }
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        argument.push(escaped);
                        started = true;
                    }
                }
                _ => {
                    argument.push(character);
                    started = true;
                }
            }
        }
    }
    if started {
        arguments.push(argument);
    }
    arguments
}

/// Expand one Exec argument's field codes per the Desktop Entry spec. `%%`
/// is a literal %, %f/%F/%u/%U carry the (absent) file list so they vanish,
/// %c is the application name, %k the desktop file path, and %i the icon as
/// `--icon <icon>` (only as a standalone argument: the spec defines %i as
/// expanding to two arguments). Unknown and deprecated codes are removed.
/// Quoting is undone before this runs, as the spec requires, so a code
/// embedded in an argument expands in place. An argument consisting only of
/// field codes that expand to nothing is dropped, but an explicitly quoted
/// empty argument (`""`) is kept as an empty argv element, matching GLib.
fn expand_field_codes(argument: &str, entry: &DesktopEntry) -> Vec<String> {
    if argument == "%i" {
        return entry
            .icon
            .as_ref()
            .map(|icon| vec!["--icon".to_string(), icon.clone()])
            .unwrap_or_default();
    }
    let mut expanded = String::new();
    let mut chars = argument.chars();
    while let Some(character) = chars.next() {
        if character != '%' {
            expanded.push(character);
            continue;
        }
        match chars.next() {
            Some('%') => expanded.push('%'),
            Some('c') => expanded.push_str(&entry.name),
            Some('k') => {
                if let Some(path) = entry.path.as_deref().and_then(|path| path.to_str()) {
                    expanded.push_str(path);
                }
            }
            // %f/%F/%u/%U have no file list, %i is handled above, and
            // deprecated or unknown codes are removed.
            Some(_) => {}
            None => expanded.push('%'),
        }
    }
    // An empty argument can only come from explicit quotes, which GLib keeps;
    // a nonempty argument that expanded to nothing was pure field codes.
    if expanded.is_empty() && !argument.is_empty() {
        Vec::new()
    } else {
        vec![expanded]
    }
}

/// The Exec arguments with quoting undone and field codes expanded.
fn exec_argv(exec: &str, entry: &DesktopEntry) -> Vec<String> {
    split_exec(exec)
        .iter()
        .flat_map(|argument| expand_field_codes(argument, entry))
        .collect()
}

/// Resolve the terminal for Terminal=true entries: $TERMINAL (the user's
/// explicit choice, used even when it is not on $PATH so its failure is
/// reported), then foot, then x-terminal-emulator. None means no terminal.
fn terminal_program() -> Option<String> {
    pick_terminal(env::var("TERMINAL").ok(), command_in_path)
}

fn pick_terminal(configured: Option<String>, in_path: impl Fn(&str) -> bool) -> Option<String> {
    if let Some(terminal) = configured.filter(|value| !value.trim().is_empty()) {
        return Some(terminal);
    }
    ["foot", "x-terminal-emulator"]
        .into_iter()
        .find(|candidate| in_path(candidate))
        .map(str::to_string)
}

fn command_in_path(program: &str) -> bool {
    env::var_os("PATH").is_some_and(|paths| {
        env::split_paths(&paths).any(|directory| directory.join(program).is_file())
    })
}

/// The fallback command to run: Exec expanded, Terminal=true wrapped in the
/// first available terminal.
fn launch_command(entry: &DesktopEntry) -> Result<(String, Vec<String>), String> {
    launch_command_with(entry, terminal_program())
}

fn launch_command_with(
    entry: &DesktopEntry,
    terminal: Option<String>,
) -> Result<(String, Vec<String>), String> {
    let argv = exec_argv(&entry.exec, entry);
    let (program, arguments) = argv
        .split_first()
        .ok_or_else(|| "the Exec line has no command".to_string())?;
    if entry.terminal {
        let terminal = terminal.ok_or_else(|| {
            "no terminal found (set $TERMINAL or install foot or x-terminal-emulator)".to_string()
        })?;
        let mut command = vec!["-e".to_string(), program.clone()];
        command.extend(arguments.iter().cloned());
        Ok((terminal, command))
    } else {
        Ok((program.clone(), arguments.to_vec()))
    }
}

/// Launch an entry: Gio first (on the exact desktop file the list resolved),
/// then the parsed Exec as a fallback. Returns a human-readable error so the
/// launcher can show it instead of closing silently.
fn launch(entry: &DesktopEntry) -> Result<(), String> {
    let mut gio_error = None;
    if let Some(path) = entry.path.as_deref() {
        if let Some(info) = gtk::gio::DesktopAppInfo::from_filename(path) {
            match info.launch(&[], None::<&gtk::gio::AppLaunchContext>) {
                Ok(()) => return Ok(()),
                Err(error) => gio_error = Some(error.to_string()),
            }
        }
    }
    let (program, arguments) = launch_command(entry)?;
    Command::new(&program)
        .args(&arguments)
        .spawn()
        .map(|_child| ())
        .map_err(|error| match &gio_error {
            Some(gio) => format!("{program}: {error} (Gio: {gio})"),
            None => format!("{program}: {error}"),
        })
}

fn open_uri(uri: &str) -> Result<(), String> {
    match gtk::gio::AppInfo::launch_default_for_uri(uri, None::<&gtk::gio::AppLaunchContext>) {
        Ok(()) => Ok(()),
        Err(primary) => Command::new("gio")
            .args(["open", uri])
            .spawn()
            .map(|_| ())
            .map_err(|fallback| format!("{primary}; gio open: {fallback}")),
    }
}

/// Local path behind a `file://` URI, percent-decoded. Other schemes and
/// remote authorities return None.
fn file_uri_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = |byte: u8| (byte as char).to_digit(16);
            let high = hex(*bytes.get(index + 1)?)?;
            let low = hex(*bytes.get(index + 2)?)?;
            decoded.push((high * 16 + low) as u8);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok().map(PathBuf::from)
}

/// Keep only existing local files, first occurrence wins, order preserved.
fn recent_file_paths(uris: &[String], exists: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for uri in uris {
        let Some(path) = file_uri_path(uri) else {
            continue;
        };
        if !exists(&path) || !seen.insert(path.clone()) {
            continue;
        }
        paths.push(path);
    }
    paths
}

/// Existing local files in manager order (newest first), deduped, capped.
fn recent_paths(uris: &[String], limit: usize, exists: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    recent_file_paths(uris, exists)
        .into_iter()
        .take(limit)
        .collect()
}

/// Newest existing local files from GTK's recent store.
fn load_recent_files(limit: usize) -> Vec<PathBuf> {
    let uris: Vec<String> = gtk::RecentManager::default()
        .items()
        .iter()
        .map(|info| info.uri().to_string())
        .collect();
    // RecentManager::items() is already newest first; keep that order.
    recent_paths(&uris, limit, |path| path.is_file())
}

/// Prefix filter on the file name, case-insensitive; an empty query keeps the
/// newest files in order.
fn filter_recent_files(files: &[PathBuf], query: &str, limit: usize) -> Vec<PathBuf> {
    let query = query.trim().to_lowercase();
    files
        .iter()
        .filter(|path| query.is_empty() || file_name(path).to_lowercase().starts_with(&query))
        .take(limit)
        .cloned()
        .collect()
}

fn run_terminal(command: &str) -> Result<(), String> {
    let terminal = terminal_program().ok_or_else(|| {
        "no terminal found (set $TERMINAL or install foot or x-terminal-emulator)".to_string()
    })?;
    Command::new(&terminal)
        .args(["-e", "sh", "-c", command])
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("{terminal}: {error}"))
}

fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let display =
        gtk::gdk::Display::default().ok_or_else(|| "no display for the clipboard".to_string())?;
    display.clipboard().set_text(text);
    Ok(())
}

fn has_icon(name: &str) -> bool {
    gtk::gdk::Display::default()
        .is_some_and(|display| gtk::IconTheme::for_display(&display).has_icon(name))
}

fn item_icon(item: &Item, size: i32) -> gtk::Image {
    let name = item
        .icon
        .as_deref()
        .filter(|name| has_icon(name))
        .unwrap_or(FALLBACK_ICON);
    let image = gtk::Image::from_icon_name(name);
    image.set_pixel_size(size);
    image
}

fn close_once(window: &gtk::ApplicationWindow, closing: &Cell<bool>) {
    if !closing.replace(true) {
        window.close();
    }
}

fn scroll_to_row(list: &gtk::ListBox, row: &gtk::ListBoxRow) {
    let Some(scroll) = list.parent().and_downcast::<gtk::ScrolledWindow>() else {
        return;
    };
    let adjustment = scroll.vadjustment();
    let allocation = row.allocation();
    let top = allocation.y() as f64;
    let bottom = top + allocation.height() as f64;
    if top < adjustment.value() {
        adjustment.set_value(top);
    } else if bottom > adjustment.value() + adjustment.page_size() {
        adjustment.set_value(bottom - adjustment.page_size());
    }
}

fn first_selectable(list: &gtk::ListBox) -> Option<gtk::ListBoxRow> {
    let mut child = list.first_child();
    while let Some(widget) = child {
        if let Ok(row) = widget.clone().downcast::<gtk::ListBoxRow>() {
            if row.is_selectable() {
                return Some(row);
            }
        }
        child = widget.next_sibling();
    }
    None
}

fn selectable_rows(list: &gtk::ListBox) -> Vec<gtk::ListBoxRow> {
    let mut rows = Vec::new();
    let mut child = list.first_child();
    while let Some(widget) = child {
        if let Ok(row) = widget.clone().downcast::<gtk::ListBoxRow>() {
            if row.is_selectable() {
                rows.push(row);
            }
        }
        child = widget.next_sibling();
    }
    rows
}

/// Move by `delta` selectable rows, wrapping at both ends.
fn move_selection(list: &gtk::ListBox, delta: i32) {
    let rows = selectable_rows(list);
    if rows.is_empty() {
        return;
    }
    let length = rows.len() as i32;
    let next = match list
        .selected_row()
        .and_then(|selected| rows.iter().position(|row| *row == selected))
    {
        Some(index) => (index as i32 + delta).rem_euclid(length) as usize,
        None if delta < 0 => rows.len() - 1,
        None => 0,
    };
    list.select_row(Some(&rows[next]));
    scroll_to_row(list, &rows[next]);
}

/// Select the first or last selectable row (Home/End).
fn select_edge(list: &gtk::ListBox, first: bool) {
    let rows = selectable_rows(list);
    let Some(row) = (if first { rows.first() } else { rows.last() }) else {
        return;
    };
    list.select_row(Some(row));
    scroll_to_row(list, row);
}

fn autocomplete(
    list: &gtk::ListBox,
    search: &gtk::SearchEntry,
    completions: &RefCell<Vec<Option<String>>>,
) {
    let Some(row) = list.selected_row() else {
        return;
    };
    let index = row.index();
    if index < 0 {
        return;
    }
    let completion = completions.borrow().get(index as usize).cloned().flatten();
    if let Some(text) = completion {
        search.set_text(&text);
        search.set_position(-1);
    }
}

#[derive(Clone)]
struct UiHandles {
    window: gtk::ApplicationWindow,
    closing: Rc<Cell<bool>>,
    status: gtk::Label,
    search: gtk::SearchEntry,
    usage: Rc<RefCell<UsageStore>>,
    usage_path: Option<PathBuf>,
    confirm: Rc<RefCell<Option<PendingConfirm>>>,
    /// Bumped whenever a confirmation is armed or the list is rebuilt, so a
    /// stale 3s timer can never clear a newer confirmation.
    confirm_generation: Rc<Cell<u64>>,
}

fn show_error(status: &gtk::Label, message: &str) {
    eprintln!("bulba-launcher: {message}");
    status.set_text(message);
    status.set_visible(true);
}

fn activate_item(item: &Item, handles: &UiHandles) {
    match &item.action {
        Action::Launch(entry) => match launch(entry) {
            Ok(()) => {
                let now = now_secs();
                {
                    let mut usage = handles.usage.borrow_mut();
                    usage.record(&entry.id, now);
                    if let Some(path) = handles.usage_path.as_deref() {
                        if let Err(error) = usage.save(path, now) {
                            eprintln!("bulba-launcher: failed to save usage: {error}");
                        }
                    }
                }
                close_once(&handles.window, &handles.closing);
            }
            Err(error) => show_error(
                &handles.status,
                &format!("Failed to launch {}: {error}", entry.name),
            ),
        },
        Action::CopyResult(result) => match copy_to_clipboard(result) {
            Ok(()) => close_once(&handles.window, &handles.closing),
            Err(error) => show_error(&handles.status, &format!("Failed to copy result: {error}")),
        },
        Action::OpenUrl(url) => match open_uri(url) {
            Ok(()) => close_once(&handles.window, &handles.closing),
            Err(error) => show_error(&handles.status, &format!("Failed to open {url}: {error}")),
        },
        Action::OpenFile(path) => {
            let uri = gtk::gio::File::for_path(path).uri();
            match open_uri(&uri) {
                Ok(()) => close_once(&handles.window, &handles.closing),
                Err(error) => show_error(
                    &handles.status,
                    &format!("Failed to open {}: {error}", file_name(path)),
                ),
            }
        }
        Action::RunAction(kind) => {
            let (program, arguments) = kind.command();
            match Command::new(program).args(arguments).spawn() {
                Ok(_) => close_once(&handles.window, &handles.closing),
                Err(error) => show_error(
                    &handles.status,
                    &format!("Failed to {}: {error}", kind.error_label()),
                ),
            }
        }
        Action::Terminal(command) => match run_terminal(command) {
            Ok(()) => close_once(&handles.window, &handles.closing),
            Err(error) => show_error(
                &handles.status,
                &format!("Failed to run in terminal: {error}"),
            ),
        },
        Action::ClearSearch => {
            handles.search.set_text("");
            handles.status.set_visible(false);
        }
    }
}

fn header_row(section: Section) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    row.add_css_class("launcher-header");
    let label = gtk::Label::new(Some(section.title()));
    label.add_css_class("launcher-section-header");
    label.set_halign(gtk::Align::Start);
    row.set_child(Some(&label));
    row
}

fn placeholder_row(text: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.set_margin_top(18);
    label.set_margin_bottom(18);
    row.set_child(Some(&label));
    row
}

fn result_row(item: &Item, handles: &UiHandles, query: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.add_css_class("launcher-row");

    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    line.set_margin_top(4);
    line.set_margin_bottom(4);
    line.append(&item_icon(item, 24));

    let title = gtk::Label::new(None);
    let highlightable = matches!(
        item.section,
        Section::Apps | Section::Recent | Section::RecentFiles
    );
    if highlightable && !query.trim().is_empty() {
        title.set_markup(&highlight_markup(&item.title, query));
    } else {
        title.set_text(&item.title);
    }
    title.set_halign(gtk::Align::Start);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    line.append(&title);

    let kind = gtk::Label::new(Some(item.kind));
    kind.add_css_class("launcher-kind");
    kind.add_css_class("dim-label");
    kind.set_halign(gtk::Align::End);
    line.append(&kind);

    row.set_child(Some(&line));

    let item = item.clone();
    let handles = handles.clone();
    let title_label = title.clone();
    row.connect_activate(move |_| {
        if let Action::RunAction(kind) = &item.action {
            let kind = *kind;
            let now = now_secs();
            let (pending, decision) = confirm_decision(*handles.confirm.borrow(), kind, now);
            *handles.confirm.borrow_mut() = pending;
            if decision == ConfirmDecision::Confirm {
                title_label.set_markup(&format!("<b>{}</b>", markup_escape(kind.confirm_label())));
                title_label.add_css_class("warning");
                let generation = handles.confirm_generation.get() + 1;
                handles.confirm_generation.set(generation);
                let confirm = handles.confirm.clone();
                let confirm_generation = handles.confirm_generation.clone();
                let label = title_label.clone();
                let original = item.title.clone();
                glib::timeout_add_seconds_local_once(CONFIRM_TIMEOUT_SECS, move || {
                    if confirm_generation.get() == generation {
                        *confirm.borrow_mut() = None;
                        label.set_text(&original);
                        label.remove_css_class("warning");
                    }
                });
                return;
            }
            title_label.set_text(&item.title);
            title_label.remove_css_class("warning");
        }
        activate_item(&item, &handles);
    });
    row
}

/// Palette contract (bulba-palette output, ~/.config/bulba/palette or
/// /etc/bulba/palette): [dark]/[light] sections with 6-hex values. Only the
/// accent is needed here; a malformed or missing value falls back to the
/// shipped orange. The accent foreground is chosen by WCAG contrast.
fn valid_hex(value: &str) -> bool {
    value.len() == 6 && value.as_bytes().iter().all(|byte| byte.is_ascii_hexdigit())
}

fn parse_palette_accent(text: &str, section: &str) -> Option<String> {
    let mut active = false;
    let mut accent = None;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            active = line == format!("[{section}]");
            continue;
        }
        if !active {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "accent" {
            let value = value.trim();
            accent = valid_hex(value).then(|| value.to_string());
        }
    }
    accent
}

fn load_palette_accent(light: bool) -> String {
    let section = if light { "light" } else { "dark" };
    let paths = env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".config/bulba/palette"))
        .into_iter()
        .chain([PathBuf::from("/etc/bulba/palette")]);
    for path in paths {
        if let Ok(text) = fs::read_to_string(path) {
            if let Some(accent) = parse_palette_accent(&text, section) {
                return accent;
            }
        }
    }
    ACCENT_FALLBACK.to_string()
}

fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

fn contrast_ratio(a: f64, b: f64) -> f64 {
    let (lighter, darker) = if a > b { (a, b) } else { (b, a) };
    (lighter + 0.05) / (darker + 0.05)
}

/// WCAG contrast picks black or white text for the accent background.
fn accent_fg_color(accent: &str) -> &'static str {
    let rgb = |start: usize| u8::from_str_radix(accent.get(start..start + 2)?, 16).ok();
    let (Some(r), Some(g), Some(b)) = (rgb(0), rgb(2), rgb(4)) else {
        return "000000";
    };
    let background = relative_luminance(r, g, b);
    if contrast_ratio(0.0, background) >= contrast_ratio(1.0, background) {
        "000000"
    } else {
        "ffffff"
    }
}

fn launcher_css(accent: &str, accent_fg: &str) -> String {
    format!(
        "@define-color accent_bg_color #{accent};\n\
         @define-color accent_fg_color #{accent_fg};\n\
         {LAUNCHER_CSS}"
    )
}

fn install_css() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let light = !adw::StyleManager::default().is_dark();
    let accent = load_palette_accent(light);
    let provider = gtk::CssProvider::new();
    provider.load_from_data(&launcher_css(&accent, accent_fg_color(&accent)));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn build_ui(app: &gtk::Application) {
    install_css();

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Bulba Launcher")
        .default_width(600)
        .default_height(420)
        .decorated(false)
        .build();
    window.add_css_class("launcher-window");

    let entries = Rc::new(load_entries());
    let recent_files = Rc::new(load_recent_files(RECENT_FILE_LIMIT));
    let usage_path = usage_path();
    let usage = Rc::new(RefCell::new(
        usage_path
            .as_deref()
            .map(UsageStore::load)
            .unwrap_or_default(),
    ));

    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("launcher-card");
    window.set_child(Some(&card));

    let search_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    search_box.add_css_class("launcher-search-box");
    let search_icon = gtk::Image::from_icon_name("system-search-symbolic");
    search_box.append(&search_icon);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search apps, actions, or calculate"));
    search.set_hexpand(true);
    search.add_css_class("launcher-search");
    search_box.append(&search);
    card.append(&search_box);

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_vexpand(true);
    scrolled.set_propagate_natural_height(true);
    scrolled.set_max_content_height(ROW_HEIGHT * VISIBLE_ROWS);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.add_css_class("launcher-list");
    scrolled.set_child(Some(&list));
    card.append(&scrolled);

    // Footer for launch errors: the window stays open so the user sees the
    // message and can dismiss it with Escape.
    let status = gtk::Label::new(None);
    status.set_halign(gtk::Align::Start);
    status.set_wrap(true);
    status.set_visible(false);
    status.add_css_class("error");
    card.append(&status);

    let hint = gtk::Label::new(Some("↑↓ navigate · Enter open · Esc close"));
    hint.add_css_class("launcher-footer");
    hint.add_css_class("dim-label");
    card.append(&hint);

    let handles = UiHandles {
        window: window.clone(),
        closing: Rc::new(Cell::new(false)),
        status: status.clone(),
        search: search.clone(),
        usage: usage.clone(),
        usage_path: usage_path.clone(),
        confirm: Rc::new(RefCell::new(None)),
        confirm_generation: Rc::new(Cell::new(0)),
    };

    let completions: Rc<RefCell<Vec<Option<String>>>> = Rc::new(RefCell::new(Vec::new()));
    let populate: Rc<dyn Fn(&str)> = Rc::new({
        let list = list.clone();
        let entries = entries.clone();
        let recent_files = recent_files.clone();
        let usage = usage.clone();
        let handles = handles.clone();
        let completions = completions.clone();
        let hint = hint.clone();
        move |query: &str| {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            completions.borrow_mut().clear();
            *handles.confirm.borrow_mut() = None;
            handles
                .confirm_generation
                .set(handles.confirm_generation.get() + 1);
            hint.set_text(footer_hint(query));
            let now = now_secs();
            let items = {
                let usage = usage.borrow();
                build_items_with_files(query, &entries, &usage, now, recent_files.as_slice())
            };
            let empty_hint = empty_state_hint(query, entries.len(), recent_files.len());
            let mut current = None;
            for item in &items {
                if empty_hint.is_some() && item.action == Action::ClearSearch {
                    continue;
                }
                if current != Some(item.section) {
                    list.append(&header_row(item.section));
                    completions.borrow_mut().push(None);
                    current = Some(item.section);
                }
                list.append(&result_row(item, &handles, query));
                completions.borrow_mut().push(Some(item.completion.clone()));
            }
            if let Some(text) = empty_hint {
                list.append(&placeholder_row(text));
            } else if items.is_empty() {
                list.append(&placeholder_row("No results"));
            }
            if let Some(first) = first_selectable(&list) {
                list.select_row(Some(&first));
                scroll_to_row(&list, &first);
            } else {
                list.unselect_all();
            }
        }
    });

    search.connect_search_changed({
        let populate = populate.clone();
        move |search| populate(&search.text())
    });

    search.connect_activate({
        let list = list.clone();
        move |_| {
            if let Some(row) = list.selected_row().or_else(|| first_selectable(&list)) {
                row.emit_activate();
            }
        }
    });

    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let list = list.clone();
        let window = window.clone();
        let closing = handles.closing.clone();
        let search = search.clone();
        let completions = completions.clone();
        key.connect_key_pressed(move |_, keyval, _, modifiers| match keyval {
            gtk::gdk::Key::Escape => {
                close_once(&window, &closing);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Up => {
                move_selection(&list, -1);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Down => {
                move_selection(&list, 1);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Page_Up => {
                move_selection(&list, -5);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Page_Down => {
                move_selection(&list, 5);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Home => {
                select_edge(&list, true);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::End => {
                select_edge(&list, false);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Tab => {
                autocomplete(&list, &search, &completions);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
                if search.has_focus() {
                    glib::Propagation::Proceed
                } else {
                    if let Some(row) = list.selected_row().or_else(|| first_selectable(&list)) {
                        row.emit_activate();
                    }
                    glib::Propagation::Stop
                }
            }
            _ if modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && keyval.to_unicode() == Some('l') =>
            {
                search.set_text("");
                glib::Propagation::Stop
            }
            _ if modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && keyval.to_unicode() == Some('p') =>
            {
                move_selection(&list, -1);
                glib::Propagation::Stop
            }
            _ if modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && keyval.to_unicode() == Some('n') =>
            {
                move_selection(&list, 1);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
    }
    window.add_controller(key);

    // Closes when another window takes focus (rofi model). The guard keeps a
    // headless/no-WM start from closing before the window was ever focused.
    let had_focus = Rc::new(Cell::new(false));
    let focus = gtk::EventControllerFocus::new();
    {
        let had_focus = had_focus.clone();
        focus.connect_enter(move |_| had_focus.set(true));
    }
    {
        let had_focus = had_focus.clone();
        let window = window.clone();
        let closing = handles.closing.clone();
        focus.connect_leave(move |_| {
            if had_focus.get() {
                close_once(&window, &closing);
            }
        });
    }
    window.add_controller(focus);

    populate("");
    window.present();
    search.grab_focus();
}

fn main() -> glib::ExitCode {
    adw::init().expect("libadwaita init");
    // NON_UNIQUE: one process per invocation (rofi model). No
    // g_application_hold(): the process must exit when the window closes.
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(build_ui);
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 10_000_000;

    fn app(name: &str) -> DesktopEntry {
        DesktopEntry {
            path: None,
            id: format!("{}.desktop", name.to_lowercase().replace(' ', "-")),
            name: name.to_string(),
            generic_name: None,
            keywords: Vec::new(),
            categories: Vec::new(),
            exec: name.to_lowercase(),
            icon: None,
            terminal: false,
        }
    }

    fn fixture(name: &str) -> PathBuf {
        let dir =
            env::temp_dir().join(format!("bulba-launcher-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn desktop_entries_parse_the_main_group_only() {
        let entry = parse_desktop(
            "[Desktop Entry]\nType=Application\nName=Files\nGenericName=File Manager\n\
             Keywords=folder;manager;\nCategories=System;FileManager;\n\
             Exec=foot %U\nIcon=folder\nTerminal=true\n\
             [Desktop Action New]\nName=Wrong\nExec=wrong\nNoDisplay=true\n",
        )
        .unwrap();
        assert_eq!(entry.name, "Files");
        assert_eq!(entry.generic_name.as_deref(), Some("File Manager"));
        assert_eq!(entry.keywords, ["folder", "manager"]);
        assert_eq!(entry.categories, ["System", "FileManager"]);
        assert_eq!(entry.exec, "foot %U");
        assert_eq!(entry.icon.as_deref(), Some("folder"));
        assert!(entry.terminal);

        let plain =
            parse_desktop("[Desktop Entry]\nType=Application\nName=Term\nExec=foot\n").unwrap();
        assert!(!plain.terminal);
        assert_eq!(plain.icon, None);
        assert_eq!(plain.generic_name, None);
        assert!(plain.keywords.is_empty());

        // NoDisplay hides the entry; non-application types are skipped.
        assert!(parse_desktop(
            "[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n"
        )
        .is_none());
        assert!(parse_desktop("[Desktop Entry]\nType=Link\nName=X\nExec=x\n").is_none());
        // Name and Exec are required.
        assert!(parse_desktop("[Desktop Entry]\nType=Application\nExec=x\n").is_none());
        assert!(parse_desktop("[Desktop Entry]\nType=Application\nName=X\n").is_none());
    }

    #[test]
    fn prefix_matches_rank_above_subsequence_matches() {
        let entries = vec![
            app("Text Editor"),
            app("Files"),
            app("Firefox"),
            app("Terminal"),
            app("Editor"),
        ];
        let names = |query: &str| -> Vec<String> {
            filter_entries(&entries, query)
                .into_iter()
                .map(|entry| entry.name)
                .collect()
        };

        // Both are prefixes of "fi"; ties fall back to the name.
        assert_eq!(names("fi"), ["Files", "Firefox"]);
        // All are subsequences of "tr"; earlier/shorter hits rank first.
        assert_eq!(names("tr"), ["Terminal", "Editor", "Text Editor"]);
        // A prefix match ("Editor") beats a word/subsequence match.
        assert_eq!(names("edit"), ["Editor", "Text Editor"]);
        // Empty query lists everything by name.
        assert_eq!(
            names(""),
            ["Editor", "Files", "Firefox", "Terminal", "Text Editor"]
        );
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn frecency_boosts_within_a_tier_but_not_across_tiers() {
        let entries = vec![app("Files"), app("Firefox")];
        let usage = UsageStore::parse("firefox.desktop\t9\t1000000\n");
        let names: Vec<String> = ranked_entries(&entries, "fi", &usage, NOW)
            .into_iter()
            .map(|entry| entry.name.clone())
            .collect();
        // Both are prefix matches; Firefox's frecency breaks the tie.
        assert_eq!(names, ["Firefox", "Files"]);

        // An exact match still beats a prefix despite a huge frecency.
        let entries = vec![app("Edit"), app("Editor")];
        let usage = UsageStore::parse("editor.desktop\t99\t1000000\n");
        let names: Vec<String> = ranked_entries(&entries, "edit", &usage, NOW)
            .into_iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert_eq!(names, ["Edit", "Editor"]);

        // Word-prefix beats subsequence with no usage at all.
        let entries = vec![app("Foobar"), app("Foo Bar")];
        let names: Vec<String> = ranked_entries(&entries, "bar", &UsageStore::default(), NOW)
            .into_iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert_eq!(names, ["Foo Bar", "Foobar"]);

        // No usage: alphabetical.
        let entries = vec![app("Zebra"), app("Alpha")];
        let names: Vec<String> = ranked_entries(&entries, "", &UsageStore::default(), NOW)
            .into_iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert_eq!(names, ["Alpha", "Zebra"]);

        // Recency decays and more launches help.
        assert!(frecency_boost(5, NOW, NOW) > frecency_boost(5, NOW - 90 * 86_400, NOW));
        assert!(frecency_boost(10, NOW, NOW) > frecency_boost(1, NOW, NOW));

        // Metadata fields participate in matching.
        let mut firefox = app("Firefox");
        firefox.generic_name = Some("Web Browser".to_string());
        firefox.keywords = vec!["internet".to_string()];
        firefox.categories = vec!["Network".to_string()];
        assert!(match_entry("internet", &firefox).is_some());
        assert!(match_entry("network", &firefox).is_some());
        assert!(match_entry("browser", &firefox).is_some());
    }

    #[test]
    fn calculator_evaluates_precedence_unary_parens_and_errors() {
        let cases = [
            ("1+2*3", 7.0),
            ("(1+2)*3", 9.0),
            ("2^3^2", 512.0),
            ("10%4", 2.0),
            ("-2^2", 4.0),
            ("2*-3", -6.0),
            ("2^-3", 0.125),
            ("1/2", 0.5),
            ("((2))", 2.0),
            (" 2 + 3 ", 5.0),
        ];
        for (expression, expected) in cases {
            assert_eq!(eval_expression(expression), Ok(expected), "{expression}");
        }
        assert_eq!(eval_expression(""), Err(CalcError::Empty));
        assert_eq!(eval_expression("1+"), Err(CalcError::Invalid));
        assert_eq!(eval_expression("(1+2"), Err(CalcError::Unbalanced));
        assert_eq!(eval_expression("1/0"), Err(CalcError::DivisionByZero));
        assert_eq!(eval_expression("10%0"), Err(CalcError::DivisionByZero));
        assert_eq!(eval_expression("abc"), Err(CalcError::Invalid));
        assert_eq!(eval_expression("1..2"), Err(CalcError::Invalid));

        assert_eq!(format_number(3.0), "3");
        assert_eq!(format_number(0.5), "0.5");
        assert_eq!(format_number(1.0 / 3.0), "0.3333333333");
    }

    #[test]
    fn usage_store_parses_roundtrips_and_trims_to_twenty() {
        let dir = fixture("usage");
        let path = dir.join("launcher-usage");
        let mut store = UsageStore::parse(
            "a.desktop\t2\t100\nb.desktop\t5\t200\na.desktop\t1\t50\nbroken line\n\
             c.desktop\tx\t1\n",
        );
        assert_eq!(store.entries.len(), 2);
        assert_eq!(
            store.entries.get("a.desktop"),
            Some(&Usage {
                count: 2,
                last_used: 100
            })
        );

        store.record("a.desktop", 300);
        assert_eq!(
            store.entries.get("a.desktop"),
            Some(&Usage {
                count: 3,
                last_used: 300
            })
        );
        for index in 0..25 {
            store.record(&format!("id{index}.desktop"), 400 + index);
        }
        store.save(&path, 1000).unwrap();
        // Atomic write leaves no tmp sibling behind.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

        let loaded = UsageStore::load(&path);
        assert_eq!(loaded.entries.len(), 20);
        assert_eq!(
            loaded.entries.get("a.desktop"),
            Some(&Usage {
                count: 3,
                last_used: 300
            })
        );
        assert!(loaded.entries.contains_key("id24.desktop"));
        assert!(!loaded.entries.contains_key("id0.desktop"));
        assert_eq!(fs::read_to_string(&path).unwrap().lines().count(), 20);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn url_queries_normalize_to_https() {
        assert_eq!(
            normalize_url("www.example.com"),
            Some("https://www.example.com".to_string())
        );
        assert_eq!(
            normalize_url("http://example.com"),
            Some("http://example.com".to_string())
        );
        assert_eq!(
            normalize_url("https://example.com"),
            Some("https://example.com".to_string())
        );
        assert_eq!(
            normalize_url("  https://example.com  "),
            Some("https://example.com".to_string())
        );
        assert_eq!(normalize_url("example.com"), None);
        assert_eq!(normalize_url("www."), None);
        assert_eq!(normalize_url("http://"), None);
    }

    #[test]
    fn query_modes_are_classified_by_prefix() {
        assert_eq!(
            classify_query(">ls -la"),
            QueryMode::Terminal("ls -la".to_string())
        );
        assert_eq!(classify_query(" > "), QueryMode::Terminal(String::new()));
        assert_eq!(
            classify_query("www.x.org"),
            QueryMode::Open("https://www.x.org".to_string())
        );
        assert_eq!(
            classify_query("https://x.dev"),
            QueryMode::Open("https://x.dev".to_string())
        );
        assert_eq!(classify_query("firefox"), QueryMode::Apps);
        assert_eq!(classify_query("http://"), QueryMode::Apps);
    }

    #[test]
    fn sections_assemble_for_empty_and_typed_queries() {
        let entries = vec![app("Files"), app("Firefox"), app("Terminal"), app("Editor")];
        let usage = UsageStore::parse("firefox.desktop\t9\t1000000\nfiles.desktop\t3\t1000000\n");

        let empty = build_items("", &entries, &usage, NOW);
        assert_eq!(empty[0].section, Section::Recent);
        let recent: Vec<&str> = empty
            .iter()
            .filter(|item| item.section == Section::Recent)
            .map(|item| item.title.as_str())
            .collect();
        assert_eq!(recent, ["Firefox", "Files"]);
        // Recents are not repeated in the full Apps list.
        let apps: Vec<&str> = empty
            .iter()
            .filter(|item| item.section == Section::Apps)
            .map(|item| item.title.as_str())
            .collect();
        assert_eq!(apps, ["Editor", "Terminal"]);

        let query = build_items("fi", &entries, &usage, NOW);
        assert!(query.iter().all(|item| item.section == Section::Apps));
        assert_eq!(query[0].title, "Firefox");

        let calculator = build_items("2+2*3", &entries, &usage, NOW);
        assert_eq!(calculator[0].section, Section::Calculator);
        assert_eq!(calculator[0].title, "= 8");

        let url = build_items("www.example.com", &entries, &usage, NOW);
        assert_eq!(url[0].section, Section::Open);
        assert_eq!(url[0].title, "Open https://www.example.com");

        let terminal = build_items(">echo hi", &entries, &usage, NOW);
        assert_eq!(terminal.len(), 1);
        assert_eq!(terminal[0].section, Section::Command);
        assert_eq!(terminal[0].title, "Run in terminal: echo hi");

        let none = build_items("zzzz", &entries, &usage, NOW);
        assert_eq!(none.len(), 1);
        assert_eq!(none[0].section, Section::Actions);
        assert_eq!(none[0].title, "Clear search");

        // With no desktop entries the empty query still offers Clear search,
        // so the old "No applications found" placeholder is never shown.
        let nothing = build_items("", &[], &usage, NOW);
        assert_eq!(nothing.len(), 1);
        assert_eq!(nothing[0].title, "Clear search");
        // A bare terminal prefix is the one query that yields no rows: the
        // list shows the "No results" placeholder instead.
        assert!(build_items(">", &entries, &usage, NOW).is_empty());
    }

    #[test]
    fn concurrent_usage_saves_keep_one_complete_file_and_no_tmp() {
        let dir = fixture("usage-concurrent");
        let path = dir.join("launcher-usage");
        let mut first = UsageStore::default();
        let mut second = UsageStore::default();
        for index in 0..USAGE_LIMIT {
            first.record(&format!("first{index}.desktop"), 100 + index as u64);
            second.record(&format!("second{index}.desktop"), 200 + index as u64);
        }
        let first_text = first.serialize(0);
        let second_text = second.serialize(0);
        assert_ne!(first_text, second_text);
        // Every save gets its own tmp name.
        assert_ne!(usage_tmp_path(&path), usage_tmp_path(&path));
        // A tmp owned by another "process" is neither reused nor removed.
        let foreign = usage_tmp_path(&path);
        fs::write(&foreign, "someone else's partial write").unwrap();

        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..25 {
                    first.save(&path, 0).unwrap();
                }
            });
            scope.spawn(|| {
                for _ in 0..25 {
                    second.save(&path, 0).unwrap();
                }
            });
        });

        let final_text = fs::read_to_string(&path).unwrap();
        assert!(
            final_text == first_text || final_text == second_text,
            "final usage file must be one writer's complete output, got {final_text:?}"
        );
        assert_eq!(UsageStore::parse(&final_text).entries.len(), USAGE_LIMIT);
        assert_eq!(
            fs::read_to_string(&foreign).unwrap(),
            "someone else's partial write"
        );
        fs::remove_file(&foreign).unwrap();
        let leftovers: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name != "launcher-usage")
            .collect();
        assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exec_parsing_follows_the_desktop_entry_spec() {
        let mut entry = app("Stub App");
        entry.icon = Some("stub-icon".to_string());
        entry.path = Some(PathBuf::from("/apps/stub.desktop"));

        // The v2 live probe: quotes group, %% unescapes, %u vanishes, %i
        // becomes --icon, %c is the name, and the embedded %f in --file=%f
        // expands in place. The spec forbids field codes inside arguments, so
        // the chosen GLib-compatible behaviour is: expand, keep the argument
        // if anything remains, drop it if it becomes empty.
        assert_eq!(
            exec_argv(
                r#"stub-app.sh one "two words" %% %u %i %c --file=%f"#,
                &entry
            ),
            [
                "stub-app.sh",
                "one",
                "two words",
                "%",
                "--icon",
                "stub-icon",
                "Stub App",
                "--file="
            ]
        );

        let cases = [
            ("app", vec!["app"]),
            (r#"app "two words""#, vec!["app", "two words"]),
            (r#"app "say \"hi\"""#, vec!["app", r#"say "hi""#]),
            (r#"app "a \\ b""#, vec!["app", r#"a \ b"#]),
            (r#"app "a \$ b `c`""#, vec!["app", "a $ b `c`"]),
            ("app %% %f %F %u %U", vec!["app", "%"]),
            ("app %c", vec!["app", "Stub App"]),
            ("app %k", vec!["app", "/apps/stub.desktop"]),
            ("app %i", vec!["app", "--icon", "stub-icon"]),
            ("app --file=%f", vec!["app", "--file="]),
            ("app %d %D %n %N %v %m", vec!["app"]),
            // A quoted empty argument survives; field codes that expand to
            // nothing do not, even next to one.
            (r#"app """#, vec!["app", ""]),
            ("app %f", vec!["app"]),
            (r#"app %f """#, vec!["app", ""]),
            (r#"app "" %u"#, vec!["app", ""]),
            ("   ", Vec::new()),
        ];
        for (exec, expected) in cases {
            assert_eq!(exec_argv(exec, &entry), expected, "{exec:?}");
        }

        // %i and %k expand to nothing when there is no icon or path.
        let bare = app("Bare");
        assert_eq!(exec_argv("%i", &bare), Vec::<String>::new());
        assert_eq!(exec_argv("%k", &bare), Vec::<String>::new());
    }

    #[test]
    fn terminal_entries_wrap_in_the_resolved_terminal() {
        let mut entry = app("Files");
        entry.exec = "files %U".to_string();
        assert_eq!(
            launch_command_with(&entry, None),
            Ok(("files".to_string(), Vec::new()))
        );

        entry.terminal = true;
        assert_eq!(
            launch_command_with(&entry, Some("foot".to_string())),
            Ok((
                "foot".to_string(),
                vec!["-e".to_string(), "files".to_string()]
            ))
        );
        let error = launch_command_with(&entry, None).unwrap_err();
        assert!(error.contains("no terminal"), "{error}");
    }

    #[test]
    fn terminal_resolution_prefers_terminal_then_foot_then_alternatives() {
        assert_eq!(
            pick_terminal(Some("kitty".to_string()), |_| false),
            Some("kitty".to_string())
        );
        assert_eq!(
            pick_terminal(None, |name| name == "foot"),
            Some("foot".to_string())
        );
        assert_eq!(
            pick_terminal(None, |name| name == "x-terminal-emulator"),
            Some("x-terminal-emulator".to_string())
        );
        assert_eq!(pick_terminal(Some("  ".to_string()), |_| false), None);
        assert_eq!(pick_terminal(None, |_| false), None);
    }

    #[test]
    fn launch_reports_failures_instead_of_swallowing_them() {
        let mut entry = app("Broken");
        entry.exec = String::new();
        assert!(launch(&entry).unwrap_err().contains("no command"));

        entry.exec = "/nonexistent/bulba-launcher-test-binary".to_string();
        let error = launch(&entry).unwrap_err();
        assert!(error.contains("bulba-launcher-test-binary"), "{error}");
    }

    #[test]
    fn a_higher_priority_file_masks_the_same_id_lower_down() {
        let high = fixture("high");
        let low = fixture("low");
        let hidden =
            "[Desktop Entry]\nType=Application\nName=Shadow High\nExec=high\nNoDisplay=true\n";
        let visible = "[Desktop Entry]\nType=Application\nName=Shadow Low\nExec=low\n";

        // A hidden higher-priority file hides the lower entry entirely.
        fs::write(high.join("shadow.desktop"), hidden).unwrap();
        fs::write(low.join("shadow.desktop"), visible).unwrap();
        assert!(load_entries_from(&[high.clone(), low.clone()]).is_empty());

        // A non-Application higher-priority file masks it too.
        fs::write(
            high.join("shadow.desktop"),
            "[Desktop Entry]\nType=Link\nName=Shadow High\nExec=high\n",
        )
        .unwrap();
        assert!(load_entries_from(&[high.clone(), low.clone()]).is_empty());

        // A visible higher-priority file wins and keeps its own path, so the
        // row shown and the file launched are the same one.
        fs::write(high.join("shadow.desktop"), visible).unwrap();
        let entries = load_entries_from(&[high.clone(), low.clone()]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Shadow Low");
        assert_eq!(entries[0].path, Some(high.join("shadow.desktop")));

        fs::remove_dir_all(&high).unwrap();
        fs::remove_dir_all(&low).unwrap();
    }

    #[test]
    fn highlight_spans_mark_prefix_word_and_subsequence_matches() {
        assert_eq!(highlight_spans("Firefox", "fi"), [(0, 2)]);
        assert_eq!(highlight_spans("Firefox", "FIRE"), [(0, 4)]);
        // Word prefix: "edit" starts the second word of "Text Editor".
        assert_eq!(highlight_spans("Text Editor", "edit"), [(5, 9)]);
        // Subsequence: matched characters merge into one span when adjacent.
        assert_eq!(highlight_spans("Firefox", "fox"), [(0, 1), (5, 7)]);
        assert_eq!(
            highlight_spans("Firefox", "frf"),
            [(0, 1), (2, 3), (4, 5)]
        );
        assert_eq!(highlight_spans("Büro", "bür"), [(0, 4)]);
        assert_eq!(highlight_spans("Büro", "bro"), [(0, 1), (3, 5)]);
        assert_eq!(highlight_spans("Files", "zz"), []);
        assert_eq!(highlight_spans("Files", ""), []);
        assert_eq!(highlight_spans("", "fi"), []);

        // Markup is always escaped; only matched spans are bolded.
        assert_eq!(
            highlight_markup("A&B <tool>", "a"),
            "<b>A</b>&amp;B &lt;tool&gt;"
        );
        assert_eq!(highlight_markup("<b>", ""), "&lt;b&gt;");
        assert_eq!(highlight_markup("x < y", "zz"), "x &lt; y");
    }

    #[test]
    fn destructive_actions_need_a_second_enter_within_three_seconds() {
        let now = 1_000;
        let (pending, decision) = confirm_decision(None, ActionKind::Restart, now);
        assert_eq!(decision, ConfirmDecision::Confirm);
        assert_eq!(
            pending,
            Some(PendingConfirm {
                kind: ActionKind::Restart,
                deadline: now + 3
            })
        );
        // Second press inside the window runs, and clears the pending state.
        let (pending, decision) = confirm_decision(pending, ActionKind::Restart, now + 2);
        assert_eq!(decision, ConfirmDecision::Run);
        assert_eq!(pending, None);
        // Exactly on the deadline still counts.
        let (armed, _) = confirm_decision(None, ActionKind::Shutdown, now);
        let (_, decision) = confirm_decision(armed, ActionKind::Shutdown, now + 3);
        assert_eq!(decision, ConfirmDecision::Run);
        // Expired: the press only re-arms.
        let (rearmed, decision) = confirm_decision(armed, ActionKind::Shutdown, now + 4);
        assert_eq!(decision, ConfirmDecision::Confirm);
        assert_eq!(rearmed.map(|pending| pending.deadline), Some(now + 7));
        // A different action never inherits the confirmation.
        let (_, decision) = confirm_decision(armed, ActionKind::Restart, now + 1);
        assert_eq!(decision, ConfirmDecision::Confirm);
        // Non-destructive actions run at once.
        let (pending, decision) = confirm_decision(armed, ActionKind::Lock, now + 1);
        assert_eq!(decision, ConfirmDecision::Run);
        assert_eq!(pending, None);
    }

    #[test]
    fn recent_files_keep_only_existing_local_files() {
        assert_eq!(
            file_uri_path("file:///tmp/a%20b.txt"),
            Some(PathBuf::from("/tmp/a b.txt"))
        );
        assert_eq!(
            file_uri_path("file://localhost/tmp/x"),
            Some(PathBuf::from("/tmp/x"))
        );
        assert_eq!(file_uri_path("https://example.com/a"), None);
        assert_eq!(file_uri_path("file://remote/tmp/x"), None);
        assert_eq!(file_uri_path("file:///tmp/%zz"), None);

        let exists = |path: &Path| path == Path::new("/tmp/keep.txt");
        let uris = [
            "file:///tmp/keep.txt".to_string(),
            "file:///tmp/missing.txt".to_string(),
            "file:///tmp/keep.txt".to_string(),
            "https://x/y".to_string(),
            "file:///tmp/other.txt".to_string(),
        ];
        assert_eq!(
            recent_file_paths(&uris, exists),
            [PathBuf::from("/tmp/keep.txt")]
        );

        let files = [
            PathBuf::from("/a/Report.pdf"),
            PathBuf::from("/a/report.txt"),
            PathBuf::from("/a/notes.md"),
        ];
        assert_eq!(filter_recent_files(&files, "rep", 2).len(), 2);
        assert_eq!(filter_recent_files(&files, "REP", 1), [files[0].clone()]);
        assert_eq!(filter_recent_files(&files, "", 2).len(), 2);
        assert!(filter_recent_files(&files, "zz", 3).is_empty());
    }

    #[test]
    fn recent_files_keep_newest_first_order_and_cap() {
        // RecentManager::items() hands us newest first; the pipeline must not reorder.
        let uris = [
            "file:///tmp/newest.txt".to_string(),
            "file:///tmp/middle.txt".to_string(),
            "file:///tmp/oldest.txt".to_string(),
            "file:///tmp/fourth.txt".to_string(),
        ];
        assert_eq!(
            recent_paths(&uris, 3, |_| true),
            [
                PathBuf::from("/tmp/newest.txt"),
                PathBuf::from("/tmp/middle.txt"),
                PathBuf::from("/tmp/oldest.txt"),
            ]
        );
        // Duplicates and missing files drop out without reordering.
        let uris = [
            "file:///tmp/newest.txt".to_string(),
            "file:///tmp/newest.txt".to_string(),
            "file:///tmp/gone.txt".to_string(),
            "file:///tmp/older.txt".to_string(),
        ];
        assert_eq!(
            recent_paths(&uris, 3, |path| path != Path::new("/tmp/gone.txt")),
            [
                PathBuf::from("/tmp/newest.txt"),
                PathBuf::from("/tmp/older.txt")
            ]
        );
    }

    #[test]
    fn palette_accent_is_read_from_the_section_and_validated() {
        let text = "[dark]\naccent=ffa62b\n[light]\naccent=2255aa\n";
        assert_eq!(parse_palette_accent(text, "dark").as_deref(), Some("ffa62b"));
        assert_eq!(
            parse_palette_accent(text, "light").as_deref(),
            Some("2255aa")
        );
        assert_eq!(parse_palette_accent("[dark]\naccent=red\n", "dark"), None);
        assert_eq!(parse_palette_accent("[dark]\naccent=12345\n", "dark"), None);
        assert_eq!(parse_palette_accent("[dark]\naccent=1234567\n", "dark"), None);
        // No section header means no value, and a later valid value wins.
        assert_eq!(parse_palette_accent("accent=ffa62b\n", "dark"), None);
        assert_eq!(
            parse_palette_accent("[dark]\naccent=bad\naccent=00aa00\n", "dark").as_deref(),
            Some("00aa00")
        );
        assert_eq!(
            parse_palette_accent("[light]\naccent=00aa00\n", "dark"),
            None
        );

        // WCAG picks black on the bright orange, white on black.
        assert_eq!(accent_fg_color("ffa62b"), "000000");
        assert_eq!(accent_fg_color("000000"), "ffffff");
        assert_eq!(accent_fg_color("ffffff"), "000000");
        assert_eq!(accent_fg_color("nothex"), "000000");
        assert!(launcher_css("ffa62b", "000000").contains("@define-color accent_bg_color #ffa62b;"));
    }

    #[test]
    fn actions_and_recent_files_fill_the_empty_and_matching_queries() {
        let entries = vec![app("Files")];
        let usage = UsageStore::parse("files.desktop\t3\t1000000\n");
        let files = [PathBuf::from("/tmp/report.pdf")];

        // Empty query: recently used apps, then the Recent files section.
        let empty = build_items_with_files("", &entries, &usage, NOW, &files);
        assert_eq!(empty[0].section, Section::Recent);
        assert_eq!(empty[1].section, Section::RecentFiles);
        let actions: Vec<&str> = empty
            .iter()
            .filter(|item| item.section == Section::Actions)
            .map(|item| item.title.as_str())
            .collect();
        assert_eq!(actions, ["Lock", "Suspend", "Restart", "Shut Down"]);

        assert!(actions_visible(""));
        assert!(actions_visible("lo"));
        assert!(actions_visible("lock"));
        assert!(actions_visible("power"));
        assert!(actions_visible("logout"));
        assert!(!actions_visible("l"));
        assert!(!actions_visible("fi"));

        let lock = build_items("lock", &entries, &usage, NOW);
        assert_eq!(lock[0].section, Section::Actions);
        assert_eq!(lock[0].title, "Lock");
        assert_eq!(lock.len(), 4);

        // A file-name prefix match shows up in the Recent section.
        let matched = build_items_with_files("rep", &entries, &usage, NOW, &files);
        assert!(matched
            .iter()
            .any(|item| item.section == Section::RecentFiles && item.title == "report.pdf"));
    }

    #[test]
    fn footer_hint_follows_the_query_mode() {
        assert!(footer_hint("").contains("Ctrl+P/N"));
        assert!(footer_hint("2+2").contains("copies the result"));
        assert!(footer_hint(">ls").contains("terminal"));
        assert!(footer_hint("www.x.org").contains("opens the link"));
        assert!(footer_hint("lock").contains("activates"));
    }

    #[test]
    fn empty_state_hint_only_when_nothing_can_be_listed() {
        assert_eq!(
            empty_state_hint("", 0, 0),
            Some("Type to search apps, files, or math")
        );
        assert_eq!(empty_state_hint("  ", 0, 0), Some("Type to search apps, files, or math"));
        assert_eq!(empty_state_hint("", 1, 0), None);
        assert_eq!(empty_state_hint("", 0, 1), None);
        assert_eq!(empty_state_hint("fi", 0, 0), None);
    }
}
