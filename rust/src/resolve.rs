use crate::model::{RepoEntry, State};
use crate::vercmp::{dep_satisfied, split_dep, vercmp};
use anyhow::{bail, Result};
use std::collections::{BTreeSet, HashSet};

pub struct Solver<'a> {
    pub entries: &'a [RepoEntry],
    pub state: &'a State,
}

impl<'a> Solver<'a> {
    pub fn best(&self, name: &str, constraint: Option<(&str, &str)>) -> Option<&'a RepoEntry> {
        let mut cands: Vec<&RepoEntry> = self
            .entries
            .iter()
            .filter(|e| e.meta.name == name || e.meta.provides.iter().any(|p| split_dep(p).0 == name))
            .collect();
        if let Some((op, ver)) = constraint {
            cands.retain(|e| {
                let c = vercmp(&e.meta.version, ver);
                match op {
                    ">=" => c != std::cmp::Ordering::Less,
                    "<=" => c != std::cmp::Ordering::Greater,
                    ">" => c == std::cmp::Ordering::Greater,
                    "<" => c == std::cmp::Ordering::Less,
                    "=" => c == std::cmp::Ordering::Equal,
                    _ => true,
                }
            });
        }
        cands.sort_by(|a, b| vercmp(&b.meta.version, &a.meta.version));
        cands.into_iter().next()
    }

    pub fn plan_install(&self, reqs: &[String]) -> Result<Vec<RepoEntry>> {
        let mut out: Vec<RepoEntry> = Vec::new();
        let mut names: HashSet<String> = HashSet::new();
        let mut visiting: HashSet<String> = HashSet::new();
        for r in reqs {
            self.walk(r, &mut out, &mut names, &mut visiting)?;
        }
        Ok(out)
    }

    fn walk(
        &self,
        req: &str,
        out: &mut Vec<RepoEntry>,
        names: &mut HashSet<String>,
        visiting: &mut HashSet<String>,
    ) -> Result<()> {
        let (name, cons) = split_dep(req);
        if names.contains(&name) {
            return Ok(());
        }
        if let Some(inst) = self.state.get(&name) {
            if cons
                .as_ref()
                .map(|(op, v)| dep_satisfied(&format!("{name}{op}{v}"), &inst.meta.name, &inst.meta.version))
                .unwrap_or(true)
            {
                return Ok(());
            }
        }
        if !visiting.insert(name.clone()) {
            return Ok(());
        }
        let c = cons.as_ref().map(|(o, v)| (o.as_str(), v.as_str()));
        let e = self
            .best(&name, c)
            .ok_or_else(|| anyhow::anyhow!("package not found: {req}"))?;
        if e.meta.name != name {
            // provided by another package; use its real name
            if names.contains(&e.meta.name) {
                return Ok(());
            }
        }
        names.insert(e.meta.name.clone());
        for dep in &e.meta.deps {
            self.walk(dep, out, names, visiting)?;
        }
        for conf in &e.meta.conflicts {
            let (cname, _) = split_dep(conf);
            if self.state.get(&cname).is_some() || names.contains(&cname) {
                bail!("{} conflicts with {cname}", e.meta.name);
            }
        }
        out.push(e.clone());
        visiting.remove(&name);
        Ok(())
    }

    pub fn plan_remove(&self, names: &[String]) -> Result<Vec<String>> {
        let remove: BTreeSet<String> = names.iter().cloned().collect();
        for n in names {
            if self.state.get(n).is_none() {
                bail!("not installed: {n}");
            }
        }
        let mut changed = true;
        while changed {
            changed = false;
            for (pname, inst) in &self.state.packages {
                if remove.contains(pname) {
                    continue;
                }
                for dep in &inst.meta.deps {
                    let (dname, _) = split_dep(dep);
                    if remove.contains(&dname) {
                        bail!("{pname} depends on {dname}; remove it first or with --force");
                    }
                }
            }
        }
        Ok(remove.into_iter().collect())
    }
}
