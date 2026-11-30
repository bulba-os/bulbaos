use crate::model::{Meta, RepoEntry, RepoTrust, State};
use crate::repo::arch_compatible;
use crate::vercmp::{split_dep, vercmp};
use anyhow::{bail, Result};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub struct Solver<'a> {
    pub entries: &'a [RepoEntry],
    pub state: &'a State,
    pub arch: &'a str,
}

fn version_satisfies(version: &str, op: &str, want: &str) -> bool {
    let cmp = vercmp(version, want);
    match op {
        ">=" => cmp != Ordering::Less,
        "<=" => cmp != Ordering::Greater,
        ">" => cmp == Ordering::Greater,
        "<" => cmp == Ordering::Less,
        "=" => cmp == Ordering::Equal,
        _ => false,
    }
}

fn satisfies(meta: &Meta, name: &str, constraint: Option<(&str, &str)>) -> bool {
    if meta.name == name {
        return constraint.is_none_or(|(op, want)| version_satisfies(&meta.version, op, want));
    }
    for provided in &meta.provides {
        let (provided_name, version) = split_dep(provided);
        if provided_name != name {
            continue;
        }
        return match (constraint, version) {
            (None, _) => true,
            (Some((op, want)), Some((_, version))) => version_satisfies(&version, op, want),
            (Some(_), None) => false,
        };
    }
    false
}

