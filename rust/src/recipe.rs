//! Declarative build recipes for bulb.
//!
//! A recipe is a TOML file. It pins every source by BLAKE3, builds in a
//! throw-away directory, installs into a staging tree with DESTDIR, and emits a
//! deterministic `.bulb` plus an SBOM. No fakeroot, no implicit host files.

use crate::model::{Meta, RecipeEntry};
use crate::pkg;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

#[derive(Debug, Clone, Deserialize)]
pub struct Recipe {
    pub package: Package,
    #[serde(default)]
    pub source: Vec<Source>,
    #[serde(default)]
    pub build: Build,
    #[serde(default, rename = "subpackage")]
    pub subpackages: Vec<Subpackage>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Subpackage {
    pub name: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub deps: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Package {
    pub name: String,
    pub version: String,
    #[serde(default = "one")]
    pub release: u32,
    #[serde(default = "default_arch")]
    pub arch: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub deps: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub path: String,
    pub blake3: String,
    #[serde(default)]
    pub dest: String,
    #[serde(default = "yes")]
    pub extract: bool,
    #[serde(default = "one")]
    pub strip: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Build {
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub sandbox: Option<bool>,
    #[serde(default)]
    pub prepare: Vec<String>,
    #[serde(default)]
    pub build: Vec<String>,
    #[serde(default)]
    pub check: Vec<String>,
    #[serde(default)]
    pub install: Vec<String>,
}

fn one() -> u32 {
    1
}
fn yes() -> bool {
    true
}
fn default_arch() -> String {
    "x86_64".into()
}

const RESERVED_BUILD_ENV: &[&str] = &[
    "DESTDIR",
    "STAGE_DIR",
    "TOOLCHAIN_DIR",
    "SRC_DIR",
    "RECIPE_DIR",
    "CACHE_DIR",
    "SYSROOT",
    "PKG_CONFIG_SYSROOT_DIR",
    "PKG_CONFIG_LIBDIR",
];

#[derive(Debug, Serialize)]
struct Sbom {
    spdx_version: String,
    name: String,
    document_namespace: String,
    recipe: BTreeMap<String, String>,
    sources: Vec<BTreeMap<String, String>>,
    files: Vec<BTreeMap<String, String>>,
}

pub fn load(path: &Path) -> Result<Recipe> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let r: Recipe = toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    if r.package.name.is_empty() || r.package.version.is_empty() {
        anyhow::bail!(
            "{}: package.name and package.version are required",
            path.display()
        );
    }
    crate::pkg::validate_meta(&Meta {
        name: r.package.name.clone(),
        version: r.package.version.clone(),
        arch: r.package.arch.clone(),
        ..Default::default()
    })?;
    for key in r.build.env.keys() {
        if RESERVED_BUILD_ENV.contains(&key.as_str()) {
            anyhow::bail!("{}: build.env key {key} is reserved", path.display());
        }
    }
    for sub in &r.subpackages {
        crate::util::safe_file_name(&sub.name)?;
    }
    for s in &r.source {
        if !crate::pkg::valid_blake3(&s.blake3) {
            anyhow::bail!(
                "{}: source {} needs a 64-char hexadecimal BLAKE3",
                path.display(),
                s.url
            );
        }
        if s.url.is_empty() && s.path.is_empty() {
            anyhow::bail!("{}: source needs url or path", path.display());
        }
        if !s.dest.is_empty() {
            crate::util::safe_file_name(&s.dest)?;
        }
    }
    Ok(r)
}

fn cached_package_valid(cached: &Path) -> bool {
    let Ok(text) = fs::read_to_string(cached.with_extension("lock.json")) else {
        return false;
    };
    let Ok(lock) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let (Some(expected_hash), Some(expected_size)) =
        (lock["blake3"].as_str(), lock["size"].as_u64())
    else {
        return false;
    };
    crate::util::sha256_file(cached).is_ok_and(|(actual_hash, actual_size)| {
        actual_hash == expected_hash && actual_size == expected_size
    })
}

pub fn build_recipe(
    recipe_path: &Path,
    out_dir: &Path,
    cache: &Path,
    jobs: usize,
    toolchain: Option<&Path>,
    no_sandbox: bool,
) -> Result<PathBuf> {
    let recipe = load(recipe_path)?;
    let pkg = &recipe.package;
    let recipe_blake3 = crate::util::sha256_file(recipe_path)?.0;
    fs::create_dir_all(out_dir)?;
    fs::create_dir_all(cache.join("packages"))?;
    let cached = cache.join("packages").join(format!("{recipe_blake3}.bulb"));
    let file_name = format!(
        "{}-{}-r{}-{}.bulb",
        pkg.name, pkg.version, pkg.release, pkg.arch
    );
    if recipe.subpackages.is_empty() && cached_package_valid(&cached) {
        let name = out_dir.join(&file_name);
        fs::copy(&cached, &name)?;
        let sbom = cached.with_extension("sbom.json");
        if sbom.is_file() {
            fs::copy(&sbom, name.with_extension("sbom.json"))?;
        }
        let lock = cached.with_extension("lock.json");
        if lock.is_file() {
            let txt = fs::read_to_string(&lock)?;
            let mut v: serde_json::Value = serde_json::from_str(&txt)?;
            v["package"] = serde_json::Value::String(file_name.clone());
            fs::write(
                name.with_extension("lock.json"),
                serde_json::to_vec_pretty(&v)?,
            )?;
        }
        return Ok(name);
    }
    let id = format!("{}-{}", pkg.name, pkg.version);
    let work = cache.join("work").join(&id);
    let src = work.join("src");
    let stage = work.join("stage");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&src)?;
    fs::create_dir_all(&stage)?;
    fs::create_dir_all(out_dir)?;

    let mut source_records = Vec::new();
    for s in &recipe.source {
        let (stored, name) = fetch_source(recipe_path, s, cache)?;
        if s.extract {
            extract(&stored, &src, s.strip, &name)?;
        } else {
            fs::copy(&stored, src.join(&name))?;
        }
        let mut rec = BTreeMap::new();
        rec.insert("name".into(), name);
        rec.insert("blake3".into(), s.blake3.clone());
        source_records.push(rec);
    }

    let env = build_env(
        recipe_path,
        &src,
        &stage,
        cache,
        jobs,
        toolchain,
        &recipe.build.env,
    );
    let sandbox = !no_sandbox && recipe.build.sandbox.unwrap_or(true);
    run_all(&recipe.build.prepare, &src, &env, "prepare", sandbox)?;
    run_all(&recipe.build.build, &src, &env, "build", sandbox)?;
    run_all(&recipe.build.check, &src, &env, "check", sandbox)?;
    run_all(&recipe.build.install, &src, &env, "install", sandbox)?;

    let mut outputs = Vec::new();
    for sub in &recipe.subpackages {
        let sub_stage = work.join(format!("stage-{}", sub.name));
        fs::create_dir_all(&sub_stage)?;
        take_paths(&stage, &sub_stage, &sub.paths)?;
        let meta = Meta {
            name: sub.name.clone(),
            version: pkg.version.clone(),
            release: pkg.release,
            arch: pkg.arch.clone(),
            desc: if sub.desc.is_empty() {
                format!("{} subpackage", pkg.name)
            } else {
                sub.desc.clone()
            },
            deps: {
                let mut d = pkg.deps.clone();
                d.extend(sub.deps.clone());
                d.push(format!("{}={}", pkg.name, pkg.version));
                d
            },
            provides: Vec::new(),
            conflicts: Vec::new(),
            scripts: BTreeMap::new(),
            ..Default::default()
        };
        outputs.push(emit_package(
            &sub_stage,
            &meta,
            recipe_path,
            recipe_blake3.clone(),
            &source_records,
            out_dir,
        )?);
    }
    let meta = Meta {
        name: pkg.name.clone(),
        version: pkg.version.clone(),
        release: pkg.release,
        arch: pkg.arch.clone(),
        desc: pkg.desc.clone(),
        deps: pkg.deps.clone(),
        provides: pkg.provides.clone(),
        conflicts: pkg.conflicts.clone(),
        scripts: BTreeMap::new(),
        ..Default::default()
    };
    outputs.push(emit_package(
        &stage,
        &meta,
        recipe_path,
        recipe_blake3.clone(),
        &source_records,
        out_dir,
    )?);
    let out = outputs.last().unwrap().clone();
    if !recipe.subpackages.is_empty() {
        return Ok(out);
    }

    if recipe.subpackages.is_empty() {
        fs::copy(&out, &cached)?;
        fs::copy(
            out.with_extension("sbom.json"),
            cached.with_extension("sbom.json"),
        )?;
        fs::copy(
            out.with_extension("lock.json"),
            cached.with_extension("lock.json"),
        )?;
    }
    Ok(out)
}

pub fn build_all(
    root: &Path,
    out_dir: &Path,
    cache: &Path,
    jobs: usize,
    toolchain: Option<&Path>,
    no_sandbox: bool,
) -> Result<Vec<PathBuf>> {
    let mut recipes = Vec::new();
    for e in WalkDir::new(root)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if e.file_name() == "recipe.toml" {
            recipes.push(e.path().to_path_buf());
        }
    }
    recipes.sort();
    let mut by_name = BTreeMap::new();
    for path in &recipes {
        let r = load(path)?;
        by_name.insert(r.package.name.clone(), path.clone());
    }
    let mut order = Vec::new();
    let mut visiting = BTreeSet::new();
    let mut done = BTreeSet::new();
    for path in &recipes {
        visit(path, &by_name, &mut visiting, &mut done, &mut order)?;
    }
    let mut built = Vec::new();
    for path in order {
        built.push(build_recipe(
            &path, out_dir, cache, jobs, toolchain, no_sandbox,
        )?);
    }
    Ok(built)
}

