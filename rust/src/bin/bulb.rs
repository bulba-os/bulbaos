use anyhow::{bail, Result};
use bulb_core::db;
use bulb_core::install::{InstallPolicy, Installer};
use bulb_core::model::{RepoKind, RepoTrust};
use bulb_core::{recipe, repo, search};
use std::path::{Path, PathBuf};

fn help() {
    println!(
        "bulb {}\n\
         Native packages, recipes, and local format import.\n\n\
         usage:\n\
         \x20      bulb <package>                 search and install a native package\n\
         \x20      bulb install <package...>      install native repository packages\n\
         \x20      bulb install <file...>         import .bulb, .deb, .rpm, .pkg.tar.*, or .apk\n\
         \x20      bulb build <recipe.toml|name> build a local or repository recipe in the sandbox\n\
         \x20      bulb recipe search <query>    search enabled recipe repositories\n\
         \x20      bulb recipe info <name>      show recipe source and trust\n\
         \x20      bulb remove <package...>       remove packages\n\
         \x20      bulb search <query>            search enabled repositories\n\
         \x20      bulb info <package>            package details and source trust\n\
         \x20      bulb list                      installed packages\n\
         \x20      bulb repo add <name> <url> --kind package|recipe --trust official|verified|community|local [--arch <arch>] [--key <hex>]\n\
         \x20      bulb repo list                 list configured repositories\n\
         \x20      bulb repo remove <name>        remove a repository\n\
         \x20      bulb sync                      refresh all enabled repository indexes\n\
       \x20      bulb upgrade                   install newer versions of installed packages\n\
         \x20      bulb verify                     verify installed files\n\
         \x20      bulb owns <path>                which package owns a file\n\
         \x20      bulb files <package>            files of a package\n\
         \x20      bulb tui                        full-screen browser\n\n\
         options:\n\
         \x20      --root <dir> --insecure --dry-run\n\
         \x20      --allow-community --allow-local\n\n\
         Community packages and recipes require --allow-community or interactive confirmation.\n\
         Local packages and recipe builds require --allow-local.",
        bulb_core::VERSION
    );
}

fn repo_help() {
    println!(
        "usage:\n\
         \x20      bulb repo add <name> <url> --kind package|recipe --trust official|verified|community|local [--arch <arch>] [--key <hex>]\n\
         \x20      bulb repo list\n\
         \x20      bulb repo remove <name>"
    );
}

fn option_value<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| anyhow::anyhow!("{flag} needs a value"))
}

fn repo_command(root: &Path, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("--help" | "-h") => {
            repo_help();
            Ok(())
        }
        Some("list") if args.len() == 1 => {
            let repos = repo::repos(root)?;
            println!(
                "{:<20} {:<40} {:<10} {:<8} ENABLED",
                "NAME", "URL", "TRUST", "KIND"
            );
            for r in repos {
                println!(
                    "{:<20} {:<40} {:<10} {:<8} {}",
                    r.name,
                    r.url,
                    r.trust.as_str(),
                    r.kind.as_str(),
                    if r.enabled { "yes" } else { "no" }
                );
            }
            Ok(())
        }
        Some("add") => {
            let mut name = None;
            let mut url = None;
            let mut trust = None;
            let mut key = None;
            let mut kind = RepoKind::Package;
            let mut arch = "x86_64".to_string();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--trust" => {
                        let value = option_value(args, &mut i, "--trust")?;
                        trust = Some(match value {
                            "official" => RepoTrust::Official,
                            "verified" => RepoTrust::Verified,
                            "community" => RepoTrust::Community,
                            "local" => RepoTrust::Local,
                            _ => bail!("invalid trust level: {value}"),
                        });
                    }
                    "--key" => key = Some(option_value(args, &mut i, "--key")?.to_string()),
                    "--arch" => arch = option_value(args, &mut i, "--arch")?.to_string(),
                    "--kind" => {
                        kind = match option_value(args, &mut i, "--kind")? {
                            "package" => RepoKind::Package,
                            "recipe" => RepoKind::Recipe,
                            value => bail!("invalid repository kind: {value}"),
                        };
                    }
                    _ if name.is_none() => name = Some(args[i].clone()),
                    _ if url.is_none() => url = Some(args[i].clone()),
                    _ => bail!("unknown repo add argument: {}", args[i]),
                }
                i += 1;
            }
            let name = name.ok_or_else(|| anyhow::anyhow!("repo add needs a name"))?;
            let url = url.ok_or_else(|| anyhow::anyhow!("repo add needs a URL"))?;
            let trust = trust.ok_or_else(|| anyhow::anyhow!("repo add needs --trust"))?;
            let verifying_key = key.as_deref().map(repo::parse_key).transpose()?;
            let fingerprint = verifying_key.as_ref().map(repo::key_fingerprint);
            repo::add(
                root,
                repo::RepoConfig {
                    name: name.clone(),
                    url,
                    trust,
                    kind,
                    enabled: true,
                    arch,
                    key,
                    key_fingerprint: fingerprint,
                },
            )?;
            println!("added {name} ({})", trust.as_str());
            Ok(())
        }
        Some("remove") => {
            if args.len() != 2 {
                bail!("usage: bulb repo remove <name>");
            }
            if !repo::remove(root, &args[1])? {
                bail!("repository not found: {}", args[1]);
            }
            println!("removed {}", args[1]);
            Ok(())
        }
        _ => {
            repo_help();
            anyhow::bail!("unknown repo command")
        }
    }
}

