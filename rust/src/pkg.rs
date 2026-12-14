use crate::model::{FileEntry, Manifest, Meta};
use crate::util::safe_rel;
use anyhow::{Context, Result};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub const FORMAT_VERSION: u32 = 2;

fn tar_header(path: &str, size: u64, mode: u32, kind: tar::EntryType) -> Result<tar::Header> {
    let mut h = tar::Header::new_gnu();
    h.set_path(path)?;
    h.set_size(size);
    h.set_mode(mode);
    h.set_mtime(0);
    h.set_uid(0);
    h.set_gid(0);
    h.set_entry_type(kind);
    h.set_cksum();
    Ok(h)
}

/// Build a deterministic .bulb from a staging dir and a meta.json file.
pub fn write_package(stage: &Path, meta_path: &Path, out: &Path) -> Result<Meta> {
    let meta: Meta = serde_json::from_slice(&fs::read(meta_path)?)
        .with_context(|| format!("parse {}", meta_path.display()))?;
    validate_meta(&meta)?;

    let mut files: Vec<FileEntry> = Vec::new();
    let mut payload: HashMap<String, PathBuf> = HashMap::new();
    let mut seen_inode: BTreeMap<(u64, u64), String> = BTreeMap::new();

    let mut entries: Vec<_> = WalkDir::new(stage)
        .follow_links(false)
        .into_iter()
        .collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.path().to_path_buf());

    for e in entries {
        let p = e.path();
        if p == stage {
            continue;
        }
        let rel = p.strip_prefix(stage)?.to_string_lossy().replace('\\', "/");
        let rel = rel.trim_start_matches("./").to_string();
        if rel.is_empty() {
            continue;
        }
        safe_rel(&rel)?;
        let md = fs::symlink_metadata(p)?;
        let ft = md.file_type();
        if ft.is_symlink() {
            files.push(FileEntry {
                path: rel,
                kind: "symlink".into(),
                mode: 0,
                size: 0,
                blake3: String::new(),
                link: fs::read_link(p)?.to_string_lossy().to_string(),
            });
        } else if ft.is_dir() {
            files.push(FileEntry {
                path: rel,
                kind: "dir".into(),
                mode: md.permissions().mode() & 0o7777,
                size: 0,
                blake3: String::new(),
                link: String::new(),
            });
        } else if ft.is_file() {
            let ino = (md.dev(), md.ino());
            if let Some(first) = seen_inode.get(&ino) {
                files.push(FileEntry {
                    path: rel,
                    kind: "hardlink".into(),
                    mode: 0,
                    size: 0,
                    blake3: String::new(),
                    link: first.clone(),
                });
                continue;
            }
            let (hash, size) = crate::util::sha256_file(p)?;
            seen_inode.insert(ino, rel.clone());
            files.push(FileEntry {
                path: rel.clone(),
                kind: "file".into(),
                mode: md.permissions().mode(),
                size,
                blake3: hash,
                link: String::new(),
            });
            payload.insert(rel, p.to_path_buf());
        }
    }

    files.sort_by(|a, b| a.path.cmp(&b.path));
    let manifest = Manifest { files };

    let f = File::create(out).with_context(|| format!("create {}", out.display()))?;
    let mut enc = zstd::Encoder::new(f, 22)?;
    enc.include_checksum(true)?;
    {
        let mut tar = tar::Builder::new(&mut enc);
        let meta_json = serde_json::to_vec_pretty(&meta)?;
        let mut h = tar_header(
            "meta.json",
            meta_json.len() as u64,
            0o644,
            tar::EntryType::Regular,
        )?;
        tar.append(&h, meta_json.as_slice())?;
        let man_json = serde_json::to_vec_pretty(&manifest)?;
        h = tar_header(
            "manifest.json",
            man_json.len() as u64,
            0o644,
            tar::EntryType::Regular,
        )?;
        tar.append(&h, man_json.as_slice())?;
        // Payload paths are deterministic and sorted by manifest order.
        // Symlinks ride in the payload too so plain tar extraction keeps
        // shared-library links; manifest.json stays the source of truth.
        for fe in &manifest.files {
            let dst = format!("payload/{}", fe.path);
            match fe.kind.as_str() {
                "file" => {
                    let src = payload.get(&fe.path).context("payload missing")?;
                    let mut fh = File::open(src)?;
                    let h = tar_header(&dst, fe.size, fe.mode, tar::EntryType::Regular)?;
                    tar.append(&h, &mut fh)?;
                }
                "symlink" => {
                    // 0777 is the tar convention; Linux ignores symlink modes.
                    let mut h = tar_header(&dst, 0, 0o777, tar::EntryType::Symlink)?;
                    tar.append_link(&mut h, &dst, Path::new(&fe.link))?;
                }
                _ => {}
            }
        }
        tar.finish()?;
    }
    enc.finish()?;
    Ok(meta)
}

pub fn read_meta(path: &Path) -> Result<Meta> {
    let f = File::open(path)?;
    let dec = zstd::Decoder::new(f)?;
    let mut tar = tar::Archive::new(dec);
    for ent in tar.entries()? {
        let mut ent = ent?;
        if ent.path()?.to_string_lossy() == "meta.json" {
            let mut v = Vec::new();
            ent.read_to_end(&mut v)?;
            return serde_json::from_slice(&v).context("bad meta.json");
        }
    }
    anyhow::bail!("{}: meta.json not found", path.display())
}

