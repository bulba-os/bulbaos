use crate::model::Meta;
use crate::pkg;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    Deb,
    Arch,
    Apk,
    Rpm,
    Unknown,
}

pub fn detect(path: &Path) -> Kind {
    let n = path.file_name().unwrap_or_default().to_string_lossy();
    if n.ends_with(".deb") {
        Kind::Deb
    } else if n.contains(".pkg.tar") {
        Kind::Arch
    } else if n.ends_with(".apk") {
        Kind::Apk
    } else if n.ends_with(".rpm") {
        Kind::Rpm
    } else {
        Kind::Unknown
    }
}

fn split_deps(s: &str, sep: char) -> Vec<String> {
    s.split(sep)
        .map(|d| {
            let d = d.trim();
            // Debian: "libc6 (>= 2.38)" -> "libc6>=2.38"
            let d = d.replace(" (", "").replace(')', "");
            d.replace(' ', "")
        })
        .filter(|d| !d.is_empty() && !d.starts_with('<'))
        .collect()
}

fn tar_from(reader: Box<dyn Read>, stage: &Path) -> Result<Vec<PathBuf>> {
    let mut ar = tar::Archive::new(reader);
    let mut paths = Vec::new();
    for ent in ar.entries()? {
        let mut ent = ent?;
        let raw = ent.path()?.to_string_lossy().replace('\\', "/");
        let rel = raw.trim_start_matches("./").to_string();
        if rel.is_empty() || rel == "." {
            continue;
        }
        if rel.starts_with(".PKGINFO")
            || rel.starts_with(".BUILDINFO")
            || rel.starts_with(".MTREE")
            || rel.starts_with(".INSTALL")
            || rel.starts_with("DEBIAN/")
            || rel == "control"
            || rel.starts_with("control")
        {
            continue;
        }
        let rel = crate::util::safe_rel(&rel)?;
        if !ent.unpack_in(stage)? {
            anyhow::bail!("unsafe package path: {}", ent.path()?.display());
        }
        paths.push(stage.join(rel));
    }
    Ok(paths)
}

fn read_tar_entry(reader: Box<dyn Read>, names: &[&str]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut ar = tar::Archive::new(reader);
    let mut out = BTreeMap::new();
    for ent in ar.entries()? {
        let mut ent = ent?;
        let p = ent.path()?.to_string_lossy().replace('\\', "/");
        let p = p.trim_start_matches("./").to_string();
        if names.iter().any(|n| p == *n || p.ends_with(n)) {
            let mut v = Vec::new();
            ent.read_to_end(&mut v)?;
            out.insert(p, v);
        }
    }
    Ok(out)
}

fn deb(path: &Path, stage: &Path) -> Result<Meta> {
    let f = fs::File::open(path)?;
    let mut ar = ar::Archive::new(f);
    let mut control: Option<Vec<u8>> = None;
    let mut data: Option<Vec<u8>> = None;
    while let Some(ent) = ar.next_entry() {
        let ent = ent?;
        let name = String::from_utf8_lossy(ent.header().identifier()).to_string();
        let mut v = Vec::new();
        let mut ent = ent;
        ent.read_to_end(&mut v)?;
        if name.starts_with("control.tar") {
            control = Some(v);
        } else if name.starts_with("data.tar") {
            data = Some(v);
        }
    }
    let control = control.context("deb control.tar missing")?;
    let data = data.context("deb data.tar missing")?;
    let ctl_name = if path.to_string_lossy().contains("xz") {
        "xz"
    } else {
        ""
    };
    // Debian control archives are commonly xz, gz or zst; sniff the magic.
    let ctl = decompress(control.clone())?;
    let ctl_files = read_tar_entry(ctl, &["control"])?;
    let control_text = ctl_files.values().next().context("control file missing")?;
    let text = String::from_utf8_lossy(control_text);
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if !line.starts_with(' ') {
                fields.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
    }
    let _ = ctl_name;
    let data_reader = decompress(data)?;
    tar_from(data_reader, stage)?;
    let mut scripts = BTreeMap::new();
    for (n, v) in read_tar_entry(
        decompress(control)?,
        &["postinst", "preinst", "prerm", "postrm"],
    )? {
        scripts.insert(
            n.rsplit('/')
                .next()
                .unwrap_or(&n)
                .replace("inst", "_install")
                .replace("rm", "_remove"),
            String::from_utf8_lossy(&v).to_string(),
        );
    }
    Ok(Meta {
        name: fields.get("package").cloned().unwrap_or_default(),
        version: fields.get("version").cloned().unwrap_or_default(),
        arch: fields.get("architecture").cloned().unwrap_or_default(),
        release: 1,
        desc: fields
            .get("description")
            .cloned()
            .unwrap_or_default()
            .replace('\n', " "),
        deps: split_deps(fields.get("depends").map(|s| s.as_str()).unwrap_or(""), ','),
        provides: split_deps(
            fields.get("provides").map(|s| s.as_str()).unwrap_or(""),
            ',',
        ),
        conflicts: split_deps(
            fields.get("conflicts").map(|s| s.as_str()).unwrap_or(""),
            ',',
        ),
        scripts,
        ..Default::default()
    })
}

