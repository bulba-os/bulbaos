use std::cmp::Ordering;

/// Compare versions the way package managers do: numeric segments numerically,
/// text segments lexically, and separators ignored. `1.0-1` > `1.0`.
pub fn vercmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.chars().peekable();
    let mut bi = b.chars().peekable();
    loop {
        let ac = ai.peek().copied();
        let bc = bi.peek().copied();
        if ac.is_none() && bc.is_none() {
            return Ordering::Equal;
        }
        let ad = ac.map(|c| c.is_ascii_digit()).unwrap_or(false);
        let bd = bc.map(|c| c.is_ascii_digit()).unwrap_or(false);
        if ad && bd {
            let mut an = String::new();
            while let Some(c) = ai.peek().copied() {
                if !c.is_ascii_digit() {
                    break;
                }
                an.push(c);
                ai.next();
            }
            let mut bn = String::new();
            while let Some(c) = bi.peek().copied() {
                if !c.is_ascii_digit() {
                    break;
                }
                bn.push(c);
                bi.next();
            }
            let an = an.trim_start_matches('0');
            let bn = bn.trim_start_matches('0');
            match an.len().cmp(&bn.len()).then_with(|| an.cmp(bn)) {
                Ordering::Equal => {}
                other => return other,
            }
            continue;
        }
        match (ac, bc) {
            (None, _) => {
                if bd {
                    return Ordering::Less;
                }
                return Ordering::Less;
            }
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let xd = x.is_ascii_digit();
                let yd = y.is_ascii_digit();
                if xd != yd {
                    return if xd {
                        Ordering::Greater
                    } else {
                        Ordering::Less
                    };
                }
                if x != y {
                    return x.cmp(&y);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// Split a dependency string into name and optional `op version`.
pub fn split_dep(dep: &str) -> (String, Option<(String, String)>) {
    for (i, _) in dep.char_indices() {
        let rest = &dep[i..];
        for op in [">=", "<=", "==", ">", "<", "="] {
            if let Some(v) = rest.strip_prefix(op) {
                let name = dep[..i].trim().to_string();
                if name.is_empty() {
                    continue;
                }
                let ver = v.trim().to_string();
                if ver.is_empty() {
                    continue;
                }
                let op = if op == "==" { "=" } else { op }.to_string();
                return (name, Some((op, ver)));
            }
        }
    }
    (dep.trim().to_string(), None)
}

pub fn dep_satisfied(dep: &str, name: &str, version: &str) -> bool {
    let (dname, cons) = split_dep(dep);
    if dname != name {
        return false;
    }
    match cons {
        None => true,
        Some((op, want)) => {
            let c = vercmp(version, &want);
            match op.as_str() {
                ">=" => c != Ordering::Less,
                "<=" => c != Ordering::Greater,
                ">" => c == Ordering::Greater,
                "<" => c == Ordering::Less,
                "=" => c == Ordering::Equal,
                _ => true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(vercmp("1.0", "1.0"), Ordering::Equal);
        assert_eq!(vercmp("1.0-2", "1.0-1"), Ordering::Greater);
        assert_eq!(vercmp("1.10", "1.9"), Ordering::Greater);
        assert_eq!(vercmp("2.0", "10.0"), Ordering::Less);
        assert_eq!(
            vercmp("18446744073709551616", "18446744073709551615"),
            Ordering::Greater
        );
        assert_eq!(vercmp("0002", "2"), Ordering::Equal);
        assert!(dep_satisfied("libfoo>=1.0", "libfoo", "1.2"));
        assert!(!dep_satisfied("libfoo>=2.0", "libfoo", "1.2"));
    }
}
