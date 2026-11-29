use crate::db;
use crate::model::{Installed, RepoEntry, RepoTrust, State};
use crate::pkg;
use crate::repo::Repo;
use crate::resolve::Solver;
use crate::util::sha256_file;
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct InstallPolicy {
    pub allow_community: bool,
    pub allow_local: bool,
}

pub struct Installer<'a> {
    pub root: PathBuf,
    pub state: State,
    pub entries: &'a [RepoEntry],
    pub repos: &'a [Repo],
    pub insecure: bool,
    pub policy: InstallPolicy,
}

impl<'a> Installer<'a> {
    pub fn new(
        root: &Path,
        entries: &'a [RepoEntry],
        repos: &'a [Repo],
        insecure: bool,
    ) -> Result<Self> {
        Self::new_with_policy(root, entries, repos, insecure, InstallPolicy::default())
    }

    pub fn new_with_policy(
        root: &Path,
        entries: &'a [RepoEntry],
        repos: &'a [Repo],
        insecure: bool,
        policy: InstallPolicy,
    ) -> Result<Self> {
        Ok(Self {
            root: root.to_path_buf(),
            state: db::load(root)?,
            entries,
            repos,
            insecure,
            policy,
        })
    }

    pub fn plan(&self, reqs: &[String]) -> Result<Vec<RepoEntry>> {
        Solver {
            entries: self.entries,
            state: &self.state,
        }
        .plan_install(reqs)
    }

    pub fn install(&mut self, reqs: &[String], explicit: bool) -> Result<Vec<RepoEntry>> {
        let plan = self.plan(reqs)?;
        if plan.is_empty() {
            return Ok(vec![]);
        }
        self.ensure_allowed(&plan, std::io::IsTerminal::is_terminal(&std::io::stdin()))?;
        // Preflight: fetch and verify every package before touching the root.
        let mut prepared = Vec::new();
        for e in &plan {
            let path = crate::repo::download(&self.root, self.repos, e, self.insecure)?;
            let manifest = pkg::read_manifest(&path)?;
            prepared.push((e.clone(), path, manifest));
        }
        self.commit(prepared, reqs, explicit)
    }

    pub fn install_file(&mut self, path: &Path, explicit: bool) -> Result<Vec<RepoEntry>> {
        if path.file_name().is_some_and(|n| n == "PKGBUILD") {
            bail!("PKGBUILD is unsupported by policy; use a native recipe with `bulb build recipe.toml`");
        }
        if !self.policy.allow_local {
            bail!("local package {} requires --allow-local", path.display());
        }
        let converted_dir = match crate::convert::detect(path) {
            crate::convert::Kind::Unknown
                if path.extension().and_then(|e| e.to_str()) == Some("bulb") =>
            {
                None
            }
            crate::convert::Kind::Unknown => {
                bail!(
                    "unsupported local package format: {}; use a native .bulb, .deb, .rpm, .pkg.tar.*, or .apk file",
                    path.display()
                )
            }
            _ => Some(tempfile::tempdir()?),
        };
        let native = if let Some(dir) = &converted_dir {
            let out = dir.path().join("package.bulb");
            crate::convert::convert(path, &out)?;
            out
        } else {
            path.to_path_buf()
        };
        let meta = pkg::read_meta(&native)?;
        let manifest = pkg::read_manifest(&native)?;
        let (blake3, size) = sha256_file(&native)?;
        let entry = RepoEntry {
            meta,
            file: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            size,
            blake3,
            repo: format!("local:{}", path.display()),
            trust: Some(RepoTrust::Local),
        };
        self.ensure_allowed(std::slice::from_ref(&entry), false)?;
        let reqs = vec![entry.meta.name.clone()];
        self.commit(vec![(entry, native, manifest)], &reqs, explicit)
    }

