//! Declarative build recipes for bulb.
//!
//! A recipe is a TOML file. It pins every source by BLAKE3, builds in a
//! throw-away directory, installs into a staging tree with DESTDIR, and emits a
//! deterministic `.bulb` plus an SBOM. No fakeroot, no implicit host files.

use crate::model::Meta;
use crate::pkg;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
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
        anyhow::bail!("{}: package.name and package.version are required", path.display());
    }
    for s in &r.source {
        if s.blake3.len() != 64 {
            anyhow::bail!("{}: source {} needs a 64-char BLAKE3", path.display(), s.url);
        }
        if s.url.is_empty() && s.path.is_empty() {
            anyhow::bail!("{}: source needs url or path", path.display());
        }
    }
    Ok(r)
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
    if recipe.subpackages.is_empty() && cached.is_file() {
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
            fs::write(name.with_extension("lock.json"), serde_json::to_vec_pretty(&v)?)?;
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

    let env = build_env(recipe_path, &src, &stage, cache, jobs, toolchain, &recipe.build.env);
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
            desc: if sub.desc.is_empty() { format!("{} subpackage", pkg.name) } else { sub.desc.clone() },
            deps: {
                let mut d = pkg.deps.clone();
                d.extend(sub.deps.clone());
                d.push(format!("{}={}", pkg.name, pkg.version));
                d
            },
            provides: Vec::new(),
            conflicts: Vec::new(),
            scripts: BTreeMap::new(),
        };
        outputs.push(emit_package(&sub_stage, &meta, recipe_path, recipe_blake3.clone(), &source_records, out_dir)?);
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
    };
    outputs.push(emit_package(&stage, &meta, recipe_path, recipe_blake3.clone(), &source_records, out_dir)?);
    let out = outputs.last().unwrap().clone();
    if !recipe.subpackages.is_empty() {
        return Ok(out);
    }

    if recipe.subpackages.is_empty() {
        fs::copy(&out, &cached)?;
        fs::copy(out.with_extension("sbom.json"), cached.with_extension("sbom.json"))?;
        fs::copy(out.with_extension("lock.json"), cached.with_extension("lock.json"))?;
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
    for e in WalkDir::new(root).max_depth(4).into_iter().filter_map(|e| e.ok()) {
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
        built.push(build_recipe(&path, out_dir, cache, jobs, toolchain, no_sandbox)?);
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
    let dl = cache.join("downloads");
    fs::create_dir_all(&dl)?;
    let stored = dl.join(format!("{}-{}", &s.blake3[..16], name));
    if !stored.is_file() {
        if !s.url.is_empty() {
            let resp = ureq::get(&s.url)
                .call()
                .with_context(|| format!("download {}", s.url))?;
            let mut reader = resp.into_reader();
            let tmp = stored.with_extension("part");
            let mut f = fs::File::create(&tmp)?;
            std::io::copy(&mut reader, &mut f)?;
            fs::rename(tmp, &stored)?;
        } else {
            let p = if Path::new(&s.path).is_absolute() {
                PathBuf::from(&s.path)
            } else {
                recipe_path.parent().unwrap_or(Path::new(".")).join(&s.path)
            };
            fs::copy(&p, &stored).with_context(|| format!("copy {}", p.display()))?;
        }
        let (hash, _) = crate::util::sha256_file(&stored)?;
        if hash != s.blake3 {
            let _ = fs::remove_file(&stored);
            anyhow::bail!("{name}: source BLAKE3 mismatch (got {hash})");
        }
    }
    Ok((stored, name))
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
    let mut ar = tar::Archive::new(reader);
    for entry in ar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_path_buf();
        let rel: PathBuf = path.components().skip(strip as usize).collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dst.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        entry.unpack(&target)?;
    }
    Ok(())
}

fn build_env(
    recipe_path: &Path,
    src: &Path,
    stage: &Path,
    cache: &Path,
    jobs: usize,
    toolchain: Option<&Path>,
    extra: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut env: BTreeMap<String, String> = std::env::vars().collect();
    env.insert("DESTDIR".into(), stage.display().to_string());
    env.insert("PREFIX".into(), "/usr".into());
    env.insert("SOURCE_DATE_EPOCH".into(), "0".into());
    env.insert("MAKEFLAGS".into(), format!("-j{}", jobs.max(1)));
    env.insert("RECIPE_DIR".into(), recipe_path.parent().unwrap_or(Path::new(".")).display().to_string());
    env.insert("SRC_DIR".into(), src.display().to_string());
    env.insert("STAGE_DIR".into(), stage.display().to_string());
    env.insert("CACHE_DIR".into(), cache.display().to_string());
    if let Some(tc) = toolchain {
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
            env.insert("PKG_CONFIG_SYSROOT_DIR".into(), sysroot.display().to_string());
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
        let rel = e.path().strip_prefix(stage)?.to_string_lossy().replace('\\', "/");
        if paths.iter().any(|p| path_match(&rel, p)) {
            let dst = dest.join(&rel);
            if let Some(parent) = dst.parent() { fs::create_dir_all(parent)?; }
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
    let file = format!("{}-{}-r{}-{}.bulb", meta.name, meta.version, meta.release, meta.arch);
    let out = out_dir.join(&file);
    pkg::write_package(stage, &meta_path, &out)?;
    let manifest = pkg::read_manifest(&out)?;
    let sbom = Sbom {
        spdx_version: "SPDX-2.3".into(),
        name: format!("{}-{}-r{}", meta.name, meta.version, meta.release),
        document_namespace: format!("https://bulbaos.org/spdx/{}/{}/{}", meta.name, meta.version, meta.release),
        recipe: BTreeMap::from([
            ("path".into(), recipe_path.display().to_string()),
            ("blake3".into(), recipe_blake3.clone()),
            ("license".into(), String::new()),
        ]),
        sources: sources.to_vec(),
        files: manifest.files.iter().filter(|f| f.kind == "file").map(|f| {
            BTreeMap::from([
                ("path".into(), f.path.clone()),
                ("blake3".into(), f.blake3.clone()),
                ("size".into(), f.size.to_string()),
            ])
        }).collect(),
    };
    fs::write(out.with_extension("sbom.json"), serde_json::to_vec_pretty(&sbom)?)?;
    let (hash, size) = crate::util::sha256_file(&out)?;
    let lock = serde_json::json!({
        "schema": 1,
        "package": file,
        "blake3": hash,
        "size": size,
        "recipe": recipe_blake3,
        "sources": sources,
    });
    fs::write(out.with_extension("lock.json"), serde_json::to_vec_pretty(&lock)?)?;
    Ok(out)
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
                .arg("--ro-bind").arg("/").arg("/")
                .arg("--dev").arg("/dev")
                .arg("--proc").arg("/proc")
                .arg("--tmpfs").arg("/tmp")
                .arg("--bind").arg(dir).arg(dir)
                .arg("--bind").arg(env.get("STAGE_DIR").map(String::as_str).unwrap_or("/tmp")).arg(env.get("STAGE_DIR").map(String::as_str).unwrap_or("/tmp"))
                .arg("--chdir").arg(dir)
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
        let status = c
            .status()
            .with_context(|| format!("run {phase}: {cmd}"))?;
        if !status.success() {
            anyhow::bail!("{phase} failed ({}): {cmd}", status);
        }
    }
    Ok(())
}