fn decompress(v: Vec<u8>) -> Result<Box<dyn Read>> {
    if v.starts_with(&[0x1f, 0x8b]) {
        return Ok(Box::new(flate2::read::GzDecoder::new(
            std::io::Cursor::new(v),
        )));
    }
    if v.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        return Ok(Box::new(xz2::read::XzDecoder::new(std::io::Cursor::new(v))));
    }
    if v.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        return Ok(Box::new(zstd::Decoder::new(std::io::Cursor::new(v))?));
    }
    if v.starts_with(b"BZh") {
        return Ok(Box::new(bzip2::read::BzDecoder::new(std::io::Cursor::new(
            v,
        ))));
    }
    Ok(Box::new(std::io::Cursor::new(v)))
}

fn parse_kv(text: &str) -> Meta {
    let mut name = String::new();
    let mut version = String::new();
    let mut arch = String::new();
    let mut desc = String::new();
    let mut deps = Vec::new();
    let mut provides = Vec::new();
    let mut conflicts = Vec::new();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "pkgname" => name = v.to_string(),
            "pkgver" => version = v.to_string(),
            "arch" => arch = v.to_string(),
            "pkgdesc" => desc = v.to_string(),
            "depend" => deps.push(v.to_string()),
            "provides" => provides.push(v.to_string()),
            "conflicts" => conflicts.push(v.to_string()),
            _ => {}
        }
    }
    Meta {
        name,
        version,
        arch,
        release: 1,
        desc,
        deps,
        provides,
        conflicts,
        scripts: BTreeMap::new(),
        ..Default::default()
    }
}

fn arch_like(path: &Path, stage: &Path, kind: Kind) -> Result<Meta> {
    let f = fs::File::open(path)?;
    let data: Box<dyn Read> = match kind {
        Kind::Apk => Box::new(flate2::read::GzDecoder::new(f)),
        _ => {
            let n = path.to_string_lossy();
            if n.ends_with(".zst") {
                Box::new(zstd::Decoder::new(f)?)
            } else if n.ends_with(".xz") {
                Box::new(xz2::read::XzDecoder::new(f))
            } else if n.ends_with(".gz") {
                Box::new(flate2::read::GzDecoder::new(f))
            } else {
                Box::new(f)
            }
        }
    };
    let mut ar = tar::Archive::new(data);
    let mut meta = Meta::default();
    let mut install_script = String::new();
    for ent in ar.entries()? {
        let mut ent = ent?;
        let p = ent.path()?.to_string_lossy().replace('\\', "/");
        let rel = p.trim_start_matches("./").to_string();
        if rel == ".PKGINFO" || rel.ends_with("/.PKGINFO") {
            let mut s = String::new();
            ent.read_to_string(&mut s)?;
            meta = parse_kv(&s);
        } else if rel == ".INSTALL" || rel.ends_with("/.INSTALL") {
            ent.read_to_string(&mut install_script)?;
        }
    }
    let mut scripts = BTreeMap::new();
    if !install_script.is_empty() {
        scripts.insert("install".into(), install_script);
    }
    meta.scripts = scripts;
    // Second pass to materialize payload.
    let f = fs::File::open(path)?;
    let data: Box<dyn Read> = match kind {
        Kind::Apk => Box::new(flate2::read::GzDecoder::new(f)),
        _ => {
            let n = path.to_string_lossy();
            if n.ends_with(".zst") {
                Box::new(zstd::Decoder::new(f)?)
            } else if n.ends_with(".xz") {
                Box::new(xz2::read::XzDecoder::new(f))
            } else if n.ends_with(".gz") {
                Box::new(flate2::read::GzDecoder::new(f))
            } else {
                Box::new(f)
            }
        }
    };
    tar_from(data, stage)?;
    Ok(meta)
}

