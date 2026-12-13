use crate::db;
use crate::model::{Installed, Manifest, Meta, RepoEntry, RepoTrust, State};
use crate::pkg;
use crate::repo::Repo;
use crate::resolve::Solver;
use crate::util::sha256_file;
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct InstallPolicy {
    pub allow_community: bool,
    pub allow_local: bool,
}

impl InstallPolicy {
    pub fn ensure_trust<'a>(
        &self,
        entries: impl IntoIterator<Item = (&'a str, &'a str, Option<RepoTrust>)>,
        interactive: bool,
    ) -> Result<()> {
        let mut community = Vec::new();
        for (name, source, trust) in entries {
            match trust {
                Some(RepoTrust::Official | RepoTrust::Verified) => {}
                Some(RepoTrust::Community) => community.push((name, source)),
                Some(RepoTrust::Local) if self.allow_local => {}
                Some(RepoTrust::Local) => {
                    bail!("local package or recipe {name} requires --allow-local")
                }
                None => bail!("refusing {name}: repository trust is unknown"),
            }
        }
        if community.is_empty() || self.allow_community {
            return Ok(());
        }
        for (name, source) in &community {
            println!("WARNING: {name} is community-built (repository: {source}).");
        }
        if !interactive {
            bail!("community-built packages or recipes require --allow-community or interactive confirmation");
        }
        println!(
            "Install or build {} community-built item(s)? [y/N]",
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
            bail!("community package or recipe install cancelled")
        }
    }
}

fn journal_path(root: &Path) -> PathBuf {
    root.join("var/lib/bulb/tx/journal.json")
}

fn pending_state_path(root: &Path) -> PathBuf {
    root.join("var/lib/bulb/tx/pending-state.json")
}

/// Reconcile a crashed transaction with the db before either is trusted.
///
/// Ordering invariant (commit/remove): the next state is written durably to
/// the pending file BEFORE tx.commit() clears the journal, and the pending
/// file is removed only after db::save() succeeds. So at startup:
/// - journal present: the tx never committed; roll its files back and
///   discard any pending state. state.json (pre-tx) is authoritative.
///   The pending removal is durable BEFORE recover(): recover deletes
///   the journal internally, so removing pending afterwards would let a
///   cut between them promote the pending state over rolled-back files
///   on the next startup. Pending-first means a cut during recover still
///   finds the journal and re-runs recover with no pending to promote.
/// - journal absent but pending present: the tx committed but the db save
///   did not finish; promote the pending state before db::load.
/// - neither: state.json is authoritative as-is.
pub fn reconcile_startup(root: &Path) -> Result<()> {
    if journal_path(root).exists() {
        remove_pending_state(root).context("discard pending state before transaction recovery")?;
        let recovered = pkg::recover(root)?;
        if recovered > 0 {
            eprintln!("bulb: rolled back an interrupted transaction ({recovered} paths)");
        }
        return Ok(());
    }
    let pending = pending_state_path(root);
    if !pending.exists() {
        return Ok(());
    }
    let data =
        fs::read(&pending).with_context(|| format!("read pending state {}", pending.display()))?;
    let state: State = serde_json::from_slice(&data)
        .with_context(|| format!("parse pending state {}", pending.display()))?;
    db::save(root, &state)?;
    if let Some(parent) = db::state_path(root).parent() {
        crate::util::sync_dir(parent)?;
    }
    remove_pending_state(root)?;
    eprintln!("bulb: recovered committed transaction state from pending db save");
    Ok(())
}

fn write_pending_state(root: &Path, state: &State) -> Result<()> {
    let pending = pending_state_path(root);
    let data = serde_json::to_vec_pretty(state)?;
    crate::util::atomic_write(&pending, &data)?;
    // atomic_write syncs the file only; the pending entry must be durable
    // before tx.commit() clears the journal.
    // Residual (accepted in this partition): a panic unwinding between
    // this write and tx.commit() runs Transaction's Drop rollback, which
    // clears the journal while the pending file remains, so the next
    // startup would promote it over rolled-back files. Release builds
    // set panic = "abort" (Cargo.toml), aborting with the journal intact
    // instead; unwind builds keep this window. No Drop redesign here.
    if let Some(parent) = pending.parent() {
        crate::util::sync_dir(parent)?;
    }
    Ok(())
}

fn remove_pending_state(root: &Path) -> Result<()> {
    let pending = pending_state_path(root);
    match fs::remove_file(&pending) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    if let Some(parent) = pending.parent() {
        crate::util::sync_dir(parent)?;
    }
    Ok(())
}

/// Refuse to start a new transaction/save over a journal left by another
/// (possibly crashed) transaction. Construction via new_with_policy has
/// already reconciled, so a journal here means a long-lived or manually
/// built Installer outlived a crash; restart to recover instead of
/// clobbering the journal in Transaction::new.
fn ensure_no_journal(root: &Path) -> Result<()> {
    if journal_path(root).exists() {
        bail!(
            "interrupted transaction journal present at {}; restart bulb to recover before modifying the system",
            journal_path(root).display()
        );
    }
    Ok(())
}

/// Read meta.json and manifest.json from one decompression pass.
///
/// Both entries sit at the front of a .bulb, so the zstd stream stops as
/// soon as they are found and the payload is never decoded. Callers keep
/// their own validation, matching the separate pkg::read_meta and
/// pkg::read_manifest readers this replaces.
fn read_package_metadata(path: &Path) -> Result<(Meta, Manifest)> {
    let f = fs::File::open(path)?;
    let dec = zstd::Decoder::new(f)?;
    let mut tar = tar::Archive::new(dec);
    let mut meta: Option<Meta> = None;
    let mut manifest: Option<Manifest> = None;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let name = entry.path()?.to_string_lossy().to_string();
        match name.as_str() {
            "meta.json" if meta.is_none() => {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                meta = Some(serde_json::from_slice(&bytes).context("bad meta.json")?);
            }
            "manifest.json" if manifest.is_none() => {
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes)?;
                manifest = Some(serde_json::from_slice(&bytes).context("bad manifest.json")?);
            }
            _ => {}
        }
        if meta.is_some() && manifest.is_some() {
            break;
        }
    }
    let meta = meta.with_context(|| format!("{}: meta.json not found", path.display()))?;
    let manifest =
        manifest.with_context(|| format!("{}: manifest.json not found", path.display()))?;
    Ok((meta, manifest))
}

