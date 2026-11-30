use anyhow::{bail, Result};
use bulb_core::{pkg, repo};
use std::fs;
use std::path::{Path, PathBuf};

fn help() {
    println!(
        "bulb-dev {}\n\
         Native package and repository development tools.\n\n\
         usage:\n\
         \x20      bulb-dev new <dir> --name <name> --version <version> [--desc <text>] [--license <spdx>] [--dep <pkg>]...\n\
         \x20      bulb-dev validate <dir-or-recipe.toml>\n\
         \x20      bulb-dev pack --stage <dir> --meta <json> --out <pkg.bulb>\n\
         \x20      bulb-dev keygen <secret-key>\n\
         \x20      bulb-dev repo-add --key <secret-key> <repo-dir> <pkg.bulb...>\n\
         \x20      bulb-dev recipe-repo-add --key <secret-key> <repo-dir> <recipe.toml...>\n\
         \x20      bulb-dev convert <deb|rpm|pkg.tar.zst|apk> [-o out.bulb]\n\
         \x20      bulb-dev hash <file>\n\
         \x20      bulb-dev build <recipe.toml|recipes-dir> --out <dir> [--cache <dir>] [--toolchain <dir>] [--jobs <n>]\n\
         \x20      bulb-dev build-all <recipes-dir> --out <dir> [--cache <dir>] [--toolchain <dir>] [--jobs <n>]\n\n\
         Official and BUR repositories use the same recipe.toml format.",
        bulb_core::VERSION
    );
}

fn option_value<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| anyhow::anyhow!("{flag} needs a value"))
}

fn toml_string(value: &str) -> Result<String> {
    serde_json::to_string(value).map_err(Into::into)
}

