use crate::model::{RepoEntry, State};
use std::cmp::Ordering;

/// Cyrillic → Latin so `дискорд` finds `discord`.
fn translit(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let r = match c.to_ascii_lowercase() {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "g",
            'д' => "d",
            'е' | 'ё' => "e",
            'ж' => "zh",
            'з' => "z",
            'и' | 'й' => "i",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "h",
            'ц' => "ts",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "sch",
            'ъ' | 'ь' => "",
            'ы' => "y",
            'э' => "e",
            'ю' => "yu",
            'я' => "ya",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(r);
    }
    out
}

pub fn norm(s: &str) -> String {
    translit(&s.to_lowercase())
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub entry: RepoEntry,
    pub score: i32,
    pub installed: bool,
}

fn token_score(q: &str, field: &str, base: i32) -> i32 {
    if field == q {
        return base + 800;
    }
    if field.starts_with(q) {
        return base + 500 - (field.len() as i32).min(400);
    }
    if field.contains(q) {
        return base + 250;
    }
    let mut best = 0;
    for token in field.split(' ') {
        if token == q {
            best = best.max(base + 300);
        } else if token.starts_with(q) {
            best = best.max(base + 150);
        }
    }
    best
}

pub fn score_one(q: &str, e: &RepoEntry) -> i32 {
    score_normed(
        q,
        &norm(&e.meta.name),
        &norm(&e.meta.desc),
        &norm(&e.meta.provides.join(" ")),
    )
}

/// Scoring body over already-normalized fields.
fn score_normed(q: &str, name: &str, desc: &str, provides: &str) -> i32 {
    let mut s = 0;

    s = s.max(token_score(q, name, 6000));
    s = s.max(token_score(q, provides, 4500));

    // Typo tolerance on the package name and on each name token.
    let dist = strsim::damerau_levenshtein(q, name);
    if dist <= 3 {
        s = s.max(4200 - dist as i32 * 700);
    }
    for tok in name.split(' ') {
        let d = strsim::damerau_levenshtein(q, tok);
        if d <= 2 {
            s = s.max(4000 - d as i32 * 800);
        }
    }
    let jw = (strsim::jaro_winkler(q, name) * 2500.0) as i32;
    s = s.max(jw);
    if !desc.is_empty() {
        s = s.max(token_score(q, desc, 1200));
    }
    // Multi-word query: every word must appear somewhere.
    let words: Vec<&str> = q.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() > 1 {
        let hay = format!("{name} {desc} {provides}");
        if !words.iter().all(|w| hay.contains(w)) {
            s /= 4;
        } else {
            s += 600;
        }
    }
    s
}

/// Character-presence mask: one bit per low 7 bits of a code point.
/// Collisions only add bits, so "no shared bit" still proves "no shared
/// character" and the filter never drops a possible match.
fn char_mask(s: &str) -> u128 {
    s.chars().fold(0, |m, c| m | 1u128 << (c as u32 & 127))
}

/// Normalized fields and cheap shape data for one package.
struct Row<'a> {
    entry: &'a RepoEntry,
    name: String,
    desc: String,
    provides: String,
    /// Character lengths (DL bounds are in characters, not bytes).
    name_len: usize,
    name_token_lens: Vec<usize>,
    name_chars: u128,
}

/// Per-query shape data, computed once per search.
struct Probe<'a> {
    text: &'a str,
    /// Character length (not bytes): edit-distance bounds are in characters.
    len: usize,
    chars: u128,
}

impl<'a> Probe<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            len: text.chars().count(),
            chars: char_mask(text),
        }
    }
}

/// Precomputed package view: each entry is normalized once per search.
pub struct SearchIndex<'a> {
    rows: Vec<Row<'a>>,
}

impl<'a> SearchIndex<'a> {
    pub fn new(entries: &'a [RepoEntry]) -> Self {
        let rows = entries
            .iter()
            .map(|entry| {
                let name = norm(&entry.meta.name);
                let desc = norm(&entry.meta.desc);
                let provides = norm(&entry.meta.provides.join(" "));
                let name_len = name.chars().count();
                let name_token_lens = name.split(' ').map(|t| t.chars().count()).collect();
                let name_chars = char_mask(&name);
                Row {
                    entry,
                    name,
                    desc,
                    provides,
                    name_len,
                    name_token_lens,
                    name_chars,
                }
            })
            .collect();
        Self { rows }
    }