fn build_command(
    root: &Path,
    args: &[String],
    insecure: bool,
    dry_run: bool,
    policy: InstallPolicy,
) -> Result<()> {
    let mut recipe_path = None;
    let mut out = None;
    let mut cache = None;
    let mut toolchain = None;
    let mut jobs = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => out = Some(PathBuf::from(option_value(args, &mut i, "--out")?)),
            "--cache" => cache = Some(PathBuf::from(option_value(args, &mut i, "--cache")?)),
            "--toolchain" => {
                toolchain = Some(PathBuf::from(option_value(args, &mut i, "--toolchain")?))
            }
            "--jobs" | "-j" => {
                jobs = option_value(args, &mut i, "--jobs")?
                    .parse()
                    .map_err(|_| anyhow::anyhow!("--jobs needs a positive number"))?;
                if jobs == 0 {
                    bail!("--jobs needs a positive number");
                }
            }
            _ if recipe_path.is_none() => recipe_path = Some(PathBuf::from(&args[i])),
            _ => bail!("unknown build argument: {}", args[i]),
        }
        i += 1;
    }
    let recipe_path = recipe_path
        .ok_or_else(|| anyhow::anyhow!("usage: bulb build <recipe.toml|name> [--out <dir>]"))?;
    let interactive = std::io::IsTerminal::is_terminal(&std::io::stdin());
    let (source, remote) = if recipe_path.is_file() {
        let recipe = recipe::load(&recipe_path)?;
        policy.ensure_trust(
            [(
                recipe.package.name.as_str(),
                recipe_path.to_string_lossy().as_ref(),
                Some(RepoTrust::Local),
            )],
            interactive,
        )?;
        if recipe.build.sandbox == Some(false) {
            bail!("bulb build requires the recipe sandbox; remove sandbox = false");
        }
        println!(
            "source: local recipe {} (trust: local)",
            recipe_path.display()
        );
        (recipe_path, None)
    } else {
        let name = recipe_path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("remote recipe name must be UTF-8"))?;
        let (repos, entries) = repo::recipes(root, insecure)?;
        let entry = recipe::exact_latest(&entries, name)
            .cloned()
            .ok_or_else(|| {
                anyhow::anyhow!("recipe not found in configured recipe repositories: {name}")
            })?;
        policy.ensure_trust(
            [(entry.name.as_str(), entry.repo.as_str(), entry.trust)],
            interactive,
        )?;
        println!(
            "source: recipe repository {} (trust: {})",
            entry.repo,
            entry.trust.map(|t| t.as_str()).unwrap_or("unknown")
        );
        if dry_run {
            println!(
                "would build {} {} with the bubblewrap sandbox",
                entry.name, entry.version
            );
            return Ok(());
        }
        let path = repo::download_recipe(root, &repos, &entry, insecure)?;
        let recipe = recipe::load(&path)?;
        recipe::validate_remote(&recipe, &entry.name, &entry.version)?;
        if recipe.build.sandbox == Some(false) {
            bail!("bulb build requires the recipe sandbox; remove sandbox = false");
        }
        (path, Some(entry))
    };
    let out = out.unwrap_or_else(|| {
        if remote.is_some() {
            PathBuf::from(".")
        } else {
            source
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        }
    });
    let cache = cache.unwrap_or_else(|| std::env::temp_dir().join("bulb-cache"));
    if dry_run {
        let recipe = recipe::load(&source)?;
        println!(
            "would build {} with the bubblewrap sandbox",
            recipe.package.name
        );
        return Ok(());
    }
    let built = recipe::build_recipe(&source, &out, &cache, jobs, toolchain.as_deref(), false)?;
    println!(
        "built {} (trust: {})",
        built.display(),
        remote
            .as_ref()
            .and_then(|entry| entry.trust)
            .map(|trust| trust.as_str())
            .unwrap_or("local")
    );
    Ok(())
}