impl<'a> Solver<'a> {
    fn candidates(&self, name: &str, constraint: Option<(&str, &str)>) -> Vec<&'a RepoEntry> {
        let mut candidates: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| {
                arch_compatible(&entry.meta.arch, self.arch)
                    && satisfies(&entry.meta, name, constraint)
            })
            .collect();
        candidates.sort_by(|a, b| {
            b.trust
                .unwrap_or(RepoTrust::Local)
                .rank()
                .cmp(&a.trust.unwrap_or(RepoTrust::Local).rank())
                .then_with(|| vercmp(&b.meta.version, &a.meta.version))
                .then_with(|| a.repo.cmp(&b.repo))
        });
        candidates
    }

    pub fn best(&self, name: &str, constraint: Option<(&str, &str)>) -> Option<&'a RepoEntry> {
        self.candidates(name, constraint).into_iter().next()
    }

    pub fn plan_install(&self, reqs: &[String]) -> Result<Vec<RepoEntry>> {
        let mut selected = BTreeMap::new();
        for req in reqs {
            self.resolve(req, &mut selected, &mut HashSet::new())?;
        }
        let reachable = self.reachable(reqs, &selected)?;
        self.validate_conflicts(&reachable)?;
        self.validate_installed_dependencies(&reachable)?;
        Ok(self.order(reqs, &reachable))
    }

    fn resolve(
        &self,
        req: &str,
        selected: &mut BTreeMap<String, RepoEntry>,
        visiting: &mut HashSet<String>,
    ) -> Result<()> {
        let (name, constraint) = split_dep(req);
        let constraint = constraint
            .as_ref()
            .map(|(op, version)| (op.as_str(), version.as_str()));
        if selected
            .values()
            .any(|entry| satisfies(&entry.meta, &name, constraint))
            || self.state.packages.values().any(|inst| {
                arch_compatible(&inst.meta.arch, self.arch)
                    && satisfies(&inst.meta, &name, constraint)
            })
        {
            return Ok(());
        }
        if !visiting.insert(name.clone()) {
            bail!("dependency cycle does not satisfy {req}");
        }
        for candidate in self.candidates(&name, constraint) {
            let mut branch = selected.clone();
            branch.insert(candidate.meta.name.clone(), candidate.clone());
            let mut branch_visiting = visiting.clone();
            let mut valid = true;
            for dep in &candidate.meta.deps {
                if self
                    .resolve(dep, &mut branch, &mut branch_visiting)
                    .is_err()
                {
                    valid = false;
                    break;
                }
            }
            if valid {
                *selected = branch;
                visiting.remove(&name);
                return Ok(());
            }
        }
        visiting.remove(&name);
        bail!("package not found or constraints cannot be satisfied: {req}")
    }

    fn reachable(
        &self,
        reqs: &[String],
        selected: &BTreeMap<String, RepoEntry>,
    ) -> Result<BTreeMap<String, RepoEntry>> {
        let mut out = BTreeMap::new();
        for req in reqs {
            self.visit_reachable(req, selected, &mut out, &mut HashSet::new())?;
        }
        Ok(out)
    }

    fn visit_reachable(
        &self,
        req: &str,
        selected: &BTreeMap<String, RepoEntry>,
        out: &mut BTreeMap<String, RepoEntry>,
        visiting: &mut HashSet<String>,
    ) -> Result<()> {
        let (name, constraint) = split_dep(req);
        let constraint = constraint
            .as_ref()
            .map(|(op, version)| (op.as_str(), version.as_str()));
        let Some(entry) = selected
            .values()
            .find(|entry| satisfies(&entry.meta, &name, constraint))
        else {
            if self.state.packages.values().any(|inst| {
                arch_compatible(&inst.meta.arch, self.arch)
                    && satisfies(&inst.meta, &name, constraint)
            }) {
                return Ok(());
            }
            bail!("resolved dependency is missing: {req}");
        };
        if !visiting.insert(entry.meta.name.clone()) {
            return Ok(());
        }
        out.insert(entry.meta.name.clone(), entry.clone());
        for dep in &entry.meta.deps {
            self.visit_reachable(dep, selected, out, visiting)?;
        }
        visiting.remove(&entry.meta.name);
        Ok(())
    }

    fn validate_conflicts(&self, selected: &BTreeMap<String, RepoEntry>) -> Result<()> {
        for entry in selected.values() {
            for installed in self.state.packages.values() {
                if selected.contains_key(&installed.meta.name) {
                    continue;
                }
                if Self::conflicts(&entry.meta, &installed.meta) {
                    bail!("{} conflicts with {}", entry.meta.name, installed.meta.name);
                }
            }
            for other in selected.values() {
                if entry.meta.name != other.meta.name && Self::conflicts(&entry.meta, &other.meta) {
                    bail!("{} conflicts with {}", entry.meta.name, other.meta.name);
                }
            }
        }
        Ok(())
    }

    fn conflicts(a: &Meta, b: &Meta) -> bool {
        a.conflicts.iter().any(|dep| {
            let (name, constraint) = split_dep(dep);
            let constraint = constraint
                .as_ref()
                .map(|(op, version)| (op.as_str(), version.as_str()));
            satisfies(b, &name, constraint)
        }) || b.conflicts.iter().any(|dep| {
            let (name, constraint) = split_dep(dep);
            let constraint = constraint
                .as_ref()
                .map(|(op, version)| (op.as_str(), version.as_str()));
            satisfies(a, &name, constraint)
        })
    }

    fn validate_installed_dependencies(
        &self,
        selected: &BTreeMap<String, RepoEntry>,
    ) -> Result<()> {
        for (name, installed) in &self.state.packages {
            if selected.contains_key(name) || !arch_compatible(&installed.meta.arch, self.arch) {
                continue;
            }
            for dep in &installed.meta.deps {
                let (dep_name, constraint) = split_dep(dep);
                let constraint = constraint
                    .as_ref()
                    .map(|(op, version)| (op.as_str(), version.as_str()));
                let satisfied = selected
                    .values()
                    .any(|entry| satisfies(&entry.meta, &dep_name, constraint))
                    || self.state.packages.values().any(|inst| {
                        !selected.contains_key(&inst.meta.name)
                            && arch_compatible(&inst.meta.arch, self.arch)
                            && satisfies(&inst.meta, &dep_name, constraint)
                    });
                if !satisfied {
                    bail!("installed {name} depends on {dep}");
                }
            }
        }
        Ok(())
    }

    fn order(&self, reqs: &[String], selected: &BTreeMap<String, RepoEntry>) -> Vec<RepoEntry> {
        let mut out = Vec::new();
        let mut done = HashSet::new();
        for req in reqs {
            self.order_req(req, selected, &mut done, &mut out);
        }
        out
    }

    fn order_req(
        &self,
        req: &str,
        selected: &BTreeMap<String, RepoEntry>,
        done: &mut HashSet<String>,
        out: &mut Vec<RepoEntry>,
    ) {
        let (name, constraint) = split_dep(req);
        let constraint = constraint
            .as_ref()
            .map(|(op, version)| (op.as_str(), version.as_str()));
        let Some(entry) = selected
            .values()
            .find(|entry| satisfies(&entry.meta, &name, constraint))
        else {
            return;
        };
        if !done.insert(entry.meta.name.clone()) {
            return;
        }
        for dep in &entry.meta.deps {
            self.order_req(dep, selected, done, out);
        }
        out.push(entry.clone());
    }

    pub fn plan_remove(&self, names: &[String]) -> Result<Vec<String>> {
        let remove: BTreeSet<String> = names.iter().cloned().collect();
        for name in names {
            if self.state.get(name).is_none() {
                bail!("not installed: {name}");
            }
        }
        for (name, installed) in &self.state.packages {
            if remove.contains(name) {
                continue;
            }
            for dep in &installed.meta.deps {
                let (dep_name, constraint) = split_dep(dep);
                let constraint = constraint
                    .as_ref()
                    .map(|(op, version)| (op.as_str(), version.as_str()));
                let remaining_provider = self.state.packages.values().any(|inst| {
                    !remove.contains(&inst.meta.name)
                        && satisfies(&inst.meta, &dep_name, constraint)
                });
                if !remaining_provider {
                    bail!("{name} depends on {dep}; remove it first");
                }
            }
        }
        Ok(remove.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Installed, Meta, RepoTrust};

    fn entry(name: &str, version: &str, trust: RepoTrust) -> RepoEntry {
        RepoEntry {
            meta: Meta {
                name: name.into(),
                version: version.into(),
                arch: "x86_64".into(),
                ..Default::default()
            },
            file: format!("{name}-{version}.bulb"),
            size: 0,
            blake3: "00".repeat(32),
            repo: name.into(),
            trust: Some(trust),
        }
    }

    fn installed(meta: Meta) -> Installed {
        Installed {
            meta,
            files: Vec::new(),
            explicit: false,
        }
    }

    #[test]
    fn multiple_constraints_select_a_compatible_version() {
        let entries = [
            entry("foo", "1.0", RepoTrust::Official),
            entry("foo", "2.0", RepoTrust::Official),
        ];
        let state = State::default();
        let plan = Solver {
            entries: &entries,
            state: &state,
            arch: "x86_64",
        }
        .plan_install(&["foo>=1".into(), "foo<2".into()])
        .unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].meta.version, "1.0");
    }

    #[test]
    fn versioned_provider_uses_the_provided_version() {
        let mut provider = entry("bar", "0.5", RepoTrust::Official);
        provider.meta.provides = vec!["foo=2.0".into()];
        let entries = [provider];
        let state = State::default();
        let plan = Solver {
            entries: &entries,
            state: &state,
            arch: "x86_64",
        }
        .plan_install(&["foo>=2.0".into()])
        .unwrap();
        assert_eq!(plan[0].meta.name, "bar");
    }

    #[test]
    fn official_repository_wins_same_version_tie() {
        let entries = [
            entry("foo", "1.0", RepoTrust::Community),
            entry("foo", "1.0", RepoTrust::Official),
        ];
        let state = State::default();
        let plan = Solver {
            entries: &entries,
            state: &state,
            arch: "x86_64",
        }
        .plan_install(&["foo".into()])
        .unwrap();
        assert_eq!(plan[0].trust, Some(RepoTrust::Official));
    }

    #[test]
    fn installed_provider_satisfies_virtual_dependency() {
        let mut provider = Meta {
            name: "bar".into(),
            version: "1.0".into(),
            arch: "x86_64".into(),
            ..Default::default()
        };
        provider.provides = vec!["foo=2.0".into()];
        let mut state = State::default();
        state.insert(installed(provider));
        let plan = Solver {
            entries: &[],
            state: &state,
            arch: "x86_64",
        }
        .plan_install(&["foo>=2.0".into()])
        .unwrap();
        assert!(plan.is_empty());
    }

    #[test]
    fn incompatible_installed_package_does_not_satisfy_dependencies() {
        let mut state = State::default();
        state.insert(installed(Meta {
            name: "foreign".into(),
            version: "1.0".into(),
            arch: "aarch64".into(),
            provides: vec!["foo=1.0".into()],
            ..Default::default()
        }));
        let err = Solver {
            entries: &[],
            state: &state,
            arch: "x86_64",
        }
        .plan_install(&["foo".into()])
        .unwrap_err();
        assert!(err.to_string().contains("package not found"));
    }

    #[test]
    fn removing_provider_checks_virtual_dependencies() {
        let mut provider = Meta {
            name: "bar".into(),
            version: "1.0".into(),
            ..Default::default()
        };
        provider.provides = vec!["foo=1.0".into()];
        let mut app = Meta {
            name: "app".into(),
            version: "1.0".into(),
            ..Default::default()
        };
        app.deps = vec!["foo>=1.0".into()];
        let mut state = State::default();
        state.insert(installed(provider));
        state.insert(installed(app));
        let err = Solver {
            entries: &[],
            state: &state,
            arch: "x86_64",
        }
        .plan_remove(&["bar".into()])
        .unwrap_err();
        assert!(err.to_string().contains("app depends on foo"));
    }
}