fn visit(
    path: &Path,
    by_name: &BTreeMap<String, PathBuf>,
    visiting: &mut BTreeSet<String>,
    done: &mut BTreeSet<String>,
    order: &mut Vec<PathBuf>,
) -> Result<()> {
    let r = load(path)?;
    let name = r.package.name.clone();
    if done.contains(&name) {
        return Ok(());
    }
    if !visiting.insert(name.clone()) {
        anyhow::bail!("recipe dependency cycle at {name}");
    }
    for dep in &r.package.deps {
        // Strip constraints: `foo>=1` / `foo=1` -> foo.
        let base: String = dep
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == '+')
            .collect();
        if let Some(dep_path) = by_name.get(&base) {
            visit(dep_path, by_name, visiting, done, order)?;
        }
    }
    visiting.remove(&name);
    done.insert(name);
    order.push(path.to_path_buf());
    Ok(())
}

fn fetch_source(recipe_path: &Path, s: &Source, cache: &Path) -> Result<(PathBuf, String)> {
    let name = if !s.dest.is_empty() {
        s.dest.clone()
    } else if !s.url.is_empty() {
        s.url.rsplit('/').next().unwrap_or("source").to_string()
    } else {
        Path::new(&s.path)
            .file_name()
            .map(|v| v.to_string_lossy().to_string())
            .unwrap_or_else(|| "source".into())
    };
    crate::util::safe_file_name(&name)?;
    let dl = cache.join("downloads");
    fs::create_dir_all(&dl)?;
    let stored = dl.join(format!("{}-{}", &s.blake3[..16], name));
    if stored.is_file() {
        let (hash, _) = crate::util::sha256_file(&stored)?;
        if hash != s.blake3 {
            fs::remove_file(&stored)?;
        }
    }
    if !stored.is_file() {
        let mut tmp = tempfile::NamedTempFile::new_in(&dl)?;
        if !s.url.is_empty() {
            let resp = ureq::get(&s.url)
                .call()
                .with_context(|| format!("download {}", s.url))?;
            std::io::copy(&mut resp.into_reader(), &mut tmp)?;
        } else {
            let p = if Path::new(&s.path).is_absolute() {
                PathBuf::from(&s.path)
            } else {
                recipe_path.parent().unwrap_or(Path::new(".")).join(&s.path)
            };
            let mut source = fs::File::open(&p).with_context(|| format!("open {}", p.display()))?;
            std::io::copy(&mut source, &mut tmp)?;
        }
        tmp.as_file().sync_all()?;
        tmp.persist(&stored).map_err(|e| e.error)?;
    }
    let (hash, _) = crate::util::sha256_file(&stored)?;
    if hash != s.blake3 {
        let _ = fs::remove_file(&stored);
        anyhow::bail!("{name}: source BLAKE3 mismatch (got {hash})");
    }
    Ok((stored, name))
}

