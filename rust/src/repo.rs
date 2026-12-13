use crate::model::{
    Meta, RecipeCatalog, RecipeEntry, RepoEntry, RepoIndex, RepoKind, RepoTrust, StoreMeta,
};
use crate::pkg;
use crate::util::{atomic_write, safe_file_name, sha256_file};
use anyhow::{Context, Result};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct Repo {
    pub name: String,
    pub url: String,
    pub arch: String,
    pub pubkey: Option<VerifyingKey>,
    pub trust: RepoTrust,
    pub kind: RepoKind,
    pub enabled: bool,
    pub key_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoConfig {
    pub name: String,
    pub url: String,
    pub trust: RepoTrust,
    #[serde(default)]
    pub kind: RepoKind,
    #[serde(default = "enabled")]
    pub enabled: bool,
    #[serde(default = "default_arch")]
    pub arch: String,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub key_fingerprint: Option<String>,
}

fn enabled() -> bool {
    true
}

fn default_arch() -> String {
    "x86_64".into()
}

fn canonical_arch(arch: &str) -> &str {
    match arch {
        "amd64" => "x86_64",
        "arm64" => "aarch64",
        "i386" | "i686" => "i686",
        _ => arch,
    }
}

pub fn arch_compatible(package: &str, repo: &str) -> bool {
    matches!(package, "any" | "all" | "noarch") || canonical_arch(package) == canonical_arch(repo)
}

pub fn target_arch(repos: &[Repo]) -> Result<String> {
    let Some(first) = repos.first() else {
        return Ok(std::env::consts::ARCH.into());
    };
    let arch = canonical_arch(&first.arch).to_string();
    for repo in &repos[1..] {
        if canonical_arch(&repo.arch) != arch {
            anyhow::bail!(
                "repository {} architecture {} does not match {arch}",
                repo.name,
                repo.arch
            );
        }
    }
    Ok(arch)
}

pub fn config_path(root: &Path) -> PathBuf {
    root.join("etc/bulb/repos.json")
}

pub fn parse_key(text: &str) -> Result<VerifyingKey> {
    let raw = hex::decode(text).context("repo public key is not hex")?;
    let arr: [u8; 32] = raw
        .as_slice()
        .try_into()
        .map_err(|_| anyhow::anyhow!("repo public key must be 32 bytes"))?;
    Ok(VerifyingKey::from_bytes(&arr)?)
}

pub fn key_fingerprint(key: &VerifyingKey) -> String {
    blake3::hash(key.as_bytes()).to_hex().to_string()
}

fn legacy_configs(root: &Path) -> Result<Vec<RepoConfig>> {
    let p = root.join("etc/bulb/repos.conf");
    if !p.exists() {
        return Ok(vec![]);
    }
    let text = fs::read_to_string(&p)?;
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 3 {
            anyhow::bail!("bad repos.conf line: {line}");
        }
        let key = (f.len() >= 4).then(|| f[3].to_string());
        let key_fingerprint = key
            .as_deref()
            .map(parse_key)
            .transpose()?
            .as_ref()
            .map(key_fingerprint);
        out.push(RepoConfig {
            name: f[0].to_string(),
            url: f[1].to_string(),
            trust: RepoTrust::Official,
            kind: RepoKind::Package,
            enabled: true,
            arch: f[2].to_string(),
            key,
            key_fingerprint,
        });
    }
    Ok(out)
}

pub fn configs(root: &Path) -> Result<Vec<RepoConfig>> {
    let p = config_path(root);
    if p.exists() {
        Ok(serde_json::from_slice(&fs::read(p)?).context("parse etc/bulb/repos.json")?)
    } else {
        legacy_configs(root)
    }
}

fn repo_from_config(c: RepoConfig) -> Result<Repo> {
    safe_file_name(&c.name)?;
    if c.name.chars().any(char::is_whitespace) {
        anyhow::bail!("repository name must contain no whitespace");
    }
    if c.url.is_empty() {
        anyhow::bail!("repository {} has no URL", c.name);
    }
    if c.arch.is_empty() {
        anyhow::bail!("repository {} has no architecture", c.name);
    }
    safe_file_name(&c.arch)?;
    let pubkey = c.key.as_deref().map(parse_key).transpose()?;
    let actual_fingerprint = pubkey.as_ref().map(key_fingerprint);
    if c.key_fingerprint.is_some() && pubkey.is_none() {
        anyhow::bail!("repository {} has a fingerprint but no key", c.name);
    }
    if let (Some(stored), Some(actual)) = (&c.key_fingerprint, &actual_fingerprint) {
        if stored != actual {
            anyhow::bail!("repository {} key fingerprint mismatch", c.name);
        }
    }
    Ok(Repo {
        name: c.name,
        url: c.url,
        arch: c.arch,
        pubkey,
        trust: c.trust,
        kind: c.kind,
        enabled: c.enabled,
        key_fingerprint: actual_fingerprint.or(c.key_fingerprint),
    })
}

pub fn repos(root: &Path) -> Result<Vec<Repo>> {
    let configs = configs(root)?;
    let mut names = HashSet::new();
    configs
        .into_iter()
        .map(|c| {
            if !names.insert(c.name.clone()) {
                anyhow::bail!("duplicate repository name: {}", c.name);
            }
            repo_from_config(c)
        })
        .collect()
}

pub fn save_configs(root: &Path, configs: &[RepoConfig]) -> Result<()> {
    for c in configs {
        repo_from_config(c.clone())?;
    }
    let mut data = serde_json::to_vec_pretty(configs)?;
    data.push(b'\n');
    atomic_write(&config_path(root), &data)
}