    /// Same hits as `search`, scoring only rows the prefilter cannot rule out.
    pub fn search(&self, state: &State, query: &str) -> Vec<Hit> {
        let q = norm(query);
        if q.is_empty() {
            return vec![];
        }
        let probe = Probe::new(&q);
        let hits = self
            .rows
            .iter()
            .filter(|r| may_hit(r, &probe))
            .filter_map(|r| {
                let s = score_normed(&q, &r.name, &r.desc, &r.provides);
                if s <= 0 {
                    return None;
                }
                Some(Hit {
                    entry: r.entry.clone(),
                    score: s,
                    installed: state.get(&r.entry.meta.name).is_some(),
                })
            })
            .collect();
        finish(hits)
    }
}

/// Conservative superset test: `false` means `score_one(q, entry)` is
/// provably `<= 0`, so the row can be skipped without changing results.
///
/// Every positive term of the score implies one of these gates:
///
/// 1. Substring: a positive `token_score` needs `field.contains(q)` for
///    name, provides or desc (equality, prefix, contains and token
///    equality/prefix all imply it).
/// 2. Name edit distance: `damerau_levenshtein(q, name) <= 3` is only
///    scored when `|q.len - name.len| <= 3`, because one edit changes the
///    length by at most one and a transposition by none.
/// 3. Token edit distance: the same bound with `<= 2` per name token.
/// 4. Jaro-Winkler: it is 0 unless at least one character matches, and a
///    match needs equal characters, so q and name must share a character.
///    The Winkler prefix bonus only adds to Jaro, and a shared prefix
///    already implies a shared character.
/// 5. Multi-word bonus: when every word of q occurs in a field, the score
///    gets `+600` and is positive even if every term above scored 0.
///
/// The `/= 4` multi-word penalty only lowers a score, so it needs no gate.
fn may_hit(row: &Row, p: &Probe) -> bool {
    // Cheapest gate first: with Jaro-Winkler in the score, any shared
    // character with the name already keeps a hit, which is the common case.
    if p.chars & row.name_chars != 0 {
        return true;
    }
    if row.name.contains(p.text) || row.desc.contains(p.text) || row.provides.contains(p.text) {
        return true;
    }
    if p.text
        .split(' ')
        .all(|w| row.name.contains(w) || row.desc.contains(w) || row.provides.contains(w))
    {
        return true;
    }
    if p.len.abs_diff(row.name_len) <= 3 {
        return true;
    }
    row.name_token_lens
        .iter()
        .any(|&len| p.len.abs_diff(len) <= 2)
}

fn finish(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| {
                let an = a.entry.meta.name.len();
                let bn = b.entry.meta.name.len();
                an.cmp(&bn)
            })
            .then_with(|| a.entry.meta.name.cmp(&b.entry.meta.name))
            .then_with(|| crate::vercmp::vercmp(&b.entry.meta.version, &a.entry.meta.version))
    });
    // Keep one (newest) entry per package name.
    let mut seen = std::collections::HashSet::new();
    hits.retain(|h| seen.insert(h.entry.meta.name.clone()));
    hits.truncate(25);
    hits
}

/// Ranked hits for `query`; builds the index for this call.
pub fn search(entries: &[RepoEntry], state: &State, query: &str) -> Vec<Hit> {
    SearchIndex::new(entries).search(state, query)
}

/// Pick the best exact-name match, if any.
pub fn exact<'a>(hits: &'a [Hit], query: &str) -> Option<&'a Hit> {
    let q = norm(query);
    hits.iter().find(|h| norm(&h.entry.meta.name) == q)
}