    fn ensure_allowed(&self, entries: &[RepoEntry], interactive: bool) -> Result<()> {
        let mut community = Vec::new();
        for e in entries {
            match e.trust {
                Some(RepoTrust::Official | RepoTrust::Verified) => {}
                Some(RepoTrust::Community) => {
                    println!(
                        "WARNING: {} {} is community-built (repository: {}).",
                        e.meta.name, e.meta.version, e.repo
                    );
                    community.push(e);
                }
                Some(RepoTrust::Local) if self.policy.allow_local => {}
                Some(RepoTrust::Local) => {
                    bail!("local package {} requires --allow-local", e.meta.name)
                }
                None => bail!("refusing {}: repository trust is unknown", e.meta.name),
            }
        }
        if community.is_empty() || self.policy.allow_community {
            return Ok(());
        }
        if !interactive {
            bail!("community-built packages require --allow-community or interactive confirmation");
        }
        println!(
            "Install {} community-built package(s)? [y/N]",
            community.len()
        );
        use std::io::Write;
        print!("> ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            Ok(())
        } else {
            bail!("community package install cancelled")
        }
    }

    fn commit(
        &mut self,
        prepared: Vec<(RepoEntry, PathBuf, crate::model::Manifest)>,
        reqs: &[String],
        explicit: bool,
    ) -> Result<Vec<RepoEntry>> {
        let owners = self.state.owners();
        for (e, _, manifest) in &prepared {
            for f in &manifest.files {
                if let Some(owner) = owners.get(&f.path) {
                    if owner != &e.meta.name {
                        bail!("{}: file {} is owned by {owner}", e.meta.name, f.path);
                    }
                }
            }
        }
        let explicit_names: HashSet<String> =
            reqs.iter().map(|r| crate::vercmp::split_dep(r).0).collect();
        let mut done = Vec::new();
        for (e, path, _) in prepared {
            let (meta, manifest) = pkg::extract_package(&path, &self.root)?;
            let is_explicit = explicit && explicit_names.contains(&meta.name);
            self.state.insert(Installed {
                meta,
                files: manifest.files,
                explicit: is_explicit,
            });
            db::save(&self.root, &self.state)?;
            done.push(e);
        }
        Ok(done)
    }

    pub fn adopt(&mut self, names: &[String]) -> Result<Vec<String>> {
        for name in names {
            let e = Solver {
                entries: self.entries,
                state: &self.state,
            }
            .best(name, None)
            .ok_or_else(|| anyhow::anyhow!("package not found in repo: {name}"))?
            .clone();
            let path = crate::repo::download(&self.root, self.repos, &e, self.insecure)?;
            let manifest = pkg::read_manifest(&path)?;
            for f in &manifest.files {
                if f.kind == "dir" {
                    continue;
                }
                let p = self.root.join(&f.path);
                if !p.exists() && fs::symlink_metadata(&p).is_err() {
                    bail!("{}: {} is missing from the root", e.meta.name, f.path);
                }
                if f.kind == "file" {
                    let (h, n) = sha256_file(&p)?;
                    if h != f.blake3 || n != f.size {
                        bail!("{}: {} does not match the package", e.meta.name, f.path);
                    }
                }
            }
            self.state.insert(Installed {
                meta: e.meta.clone(),
                files: manifest.files,
                explicit: false,
            });
        }
        db::save(&self.root, &self.state)?;
        Ok(names.to_vec())
    }

    pub fn remove(&mut self, names: &[String]) -> Result<Vec<String>> {
        let order = Solver {
            entries: self.entries,
            state: &self.state,
        }
        .plan_remove(names)?;
        let owners = self.state.owners();
        for name in order.iter().rev() {
            let Some(inst) = self.state.get(name).cloned() else {
                continue;
            };
            for f in inst.files.iter().rev() {
                let shared = owners.get(&f.path).map(|o| o != name).unwrap_or(false);
                if shared {
                    continue;
                }
                let p = self.root.join(&f.path);
                match f.kind.as_str() {
                    "file" | "symlink" | "hardlink" => {
                        let _ = fs::remove_file(&p);
                    }
                    "dir" => {
                        let _ = fs::remove_dir(&p);
                    }
                    _ => {}
                }
            }
            self.state.remove(name);
            db::save(&self.root, &self.state)?;
        }
        Ok(order)
    }