/// Map an archive path to its destination-relative path with the first
/// `strip` normal components removed (GNU --strip-components semantics:
/// a leading `./` does not count). Absolute paths and `..` anywhere in
/// the entry are rejected; a path with nothing left after stripping
/// returns `None` and its entry is skipped.
fn stripped_rel(path: &Path, strip: u32) -> Result<Option<PathBuf>> {
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for c in path.components() {
        match c {
            Component::Normal(v) => parts.push(v.to_os_string()),
            Component::CurDir => {}
            _ => anyhow::bail!("unsafe source archive path: {}", path.display()),
        }
    }
    if parts.len() <= strip as usize {
        return Ok(None);
    }
    let raw_rel: PathBuf = parts.into_iter().skip(strip as usize).collect();
    let rel = crate::util::safe_rel(&raw_rel.to_string_lossy())?;
    if rel != raw_rel {
        anyhow::bail!("non-canonical source archive path: {}", path.display());
    }
    Ok(Some(rel))
}

/// Resolve `rel` under the canonical `root` via `checked_path` (rejects a
/// symlink/non-directory in any existing parent), then create missing
/// parent directories one component at a time, re-validating each.
fn checked_target(root: &Path, rel: &Path) -> Result<PathBuf> {
    let target = crate::util::checked_path(root, &rel.to_string_lossy())?;
    if let Some(parent_rel) = rel.parent() {
        let mut cur = root.to_path_buf();
        for component in parent_rel.components() {
            cur.push(component.as_os_str());
            match fs::symlink_metadata(&cur) {
                Ok(md) if md.is_dir() => {}
                Ok(_) => anyhow::bail!("path uses non-directory {}", cur.display()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::create_dir(&cur)?,
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(target)
}

fn extract(archive: &Path, dst: &Path, strip: u32, name: &str) -> Result<()> {
    let f = fs::File::open(archive)?;
    let lower = name.to_ascii_lowercase();
    let reader: Box<dyn Read> = if lower.ends_with(".zst") || lower.ends_with(".zstd") {
        Box::new(zstd::Decoder::new(f)?)
    } else if lower.ends_with(".gz") || lower.ends_with(".tgz") {
        Box::new(flate2::read::GzDecoder::new(f))
    } else if lower.ends_with(".xz") {
        Box::new(xz2::read::XzDecoder::new(f))
    } else {
        Box::new(f)
    };
    fs::create_dir_all(dst)?;
    let root = fs::canonicalize(dst)?;
    let mut dir_modes: Vec<(PathBuf, u32)> = Vec::new();
    let mut ar = tar::Archive::new(reader);
    for entry in ar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_path_buf();
        let Some(rel) = stripped_rel(&path, strip)? else {
            continue;
        };
        let target = checked_target(&root, &rel)?;
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            match fs::symlink_metadata(&target) {
                Ok(md) if md.is_dir() => {}
                Ok(_) => anyhow::bail!("path uses non-directory {}", target.display()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => fs::create_dir(&target)?,
                Err(e) => return Err(e.into()),
            }
            if let Ok(mode) = entry.header().mode() {
                dir_modes.push((target, mode & 0o777));
            }
        } else if kind.is_hard_link() {
            let link = entry
                .link_name()?
                .with_context(|| format!("hard link without target: {}", path.display()))?;
            let link_rel = stripped_rel(&link, strip)?.with_context(|| {
                format!("hard link target stripped to empty: {}", link.display())
            })?;
            let src = crate::util::checked_path(&root, &link_rel.to_string_lossy())?;
            let md = fs::symlink_metadata(&src)
                .with_context(|| format!("hard link target missing: {}", link.display()))?;
            if !md.is_file() {
                anyhow::bail!("hard link target is not a regular file: {}", link.display());
            }
            if let Ok(md) = fs::symlink_metadata(&target) {
                if md.is_dir() {
                    anyhow::bail!("path uses non-directory {}", target.display());
                }
                fs::remove_file(&target)?;
            }
            fs::hard_link(&src, &target)?;
        } else {
            // Regular files, symlinks (target preserved verbatim), and
            // tar-handled special entries: unpack writes exactly to the
            // checked target, replacing any existing non-directory there
            // (a symlink is unlinked, never followed).
            entry.unpack(&target)?;
        }
    }
    // Apply directory modes deepest-first, after all contents are written,
    // so a restrictive mode cannot block creating entries inside it.
    dir_modes.sort_by(|a, b| b.0.components().count().cmp(&a.0.components().count()));
    for (dir, mode) in dir_modes {
        if fs::symlink_metadata(&dir).map(|m| m.is_dir()).unwrap_or(false) {
            fs::set_permissions(&dir, fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

fn build_env(
    _recipe_path: &Path,
    src: &Path,
    stage: &Path,
    cache: &Path,
    jobs: usize,
    toolchain: Option<&Path>,
    extra: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(k, v)| {
            let key = k.to_str()?;
            if matches!(key, "PATH" | "TERM" | "LANG" | "LC_ALL" | "LC_CTYPE" | "TZ") {
                Some((key.to_string(), v.to_string_lossy().into_owned()))
            } else {
                None
            }
        })
        .collect();
    env.entry("PATH".into())
        .or_insert_with(|| "/usr/bin:/bin".into());
    env.insert("HOME".into(), "/tmp".into());
    env.insert("DESTDIR".into(), stage.display().to_string());
    env.insert("PREFIX".into(), "/usr".into());
    env.insert("SOURCE_DATE_EPOCH".into(), "0".into());
    env.insert("MAKEFLAGS".into(), format!("-j{}", jobs.max(1)));
    env.insert("RECIPE_DIR".into(), src.display().to_string());
    env.insert("SRC_DIR".into(), src.display().to_string());
    env.insert("STAGE_DIR".into(), stage.display().to_string());
    env.insert("CACHE_DIR".into(), cache.display().to_string());
    if let Some(tc) = toolchain {
        env.insert("TOOLCHAIN_DIR".into(), tc.display().to_string());
        let bin = tc.join("bin");
        let old = env.get("PATH").cloned().unwrap_or_default();
        env.insert("PATH".into(), format!("{}:{}", bin.display(), old));
        if let Ok(rd) = fs::read_dir(&bin) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.ends_with("-gcc") && !env.contains_key("CC") {
                    env.insert("CC".into(), n.clone());
                }
                if n.ends_with("-g++") && !env.contains_key("CXX") {
                    env.insert("CXX".into(), n.clone());
                }
            }
        }
        let sysroot = tc.join("sysroot");
        if sysroot.is_dir() {
            env.insert("SYSROOT".into(), sysroot.display().to_string());
            env.insert(
                "PKG_CONFIG_SYSROOT_DIR".into(),
                sysroot.display().to_string(),
            );
            env.insert(
                "PKG_CONFIG_LIBDIR".into(),
                sysroot.join("usr/lib/pkgconfig").display().to_string(),
            );
        }
    }
    for (k, v) in extra {
        env.insert(k.clone(), v.clone());
    }
    env
}

fn path_match(rel: &str, pat: &str) -> bool {
    if let Some(suffix) = pat.strip_prefix('*') {
        return rel.ends_with(suffix);
    }
    if pat.ends_with('/') {
        let p = pat.trim_end_matches('/');
        return rel == p || rel.starts_with(pat);
    }
    rel == pat || rel.starts_with(&format!("{pat}/"))
}

fn take_paths(stage: &Path, dest: &Path, paths: &[String]) -> Result<()> {
    let mut entries: Vec<_> = WalkDir::new(stage)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() || e.file_type().is_symlink())
        .collect();
    entries.sort_by(|a, b| b.path().cmp(a.path()));
    for e in entries {
        let rel = e
            .path()
            .strip_prefix(stage)?
            .to_string_lossy()
            .replace('\\', "/");
        if paths.iter().any(|p| path_match(&rel, p)) {
            let dst = dest.join(&rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(e.path(), &dst)?;
        }
    }
    Ok(())
}

fn emit_package(
    stage: &Path,
    meta: &Meta,
    recipe_path: &Path,
    recipe_blake3: String,
    sources: &[BTreeMap<String, String>],
    out_dir: &Path,
) -> Result<PathBuf> {
    let meta_path = stage.with_extension("meta.json");
    fs::write(&meta_path, serde_json::to_vec_pretty(meta)?)?;
    let file = format!(
        "{}-{}-r{}-{}.bulb",
        meta.name, meta.version, meta.release, meta.arch
    );
    let out = out_dir.join(&file);
    pkg::write_package(stage, &meta_path, &out)?;
    let manifest = pkg::read_manifest(&out)?;
    let sbom = Sbom {
        spdx_version: "SPDX-2.3".into(),
        name: format!("{}-{}-r{}", meta.name, meta.version, meta.release),
        document_namespace: format!(
            "https://bulbaos.org/spdx/{}/{}/{}",
            meta.name, meta.version, meta.release
        ),
        recipe: BTreeMap::from([
            ("path".into(), recipe_path.display().to_string()),
            ("blake3".into(), recipe_blake3.clone()),
            ("license".into(), String::new()),
        ]),
        sources: sources.to_vec(),
        files: manifest
            .files
            .iter()
            .filter(|f| f.kind == "file")
            .map(|f| {
                BTreeMap::from([
                    ("path".into(), f.path.clone()),
                    ("blake3".into(), f.blake3.clone()),
                    ("size".into(), f.size.to_string()),
                ])
            })
            .collect(),
    };
    fs::write(
        out.with_extension("sbom.json"),
        serde_json::to_vec_pretty(&sbom)?,
    )?;
    let (hash, size) = crate::util::sha256_file(&out)?;
    let lock = serde_json::json!({
        "schema": 1,
        "package": file,
        "blake3": hash,
        "size": size,
        "recipe": recipe_blake3,
        "sources": sources,
    });
    fs::write(
        out.with_extension("lock.json"),
        serde_json::to_vec_pretty(&lock)?,
    )?;
    Ok(out)
}
pub fn search(entries: &[RecipeEntry], query: &str) -> Vec<RecipeEntry> {
    let query = crate::search::norm(query);
    if query.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<_> = entries
        .iter()
        .filter(|entry| {
            let name = crate::search::norm(&entry.name);
            let desc = crate::search::norm(&entry.desc);
            name.contains(&query) || desc.contains(&query)
        })
        .cloned()
        .collect();
    hits.sort_by(|a, b| {
        let a_name = crate::search::norm(&a.name);
        let b_name = crate::search::norm(&b.name);
        let score = |name: &str| {
            if name == query {
                3
            } else if name.starts_with(&query) {
                2
            } else {
                1
            }
        };
        score(&b_name)
            .cmp(&score(&a_name))
            .then_with(|| {
                b.trust
                    .unwrap_or(crate::model::RepoTrust::Local)
                    .rank()
                    .cmp(&a.trust.unwrap_or(crate::model::RepoTrust::Local).rank())
            })
            .then_with(|| crate::vercmp::vercmp(&b.version, &a.version))
            .then_with(|| a.name.cmp(&b.name))
    });
    hits
}

pub fn exact_latest<'a>(entries: &'a [RecipeEntry], name: &str) -> Option<&'a RecipeEntry> {
    entries
        .iter()
        .filter(|entry| entry.name == name)
        .max_by(|a, b| {
            a.trust
                .unwrap_or(crate::model::RepoTrust::Local)
                .rank()
                .cmp(&b.trust.unwrap_or(crate::model::RepoTrust::Local).rank())
                .then_with(|| crate::vercmp::vercmp(&a.version, &b.version))
        })
}

pub fn validate_remote(recipe: &Recipe, name: &str, version: &str) -> Result<()> {
    if recipe.package.name != name || recipe.package.version != version {
        anyhow::bail!(
            "recipe identity mismatch: catalog has {name} {version}, recipe has {} {}",
            recipe.package.name,
            recipe.package.version
        );
    }
    for source in &recipe.source {
        if !source.path.is_empty()
            || !(source.url.starts_with("https://") || source.url.starts_with("http://"))
        {
            anyhow::bail!(
                "remote recipe sources must use HTTP(S) URLs; local paths are not allowed"
            );
        }
    }
    Ok(())
}

fn run_all(
    cmds: &[String],
    dir: &Path,
    env: &BTreeMap<String, String>,
    phase: &str,
    sandbox: bool,
) -> Result<()> {
    for cmd in cmds {
        let mut c = if sandbox {
            let mut b = Command::new("bwrap");
            b.arg("--die-with-parent")
                .arg("--new-session")
                .arg("--unshare-all")
                .arg("--dev")
                .arg("/dev")
                .arg("--proc")
                .arg("/proc")
                .arg("--tmpfs")
                .arg("/tmp");
            for path in [
                "/usr",
                "/bin",
                "/sbin",
                "/lib",
                "/lib64",
                "/etc/ld.so.cache",
                "/etc/ld.so.conf",
                "/etc/ld.so.conf.d",
            ] {
                if Path::new(path).exists() {
                    b.arg("--ro-bind").arg(path).arg(path);
                }
            }
            if let Some(toolchain) = env.get("TOOLCHAIN_DIR") {
                if Path::new(toolchain).exists() {
                    b.arg("--ro-bind").arg(toolchain).arg(toolchain);
                }
            }
            b.arg("--bind")
                .arg(dir)
                .arg(dir)
                .arg("--bind")
                .arg(env.get("STAGE_DIR").map(String::as_str).unwrap_or("/tmp"))
                .arg(env.get("STAGE_DIR").map(String::as_str).unwrap_or("/tmp"))
                .arg("--chdir")
                .arg(dir)
                .arg("--clearenv");
            for (k, v) in env {
                b.arg("--setenv").arg(k).arg(v);
            }
            b.arg("sh").arg("-c").arg(cmd);
            b
        } else {
            let mut b = Command::new("sh");
            b.arg("-c").arg(cmd).current_dir(dir).env_clear().envs(env);
            b
        };
        let status = c.status().with_context(|| format!("run {phase}: {cmd}"))?;
        if !status.success() {
            anyhow::bail!("{phase} failed ({}): {cmd}", status);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_recipe_identity_must_match_catalog() {
        let recipe: Recipe =
            toml::from_str("[package]\nname = \"actual\"\nversion = \"1.0\"\n").unwrap();
        let err = validate_remote(&recipe, "catalog", "1.0").unwrap_err();
        assert!(err.to_string().contains("identity mismatch"));
    }

    #[test]
    fn build_env_rejects_controlled_mount_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let recipe = tmp.path().join("recipe.toml");
        for key in [
            "DESTDIR",
            "STAGE_DIR",
            "TOOLCHAIN_DIR",
            "SRC_DIR",
            "RECIPE_DIR",
            "CACHE_DIR",
            "SYSROOT",
            "PKG_CONFIG_SYSROOT_DIR",
            "PKG_CONFIG_LIBDIR",
        ] {
            fs::write(
                &recipe,
                format!(
                    "[package]\nname = \"escape\"\nversion = \"1.0\"\n[build.env]\n{key} = \"/\"\n"
                ),
            )
            .unwrap();
            let err = load(&recipe).unwrap_err().to_string();
            assert!(err.contains("reserved"), "{key}: {err}");
            assert!(err.contains(key), "{key}: {err}");
        }
    }

    #[test]
    fn build_environment_does_not_inherit_secrets() {
        std::env::set_var("BULB_TEST_SECRET", "do-not-pass");
        let env = build_env(
            Path::new("/recipe/recipe.toml"),
            Path::new("/src"),
            Path::new("/stage"),
            Path::new("/cache"),
            1,
            None,
            &BTreeMap::new(),
        );
        std::env::remove_var("BULB_TEST_SECRET");
        assert!(!env.contains_key("BULB_TEST_SECRET"));
        assert!(env.contains_key("PATH"));
        assert_eq!(env.get("DESTDIR").unwrap(), "/stage");
    }

    #[test]
    fn source_cache_is_rehashed_before_reuse() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source.txt");
        fs::write(&source, b"original").unwrap();
        let hash = crate::util::sha256_file(&source).unwrap().0;
        let recipe = tmp.path().join("recipe.toml");
        let cache = tmp.path().join("cache");
        let source = Source {
            url: String::new(),
            path: source.display().to_string(),
            blake3: hash,
            dest: "source.txt".into(),
            extract: false,
            strip: 1,
        };
        let (stored, _) = fetch_source(&recipe, &source, &cache).unwrap();
        fs::write(&stored, b"tampered").unwrap();
        let (stored, _) = fetch_source(&recipe, &source, &cache).unwrap();
        assert_eq!(fs::read(stored).unwrap(), b"original");
    }

    #[test]
    fn corrupted_package_cache_is_rebuilt() {
        let tmp = tempfile::tempdir().unwrap();
        let recipe = tmp.path().join("recipe.toml");
        fs::write(&recipe, "[package]\nname = \"cached\"\nversion = \"1.0\"\n").unwrap();
        let cache = tmp.path().join("cache");
        let out = tmp.path().join("out");
        build_recipe(&recipe, &out, &cache, 1, None, false).unwrap();
        let recipe_hash = crate::util::sha256_file(&recipe).unwrap().0;
        let cached = cache.join("packages").join(format!("{recipe_hash}.bulb"));
        fs::write(&cached, b"corrupted").unwrap();

        build_recipe(&recipe, &out, &cache, 1, None, false).unwrap();
        assert!(pkg::read_manifest(&out.join("cached-1.0-r1-x86_64.bulb")).is_ok());
    }

    #[test]
    fn source_archive_cannot_escape_extraction_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("bad.tar");
        let f = fs::File::create(&archive).unwrap();
        let mut tar = tar::Builder::new(f);
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        let mut header = tar::Header::new_gnu();
        header.set_path("link").unwrap();
        header.set_entry_type(tar::EntryType::Symlink);
        header
            .set_link_name(outside.to_string_lossy().as_ref())
            .unwrap();
        header.set_mode(0o777);
        header.set_size(0);
        header.set_cksum();
        tar.append(&header, b"".as_slice()).unwrap();
        let mut header = tar::Header::new_gnu();
        header.set_path("link/escape").unwrap();
        header.set_size(6);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append(&header, b"escape".as_slice()).unwrap();
        tar.finish().unwrap();
        let dst = tmp.path().join("dst");
        fs::create_dir_all(&dst).unwrap();
        assert!(extract(&archive, &dst, 0, "bad.tar").is_err());
        assert!(!outside.join("escape").exists());
    }

    fn add_entry(
        tar: &mut tar::Builder<fs::File>,
        path: &str,
        ty: Option<tar::EntryType>,
        mode: u32,
        data: &[u8],
        link: Option<&str>,
        absolute: bool,
    ) {
        let mut header = tar::Header::new_gnu();
        if absolute {
            header.set_path_absolute(path).unwrap();
        } else {
            header.set_path(path).unwrap();
        }
        if let Some(ty) = ty {
            header.set_entry_type(ty);
        }
        if let Some(link) = link {
            header.set_link_name(link).unwrap();
        }
        header.set_mode(mode);
        header.set_size(data.len() as u64);
        header.set_cksum();
        tar.append(&header, data).unwrap();
    }

    fn finish_tar(tmp: &Path, name: &str, build: impl FnOnce(&mut tar::Builder<fs::File>)) -> PathBuf {
        let archive = tmp.join(name);
        let mut tar = tar::Builder::new(fs::File::create(&archive).unwrap());
        build(&mut tar);
        tar.finish().unwrap();
        archive
    }

    #[test]
    fn extract_strips_first_component_and_skips_shallow_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = finish_tar(tmp.path(), "pkg.tar", |tar| {
            add_entry(tar, "pkg-1.0/", Some(tar::EntryType::Directory), 0o755, b"", None, false);
            add_entry(tar, "pkg-1.0/configure", None, 0o644, b"cfg", None, false);
            add_entry(tar, "pkg-1.0/src/main.c", None, 0o644, b"main", None, false);
            add_entry(tar, "README", None, 0o644, b"top", None, false);
            add_entry(tar, "pkg-1.0/configure", None, 0o644, b"cfg2", None, false);
        });
        let dst = tmp.path().join("dst");
        extract(&archive, &dst, 1, "pkg.tar").unwrap();
        assert_eq!(fs::read(dst.join("configure")).unwrap(), b"cfg2");
        assert_eq!(fs::read(dst.join("src/main.c")).unwrap(), b"main");
        assert!(!dst.join("pkg-1.0").exists());
        assert!(!dst.join("README").exists());
    }

    #[test]
    fn extract_without_strip_keeps_full_path_and_dot_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = finish_tar(tmp.path(), "dot.tar", |tar| {
            add_entry(tar, "./pkg/file.txt", None, 0o644, b"file", None, false);
            add_entry(tar, "./top.txt", None, 0o644, b"top", None, false);
            add_entry(tar, "a/b.txt", None, 0o644, b"b", None, false);
        });
        let dst = tmp.path().join("dst");
        extract(&archive, &dst, 0, "dot.tar").unwrap();
        assert_eq!(fs::read(dst.join("pkg/file.txt")).unwrap(), b"file");
        assert_eq!(fs::read(dst.join("top.txt")).unwrap(), b"top");
        assert_eq!(fs::read(dst.join("a/b.txt")).unwrap(), b"b");

        let dst_dot = tmp.path().join("dst-dot");
        extract(&archive, &dst_dot, 1, "dot.tar").unwrap();
        assert_eq!(fs::read(dst_dot.join("file.txt")).unwrap(), b"file");
        assert_eq!(fs::read(dst_dot.join("b.txt")).unwrap(), b"b");
        assert!(!dst_dot.join("top.txt").exists());
    }

    #[test]
    fn extract_rejects_traversal_and_absolute_paths() {
        // Raw headers: tar::Builder refuses to even write `..` paths.
        fn raw_archive(tmp: &Path, name: &str, path: &str, ty: u8, link: &str) -> PathBuf {
            let mut block = vec![0u8; 512];
            block[..path.len()].copy_from_slice(path.as_bytes());
            block[100..108].copy_from_slice(b"0000644\0");
            block[124..136].copy_from_slice(b"00000000000\0");
            block[136..148].copy_from_slice(b"00000000000\0");
            block[156] = ty;
            block[157..157 + link.len()].copy_from_slice(link.as_bytes());
            block[257..263].copy_from_slice(b"ustar\0");
            block[263..265].copy_from_slice(b"00");
            for b in &mut block[148..156] {
                *b = b' ';
            }
            let sum: u32 = block.iter().map(|&b| b as u32).sum();
            block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            let mut bytes = block;
            bytes.extend(vec![0u8; 1024]);
            let archive = tmp.join(name);
            fs::write(&archive, &bytes).unwrap();
            archive
        }
        let tmp = tempfile::tempdir().unwrap();
        for (name, path, ty, link, strip) in [
            ("trav.tar", "../evil.txt", b'0', "", 0),
            ("abs.tar", "/evil.txt", b'0', "", 0),
            ("mid.tar", "pkg/../../evil.txt", b'0', "", 1),
            ("hard.tar", "copy", b'1', "../secret", 0),
        ] {
            let archive = raw_archive(tmp.path(), name, path, ty, link);
            let dst = tmp.path().join(format!("dst-{name}"));
            assert!(extract(&archive, &dst, strip, name).is_err(), "accepted {path}");
            assert!(!tmp.path().join("evil.txt").exists());
        }
    }

    #[test]
    fn extract_preserves_symlink_target() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = finish_tar(tmp.path(), "link.tar", |tar| {
            add_entry(tar, "pkg/target.txt", None, 0o644, b"data", None, false);
            add_entry(tar, "pkg/link", Some(tar::EntryType::Symlink), 0o777, b"", Some("target.txt"), false);
        });
        let dst = tmp.path().join("dst");
        extract(&archive, &dst, 1, "link.tar").unwrap();
        assert_eq!(fs::read_link(dst.join("link")).unwrap(), Path::new("target.txt"));
        assert_eq!(fs::read(dst.join("link")).unwrap(), b"data");
    }

    #[test]
    fn extract_hardlink_links_inside_destination() {
        use std::os::unix::fs::MetadataExt;
        let tmp = tempfile::tempdir().unwrap();
        let archive = finish_tar(tmp.path(), "hardlink.tar", |tar| {
            add_entry(tar, "pkg/orig", None, 0o644, b"data", None, false);
            add_entry(tar, "pkg/copy", Some(tar::EntryType::Link), 0o644, b"", Some("pkg/orig"), false);
        });
        let dst = tmp.path().join("dst");
        extract(&archive, &dst, 1, "hardlink.tar").unwrap();
        assert_eq!(fs::read(dst.join("copy")).unwrap(), b"data");
        assert_eq!(
            fs::metadata(dst.join("copy")).unwrap().ino(),
            fs::metadata(dst.join("orig")).unwrap().ino()
        );
    }

    #[test]
    fn extract_applies_directory_modes_after_contents() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = finish_tar(tmp.path(), "modes.tar", |tar| {
            add_entry(tar, "pkg/sub/", Some(tar::EntryType::Directory), 0o500, b"", None, false);
            add_entry(tar, "pkg/sub/file.txt", None, 0o644, b"x", None, false);
        });
        let dst = tmp.path().join("dst");
        extract(&archive, &dst, 1, "modes.tar").unwrap();
        assert_eq!(fs::read(dst.join("sub/file.txt")).unwrap(), b"x");
        let mode = fs::metadata(dst.join("sub")).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o500);
        fs::set_permissions(dst.join("sub"), fs::Permissions::from_mode(0o700)).unwrap();
    }
}