pub fn read_manifest(path: &Path) -> Result<Manifest> {
    let f = File::open(path)?;
    let dec = zstd::Decoder::new(f)?;
    let mut tar = tar::Archive::new(dec);
    for ent in tar.entries()? {
        let mut ent = ent?;
        if ent.path()?.to_string_lossy() == "manifest.json" {
            let mut v = Vec::new();
            ent.read_to_end(&mut v)?;
            return serde_json::from_slice(&v).context("bad manifest.json");
        }
    }
    anyhow::bail!("{}: manifest.json not found", path.display())
}

pub fn validate_meta(meta: &Meta) -> Result<()> {
    crate::util::safe_file_name(&meta.name)?;
    crate::util::safe_file_name(&meta.version)?;
    if !meta.arch.is_empty() {
        crate::util::safe_file_name(&meta.arch)?;
    }
    Ok(())
}

pub fn valid_blake3(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn validate_manifest(manifest: &Manifest) -> Result<()> {
    let mut by_path = BTreeMap::new();
    for f in &manifest.files {
        let rel = crate::util::safe_rel(&f.path)?;
        if rel.as_os_str() != Path::new(&f.path).as_os_str() || f.path.contains('\\') {
            anyhow::bail!("non-canonical path in package: {}", f.path);
        }
        if by_path.insert(f.path.clone(), f).is_some() {
            anyhow::bail!("duplicate path in package: {}", f.path);
        }
        match f.kind.as_str() {
            "file" if valid_blake3(&f.blake3) => {}
            "dir" | "symlink" | "hardlink" => {}
            _ => anyhow::bail!("invalid manifest entry {}: {}", f.path, f.kind),
        }
    }
    for f in &manifest.files {
        if f.kind == "hardlink" {
            let target = by_path
                .get(&f.link)
                .with_context(|| format!("hardlink {} has no file target {}", f.path, f.link))?;
            if target.kind != "file" {
                anyhow::bail!("hardlink {} target is not a file", f.path);
            }
        }
        let mut ancestor = PathBuf::new();
        let components: Vec<_> = Path::new(&f.path).components().collect();
        let parent_len = components.len().saturating_sub(1);
        for component in components.into_iter().take(parent_len) {
            ancestor.push(component.as_os_str());
            if let Some(parent) = by_path.get(&ancestor.to_string_lossy().to_string()) {
                if parent.kind != "dir" {
                    anyhow::bail!(
                        "{} is nested under non-directory {}",
                        f.path,
                        ancestor.display()
                    );
                }
            }
        }
    }
    Ok(())
}

struct Backup {
    dst: PathBuf,
    dir: Option<tempfile::TempDir>,
}

pub struct Transaction {
    root: PathBuf,
    journal: PathBuf,
    backups: Vec<Backup>,
    created_paths: Vec<PathBuf>,
    created_dirs: Vec<PathBuf>,
    saved_dir_modes: HashMap<PathBuf, u32>,
    checked_dirs: HashSet<PathBuf>,
    active: bool,
}

impl Transaction {
    pub fn new(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        let root = fs::canonicalize(root)?;
        let journal = root.join("var/lib/bulb/tx/journal.json");
        if let Some(dir) = journal.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut tx = Self {
            root,
            journal,
            backups: Vec::new(),
            created_paths: Vec::new(),
            created_dirs: Vec::new(),
            saved_dir_modes: HashMap::new(),
            checked_dirs: HashSet::new(),
            active: true,
        };
        tx.persist()?;
        Ok(tx)
    }

    /// Persist the transaction state so a crash or power loss can be recovered
    /// on the next bulb run instead of leaving a half-installed root.
    fn persist(&self) -> Result<()> {
        #[derive(serde::Serialize)]
        struct J<'a> {
            created: Vec<&'a str>,
            created_dirs: Vec<&'a str>,
            backups: Vec<JB<'a>>,
            saved_dir_modes: Vec<(&'a str, u32)>,
        }
        #[derive(serde::Serialize)]
        struct JB<'a> {
            dst: &'a str,
            backup: String,
        }
        let created: Vec<&str> = self
            .created_paths
            .iter()
            .filter_map(|p| p.strip_prefix(&self.root).ok())
            .filter_map(|p| p.to_str())
            .collect();
        let created_dirs: Vec<&str> = self
            .created_dirs
            .iter()
            .filter_map(|p| p.strip_prefix(&self.root).ok())
            .filter_map(|p| p.to_str())
            .collect();
        let backups: Vec<JB> = self
            .backups
            .iter()
            .filter_map(|b| {
                let dst = b.dst.strip_prefix(&self.root).ok()?.to_str()?;
                let dir = b.dir.as_ref()?;
                Some(JB {
                    dst,
                    backup: dir.path().join("path").to_string_lossy().into_owned(),
                })
            })
            .collect();
        let mut saved_dir_modes: Vec<(&str, u32)> = self
            .saved_dir_modes
            .iter()
            .filter_map(|(p, mode)| Some((p.strip_prefix(&self.root).ok()?.to_str()?, *mode)))
            .collect();
        saved_dir_modes.sort();
        let data = serde_json::to_vec(&J {
            created,
            created_dirs,
            backups,
            saved_dir_modes,
        })?;
        let tmp = self.journal.with_extension("json.tmp");
        {
            let mut f = File::create(&tmp)?;
            f.write_all(&data)?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &self.journal)?;
        if let Some(parent) = self.journal.parent() {
            crate::util::sync_dir(parent)?;
        }
        Ok(())
    }

    fn clear_journal(&self) -> Result<()> {
        for path in [&self.journal, &self.journal.with_extension("json.tmp")] {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        if let Some(parent) = self.journal.parent() {
            crate::util::sync_dir(parent)?;
        }
        Ok(())
    }

    fn ensure_parent(&mut self, dst: &Path) -> Result<()> {
        let parent = dst.parent().context("package path has no parent")?;
        let rel = parent.strip_prefix(&self.root)?;
        let mut current = self.root.clone();
        for component in rel.components() {
            current.push(component.as_os_str());
            if self.checked_dirs.contains(&current) {
                continue;
            }
            match fs::symlink_metadata(&current) {
                Ok(md) if md.is_dir() => {}
                Ok(_) => anyhow::bail!("package path uses non-directory {}", current.display()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&current)?;
                    self.created_dirs.push(current.clone());
                }
                Err(e) => return Err(e.into()),
            }
            self.checked_dirs.insert(current.clone());
        }
        Ok(())
    }

    pub fn prepare(&mut self, rel: &str, kind: &str) -> Result<PathBuf> {
        self.prepare_inner(rel, kind, false)
    }

    pub fn prepare_remove(&mut self, rel: &str, kind: &str) -> Result<PathBuf> {
        self.prepare_inner(rel, kind, true)
    }

    fn prepare_inner(&mut self, rel: &str, kind: &str, remove: bool) -> Result<PathBuf> {
        let dst = self.root.join(crate::util::safe_rel(rel)?);
        self.ensure_parent(&dst)?;
        let result = self.prepare_inner_step(dst, kind, remove);
        if result.is_ok() {
            self.persist()?;
        }
        result
    }

    fn prepare_inner_step(&mut self, dst: PathBuf, kind: &str, remove: bool) -> Result<PathBuf> {
        let exists = match fs::symlink_metadata(&dst) {
            Ok(md) => {
                if md.is_dir() {
                    if kind != "dir" {
                        anyhow::bail!("refusing to replace directory {}", dst.display());
                    }
                    if !remove {
                        self.saved_dir_modes
                            .entry(dst.clone())
                            .or_insert(md.permissions().mode() & 0o7777);
                        return Ok(dst);
                    }
                }
                true
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        if !exists && remove {
            return Ok(dst);
        }
        if exists {
            let dir = tempfile::Builder::new()
                .prefix(".bulb-backup-")
                .tempdir_in(&self.root)?;
            let backup = dir.path().join("path");
            fs::rename(&dst, &backup)?;
            self.backups.push(Backup {
                dst: dst.clone(),
                dir: Some(dir),
            });
        }
        self.created_paths.push(dst.clone());
        if !remove && kind == "dir" {
            fs::create_dir(&dst)?;
        }
        Ok(dst)
    }

    pub(crate) fn remove_path(path: &Path) -> Result<()> {
        match fs::symlink_metadata(path) {
            Ok(md) if md.is_dir() => fs::remove_dir_all(path).map_err(Into::into),
            Ok(_) => fs::remove_file(path).map_err(Into::into),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn rollback(&mut self) -> Result<()> {
        if !self.active {
            return Ok(());
        }
        let mut first_error = None;
        for path in self.created_paths.iter().rev() {
            if let Err(e) = Self::remove_path(path) {
                first_error.get_or_insert(e);
            }
        }
        for backup in self.backups.iter_mut().rev() {
            if let Err(e) = Self::remove_path(&backup.dst) {
                first_error.get_or_insert(e);
            }
            if let Some(dir) = backup.dir.take() {
                let saved = dir.path().join("path");
                if let Err(e) = fs::rename(&saved, &backup.dst) {
                    first_error.get_or_insert(e.into());
                    let _recovery_copy = dir.keep();
                }
            }
        }
        for dir in self.created_dirs.iter().rev() {
            if let Err(e) = fs::remove_dir(dir) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    first_error.get_or_insert(e.into());
                }
            }
        }
        for (path, mode) in &self.saved_dir_modes {
            if let Err(e) = fs::set_permissions(path, fs::Permissions::from_mode(*mode)) {
                first_error.get_or_insert(e.into());
            }
        }
        self.backups.clear();
        self.created_paths.clear();
        self.created_dirs.clear();
        self.saved_dir_modes.clear();
        self.checked_dirs.clear();
        self.active = false;
        if let Err(e) = self.clear_journal() {
            first_error.get_or_insert(e);
        }
        match first_error {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    pub fn commit(mut self) -> Result<()> {
        // Clear the journal BEFORE dropping backups: if the clear fails,
        // the backups must stay on disk so next-startup recover() can
        // still roll the files back. Leak self on that path: dropping it
        // would delete the backup tempdirs, and Drop rollback would
        // clear the journal while callers still hold a pending db state.
        if let Err(e) = self.clear_journal() {
            std::mem::forget(self);
            return Err(e)
                .context("clear transaction journal on commit; backups preserved for recovery");
        }
        self.active = false;
        self.backups.clear();
        self.created_paths.clear();
        self.created_dirs.clear();
        self.saved_dir_modes.clear();
        self.checked_dirs.clear();
        Ok(())
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        let _ = self.rollback();
    }
}

/// Roll back a transaction left behind by a crash or power loss.
/// Called before any new transaction so a half-installed root self-heals.
pub fn recover(root: &Path) -> Result<usize> {
    #[derive(serde::Deserialize)]
    struct J {
        #[serde(default)]
        created: Vec<String>,
        #[serde(default)]
        created_dirs: Vec<String>,
        #[serde(default)]
        backups: Vec<JB>,
        #[serde(default)]
        saved_dir_modes: Vec<(String, u32)>,
    }
    #[derive(serde::Deserialize)]
    struct JB {
        dst: String,
        backup: String,
    }

    let journal = fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .join("var/lib/bulb/tx/journal.json");
    let data = match fs::read(&journal) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let journal_state: J = serde_json::from_slice(&data)
        .with_context(|| format!("parse transaction journal {}", journal.display()))?;

    let mut recovered = 0usize;
    for rel in journal_state.created.iter().rev() {
        Transaction::remove_path(&root.join(rel))?;
        recovered += 1;
    }
    for backup in journal_state.backups.iter().rev() {
        let dst = root.join(&backup.dst);
        let saved = PathBuf::from(&backup.backup);
        if !saved.exists() {
            continue;
        }
        Transaction::remove_path(&dst)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&saved, &dst)?;
        recovered += 1;
    }
    for rel in journal_state.created_dirs.iter().rev() {
        let _ = fs::remove_dir(root.join(rel));
    }
    for (rel, mode) in &journal_state.saved_dir_modes {
        match fs::set_permissions(root.join(rel), fs::Permissions::from_mode(*mode)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    let _ = fs::remove_file(&journal);
    let _ = fs::remove_file(journal.with_extension("json.tmp"));
    if let Some(parent) = journal.parent() {
        crate::util::sync_dir(parent)?;
    }
    Ok(recovered)
}

/// Stream a package into root and roll back every changed path on failure.
pub fn extract_package(pkg: &Path, root: &Path) -> Result<(Meta, Manifest)> {
    let mut tx = Transaction::new(root)?;
    match extract_package_with_transaction(pkg, &mut tx) {
        Ok(result) => {
            tx.commit()?;
            Ok(result)
        }
        Err(error) => {
            if let Err(rollback) = tx.rollback() {
                anyhow::bail!("{error:#}; rollback failed: {rollback:#}");
            }
            Err(error)
        }
    }
}

pub fn extract_package_with_transaction(
    pkg: &Path,
    tx: &mut Transaction,
) -> Result<(Meta, Manifest)> {
    let f = File::open(pkg)?;
    let dec = zstd::Decoder::new(f)?;
    let mut tar = tar::Archive::new(dec);
    let mut meta: Option<Meta> = None;
    let mut manifest: Option<Manifest> = None;
    let mut by_path: HashMap<String, FileEntry> = HashMap::new();
    let mut payload_seen = HashSet::new();

    for (index, ent) in tar.entries()?.enumerate() {
        let mut ent = ent?;
        let path = ent.path()?.to_string_lossy().to_string();
        if path.contains('\\') {
            anyhow::bail!("unsafe package path: {path}");
        }
        if path == "meta.json" {
            if index != 0 || meta.is_some() {
                anyhow::bail!("meta.json must be the first and only metadata entry");
            }
            let mut v = Vec::new();
            ent.take(16 * 1024 * 1024 + 1).read_to_end(&mut v)?;
            if v.len() > 16 * 1024 * 1024 {
                anyhow::bail!("meta.json is too large");
            }
            let parsed: Meta = serde_json::from_slice(&v)?;
            validate_meta(&parsed)?;
            meta = Some(parsed);
            continue;
        }
        if path == "manifest.json" {
            if index != 1 || manifest.is_some() {
                anyhow::bail!("manifest.json must be the second and only manifest entry");
            }
            let mut v = Vec::new();
            ent.take(16 * 1024 * 1024 + 1).read_to_end(&mut v)?;
            if v.len() > 16 * 1024 * 1024 {
                anyhow::bail!("manifest.json is too large");
            }
            let parsed: Manifest = serde_json::from_slice(&v)?;
            validate_manifest(&parsed)?;
            by_path = parsed
                .files
                .iter()
                .map(|f| (f.path.clone(), f.clone()))
                .collect();
            manifest = Some(parsed);
            continue;
        }
        let Some(rel) = path.strip_prefix("payload/") else {
            anyhow::bail!("unexpected package entry: {path}");
        };
        manifest.as_ref().context("payload before manifest.json")?;
        let fe = by_path
            .get(rel)
            .with_context(|| format!("payload without manifest entry: {rel}"))?;
        if fe.kind == "symlink" {
            if !ent.header().entry_type().is_symlink() {
                anyhow::bail!("{rel}: payload is not a symlink");
            }
            if ent.header().size()? != 0 {
                anyhow::bail!("{rel}: symlink payload has data");
            }
            let link = ent
                .link_name()?
                .with_context(|| format!("{rel}: payload symlink has no target"))?;
            if link.to_string_lossy() != fe.link {
                anyhow::bail!("{rel}: payload symlink target mismatch");
            }
            if !payload_seen.insert(rel.to_string()) {
                anyhow::bail!("{rel}: duplicate payload");
            }
            continue;
        }
        if fe.kind != "file" || !ent.header().entry_type().is_file() {
            anyhow::bail!("{rel}: payload is not a regular file");
        }
        if ent.header().size()? != fe.size {
            anyhow::bail!("{rel}: payload size mismatch");
        }
        if !payload_seen.insert(rel.to_string()) {
            anyhow::bail!("{rel}: duplicate payload");
        }
        let dst = tx.prepare(rel, "file")?;
        let parent = dst.parent().context("package path has no parent")?;
        let mut out = tempfile::NamedTempFile::new_in(parent)?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = [0u8; 64 * 1024];
        let mut remaining = fe.size;
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            let n = ent.read(&mut buf[..want])?;
            if n == 0 {
                anyhow::bail!("{rel}: truncated payload");
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            remaining -= n as u64;
        }
        if ent.read(&mut buf[..1])? != 0 {
            anyhow::bail!("{rel}: payload size mismatch");
        }
        if hasher.finalize().to_hex().to_string() != fe.blake3 {
            anyhow::bail!("{rel}: payload hash mismatch");
        }
        out.as_file()
            .set_permissions(fs::Permissions::from_mode(fe.mode & 0o7777))?;
        out.persist(&dst).map_err(|e| e.error)?;
    }

    let meta = meta.context("meta.json missing")?;
    let manifest = manifest.context("manifest.json missing")?;
    for fe in &manifest.files {
        if fe.kind == "file" && !payload_seen.contains(&fe.path) {
            anyhow::bail!("{}: payload missing", fe.path);
        }
    }
    let mut dirs = Vec::new();
    for fe in manifest.files.iter().filter(|f| f.kind == "dir") {
        dirs.push((fe, tx.prepare(&fe.path, "dir")?));
    }
    for fe in manifest.files.iter().filter(|f| f.kind == "symlink") {
        let dst = tx.prepare(&fe.path, "symlink")?;
        std::os::unix::fs::symlink(&fe.link, &dst)?;
    }
    for fe in manifest.files.iter().filter(|f| f.kind == "hardlink") {
        let dst = tx.prepare(&fe.path, "hardlink")?;
        let src = tx.root.join(crate::util::safe_rel(&fe.link)?);
        let md = fs::symlink_metadata(&src)?;
        if !md.file_type().is_file() {
            anyhow::bail!("hardlink {} target is not a regular file", fe.path);
        }
        fs::hard_link(src, dst)?;
    }
    dirs.sort_by_key(|(file, _)| std::cmp::Reverse(Path::new(&file.path).components().count()));
    for (file, dst) in dirs {
        fs::set_permissions(dst, fs::Permissions::from_mode(file.mode & 0o7777))?;
    }
    Ok((meta, manifest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_transaction_is_recovered() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("usr/bin/tool");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"old").unwrap();

        {
            let mut tx = Transaction::new(root.path()).unwrap();
            let dst = tx.prepare("usr/bin/tool", "file").unwrap();
            fs::write(&dst, b"new").unwrap();
            tx.prepare("usr/bin/extra", "file").unwrap();
            fs::write(root.path().join("usr/bin/extra"), b"extra").unwrap();
            // Simulate power loss: skip Drop/rollback.
            std::mem::forget(tx);
        }

        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(root.path().join("var/lib/bulb/tx/journal.json").exists());

        let recovered = recover(root.path()).unwrap();
        assert!(recovered >= 2, "recovered {recovered}");
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert!(!root.path().join("usr/bin/extra").exists());
        assert!(!root.path().join("var/lib/bulb/tx/journal.json").exists());
    }

    #[test]
    fn commit_clears_journal_and_drops_backups() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let target = root.join("usr/bin/tool");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"old").unwrap();

        let mut tx = Transaction::new(&root).unwrap();
        let dst = tx.prepare("usr/bin/tool", "file").unwrap();
        fs::write(&dst, b"new").unwrap();
        tx.commit().unwrap();

        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(!root.join("var/lib/bulb/tx/journal.json").exists());
        let backups: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with(".bulb-backup-"))
            .collect();
        assert!(backups.is_empty(), "backups dropped after commit");
    }

    #[test]
    fn commit_clear_failure_keeps_backups_and_returns_err() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let target = root.join("usr/bin/tool");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, b"old").unwrap();

        let mut tx = Transaction::new(&root).unwrap();
        let dst = tx.prepare("usr/bin/tool", "file").unwrap();
        fs::write(&dst, b"new").unwrap();

        // Read-only tx dir: removing the journal must fail.
        let tx_dir = root.join("var/lib/bulb/tx");
        fs::set_permissions(&tx_dir, fs::Permissions::from_mode(0o500)).unwrap();
        let err = tx.commit().unwrap_err();
        fs::set_permissions(&tx_dir, fs::Permissions::from_mode(0o755)).unwrap();

        assert!(format!("{err:#}").contains("journal"), "error: {err:#}");
        // Not rolled back by Drop, journal still present for recover().
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(tx_dir.join("journal.json").exists());
        // Backup of the old file intact on disk.
        let backup = fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| e.ok())
            .find(|e| e.file_name().to_string_lossy().starts_with(".bulb-backup-"))
            .expect("backup dir preserved");
        assert_eq!(fs::read(backup.path().join("path")).unwrap(), b"old");
    }

    fn meta(name: &str) -> Meta {
        Meta {
            name: name.into(),
            version: "1.0".into(),
            ..Default::default()
        }
    }

    fn raw_package_entries(
        path: &Path,
        meta: Meta,
        manifest: Manifest,
        payload: &[(&str, tar::EntryType, &str, &[u8])],
    ) {
        let f = File::create(path).unwrap();
        let mut enc = zstd::Encoder::new(f, 1).unwrap();
        {
            let mut tar = tar::Builder::new(&mut enc);
            let json = serde_json::to_vec(&meta).unwrap();
            tar.append(
                &tar_header(
                    "meta.json",
                    json.len() as u64,
                    0o644,
                    tar::EntryType::Regular,
                )
                .unwrap(),
                json.as_slice(),
            )
            .unwrap();
            let json = serde_json::to_vec(&manifest).unwrap();
            tar.append(
                &tar_header(
                    "manifest.json",
                    json.len() as u64,
                    0o644,
                    tar::EntryType::Regular,
                )
                .unwrap(),
                json.as_slice(),
            )
            .unwrap();
            for (file, kind, link, data) in payload {
                let dst = format!("payload/{file}");
                let mut h = tar_header(&dst, data.len() as u64, 0o644, *kind).unwrap();
                if kind.is_symlink() {
                    h.set_link_name(link).unwrap();
                    h.set_cksum();
                    tar.append(&h, std::io::empty()).unwrap();
                } else {
                    tar.append(&h, *data).unwrap();
                }
            }
            tar.finish().unwrap();
        }
        enc.finish().unwrap();
    }

    fn raw_package(path: &Path, meta: Meta, manifest: Manifest, file: &str, data: &[u8]) {
        raw_package_entries(
            path,
            meta,
            manifest,
            &[(file, tar::EntryType::Regular, "", data)],
        );
    }

    #[test]
    fn failed_extraction_restores_overwritten_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        fs::write(root.join("usr/bin/tool"), b"original").unwrap();
        let package = tmp.path().join("bad.bulb");
        raw_package(
            &package,
            meta("bad"),
            Manifest {
                files: vec![FileEntry {
                    path: "usr/bin/tool".into(),
                    kind: "file".into(),
                    mode: 0o755,
                    size: 3,
                    blake3: "00".repeat(32),
                    link: String::new(),
                }],
            },
            "usr/bin/tool",
            b"bad",
        );

        assert!(extract_package(&package, &root).is_err());
        assert_eq!(fs::read(root.join("usr/bin/tool")).unwrap(), b"original");
    }

    #[test]
    fn transaction_rollback_restores_existing_directory_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let shared = root.join("usr/shared");
        fs::create_dir_all(&shared).unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o711)).unwrap();
        let mut tx = Transaction::new(&root).unwrap();

        let dir = tx.prepare("usr/shared", "dir").unwrap();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        tx.rollback().unwrap();

        assert_eq!(
            fs::metadata(&shared).unwrap().permissions().mode() & 0o7777,
            0o711
        );
    }

    #[test]
    fn corrupt_journal_bails_and_is_preserved() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let journal_dir = root.join("var/lib/bulb/tx");
        fs::create_dir_all(&journal_dir).unwrap();
        let journal = journal_dir.join("journal.json");
        fs::write(&journal, b"{not json").unwrap();

        let err = recover(&root).unwrap_err();
        assert!(
            format!("{err:#}").contains("journal"),
            "error lacks journal context: {err:#}"
        );
        assert_eq!(fs::read(&journal).unwrap(), b"{not json");
    }

    #[test]
    fn interrupted_transaction_restores_dir_mode_on_recover() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let shared = root.join("usr/shared");
        fs::create_dir_all(&shared).unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o711)).unwrap();

        let mut tx = Transaction::new(&root).unwrap();
        let dir = tx.prepare("usr/shared", "dir").unwrap();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        std::mem::forget(tx);

        recover(&root).unwrap();
        assert_eq!(
            fs::metadata(&shared).unwrap().permissions().mode() & 0o7777,
            0o711
        );
        assert!(!root.join("var/lib/bulb/tx/journal.json").exists());
    }

    #[test]
    fn old_journal_without_dir_modes_is_recovered() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let extra = root.join("usr/bin/extra");
        fs::create_dir_all(extra.parent().unwrap()).unwrap();
        fs::write(&extra, b"extra").unwrap();
        let journal_dir = root.join("var/lib/bulb/tx");
        fs::create_dir_all(&journal_dir).unwrap();
        fs::write(
            journal_dir.join("journal.json"),
            br#"{"created":["usr/bin/extra"],"created_dirs":[],"backups":[]}"#,
        )
        .unwrap();

        let recovered = recover(&root).unwrap();
        assert_eq!(recovered, 1);
        assert!(!extra.exists());
        assert!(!journal_dir.join("journal.json").exists());
    }

    #[test]
    fn extraction_rejects_symlinked_parent() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let outside = tmp.path().join("outside");
        let stage = tmp.path().join("stage");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(stage.join("usr/lib")).unwrap();
        fs::write(stage.join("usr/lib/escape"), b"escape").unwrap();
        fs::write(
            tmp.path().join("meta.json"),
            serde_json::to_vec(&meta("escape")).unwrap(),
        )
        .unwrap();
        let package = tmp.path().join("escape.bulb");
        write_package(&stage, &tmp.path().join("meta.json"), &package).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("usr")).unwrap();

        assert!(extract_package(&package, &root).is_err());
        assert!(!outside.join("lib/escape").exists());
    }

    #[test]
    fn package_preserves_empty_directory_entries_and_modes() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tmp.path().join("stage");
        let empty = stage.join("usr/share/empty");
        let read_only = stage.join("usr/share/read-only");
        let nested = read_only.join("nested");
        fs::create_dir_all(&empty).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::set_permissions(&empty, fs::Permissions::from_mode(0o711)).unwrap();
        fs::set_permissions(&nested, fs::Permissions::from_mode(0o711)).unwrap();
        fs::set_permissions(&read_only, fs::Permissions::from_mode(0o500)).unwrap();
        let meta_path = tmp.path().join("meta.json");
        fs::write(&meta_path, serde_json::to_vec(&meta("dirs")).unwrap()).unwrap();
        let package = tmp.path().join("dirs.bulb");

        write_package(&stage, &meta_path, &package).unwrap();

        let manifest = read_manifest(&package).unwrap();
        let dir = manifest
            .files
            .iter()
            .find(|file| file.path == "usr/share/empty")
            .expect("empty directory missing from manifest");
        assert_eq!(dir.kind, "dir");
        assert_eq!(dir.mode, 0o711);
        assert_eq!(dir.size, 0);
        let read_only_entry = manifest
            .files
            .iter()
            .find(|file| file.path == "usr/share/read-only")
            .expect("read-only directory missing from manifest");
        assert_eq!(read_only_entry.kind, "dir");
        assert_eq!(read_only_entry.mode, 0o500);
        assert!(dir.blake3.is_empty());
        assert!(dir.link.is_empty());

        let root = tmp.path().join("root");
        extract_package(&package, &root).unwrap();
        let installed = root.join("usr/share/empty");
        assert!(installed.is_dir());
        assert_eq!(fs::read_dir(&installed).unwrap().count(), 0);
        assert_eq!(
            fs::metadata(&installed).unwrap().permissions().mode() & 0o7777,
            0o711
        );
        let installed_read_only = root.join("usr/share/read-only");
        assert_eq!(
            fs::metadata(&installed_read_only)
                .unwrap()
                .permissions()
                .mode()
                & 0o7777,
            0o500
        );
        assert_eq!(
            fs::metadata(installed_read_only.join("nested"))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777,
            0o711
        );
        fs::set_permissions(&read_only, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&installed_read_only, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn manifest_rejects_hardlink_outside_package() {
        let manifest = Manifest {
            files: vec![
                FileEntry {
                    path: "usr/bin/tool".into(),
                    kind: "file".into(),
                    mode: 0o755,
                    size: 0,
                    blake3: "00".repeat(32),
                    link: String::new(),
                },
                FileEntry {
                    path: "usr/bin/link".into(),
                    kind: "hardlink".into(),
                    mode: 0,
                    size: 0,
                    blake3: String::new(),
                    link: "../../outside".into(),
                },
            ],
        };
        assert!(validate_manifest(&manifest).is_err());
    }

    fn tar_entries(path: &Path) -> Vec<(String, tar::EntryType, String, u32, u64, u64, u64)> {
        let f = File::open(path).unwrap();
        let dec = zstd::Decoder::new(f).unwrap();
        let mut tar = tar::Archive::new(dec);
        let mut out = Vec::new();
        for ent in tar.entries().unwrap() {
            let ent = ent.unwrap();
            let h = ent.header();
            out.push((
                ent.path().unwrap().to_string_lossy().to_string(),
                h.entry_type(),
                ent.link_name()
                    .unwrap()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default(),
                h.mode().unwrap(),
                h.uid().unwrap(),
                h.gid().unwrap(),
                h.mtime().unwrap(),
            ));
        }
        out
    }

    #[test]
    fn package_payload_includes_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tmp.path().join("stage");
        fs::create_dir_all(stage.join("usr/lib")).unwrap();
        fs::write(stage.join("usr/lib/libfoo.so.1.2.3"), b"lib").unwrap();
        std::os::unix::fs::symlink("libfoo.so.1.2.3", stage.join("usr/lib/libfoo.so.1")).unwrap();
        std::os::unix::fs::symlink("../../share/bar", stage.join("usr/lib/libbar.so")).unwrap();
        let meta_path = tmp.path().join("meta.json");
        fs::write(&meta_path, serde_json::to_vec(&meta("libs")).unwrap()).unwrap();
        let package = tmp.path().join("libs.bulb");

        write_package(&stage, &meta_path, &package).unwrap();

        let manifest = read_manifest(&package).unwrap();
        let foo = manifest
            .files
            .iter()
            .find(|f| f.path == "usr/lib/libfoo.so.1")
            .expect("symlink missing from manifest");
        assert_eq!(foo.kind, "symlink");
        assert_eq!(foo.link, "libfoo.so.1.2.3");

        let entries = tar_entries(&package);
        let payload: Vec<_> = entries
            .iter()
            .filter(|e| e.0.starts_with("payload/"))
            .collect();
        assert_eq!(
            payload.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
            vec![
                "payload/usr/lib/libbar.so",
                "payload/usr/lib/libfoo.so.1",
                "payload/usr/lib/libfoo.so.1.2.3",
            ]
        );
        let foo = payload
            .iter()
            .find(|e| e.0 == "payload/usr/lib/libfoo.so.1")
            .unwrap();
        assert_eq!(foo.1, tar::EntryType::Symlink);
        assert_eq!(foo.2, "libfoo.so.1.2.3");
        assert_eq!((foo.3, foo.4, foo.5, foo.6), (0o777, 0, 0, 0));
        let bar = payload
            .iter()
            .find(|e| e.0 == "payload/usr/lib/libbar.so")
            .unwrap();
        assert_eq!(bar.1, tar::EntryType::Symlink);
        assert_eq!(bar.2, "../../share/bar");

        let root = tmp.path().join("root");
        extract_package(&package, &root).unwrap();
        assert_eq!(
            fs::read(root.join("usr/lib/libfoo.so.1.2.3")).unwrap(),
            b"lib"
        );
        assert!(fs::symlink_metadata(root.join("usr/lib/libfoo.so.1"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(
            fs::read_link(root.join("usr/lib/libfoo.so.1")).unwrap(),
            Path::new("libfoo.so.1.2.3")
        );
        assert_eq!(
            fs::read_link(root.join("usr/lib/libbar.so")).unwrap(),
            Path::new("../../share/bar")
        );
    }

    #[test]
    fn package_archive_bytes_are_deterministic_with_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tmp.path().join("stage");
        fs::create_dir_all(stage.join("usr/lib")).unwrap();
        fs::write(stage.join("usr/lib/libfoo.so.1.2.3"), b"lib").unwrap();
        std::os::unix::fs::symlink("libfoo.so.1.2.3", stage.join("usr/lib/libfoo.so.1")).unwrap();
        let meta_path = tmp.path().join("meta.json");
        fs::write(&meta_path, serde_json::to_vec(&meta("det")).unwrap()).unwrap();

        let first = tmp.path().join("first.bulb");
        let second = tmp.path().join("second.bulb");
        write_package(&stage, &meta_path, &first).unwrap();
        write_package(&stage, &meta_path, &second).unwrap();

        assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    }

    #[test]
    fn package_payload_keeps_hardlinks_manifest_only() {
        let tmp = tempfile::tempdir().unwrap();
        let stage = tmp.path().join("stage");
        fs::create_dir_all(stage.join("usr/bin")).unwrap();
        fs::write(stage.join("usr/bin/tool"), b"bin").unwrap();
        fs::hard_link(stage.join("usr/bin/tool"), stage.join("usr/bin/tool-alias")).unwrap();
        let meta_path = tmp.path().join("meta.json");
        fs::write(&meta_path, serde_json::to_vec(&meta("hard")).unwrap()).unwrap();
        let package = tmp.path().join("hard.bulb");

        write_package(&stage, &meta_path, &package).unwrap();

        let manifest = read_manifest(&package).unwrap();
        let alias = manifest
            .files
            .iter()
            .find(|f| f.path == "usr/bin/tool-alias")
            .expect("hardlink missing from manifest");
        assert_eq!(alias.kind, "hardlink");
        assert_eq!(alias.link, "usr/bin/tool");
        let payload: Vec<_> = tar_entries(&package)
            .into_iter()
            .filter(|e| e.0.starts_with("payload/"))
            .map(|e| e.0)
            .collect();
        assert_eq!(payload, vec!["payload/usr/bin/tool".to_string()]);

        let root = tmp.path().join("root");
        extract_package(&package, &root).unwrap();
        assert_eq!(fs::read(root.join("usr/bin/tool-alias")).unwrap(), b"bin");
        let a = fs::metadata(root.join("usr/bin/tool")).unwrap();
        let b = fs::metadata(root.join("usr/bin/tool-alias")).unwrap();
        assert_eq!((a.dev(), a.ino()), (b.dev(), b.ino()));
    }

    #[test]
    fn manifest_symlink_without_payload_still_extracts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let package = tmp.path().join("old-link.bulb");
        raw_package_entries(
            &package,
            meta("old-link"),
            Manifest {
                files: vec![FileEntry {
                    path: "usr/lib/libfoo.so.1".into(),
                    kind: "symlink".into(),
                    mode: 0,
                    size: 0,
                    blake3: String::new(),
                    link: "libfoo.so.1.2.3".into(),
                }],
            },
            &[],
        );

        extract_package(&package, &root).unwrap();
        assert_eq!(
            fs::read_link(root.join("usr/lib/libfoo.so.1")).unwrap(),
            Path::new("libfoo.so.1.2.3")
        );
    }

    #[test]
    fn payload_symlink_target_must_match_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let package = tmp.path().join("bad-link.bulb");
        raw_package_entries(
            &package,
            meta("bad-link"),
            Manifest {
                files: vec![FileEntry {
                    path: "usr/lib/libfoo.so.1".into(),
                    kind: "symlink".into(),
                    mode: 0,
                    size: 0,
                    blake3: String::new(),
                    link: "libfoo.so.1.2.3".into(),
                }],
            },
            &[("usr/lib/libfoo.so.1", tar::EntryType::Symlink, "evil", b"")],
        );

        let err = extract_package(&package, &root).unwrap_err();
        assert!(
            format!("{err:#}").contains("symlink target mismatch"),
            "error: {err:#}"
        );
        assert!(!root.join("usr/lib/libfoo.so.1").exists());
    }
}