fn recipe_command(root: &Path, args: &[String], insecure: bool) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("search") => {
            let query = args[1..].join(" ");
            let (_, entries) = repo::recipes(root, insecure)?;
            let hits = recipe::search(&entries, &query);
            if hits.is_empty() {
                println!("no recipe matches for {query}");
            }
            for entry in hits {
                println!(
                    "{} {:<14} {:<10} {:<16} {}",
                    entry.name,
                    entry.version,
                    entry.trust.map(|t| t.as_str()).unwrap_or("unknown"),
                    entry.repo,
                    entry.desc
                );
            }
            Ok(())
        }
        Some("info") => {
            let name = args
                .get(1)
                .map(String::as_str)
                .ok_or_else(|| anyhow::anyhow!("usage: bulb recipe info <name>"))?;
            if args.len() != 2 {
                bail!("usage: bulb recipe info <name>");
            }
            let (_, entries) = repo::recipes(root, insecure)?;
            let entry = recipe::exact_latest(&entries, name)
                .ok_or_else(|| anyhow::anyhow!("recipe not found: {name}"))?;
            println!("{} {}", entry.name, entry.version);
            println!("{}", entry.desc);
            println!(
                "source: {} (trust: {})",
                entry.repo,
                entry.trust.map(|t| t.as_str()).unwrap_or("unknown")
            );
            if !entry.deps.is_empty() {
                println!("depends: {}", entry.deps.join(", "));
            }
            println!(
                "file: {} ({})",
                entry.file,
                bulb_core::util::fmt_size(entry.size)
            );
            println!("blake3: {}", entry.blake3);
            Ok(())
        }
        _ => bail!("usage: bulb recipe search <query> | bulb recipe info <name>"),
    }
}

fn local_path(value: &str) -> bool {
    value.starts_with('/')
        || value.starts_with("./")
        || value.starts_with("../")
        || Path::new(value).is_file()
}