pub fn add(root: &Path, config: RepoConfig) -> Result<()> {
    let mut configs = configs(root)?;
    if configs.iter().any(|c| c.name == config.name) {
        anyhow::bail!("repository already exists: {}", config.name);
    }
    configs.push(config);
    save_configs(root, &configs)
}

pub fn remove(root: &Path, name: &str) -> Result<bool> {
    let mut configs = configs(root)?;
    let before = configs.len();
    configs.retain(|c| c.name != name);
    if configs.len() == before {
        return Ok(false);
    }
    save_configs(root, &configs)?;
    Ok(true)
}

fn open_url(url: &str) -> Result<Box<dyn Read>> {
    if let Some(path) = url.strip_prefix("file://") {
        Ok(Box::new(
            fs::File::open(path).with_context(|| format!("read {path}"))?,
        ))
    } else if url.starts_with("http://") || url.starts_with("https://") {
        let response = ureq::get(url)
            .call()
            .with_context(|| format!("GET {url}"))?;
        Ok(Box::new(response.into_reader()))
    } else {
        Ok(Box::new(
            fs::File::open(url).with_context(|| format!("read {url}"))?,
        ))
    }
}

fn read_url_limited(base: &str, file: &str, max: u64) -> Result<Vec<u8>> {
    safe_file_name(file)?;
    let base = base.trim_end_matches('/');
    let url = format!("{base}/{file}");
    let mut reader = open_url(&url)?;
    let mut bytes = Vec::new();
    let mut limited = std::io::Read::take(&mut reader, max.saturating_add(1));
    std::io::copy(&mut limited, &mut bytes)?;
    if bytes.len() as u64 > max {
        anyhow::bail!("{file} exceeds the {max}-byte size limit");
    }
    Ok(bytes)
}

/// Stream a repository file into `dst` through a temp file, verifying size
/// and BLAKE3 before the atomic rename. Peak memory is one read buffer, not
/// the package size; a failed download leaves neither `dst` nor a temp file.
fn download_file(dst: &Path, repo: &Repo, file: &str, size: u64, hash: &str) -> Result<()> {
    safe_file_name(file)?;
    let base = repo.url.trim_end_matches('/');
    let url = format!("{base}/{file}");
    let mut reader = open_url(&url)?;
    let parent = dst
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mode = fs::metadata(dst)
        .map(|metadata| metadata.permissions().mode() & 0o7777)
        .unwrap_or(0o644);
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    let mut hasher = blake3::Hasher::new();
    let mut written = 0u64;
    let mut buf = [0u8; 64 * 1024];
    {
        let mut out = std::io::BufWriter::new(tmp.as_file_mut());
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            written += n as u64;
            if written > size {
                anyhow::bail!("{file} exceeds the {size}-byte size limit");
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
        }
        out.flush()?;
    }
    if hasher.finalize().to_hex().to_string() != hash || written != size {
        anyhow::bail!("{}: hash or size mismatch from {}", file, repo.name);
    }
    tmp.as_file().sync_all()?;
    tmp.persist(dst).map_err(|e| e.error)?;
    Ok(())
}

fn verify_signature(repo: &Repo, file: &str, bytes: &[u8]) -> Result<()> {
    let Some(pk) = &repo.pubkey else {
        return Ok(());
    };
    let sig_hex = String::from_utf8(read_url_limited(&repo.url, &format!("{file}.sig"), 4096)?)
        .context("repository signature is not text")?;
    verify_bytes(pk, bytes, &hex::decode(sig_hex.trim())?)
        .with_context(|| format!("{} signature mismatch", repo.name))
}

/// Store metadata comes from remote indexes, so bound it to what the store UI
/// can safely consume: a plain icon path/name, single-line text, http(s) links.
fn validate_store_meta(store: &StoreMeta) -> Result<()> {
    let text = store
        .icon
        .iter()
        .chain(store.license.iter())
        .chain(store.homepage.iter())
        .chain(store.summary.iter())
        .chain(store.upstream_version.iter())
        .chain(store.screenshots.iter());
    for value in text {
        if value.chars().any(char::is_control) {
            anyhow::bail!("store metadata contains control characters: {value:?}");
        }
    }
    if let Some(icon) = &store.icon {
        if icon.is_empty()
            || (icon.contains('/') && !icon.starts_with('/'))
            || icon.split('/').any(|part| part == "..")
        {
            anyhow::bail!("invalid store icon: {icon:?}");
        }
    }
    for url in store.homepage.iter().chain(store.screenshots.iter()) {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            anyhow::bail!("store metadata URL is not http(s): {url}");
        }
    }
    Ok(())
}

fn validate_package_entry(entry: &RepoEntry) -> Result<()> {
    safe_file_name(&entry.file)?;
    pkg::validate_meta(&entry.meta)?;
    validate_store_meta(&entry.meta.store)?;
    if entry.meta.arch.is_empty() {
        anyhow::bail!("{} has no architecture", entry.file);
    }
    if !pkg::valid_blake3(&entry.blake3) {
        anyhow::bail!("{} has an invalid BLAKE3 hash", entry.file);
    }
    Ok(())
}

fn validate_recipe_entry(entry: &RecipeEntry) -> Result<()> {
    safe_file_name(&entry.file)?;
    safe_file_name(&entry.name)?;
    safe_file_name(&entry.version)?;
    validate_store_meta(&entry.store)?;
    if !pkg::valid_blake3(&entry.blake3) {
        anyhow::bail!("{} has an invalid BLAKE3 hash", entry.file);
    }
    Ok(())
}

