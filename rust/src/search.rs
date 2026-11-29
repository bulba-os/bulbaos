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
    let name = norm(&e.meta.name);
    let desc = norm(&e.meta.desc);
    let provides = norm(&e.meta.provides.join(" "));
    let mut s = 0;

    s = s.max(token_score(q, &name, 6000));
    s = s.max(token_score(q, &provides, 4500));

    // Typo tolerance on the package name and on each name token.
    let dist = strsim::damerau_levenshtein(q, &name);
    if dist <= 3 {
        s = s.max(4200 - dist as i32 * 700);
    }
    for tok in name.split(' ') {
        let d = strsim::damerau_levenshtein(q, tok);
        if d <= 2 {
            s = s.max(4000 - d as i32 * 800);
        }
    }
    let jw = (strsim::jaro_winkler(q, &name) * 2500.0) as i32;
    s = s.max(jw);
    if !desc.is_empty() {
        s = s.max(token_score(q, &desc, 1200));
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

pub fn search(entries: &[RepoEntry], state: &State, query: &str) -> Vec<Hit> {
    let q = norm(query);
    if q.is_empty() {
        return vec![];
    }
    let mut hits: Vec<Hit> = entries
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

    fn e(name: &str, desc: &str) -> RepoEntry {
        RepoEntry {
            meta: crate::model::Meta {
                name: name.into(),
                version: "1.0".into(),
                desc: desc.into(),
                provides: vec![],
                ..Default::default()
            },
            file: format!("{name}.bulb"),
            size: 0,
            blake3: String::new(),
            repo: String::new(),
            trust: None,
        }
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
