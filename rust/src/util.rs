use anyhow::{Context, Result};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

/// Reject absolute paths, `..`, and empty components before anything touches the root.
pub fn safe_rel(path: &str) -> Result<PathBuf> {
    let p = Path::new(path);
    if p.is_absolute() {
        anyhow::bail!("absolute path in package: {path}");
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(v) => out.push(v),
            Component::CurDir => {}
            _ => anyhow::bail!("unsafe path in package: {path}"),
        }
    }
    if out.as_os_str().is_empty() {
        anyhow::bail!("empty path in package");
    }
    Ok(out)
}

pub fn root_path(root: &Path, rel: &str) -> Result<PathBuf> {
    Ok(root.join(safe_rel(rel)?))
}

pub fn checked_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let root = fs::canonicalize(root)?;
    let path = root.join(safe_rel(rel)?);
    let rel_parent = path
        .parent()
        .context("path has no parent")?
        .strip_prefix(&root)?
        .to_path_buf();
    let mut current = root;
    for component in rel_parent.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(md) if md.is_dir() => {}
            Ok(_) => anyhow::bail!("path uses non-directory {}", current.display()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

pub fn sha256_file(path: &Path) -> Result<(String, u64)> {
    let mut f = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let n = std::io::copy(&mut f, &mut hasher)?;
    Ok((hasher.finalize().to_hex().to_string(), n))
}

pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    let mode = fs::metadata(path)
        .map(|metadata| metadata.permissions().mode() & 0o7777)
        .unwrap_or(0o644);
    atomic_write_mode(path, data, mode)
}

pub fn atomic_write_private(path: &Path, data: &[u8]) -> Result<()> {
    atomic_write_mode(path, data, 0o600)
}

fn atomic_write_mode(path: &Path, data: &[u8], mode: u32) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Fsync a directory so a create/rename/removal inside it is durable.
pub fn sync_dir(path: &Path) -> Result<()> {
    let dir = if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    };
    fs::File::open(dir)
        .with_context(|| format!("open dir {}", dir.display()))?
        .sync_all()
        .with_context(|| format!("sync dir {}", dir.display()))?;
    Ok(())
}

pub fn safe_file_name(name: &str) -> Result<&str> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\\'])
        || name.chars().any(char::is_control)
    {
        anyhow::bail!("unsafe file name: {name}");
    }
    Ok(name)
}

pub fn fmt_size(n: u64) -> String {
    const K: f64 = 1024.0;
    let n = n as f64;
    if n >= K * K * K {
        format!("{:.1} GiB", n / K / K / K)
    } else if n >= K * K {
        format!("{:.1} MiB", n / K / K)
    } else if n >= K {
        format!("{:.1} KiB", n / K)
    } else {
        format!("{n:.0} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_reject_traversal() {
        assert_eq!(safe_file_name("foo-1.0.toml").unwrap(), "foo-1.0.toml");
        for bad in ["", ".", "..", "../foo", "a/b", "a\\b"] {
            assert!(safe_file_name(bad).is_err(), "accepted {bad}");
        }
    }

    #[test]
    fn atomic_write_does_not_follow_predictable_temp_symlink() {
        let tmp = tempfile::tempdir().unwrap();
        let victim = tmp.path().join("victim");
        fs::write(&victim, b"original").unwrap();
        let output = tmp.path().join("state.json");
        let predictable = output.with_extension(format!("tmp.{}", std::process::id()));
        std::os::unix::fs::symlink(&victim, &predictable).unwrap();

        atomic_write(&output, b"replacement").unwrap();

        assert_eq!(fs::read(victim).unwrap(), b"original");
        assert_eq!(fs::read(output).unwrap(), b"replacement");
    }
}
