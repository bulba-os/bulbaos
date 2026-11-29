use crate::model::{FileEntry, Manifest, Meta};
use crate::util::safe_rel;
use anyhow::{Context, Result};
use std::collections::{BTreeMap, HashMap};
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
    if meta.name.is_empty() || meta.version.is_empty() {
        anyhow::bail!("meta.json needs name and version");
    }

    let mut files: Vec<FileEntry> = Vec::new();
    let mut payload: HashMap<String, PathBuf> = HashMap::new();
    let mut seen_inode: BTreeMap<(u64, u64), String> = BTreeMap::new();

    let mut entries: Vec<_> = WalkDir::new(stage)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .collect();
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
            // Directories are recreated from file parents; empty dirs are skipped.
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
        let mut h = tar_header("meta.json", meta_json.len() as u64, 0o644, tar::EntryType::Regular)?;
        tar.append(&h, meta_json.as_slice())?;
        let man_json = serde_json::to_vec_pretty(&manifest)?;
        h = tar_header("manifest.json", man_json.len() as u64, 0o644, tar::EntryType::Regular)?;
        tar.append(&h, man_json.as_slice())?;
        // Payload paths are deterministic and sorted by manifest order.
        for fe in &manifest.files {
            if fe.kind != "file" {
                continue;
            }
            let src = payload.get(&fe.path).context("payload missing")?;
            let dst = format!("payload/{}", fe.path);
            let mut fh = File::open(src)?;
            let h = tar_header(&dst, fe.size, fe.mode, tar::EntryType::Regular)?;
            tar.append(&h, &mut fh)?;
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

/// Stream a package into root, verifying every payload file against the manifest.
/// On failure, remove every path this package already committed.
pub fn extract_package(pkg: &Path, root: &Path) -> Result<(Meta, Manifest)> {
    let mut committed: Vec<PathBuf> = Vec::new();
    let result = extract_inner(pkg, root, &mut committed);
    if result.is_err() {
        for p in committed.iter().rev() {
            let _ = fs::remove_file(p);
        }
    }
    result
}

fn extract_inner(pkg: &Path, root: &Path, committed: &mut Vec<PathBuf>) -> Result<(Meta, Manifest)> {
    let f = File::open(pkg)?;
    let dec = zstd::Decoder::new(f)?;
    let mut tar = tar::Archive::new(dec);
    let mut meta: Option<Meta> = None;
    let mut manifest: Option<Manifest> = None;
    let mut by_path: HashMap<String, FileEntry> = HashMap::new();
    let mut hardlinks: Vec<FileEntry> = Vec::new();
    let mut symlinks: Vec<FileEntry> = Vec::new();

    for ent in tar.entries()? {
        let mut ent = ent?;
        let path = ent.path()?.to_string_lossy().replace('\\', "/");
        if path == "meta.json" {
            let mut v = Vec::new();
            ent.read_to_end(&mut v)?;
            meta = Some(serde_json::from_slice(&v)?);
            continue;
        }
        if path == "manifest.json" {
            let mut v = Vec::new();
            ent.read_to_end(&mut v)?;
            let m: Manifest = serde_json::from_slice(&v)?;
            for f in &m.files {
                by_path.insert(f.path.clone(), f.clone());
            }
            manifest = Some(m);
            continue;
        }
        let Some(rel) = path.strip_prefix("payload/") else {
            continue;
        };
        let fe = by_path
            .get(rel)
            .with_context(|| format!("payload without manifest entry: {rel}"))?
            .clone();
        let dst = crate::util::root_path(root, rel)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = dst.with_extension(format!("bulb-tmp.{}", std::process::id()));
        let mut out = File::create(&tmp)?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = ent.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
        }
        if hasher.finalize().to_hex().to_string() != fe.blake3 {
            let _ = fs::remove_file(&tmp);
            anyhow::bail!("{rel}: payload hash mismatch");
        }
        fs::set_permissions(&tmp, fs::Permissions::from_mode(fe.mode & 0o7777))?;
        fs::rename(&tmp, &dst)?;
        committed.push(dst);
    }

    let meta = meta.context("meta.json missing")?;
    let manifest = manifest.context("manifest.json missing")?;
    for fe in &manifest.files {
        match fe.kind.as_str() {
            "hardlink" => hardlinks.push(fe.clone()),
            "symlink" => symlinks.push(fe.clone()),
            _ => {}
        }
    }
    for fe in symlinks {
        let dst = crate::util::root_path(root, &fe.path)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        let _ = fs::remove_file(&dst);
        std::os::unix::fs::symlink(&fe.link, &dst)?;
        committed.push(dst);
    }
    for fe in hardlinks {
        let dst = crate::util::root_path(root, &fe.path)?;
        let src = crate::util::root_path(root, &fe.link)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        let _ = fs::remove_file(&dst);
        fs::hard_link(&src, &dst)?;
        committed.push(dst);
    }
    Ok((meta, manifest))
}