fn scaffold(args: &[String]) -> Result<()> {
    let mut dir = None;
    let mut name = None;
    let mut version = None;
    let mut desc = String::new();
    let mut license = "LicenseRef-Unknown".to_string();
    let mut deps = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" => name = Some(option_value(args, &mut i, "--name")?.to_string()),
            "--version" => version = Some(option_value(args, &mut i, "--version")?.to_string()),
            "--desc" => desc = option_value(args, &mut i, "--desc")?.to_string(),
            "--license" => license = option_value(args, &mut i, "--license")?.to_string(),
            "--dep" => deps.push(option_value(args, &mut i, "--dep")?.to_string()),
            _ if dir.is_none() => dir = Some(PathBuf::from(&args[i])),
            _ => bail!("unknown new argument: {}", args[i]),
        }
        i += 1;
    }
    let dir = dir.ok_or_else(|| {
        anyhow::anyhow!("usage: bulb-dev new <dir> --name <name> --version <version>")
    })?;
    let name = name.ok_or_else(|| anyhow::anyhow!("--name is required"))?;
    let version = version.ok_or_else(|| anyhow::anyhow!("--version is required"))?;
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
    {
        bail!("package name may contain only ASCII letters, digits, '-', '_', '.', and '+'");
    }
    if version.is_empty()
        || version
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
    {
        bail!("package version must be non-empty and contain no control characters or path separators");
    }
    if dir.exists() && fs::read_dir(&dir)?.next().is_some() {
        bail!("{} is not empty", dir.display());
    }
    fs::create_dir_all(dir.join("src"))?;
    let source_readme = format!(
        "Place source files for {name} in this directory.\nReplace or extend the [[source]] entries in recipe.toml, then run bulb-dev hash on each source.\n"
    );
    fs::write(dir.join("src/README"), &source_readme)?;
    let source_hash = bulb_core::util::sha256_file(&dir.join("src/README"))?.0;
    let deps = deps
        .iter()
        .map(|d| toml_string(d))
        .collect::<Result<Vec<_>>>()?
        .join(", ");
    let install =
        format!("install -Dm644 \"$SRC_DIR/README\" \"$DESTDIR/usr/share/doc/{name}/README\"");
    let recipe = format!(
        "[package]\n\
         name = {name_toml}\n\
         version = {version_toml}\n\
         release = 1\n\
         arch = \"x86_64\"\n\
         desc = {desc_toml}\n\
         license = {license_toml}\n\
         deps = [{deps}]\n\n\
         # Optional split package. Trust is repository metadata, never a recipe field.\n\
         # [[subpackage]]\n\
         # name = {name_doc_toml}\n\
         # desc = \"Documentation for {name}\"\n\
         # paths = [\"usr/share/doc/{name}\"]\n\n\
         [[source]]\n\
         path = \"src/README\"\n\
         blake3 = {hash_toml}\n\
         dest = \"README\"\n\
         extract = false\n\n\
         # Example additional local source:\n\
         # [[source]]\n\
         # path = \"src/example.txt\"\n\
         # blake3 = \"<64-character BLAKE3 from bulb-dev hash src/example.txt>\"\n\
         # dest = \"example.txt\"\n\
         # extract = false\n\n\
         [build]\n\
         # sandbox = true\n\
         # prepare = []\n\
         # build = []\n\
         # check = []\n\
         install = [{install_toml}]\n",
        name_toml = toml_string(&name)?,
        name_doc_toml = toml_string(&format!("{name}-doc"))?,
        version_toml = toml_string(&version)?,
        desc_toml = toml_string(&desc)?,
        license_toml = toml_string(&license)?,
        hash_toml = toml_string(&source_hash)?,
        install_toml = toml_string(&install)?,
    );
    fs::write(dir.join("recipe.toml"), recipe)?;
    let file_name = format!("{name}-{version}-r1-x86_64.bulb");
    fs::write(
        dir.join("README.md"),
        format!(
            "# {name}\n\n{desc}\n\n\
             ## Validate and build\n\n\
             ```sh\n\
             bulb-dev validate .\n\
             bulb-dev build recipe.toml --out build --cache .cache\n\
             bulb-dev hash build/{file_name}\n\
             ```\n\n\
             The `bulb` runtime can build the same recipe without repository-specific changes:\n\n\
             ```sh\n\
             bulb build recipe.toml --allow-local --out build\n\
             ```\n\n\
             Official and BUR recipes both use `recipe.toml`. Moving a recipe between them\n\
             requires review, not conversion.\n"
        ),
    )?;
    fs::write(
        dir.join(".gitignore"),
        "build/\n.cache/\n*.bulb\n*.sbom.json\n*.lock.json\n",
    )?;
    println!("created {} for {name} {version}", dir.display());
    Ok(())
}