pub struct Installer<'a> {
    pub root: PathBuf,
    pub state: State,
    pub entries: &'a [RepoEntry],
    pub repos: &'a [Repo],
    pub arch: String,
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
        let arch = crate::repo::target_arch(repos)?;
        reconcile_startup(root)?;
        Ok(Self {
            root: root.to_path_buf(),
            state: db::load(root)?,
            entries,
            repos,
            arch,
            insecure,
            policy,
        })
    }

    pub fn plan(&self, reqs: &[String]) -> Result<Vec<RepoEntry>> {
        Solver {
            entries: self.entries,
            state: &self.state,
            arch: &self.arch,
        }
        .plan_install(reqs)
    }

    /// Installed packages that have a newer version in the enabled repositories.
    /// Returns (name, installed version, available version).
    pub fn upgrade_candidates(&self) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        for (name, installed) in &self.state.packages {
            let best = self
                .entries
                .iter()
                .filter(|entry| &entry.meta.name == name)
                .filter(|entry| {
                    self.arch.is_empty()
                        || entry.meta.arch.is_empty()
                        || entry.meta.arch == self.arch
                })
                .max_by(|a, b| crate::vercmp::vercmp(&a.meta.version, &b.meta.version));
            if let Some(entry) = best {
                if crate::vercmp::vercmp(&entry.meta.version, &installed.meta.version)
                    == std::cmp::Ordering::Greater
                {
                    out.push((
                        name.clone(),
                        installed.meta.version.clone(),
                        entry.meta.version.clone(),
                    ));
                }
            }
        }
        out.sort();
        out
    }

    /// Upgrade every installed package that has a newer repository version.
    pub fn upgrade(&mut self, dry_run: bool) -> Result<Vec<(String, String, String)>> {
        let candidates = self.upgrade_candidates();
        if dry_run || candidates.is_empty() {
            return Ok(candidates);
        }
        let names: Vec<String> = candidates.iter().map(|(name, _, _)| name.clone()).collect();
        self.install(&names, true)?;
        Ok(candidates)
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
            prepared.push(self.prepare(e)?);
        }
        self.commit(prepared, reqs, explicit)
    }

    fn prepare(&self, entry: &RepoEntry) -> Result<(RepoEntry, PathBuf, crate::model::Manifest)> {
        let path = crate::repo::download(&self.root, self.repos, entry, self.insecure)?;
        let (meta, manifest) = read_package_metadata(&path)?;
        pkg::validate_meta(&meta)?;
        pkg::validate_manifest(&manifest)?;
        if meta.name != entry.meta.name
            || meta.version != entry.meta.version
            || meta.arch != entry.meta.arch
        {
            bail!(
                "package identity mismatch: index has {} {} {}, archive has {} {} {}",
                entry.meta.name,
                entry.meta.version,
                entry.meta.arch,
                meta.name,
                meta.version,
                meta.arch
            );
        }
        Ok((entry.clone(), path, manifest))
    }

    pub fn install_file(&mut self, path: &Path, explicit: bool) -> Result<Vec<RepoEntry>> {
        self.install_files(std::slice::from_ref(&path.to_path_buf()), explicit)
    }

    pub fn install_files(&mut self, paths: &[PathBuf], explicit: bool) -> Result<Vec<RepoEntry>> {
        if !self.policy.allow_local {
            bail!("local packages require --allow-local");
        }
        let mut local = Vec::new();
        let mut converted_dirs = Vec::new();
        let mut names = HashSet::new();
        for path in paths {
            let (entry, native, manifest, converted) = self.prepare_file(path)?;
            if !names.insert(entry.meta.name.clone()) {
                bail!("duplicate local package: {}", entry.meta.name);
            }
            if let Some(dir) = converted {
                converted_dirs.push(dir);
            }
            local.push((entry, native, manifest));
        }
        let dependencies: Vec<String> = local
            .iter()
            .flat_map(|(entry, _, _)| entry.meta.deps.iter().cloned())
            .collect();
        let dependencies = self.plan(&dependencies)?;
        let mut allowed = dependencies.clone();
        allowed.extend(local.iter().map(|(entry, _, _)| entry.clone()));
        self.ensure_allowed(&allowed, false)?;
        let mut prepared = Vec::new();
        for dependency in &dependencies {
            prepared.push(self.prepare(dependency)?);
        }
        let reqs: Vec<String> = local
            .iter()
            .map(|(entry, _, _)| entry.meta.name.clone())
            .collect();
        prepared.extend(local);
        self.commit(prepared, &reqs, explicit)
    }

    pub fn install_combined(
        &mut self,
        paths: &[PathBuf],
        requirements: &[String],
        explicit: bool,
    ) -> Result<Vec<RepoEntry>> {
        if !paths.is_empty() && !self.policy.allow_local {
            bail!("local packages require --allow-local");
        }
        let mut local = Vec::new();
        let mut converted_dirs = Vec::new();
        let mut names = HashSet::new();
        for path in paths {
            let (entry, native, manifest, converted) = self.prepare_file(path)?;
            if !names.insert(entry.meta.name.clone()) {
                bail!("duplicate local package: {}", entry.meta.name);
            }
            if let Some(dir) = converted {
                converted_dirs.push(dir);
            }
            local.push((entry, native, manifest));
        }
        let mut requested: Vec<String> = local
            .iter()
            .flat_map(|(entry, _, _)| entry.meta.deps.iter().cloned())
            .collect();
        requested.extend(requirements.iter().cloned());
        let dependencies = self.plan(&requested)?;
        for dependency in &dependencies {
            if !names.insert(dependency.meta.name.clone()) {
                bail!(
                    "package {} was requested both locally and from a repository",
                    dependency.meta.name
                );
            }
        }
        let mut allowed = dependencies.clone();
        allowed.extend(local.iter().map(|(entry, _, _)| entry.clone()));
        self.ensure_allowed(
            &allowed,
            std::io::IsTerminal::is_terminal(&std::io::stdin()),
        )?;
        let mut prepared = Vec::new();
        for dependency in &dependencies {
            prepared.push(self.prepare(dependency)?);
        }
        let mut reqs: Vec<String> = local
            .iter()
            .map(|(entry, _, _)| entry.meta.name.clone())
            .collect();
        reqs.extend(requirements.iter().cloned());
        prepared.extend(local);
        self.commit(prepared, &reqs, explicit)
    }

    fn prepare_file(
        &self,
        path: &Path,
    ) -> Result<(
        RepoEntry,
        PathBuf,
        crate::model::Manifest,
        Option<tempfile::TempDir>,
    )> {
        if path.file_name().is_some_and(|n| n == "PKGBUILD") {
            bail!("PKGBUILD is unsupported by policy; use a native recipe with `bulb build recipe.toml`");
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
                );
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
        let (meta, manifest) = read_package_metadata(&native)?;
        pkg::validate_meta(&meta)?;
        if !crate::repo::arch_compatible(&meta.arch, &self.arch) {
            anyhow::bail!(
                "package {} architecture {} is incompatible with {}",
                meta.name,
                meta.arch,
                self.arch
            );
        }
        pkg::validate_manifest(&manifest)?;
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
        Ok((entry, native, manifest, converted_dir))
    }

    fn ensure_allowed(&self, entries: &[RepoEntry], interactive: bool) -> Result<()> {
        self.policy.ensure_trust(
            entries
                .iter()
                .map(|e| (e.meta.name.as_str(), e.repo.as_str(), e.trust)),
            interactive,
        )
    }

    fn commit(
        &mut self,
        prepared: Vec<(RepoEntry, PathBuf, crate::model::Manifest)>,
        reqs: &[String],
        explicit: bool,
    ) -> Result<Vec<RepoEntry>> {
        ensure_no_journal(&self.root)?;
        let owners = self.state.owners();
        let mut claimed = owners.clone();
        for (e, _, manifest) in &prepared {
            pkg::validate_manifest(manifest)?;
            for f in &manifest.files {
                if let Some(owner) = claimed.get(&f.path) {
                    if owner != &e.meta.name && f.kind != "dir" {
                        bail!("{}: file {} is owned by {owner}", e.meta.name, f.path);
                    }
                }
                claimed.insert(f.path.clone(), e.meta.name.clone());
            }
        }
        let explicit_names: HashSet<String> =
            reqs.iter().map(|r| crate::vercmp::split_dep(r).0).collect();
        let mut tx = pkg::Transaction::new(&self.root)?;
        let mut next_state = self.state.clone();
        let mut done = Vec::new();
        let result = (|| -> Result<()> {
            for (e, path, manifest) in prepared {
                if let Some(previous) = self.state.get(&e.meta.name) {
                    let current_paths: HashSet<&str> = manifest
                        .files
                        .iter()
                        .map(|file| file.path.as_str())
                        .collect();
                    for stale in previous.files.iter().rev() {
                        if current_paths.contains(stale.path.as_str())
                            || self.state.owned_by_other(&e.meta.name, &stale.path)
                        {
                            continue;
                        }
                        let path = crate::util::checked_path(&self.root, &stale.path)?;
                        let metadata = match fs::symlink_metadata(&path) {
                            Ok(metadata) => metadata,
                            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                            Err(error) => return Err(error.into()),
                        };
                        if stale.kind == "dir"
                            && metadata.is_dir()
                            && fs::read_dir(&path)?.next().is_some()
                        {
                            bail!(
                                "{}: stale directory {} is not empty",
                                e.meta.name,
                                stale.path
                            );
                        }
                        tx.prepare_remove(&stale.path, &stale.kind)?;
                    }
                }
                let (meta, manifest) = pkg::extract_package_with_transaction(&path, &mut tx)?;
                if meta.name != e.meta.name
                    || meta.version != e.meta.version
                    || meta.arch != e.meta.arch
                {
                    bail!(
                        "package identity mismatch: index has {} {} {}, archive has {} {} {}",
                        e.meta.name,
                        e.meta.version,
                        e.meta.arch,
                        meta.name,
                        meta.version,
                        meta.arch
                    );
                }
                let is_explicit = explicit && explicit_names.contains(&meta.name);
                next_state.insert(Installed {
                    meta,
                    files: manifest.files,
                    explicit: is_explicit,
                });
                done.push(e);
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.finish_transaction(tx, next_state)?;
                Ok(done)
            }
            Err(e) => {
                if let Err(rollback) = tx.rollback() {
                    bail!("{e:#}; rollback failed: {rollback:#}");
                }
                let _ = remove_pending_state(&self.root);
                Err(e)
            }
        }
    }

    /// Commit `tx`, then save the db. The pending next-state is durable
    /// before the journal is cleared, so a power cut after commit but
    /// before/during the db save reconciles to the new state on next
    /// startup instead of silently trusting the stale db; a cut before
    /// the journal clears rolls files back and discards the pending
    /// state (see reconcile_startup). On any failure before tx.commit()
    /// the tx rolls back and the db is never saved.
    fn finish_transaction(&mut self, tx: pkg::Transaction, next_state: State) -> Result<()> {
        if let Err(e) = write_pending_state(&self.root, &next_state) {
            // Discard pending (durably) BEFORE rollback clears the journal,
            // mirroring reconcile_startup: a cut after the journal clears
            // must not leave a pending state to promote over rolled-back
            // files. If removal itself fails, leak the tx (no Drop
            // rollback) so the journal stays for next-startup recovery.
            if let Err(rm) = remove_pending_state(&self.root) {
                std::mem::forget(tx);
                bail!("{e:#}; removing pending state before rollback failed: {rm:#}; transaction journal preserved for next-startup recovery");
            }
            let mut tx = tx;
            if let Err(rollback) = tx.rollback() {
                bail!("{e:#}; rollback failed: {rollback:#}");
            }
            return Err(e);
        }
        tx.commit().context(
            "transaction commit failed; pending state preserved for next-startup reconciliation",
        )?;
        if let Err(e) = db::save(&self.root, &next_state) {
            bail!(
                "transaction committed but db save failed; pending state at {} will be reconciled on next startup: {e:#}",
                pending_state_path(&self.root).display()
            );
        }
        // db::save syncs the file only; sync its parent dir before the
        // pending marker is removed, mirroring the promotion path in
        // reconcile_startup, so a durable cut cannot resurrect the old db.
        if let Some(parent) = db::state_path(&self.root).parent() {
            crate::util::sync_dir(parent).context(
                "sync state dir after db save; pending state preserved for next-startup reconciliation",
            )?;
        }
        remove_pending_state(&self.root).context("db saved but pending state cleanup failed")?;
        self.state = next_state;
        Ok(())
    }

    pub fn adopt(&mut self, names: &[String]) -> Result<Vec<String>> {
        ensure_no_journal(&self.root)?;
        let mut next_state = self.state.clone();
        for name in names {
            let e = Solver {
                entries: self.entries,
                state: &self.state,
                arch: &self.arch,
            }
            .best(name, None)
            .ok_or_else(|| anyhow::anyhow!("package not found in repo: {name}"))?
            .clone();
            self.ensure_allowed(std::slice::from_ref(&e), false)?;
            let path = crate::repo::download(&self.root, self.repos, &e, self.insecure)?;
            let (meta, manifest) = read_package_metadata(&path)?;
            pkg::validate_meta(&meta)?;
            pkg::validate_manifest(&manifest)?;
            if meta.name != e.meta.name
                || meta.version != e.meta.version
                || meta.arch != e.meta.arch
            {
                bail!("package identity mismatch for {}", e.meta.name);
            }
            let installed = Installed {
                meta: e.meta.clone(),
                files: manifest.files,
                explicit: false,
            };
            if self.verify_installed(&installed) != 0 {
                bail!("{} does not match the package", e.meta.name);
            }
            next_state.insert(installed);
        }
        db::save(&self.root, &next_state)?;
        self.state = next_state;
        Ok(names.to_vec())
    }

    pub fn remove(&mut self, names: &[String]) -> Result<Vec<String>> {
        ensure_no_journal(&self.root)?;
        let order = Solver {
            entries: self.entries,
            state: &self.state,
            arch: &self.arch,
        }
        .plan_remove(names)?;
        let mut tx = pkg::Transaction::new(&self.root)?;
        let mut next_state = self.state.clone();
        let result = (|| -> Result<()> {
            for name in order.iter().rev() {
                let Some(installed) = next_state.get(name).cloned() else {
                    continue;
                };
                for file in installed.files.iter().rev() {
                    if next_state.owned_by_other(name, &file.path) {
                        continue;
                    }
                    let path = crate::util::checked_path(&self.root, &file.path)?;
                    let metadata = match fs::symlink_metadata(&path) {
                        Ok(metadata) => metadata,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(e) => return Err(e.into()),
                    };
                    if file.kind == "dir"
                        && metadata.is_dir()
                        && fs::read_dir(&path)?.next().is_some()
                    {
                        bail!("{}: directory {} is not empty", name, file.path);
                    }
                    tx.prepare_remove(&file.path, &file.kind)?;
                }
                next_state.remove(name);
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.finish_transaction(tx, next_state)?;
                Ok(order)
            }
            Err(e) => {
                if let Err(rollback) = tx.rollback() {
                    bail!("{e:#}; rollback failed: {rollback:#}");
                }
                let _ = remove_pending_state(&self.root);
                Err(e)
            }
        }
    }

    fn verify_installed(&self, installed: &Installed) -> usize {
        let mut bad = 0;
        for file in &installed.files {
            let path = match crate::util::checked_path(&self.root, &file.path) {
                Ok(path) => path,
                Err(_) => {
                    bad += 1;
                    continue;
                }
            };
            match file.kind.as_str() {
                "symlink" => match fs::symlink_metadata(&path) {
                    Ok(metadata) if metadata.file_type().is_symlink() => {
                        match fs::read_link(&path) {
                            Ok(target) if target.to_string_lossy() == file.link => {}
                            _ => bad += 1,
                        }
                    }
                    _ => bad += 1,
                },
                "hardlink" => {
                    let source = match crate::util::checked_path(&self.root, &file.link) {
                        Ok(source) => source,
                        Err(_) => {
                            bad += 1;
                            continue;
                        }
                    };
                    let same = match (fs::symlink_metadata(&path), fs::symlink_metadata(&source)) {
                        (Ok(a), Ok(b)) => {
                            a.file_type().is_file()
                                && b.file_type().is_file()
                                && a.dev() == b.dev()
                                && a.ino() == b.ino()
                        }
                        _ => false,
                    };
                    if !same {
                        bad += 1;
                    }
                }
                "dir" => match fs::symlink_metadata(&path) {
                    Ok(metadata)
                        if metadata.is_dir()
                            && metadata.permissions().mode() & 0o7777 == file.mode & 0o7777 => {}
                    _ => bad += 1,
                },
                "file" => match fs::symlink_metadata(&path) {
                    Ok(metadata)
                        if metadata.file_type().is_file()
                            && metadata.permissions().mode() & 0o7777 == file.mode & 0o7777 =>
                    {
                        match sha256_file(&path) {
                            Ok((hash, size)) if hash == file.blake3 && size == file.size => {}
                            _ => bad += 1,
                        }
                    }
                    _ => bad += 1,
                },
                _ => bad += 1,
            }
        }
        bad
    }

    pub fn verify(&self) -> Result<(usize, usize)> {
        let mut bad = 0;
        let mut total = 0;
        for installed in self.state.packages.values() {
            total += installed.files.len();
            bad += self.verify_installed(installed);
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
                arch: "x86_64".into(),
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
    fn upgrade_detects_newer_repository_version() {
        let tmp = tempfile::tempdir().unwrap();
        let mut inst = installer(tmp.path(), InstallPolicy::default());
        inst.arch = "x86_64".into();

        let mut old = crate::model::Installed::default();
        old.meta.name = "hello".into();
        old.meta.version = "1.0".into();
        old.meta.arch = "x86_64".into();
        inst.state.insert(old);

        let mut newer = entry("hello", Some(RepoTrust::Official));
        newer.meta.version = "1.10".into();
        let mut same = entry("other", Some(RepoTrust::Official));
        same.meta.version = "2.0".into();
        let mut installed_other = crate::model::Installed::default();
        installed_other.meta.name = "other".into();
        installed_other.meta.version = "2.0".into();
        installed_other.meta.arch = "x86_64".into();
        inst.state.insert(installed_other);

        let entries = vec![newer, same];
        inst.entries = Box::leak(entries.into_boxed_slice());

        let candidates = inst.upgrade_candidates();
        assert_eq!(
            candidates,
            vec![("hello".to_string(), "1.0".to_string(), "1.10".to_string())]
        );
        assert!(inst.upgrade(true).unwrap().len() == 1);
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

    fn package(root: &Path, name: &str, rel: &str) -> (RepoEntry, PathBuf, crate::model::Manifest) {
        let stage = root.join("stage").join(name);
        let file = stage.join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"payload").unwrap();
        let meta_path = root.join(format!("{name}.json"));
        let meta = crate::model::Meta {
            name: name.into(),
            version: "1.0".into(),
            arch: "x86_64".into(),
            ..Default::default()
        };
        fs::write(&meta_path, serde_json::to_vec(&meta).unwrap()).unwrap();
        let path = root.join(format!("{name}.bulb"));
        pkg::write_package(&stage, &meta_path, &path).unwrap();
        let manifest = pkg::read_manifest(&path).unwrap();
        (entry(name, Some(RepoTrust::Official)), path, manifest)
    }

    #[test]
    fn single_pass_metadata_matches_separate_readers() {
        let tmp = tempfile::tempdir().unwrap();
        let (_, path, _) = package(tmp.path(), "tool", "usr/bin/tool");
        let (meta, manifest) = read_package_metadata(&path).unwrap();
        assert_eq!(meta, pkg::read_meta(&path).unwrap());
        assert_eq!(manifest, pkg::read_manifest(&path).unwrap());
    }

    #[test]
    fn single_pass_metadata_installs_identical_bytes_to_two_pass() {
        let tmp = tempfile::tempdir().unwrap();
        let (entry, path, _) = package(tmp.path(), "tool", "usr/bin/tool");

        let old_root = tmp.path().join("old-root");
        let mut old = installer(&old_root, InstallPolicy::default());
        old.commit(
            vec![(
                entry.clone(),
                path.clone(),
                pkg::read_manifest(&path).unwrap(),
            )],
            &["tool".into()],
            true,
        )
        .unwrap();

        let new_root = tmp.path().join("new-root");
        let (meta, manifest) = read_package_metadata(&path).unwrap();
        assert_eq!(meta, pkg::read_meta(&path).unwrap());
        let mut new = installer(&new_root, InstallPolicy::default());
        new.commit(vec![(entry, path, manifest)], &["tool".into()], true)
            .unwrap();

        let old_file = old_root.join("usr/bin/tool");
        let new_file = new_root.join("usr/bin/tool");
        assert_eq!(fs::read(&new_file).unwrap(), fs::read(&old_file).unwrap());
        assert_eq!(
            fs::metadata(&new_file).unwrap().permissions().mode(),
            fs::metadata(&old_file).unwrap().permissions().mode()
        );
        assert_eq!(
            serde_json::to_value(&new.state).unwrap(),
            serde_json::to_value(&old.state).unwrap()
        );
    }

    #[test]
    fn resolution_excludes_incompatible_architecture() {
        let tmp = tempfile::tempdir().unwrap();
        let repos = [Repo {
            name: "core".into(),
            url: "file:///missing".into(),
            arch: "x86_64".into(),
            pubkey: None,
            trust: RepoTrust::Official,
            kind: crate::model::RepoKind::Package,
            enabled: true,
            key_fingerprint: None,
        }];
        let mut native = entry("foo", Some(RepoTrust::Official));
        native.meta.arch = "x86_64".into();
        native.repo = "core".into();
        let mut foreign = entry("foo", Some(RepoTrust::Official));
        foreign.meta.version = "2.0".into();
        foreign.meta.arch = "aarch64".into();
        foreign.repo = "core".into();
        let entries = [native, foreign];
        let inst = Installer::new_with_policy(
            tmp.path(),
            &entries,
            &repos,
            false,
            InstallPolicy::default(),
        )
        .unwrap();

        let plan = inst.plan(&["foo".into()]).unwrap();
        assert_eq!(plan[0].meta.version, "1.0");
        let err = inst.plan(&["foo=2.0".into()]).unwrap_err();
        assert!(err.to_string().contains("package not found"));
    }

    #[test]
    fn local_import_rejects_incompatible_architecture() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let stage = tmp.path().join("stage");
        fs::create_dir_all(stage.join("usr/bin")).unwrap();
        fs::write(stage.join("usr/bin/foreign"), b"foreign").unwrap();
        let meta = tmp.path().join("foreign.json");
        fs::write(
            &meta,
            serde_json::to_vec(&crate::model::Meta {
                name: "foreign".into(),
                version: "1.0".into(),
                arch: "aarch64".into(),
                ..Default::default()
            })
            .unwrap(),
        )
        .unwrap();
        let package = tmp.path().join("foreign.bulb");
        pkg::write_package(&stage, &meta, &package).unwrap();
        let repos = [Repo {
            name: "core".into(),
            url: "file:///missing".into(),
            arch: "x86_64".into(),
            pubkey: None,
            trust: RepoTrust::Official,
            kind: crate::model::RepoKind::Package,
            enabled: true,
            key_fingerprint: None,
        }];
        let mut inst = Installer::new_with_policy(
            &root,
            &[],
            &repos,
            false,
            InstallPolicy {
                allow_local: true,
                ..Default::default()
            },
        )
        .unwrap();

        let err = inst.install_files(&[package], true).unwrap_err();
        assert!(err.to_string().contains("architecture"));
        assert!(!root.join("usr/bin/foreign").exists());
    }

    #[test]
    fn multi_package_failure_rolls_back_files_and_state() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(root.join("usr")).unwrap();
        fs::set_permissions(root.join("usr"), fs::Permissions::from_mode(0o711)).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("usr/lib")).unwrap();
        let good = package(tmp.path(), "good", "usr/bin/good");
        let bad = package(tmp.path(), "bad", "usr/lib/bad");
        let mut inst = installer(&root, InstallPolicy::default());

        let err = inst.commit(vec![good, bad], &[], true).unwrap_err();

        assert!(err.to_string().contains("non-directory"));
        assert!(!root.join("usr/bin/good").exists());
        assert!(!outside.join("bad").exists());
        assert_eq!(
            fs::metadata(root.join("usr")).unwrap().permissions().mode() & 0o7777,
            0o711
        );
        assert!(inst.state.get("good").is_none());
        assert!(!db::state_path(&root).exists());
    }

    #[test]
    fn shared_directory_survives_removing_another_owner() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let alpha = package(tmp.path(), "alpha", "usr/share/alpha");
        let beta = package(tmp.path(), "beta", "usr/share/beta");
        let mut inst = installer(&root, InstallPolicy::default());

        inst.commit(vec![alpha], &["alpha".into()], true).unwrap();
        inst.commit(vec![beta], &["beta".into()], true).unwrap();
        inst.remove(&["beta".into()]).unwrap();

        assert!(root.join("usr/share").is_dir());
        assert!(root.join("usr/share/alpha").is_file());
        assert!(!root.join("usr/share/beta").exists());
        assert_eq!(inst.verify().unwrap(), (0, 3));

        inst.remove(&["alpha".into()]).unwrap();
        assert!(!root.join("usr/share").exists());
    }

    #[test]
    fn replacing_package_removes_stale_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        let stale = root.join("usr/bin/stale");
        fs::write(&stale, b"stale").unwrap();
        let replacement = package(tmp.path(), "tool", "usr/bin/new");
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "tool".into(),
                version: "1.0".into(),
                ..Default::default()
            },
            files: vec![crate::model::FileEntry {
                path: "usr/bin/stale".into(),
                kind: "file".into(),
                mode: 0o755,
                size: 5,
                blake3: crate::util::sha256_file(&stale).unwrap().0,
                link: String::new(),
            }],
            explicit: false,
        });

        inst.commit(vec![replacement], &["tool".into()], true)
            .unwrap();
        assert!(!stale.exists());
        assert!(root.join("usr/bin/new").exists());
        assert_eq!(
            inst.state
                .get("tool")
                .unwrap()
                .files
                .iter()
                .filter(|file| file.kind == "file")
                .count(),
            1
        );
    }

    #[test]
    fn upgrade_preserves_user_directory_replacing_stale_manifest_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let stale = root.join("usr/share/stale");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("keep"), b"user data").unwrap();
        let replacement = package(tmp.path(), "tool", "usr/bin/new");
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "tool".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![crate::model::FileEntry {
                path: "usr/share/stale".into(),
                kind: "file".into(),
                mode: 0o644,
                size: 7,
                blake3: "00".repeat(32),
                link: String::new(),
            }],
            explicit: false,
        });

        let err = inst
            .commit(vec![replacement], &["tool".into()], true)
            .unwrap_err();

        assert!(err.to_string().contains("refusing to replace directory"));
        assert_eq!(fs::read(stale.join("keep")).unwrap(), b"user data");
        assert!(!root.join("usr/bin/new").exists());
        assert_eq!(
            inst.state.get("tool").unwrap().files[0].path,
            "usr/share/stale"
        );
    }

    #[test]
    fn local_batch_failure_rolls_back_all_packages() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(root.join("usr")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("usr/lib")).unwrap();
        let good = package(tmp.path(), "good", "usr/bin/good");
        let bad = package(tmp.path(), "bad", "usr/lib/bad");
        let mut inst = installer(
            &root,
            InstallPolicy {
                allow_local: true,
                ..Default::default()
            },
        );

        assert!(inst.install_files(&[good.1, bad.1], true).is_err());
        assert!(!root.join("usr/bin/good").exists());
        assert!(!outside.join("bad").exists());
        assert!(inst.state.packages.is_empty());
    }

    #[test]
    fn verify_checks_file_and_directory_modes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let tool = root.join("usr/bin/tool");
        let dir = root.join("usr/share");
        fs::create_dir_all(tool.parent().unwrap()).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(&tool, b"payload").unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "modes".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![
                crate::model::FileEntry {
                    path: "usr/bin/tool".into(),
                    kind: "file".into(),
                    mode: 0o644,
                    size: 7,
                    blake3: crate::util::sha256_file(&tool).unwrap().0,
                    link: String::new(),
                },
                crate::model::FileEntry {
                    path: "usr/share".into(),
                    kind: "dir".into(),
                    mode: 0o755,
                    size: 0,
                    blake3: String::new(),
                    link: String::new(),
                },
            ],
            explicit: false,
        });

        assert_eq!(inst.verify().unwrap(), (0, 2));
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(inst.verify().unwrap(), (1, 2));
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o644)).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(inst.verify().unwrap(), (1, 2));
    }

    #[test]
    fn verify_reports_missing_hardlink_and_source() {
        let tmp = tempfile::tempdir().unwrap();
        let mut inst = installer(tmp.path(), InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "links".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![
                crate::model::FileEntry {
                    path: "usr/bin/source".into(),
                    kind: "file".into(),
                    mode: 0o755,
                    size: 1,
                    blake3: "00".repeat(32),
                    link: String::new(),
                },
                crate::model::FileEntry {
                    path: "usr/bin/link".into(),
                    kind: "hardlink".into(),
                    mode: 0,
                    size: 0,
                    blake3: String::new(),
                    link: "usr/bin/source".into(),
                },
            ],
            explicit: false,
        });

        assert_eq!(inst.verify().unwrap(), (2, 2));
    }

    #[test]
    fn verify_rejects_hardlink_paths_that_become_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let source = root.join("usr/bin/source");
        let link = root.join("usr/bin/link");
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, b"payload").unwrap();
        fs::hard_link(&source, &link).unwrap();
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "links".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![
                crate::model::FileEntry {
                    path: "usr/bin/source".into(),
                    kind: "file".into(),
                    mode: 0o644,
                    size: 7,
                    blake3: crate::util::sha256_file(&source).unwrap().0,
                    link: String::new(),
                },
                crate::model::FileEntry {
                    path: "usr/bin/link".into(),
                    kind: "hardlink".into(),
                    mode: 0,
                    size: 0,
                    blake3: String::new(),
                    link: "usr/bin/source".into(),
                },
            ],
            explicit: false,
        });

        assert_eq!(inst.verify().unwrap(), (0, 2));
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("source", &link).unwrap();
        assert_eq!(inst.verify().unwrap(), (1, 2));

        fs::remove_file(&link).unwrap();
        fs::hard_link(&source, &link).unwrap();
        fs::remove_file(&source).unwrap();
        std::os::unix::fs::symlink("link", &source).unwrap();
        assert_eq!(inst.verify().unwrap(), (2, 2));
    }

    #[test]
    fn verify_rejects_file_replaced_by_symlink() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        let outside = tmp.path().join("outside");
        fs::write(&outside, b"payload").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("usr/bin/tool")).unwrap();
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "tool".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![crate::model::FileEntry {
                path: "usr/bin/tool".into(),
                kind: "file".into(),
                mode: 0o755,
                size: 7,
                blake3: crate::util::sha256_file(&outside).unwrap().0,
                link: String::new(),
            }],
            explicit: false,
        });
        assert_eq!(inst.verify().unwrap(), (1, 1));
    }

    #[test]
    fn verify_enforces_final_directory_and_symlink_types() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let dir = root.join("usr/share");
        let link = root.join("usr/bin/link");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink("target", &link).unwrap();
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "types".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![
                crate::model::FileEntry {
                    path: "usr/share".into(),
                    kind: "dir".into(),
                    mode: 0o755,
                    size: 0,
                    blake3: String::new(),
                    link: String::new(),
                },
                crate::model::FileEntry {
                    path: "usr/bin/link".into(),
                    kind: "symlink".into(),
                    mode: 0,
                    size: 0,
                    blake3: String::new(),
                    link: "target".into(),
                },
            ],
            explicit: false,
        });

        assert_eq!(inst.verify().unwrap(), (0, 2));
        fs::remove_dir(&dir).unwrap();
        std::os::unix::fs::symlink(&outside, &dir).unwrap();
        assert_eq!(inst.verify().unwrap(), (1, 2));
        fs::remove_file(&dir).unwrap();
        fs::create_dir(&dir).unwrap();
        fs::remove_file(&link).unwrap();
        fs::write(&link, b"not a symlink").unwrap();
        assert_eq!(inst.verify().unwrap(), (1, 2));
    }

    #[test]
    fn remove_preserves_user_directory_replacing_manifest_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let path = root.join("usr/share/tool");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("keep"), b"user data").unwrap();
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "tool".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![crate::model::FileEntry {
                path: "usr/share/tool".into(),
                kind: "file".into(),
                mode: 0o644,
                size: 7,
                blake3: "00".repeat(32),
                link: String::new(),
            }],
            explicit: false,
        });
        db::save(&root, &inst.state).unwrap();

        let err = inst.remove(&["tool".into()]).unwrap_err();

        assert!(err.to_string().contains("refusing to replace directory"));
        assert_eq!(fs::read(path.join("keep")).unwrap(), b"user data");
        assert!(inst.state.get("tool").is_some());
        assert!(db::load(&root).unwrap().get("tool").is_some());
    }

    #[test]
    fn failed_remove_restores_files_and_state() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        fs::create_dir_all(root.join("usr/lib/z")).unwrap();
        fs::write(root.join("usr/bin/a"), b"original").unwrap();
        fs::write(root.join("usr/lib/z/keep"), b"keep").unwrap();
        let mut inst = installer(&root, InstallPolicy::default());
        inst.state.insert(Installed {
            meta: crate::model::Meta {
                name: "tool".into(),
                version: "1".into(),
                ..Default::default()
            },
            files: vec![
                crate::model::FileEntry {
                    path: "usr/lib/z".into(),
                    kind: "dir".into(),
                    mode: 0o755,
                    size: 0,
                    blake3: String::new(),
                    link: String::new(),
                },
                crate::model::FileEntry {
                    path: "usr/bin/a".into(),
                    kind: "file".into(),
                    mode: 0o755,
                    size: 8,
                    blake3: crate::util::sha256_file(&root.join("usr/bin/a")).unwrap().0,
                    link: String::new(),
                },
            ],
            explicit: false,
        });
        db::save(&root, &inst.state).unwrap();

        assert!(inst.remove(&["tool".into()]).is_err());
        assert_eq!(fs::read(root.join("usr/bin/a")).unwrap(), b"original");
        assert!(inst.state.get("tool").is_some());
        assert!(db::load(&root).unwrap().get("tool").is_some());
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

    #[test]
    fn committed_pending_state_is_promoted_before_db_load() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let good = package(tmp.path(), "good", "usr/bin/good");
        let mut inst = installer(&root, InstallPolicy::default());
        inst.commit(vec![good], &["good".into()], true).unwrap();
        let committed_state = fs::read(db::state_path(&root)).unwrap();

        // Simulate a power cut after tx.commit() cleared the journal but
        // before db::save() replaced state.json: stale db, durable pending.
        db::save(&root, &State::default()).unwrap();
        let journal = root.join("var/lib/bulb/tx/journal.json");
        let pending = root.join("var/lib/bulb/tx/pending-state.json");
        assert!(!journal.exists());
        fs::create_dir_all(pending.parent().unwrap()).unwrap();
        fs::write(&pending, &committed_state).unwrap();

        let reconciled = installer(&root, InstallPolicy::default());
        assert!(reconciled.state.get("good").is_some());
        assert_eq!(reconciled.verify().unwrap().0, 0);
        assert!(db::load(&root).unwrap().get("good").is_some());
        assert!(!pending.exists());
    }

    #[test]
    fn journal_at_start_rolls_back_and_discards_pending_state() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let good = package(tmp.path(), "good", "usr/bin/good");
        let mut inst = installer(&root, InstallPolicy::default());
        inst.commit(vec![good], &["good".into()], true).unwrap();

        // Interrupted tx (journal present): files roll back, the pending
        // state written before that tx committed must be discarded and the
        // pre-tx db stays authoritative.
        let mut tx = pkg::Transaction::new(&root).unwrap();
        let dst = tx.prepare("usr/bin/good", "file").unwrap();
        fs::write(&dst, b"corrupt").unwrap();
        std::mem::forget(tx);
        let pending = root.join("var/lib/bulb/tx/pending-state.json");
        fs::write(
            &pending,
            serde_json::to_vec_pretty(&State::default()).unwrap(),
        )
        .unwrap();

        let reconciled = installer(&root, InstallPolicy::default());
        assert_eq!(fs::read(root.join("usr/bin/good")).unwrap(), b"payload");
        assert!(reconciled.state.get("good").is_some());
        assert_eq!(reconciled.verify().unwrap().0, 0);
        assert!(!pending.exists());
        assert!(!root.join("var/lib/bulb/tx/journal.json").exists());
    }

    #[test]
    fn reconcile_removes_pending_before_recover_attempt() {
        // Ordering proof: a corrupt journal makes recover() fail before it
        // touches anything. Pending must already be gone (removed before
        // recover), while the corrupt journal is preserved for diagnosis.
        // If recover ran first, pending would survive here and could be
        // promoted over rolled-back files on the next startup.
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let tx_dir = root.join("var/lib/bulb/tx");
        fs::create_dir_all(&tx_dir).unwrap();
        let journal = tx_dir.join("journal.json");
        fs::write(&journal, b"{not json").unwrap();
        let pending = tx_dir.join("pending-state.json");
        fs::write(
            &pending,
            serde_json::to_vec_pretty(&State::default()).unwrap(),
        )
        .unwrap();

        let err = reconcile_startup(&root).unwrap_err();
        assert!(format!("{err:#}").contains("journal"), "error: {err:#}");
        assert!(!pending.exists(), "pending must be removed before recover");
        assert!(journal.exists(), "corrupt journal must be preserved");
    }

    #[test]
    fn db_save_failure_after_commit_keeps_pending_until_next_startup() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let good = package(tmp.path(), "good", "usr/bin/good");
        let mut inst = installer(&root, InstallPolicy::default());
        // state.json as a directory: the db save after tx.commit fails.
        fs::create_dir_all(db::state_path(&root)).unwrap();

        let err = inst.commit(vec![good], &["good".into()], true).unwrap_err();
        assert!(format!("{err:#}").contains("pending"), "error: {err:#}");
        let journal = root.join("var/lib/bulb/tx/journal.json");
        let pending = root.join("var/lib/bulb/tx/pending-state.json");
        assert!(!journal.exists());
        assert!(pending.exists());
        assert!(root.join("usr/bin/good").exists());
        assert!(inst.state.get("good").is_none());

        fs::remove_dir(db::state_path(&root)).unwrap();
        let reconciled = installer(&root, InstallPolicy::default());
        assert!(reconciled.state.get("good").is_some());
        assert_eq!(reconciled.verify().unwrap().0, 0);
        assert!(!pending.exists());
    }

    #[test]
    fn remove_db_save_failure_after_commit_keeps_pending_until_next_startup() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let good = package(tmp.path(), "good", "usr/bin/good");
        let mut inst = installer(&root, InstallPolicy::default());
        inst.commit(vec![good], &["good".into()], true).unwrap();
        fs::remove_file(db::state_path(&root)).unwrap();
        fs::create_dir_all(db::state_path(&root)).unwrap();

        let err = inst.remove(&["good".into()]).unwrap_err();
        assert!(format!("{err:#}").contains("pending"), "error: {err:#}");
        let journal = root.join("var/lib/bulb/tx/journal.json");
        let pending = root.join("var/lib/bulb/tx/pending-state.json");
        assert!(!journal.exists());
        assert!(pending.exists());
        assert!(!root.join("usr/bin/good").exists());
        assert!(inst.state.get("good").is_some());

        fs::remove_dir(db::state_path(&root)).unwrap();
        let reconciled = installer(&root, InstallPolicy::default());
        assert!(reconciled.state.get("good").is_none());
        assert!(!pending.exists());
    }
}