fn install_command(
    root: &Path,
    reqs: &[String],
    insecure: bool,
    dry_run: bool,
    policy: InstallPolicy,
) -> Result<()> {
    if reqs.is_empty() {
        bail!("usage: bulb install <package-or-file...>");
    }
    let mut local = Vec::new();
    let mut repository = Vec::new();
    for req in reqs {
        if local_path(req) {
            local.push(PathBuf::from(req));
        } else {
            repository.push(req.clone());
        }
    }
    let (repos, entries) = repo::all(root, insecure)?;
    let mut inst = Installer::new_with_policy(root, &entries, &repos, insecure, policy)?;
    let mut installed = 0usize;
    let mixed = !local.is_empty() && !repository.is_empty();
    if !local.is_empty() {
        if !inst.policy.allow_local {
            bail!("local packages require --allow-local");
        }
        for path in &local {
            println!("source: local file {} (trust: local)", path.display());
            if dry_run {
                println!("would import {}", path.display());
            }
        }
        if !dry_run && !mixed {
            installed += inst.install_files(&local, true)?.len();
        }
    }
    if !repository.is_empty() {
        let plan = inst.plan(&repository)?;
        if plan.is_empty() && !mixed {
            println!("already up to date");
        } else {
            for p in &plan {
                println!("  {} {}", p.meta.name, p.meta.version);
            }
            if !dry_run {
                let t = std::time::Instant::now();
                if mixed {
                    installed += inst.install_combined(&local, &repository, true)?.len();
                } else {
                    installed += inst.install(&repository, true)?.len();
                }
                println!(
                    "installed {} package(s) in {:.0} ms",
                    installed,
                    t.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
    }
    if installed > 0 && repository.is_empty() {
        println!("installed {installed} package(s)");
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut root = PathBuf::from("/");
    let mut insecure = false;
    let mut dry_run = false;
    let mut allow_community = false;
    let mut allow_local = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                if i + 1 >= args.len() {
                    bail!("--root needs a directory");
                }
                root = PathBuf::from(&args[i + 1]);
                args.drain(i..=i + 1);
            }
            "--insecure" => {
                insecure = true;
                args.remove(i);
            }
            "--dry-run" | "-p" => {
                dry_run = true;
                args.remove(i);
            }
            "--allow-community" => {
                allow_community = true;
                args.remove(i);
            }
            "--allow-local" => {
                allow_local = true;
                args.remove(i);
            }
            "-h" | "--help" => {
                help();
                return Ok(());
            }
            "-V" | "--version" | "version" => {
                println!("bulb {}", bulb_core::VERSION);
                return Ok(());
            }
            _ => i += 1,
        }
    }

    if args.is_empty() {
        if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
            return bulb_core::tui::run(&root, insecure);
        }
        help();
        return Ok(());
    }

    let policy = InstallPolicy {
        allow_community,
        allow_local,
    };
    let cmd = args[0].as_str();
    let rest = &args[1..];
    match cmd {
        "help" => help(),
        "repo" => repo_command(&root, rest)?,
        "recipe" => recipe_command(&root, rest, insecure)?,
        "build" => build_command(&root, rest, insecure, dry_run, policy.clone())?,
        "install" | "add" | "-S" => {
            install_command(&root, rest, insecure, dry_run, policy.clone())?
        }
        "upgrade" | "-Su" => {
            let (repos, entries) = repo::all(&root, insecure)?;
            let mut installer = Installer::new_with_policy(
                &root,
                &entries,
                &repos,
                insecure,
                policy.clone(),
            )?;
            let candidates = if dry_run {
                installer.upgrade_candidates()
            } else {
                installer.upgrade(false)?
            };
            if candidates.is_empty() {
                println!("system is up to date");
            } else {
                for (name, from, to) in &candidates {
                    println!("{name} {from} -> {to}");
                }
            }
        }
        _ => {
            let (repos, entries) = repo::all(&root, insecure)?;
            let state = db::load(&root)?;
            match cmd {
                "remove" | "rm" | "-R" => {
                    if rest.is_empty() {
                        bail!("usage: bulb remove <package...>");
                    }
                    let mut inst = Installer::new(&root, &entries, &repos, insecure)?;
                    let gone = inst.remove(rest)?;
                    println!("removed {}", gone.join(", "));
                }
                "search" | "find" | "-Ss" => {
                    let q = rest.join(" ");
                    let hits = search::search(&entries, &state, &q);
                    if hits.is_empty() {
                        println!("no matches for {q}");
                        return Ok(());
                    }
                    for h in hits {
                        let mark = if h.installed { "●" } else { " " };
                        println!(
                            "{mark} {:<28} {:<14} {:<10} {:<16} {}",
                            h.entry.meta.name,
                            h.entry.meta.version,
                            h.entry.trust.map(|t| t.as_str()).unwrap_or("unknown"),
                            h.entry.repo,
                            h.entry.meta.desc
                        );
                    }
                }
                "info" => {
                    let q = rest.first().map(|s| s.as_str()).unwrap_or("");
                    let hits = search::search(&entries, &state, q);
                    if let Some(h) = search::exact(&hits, q) {
                        println!("{} {}", h.entry.meta.name, h.entry.meta.version);
                        println!("{}", h.entry.meta.desc);
                        println!(
                            "source: {} (trust: {})",
                            h.entry.repo,
                            h.entry.trust.map(|t| t.as_str()).unwrap_or("unknown")
                        );
                        if !h.entry.meta.deps.is_empty() {
                            println!("depends: {}", h.entry.meta.deps.join(", "));
                        }
                        println!(
                            "file: {} ({})",
                            h.entry.file,
                            bulb_core::util::fmt_size(h.entry.size)
                        );
                    } else {
                        println!("not found: {q}");
                    }
                }
                "list" | "ls" => {
                    for (name, inst) in &state.packages {
                        println!("{name} {}", inst.meta.version);
                    }
                }
                "sync" | "-Sy" => {
                    let (recipe_repos, recipe_entries) = repo::recipes(&root, insecure)?;
                    println!(
                        "synced {} package repo(s), {} package(s), {} recipe repo(s), {} recipe(s)",
                        repos.len(),
                        entries.len(),
                        recipe_repos.len(),
                        recipe_entries.len()
                    );
                }
                "verify" => {
                    let inst = Installer::new(&root, &entries, &repos, insecure)?;
                    let (bad, total) = inst.verify()?;
                    if bad == 0 {
                        println!("verified {total} file(s), all good");
                    } else {
                        println!("{bad} of {total} file(s) failed verification");
                        std::process::exit(1);
                    }
                }
                "owns" => {
                    let path = rest
                        .first()
                        .map(|s| s.trim_start_matches('/'))
                        .unwrap_or("");
                    let inst = Installer::new(&root, &entries, &repos, insecure)?;
                    let owners = inst.owners();
                    match owners.get(path) {
                        Some(n) => println!("{n}"),
                        None => {
                            println!("no owner for {path}");
                            std::process::exit(1);
                        }
                    }
                }
                "files" => {
                    let name = rest.first().map(|s| s.as_str()).unwrap_or("");
                    let inst = Installer::new(&root, &entries, &repos, insecure)?;
                    for f in inst.files(name)? {
                        println!("{f}");
                    }
                }
                "adopt" => {
                    let mut inst = Installer::new_with_policy(
                        &root,
                        &entries,
                        &repos,
                        insecure,
                        policy.clone(),
                    )?;
                    let n = inst.adopt(rest)?.len();
                    println!("adopted {n} package(s)");
                }
                "tui" => bulb_core::tui::run(&root, insecure)?,
                "-Syu" | "update" => {
                    println!("update is not wired to transactions yet");
                }
                _ if cmd.starts_with('-') => {
                    help();
                    std::process::exit(2);
                }
                _ => {
                    let q = args.join(" ");
                    let hits = search::search(&entries, &state, &q);
                    if hits.is_empty() {
                        println!("no matches for {q}");
                        std::process::exit(1);
                    }
                    if let Some(h) = search::exact(&hits, &q) {
                        if dry_run {
                            println!(
                                "would install {} {}",
                                h.entry.meta.name, h.entry.meta.version
                            );
                            return Ok(());
                        }
                        let mut inst =
                            Installer::new_with_policy(&root, &entries, &repos, insecure, policy)?;
                        let t = std::time::Instant::now();
                        let done = inst.install(std::slice::from_ref(&h.entry.meta.name), true)?;
                        println!(
                            "installed {} package(s) in {:.0} ms",
                            done.len(),
                            t.elapsed().as_secs_f64() * 1000.0
                        );
                    } else if std::io::IsTerminal::is_terminal(&std::io::stdin()) {
                        if bulb_core::tui::pick(&entries, &hits, &root, insecure, policy)?.is_some()
                        {
                            println!("installed");
                        }
                    } else {
                        for h in hits {
                            println!("{} {}", h.entry.meta.name, h.entry.meta.version);
                        }
                        std::process::exit(2);
                    }
                }
            }
        }
    }
    Ok(())
}