fn rpm(path: &Path, stage: &Path) -> Result<Meta> {
    let qf = "%{NAME}\n%{VERSION}-%{RELEASE}\n%{ARCH}\n%{SUMMARY}\n%{REQUIRENAME}\n%{PROVIDES}\n";
    let out = Command::new("rpm")
        .args(["-qp", "--qf", qf])
        .arg(path)
        .output();
    let mut meta = Meta::default();
    if let Ok(o) = out {
        if o.status.success() {
            let s = String::from_utf8_lossy(&o.stdout);
            let mut lines = s.lines();
            meta.name = lines.next().unwrap_or("").into();
            meta.version = lines.next().unwrap_or("").into();
            meta.arch = lines.next().unwrap_or("").into();
            meta.desc = lines.next().unwrap_or("").into();
            meta.deps = lines
                .next()
                .unwrap_or("")
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
            meta.provides = lines
                .next()
                .unwrap_or("")
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
        }
    }
    let mut producer = Command::new("rpm2cpio")
        .arg(path)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| anyhow::anyhow!("rpm2cpio is not installed"))?;
    let mut consumer = Command::new("cpio")
        .args(["-idm", "--quiet", "--no-absolute-filenames"])
        .current_dir(stage)
        .stdin(Stdio::from(producer.stdout.take().unwrap()))
        .spawn()
        .map_err(|_| anyhow::anyhow!("cpio is not installed"))?;
    let output = producer.wait_with_output()?;
    if !output.status.success() {
        bail!("rpm2cpio failed");
    }
    if !consumer.wait()?.success() {
        bail!("cpio failed");
    }
    if meta.name.is_empty() {
        bail!("could not read rpm metadata");
    }
    Ok(meta)
}

pub fn convert(input: &Path, out: &Path) -> Result<Meta> {
    let kind = detect(input);
    let stage = tempfile::tempdir()?;
    let meta = match kind {
        Kind::Deb => deb(input, stage.path())?,
        Kind::Arch => arch_like(input, stage.path(), Kind::Arch)?,
        Kind::Apk => arch_like(input, stage.path(), Kind::Apk)?,
        Kind::Rpm => rpm(input, stage.path())?,
        Kind::Unknown => bail!("unsupported package format: {}", input.display()),
    };
    if meta.name.is_empty() || meta.version.is_empty() {
        bail!("converter could not determine name/version");
    }
    let meta_file = tempfile::NamedTempFile::new()?;
    fs::write(meta_file.path(), serde_json::to_vec_pretty(&meta)?)?;
    pkg::write_package(stage.path(), meta_file.path(), out)?;
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converted_archive_cannot_escape_through_symlink_parent() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("data.tar");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        let f = fs::File::create(&archive).unwrap();
        let mut tar = tar::Builder::new(f);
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
        let stage = tmp.path().join("stage");
        fs::create_dir_all(&stage).unwrap();
        assert!(tar_from(Box::new(fs::File::open(archive).unwrap()), &stage).is_err());
        assert!(!outside.join("escape").exists());
    }
}