    pub fn verify(&self) -> Result<(usize, usize)> {
        let mut bad = 0;
        let mut total = 0;
        for inst in self.state.packages.values() {
            for f in &inst.files {
                total += 1;
                let p = self.root.join(&f.path);
                match f.kind.as_str() {
                    "symlink" => match fs::read_link(&p) {
                        Ok(t) if t.to_string_lossy() == f.link => {}
                        _ => bad += 1,
                    },
                    "hardlink" => {
                        let src = self.root.join(&f.link);
                        let same = fs::metadata(&p).ok().map(|m| m.ino())
                            == fs::metadata(&src).ok().map(|m| m.ino());
                        if !same {
                            bad += 1;
                        }
                    }
                    _ => match sha256_file(&p) {
                        Ok((h, n)) if h == f.blake3 && n == f.size => {}
                        _ => bad += 1,
                    },
                }
            }
        }
        Ok((bad, total))
    }

    pub fn files(&self, name: &str) -> Result<Vec<String>> {
        let inst = self.state.get(name).context("not installed")?;
        Ok(inst.files.iter().map(|f| f.path.clone()).collect())
    }

    pub fn owners(&self) -> BTreeMap<String, String> {
        self.state.owners()
    }

    pub fn explicit_set(&self) -> HashSet<String> {
        self.state
            .packages
            .iter()
            .filter(|(_, v)| v.explicit)
            .map(|(k, _)| k.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, trust: Option<RepoTrust>) -> RepoEntry {
        RepoEntry {
            meta: crate::model::Meta {
                name: name.into(),
                version: "1.0".into(),
                ..Default::default()
            },
            file: format!("{name}.bulb"),
            size: 0,
            blake3: String::new(),
            repo: "test".into(),
            trust,
        }
    }

    fn installer(root: &Path, policy: InstallPolicy) -> Installer<'static> {
        Installer::new_with_policy(root, &[], &[], false, policy).unwrap()
    }

    #[test]
    fn official_and_verified_are_allowed_by_default() {
        let tmp = tempfile::tempdir().unwrap();
        let inst = installer(tmp.path(), InstallPolicy::default());
        inst.ensure_allowed(
            &[
                entry("official", Some(RepoTrust::Official)),
                entry("verified", Some(RepoTrust::Verified)),
            ],
            false,
        )
        .unwrap();
    }

    #[test]
    fn community_needs_flag_or_confirmation() {
        let tmp = tempfile::tempdir().unwrap();
        let inst = installer(tmp.path(), InstallPolicy::default());
        let err = inst
            .ensure_allowed(&[entry("community", Some(RepoTrust::Community))], false)
            .unwrap_err();
        assert!(err.to_string().contains("--allow-community"));

        let inst = installer(
            tmp.path(),
            InstallPolicy {
                allow_community: true,
                ..Default::default()
            },
        );
        inst.ensure_allowed(&[entry("community", Some(RepoTrust::Community))], false)
            .unwrap();
    }

    #[test]
    fn local_and_unknown_trust_fail_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let inst = installer(tmp.path(), InstallPolicy::default());
        let err = inst
            .ensure_allowed(&[entry("local", Some(RepoTrust::Local))], false)
            .unwrap_err();
        assert!(err.to_string().contains("--allow-local"));
        assert!(inst
            .ensure_allowed(&[entry("unknown", None)], false)
            .is_err());

        let inst = installer(
            tmp.path(),
            InstallPolicy {
                allow_local: true,
                ..Default::default()
            },
        );
        inst.ensure_allowed(&[entry("local", Some(RepoTrust::Local))], false)
            .unwrap();
    }
}