pub fn load_index(repo: &Repo, insecure: bool) -> Result<RepoIndex> {
    if !insecure && repo.pubkey.is_none() {
        anyhow::bail!("repo {} has no trusted key (use --insecure)", repo.name);
    }
    let bytes = read_url_limited(&repo.url, "index.json", 16 * 1024 * 1024)?;
    verify_signature(repo, "index.json", &bytes)?;
    let mut idx: RepoIndex = serde_json::from_slice(&bytes).context("parse index.json")?;
    if idx.version != 2 {
        anyhow::bail!("unsupported package index version: {}", idx.version);
    }
    for entry in &idx.packages {
        validate_package_entry(entry)?;
    }
    idx.packages
        .retain(|entry| arch_compatible(&entry.meta.arch, &repo.arch));
    Ok(idx)
}

pub fn load_recipe_catalog(repo: &Repo, insecure: bool) -> Result<RecipeCatalog> {
    if !insecure && repo.pubkey.is_none() {
        anyhow::bail!("repo {} has no trusted key (use --insecure)", repo.name);
    }
    let bytes = read_url_limited(&repo.url, "recipes.json", 16 * 1024 * 1024)?;
    verify_signature(repo, "recipes.json", &bytes)?;
    let catalog: RecipeCatalog = serde_json::from_slice(&bytes).context("parse recipes.json")?;
    if catalog.version != 1 {
        anyhow::bail!("unsupported recipe catalog version: {}", catalog.version);
    }
    for entry in &catalog.recipes {
        validate_recipe_entry(entry)?;
    }
    Ok(catalog)
}

/// Identity of a local index file: a changed index must not be served from
/// the cache. Remote URLs cannot be checked without fetching them, so they
/// are keyed by URL alone.
/// ponytail: metadata fingerprint, upgrade to a content hash if a same-size
/// rewrite within one timestamp tick ever matters.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FileStamp {
    ino: u64,
    len: u64,
    secs: u64,
    nanos: u32,
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(FileStamp {
        ino: meta.ino(),
        len: meta.len(),
        secs: mtime.as_secs(),
        nanos: mtime.subsec_nanos(),
    })
}