fn validate(path: &Path) -> Result<()> {
    let recipe_path = if path.is_dir() {
        path.join("recipe.toml")
    } else {
        path.to_path_buf()
    };
    let recipe = bulb_core::recipe::load(&recipe_path)?;
    for (index, source) in recipe.source.iter().enumerate() {
        if source.blake3.len() != 64 || !source.blake3.chars().all(|c| c.is_ascii_hexdigit()) {
            bail!(
                "{}: source {} needs a 64-character hexadecimal BLAKE3",
                recipe_path.display(),
                index + 1
            );
        }
    }
    println!("{} {}", recipe.package.name, recipe.package.version);
    println!("sources: {}", recipe.source.len());
    println!("recipe valid");
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let bin = "bulb-dev";
    match args.first().map(|s| s.as_str()) {
        Some("new") => scaffold(&args[1..])?,
        Some("validate") => {
            let path = args
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| anyhow::anyhow!("usage: {bin} validate <dir-or-recipe.toml>"))?;
            if args.len() != 2 {
                bail!("usage: {bin} validate <dir-or-recipe.toml>");
            }
            validate(&path)?;
        }
        Some("pack") => {
            let mut stage = None;
            let mut meta = None;
            let mut out = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--stage" => {
                        stage = Some(PathBuf::from(option_value(&args, &mut i, "--stage")?));
                        i += 1;
                    }
                    "--meta" => {
                        meta = Some(PathBuf::from(option_value(&args, &mut i, "--meta")?));
                        i += 1;
                    }
                    "--out" | "-o" => {
                        out = Some(PathBuf::from(option_value(&args, &mut i, "--out")?));
                        i += 1;
                    }
                    _ => bail!("unknown pack argument: {}", args[i]),
                }
            }
            let stage = stage.ok_or_else(|| anyhow::anyhow!("--stage is required"))?;
            let meta = meta.ok_or_else(|| anyhow::anyhow!("--meta is required"))?;
            let out = out.ok_or_else(|| anyhow::anyhow!("--out is required"))?;
            let m = pkg::write_package(&stage, &meta, &out)?;
            println!("{} {}\n{}", m.name, m.version, out.display());
        }
        Some("keygen") => {
            let path = args
                .get(1)
                .ok_or_else(|| anyhow::anyhow!("usage: {bin} keygen <secret>"))?;
            let pubkey = repo::keygen(Path::new(path))?;
            println!("{pubkey}");
        }
        Some("recipe-repo-add") => {
            let mut key = None;
            let mut dir = None;
            let mut recipes = Vec::new();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--key" => {
                        key = Some(PathBuf::from(option_value(&args, &mut i, "--key")?));
                        i += 1;
                    }
                    _ if dir.is_none() => {
                        dir = Some(PathBuf::from(&args[i]));
                        i += 1;
                    }
                    _ => {
                        recipes.push(PathBuf::from(&args[i]));
                        i += 1;
                    }
                }
            }
            let key = key.ok_or_else(|| anyhow::anyhow!("--key is required"))?;
            let dir = dir.ok_or_else(|| anyhow::anyhow!("repo dir is required"))?;
            let n = repo::recipe_add(&dir, &key, &recipes)?;
            println!("indexed {n} recipe(s) in {}", dir.display());
        }
        Some("repo-add") => {
            let mut key = None;
            let mut dir = None;
            let mut pkgs = Vec::new();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--key" => {
                        key = Some(PathBuf::from(option_value(&args, &mut i, "--key")?));
                        i += 1;
                    }
                    _ if dir.is_none() => {
                        dir = Some(PathBuf::from(&args[i]));
                        i += 1;
                    }
                    _ => {
                        pkgs.push(PathBuf::from(&args[i]));
                        i += 1;
                    }
                }
            }
            let key = key.ok_or_else(|| anyhow::anyhow!("--key is required"))?;
            let dir = dir.ok_or_else(|| anyhow::anyhow!("repo dir is required"))?;
            let n = repo::repo_add(&dir, &key, &pkgs)?;
            println!("indexed {n} package(s) in {}", dir.display());
        }
        Some("convert") => {
            let mut input = None;
            let mut out = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" | "--out" => {
                        out = Some(PathBuf::from(option_value(&args, &mut i, "--out")?));
                        i += 1;
                    }
                    _ if input.is_none() => {
                        input = Some(PathBuf::from(&args[i]));
                        i += 1;
                    }
                    _ => bail!("unknown convert argument: {}", args[i]),
                }
            }
            let input =
                input.ok_or_else(|| anyhow::anyhow!("usage: {bin} convert <pkg> [-o out.bulb]"))?;
            let out = out.unwrap_or_else(|| input.with_extension("bulb"));
            let m = bulb_core::convert::convert(&input, &out)?;
            println!("{} {} -> {}", m.name, m.version, out.display());
        }
        Some("hash") => {
            let path = args
                .get(1)
                .ok_or_else(|| anyhow::anyhow!("usage: {bin} hash <file>"))?;
            let (hash, size) = bulb_core::util::sha256_file(Path::new(path))?;
            println!("{hash}  {size}  {path}");
        }
        Some("build") | Some("build-all") => {
            let all = args[0] == "build-all";
            let mut root = None;
            let mut out = None;
            let mut cache = None;
            let mut toolchain = None;
            let mut jobs = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1);
            let mut no_sandbox = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" | "-o" => {
                        out = Some(PathBuf::from(option_value(&args, &mut i, "--out")?));
                        i += 1;
                    }
                    "--cache" => {
                        cache = Some(PathBuf::from(option_value(&args, &mut i, "--cache")?));
                        i += 1;
                    }
                    "--toolchain" => {
                        toolchain =
                            Some(PathBuf::from(option_value(&args, &mut i, "--toolchain")?));
                        i += 1;
                    }
                    "--jobs" | "-j" => {
                        jobs = option_value(&args, &mut i, "--jobs")?
                            .parse()
                            .map_err(|_| anyhow::anyhow!("--jobs needs a number"))?;
                        i += 1;
                    }
                    "--no-sandbox" => {
                        no_sandbox = true;
                        i += 1;
                    }
                    _ if root.is_none() => {
                        root = Some(PathBuf::from(&args[i]));
                        i += 1;
                    }
                    _ => bail!("unknown build argument: {}", args[i]),
                }
            }
            let root = root.ok_or_else(|| {
                anyhow::anyhow!("usage: {bin} build <recipe.toml|recipes-dir> --out <dir>")
            })?;
            let out = out.ok_or_else(|| anyhow::anyhow!("--out is required"))?;
            let cache = cache.unwrap_or_else(|| std::env::temp_dir().join("bulb-cache"));
            if all || root.is_dir() {
                for p in bulb_core::recipe::build_all(
                    &root,
                    &out,
                    &cache,
                    jobs,
                    toolchain.as_deref(),
                    no_sandbox,
                )? {
                    println!("{}", p.display());
                }
            } else {
                println!(
                    "{}",
                    bulb_core::recipe::build_recipe(
                        &root,
                        &out,
                        &cache,
                        jobs,
                        toolchain.as_deref(),
                        no_sandbox,
                    )?
                    .display()
                );
            }
        }
        Some("--help" | "-h" | "help") => help(),
        _ => {
            help();
            std::process::exit(2);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_recipe_creates_a_valid_documented_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("hello");
        scaffold(&[
            dir.display().to_string(),
            "--name".into(),
            "hello".into(),
            "--version".into(),
            "1.0".into(),
            "--desc".into(),
            "A native package".into(),
            "--license".into(),
            "MIT".into(),
            "--dep".into(),
            "glibc".into(),
        ])
        .unwrap();
        validate(&dir).unwrap();
        let recipe = bulb_core::recipe::load(&dir.join("recipe.toml")).unwrap();
        assert_eq!(recipe.package.name, "hello");
        assert_eq!(recipe.package.deps, vec!["glibc"]);
        assert_eq!(recipe.source.len(), 1);
        assert_eq!(recipe.source[0].blake3.len(), 64);
        assert!(fs::read_to_string(dir.join("recipe.toml"))
            .unwrap()
            .contains("# name = \"hello-doc\""));
        assert!(dir.join("src/README").is_file());
        assert!(dir.join("README.md").is_file());
        assert!(dir.join(".gitignore").is_file());
    }

    #[test]
    fn new_rejects_version_path_separators() {
        let tmp = tempfile::tempdir().unwrap();
        let err = scaffold(&[
            tmp.path().join("bad").display().to_string(),
            "--name".into(),
            "bad".into(),
            "--version".into(),
            "../../escape".into(),
        ])
        .unwrap_err();
        assert!(err.to_string().contains("path separators"));
    }

    #[test]
    fn validate_rejects_non_hex_source_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let recipe = tmp.path().join("recipe.toml");
        fs::write(
            &recipe,
            "[package]\nname = \"bad\"\nversion = \"1\"\n\n[[source]]\npath = \"src/file\"\nblake3 = \"zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz\"\n",
        )
        .unwrap();
        assert!(validate(&recipe)
            .unwrap_err()
            .to_string()
            .contains("hexadecimal"));
    }
}