#[allow(dead_code)]
pub fn cmp_score(a: &Hit, b: &Hit) -> Ordering {
    b.score.cmp(&a.score)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Installed, Meta};

    fn entry(name: &str, version: &str, desc: &str, provides: &[&str]) -> RepoEntry {
        RepoEntry {
            meta: Meta {
                name: name.into(),
                version: version.into(),
                desc: desc.into(),
                provides: provides.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            file: format!("{name}-{version}.bulb"),
            size: 0,
            blake3: String::new(),
            repo: String::new(),
            trust: None,
        }
    }

    fn e(name: &str, desc: &str) -> RepoEntry {
        entry(name, "1.0", desc, &[])
    }

    /// Fixed fixture, 60 packages: duplicate names, unicode, provides,
    /// empty descriptions, long and one-token names.
    fn fixture() -> Vec<RepoEntry> {
        let rows: &[(&str, &str, &str, &[&str])] = &[
            ("discord", "0.0.61", "chat for gamers", &[]),
            ("discord", "0.0.60", "chat for gamers", &[]),
            ("firefox", "120.0", "web browser", &[]),
            ("firefox-esr", "115.0", "web browser extended", &[]),
            ("chromium", "120.0", "web browser", &[]),
            ("chrome", "120.0", "web browser", &[]),
            ("lib-foo", "1.2", "foo library", &["libfoo.so", "foo"]),
            ("lib-bar", "1.2", "bar library", &["libbar.so"]),
            ("foo-bar", "2.0", "toolbar", &["foo", "bar"]),
            ("foo", "1.0", "foo tool", &[]),
            ("bar", "1.0", "bar tool", &[]),
            ("python3", "3.12", "python interpreter", &["python"]),
            ("python", "3.11", "python interpreter", &["python3"]),
            ("python-requests", "2.31", "http client", &["requests"]),
            ("rust", "1.75", "systems language", &["cargo", "rustc"]),
            ("cargo", "1.75", "rust package manager", &[]),
            ("gcc", "13", "c compiler", &[]),
            ("clang", "17", "c compiler llvm", &[]),
            ("vim", "9", "text editor", &[]),
            ("neovim", "0.9", "text editor improved", &["nvim", "vim"]),
            ("emacs", "29", "text editor extensible", &[]),
            ("nano", "7", "small text editor", &[]),
            ("git", "2.43", "version control", &[]),
            ("curl", "8.5", "http client", &["libcurl"]),
            ("wget", "1.21", "http downloader", &[]),
            ("openssl", "3.2", "tls library", &["libssl", "libcrypto"]),
            ("sqlite", "3.44", "embedded database", &["libsqlite3"]),
            ("postgres", "16", "sql database", &[]),
            ("redis", "7", "key value store", &[]),
            ("nginx", "1.25", "web server", &[]),
            ("apache-httpd", "2.4", "web server", &["httpd"]),
            ("htop", "3", "process viewer", &[]),
            ("btop", "1.2", "process viewer fancy", &[]),
            ("top", "4", "process viewer basic", &[]),
            ("ripgrep", "14", "fast grep", &["rg"]),
            ("grep", "3.11", "text search", &[]),
            ("sed", "4.9", "stream editor", &[]),
            ("awk", "5", "text processing", &[]),
            ("jq", "1.7", "json processor", &[]),
            ("yq", "4", "yaml processor", &[]),
            ("ffmpeg", "6", "media converter", &["ffplay"]),
            ("imagemagick", "7", "image tools", &["convert", "magick"]),
            ("gimp", "2.10", "image editor", &[]),
            ("inkscape", "1.3", "vector editor", &[]),
            ("blender", "4", "3d editor", &[]),
            ("libreoffice", "7", "office suite", &[]),
            ("thunderbird", "115", "mail client", &[]),
            ("transmission", "4", "torrent client", &[]),
            ("mpv", "0.37", "media player", &[]),
            ("vlc", "3.0", "media player", &[]),
            ("rsync", "3.2", "file sync", &[]),
            ("tar", "1.35", "archive tool", &[]),
            ("zstd", "1.5", "compression", &["libzstd"]),
            ("xz", "5.4", "compression", &[]),
            ("zlib", "1.3", "compression library", &[]),
            ("cafe-tool", "1.0", "café ünïcode helper", &[]),
            ("café", "1.0", "coffee shop app", &[]),
            ("дискорд", "1.0", "мессенджер", &[]),
            ("naïve", "1.0", "naïve bayes", &[]),
            (
                "super-long-package-name-with-many-parts",
                "1.0",
                "a very long package name to test length bounds",
                &[],
            ),
        ];
        rows.iter().map(|&(n, v, d, p)| entry(n, v, d, p)).collect()
    }

    fn queries() -> &'static [&'static str] {
        &[
            // exact names
            "discord",
            "firefox",
            "python3",
            "git",
            "café",
            "дискорд",
            "naïve",
            "vim",
            // prefixes
            "disc",
            "fire",
            "py",
            "chr",
            "lib",
            "z",
            "ht",
            // contains in name, desc or provides
            "browser",
            "editor",
            "compression",
            "http",
            "web server",
            "process viewer",
            "libfoo",
            "cargo",
            "nvim",
            "libssl",
            "rg",
            // case mixed
            "Discord",
            "FIREFOX",
            "PyThOn",
            "LIB-FOO",
            "ДИСКОРД",
            "Café",
            // typos: edit 1, edit 2, transpositions
            "discrod",
            "firefx",
            "chromum",
            "pythn",
            "gti",
            "dscord",
            "frefox",
            "chorme",
            "pythno",
            "psthone",
            // multi word
            "discord chat",
            "web browser",
            "text editor",
            "python interpreter",
            "foo bar",
            "sql database",
            "media player",
            // empty, punctuation, whitespace
            "",
            "   ",
            "---",
            "!!!",
            "  discord  ",
            // unicode fragments, long and no-match queries
            "диск",
            "ж",
            "caf",
            "super-long-package-name-extra",
            "qqq",
            "12345",
            "a",
            "e",
            "zz",
        ]
    }

    /// The pre-index scoring path: score every entry, then rank.
    fn reference_search(entries: &[RepoEntry], state: &State, query: &str) -> Vec<Hit> {
        let q = norm(query);
        if q.is_empty() {
            return vec![];
        }
        let hits = entries
            .iter()
            .filter_map(|e| {
                let s = score_one(&q, e);
                if s <= 0 {
                    return None;
                }
                Some(Hit {
                    entry: e.clone(),
                    score: s,
                    installed: state.get(&e.meta.name).is_some(),
                })
            })
            .collect();
        finish(hits)
    }

    #[test]
    fn prefilter_equivalence_table() {
        let packages = fixture();
        assert!(
            packages.len() >= 50,
            "fixture must hold at least 50 packages"
        );
        let mut state = State::default();
        for name in ["discord", "firefox", "python3", "git"] {
            state.insert(Installed {
                meta: Meta {
                    name: name.into(),
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        let index = SearchIndex::new(&packages);
        let key = |h: &Hit| {
            (
                h.entry.meta.name.clone(),
                h.entry.meta.version.clone(),
                h.score,
                h.installed,
            )
        };
        let mut total = 0;
        for &q in queries() {
            let old: Vec<_> = reference_search(&packages, &state, q)
                .iter()
                .map(key)
                .collect();
            let new: Vec<_> = index.search(&state, q).iter().map(key).collect();
            assert_eq!(old, new, "query {q:?}");
            total += new.len();
        }
        assert!(total > 100, "query corpus produced only {total} hits");
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    fn rand_str(rng: &mut Rng, alphabet: &[char], max: usize) -> String {
        let len = rng.below(max + 1);
        (0..len)
            .map(|_| alphabet[rng.below(alphabet.len())])
            .collect()
    }

    #[test]
    fn prefilter_bounds_property() {
        let alphabet: Vec<char> = "abcdefgh xy-éж".chars().collect();
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let mut positives = 0;
        for _ in 0..3000 {
            let name = rand_str(&mut rng, &alphabet, 14);
            let desc = rand_str(&mut rng, &alphabet, 20);
            let provides = rand_str(&mut rng, &alphabet, 12);
            let source = match rng.below(3) {
                0 => &name,
                1 => &desc,
                _ => &provides,
            };
            let mut q = if rng.below(2) == 0 {
                let cut = rng.below(source.chars().count() + 1);
                source.chars().take(cut).collect::<String>()
            } else {
                rand_str(&mut rng, &alphabet, 10)
            };
            if rng.below(2) == 0 {
                q.push(alphabet[rng.below(alphabet.len())]);
            }
            let q = norm(&q);
            if q.is_empty() {
                continue;
            }
            let provides: Vec<&str> = provides.split(' ').filter(|s| !s.is_empty()).collect();
            let e = entry(&name, "1.0", &desc, &provides);
            let old = score_one(&q, &e);
            if old > 0 {
                positives += 1;
                let index = SearchIndex::new(std::slice::from_ref(&e));
                assert!(
                    may_hit(&index.rows[0], &Probe::new(&q)),
                    "prefilter dropped a hit: q={q:?} name={name:?} desc={desc:?} provides={provides:?} old={old}"
                );
            }
        }
        assert!(
            positives >= 200,
            "property test is vacuous: {positives} positive cases"
        );
    }

    /// The bounds the prefilter relies on, checked against strsim directly.
    #[test]
    fn metric_bounds_hold() {
        let alphabet: Vec<char> = "abcde éж-".chars().collect();
        let mut rng = Rng(0xDEAD_BEEF_CAFE_F00D);
        for _ in 0..500 {
            let a = norm(&rand_str(&mut rng, &alphabet, 20));
            let b = norm(&rand_str(&mut rng, &alphabet, 20));
            let (al, bl) = (a.chars().count(), b.chars().count());
            let dl = strsim::damerau_levenshtein(&a, &b);
            assert!(
                dl >= al.abs_diff(bl),
                "DL({a:?}, {b:?}) = {dl} breaks the length bound"
            );
            // strsim defines JW("", "") = 1; may_hit is only ever called
            // with a non-empty query, so that case is out of scope here.
            if char_mask(&a) & char_mask(&b) == 0 && !(a.is_empty() && b.is_empty()) {
                assert_eq!(
                    strsim::jaro_winkler(&a, &b),
                    0.0,
                    "JW({a:?}, {b:?}) is non-zero without a shared character"
                );
            }
        }
    }

    /// Each gate is load-bearing: these cases score positive with only one
    /// gate able to keep them.
    #[test]
    fn prefilter_gates_keep_their_hits() {
        // Only the description substring scores.
        let e = entry("zzzzzzzzzzzz qqqqqqqqq", "1.0", "needle here", &[]);
        let q = norm("needle");
        assert!(score_one(&q, &e) > 0);
        assert!(may_hit(
            &SearchIndex::new(std::slice::from_ref(&e)).rows[0],
            &Probe::new(&q)
        ));

        // Only the provides substring scores.
        let e = entry("zzzzzzzzzzzz qqqqqqqqq", "1.0", "", &["needlex"]);
        assert!(score_one(&q, &e) > 0);
        assert!(may_hit(
            &SearchIndex::new(std::slice::from_ref(&e)).rows[0],
            &Probe::new(&q)
        ));

        // Only Jaro-Winkler scores: shared characters, no substring, lengths apart.
        let e = entry("axxxxxxxxxxxbc", "1.0", "", &[]);
        let q = norm("abc");
        assert!(score_one(&q, &e) > 0);
        assert!(may_hit(
            &SearchIndex::new(std::slice::from_ref(&e)).rows[0],
            &Probe::new(&q)
        ));

        // Only the multi-word +600 bonus scores: every word is present but
        // no field contains the query, no shared character with the name and
        // the lengths are far apart.
        let e = entry("zzzzzzzzzz", "1.0", "bb aa", &[]);
        let q = norm("aa bb");
        assert_eq!(score_one(&q, &e), 600);
        assert!(may_hit(
            &SearchIndex::new(std::slice::from_ref(&e)).rows[0],
            &Probe::new(&q)
        ));
    }

    #[test]
    #[ignore = "manual timing; run with --ignored --nocapture"]
    fn prefilter_timing_manual() {
        use std::time::Instant;
        let base = fixture();
        let big: Vec<RepoEntry> = (0..2000)
            .map(|i| {
                let mut e = base[i % base.len()].clone();
                e.meta.name = format!("{}-{i}", e.meta.name);
                e
            })
            .collect();
        let state = State::default();
        let qs = queries();
        let rounds = 10;

        let t = Instant::now();
        let mut old_hits = 0;
        for _ in 0..rounds {
            for &q in qs {
                old_hits += reference_search(&big, &state, q).len();
            }
        }
        let old = t.elapsed();

        let t = Instant::now();
        let mut new_hits = 0;
        for _ in 0..rounds {
            for &q in qs {
                new_hits += search(&big, &state, q).len();
            }
        }
        let new = t.elapsed();

        let index = SearchIndex::new(&big);
        let t = Instant::now();
        let mut held_hits = 0;
        for _ in 0..rounds {
            for &q in qs {
                held_hits += index.search(&state, q).len();
            }
        }
        let held = t.elapsed();

        let kept: usize = qs
            .iter()
            .map(|q| {
                let q = norm(q);
                let probe = Probe::new(&q);
                index.rows.iter().filter(|r| may_hit(r, &probe)).count()
            })
            .sum();
        assert_eq!(old_hits, new_hits);
        assert_eq!(old_hits, held_hits);
        println!("prefilter keeps {kept} of {} rows", qs.len() * big.len());
        println!("old (score every entry):  {old:?}");
        println!("new (index per call):     {new:?}");
        println!("new (index held):        {held:?}");
        println!("hits: {old_hits}");
    }

    #[test]
    fn fuzzy_and_cyrillic() {
        let v = vec![e("discord", "chat for gamers"), e("firefox", "web browser")];
        let st = State::default();
        let h = search(&v, &st, "discrod");
        assert_eq!(h[0].entry.meta.name, "discord");
        let h = search(&v, &st, "дискорд");
        assert_eq!(h[0].entry.meta.name, "discord");
        let h = search(&v, &st, "browser");
        assert_eq!(h[0].entry.meta.name, "firefox");
    }
}