fn local_index_stamps(repo: &Repo) -> Option<(Option<FileStamp>, Option<FileStamp>)> {
    let base = if let Some(path) = repo.url.strip_prefix("file://") {
        path
    } else if repo.url.starts_with("http://") || repo.url.starts_with("https://") {
        return None;
    } else {
        &repo.url
    };
    let base = base.trim_end_matches('/');
    Some((
        file_stamp(&Path::new(base).join("index.json")),
        file_stamp(&Path::new(base).join("index.json.sig")),
    ))
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct IndexKey {
    root: PathBuf,
    insecure: bool,
    repo: String,
    url: String,
    arch: String,
    key_fingerprint: Option<String>,
    stamps: Option<(Option<FileStamp>, Option<FileStamp>)>,
}

impl IndexKey {
    fn new(root: &Path, repo: &Repo, insecure: bool) -> Self {
        Self {
            root: root.to_path_buf(),
            insecure,
            repo: repo.name.clone(),
            url: repo.url.clone(),
            arch: repo.arch.clone(),
            key_fingerprint: repo.key_fingerprint.clone(),
            stamps: local_index_stamps(repo),
        }
    }
}

/// Parsed package indexes kept for the rest of the process: solver, search
/// and list paths that call [`all`] again reuse one parse instead of
/// fetching, deserializing and validating the index every time.
#[derive(Default)]
struct IndexCache {
    entries: HashMap<IndexKey, RepoIndex>,
    loads: usize,
}

impl IndexCache {
    fn get(&mut self, root: &Path, repo: &Repo, insecure: bool) -> Result<&RepoIndex> {
        match self.entries.entry(IndexKey::new(root, repo, insecure)) {
            Entry::Occupied(slot) => Ok(slot.into_mut()),
            Entry::Vacant(slot) => {
                let index = load_index(repo, insecure)?;
                self.loads += 1;
                Ok(slot.insert(index))
            }
        }
    }
}

fn cached_index(root: &Path, repo: &Repo, insecure: bool) -> Result<RepoIndex> {
    static CACHE: OnceLock<Mutex<IndexCache>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(IndexCache::default()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.get(root, repo, insecure).cloned()
}

pub fn all(root: &Path, insecure: bool) -> Result<(Vec<Repo>, Vec<RepoEntry>)> {
    let repos: Vec<Repo> = repos(root)?
        .into_iter()
        .filter(|r| r.enabled && r.kind == RepoKind::Package)
        .collect();
    target_arch(&repos)?;
    let mut entries = Vec::new();
    for r in &repos {
        let index = cached_index(root, r, insecure)?;
        entries.extend(index.packages.into_iter().map(|mut entry| {
            entry.repo = r.name.clone();
            entry.trust = Some(r.trust);
            entry
        }));
    }
    Ok((repos, entries))
}

pub fn recipes(root: &Path, insecure: bool) -> Result<(Vec<Repo>, Vec<RecipeEntry>)> {
    let repos: Vec<Repo> = repos(root)?
        .into_iter()
        .filter(|r| r.enabled && r.kind == RepoKind::Recipe)
        .collect();
    let mut entries = Vec::new();
    for r in &repos {
        let mut catalog = load_recipe_catalog(r, insecure)?;
        for entry in &mut catalog.recipes {
            entry.repo = r.name.clone();
            entry.trust = Some(r.trust);
        }
        entries.extend(catalog.recipes);
    }
    Ok((repos, entries))
}

fn cached_or_download(
    dst: &Path,
    repo: &Repo,
    file: &str,
    size: u64,
    hash: &str,
    insecure: bool,
) -> Result<PathBuf> {
    if !insecure && repo.pubkey.is_none() {
        anyhow::bail!("repo {} has no trusted key (use --insecure)", repo.name);
    }
    if dst.exists() {
        let (h, n) = sha256_file(dst)?;
        if h == hash && n == size {
            return Ok(dst.to_path_buf());
        }
    }
    download_file(dst, repo, file, size, hash)?;
    Ok(dst.to_path_buf())
}

pub fn download(root: &Path, repos: &[Repo], entry: &RepoEntry, insecure: bool) -> Result<PathBuf> {
    validate_package_entry(entry)?;
    let repo = repos
        .iter()
        .find(|r| r.name == entry.repo)
        .with_context(|| format!("package {} has no source repository", entry.meta.name))?;
    if !arch_compatible(&entry.meta.arch, &repo.arch) {
        anyhow::bail!(
            "package {} architecture {} is incompatible with repository {} ({})",
            entry.meta.name,
            entry.meta.arch,
            repo.name,
            repo.arch
        );
    }
    let dst = root.join("var/cache/bulb").join(&entry.file);
    cached_or_download(&dst, repo, &entry.file, entry.size, &entry.blake3, insecure)
}

pub fn download_recipe(
    root: &Path,
    repos: &[Repo],
    entry: &RecipeEntry,
    insecure: bool,
) -> Result<PathBuf> {
    validate_recipe_entry(entry)?;
    let repo = repos
        .iter()
        .find(|r| r.name == entry.repo)
        .with_context(|| format!("recipe {} has no source repository", entry.name))?;
    let dst = root
        .join("var/cache/bulb/recipes")
        .join(&repo.name)
        .join(&entry.file);
    cached_or_download(&dst, repo, &entry.file, entry.size, &entry.blake3, insecure)
}

pub fn keygen(path: &Path) -> Result<String> {
    let sk = SigningKey::generate(&mut OsRng);
    crate::util::atomic_write_private(path, hex::encode(sk.to_bytes()).as_bytes())?;
    Ok(hex::encode(sk.verifying_key().to_bytes()))
}

fn read_signing_key(path: &Path) -> Result<SigningKey> {
    let raw = hex::decode(fs::read_to_string(path)?.trim())?;
    let arr: [u8; 32] = raw
        .as_slice()
        .try_into()
        .map_err(|_| anyhow::anyhow!("signing key must be 32 bytes"))?;
    Ok(SigningKey::from_bytes(&arr))
}

fn write_signed(dir: &Path, file: &str, bytes: &[u8], key: &SigningKey) -> Result<()> {
    fs::create_dir_all(dir)?;
    atomic_write(
        &dir.join(format!("{file}.sig")),
        hex::encode(key.sign(bytes).to_bytes()).as_bytes(),
    )?;
    atomic_write(&dir.join(file), bytes)
}

pub fn repo_add(dir: &Path, key_path: &Path, packages: &[PathBuf]) -> Result<usize> {
    let sk = read_signing_key(key_path)?;
    let mut entries = Vec::new();
    for p in packages {
        let meta: Meta = pkg::read_meta(p)?;
        let (hash, size) = sha256_file(p)?;
        let entry = RepoEntry {
            meta,
            file: p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            size,
            blake3: hash,
            repo: String::new(),
            trust: None,
        };
        validate_package_entry(&entry)?;
        entries.push(entry);
    }
    entries.sort_by(|a, b| {
        a.meta
            .name
            .cmp(&b.meta.name)
            .then_with(|| a.meta.version.cmp(&b.meta.version))
    });
    let idx = RepoIndex {
        version: 2,
        packages: entries,
    };
    let bytes = serde_json::to_vec_pretty(&idx)?;
    write_signed(dir, "index.json", &bytes, &sk)?;
    Ok(idx.packages.len())
}

pub fn recipe_add(dir: &Path, key_path: &Path, recipes: &[PathBuf]) -> Result<usize> {
    let sk = read_signing_key(key_path)?;
    let mut entries = Vec::new();
    let mut sources = Vec::new();
    let mut files = HashSet::new();
    for path in recipes {
        let recipe = crate::recipe::load(path)?;
        let basename = path
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("recipe path has no filename: {}", path.display()))?
            .to_string_lossy()
            .to_string();
        let file = if basename == "recipe.toml" {
            format!("{}-{}.toml", recipe.package.name, recipe.package.version)
        } else {
            basename
        };
        if !files.insert(file.clone()) {
            anyhow::bail!("duplicate recipe filename: {file}");
        }
        let mut hasher = blake3::Hasher::new();
        let size = std::io::copy(&mut fs::File::open(path)?, &mut hasher)?;
        let store = StoreMeta {
            license: Some(recipe.package.license.clone()).filter(|l| !l.is_empty()),
            ..Default::default()
        };
        let entry = RecipeEntry {
            name: recipe.package.name,
            version: recipe.package.version,
            desc: recipe.package.desc,
            deps: recipe.package.deps,
            file: file.clone(),
            size,
            blake3: hasher.finalize().to_hex().to_string(),
            store,
            repo: String::new(),
            trust: None,
        };
        validate_recipe_entry(&entry)?;
        entries.push(entry);
        sources.push((path.clone(), file));
    }
    fs::create_dir_all(dir)?;
    for (path, file) in sources {
        let target = dir.join(file);
        if let Ok(target) = target.canonicalize() {
            if path.canonicalize()? == target {
                continue;
            }
        }
        fs::copy(path, &target)?;
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.version.cmp(&b.version)));
    let catalog = RecipeCatalog {
        version: 1,
        recipes: entries,
    };
    let bytes = serde_json::to_vec_pretty(&catalog)?;
    write_signed(dir, "recipes.json", &bytes, &sk)?;
    Ok(catalog.recipes.len())
}

