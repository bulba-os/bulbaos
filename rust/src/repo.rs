use crate::model::{Meta, RepoEntry, RepoIndex, RepoTrust};
use crate::pkg;
use crate::util::{atomic_write, sha256_file};
use anyhow::{Context, Result};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Repo {
    pub name: String,
    pub url: String,
    pub arch: String,
    pub pubkey: Option<VerifyingKey>,
    pub trust: RepoTrust,
    pub enabled: bool,
    pub key_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoConfig {
    pub name: String,
    pub url: String,
    pub trust: RepoTrust,
    #[serde(default = "enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub key_fingerprint: Option<String>,
}

fn enabled() -> bool {
    true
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
    if c.name.is_empty() || c.name.chars().any(char::is_whitespace) {
        anyhow::bail!("repository name must be non-empty and contain no whitespace");
    }
    if c.url.is_empty() {
        anyhow::bail!("repository {} has no URL", c.name);
    }
    let pubkey = c.key.as_deref().map(parse_key).transpose()?;
    let actual_fingerprint = pubkey.as_ref().map(key_fingerprint);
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

fn read_url(base: &str, file: &str) -> Result<Vec<u8>> {
    let base = base.trim_end_matches('/');
    let url = format!("{base}/{file}");
    if let Some(p) = url.strip_prefix("file://") {
        return Ok(fs::read(p).with_context(|| format!("read {p}"))?);
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        let resp = ureq::get(&url)
            .call()
            .with_context(|| format!("GET {url}"))?;
        let mut v = Vec::new();
        std::io::copy(&mut resp.into_reader(), &mut v)?;
        return Ok(v);
    }
    Ok(fs::read(&url).with_context(|| format!("read {url}"))?)
}

pub fn load_index(repo: &Repo) -> Result<RepoIndex> {
    let bytes = read_url(&repo.url, "index.json")?;
    if let Some(pk) = &repo.pubkey {
        let sig_hex = String::from_utf8(read_url(&repo.url, "index.json.sig")?)
            .context("index signature is not text")?;
        let sig_raw = hex::decode(sig_hex.trim())?;
        let sig = Signature::from_slice(&sig_raw)?;
        pk.verify(&bytes, &sig)
            .context("repository index signature mismatch")?;
    }
    let idx: RepoIndex = serde_json::from_slice(&bytes).context("parse index.json")?;
    Ok(idx)
}

pub fn all(root: &Path) -> Result<(Vec<Repo>, Vec<RepoEntry>)> {
    let repos: Vec<Repo> = repos(root)?.into_iter().filter(|r| r.enabled).collect();
    let mut entries = Vec::new();
    for r in &repos {
        let mut idx = load_index(r)?;
        for entry in &mut idx.packages {
            entry.repo = r.name.clone();
            entry.trust = Some(r.trust);
        }
        entries.extend(idx.packages);
    }
    Ok((repos, entries))
}

pub fn download(root: &Path, repos: &[Repo], entry: &RepoEntry, insecure: bool) -> Result<PathBuf> {
    let cache = root.join("var/cache/bulb");
    fs::create_dir_all(&cache)?;
    let dst = cache.join(&entry.file);
    if dst.exists() {
        let (h, n) = sha256_file(&dst)?;
        if h == entry.blake3 && n == entry.size {
            return Ok(dst);
        }
        let _ = fs::remove_file(&dst);
    }
    let mut last_err = None;
    for r in repos {
        match read_url(&r.url, &entry.file) {
            Ok(bytes) => {
                let hash = blake3::hash(&bytes).to_hex().to_string();
                if hash != entry.blake3 {
                    last_err = Some(anyhow::anyhow!(
                        "{}: hash mismatch from {}",
                        entry.file,
                        r.name
                    ));
                    continue;
                }
                if !insecure && r.pubkey.is_none() {
                    anyhow::bail!("repo {} has no trusted key (use --insecure)", r.name);
                }
                fs::write(&dst, &bytes)?;
                return Ok(dst);
            }
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("package {} not found", entry.file)))
}

pub fn keygen(path: &Path) -> Result<String> {
    let sk = SigningKey::generate(&mut OsRng);
    crate::util::atomic_write(path, hex::encode(sk.to_bytes()).as_bytes())?;
    Ok(hex::encode(sk.verifying_key().to_bytes()))
}

pub fn repo_add(dir: &Path, key_path: &Path, packages: &[PathBuf]) -> Result<usize> {
    let sk_hex = fs::read_to_string(key_path)?.trim().to_string();
    let sk_raw = hex::decode(sk_hex)?;
    let arr: [u8; 32] = sk_raw
        .as_slice()
        .try_into()
        .map_err(|_| anyhow::anyhow!("signing key must be 32 bytes"))?;
    let sk = SigningKey::from_bytes(&arr);

    let mut entries = Vec::new();
    for p in packages {
        let meta: Meta = pkg::read_meta(p)?;
        let (hash, size) = sha256_file(p)?;
        entries.push(RepoEntry {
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
        });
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
    fs::create_dir_all(dir)?;
    fs::write(dir.join("index.json"), &bytes)?;
    let sig = sk.sign(&bytes);
    fs::write(dir.join("index.json.sig"), hex::encode(sig.to_bytes()))?;
    Ok(idx.packages.len())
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

    fn config(name: &str, trust: RepoTrust) -> RepoConfig {
        RepoConfig {
            name: name.into(),
            url: format!("file://{name}"),
            trust,
            enabled: true,
            arch: "x86_64".into(),
            key: None,
            key_fingerprint: None,
        }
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
        let (repos, entries) = all(tmp.path()).unwrap();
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
        assert!(all(tmp.path()).is_ok());
        fs::write(dir.join("index.json"), b"{\"version\":2,\"packages\":[]}").unwrap();
        let err = all(tmp.path()).unwrap_err();
        assert!(err.to_string().contains("signature mismatch"));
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
                ..Default::default()
            },
            file: "foo.bulb".into(),
            size: 0,
            blake3: String::new(),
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
        let (_, entries) = all(tmp.path()).unwrap();
        assert_eq!(entries[0].repo, "bur");
        assert_eq!(entries[0].trust, Some(RepoTrust::Community));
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
}