#[allow(dead_code)]
pub fn verify_bytes(pk: &VerifyingKey, bytes: &[u8], sig: &[u8]) -> Result<()> {
    let s = Signature::from_slice(sig)?;
    pk.verify(bytes, &s)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn config(name: &str, trust: RepoTrust) -> RepoConfig {
        RepoConfig {
            name: name.into(),
            url: format!("file://{name}"),
            trust,
            kind: RepoKind::Package,
            enabled: true,
            arch: "x86_64".into(),
            key: None,
            key_fingerprint: None,
        }
    }

    #[test]
    fn index_cache_parses_once_per_key_and_reloads_changed_index() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("repo");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.json"), b"{\"version\":2,\"packages\":[]}").unwrap();
        let repo = file_repo(&dir);
        let mut cache = IndexCache::default();

        cache.get(tmp.path(), &repo, true).unwrap();
        cache.get(tmp.path(), &repo, true).unwrap();
        assert_eq!(cache.loads, 1, "unchanged index must be parsed once");

        let other = tempfile::tempdir().unwrap();
        cache.get(other.path(), &repo, true).unwrap();
        assert_eq!(cache.loads, 2, "a different root is a different key");

        fs::write(dir.join("index.json"), b"{\"version\":2,\"packages\":[]} ").unwrap();
        cache.get(tmp.path(), &repo, true).unwrap();
        assert_eq!(cache.loads, 3, "an edited index must be reparsed");
    }

    #[test]
    fn cached_index_is_restamped_with_current_repository_trust() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("repo");
        fs::create_dir_all(&dir).unwrap();
        let entry = RepoEntry {
            meta: Meta {
                name: "foo".into(),
                version: "1.0".into(),
                arch: "x86_64".into(),
                ..Default::default()
            },
            file: "foo.bulb".into(),
            size: 0,
            blake3: "00".repeat(32),
            repo: String::new(),
            trust: None,
        };
        let bytes = serde_json::to_vec(&RepoIndex {
            version: 2,
            packages: vec![entry],
        })
        .unwrap();
        fs::write(dir.join("index.json"), bytes).unwrap();
        let repo_config = |trust| RepoConfig {
            url: format!("file://{}", dir.display()),
            ..config("core", trust)
        };
        save_configs(tmp.path(), &[repo_config(RepoTrust::Official)]).unwrap();
        let (_, first) = all(tmp.path(), true).unwrap();
        assert_eq!(first[0].trust, Some(RepoTrust::Official));

        save_configs(tmp.path(), &[repo_config(RepoTrust::Community)]).unwrap();
        let (_, second) = all(tmp.path(), true).unwrap();
        assert_eq!(second[0].trust, Some(RepoTrust::Community));
        assert_eq!(second[0].repo, "core");
    }

    #[test]
    fn generated_signing_key_is_private() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("key");
        keygen(&path).unwrap();
        let mode = fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn config_roundtrip_add_and_remove() {
        let tmp = tempfile::tempdir().unwrap();
        add(tmp.path(), config("core", RepoTrust::Official)).unwrap();
        add(tmp.path(), config("bur", RepoTrust::Community)).unwrap();
        let loaded = repos(tmp.path()).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[1].trust, RepoTrust::Community);
        assert!(config_path(tmp.path()).is_file());
        assert!(add(tmp.path(), config("core", RepoTrust::Official)).is_err());
        assert!(remove(tmp.path(), "bur").unwrap());
        assert!(!remove(tmp.path(), "bur").unwrap());
        assert_eq!(repos(tmp.path()).unwrap().len(), 1);
    }

    #[test]
    fn legacy_repos_conf_is_read_as_official() {
        let tmp = tempfile::tempdir().unwrap();
        let etc = tmp.path().join("etc/bulb");
        fs::create_dir_all(&etc).unwrap();
        fs::write(etc.join("repos.conf"), "core file:///repo x86_64\n").unwrap();
        let loaded = repos(tmp.path()).unwrap();
        assert_eq!(loaded[0].trust, RepoTrust::Official);
        assert!(loaded[0].enabled);
    }

    #[test]
    fn disabled_repos_are_not_synced() {
        let tmp = tempfile::tempdir().unwrap();
        let mut disabled = config("disabled", RepoTrust::Community);
        disabled.enabled = false;
        save_configs(tmp.path(), &[disabled]).unwrap();
        let (repos, entries) = all(tmp.path(), false).unwrap();
        assert!(repos.is_empty());
        assert!(entries.is_empty());
    }

    #[test]
    fn bad_index_signature_rejects_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let key_path = tmp.path().join("key");
        let public = keygen(&key_path).unwrap();
        let dir = tmp.path().join("repo");
        repo_add(&dir, &key_path, &[]).unwrap();
        let mut c = config("core", RepoTrust::Official);
        c.url = format!("file://{}", dir.display());
        c.key = Some(public.clone());
        c.key_fingerprint = Some(key_fingerprint(&parse_key(&public).unwrap()));
        save_configs(tmp.path(), &[c]).unwrap();
        // Signed index with a configured key is accepted.
        assert!(all(tmp.path(), false).is_ok());
        fs::write(dir.join("index.json"), b"{\"version\":2,\"packages\":[]}").unwrap();
        let err = all(tmp.path(), false).unwrap_err();
        assert!(err.to_string().contains("signature mismatch"), "{err}");
        // --insecure does not bypass a bad signature when a key is configured.
        let err = all(tmp.path(), true).unwrap_err();
        assert!(err.to_string().contains("signature mismatch"), "{err}");
    }

    #[test]
    fn keyless_index_refused_by_default_allowed_under_insecure() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("repo");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.json"), b"{\"version\":2,\"packages\":[]}").unwrap();
        let mut c = config("core", RepoTrust::Official);
        c.url = format!("file://{}", dir.display());
        assert!(c.key.is_none());
        save_configs(tmp.path(), &[c]).unwrap();
        let err = all(tmp.path(), false).unwrap_err();
        assert!(err.to_string().contains("no trusted key"), "{err}");
        let (repos, entries) = all(tmp.path(), true).unwrap();
        assert_eq!(repos.len(), 1);
        assert!(entries.is_empty());
    }

    #[test]
    fn key_fingerprint_mismatch_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let key_path = tmp.path().join("key");
        let public = keygen(&key_path).unwrap();
        let mut c = config("core", RepoTrust::Official);
        c.key = Some(public);
        c.key_fingerprint = Some("00".repeat(32));
        let err = save_configs(tmp.path(), &[c]).unwrap_err();
        assert!(err.to_string().contains("fingerprint mismatch"), "{err}");
    }

    #[test]
    fn x86_64_repository_does_not_expose_incompatible_packages() {
        let tmp = tempfile::tempdir().unwrap();
        let key = tmp.path().join("key");
        let public = keygen(&key).unwrap();
        let dir = tmp.path().join("repo");
        fs::create_dir_all(&dir).unwrap();
        let entry = |arch: &str| RepoEntry {
            meta: Meta {
                name: "foo".into(),
                version: "1.0".into(),
                arch: arch.into(),
                ..Default::default()
            },
            file: format!("foo-{arch}.bulb"),
            size: 0,
            blake3: "00".repeat(32),
            repo: String::new(),
            trust: None,
        };
        let bytes = serde_json::to_vec(&RepoIndex {
            version: 2,
            packages: vec![entry("x86_64"), entry("aarch64")],
        })
        .unwrap();
        let secret = hex::decode(fs::read_to_string(&key).unwrap().trim()).unwrap();
        let signing_key = SigningKey::from_bytes(&secret.try_into().unwrap());
        fs::write(dir.join("index.json"), &bytes).unwrap();
        fs::write(
            dir.join("index.json.sig"),
            hex::encode(signing_key.sign(&bytes).to_bytes()),
        )
        .unwrap();
        let mut c = config("core", RepoTrust::Official);
        c.url = format!("file://{}", dir.display());
        c.key = Some(public);
        save_configs(tmp.path(), &[c]).unwrap();

        let (_, entries) = all(tmp.path(), false).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].meta.arch, "x86_64");
    }

    #[test]
    fn loaded_entries_get_repository_provenance() {
        let tmp = tempfile::tempdir().unwrap();
        let key_path = tmp.path().join("key");
        let public = keygen(&key_path).unwrap();
        let dir = tmp.path().join("repo");
        fs::create_dir_all(&dir).unwrap();
        let entry = RepoEntry {
            meta: Meta {
                name: "foo".into(),
                version: "1.0".into(),
                arch: "x86_64".into(),
                store: StoreMeta {
                    icon: Some("foo".into()),
                    license: Some("MIT".into()),
                    size: Some(99),
                    ..Default::default()
                },
                ..Default::default()
            },
            file: "foo.bulb".into(),
            size: 0,
            blake3: "00".repeat(32),
            repo: String::new(),
            trust: None,
        };
        let bytes = serde_json::to_vec(&RepoIndex {
            version: 2,
            packages: vec![entry],
        })
        .unwrap();
        let secret = hex::decode(fs::read_to_string(&key_path).unwrap().trim()).unwrap();
        let signing_key = SigningKey::from_bytes(&secret.try_into().unwrap());
        fs::write(dir.join("index.json"), &bytes).unwrap();
        fs::write(
            dir.join("index.json.sig"),
            hex::encode(signing_key.sign(&bytes).to_bytes()),
        )
        .unwrap();
        let mut c = config("bur", RepoTrust::Community);
        c.url = format!("file://{}", dir.display());
        c.key = Some(public);
        save_configs(tmp.path(), &[c]).unwrap();
        let (_, entries) = all(tmp.path(), false).unwrap();
        assert_eq!(entries[0].repo, "bur");
        assert_eq!(entries[0].trust, Some(RepoTrust::Community));
        // New optional fields survive the signed index roundtrip.
        assert_eq!(entries[0].meta.store.icon.as_deref(), Some("foo"));
        assert_eq!(entries[0].meta.store.license.as_deref(), Some("MIT"));
        assert_eq!(entries[0].meta.store.size, Some(99));
    }

    #[test]
    fn store_metadata_validation_rejects_unsafe_values() {
        let mut store = StoreMeta {
            icon: Some("firefox".into()),
            ..Default::default()
        };
        assert!(validate_store_meta(&store).is_ok());
        store.icon = Some("/usr/share/icons/hicolor/128x128/apps/firefox.png".into());
        store.homepage = Some("https://mozilla.org".into());
        store.screenshots = vec!["https://mozilla.org/shot.png".into()];
        assert!(validate_store_meta(&store).is_ok());

        for bad in ["", "../escape.png", "relative/path.png", "ico\nn"] {
            store.icon = Some(bad.into());
            assert!(validate_store_meta(&store).is_err(), "{bad:?}");
        }
        store.icon = None;
        store.homepage = Some("javascript:alert(1)".into());
        assert!(validate_store_meta(&store).is_err());
        store.homepage = None;
        store.screenshots = vec!["file:///etc/passwd".into()];
        assert!(validate_store_meta(&store).is_err());
    }

    #[test]
    fn repository_kind_defaults_to_package_and_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let mut recipe = config("recipes", RepoTrust::Official);
        recipe.kind = RepoKind::Recipe;
        save_configs(tmp.path(), &[recipe]).unwrap();
        let loaded = repos(tmp.path()).unwrap();
        assert_eq!(loaded[0].kind, RepoKind::Recipe);
        let value = serde_json::to_value(configs(tmp.path()).unwrap()).unwrap();
        assert_eq!(value[0]["kind"], "recipe");
    }

    #[test]
    fn signed_recipe_catalog_rejects_tampering() {
        let tmp = tempfile::tempdir().unwrap();
        let key = tmp.path().join("key");
        let public = keygen(&key).unwrap();
        let dir = tmp.path().join("repo");
        let recipe = tmp.path().join("hello.toml");
        fs::write(
            &recipe,
            "[package]\nname = \"hello\"\nversion = \"1.0\"\nlicense = \"MIT\"\n",
        )
        .unwrap();
        recipe_add(&dir, &key, &[recipe]).unwrap();
        let mut c = config("recipes", RepoTrust::Official);
        c.kind = RepoKind::Recipe;
        c.url = format!("file://{}", dir.display());
        c.key = Some(public);
        save_configs(tmp.path(), &[c]).unwrap();
        let (_, entries) = recipes(tmp.path(), false).unwrap();
        assert_eq!(entries[0].name, "hello");
        assert_eq!(entries[0].store.license.as_deref(), Some("MIT"));

        let mut bytes = fs::read(dir.join("recipes.json")).unwrap();
        bytes.push(b' ');
        fs::write(dir.join("recipes.json"), bytes).unwrap();
        let err = recipes(tmp.path(), false).unwrap_err();
        assert!(err.to_string().contains("signature mismatch"));
    }

    #[test]
    fn recipe_catalog_download_verifies_unique_source_files() {
        let tmp = tempfile::tempdir().unwrap();
        let key = tmp.path().join("key");
        let public = keygen(&key).unwrap();
        let repo_dir = tmp.path().join("repo");
        let alpha_dir = tmp.path().join("alpha");
        let beta_dir = tmp.path().join("beta");
        fs::create_dir_all(&alpha_dir).unwrap();
        fs::create_dir_all(&beta_dir).unwrap();
        let alpha = alpha_dir.join("recipe.toml");
        let beta = beta_dir.join("recipe.toml");
        fs::write(&alpha, "[package]\nname = \"alpha\"\nversion = \"1.0\"\n").unwrap();
        fs::write(&beta, "[package]\nname = \"beta\"\nversion = \"1.0\"\n").unwrap();

        recipe_add(&repo_dir, &key, &[alpha.clone(), beta.clone()]).unwrap();
        let mut c = config("recipes", RepoTrust::Official);
        c.kind = RepoKind::Recipe;
        c.url = format!("file://{}", repo_dir.display());
        c.key = Some(public);
        save_configs(tmp.path(), &[c]).unwrap();
        let (repos, entries) = recipes(tmp.path(), false).unwrap();
        assert_eq!(entries.len(), 2);
        for (entry, source) in entries.iter().zip([&alpha, &beta]) {
            assert_eq!(
                entry.blake3,
                blake3::hash(&fs::read(source).unwrap())
                    .to_hex()
                    .to_string()
            );
            let downloaded = download_recipe(tmp.path(), &repos, entry, false).unwrap();
            assert_eq!(fs::read(downloaded).unwrap(), fs::read(source).unwrap());
        }
        assert_eq!(entries[0].file, "alpha-1.0.toml");
        assert_eq!(entries[1].file, "beta-1.0.toml");
    }

    #[test]
    fn recipe_add_rejects_duplicate_generated_filenames() {
        let tmp = tempfile::tempdir().unwrap();
        let key = tmp.path().join("key");
        keygen(&key).unwrap();
        let first = tmp.path().join("first/recipe.toml");
        let second = tmp.path().join("second/recipe.toml");
        fs::create_dir_all(first.parent().unwrap()).unwrap();
        fs::create_dir_all(second.parent().unwrap()).unwrap();
        fs::write(&first, "[package]\nname = \"first\"\nversion = \"1.0\"\n").unwrap();
        fs::write(&second, "[package]\nname = \"first\"\nversion = \"1.0\"\n").unwrap();

        let err = recipe_add(&tmp.path().join("repo"), &key, &[first, second]).unwrap_err();
        assert!(err.to_string().contains("duplicate recipe filename"));
        assert!(!tmp.path().join("repo/recipes.json").exists());
    }

    #[test]
    fn cache_hit_does_not_bypass_repository_key_policy() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = b"package";
        let hash = blake3::hash(bytes).to_hex().to_string();
        let cache = tmp.path().join("var/cache/bulb");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("foo.bulb"), bytes).unwrap();
        let entry = RepoEntry {
            meta: Meta {
                name: "foo".into(),
                version: "1".into(),
                arch: "x86_64".into(),
                ..Default::default()
            },
            file: "foo.bulb".into(),
            size: bytes.len() as u64,
            blake3: hash,
            repo: "unsigned".into(),
            trust: Some(RepoTrust::Official),
        };
        let repo = Repo {
            name: "unsigned".into(),
            url: "file:///missing".into(),
            arch: "x86_64".into(),
            pubkey: None,
            trust: RepoTrust::Official,
            kind: RepoKind::Package,
            enabled: true,
            key_fingerprint: None,
        };
        let err = download(tmp.path(), &[repo], &entry, false).unwrap_err();
        assert!(err.to_string().contains("no trusted key"));
    }

    #[test]
    fn package_download_uses_only_its_provenance_repository() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = b"package";
        let entry = RepoEntry {
            meta: Meta {
                name: "foo".into(),
                version: "1".into(),
                arch: "x86_64".into(),
                ..Default::default()
            },
            file: "foo.bulb".into(),
            size: bytes.len() as u64,
            blake3: blake3::hash(bytes).to_hex().to_string(),
            repo: "trusted".into(),
            trust: Some(RepoTrust::Official),
        };
        let other = Repo {
            name: "other".into(),
            url: tmp.path().display().to_string(),
            arch: "x86_64".into(),
            pubkey: None,
            trust: RepoTrust::Community,
            kind: RepoKind::Package,
            enabled: true,
            key_fingerprint: None,
        };
        fs::write(tmp.path().join("foo.bulb"), bytes).unwrap();
        let err = download(tmp.path(), &[other], &entry, true).unwrap_err();
        assert!(err.to_string().contains("no source repository"));
    }

    #[test]
    fn provenance_is_not_serialized_into_indexes() {
        let entry = RepoEntry {
            meta: Meta {
                name: "foo".into(),
                version: "1.0".into(),
                ..Default::default()
            },
            file: "foo.bulb".into(),
            size: 0,
            blake3: String::new(),
            repo: "bur".into(),
            trust: Some(RepoTrust::Community),
        };
        let value = serde_json::to_value(entry).unwrap();
        assert!(value.get("repo").is_none());
        assert!(value.get("trust").is_none());
    }

    fn file_repo(dir: &Path) -> Repo {
        Repo {
            name: "core".into(),
            url: format!("file://{}", dir.display()),
            arch: "x86_64".into(),
            pubkey: None,
            trust: RepoTrust::Official,
            kind: RepoKind::Package,
            enabled: true,
            key_fingerprint: None,
        }
    }

    fn package_entry(file: &str, bytes: &[u8]) -> RepoEntry {
        RepoEntry {
            meta: Meta {
                name: "foo".into(),
                version: "1".into(),
                arch: "x86_64".into(),
                ..Default::default()
            },
            file: file.into(),
            size: bytes.len() as u64,
            blake3: blake3::hash(bytes).to_hex().to_string(),
            repo: "core".into(),
            trust: Some(RepoTrust::Official),
        }
    }

    fn cache_files(root: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(root.join("var/cache/bulb")) else {
            return vec![];
        };
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn package_download_streams_to_cache_and_reuses_it() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        fs::create_dir_all(&source).unwrap();
        // Larger than the 64 KiB streaming buffer, so several reads happen.
        let bytes = vec![7u8; 300 * 1024];
        fs::write(source.join("foo.bulb"), &bytes).unwrap();
        let repo = file_repo(&source);
        let entry = package_entry("foo.bulb", &bytes);

        let path = download(tmp.path(), std::slice::from_ref(&repo), &entry, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(cache_files(tmp.path()), vec!["foo.bulb".to_string()]);

        // Cache hit: the source is gone, the verified file is reused.
        fs::remove_file(source.join("foo.bulb")).unwrap();
        let cached = download(tmp.path(), &[repo], &entry, true).unwrap();
        assert_eq!(cached, path);
        assert_eq!(fs::read(&cached).unwrap(), bytes);
    }

    #[test]
    fn truncated_download_is_rejected_and_leaves_no_temp() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        fs::create_dir_all(&source).unwrap();
        let bytes = vec![1u8; 4096];
        fs::write(source.join("foo.bulb"), &bytes[..100]).unwrap();
        let entry = package_entry("foo.bulb", &bytes);

        let err = download(tmp.path(), &[file_repo(&source)], &entry, true).unwrap_err();
        assert!(err.to_string().contains("hash or size mismatch"), "{err}");
        assert!(!tmp.path().join("var/cache/bulb/foo.bulb").exists());
        assert!(
            cache_files(tmp.path()).is_empty(),
            "{:?}",
            cache_files(tmp.path())
        );
    }

    #[test]
    fn oversized_download_is_rejected_and_leaves_no_temp() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        fs::create_dir_all(&source).unwrap();
        let bytes = vec![2u8; 4096];
        let mut oversized = bytes.clone();
        oversized.push(0xff);
        fs::write(source.join("foo.bulb"), &oversized).unwrap();
        let entry = package_entry("foo.bulb", &bytes);

        let err = download(tmp.path(), &[file_repo(&source)], &entry, true).unwrap_err();
        assert!(
            err.to_string().contains("exceeds the 4096-byte size limit"),
            "{err}"
        );
        assert!(
            cache_files(tmp.path()).is_empty(),
            "{:?}",
            cache_files(tmp.path())
        );
    }

    #[test]
    fn failed_refresh_keeps_the_previous_cache_file() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        fs::create_dir_all(&source).unwrap();
        let bytes = vec![3u8; 4096];
        fs::write(source.join("foo.bulb"), b"tampered").unwrap();
        let entry = package_entry("foo.bulb", &bytes);
        let cached = tmp.path().join("var/cache/bulb/foo.bulb");
        fs::create_dir_all(cached.parent().unwrap()).unwrap();
        fs::write(&cached, b"stale").unwrap();

        let err = download(tmp.path(), &[file_repo(&source)], &entry, true).unwrap_err();
        assert!(err.to_string().contains("hash or size mismatch"), "{err}");
        assert_eq!(fs::read(&cached).unwrap(), b"stale");
        assert_eq!(cache_files(tmp.path()), vec!["foo.bulb".to_string()]);
    }
}
