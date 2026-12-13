//! Read-only OS status (`bulb os status`).
//!
//! Design: `docs/AB-UPDATES.md` (A/B slots `@root` / `@root-next` on one
//! btrfs partition; `systemd-sysupdate` rejected as experimental). The
//! installer creates a single `BULBAOS-A` partition with `@root`,
//! `@root-next`, `@home`, `@var` and `@snapshots` subvolumes; slot B is
//! only bootable after `bulb os update` fills `@root-next` (TASKS E15).
//!
//! Everything here is read-only: it reads `<root>/proc/cmdline`,
//! `<root>/proc/mounts`, the Secure Boot `SetupMode` efivar, and the ESP
//! directory listing under `--root`, and parses `blkid` /
//! `btrfs subvolume list` output when those binaries exist. External
//! binaries are only probed for the host root (`--root /`); for a fixture
//! root they are reported unavailable instead of leaking host devices.
//! Unknowns are labelled, never guessed, and no path panics on external
//! text: every lookup is checked instead of unwrapped.
//!
//! `bulb os plan-update` is the read-only first slice of the A/B update
//! flow above: it verifies a signed offline bundle and prints a numbered
//! plan with a READY/BLOCKED verdict. It writes nothing anywhere.
//!
//! `bulb os update` applies that plan to the inactive slot (`@root-next`),
//! `bulb os confirm` rotates the slots after the candidate booted, and
//! `bulb os rollback` returns the default entry to the previous slot.
//! Slot A is `@root` + `/EFI/Linux/bulbaos.efi`; slot B is `@root-next` +
//! `/EFI/Linux/bulbaos-b.efi`. One btrfs filesystem holds both, so the
//! filesystem label stays `BULBAOS-A` and the slot is selected by
//! `rootflags=subvol=` (a subvolume cannot carry its own label).
//!
//! Bundle format (a directory, e.g. `bulba-update-<ver>.bundle/`):
//! - `manifest.json`: `{"version", "target_slot": "A"|"B", "image",
//!   "image_blake3", "image_size", "min_bulba_version"}` where `image`
//!   is a bare file name inside the bundle (e.g. `rootfs.img.zst`; this
//!   slice never decompresses it, updates later may wrap the directory).
//! - `manifest.json.sig`: 128 hex chars, Ed25519 over the exact
//!   `manifest.json` bytes (same format as the repo `index.json.sig`).
//! - the image file named by `image`.
//! The `--key` file holds the 32-byte Ed25519 public key as 64 hex chars
//! (the `repo::parse_key` format). Exit codes: 0 READY, 1 BLOCKED with
//! reasons printed, 2 usage/io/parse errors.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufReader, Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const SLOT_A_SUBVOL: &str = "@root";
pub const SLOT_B_SUBVOL: &str = "@root-next";
pub const SLOT_A_LABEL: &str = "BULBAOS-A";
pub const SLOT_B_LABEL: &str = "BULBAOS-B";
const SETUP_MODE_VAR: &str = "SetupMode-8be4df61-93ca-11d2-aa4d-00c04fa3210b";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cmdline {
    pub root: Option<String>,
    pub subvol: Option<String>,
}

fn normalize_subvol(value: &str) -> &str {
    value.trim_start_matches('/')
}

/// Parse `root=` and the `subvol=` inside `rootflags=` (comma-separated).
pub fn parse_cmdline(text: &str) -> Cmdline {
    let mut cmd = Cmdline::default();
    for token in text.split_whitespace() {
        if cmd.root.is_none() {
            if let Some(v) = token.strip_prefix("root=") {
                if !v.is_empty() {
                    cmd.root = Some(v.to_string());
                }
            }
        }
        if cmd.subvol.is_none() {
            if let Some(flags) = token.strip_prefix("rootflags=") {
                for part in flags.split(',') {
                    if let Some(v) = part.strip_prefix("subvol=") {
                        let v = normalize_subvol(v);
                        if !v.is_empty() {
                            cmd.subvol = Some(v.to_string());
                        }
                    }
                }
            } else if let Some(v) = token.strip_prefix("subvol=") {
                let v = normalize_subvol(v);
                if !v.is_empty() {
                    cmd.subvol = Some(v.to_string());
                }
            }
        }
    }
    cmd
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub source: String,
    pub mountpoint: String,
    pub fstype: String,
    pub options: Vec<String>,
}

fn unescape_mount_field(s: &str) -> String {
    s.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

/// Parse `/proc/mounts` lines. Malformed lines are skipped.
pub fn parse_mounts(text: &str) -> Vec<Mount> {
    let mut mounts = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (Some(source), Some(mountpoint), Some(fstype)) =
            (fields.first(), fields.get(1), fields.get(2))
        else {
            continue;
        };
        let options = fields
            .get(3)
            .map(|o| o.split(',').map(str::to_string).collect())
            .unwrap_or_default();
        mounts.push(Mount {
            source: unescape_mount_field(source),
            mountpoint: unescape_mount_field(mountpoint),
            fstype: (*fstype).to_string(),
            options,
        });
    }
    mounts
}

pub fn mount_subvols(mounts: &[Mount]) -> Vec<String> {
    let mut out = Vec::new();
    for m in mounts {
        for opt in &m.options {
            if let Some(v) = opt.strip_prefix("subvol=") {
                let v = normalize_subvol(v);
                if !v.is_empty() && !out.iter().any(|x| x == v) {
                    out.push(v.to_string());
                }
            }
        }
    }
    out
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LabelEntry {
    pub device: String,
    pub label: Option<String>,
    pub uuid: Option<String>,
    pub partuuid: Option<String>,
    pub fstype: Option<String>,
}

fn kv_value<'a>(token: &'a str, key: &str) -> Option<&'a str> {
    let v = token.strip_prefix(&format!("{key}="))?;
    let v = v
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(v);
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// Parse `blkid` output in both the default (`DEV: LABEL="x" ...`) and
/// `-o export` (`DEVNAME=...` groups) formats. Garbage lines are skipped.
pub fn parse_blkid(text: &str) -> Vec<LabelEntry> {
    let mut entries: Vec<LabelEntry> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((dev, rest)) = line.split_once(": ") {
            if !dev.starts_with('/') {
                continue;
            }
            let mut e = LabelEntry {
                device: dev.trim().to_string(),
                ..Default::default()
            };
            for tok in rest.split_whitespace() {
                if let Some(v) = kv_value(tok, "LABEL") {
                    e.label = Some(v.to_string());
                } else if let Some(v) = kv_value(tok, "UUID") {
                    e.uuid = Some(v.to_string());
                } else if let Some(v) = kv_value(tok, "PARTUUID") {
                    e.partuuid = Some(v.to_string());
                } else if let Some(v) = kv_value(tok, "TYPE") {
                    e.fstype = Some(v.to_string());
                }
            }
            entries.push(e);
        } else if let Some(v) = kv_value(line, "DEVNAME") {
            entries.push(LabelEntry {
                device: v.to_string(),
                ..Default::default()
            });
        } else if let Some(last) = entries.last_mut() {
            if let Some(v) = kv_value(line, "LABEL") {
                last.label = Some(v.to_string());
            } else if let Some(v) = kv_value(line, "UUID") {
                last.uuid = Some(v.to_string());
            } else if let Some(v) = kv_value(line, "PARTUUID") {
                last.partuuid = Some(v.to_string());
            } else if let Some(v) = kv_value(line, "TYPE") {
                last.fstype = Some(v.to_string());
            }
        }
    }
    entries
}

/// Parse `btrfs subvolume list` output; paths follow the `path` keyword.
pub fn parse_btrfs_subvolumes(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if !line.starts_with("ID ") {
            continue;
        }
        if let Some((_, path)) = line.split_once(" path ") {
            let path = normalize_subvol(path.trim());
            if !path.is_empty() {
                out.push(path.to_string());
            }
        }
    }
    out
}

/// SetupMode efivar data: 4 attribute bytes followed by the value byte.
pub fn parse_setup_mode(bytes: &[u8]) -> Option<u8> {
    bytes.get(4).copied()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UkiFile {
    pub name: String,
    pub size: u64,
}

/// List `*.efi` files (case-insensitive extension) in `dir`, sorted by name.
pub fn list_uki_files(dir: &Path) -> std::io::Result<Vec<UkiFile>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("efi") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        files.push(UkiFile {
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size: meta.len(),
        });
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

fn find_binary(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if !candidate.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let executable = candidate
                .metadata()
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false);
            if !executable {
                continue;
            }
        }
        return Some(candidate);
    }
    None
}

fn run_text(prog: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new(prog).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[derive(Debug, Default, Clone)]
pub struct StatusInput {
    pub cmdline: Option<String>,
    pub mounts: Option<String>,
    pub blkid_output: Option<String>,
    pub blkid_note: Option<String>,
    pub subvolume_output: Option<String>,
    pub subvolume_note: Option<String>,
    /// `None` when mounts are unavailable, so ESP state stays unknown.
    pub esp_mounted: Option<bool>,
    pub esp_files: Vec<UkiFile>,
    pub esp_note: Option<String>,
    pub sbverify_present: bool,
    pub sbverify_note: Option<String>,
    pub setup_mode_bytes: Option<Vec<u8>>,
}

fn dedup(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if !out.iter().any(|x| x == item) {
            out.push(item.clone());
        }
    }
    out
}

pub fn render_status(root: &Path, input: &StatusInput) -> String {
    let mut lines = vec![format!("os status (root: {})", root.display())];

    let cmdline = input.cmdline.as_deref().map(parse_cmdline);
    match (
        &input.cmdline,
        cmdline.as_ref().and_then(|c| c.subvol.as_deref()),
    ) {
        (_, Some(subvol)) => lines.push(format!(
            "root-slot: {subvol} (cmdline rootflags=subvol={subvol})"
        )),
        (Some(_), None) => lines.push("root-slot: unknown (no subvol= in cmdline)".to_string()),
        (None, _) => lines.push("root-slot: unknown (cmdline unavailable)".to_string()),
    }

    let mounts: Vec<Mount> = input
        .mounts
        .as_deref()
        .map(parse_mounts)
        .unwrap_or_default();
    let root_mount_source = mounts
        .iter()
        .find(|m| m.mountpoint == "/")
        .map(|m| m.source.clone());
    let blkid_entries: Vec<LabelEntry> = input
        .blkid_output
        .as_deref()
        .map(parse_blkid)
        .unwrap_or_default();

    match cmdline.as_ref().and_then(|c| c.root.as_deref()) {
        None if input.cmdline.is_none() => {
            lines.push("root: unknown (cmdline unavailable)".to_string())
        }
        None => lines.push("root: unknown (no root= in cmdline)".to_string()),
        Some(root_token) => {
            let wanted = root_token
                .strip_prefix("LABEL=")
                .map(|v| ("label", v))
                .or_else(|| {
                    root_token
                        .strip_prefix("PARTUUID=")
                        .map(|v| ("partuuid", v))
                })
                .or_else(|| root_token.strip_prefix("UUID=").map(|v| ("uuid", v)));
            let resolved = wanted.and_then(|(kind, value)| {
                blkid_entries.iter().find(|e| {
                    let field = match kind {
                        "label" => e.label.as_deref(),
                        "partuuid" => e.partuuid.as_deref(),
                        _ => e.uuid.as_deref(),
                    };
                    field == Some(value) && !e.device.is_empty()
                })
            });
            let line = match (resolved, &root_mount_source) {
                (Some(e), Some(src)) if &e.device == src => {
                    format!(
                        "root: {root_token} (resolved via blkid to {}, matches / mount)",
                        e.device
                    )
                }
                (Some(e), Some(src)) => {
                    format!("root: {root_token} (blkid resolves to {}, / mount source {src} - mismatch)", e.device)
                }
                (Some(e), None) => {
                    format!(
                        "root: {root_token} (blkid resolves to {}, no / mount in /proc/mounts)",
                        e.device
                    )
                }
                (None, Some(src)) => {
                    format!("root: {root_token} (/ mount source: {src}; resolution not probed beyond /proc/mounts)")
                }
                (None, None) => {
                    format!("root: {root_token} (resolution unknown; no / mount in /proc/mounts)")
                }
            };
            lines.push(line);
        }
    }

    let mount_labels: Vec<String> = mounts
        .iter()
        .filter_map(|m| m.source.strip_prefix("LABEL="))
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect();
    let blkid_labels = dedup(
        &blkid_entries
            .iter()
            .filter_map(|e| e.label.clone())
            .collect::<Vec<_>>(),
    );
    let labels_present = if !blkid_labels.is_empty() {
        blkid_labels.clone()
    } else {
        dedup(&mount_labels)
    };
    if input.blkid_output.is_some() && !blkid_labels.is_empty() {
        lines.push(format!("labels: {} (blkid)", blkid_labels.join(", ")));
    } else if !mount_labels.is_empty() && !labels_present.is_empty() {
        lines.push(format!(
            "labels: {} (/proc/mounts)",
            labels_present.join(", ")
        ));
    } else if input.blkid_output.is_some() {
        lines.push("labels: unavailable (blkid produced no labels)".to_string());
    } else {
        let note = input.blkid_note.as_deref().unwrap_or("no blkid");
        lines.push(format!("labels: unavailable ({note})"));
    }

    match input.esp_mounted {
        Some(true) => {
            lines.push("esp: mounted (/boot/efi)".to_string());
            if input.esp_files.is_empty() {
                match &input.esp_note {
                    Some(note) => lines.push(format!("  EFI/Linux: unavailable ({note})")),
                    None => lines.push("  EFI/Linux: no .efi files".to_string()),
                }
            } else {
                for f in &input.esp_files {
                    lines.push(format!("  {} {}", f.name, f.size));
                }
            }
        }
        Some(false) if !mounts.is_empty() => lines.push("esp: not mounted".to_string()),
        _ => lines.push("esp: unknown (no /proc/mounts)".to_string()),
    }

    if let Some(note) = &input.sbverify_note {
        lines.push(format!("secure-boot: unknown ({note})"));
    } else if input.sbverify_present {
        lines
            .push("secure-boot: unknown (sbverify present, no certificate configured)".to_string());
    } else {
        lines.push("secure-boot: unknown (no sbverify)".to_string());
    }

    match &input.setup_mode_bytes {
        Some(bytes) => match parse_setup_mode(bytes) {
            Some(0) => lines.push("setup-mode: 0 (off)".to_string()),
            Some(1) => lines.push("setup-mode: 1 (on)".to_string()),
            Some(v) => lines.push(format!("setup-mode: {v} (nonstandard)")),
            None => lines.push(format!(
                "setup-mode: unknown (malformed efivar, {} byte(s))",
                bytes.len()
            )),
        },
        None => lines.push("setup-mode: unknown (efivar not readable)".to_string()),
    }

    let subvolumes: Vec<String> = input
        .subvolume_output
        .as_deref()
        .map(parse_btrfs_subvolumes)
        .unwrap_or_default();
    if input.subvolume_output.is_some() {
        if subvolumes.is_empty() {
            lines.push("subvolumes: unavailable (btrfs produced no subvolumes)".to_string());
        } else {
            lines.push(format!("subvolumes: {}", subvolumes.join(", ")));
        }
    } else {
        let note = input.subvolume_note.as_deref().unwrap_or("no btrfs binary");
        lines.push(format!("subvolumes: unavailable ({note})"));
    }

    // Present evidence is mounted/btrfs-list subvols only; cmdline subvol=
    // alone (printed on the root-slot line) proves nothing is mounted.
    let mut observed = mount_subvols(&mounts);
    for path in &subvolumes {
        if !observed.iter().any(|x| x == path) {
            observed.push(path.clone());
        }
    }
    let enumeration_available =
        mounts.iter().any(|m| m.fstype == "btrfs") || !subvolumes.is_empty();
    let cmdline_label = cmdline
        .as_ref()
        .and_then(|c| c.root.as_deref())
        .and_then(|r| r.strip_prefix("LABEL="))
        .filter(|v| !v.is_empty());
    let has = |name: &str| observed.iter().any(|x| x == name);
    let labeled =
        |name: &str| labels_present.iter().any(|x| x == name) || cmdline_label == Some(name);
    let slot_a = if has(SLOT_A_SUBVOL) {
        format!("A present ({SLOT_A_SUBVOL})")
    } else if labeled(SLOT_A_LABEL) {
        format!("A present (label {SLOT_A_LABEL})")
    } else if enumeration_available {
        "A absent".to_string()
    } else {
        "A unknown (no slot data)".to_string()
    };
    let slot_b = if has(SLOT_B_SUBVOL) {
        format!("B present ({SLOT_B_SUBVOL})")
    } else if labeled(SLOT_B_LABEL) {
        format!("B present (label {SLOT_B_LABEL})")
    } else if enumeration_available {
        "B absent (not yet created)".to_string()
    } else {
        "B unknown (no subvolume enumeration)".to_string()
    };
    lines.push(format!("slots: {slot_a}, {slot_b}"));

    lines.join("\n")
}

pub fn status_string(root: &Path) -> String {
    let cmdline = std::fs::read_to_string(root.join("proc/cmdline")).ok();
    let mounts = std::fs::read_to_string(root.join("proc/mounts")).ok();
    let host_root = root == Path::new("/");

    let (blkid_output, blkid_note) = if !host_root {
        (None, Some("not probed for non-host --root".to_string()))
    } else if let Some(prog) = find_binary("blkid") {
        match run_text(&prog, &[]) {
            Some(out) => (Some(out), None),
            None => (None, Some("blkid failed".to_string())),
        }
    } else {
        (None, Some("no blkid".to_string()))
    };

    let (subvolume_output, subvolume_note) = if !host_root {
        (None, Some("not probed for non-host --root".to_string()))
    } else if let Some(prog) = find_binary("btrfs") {
        match run_text(&prog, &["subvolume", "list", "/"]) {
            Some(out) => (Some(out), None),
            None => (None, Some("btrfs subvolume list failed".to_string())),
        }
    } else {
        (None, Some("no btrfs binary".to_string()))
    };

    let parsed_mounts: Vec<Mount> = mounts.as_deref().map(parse_mounts).unwrap_or_default();
    let esp_mounted = if parsed_mounts.is_empty() {
        None
    } else {
        Some(parsed_mounts.iter().any(|m| m.mountpoint == "/boot/efi"))
    };
    let (esp_files, esp_note) = if esp_mounted == Some(true) {
        match list_uki_files(&root.join("boot/efi/EFI/Linux")) {
            Ok(files) => (files, None),
            Err(e) => (Vec::new(), Some(format!("EFI/Linux unreadable: {e}"))),
        }
    } else {
        (Vec::new(), None)
    };

    let (sbverify_present, sbverify_note) = if !host_root {
        (false, Some("not probed for non-host --root".to_string()))
    } else {
        (find_binary("sbverify").is_some(), None)
    };

    let input = StatusInput {
        cmdline,
        mounts,
        blkid_output,
        blkid_note,
        subvolume_output,
        subvolume_note,
        esp_mounted,
        esp_files,
        esp_note,
        sbverify_present,
        sbverify_note,
        setup_mode_bytes: std::fs::read(root.join("sys/firmware/efi/efivars").join(SETUP_MODE_VAR))
            .ok(),
    };
    render_status(root, &input)
}

pub const BUNDLE_MANIFEST_MAX: u64 = 1024 * 1024;
const BUNDLE_FILE_MAX: u64 = 4096;
pub const PLAN_READY: i32 = 0;
pub const PLAN_BLOCKED: i32 = 1;
pub const PLAN_USAGE: i32 = 2;
pub const PLAN_UPDATE_USAGE: &str =
    "usage: bulb os plan-update <bundle-dir> --key <pubkey-hex-file>\n\n\
    Read-only: verifies the bundle and prints a plan, writes nothing.\n\
    Bundle dir: manifest.json + manifest.json.sig (128-hex Ed25519 over\n\
    the exact manifest bytes) + the image file named in the manifest.\n\
    --key file: 64 hex chars, 32-byte Ed25519 pubkey (repo pubkey format).\n\
    --key is required; without it the plan refuses (exit 2).\n\
    Exit codes: 0 READY, 1 BLOCKED (reasons printed), 2 usage/io/parse.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BundleManifest {
    pub version: String,
    pub target_slot: String,
    pub image: String,
    pub image_blake3: String,
    pub image_size: u64,
    pub min_bulba_version: String,
}

/// Parse `manifest.json` bytes. Schema/JSON errors are `Err` (exit 2);
/// semantically wrong values are reported by `validate_manifest`.
pub fn parse_manifest(bytes: &[u8]) -> Result<BundleManifest> {
    serde_json::from_slice(bytes).context("parse bundle manifest.json")
}

fn validate_manifest(m: &BundleManifest) -> Vec<String> {
    let mut reasons = Vec::new();
    if m.version.trim().is_empty() || m.version.chars().any(|c| c.is_control()) {
        reasons.push("manifest: version must be non-empty without control characters".to_string());
    }
    if !matches!(m.target_slot.as_str(), "A" | "B") {
        reasons.push(format!(
            "target-slot: {:?} is invalid (want \"A\" or \"B\")",
            m.target_slot
        ));
    }
    if crate::util::safe_file_name(&m.image).is_err() {
        reasons.push(format!("image: {:?} is not a bare file name", m.image));
    } else if matches!(m.image.as_str(), "manifest.json" | "manifest.json.sig") {
        reasons.push(format!(
            "image: {:?} collides with bundle metadata",
            m.image
        ));
    }
    if !crate::pkg::valid_blake3(&m.image_blake3) {
        reasons.push("image: image_blake3 must be 64 hex chars".to_string());
    }
    if m.image_size == 0 {
        reasons.push("image: image_size must be > 0".to_string());
    }
    if m.min_bulba_version.trim().is_empty() {
        reasons.push("min-bulba-version: must be non-empty".to_string());
    }
    reasons
}

pub fn slot_subvol(slot: char) -> Option<&'static str> {
    match slot {
        'A' => Some(SLOT_A_SUBVOL),
        'B' => Some(SLOT_B_SUBVOL),
        _ => None,
    }
}

pub fn slot_label(slot: char) -> Option<&'static str> {
    match slot {
        'A' => Some(SLOT_A_LABEL),
        'B' => Some(SLOT_B_LABEL),
        _ => None,
    }
}

fn slot_letter(subvol: &str) -> Option<char> {
    match subvol {
        SLOT_A_SUBVOL => Some('A'),
        SLOT_B_SUBVOL => Some('B'),
        _ => None,
    }
}

/// Current slot from the kernel cmdline: `rootflags=subvol=` first,
/// then the `root=LABEL=` value. `None` when neither identifies a slot.
pub fn current_slot_from_cmdline(text: &str) -> Option<char> {
    let cmd = parse_cmdline(text);
    if let Some(slot) = cmd.subvol.as_deref().and_then(slot_letter) {
        return Some(slot);
    }
    match cmd.root.as_deref().and_then(|r| r.strip_prefix("LABEL=")) {
        Some(SLOT_A_LABEL) => Some('A'),
        Some(SLOT_B_LABEL) => Some('B'),
        _ => None,
    }
}

/// Current slot from the `/` mount's `subvol=` option in `/proc/mounts`.
pub fn current_slot_from_mounts(text: &str) -> Option<char> {
    parse_mounts(text)
        .iter()
        .find(|m| m.mountpoint == "/")
        .and_then(|m| m.options.iter().find_map(|o| o.strip_prefix("subvol=")))
        .and_then(|v| slot_letter(normalize_subvol(v)))
}

#[derive(Debug, Clone)]
pub struct PlanInput {
    pub current_slot: Option<char>,
    pub free_bytes: Option<u64>,
    pub bulb_version: String,
}

impl Default for PlanInput {
    fn default() -> Self {
        Self {
            current_slot: None,
            free_bytes: None,
            bulb_version: crate::VERSION.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanOutcome {
    pub text: String,
    pub blocked_reasons: Vec<String>,
    pub code: i32,
}

fn read_capped(path: &Path, max: u64, what: &str) -> Result<Vec<u8>> {
    let mut f =
        std::fs::File::open(path).with_context(|| format!("read {what} {}", path.display()))?;
    let mut bytes = Vec::new();
    f.by_ref()
        .take(max.saturating_add(1))
        .read_to_end(&mut bytes)
        .with_context(|| format!("read {what} {}", path.display()))?;
    if bytes.len() as u64 > max {
        bail!(
            "{what} {} exceeds the {max}-byte size limit",
            path.display()
        );
    }
    Ok(bytes)
}

// ponytail: minimal statvfs FFI (libc is not a dependency); glibc
// 64-bit Linux struct statvfs prefix. Upgrade: add libc if other
// platforms/32-bit targets matter.
#[cfg(unix)]
fn free_bytes_on(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_ulong};
    use std::os::unix::ffi::OsStrExt;
    #[repr(C)]
    struct Statvfs {
        f_bsize: c_ulong,
        f_frsize: c_ulong,
        f_blocks: c_ulong,
        f_bfree: c_ulong,
        f_bavail: c_ulong,
        f_files: c_ulong,
        f_ffree: c_ulong,
        f_fsid: c_ulong,
        f_flag: c_ulong,
        f_namemax: c_ulong,
        f_spare: [c_ulong; 6],
    }
    extern "C" {
        fn statvfs(path: *const c_char, buf: *mut Statvfs) -> c_int;
    }
    let cpath = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut st = Statvfs {
        f_bsize: 0,
        f_frsize: 0,
        f_blocks: 0,
        f_bfree: 0,
        f_bavail: 0,
        f_files: 0,
        f_ffree: 0,
        f_fsid: 0,
        f_flag: 0,
        f_namemax: 0,
        f_spare: [0; 6],
    };
    if unsafe { statvfs(cpath.as_ptr(), &mut st) } != 0 {
        return None;
    }
    (st.f_bavail as u64).checked_mul(st.f_frsize as u64)
}

#[cfg(not(unix))]
fn free_bytes_on(_path: &Path) -> Option<u64> {
    None
}

/// Fallback for images whose unpacked size cannot be measured: assume the
/// payload expands 4x (a zstd BulbaOS squashfs is ~2x). The plan prints how
/// the number was derived, so this is never a silent guess.
const IMAGE_SPACE_FACTOR: u64 = 4;

/// Sum an `unsquashfs -ll` listing. Each entry is rounded up to a 4 KiB
/// destination block: the listing is logical size, the unpacked slot also
/// pays block and inode overhead.
fn parse_unsquashfs_listing(text: &str) -> Option<u64> {
    let mut total: u64 = 0;
    let mut rows = 0usize;
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let Some(size) = fields.get(2) else { continue };
        let Ok(size) = size.trim_end_matches(',').parse::<u64>() else {
            continue;
        };
        total = total.saturating_add(size.div_ceil(4096) * 4096);
        rows += 1;
    }
    (rows > 0).then_some(total)
}

fn unsquashfs_unpacked_bytes(image: &Path) -> Option<u64> {
    let out = Command::new("unsquashfs")
        .arg("-ll")
        .arg(image)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_unsquashfs_listing(&String::from_utf8_lossy(&out.stdout))
}

fn tar_unpacked_bytes(image: &Path) -> Option<u64> {
    let file = std::fs::File::open(image).ok()?;
    let mut archive = tar::Archive::new(file);
    let mut total = 0u64;
    for entry in archive.entries().ok()? {
        let entry = entry.ok()?;
        total = total.saturating_add(entry.header().size().unwrap_or(0));
    }
    Some(total)
}

/// Size of the zstd payload after decompression. The wrapper's compressed
/// size says nothing about what gets unpacked, so it is always measured.
fn zstd_unpacked_bytes(image: &Path) -> Option<u64> {
    let file = std::fs::File::open(image).ok()?;
    let mut decoder = zstd::stream::read::Decoder::new(file).ok()?;
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        match decoder.read(&mut buf) {
            Ok(0) => return Some(total),
            Ok(n) => total = total.saturating_add(n as u64),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
}

/// Payload kind and whether a zstd wrapper sits in front of it.
fn image_kind_and_wrapper(image: &Path) -> (RootfsImageKind, bool) {
    let Ok(mut file) = std::fs::File::open(image) else {
        return (RootfsImageKind::Unknown, false);
    };
    let mut magic = [0u8; 4];
    if read_up_to(&mut file, &mut magic).ok() != Some(4) {
        return (RootfsImageKind::Unknown, false);
    }
    if magic == [0x28, 0xb5, 0x2f, 0xfd] {
        let reader = Cursor::new(magic.to_vec()).chain(file);
        let Ok(mut decoder) = zstd::stream::read::Decoder::new(reader) else {
            return (RootfsImageKind::Unknown, true);
        };
        let mut head = vec![0u8; 512];
        let n = read_up_to(&mut decoder, &mut head).unwrap_or(0);
        head.truncate(n);
        return (rootfs_image_kind(&head), true);
    }
    let mut head = magic.to_vec();
    let mut rest = vec![0u8; 508];
    let n = read_up_to(&mut file, &mut rest).unwrap_or(0);
    head.extend_from_slice(&rest[..n]);
    (rootfs_image_kind(&head), false)
}

/// Bytes the image is expected to occupy once unpacked into a slot, with a
/// short description of how the number was derived. Never fails: an
/// unmeasurable image falls back to [`IMAGE_SPACE_FACTOR`] x compressed.
fn image_required_space(image: &Path, compressed: u64) -> (u64, String) {
    let (kind, wrapped) = image_kind_and_wrapper(image);
    if wrapped {
        if let Some(unpacked) = zstd_unpacked_bytes(image) {
            return match kind {
                RootfsImageKind::Squashfs => (
                    unpacked.saturating_mul(IMAGE_SPACE_FACTOR),
                    format!("measured {unpacked} byte squashfs payload x{IMAGE_SPACE_FACTOR}"),
                ),
                _ => (unpacked, "measured zstd payload size".to_string()),
            };
        }
    } else {
        match kind {
            RootfsImageKind::Squashfs => {
                if let Some(bytes) = unsquashfs_unpacked_bytes(image) {
                    return (bytes, "squashfs entry sizes".to_string());
                }
            }
            RootfsImageKind::Tar => {
                if let Some(bytes) = tar_unpacked_bytes(image) {
                    return (bytes, "tar entry sizes".to_string());
                }
            }
            RootfsImageKind::Unknown => {}
        }
    }
    (
        compressed.saturating_mul(IMAGE_SPACE_FACTOR),
        format!("estimated x{IMAGE_SPACE_FACTOR} compressed size"),
    )
}

/// Verify `bundle` against `key_path` and render the plan. Reads only.
/// `Err` means exit 2 (usage/io/parse); `Ok` carries exit 0 or 1.
pub fn plan_update(bundle: &Path, key_path: &Path, input: &PlanInput) -> Result<PlanOutcome> {
    if !bundle.is_dir() {
        bail!("bundle is not a directory: {}", bundle.display());
    }
    let manifest_bytes = read_capped(
        &bundle.join("manifest.json"),
        BUNDLE_MANIFEST_MAX,
        "manifest.json",
    )?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let key_bytes = read_capped(key_path, BUNDLE_FILE_MAX, "key file")?;
    let key_text = String::from_utf8(key_bytes)
        .with_context(|| format!("key file {} is not text", key_path.display()))?;
    let pk = crate::repo::parse_key(key_text.trim())
        .with_context(|| format!("key file {}", key_path.display()))?;

    let mut reasons = validate_manifest(&manifest);

    let sig_path = bundle.join("manifest.json.sig");
    let sig_bytes = read_capped(&sig_path, BUNDLE_FILE_MAX, "manifest.json.sig")?;
    match String::from_utf8(sig_bytes) {
        Err(_) => reasons.push("signature: malformed (not text, want 128 hex chars)".to_string()),
        Ok(text) => match hex::decode(text.trim()) {
            Err(_) => {
                reasons.push("signature: malformed (not hex, want 128 hex chars)".to_string())
            }
            Ok(sig) if sig.len() != 64 => reasons.push(format!(
                "signature: malformed ({} bytes, want 64)",
                sig.len()
            )),
            Ok(sig) => {
                if crate::repo::verify_bytes(&pk, &manifest_bytes, &sig).is_err() {
                    reasons.push(
                        "signature: mismatch (manifest.json not signed by --key)".to_string(),
                    );
                }
            }
        },
    }

    let mut space_need: Option<(u64, String)> = None;
    if crate::util::safe_file_name(&manifest.image).is_ok()
        && !matches!(
            manifest.image.as_str(),
            "manifest.json" | "manifest.json.sig"
        )
    {
        let image_path = bundle.join(&manifest.image);
        match crate::util::sha256_file(&image_path) {
            Err(e) => reasons.push(format!("image: unreadable {}: {e:#}", image_path.display())),
            Ok((hash, size)) => {
                let mut verified = true;
                if size != manifest.image_size {
                    verified = false;
                    reasons.push(format!(
                        "image: size mismatch (manifest {} bytes, actual {size} bytes)",
                        manifest.image_size
                    ));
                }
                if crate::pkg::valid_blake3(&manifest.image_blake3)
                    && !hash.eq_ignore_ascii_case(&manifest.image_blake3)
                {
                    verified = false;
                    reasons.push(format!(
                        "image: BLAKE3 mismatch (manifest {}, actual {hash})",
                        manifest.image_blake3
                    ));
                }
                if verified {
                    // Only measure an image that matched the signed
                    // manifest: a corrupt file must not drive decompression.
                    space_need = Some(image_required_space(&image_path, size));
                }
            }
        }
    }
    let (required_space, space_how) = space_need.unwrap_or_else(|| {
        (
            manifest.image_size.saturating_mul(IMAGE_SPACE_FACTOR),
            format!("estimated x{IMAGE_SPACE_FACTOR} compressed size"),
        )
    });

    let target = match manifest.target_slot.as_str() {
        "A" => Some('A'),
        "B" => Some('B'),
        _ => None,
    };
    match (target, input.current_slot) {
        (Some(t), Some(c)) if t == c => reasons.push(format!(
            "target-slot: {t} is the current slot (must update the inactive slot)"
        )),
        (Some(_), None) => {
            reasons.push("current-slot: unknown (cannot prove target is inactive)".to_string())
        }
        _ => {}
    }

    match input.free_bytes {
        None => reasons.push("free-space: unknown (statvfs failed on root filesystem)".to_string()),
        Some(free) => {
            if required_space > 0 && free < required_space {
                reasons.push(format!(
                    "free-space: {free} bytes available, image needs {required_space} bytes to unpack ({space_how})"
                ));
            }
        }
    }

    if !manifest.min_bulba_version.trim().is_empty()
        && crate::vercmp::vercmp(&input.bulb_version, &manifest.min_bulba_version)
            == std::cmp::Ordering::Less
    {
        reasons.push(format!(
            "min-bulba-version: bundle needs bulb >= {}, current {}",
            manifest.min_bulba_version, input.bulb_version
        ));
    }

    let ready = reasons.is_empty();
    let target_desc = match target {
        Some(slot) => format!(
            "{} (subvol {}, label {})",
            manifest.target_slot,
            slot_subvol(slot).unwrap_or("?"),
            slot_label(slot).unwrap_or("?")
        ),
        None => manifest.target_slot.clone(),
    };
    let current_desc = input
        .current_slot
        .map(|c| c.to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let free_desc = match input.free_bytes {
        Some(n) => format!("{n} bytes (unpack needs {required_space} bytes: {space_how})"),
        None => "unknown".to_string(),
    };
    let mut lines = vec![
        format!("os plan-update (bundle: {})", bundle.display()),
        format!(
            "bundle: version={} target-slot={} image={} image-size={} image-blake3={}",
            manifest.version, target_desc, manifest.image, manifest.image_size, manifest.image_blake3
        ),
        format!("current-slot: {current_desc}"),
        format!("free-space: {free_desc}"),
        format!(
            "bulb: current={} min-required={}",
            input.bulb_version, manifest.min_bulba_version
        ),
        "plan:".to_string(),
        "  1. verify manifest.json signature (Ed25519, --key)".to_string(),
        "  2. verify image BLAKE3 and size against manifest".to_string(),
        "  3. check target slot is the inactive slot".to_string(),
        "  4. check free space on root filesystem >= unpacked image size".to_string(),
        "  5. check bulb version >= min_bulba_version".to_string(),
        "  6. apply (write inactive slot, boot switch, health check, rollback): NOT performed (read-only plan)".to_string(),
    ];
    if ready {
        lines.push("verdict: READY".to_string());
    } else {
        lines.push("verdict: BLOCKED".to_string());
        for reason in &reasons {
            lines.push(format!("  - {reason}"));
        }
    }
    Ok(PlanOutcome {
        text: lines.join("\n"),
        code: if ready { PLAN_READY } else { PLAN_BLOCKED },
        blocked_reasons: reasons,
    })
}

/// `plan_update` with inputs gathered from `root` (`proc/cmdline`,
/// `proc/mounts`, free space via statvfs, running bulb version).
pub fn plan_update_for_root(root: &Path, bundle: &Path, key_path: &Path) -> Result<PlanOutcome> {
    let current_slot = current_slot_of(root);
    let input = PlanInput {
        current_slot,
        free_bytes: free_bytes_on(root),
        bulb_version: crate::VERSION.to_string(),
    };
    plan_update(bundle, key_path, &input)
}

/// A plan blocked only by free space can be retried after pruning old
/// snapshots; every other blocked reason is final.
fn space_blocked_only(plan: &PlanOutcome) -> bool {
    plan.code != PLAN_READY
        && !plan.blocked_reasons.is_empty()
        && plan
            .blocked_reasons
            .iter()
            .all(|r| r.starts_with("free-space:"))
}

// ---------------------------------------------------------------------------
// A/B apply foundation: slot entries, rotation plans, update/confirm/rollback.
// ---------------------------------------------------------------------------

pub const SLOT_TRIES: u32 = 3;
pub const ENTRY_A: &str = "bulba";
pub const ENTRY_B: &str = "bulba-b";
pub const UKI_A_PATH: &str = "/EFI/Linux/bulbaos.efi";
pub const UKI_B_PATH: &str = "/EFI/Linux/bulbaos-b.efi";
pub const SNAPSHOTS_SUBVOL: &str = "@snapshots";
pub const PREV_SNAPSHOT_PREFIX: &str = "prev-";
pub const FAILED_SNAPSHOT_PREFIX: &str = "failed-";
pub const REVERTED_SNAPSHOT_PREFIX: &str = "reverted-";
/// Snapshots of each family kept by the pruning policy. The journaled
/// current marker is kept on top of these.
pub const KEEP_SNAPSHOTS: usize = 2;

pub fn other_slot(slot: char) -> Option<char> {
    match slot {
        'A' => Some('B'),
        'B' => Some('A'),
        _ => None,
    }
}

pub fn entry_id(slot: char) -> Option<&'static str> {
    match slot {
        'A' => Some(ENTRY_A),
        'B' => Some(ENTRY_B),
        _ => None,
    }
}

pub fn uki_for_slot(slot: char) -> Option<&'static str> {
    match slot {
        'A' => Some(UKI_A_PATH),
        'B' => Some(UKI_B_PATH),
        _ => None,
    }
}

/// systemd-boot `default` glob for a slot. `bulba*.conf` also matches the
/// recovery entry, which sorts last because '+' < '-', so a bad counted
/// entry falls through to recovery only after every numbered entry.
pub fn default_glob(slot: char) -> Option<&'static str> {
    match slot {
        'A' => Some("bulba*.conf"),
        'B' => Some("bulba-b*.conf"),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryState {
    Good,
    Counted { tries_left: u32, tries_done: u32 },
}

impl EntryState {
    pub fn is_bad(&self) -> bool {
        matches!(self, Self::Counted { tries_left: 0, .. })
    }
}

/// Split a systemd-boot entry file name into its stable id and boot counter:
/// `bulba+3.conf` -> ("bulba", 3 tries left), `bulba+2-1.conf` -> 2 left, 1
/// done, `bulba.conf` -> good.
pub fn parse_entry_name(file_name: &str) -> Option<(String, EntryState)> {
    let stem = file_name.strip_suffix(".conf")?;
    let (id, counter) = match stem.split_once('+') {
        Some((id, counter)) => (id, Some(counter)),
        None => (stem, None),
    };
    if id.is_empty() {
        return None;
    }
    match counter {
        None => Some((id.to_string(), EntryState::Good)),
        Some(counter) => {
            let (left, done) = counter.split_once('-').unwrap_or((counter, "0"));
            if left.is_empty() || !left.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            if !done.is_empty() && !done.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some((
                id.to_string(),
                EntryState::Counted {
                    tries_left: left.parse().ok()?,
                    tries_done: done.parse().ok()?,
                },
            ))
        }
    }
}

/// Any entry for this id whose boot counter ran out (systemd-boot marks it
/// `bad` and sorts it last). Used by the boot-time fallback service.
pub fn has_bad_entry(entries: &[String]) -> bool {
    entries.iter().any(|name| {
        matches!(
            parse_entry_name(name),
            Some((_, EntryState::Counted { tries_left: 0, .. }))
        )
    })
}

pub fn counted_entry_name(id: &str, state: &EntryState) -> String {
    match state {
        EntryState::Good => format!("{id}.conf"),
        EntryState::Counted {
            tries_left,
            tries_done: 0,
        } => format!("{id}+{tries_left}.conf"),
        EntryState::Counted {
            tries_left,
            tries_done,
        } => {
            format!("{id}+{tries_left}-{tries_done}.conf")
        }
    }
}

pub fn boot_entry_text(slot: char) -> String {
    match uki_for_slot(slot) {
        Some(uki) => format!("title BulbaOS (slot {slot})\nlinux {uki}\n"),
        None => format!("title BulbaOS (slot {slot})\n"),
    }
}

pub fn loader_conf_text(slot: char) -> Option<String> {
    let glob = default_glob(slot)?;
    Some(format!("default {glob}\ntimeout 0\neditor no\n"))
}

pub fn write_boot_entry(esp: &Path, name: &str, text: &str) -> Result<()> {
    crate::util::safe_file_name(name)?;
    crate::util::atomic_write(&esp.join("loader/entries").join(name), text.as_bytes())
}

pub fn write_loader_conf(esp: &Path, slot: char) -> Result<()> {
    let text = loader_conf_text(slot)
        .ok_or_else(|| anyhow::anyhow!("invalid slot {slot:?} for loader.conf"))?;
    crate::util::atomic_write(&esp.join("loader/loader.conf"), text.as_bytes())
}

/// Existing entry file names (all counter states) whose stable id is `id`.
pub fn boot_entries(esp: &Path, id: &str) -> Result<Vec<String>> {
    let dir = esp.join("loader/entries");
    let mut found = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(found),
        Err(e) => bail!("read {}: {e}", dir.display()),
    };
    for entry in entries {
        let entry = entry.with_context(|| format!("read {}", dir.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some((file_id, _)) = parse_entry_name(&name) {
            if file_id == id {
                found.push(name);
            }
        }
    }
    found.sort();
    Ok(found)
}

pub fn remove_boot_entries(esp: &Path, id: &str) -> Result<Vec<String>> {
    let names = boot_entries(esp, id)?;
    for name in &names {
        std::fs::remove_file(esp.join("loader/entries").join(name))
            .with_context(|| format!("remove boot entry {name}"))?;
    }
    Ok(names)
}

/// One step of a slot rotation plan. Plans are pure data so the dry-run
/// output, the tests, and the executor agree on the order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotOp {
    RenameSubvol { from: String, to: String },
    RemoveEntries { id: String },
    WriteEntry { name: String, text: String },
    SetDefault { slot: char },
}

impl SlotOp {
    pub fn describe(&self) -> String {
        match self {
            Self::RenameSubvol { from, to } => format!("rename subvolume {from} -> {to}"),
            Self::RemoveEntries { id } => format!("remove loader entries for {id}"),
            Self::WriteEntry { name, .. } => format!("write loader/entries/{name}"),
            Self::SetDefault { slot } => format!(
                "set loader.conf default {}",
                default_glob(*slot).unwrap_or("?")
            ),
        }
    }
}

/// Rotation after booting the candidate slot B: keep the old root as a
/// snapshot (`prev`), promote B to `@root`, drop the B entry and default
/// back to A.
pub fn confirm_plan(prev: &str) -> Vec<SlotOp> {
    vec![
        SlotOp::RenameSubvol {
            from: SLOT_A_SUBVOL.to_string(),
            to: prev.to_string(),
        },
        SlotOp::RenameSubvol {
            from: SLOT_B_SUBVOL.to_string(),
            to: SLOT_A_SUBVOL.to_string(),
        },
        SlotOp::RemoveEntries {
            id: ENTRY_B.to_string(),
        },
        SlotOp::WriteEntry {
            name: format!("{ENTRY_A}.conf"),
            text: boot_entry_text('A'),
        },
        SlotOp::SetDefault { slot: 'A' },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RollbackSource {
    PendingNext,
    PreviousSnapshot(String),
}

/// What `bulb os rollback` can restore, from the journal and the subvolumes.
/// `Err` is the refusal text: the journal points at a snapshot that is gone.
fn rollback_source(
    state: &AbState,
    has_next: bool,
    prev_exists: bool,
) -> std::result::Result<Option<RollbackSource>, String> {
    match state {
        AbState::Confirmed { prev } => {
            if prev_exists {
                Ok(Some(RollbackSource::PreviousSnapshot(prev.clone())))
            } else {
                Err(format!(
                    "confirmed snapshot {prev} is missing; cannot restore the previous slot"
                ))
            }
        }
        _ if has_next => Ok(Some(RollbackSource::PendingNext)),
        _ => Ok(None),
    }
}

/// What `rollback --plan` reasons about: [`reconcile_rotation`]'s decision
/// without its renames, with the renames' effect on the subvolume listing
/// applied, so the dry run reports the plan apply would take.
fn rollback_view(state: &AbState, subvols: &[String]) -> Result<(AbState, Vec<String>)> {
    let recovery = reconcile_decision(state, subvols);
    if recovery.broken {
        bail!("{}", broken_rotation_message(state));
    }
    let mut after = subvols.to_vec();
    if recovery.promote_next {
        after.retain(|s| s != SLOT_B_SUBVOL);
        // Only promoted when @root is gone, so this cannot duplicate it.
        after.push(SLOT_A_SUBVOL.to_string());
    }
    if recovery.promote_prev {
        if let Some(prev) = journaled_prev(state) {
            after.retain(|s| s != prev);
            // Only promoted when @root is gone, so this cannot duplicate it.
            after.push(SLOT_A_SUBVOL.to_string());
        }
    }
    Ok((recovery.state, after))
}

pub fn rollback_plan(source: &RollbackSource, ts: u64) -> Vec<SlotOp> {
    let mut plan = Vec::new();
    match source {
        RollbackSource::PendingNext => plan.push(SlotOp::RenameSubvol {
            from: SLOT_B_SUBVOL.to_string(),
            to: format!("{SNAPSHOTS_SUBVOL}/{FAILED_SNAPSHOT_PREFIX}{ts}"),
        }),
        RollbackSource::PreviousSnapshot(path) => {
            plan.push(SlotOp::RenameSubvol {
                from: SLOT_A_SUBVOL.to_string(),
                to: format!("{SNAPSHOTS_SUBVOL}/{REVERTED_SNAPSHOT_PREFIX}{ts}"),
            });
            plan.push(SlotOp::RenameSubvol {
                from: path.clone(),
                to: SLOT_A_SUBVOL.to_string(),
            });
        }
    }
    plan.push(SlotOp::RemoveEntries {
        id: ENTRY_B.to_string(),
    });
    plan.push(SlotOp::WriteEntry {
        name: format!("{ENTRY_A}.conf"),
        text: boot_entry_text('A'),
    });
    plan.push(SlotOp::SetDefault { slot: 'A' });
    plan
}

/// Family of a snapshot subvolume path (`@snapshots/prev-123` -> `prev-`),
/// only for direct children we created.
fn snapshot_family(path: &str) -> Option<&'static str> {
    let rest = path.strip_prefix(&format!("{SNAPSHOTS_SUBVOL}/"))?;
    if rest.is_empty() || rest.contains('/') {
        return None;
    }
    [
        PREV_SNAPSHOT_PREFIX,
        REVERTED_SNAPSHOT_PREFIX,
        FAILED_SNAPSHOT_PREFIX,
    ]
    .into_iter()
    .find(|prefix| rest.starts_with(prefix))
}

/// Old snapshots to delete: keep the newest [`KEEP_SNAPSHOTS`] of every
/// `prev-`/`reverted-`/`failed-` family plus `current`, the snapshot the
/// journal may still restore. Names end in a timestamp, so lexical order is
/// age order.
fn snapshots_to_prune(snapshots: &[String], current: Option<&str>) -> Vec<String> {
    let mut doomed = Vec::new();
    for family in [
        PREV_SNAPSHOT_PREFIX,
        REVERTED_SNAPSHOT_PREFIX,
        FAILED_SNAPSHOT_PREFIX,
    ] {
        let mut members: Vec<&String> = snapshots
            .iter()
            .filter(|s| snapshot_family(s) == Some(family))
            .collect();
        members.sort_by(|a, b| b.cmp(a)); // newest first
        for (rank, path) in members.iter().enumerate() {
            if rank >= KEEP_SNAPSHOTS && Some(path.as_str()) != current {
                doomed.push((*path).clone());
            }
        }
    }
    doomed.sort();
    doomed
}

/// Prune old snapshots from the btrfs top level. Failures are logged, never
/// fatal: the slot update itself already succeeded.
fn prune_snapshots(top: &AbTop, current: Option<&str>, lines: &mut Vec<String>) -> Result<()> {
    if !top.exists(SNAPSHOTS_SUBVOL)? {
        return Ok(());
    }
    let subvols = top.subvols()?;
    for path in snapshots_to_prune(&subvols, current) {
        match top.delete(&path) {
            Ok(()) => lines.push(format!("pruned old snapshot {path}")),
            Err(e) => lines.push(format!("could not prune {path}: {e:#}")),
        }
    }
    Ok(())
}

/// Rotation journal kept as a regular file at the btrfs top level (outside
/// every subvolume, so it survives the swaps). `Rotating` is written before
/// the two renames so a power cut can be finished on the next run instead of
/// guessing whether `@root` or `@root-next` is the good one.
pub const AB_STATE_FILE: &str = ".bulb-ab-state";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbState {
    Idle,
    Pending,
    Rotating {
        prev: String,
    },
    Confirmed {
        prev: String,
    },
    Restoring {
        prev: String,
    },
    /// Journal text that is neither a known state nor a valid snapshot path.
    /// Reported (with the raw line) instead of being guessed as `Idle`.
    Broken {
        line: String,
    },
}

fn valid_snapshot_path(path: &str) -> bool {
    path.starts_with(&format!("{SNAPSHOTS_SUBVOL}/"))
        && !path.contains("..")
        && !path.contains("//")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '/' | '-' | '_' | '.'))
}

pub fn parse_ab_state(text: &str) -> AbState {
    let line = text.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        return AbState::Idle;
    }
    if line == "idle" {
        return AbState::Idle;
    }
    if line == "pending" {
        return AbState::Pending;
    }
    if let Some(prev) = line.strip_prefix("rotating ") {
        let prev = prev.trim();
        if valid_snapshot_path(prev) {
            return AbState::Rotating {
                prev: prev.to_string(),
            };
        }
    }
    if let Some(prev) = line.strip_prefix("confirmed ") {
        let prev = prev.trim();
        if valid_snapshot_path(prev) {
            return AbState::Confirmed {
                prev: prev.to_string(),
            };
        }
    }
    if let Some(prev) = line.strip_prefix("restoring ") {
        let prev = prev.trim();
        if valid_snapshot_path(prev) {
            return AbState::Restoring {
                prev: prev.to_string(),
            };
        }
    }
    AbState::Broken {
        line: line.to_string(),
    }
}

pub fn render_ab_state(state: &AbState) -> String {
    match state {
        AbState::Idle => "idle\n".to_string(),
        AbState::Pending => "pending\n".to_string(),
        AbState::Rotating { prev } => format!("rotating {prev}\n"),
        AbState::Confirmed { prev } => format!("confirmed {prev}\n"),
        AbState::Restoring { prev } => format!("restoring {prev}\n"),
        AbState::Broken { line } => format!("{line}\n"),
    }
}

/// The `prev` snapshot a journal state may still restore.
fn journaled_prev(state: &AbState) -> Option<&str> {
    match state {
        AbState::Rotating { prev } | AbState::Confirmed { prev } | AbState::Restoring { prev } => {
            Some(prev)
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbRecovery {
    pub state: AbState,
    pub promote_next: bool,
    pub promote_prev: bool,
    pub broken: bool,
}

/// Finish or unwind an interrupted rotation from the journal and the actual
/// subvolumes. Pure so the power-cut cases are unit-tested:
/// - Rotating + `@root` gone + `@root-next` there: promote the candidate and
///   record it as confirmed (the old root is already in the snapshot).
/// - Rotating + both there: nothing was renamed, go back to Pending.
/// - Rotating + `@root` there + `@root-next` gone: the renames finished, only
///   the journal write was lost; record confirmed.
pub fn recover_ab_state(
    state: &AbState,
    root_exists: bool,
    next_exists: bool,
    prev_exists: bool,
) -> AbRecovery {
    let mut out = AbRecovery {
        state: state.clone(),
        promote_next: false,
        promote_prev: false,
        broken: false,
    };
    match state {
        AbState::Rotating { prev } => {
            if !root_exists && next_exists {
                out.promote_next = true;
                out.state = AbState::Confirmed { prev: prev.clone() };
            } else if root_exists && !next_exists {
                out.state = AbState::Confirmed { prev: prev.clone() };
            } else if root_exists && next_exists {
                out.state = AbState::Pending;
            } else {
                out.broken = true;
            }
        }
        AbState::Pending => {
            if !root_exists && next_exists {
                out.promote_next = true;
            } else if root_exists && !next_exists {
                out.state = AbState::Idle;
            } else if !root_exists && !next_exists {
                out.broken = true;
            }
        }
        AbState::Confirmed { .. } => {
            if !root_exists && next_exists {
                out.promote_next = true;
            } else if !root_exists && !next_exists {
                out.broken = true;
            }
        }
        AbState::Restoring { prev } => {
            if root_exists && !prev_exists {
                out.state = AbState::Idle;
            } else if !root_exists && prev_exists {
                out.promote_prev = true;
                out.state = AbState::Idle;
            } else if !root_exists && !prev_exists {
                out.broken = true;
            } else if root_exists && prev_exists {
                // Power cut between the journal write and the first rename:
                // @root is still the old slot and the journaled snapshot is
                // intact. Back to Confirmed so a rollback retry finishes the
                // restore instead of dead-ending on "nothing to roll back".
                out.state = AbState::Confirmed { prev: prev.clone() };
            }
        }
        AbState::Broken { .. } => {
            // Never guess a root from a journal we cannot read.
            out.broken = true;
        }
        AbState::Idle => {
            if !root_exists && next_exists {
                out.promote_next = true;
            } else if !root_exists && !next_exists {
                out.broken = true;
            }
        }
    }
    out
}

/// The btrfs device backing `/` and the subvolume it was mounted from.
pub fn root_btrfs_mount(text: &str) -> Option<(String, String)> {
    parse_mounts(text)
        .into_iter()
        .find(|m| m.mountpoint == "/" && m.fstype == "btrfs")
        .and_then(|m| {
            if !m.source.starts_with("/dev/") {
                return None;
            }
            let subvol = m
                .options
                .iter()
                .find_map(|o| o.strip_prefix("subvol="))
                .map(normalize_subvol)
                .unwrap_or("")
                .to_string();
            Some((m.source, subvol))
        })
}

pub fn mountpoint_of(text: &str, wanted: &str) -> Option<String> {
    parse_mounts(text)
        .into_iter()
        .find(|m| m.mountpoint == wanted)
        .map(|m| m.mountpoint)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootfsImageKind {
    Squashfs,
    Tar,
    Unknown,
}

impl RootfsImageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Squashfs => "squashfs",
            Self::Tar => "tar",
            Self::Unknown => "unknown",
        }
    }
}

/// Payload sniffing on the first bytes after any zstd wrapper.
pub fn rootfs_image_kind(head: &[u8]) -> RootfsImageKind {
    if head.starts_with(b"hsqs") {
        RootfsImageKind::Squashfs
    } else if head.get(257..262) == Some(&b"ustar"[..]) {
        RootfsImageKind::Tar
    } else {
        RootfsImageKind::Unknown
    }
}

/// Drop `subvol=` from the `/` fstab line. Slot B boots with
/// `rootflags=subvol=@root-next`; an fstab `subvol=@root` on `/` would fight
/// that mount on the systemd remount. `/home` and `/var` keep their subvol.
pub fn strip_root_subvol(fstab: &str) -> (String, bool) {
    let mut out = String::new();
    let mut changed = false;
    for line in fstab.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let fields: Vec<&str> = trimmed.split_whitespace().collect();
        if fields.len() >= 4 && fields[1] == "/" {
            let options: Vec<&str> = fields[3]
                .split(',')
                .filter(|o| !o.starts_with("subvol="))
                .collect();
            if options.len() != fields[3].split(',').count() {
                changed = true;
                out.push_str(&format!(
                    "{} {} {} {} {} {}\n",
                    fields[0],
                    fields[1],
                    fields[2],
                    options.join(","),
                    fields.get(4).copied().unwrap_or("0"),
                    fields.get(5).copied().unwrap_or("0")
                ));
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    (out, changed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionOutcome {
    pub text: String,
    pub code: i32,
}

fn refused(lines: &[String], reason: &str) -> ActionOutcome {
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!("refused: {reason}"));
    ActionOutcome {
        text,
        code: PLAN_BLOCKED,
    }
}

fn run_base() -> PathBuf {
    if Path::new("/run").is_dir() {
        PathBuf::from("/run")
    } else {
        std::env::temp_dir()
    }
}

fn scratch_base() -> PathBuf {
    if Path::new("/var/tmp").is_dir() {
        PathBuf::from("/var/tmp")
    } else {
        std::env::temp_dir()
    }
}

fn now_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn require_live_root(root: &Path) -> Result<()> {
    if root != Path::new("/") {
        bail!(
            "this command changes slots on the running system; --root {} is refused (use status/plan-update for fixtures)",
            root.display()
        );
    }
    Ok(())
}

fn current_slot_of(root: &Path) -> Option<char> {
    std::fs::read_to_string(root.join("proc/cmdline"))
        .ok()
        .as_deref()
        .and_then(current_slot_from_cmdline)
        .or_else(|| {
            std::fs::read_to_string(root.join("proc/mounts"))
                .ok()
                .as_deref()
                .and_then(current_slot_from_mounts)
        })
}

fn esp_path(root: &Path) -> Result<PathBuf> {
    let mounts = std::fs::read_to_string(root.join("proc/mounts"))
        .with_context(|| format!("read {}/proc/mounts", root.display()))?;
    let mountpoint = mountpoint_of(&mounts, "/boot/efi")
        .ok_or_else(|| anyhow::anyhow!("ESP is not mounted at /boot/efi"))?;
    Ok(root.join(mountpoint.trim_start_matches('/')))
}

fn run_checked(prog: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(prog)
        .args(args)
        .status()
        .with_context(|| format!("run {prog} {}", args.join(" ")))?;
    if !status.success() {
        bail!("{prog} {} failed with {status}", args.join(" "));
    }
    Ok(())
}

fn run_checked_text(prog: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(prog)
        .args(args)
        .output()
        .with_context(|| format!("run {prog} {}", args.join(" ")))?;
    if !output.status.success() {
        bail!(
            "{prog} {} failed ({}): {}",
            args.join(" "),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Exclusive advisory lock for slot mutations. The journal itself is
/// replaced by rename, so the lock lives in a sibling file that is never
/// rewritten; closing it (drop) releases the flock.
#[derive(Debug)]
struct AbLock {
    _file: std::fs::File,
}

impl AbLock {
    fn acquire(dir: &Path) -> Result<Self> {
        let path = dir.join(format!("{AB_STATE_FILE}.lock"));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("open lock file {}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::raw::c_int;
            use std::os::unix::io::AsRawFd;
            extern "C" {
                fn flock(fd: c_int, operation: c_int) -> c_int;
            }
            const LOCK_EX: c_int = 2;
            const LOCK_NB: c_int = 4;
            if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } != 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() == std::io::ErrorKind::WouldBlock {
                    bail!(
                        "another bulb os operation is running (lock {}); wait for it to finish",
                        path.display()
                    );
                }
                return Err(anyhow::Error::new(e))
                    .with_context(|| format!("lock {}", path.display()));
            }
        }
        Ok(Self { _file: file })
    }
}

/// The btrfs top level (subvolid=5) mounted at a private directory. Drop
/// unmounts recursively, so every error path releases the mount.
struct AbTop {
    dir: tempfile::TempDir,
    device: String,
}

impl AbTop {
    fn open(root: &Path) -> Result<Self> {
        let mounts = std::fs::read_to_string(root.join("proc/mounts"))
            .with_context(|| format!("read {}/proc/mounts", root.display()))?;
        let (device, _subvol) = root_btrfs_mount(&mounts).ok_or_else(|| {
            anyhow::anyhow!(
                "root filesystem is not a btrfs device mount; cannot manage A/B subvolumes"
            )
        })?;
        let dir = tempfile::Builder::new()
            .prefix("bulb-ab-")
            .tempdir_in(run_base())
            .context("temp mountpoint under /run")?;
        let path = dir
            .path()
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("mountpoint is not UTF-8: {}", dir.path().display()))?;
        run_checked("mount", &["-o", "subvolid=5", &device, path])?;
        Ok(Self { dir, device })
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Take the slot-state lock. Held until the returned guard drops.
    fn lock(&self) -> Result<AbLock> {
        AbLock::acquire(self.dir.path())
    }

    fn subvols(&self) -> Result<Vec<String>> {
        let path = self
            .dir
            .path()
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("mountpoint is not UTF-8"))?;
        let out = run_checked_text("btrfs", &["subvolume", "list", path])?;
        Ok(parse_btrfs_subvolumes(&out))
    }

    fn exists(&self, name: &str) -> Result<bool> {
        Ok(self.subvols()?.iter().any(|s| s == name))
    }

    fn create(&self, name: &str) -> Result<()> {
        let path = self.path(name);
        let path = path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("subvolume path is not UTF-8"))?;
        run_checked("btrfs", &["subvolume", "create", path])
    }

    fn delete(&self, name: &str) -> Result<()> {
        let path = self.path(name);
        let path = path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("subvolume path is not UTF-8"))?;
        run_checked("btrfs", &["subvolume", "delete", path])
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        let from = self.path(from);
        let to = self.path(to);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        std::fs::rename(&from, &to)
            .with_context(|| format!("rename {} -> {}", from.display(), to.display()))
    }

    fn read_state(&self) -> Result<AbState> {
        let path = self.path(AB_STATE_FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(parse_ab_state(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AbState::Idle),
            Err(e) => {
                Err(anyhow::Error::new(e)).with_context(|| format!("read {}", path.display()))
            }
        }
    }

    fn write_state(&self, state: &AbState) -> Result<()> {
        crate::util::atomic_write(&self.path(AB_STATE_FILE), render_ab_state(state).as_bytes())?;
        crate::util::sync_dir(self.dir.path())
    }
}

impl Drop for AbTop {
    fn drop(&mut self) {
        let _ = Command::new("umount")
            .arg("-R")
            .arg(self.dir.path())
            .status();
    }
}

struct SubvolMount {
    path: PathBuf,
}

impl SubvolMount {
    fn mount(device: &str, subvol: &str, path: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&path)
            .with_context(|| format!("create mountpoint {}", path.display()))?;
        let path_str = path
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("mountpoint is not UTF-8: {}", path.display()))?;
        run_checked(
            "mount",
            &["-o", &format!("subvol={subvol}"), device, path_str],
        )?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SubvolMount {
    fn drop(&mut self) {
        let _ = Command::new("umount").arg("-R").arg(&self.path).status();
    }
}

/// Read-only half of [`reconcile_rotation`]: what the next run would decide
/// from the journal and the subvolumes, without renaming or writing anything.
fn reconcile_decision(state: &AbState, subvols: &[String]) -> AbRecovery {
    let root = subvols.iter().any(|s| s == SLOT_A_SUBVOL);
    let next = subvols.iter().any(|s| s == SLOT_B_SUBVOL);
    let prev = journaled_prev(state).is_some_and(|p| subvols.iter().any(|s| s == p));
    recover_ab_state(state, root, next, prev)
}

fn broken_rotation_message(state: &AbState) -> String {
    let journal = match state {
        AbState::Broken { line } => format!("corrupt journal line {line:?}"),
        other => format!("journal {other:?}"),
    };
    format!(
        "the A/B journal and subvolumes disagree with no usable root; manual recovery required ({journal})"
    )
}

fn reconcile_rotation(top: &AbTop) -> Result<(AbState, Option<String>)> {
    let before = top.read_state()?;
    let subvols = top.subvols()?;
    let recovery = reconcile_decision(&before, &subvols);
    if recovery.broken {
        bail!("{}", broken_rotation_message(&before));
    }
    let mut note = None;
    if recovery.promote_next {
        top.rename(SLOT_B_SUBVOL, SLOT_A_SUBVOL)?;
        note = Some(format!(
            "recovered interrupted rotation: promoted {SLOT_B_SUBVOL} to {SLOT_A_SUBVOL}"
        ));
    }
    if recovery.promote_prev {
        if let Some(prev) = journaled_prev(&before) {
            top.rename(prev, SLOT_A_SUBVOL)?;
            note = Some(format!(
                "recovered interrupted rollback: restored {prev} to {SLOT_A_SUBVOL}"
            ));
        }
    }
    if recovery.state != before {
        top.write_state(&recovery.state)?;
    }
    Ok((recovery.state, note))
}

fn read_up_to(reader: &mut dyn std::io::Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

/// Unpack a bundle image into `dest`: optional zstd wrapper, then squashfs
/// (unsquashfs) or tar (the `tar` crate). Anything else is refused before
/// touching `dest`.
fn unpack_rootfs(image: &Path, dest: &Path) -> Result<RootfsImageKind> {
    let file = std::fs::File::open(image).with_context(|| format!("open {}", image.display()))?;
    let mut reader: Box<dyn Read> = Box::new(BufReader::new(file));
    let mut magic = [0u8; 4];
    if read_up_to(&mut reader, &mut magic)? < 4 {
        bail!("image {} is shorter than a file magic", image.display());
    }
    let mut reader: Box<dyn Read> = Box::new(Cursor::new(magic.to_vec()).chain(reader));
    if magic == [0x28, 0xb5, 0x2f, 0xfd] {
        reader = Box::new(zstd::stream::read::Decoder::new(reader).context("zstd image")?);
    }
    let mut head = vec![0u8; 512];
    let n = read_up_to(&mut reader, &mut head)?;
    head.truncate(n);
    let kind = rootfs_image_kind(&head);
    let mut reader = Cursor::new(head).chain(reader);
    match kind {
        RootfsImageKind::Squashfs => {
            let mut tmp = tempfile::Builder::new()
                .prefix("bulb-rootfs-")
                .tempfile_in(scratch_base())
                .context("temp file for the decompressed squashfs")?;
            std::io::copy(&mut reader, &mut tmp).context("decompress the rootfs image")?;
            tmp.as_file().sync_all()?;
            let jobs = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .to_string();
            let dest = dest
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("destination is not UTF-8: {}", dest.display()))?;
            let tmp_path = tmp.path().to_string_lossy().into_owned();
            run_checked("unsquashfs", &["-f", "-d", dest, "-p", &jobs, &tmp_path])?;
        }
        RootfsImageKind::Tar => {
            tar::Archive::new(reader)
                .unpack(dest)
                .with_context(|| format!("unpack tar into {}", dest.display()))?;
        }
        RootfsImageKind::Unknown => {
            bail!("unsupported rootfs image format (want squashfs or tar, optionally zstd-wrapped)")
        }
    }
    Ok(kind)
}

fn execute_esp_ops(esp: &Path, ops: &[SlotOp]) -> Result<Vec<String>> {
    let mut done = Vec::new();
    for op in ops {
        match op {
            SlotOp::RenameSubvol { .. } => {}
            SlotOp::RemoveEntries { id } => {
                let removed = remove_boot_entries(esp, id)?;
                if !removed.is_empty() {
                    done.push(format!("removed loader entries: {}", removed.join(", ")));
                }
            }
            SlotOp::WriteEntry { name, text } => {
                write_boot_entry(esp, name, text)?;
                done.push(format!("wrote loader/entries/{name}"));
            }
            SlotOp::SetDefault { slot } => {
                write_loader_conf(esp, *slot)?;
                done.push(format!(
                    "loader.conf default {}",
                    default_glob(*slot).unwrap_or("?")
                ));
            }
        }
    }
    Ok(done)
}

/// Apply a READY bundle to the inactive slot. Writes only `@root-next` and
/// the slot B boot entry; the running root, `@home` and `@var` are untouched.
pub fn update(root: &Path, bundle: &Path, key: &Path, dry_run: bool) -> Result<ActionOutcome> {
    let plan = plan_update_for_root(root, bundle, key)?;
    // Free space is reclaimable by pruning old snapshots, so a plan blocked
    // only on space continues to the apply path, which prunes before it
    // refuses. Every other blocked reason is final.
    let reclaim = plan.code != PLAN_READY && !dry_run && space_blocked_only(&plan);
    if plan.code != PLAN_READY && !reclaim {
        return Ok(ActionOutcome {
            text: format!("{}\napply: refused (plan is not READY)", plan.text),
            code: PLAN_BLOCKED,
        });
    }
    let manifest_bytes = read_capped(
        &bundle.join("manifest.json"),
        BUNDLE_MANIFEST_MAX,
        "manifest.json",
    )?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let target = match manifest.target_slot.as_str() {
        "A" => 'A',
        "B" => 'B',
        other => bail!("manifest target_slot {other:?} is not A or B"),
    };
    let image = bundle.join(&manifest.image);
    let current = current_slot_of(root);
    let mut lines = vec![
        format!("os update (bundle: {})", bundle.display()),
        format!(
            "bundle: version={} target-slot={} image={}",
            manifest.version, manifest.target_slot, manifest.image
        ),
        format!(
            "current-slot: {}",
            current
                .map(|c| c.to_string())
                .unwrap_or_else(|| "unknown".to_string())
        ),
        "plan:".to_string(),
        format!("  1. mount the btrfs top level and ensure {SNAPSHOTS_SUBVOL} exists"),
        format!("  2. drop a stale {SLOT_B_SUBVOL}, then btrfs subvolume create {SLOT_B_SUBVOL}"),
        format!("  3. mount {SLOT_B_SUBVOL} and unpack {} into it", manifest.image),
        "  4. check etc/os-release and usr/lib/modules, keep /etc/machine-id, strip subvol= from the / fstab line".to_string(),
        format!("  5. write {ENTRY_B}+{SLOT_TRIES}.conf -> {UKI_B_PATH} and make it the loader default"),
    ];
    if target != 'B' || current != Some('A') {
        return Ok(refused(
            &lines,
            &format!(
                "the apply foundation writes slot B from slot A only (target {target}, current {}); run 'bulb os confirm' or 'bulb os rollback' first",
                current
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "unknown".to_string())
            ),
        ));
    }
    if dry_run {
        lines.push("apply: planned only (--plan/--dry-run); nothing written".to_string());
        return Ok(ActionOutcome {
            text: lines.join("\n"),
            code: PLAN_READY,
        });
    }
    require_live_root(root)?;
    let esp = esp_path(root)?;
    if !esp.join(UKI_B_PATH.trim_start_matches('/')).is_file() {
        return Ok(refused(
            &lines,
            &format!(
                "slot B UKI {UKI_B_PATH} is missing on the ESP; install bulbaos-installed-b.efi from scripts/build-uki.sh"
            ),
        ));
    }
    let pending = boot_entries(&esp, ENTRY_B)?;
    if !pending.is_empty() {
        return Ok(refused(
            &lines,
            &format!(
                "slot B entry already present ({}); reboot to try it or run 'bulb os rollback'",
                pending.join(", ")
            ),
        ));
    }
    let top = AbTop::open(root)?;
    let _lock = top.lock()?;
    let (state, note) = reconcile_rotation(&top)?;
    if let Some(msg) = note {
        lines.push(msg);
    }
    if !top.exists(SNAPSHOTS_SUBVOL)? {
        top.create(SNAPSHOTS_SUBVOL)?;
    }
    prune_snapshots(&top, journaled_prev(&state), &mut lines)?;
    if plan.code != PLAN_READY {
        // The prune above is the reclaim step: only touch the slot when the
        // gate is READY now.
        let replanned = plan_update_for_root(root, bundle, key)?;
        if replanned.code != PLAN_READY {
            lines.push(
                "apply: refused (plan is still not READY after pruning old snapshots)".to_string(),
            );
            for reason in &replanned.blocked_reasons {
                lines.push(format!("  - {reason}"));
            }
            return Ok(ActionOutcome {
                text: lines.join("\n"),
                code: PLAN_BLOCKED,
            });
        }
    }
    if top.exists(SLOT_B_SUBVOL)? {
        top.delete(SLOT_B_SUBVOL)?;
        lines.push(format!("removed stale {SLOT_B_SUBVOL}"));
    }
    top.create(SLOT_B_SUBVOL)?;
    let next_dir = tempfile::Builder::new()
        .prefix("bulb-ab-next-")
        .tempdir_in(run_base())?;
    let next_mnt = SubvolMount::mount(&top.device, SLOT_B_SUBVOL, next_dir.path().to_path_buf())?;
    let kind = unpack_rootfs(&image, next_mnt.path())?;
    if !next_mnt.path().join("etc/os-release").is_file() {
        bail!(
            "unpacked slot is missing etc/os-release: {}",
            next_mnt.path().display()
        );
    }
    if !next_mnt.path().join("usr/lib/modules").is_dir() {
        bail!(
            "unpacked slot is missing usr/lib/modules: {}",
            next_mnt.path().display()
        );
    }
    let machine_id = root.join("etc/machine-id");
    if machine_id.is_file() {
        std::fs::copy(&machine_id, next_mnt.path().join("etc/machine-id"))
            .context("keep /etc/machine-id across slots")?;
    }
    let fstab = next_mnt.path().join("etc/fstab");
    if fstab.is_file() {
        let text =
            std::fs::read_to_string(&fstab).with_context(|| format!("read {}", fstab.display()))?;
        let (stripped, changed) = strip_root_subvol(&text);
        if changed {
            crate::util::atomic_write(&fstab, stripped.as_bytes())?;
            lines.push(
                "stripped subvol= from the / fstab line (slot B keeps its rootflags mount)"
                    .to_string(),
            );
        }
    }
    drop(next_mnt);
    // The boot entry must never point at data that is still in page cache.
    run_checked("sync", &[])?;
    top.write_state(&AbState::Pending)?;
    let b_name = counted_entry_name(
        ENTRY_B,
        &EntryState::Counted {
            tries_left: SLOT_TRIES,
            tries_done: 0,
        },
    );
    write_boot_entry(&esp, &b_name, &boot_entry_text('B'))?;
    write_loader_conf(&esp, 'B')?;
    lines.push(format!(
        "applied: {} unpacked into {SLOT_B_SUBVOL} ({})",
        manifest.image,
        kind.as_str()
    ));
    lines.push(format!(
        "boot: {b_name} is the default and boots {UKI_B_PATH}; reboot to try slot {target}"
    ));
    lines.push("after a successful boot: bulb os confirm (or bulb os rollback)".to_string());
    Ok(ActionOutcome {
        text: lines.join("\n"),
        code: PLAN_READY,
    })
}

/// Keep the previous root under `@snapshots`, promote `@root-next` to
/// `@root`, drop the slot B entry and default back to slot A.
pub fn confirm(root: &Path, dry_run: bool) -> Result<ActionOutcome> {
    let ts = now_ts();
    let current = current_slot_of(root);
    let mut lines = vec![format!(
        "os confirm (current slot: {})",
        current
            .map(|c| c.to_string())
            .unwrap_or_else(|| "unknown".to_string())
    )];
    if current == Some('A') {
        lines.push("slot A is the running slot; marking it good".to_string());
        lines.push(format!("  - write loader/entries/{ENTRY_A}.conf"));
        lines.push(format!(
            "  - set loader.conf default {}",
            default_glob('A').unwrap_or("?")
        ));
        if !dry_run {
            require_live_root(root)?;
        }
        // A pending B entry wins over "mark A good" in both apply and
        // --plan: the dry run reads the ESP (read-only) instead of
        // pretending the apply would succeed.
        let esp = match esp_path(root) {
            Ok(esp) => Some(esp),
            Err(e) if dry_run => {
                lines.push(format!("  - pending slot B entry not checked: {e:#}"));
                None
            }
            Err(e) => return Err(e),
        };
        // Apply serialises the pending check and the ESP writes with the
        // slot-state lock; --plan is read-only and stays unlocked. `_top`
        // stays mounted so the lock file is not unlinked under the lock.
        let _top = if dry_run {
            None
        } else {
            Some(AbTop::open(root)?)
        };
        let _lock = match &_top {
            Some(top) => Some(top.lock()?),
            None => None,
        };
        if let Some(esp) = &esp {
            let pending = boot_entries(esp, ENTRY_B)?;
            if !pending.is_empty() {
                return Ok(refused(
                    &lines,
                    &format!(
                        "slot B entry is pending ({}); reboot to try it or run 'bulb os rollback'",
                        pending.join(", ")
                    ),
                ));
            }
        }
        if dry_run {
            lines.push("apply: planned only; nothing written".to_string());
            return Ok(ActionOutcome {
                text: lines.join("\n"),
                code: PLAN_READY,
            });
        }
        let Some(esp) = esp else {
            return Ok(refused(&lines, "ESP is not mounted at /boot/efi"));
        };
        write_boot_entry(&esp, &format!("{ENTRY_A}.conf"), &boot_entry_text('A'))?;
        write_loader_conf(&esp, 'A')?;
        lines.push("confirmed: slot A is good".to_string());
        return Ok(ActionOutcome {
            text: lines.join("\n"),
            code: PLAN_READY,
        });
    }
    if current != Some('B') {
        return Ok(refused(
            &lines,
            "confirm runs from the candidate slot B (or slot A when it is already running)",
        ));
    }
    let plan = confirm_plan(&format!("{SNAPSHOTS_SUBVOL}/{PREV_SNAPSHOT_PREFIX}{ts}"));
    lines.push("plan:".to_string());
    for op in &plan {
        lines.push(format!("  - {}", op.describe()));
    }
    if dry_run {
        lines.push("apply: planned only; nothing written".to_string());
        return Ok(ActionOutcome {
            text: lines.join("\n"),
            code: PLAN_READY,
        });
    }
    require_live_root(root)?;
    let esp = esp_path(root)?;
    let top = AbTop::open(root)?;
    let _lock = top.lock()?;
    let (state, note) = reconcile_rotation(&top)?;
    if let Some(msg) = note {
        lines.push(msg);
    }
    if !top.exists(SNAPSHOTS_SUBVOL)? {
        top.create(SNAPSHOTS_SUBVOL)?;
    }
    let prev = match &state {
        AbState::Confirmed { prev } => prev.clone(),
        _ => format!("{SNAPSHOTS_SUBVOL}/{PREV_SNAPSHOT_PREFIX}{ts}"),
    };
    let subvols = top.subvols()?;
    let root_exists = subvols.iter().any(|s| s == SLOT_A_SUBVOL);
    let next_exists = subvols.iter().any(|s| s == SLOT_B_SUBVOL);
    if matches!(state, AbState::Confirmed { .. }) {
        lines.push(format!("rotation already confirmed ({prev})"));
    } else if next_exists {
        // Journal first: a power cut between the two renames is finished as
        // confirmed on the next run instead of guessing which root is good.
        top.write_state(&AbState::Rotating { prev: prev.clone() })?;
        if root_exists {
            top.rename(SLOT_A_SUBVOL, &prev)?;
        }
        top.rename(SLOT_B_SUBVOL, SLOT_A_SUBVOL)?;
        top.write_state(&AbState::Confirmed { prev: prev.clone() })?;
    } else {
        lines.push("no @root-next to promote; finishing the boot entry only".to_string());
    }
    prune_snapshots(&top, Some(prev.as_str()), &mut lines)?;
    for done in execute_esp_ops(&esp, &plan)? {
        lines.push(done);
    }
    lines.push(format!(
        "confirmed: previous root kept under {prev}; default is slot A"
    ));
    Ok(ActionOutcome {
        text: lines.join("\n"),
        code: PLAN_READY,
    })
}

/// Undo a pending update (`@root-next`) or a confirmed one (the journaled
/// `@snapshots/prev-*`), then default back to slot A. `if_bad` is the
/// boot-time fallback: it does nothing unless a slot B entry ran out of tries.
pub fn rollback(root: &Path, dry_run: bool, if_bad: bool) -> Result<ActionOutcome> {
    require_live_root(root)?;
    let ts = now_ts();
    let esp = esp_path(root)?;
    if if_bad {
        let entries = boot_entries(&esp, ENTRY_B)?;
        if !has_bad_entry(&entries) {
            return Ok(ActionOutcome {
                text: format!(
                    "os rollback --if-bad: slot B is not bad ({}); nothing to do",
                    if entries.is_empty() {
                        "no entry".to_string()
                    } else {
                        entries.join(", ")
                    }
                ),
                code: PLAN_READY,
            });
        }
    }
    let top = AbTop::open(root)?;
    let _lock = if dry_run { None } else { Some(top.lock()?) };
    let mut lines = vec!["os rollback".to_string()];
    let subvols = top.subvols()?;
    let state = top.read_state()?;
    if let AbState::Broken { line } = &state {
        return Ok(refused(
            &lines,
            &format!(
                "corrupt A/B journal line {line:?}; repair or remove {AB_STATE_FILE} manually"
            ),
        ));
    }
    if dry_run && matches!(state, AbState::Rotating { .. }) {
        return Ok(refused(
            &lines,
            "interrupted rotation detected; run without --plan to recover it first",
        ));
    }
    let (state, subvols, note) = if dry_run {
        // --plan never renames: decide what apply's reconcile would do and
        // report that plan, so an interrupted restore is predicted exactly.
        let (state, subvols) = rollback_view(&state, &subvols)?;
        (state, subvols, None)
    } else {
        let (state, note) = reconcile_rotation(&top)?;
        (state, top.subvols()?, note)
    };
    if let Some(msg) = note {
        lines.push(msg);
    }
    let has_next = subvols.iter().any(|s| s == SLOT_B_SUBVOL);
    let prev_exists = match &state {
        AbState::Confirmed { prev } => subvols.iter().any(|s| s == prev),
        _ => false,
    };
    let source = match rollback_source(&state, has_next, prev_exists) {
        Ok(source) => source,
        Err(reason) => return Ok(refused(&lines, &reason)),
    };
    let Some(source) = source else {
        let stale = boot_entries(&esp, ENTRY_B)?;
        if stale.is_empty() {
            return Ok(refused(
                &lines,
                "nothing to roll back (no @root-next, no @snapshots/prev-*, no slot B entry)",
            ));
        }
        lines.push(format!(
            "  - remove stale slot B entries {}",
            stale.join(", ")
        ));
        lines.push(format!(
            "  - set loader.conf default {}",
            default_glob('A').unwrap_or("?")
        ));
        if dry_run {
            lines.push("apply: planned only; nothing written".to_string());
            return Ok(ActionOutcome {
                text: lines.join("\n"),
                code: PLAN_READY,
            });
        }
        remove_boot_entries(&esp, ENTRY_B)?;
        write_boot_entry(&esp, &format!("{ENTRY_A}.conf"), &boot_entry_text('A'))?;
        write_loader_conf(&esp, 'A')?;
        top.write_state(&AbState::Idle)?;
        lines.push("removed stale slot B entry; default is slot A".to_string());
        return Ok(ActionOutcome {
            text: lines.join("\n"),
            code: PLAN_READY,
        });
    };
    let plan = rollback_plan(&source, ts);
    lines.push("plan:".to_string());
    for op in &plan {
        lines.push(format!("  - {}", op.describe()));
    }
    if dry_run {
        lines.push("apply: planned only; nothing written".to_string());
        return Ok(ActionOutcome {
            text: lines.join("\n"),
            code: PLAN_READY,
        });
    }
    match &source {
        RollbackSource::PendingNext => {
            if let Err(e) = top.rename(
                SLOT_B_SUBVOL,
                &format!("{SNAPSHOTS_SUBVOL}/{FAILED_SNAPSHOT_PREFIX}{ts}"),
            ) {
                // Running from @root-next can make the rename busy; the goal
                // (default back to A) still holds and the next update replaces it.
                lines.push(format!(
                    "could not park {SLOT_B_SUBVOL} ({e:#}); the next update replaces it"
                ));
            }
        }
        RollbackSource::PreviousSnapshot(path) => {
            top.write_state(&AbState::Restoring { prev: path.clone() })?;
            top.rename(
                SLOT_A_SUBVOL,
                &format!("{SNAPSHOTS_SUBVOL}/{REVERTED_SNAPSHOT_PREFIX}{ts}"),
            )?;
            top.rename(path, SLOT_A_SUBVOL)?;
        }
    }
    top.write_state(&AbState::Idle)?;
    // The parked failed-*/reverted-* is the newest of its family: pruning now
    // keeps it as the marker and reclaims older snapshots instead of leaving
    // them until the next update is space-blocked.
    prune_snapshots(&top, None, &mut lines)?;
    for done in execute_esp_ops(&esp, &plan)? {
        lines.push(done);
    }
    lines.push(
        "rolled back: default is slot A; reboot to return to the previous system".to_string(),
    );
    Ok(ActionOutcome {
        text: lines.join("\n"),
        code: PLAN_READY,
    })
}

pub const UPDATE_USAGE: &str =
    "usage: bulb os update --bundle-dir <dir> --key <pubkey-hex-file> [--plan]\n\n\
    Applies a verified bundle to the inactive slot: creates @root-next, unpacks\n\
    the image, writes the counted slot B boot entry and makes it the default.\n\
    --plan (or --dry-run) prints the plan and writes nothing.\n\
    Exit codes: 0 applied/planned, 1 refused, 2 usage/io/parse.";

pub const CONFIRM_USAGE: &str = "usage: bulb os confirm [--plan]\n\n\
    Run from the candidate slot B after it booted: keeps the old @root under\n\
    @snapshots, renames @root-next to @root, removes the slot B entry and makes\n\
    slot A the default again. Exit codes: 0 done, 1 refused, 2 io.";

pub const ROLLBACK_USAGE: &str = "usage: bulb os rollback [--plan] [--if-bad]\n\n\
    Drops the pending @root-next (or restores the journaled @snapshots/prev-*\n\
    after a confirm) and makes slot A the default. --if-bad is the boot-time\n\
    fallback: it does nothing unless a slot B entry ran out of boot tries.\n\
    Exit codes: 0 done, 1 refused, 2 io.";

fn run_update(root: &Path, args: &[String], dry_run: bool) -> Result<i32> {
    let mut bundle: Option<PathBuf> = None;
    let mut key: Option<PathBuf> = None;
    let mut plan_only = dry_run;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--help" | "-h" => {
                println!("{UPDATE_USAGE}");
                return Ok(PLAN_READY);
            }
            "--plan" => plan_only = true,
            "--bundle-dir" | "--key" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("{arg} needs a value"))?;
                if arg == "--bundle-dir" {
                    if bundle.is_some() {
                        bail!("--bundle-dir given twice");
                    }
                    bundle = Some(PathBuf::from(value));
                } else {
                    if key.is_some() {
                        bail!("--key given twice");
                    }
                    key = Some(PathBuf::from(value));
                }
            }
            _ if arg.starts_with("--bundle-dir=") => {
                if bundle.is_some() {
                    bail!("--bundle-dir given twice");
                }
                bundle = Some(PathBuf::from(&arg["--bundle-dir=".len()..]));
            }
            _ if arg.starts_with("--key=") => {
                if key.is_some() {
                    bail!("--key given twice");
                }
                key = Some(PathBuf::from(&arg["--key=".len()..]));
            }
            _ if arg.starts_with('-') => bail!("unknown update argument: {arg}"),
            _ if bundle.is_none() => bundle = Some(PathBuf::from(arg)),
            _ => bail!("unexpected update argument: {arg}"),
        }
        i += 1;
    }
    let bundle = bundle.ok_or_else(|| anyhow::anyhow!("{UPDATE_USAGE}"))?;
    let key = key.ok_or_else(|| {
        anyhow::anyhow!("--key is required: refusing to update without signature verification")
    })?;
    let outcome = update(root, &bundle, &key, plan_only)?;
    println!("{}", outcome.text);
    Ok(outcome.code)
}

fn run_confirm(root: &Path, args: &[String], dry_run: bool) -> Result<i32> {
    let mut plan_only = dry_run;
    for arg in args {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{CONFIRM_USAGE}");
                return Ok(PLAN_READY);
            }
            "--plan" => plan_only = true,
            other => bail!("unknown confirm argument: {other}"),
        }
    }
    let outcome = confirm(root, plan_only)?;
    println!("{}", outcome.text);
    Ok(outcome.code)
}

fn run_rollback(root: &Path, args: &[String], dry_run: bool) -> Result<i32> {
    let mut plan_only = dry_run;
    let mut if_bad = false;
    for arg in args {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{ROLLBACK_USAGE}");
                return Ok(PLAN_READY);
            }
            "--plan" => plan_only = true,
            "--if-bad" => if_bad = true,
            other => bail!("unknown rollback argument: {other}"),
        }
    }
    let outcome = rollback(root, plan_only, if_bad)?;
    println!("{}", outcome.text);
    Ok(outcome.code)
}

fn run_plan_update(root: &Path, args: &[String]) -> Result<i32> {
    let mut bundle: Option<PathBuf> = None;
    let mut key: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--help" | "-h" => {
                println!("{PLAN_UPDATE_USAGE}");
                return Ok(PLAN_READY);
            }
            "--key" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| anyhow::anyhow!("--key needs a value"))?;
                if key.is_some() {
                    bail!("--key given twice");
                }
                key = Some(PathBuf::from(value));
            }
            _ if arg.starts_with("--key=") => {
                if key.is_some() {
                    bail!("--key given twice");
                }
                key = Some(PathBuf::from(&arg["--key=".len()..]));
            }
            _ if arg.starts_with('-') => bail!("unknown plan-update argument: {arg}"),
            _ if bundle.is_none() => bundle = Some(PathBuf::from(arg)),
            _ => bail!("unexpected plan-update argument: {arg}"),
        }
        i += 1;
    }
    let bundle = bundle.ok_or_else(|| anyhow::anyhow!("{PLAN_UPDATE_USAGE}"))?;
    let key = key.ok_or_else(|| {
        anyhow::anyhow!("--key is required: refusing to plan without signature verification")
    })?;
    let outcome = plan_update_for_root(root, &bundle, &key)?;
    println!("{}", outcome.text);
    Ok(outcome.code)
}

/// Returns the process exit code: 0 for status/READY/help, 1 BLOCKED or
/// refused, 2 usage/io/parse errors (printed to stderr). `dry_run` is the
/// global `--dry-run`, so `bulb os update --dry-run` never applies.
pub fn run(root: &Path, args: &[String], dry_run: bool) -> Result<i32> {
    match args.first().map(String::as_str) {
        None => {
            println!("{}", status_string(root));
            Ok(PLAN_READY)
        }
        Some("status") if args.len() == 1 => {
            println!("{}", status_string(root));
            Ok(PLAN_READY)
        }
        Some("plan-update") => match run_plan_update(root, &args[1..]) {
            Ok(code) => Ok(code),
            Err(e) => {
                eprintln!("error: {e:#}");
                Ok(PLAN_USAGE)
            }
        },
        Some("update") => match run_update(root, &args[1..], dry_run) {
            Ok(code) => Ok(code),
            Err(e) => {
                eprintln!("error: {e:#}");
                Ok(PLAN_USAGE)
            }
        },
        Some("confirm") => match run_confirm(root, &args[1..], dry_run) {
            Ok(code) => Ok(code),
            Err(e) => {
                eprintln!("error: {e:#}");
                Ok(PLAN_USAGE)
            }
        },
        Some("rollback") => match run_rollback(root, &args[1..], dry_run) {
            Ok(code) => Ok(code),
            Err(e) => {
                eprintln!("error: {e:#}");
                Ok(PLAN_USAGE)
            }
        },
        Some("--help" | "-h") => {
            println!(
                "usage: bulb os [status]\nRead-only A/B slot status (os alone = status).\n{PLAN_UPDATE_USAGE}\n{UPDATE_USAGE}\n{CONFIRM_USAGE}\n{ROLLBACK_USAGE}"
            );
            Ok(PLAN_READY)
        }
        _ => bail!(
            "usage: bulb os status | plan-update | update | confirm | rollback (see bulb os --help)"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMDLINE_A: &str = "root=LABEL=BULBAOS-A rootflags=subvol=@root rw quiet";
    const MOUNTS_A: &str = "/dev/nvme0n1p2 / btrfs rw,relatime,subvol=/@root,subvolid=257 0 0\n\
        /dev/nvme0n1p2 /home btrfs rw,subvol=/@home 0 0\n\
        tmpfs /run tmpfs rw 0 0\n";

    #[test]
    fn cmdline_subvol_parse_variants() {
        let c = parse_cmdline(CMDLINE_A);
        assert_eq!(c.root.as_deref(), Some("LABEL=BULBAOS-A"));
        assert_eq!(c.subvol.as_deref(), Some("@root"));

        let c = parse_cmdline("root=PARTUUID=abc-123 rootflags=subvol=@root-next,compress=zstd ro");
        assert_eq!(c.root.as_deref(), Some("PARTUUID=abc-123"));
        assert_eq!(c.subvol.as_deref(), Some("@root-next"));

        let c = parse_cmdline("root=/dev/sda2 rw");
        assert_eq!(c.root.as_deref(), Some("/dev/sda2"));
        assert_eq!(c.subvol, None);

        let c = parse_cmdline("quiet rootflags=compress=zstd");
        assert_eq!(c.root, None);
        assert_eq!(c.subvol, None);

        let c = parse_cmdline("");
        assert_eq!(c, Cmdline::default());
    }

    #[test]
    fn blkid_label_parse_variants() {
        let text = "/dev/nvme0n1p2: LABEL=\"BULBAOS-A\" UUID=\"1111-2222\" TYPE=\"btrfs\" PARTUUID=\"part-1\"\n\
            /dev/nvme0n1p1: LABEL=BULBAOS-ESP TYPE=\"vfat\"\n\
            garbage line without fields\n";
        let entries = parse_blkid(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].device, "/dev/nvme0n1p2");
        assert_eq!(entries[0].label.as_deref(), Some("BULBAOS-A"));
        assert_eq!(entries[0].uuid.as_deref(), Some("1111-2222"));
        assert_eq!(entries[0].partuuid.as_deref(), Some("part-1"));
        assert_eq!(entries[0].fstype.as_deref(), Some("btrfs"));
        assert_eq!(entries[1].label.as_deref(), Some("BULBAOS-ESP"));

        let export = "DEVNAME=/dev/sda2\nLABEL=BULBAOS-B\nUUID=3333\nTYPE=btrfs\n\nDEVNAME=/dev/sda1\nLABEL=BULBAOS-ESP\n";
        let entries = parse_blkid(export);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].device, "/dev/sda2");
        assert_eq!(entries[0].label.as_deref(), Some("BULBAOS-B"));
        assert_eq!(entries[1].label.as_deref(), Some("BULBAOS-ESP"));
    }

    #[test]
    fn mounts_and_btrfs_parse() {
        let mounts = parse_mounts(MOUNTS_A);
        assert_eq!(mounts.len(), 3);
        assert_eq!(mounts[0].mountpoint, "/");
        assert_eq!(mount_subvols(&mounts), ["@root", "@home"]);

        let escaped = parse_mounts("/dev/sda1 /mnt/my\\040disk ext4 rw 0 0\n");
        assert_eq!(escaped[0].mountpoint, "/mnt/my disk");

        assert_eq!(parse_mounts(""), Vec::<Mount>::new());
        assert_eq!(parse_mounts("garbage\n\n"), Vec::<Mount>::new());

        let text = "ID 256 gen 9 top level 5 path @root\nID 257 gen 9 top level 5 path @root-next\nno path here\n";
        assert_eq!(parse_btrfs_subvolumes(text), ["@root", "@root-next"]);
    }

    #[test]
    fn setup_mode_parse() {
        assert_eq!(parse_setup_mode(&[7, 0, 0, 0, 1]), Some(1));
        assert_eq!(parse_setup_mode(&[7, 0, 0, 0, 0]), Some(0));
        assert_eq!(parse_setup_mode(&[1, 2]), None);
        assert_eq!(parse_setup_mode(&[]), None);
    }

    #[test]
    fn esp_listing_fixture_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("EFI/Linux");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bulbaos.efi"), b"uki-bytes").unwrap();
        std::fs::write(dir.join("bulbaos-live.EFI"), b"x").unwrap();
        std::fs::write(dir.join("notes.txt"), b"ignore me").unwrap();
        std::fs::create_dir_all(dir.join("dir.efi")).unwrap();

        let files = list_uki_files(&dir).unwrap();
        assert_eq!(
            files,
            [
                UkiFile {
                    name: "bulbaos-live.EFI".into(),
                    size: 1
                },
                UkiFile {
                    name: "bulbaos.efi".into(),
                    size: 9
                },
            ]
        );
        assert!(list_uki_files(&tmp.path().join("missing")).is_err());
    }

    fn fixture_input() -> StatusInput {
        StatusInput {
            cmdline: Some(CMDLINE_A.to_string()),
            mounts: Some(MOUNTS_A.to_string()),
            blkid_note: Some("no blkid".to_string()),
            subvolume_note: Some("no btrfs binary".to_string()),
            esp_mounted: Some(false),
            ..Default::default()
        }
    }

    #[test]
    fn status_assembly_a_present_b_absent() {
        let out = render_status(Path::new("/"), &fixture_input());
        assert!(
            out.contains("root-slot: @root (cmdline rootflags=subvol=@root)"),
            "{out}"
        );
        assert!(out.contains("root: LABEL=BULBAOS-A (/ mount source: /dev/nvme0n1p2; resolution not probed beyond /proc/mounts)"), "{out}");
        assert!(out.contains("labels: unavailable (no blkid)"), "{out}");
        assert!(out.contains("esp: not mounted"), "{out}");
        assert!(out.contains("secure-boot: unknown (no sbverify)"), "{out}");
        assert!(
            out.contains("setup-mode: unknown (efivar not readable)"),
            "{out}"
        );
        assert!(
            out.contains("subvolumes: unavailable (no btrfs binary)"),
            "{out}"
        );
        assert!(
            out.contains("slots: A present (@root), B absent (not yet created)"),
            "{out}"
        );
    }

    #[test]
    fn status_assembly_b_present_and_esp_files() {
        let mut input = fixture_input();
        input.subvolume_note = None;
        input.subvolume_output = Some(
            "ID 256 gen 9 top level 5 path @root\nID 300 gen 9 top level 5 path @root-next\n"
                .to_string(),
        );
        input.esp_mounted = Some(true);
        input.esp_files = vec![UkiFile {
            name: "bulbaos.efi".into(),
            size: 1234,
        }];
        input.setup_mode_bytes = Some(vec![7, 0, 0, 0, 0]);
        let out = render_status(Path::new("/"), &input);
        assert!(out.contains("esp: mounted (/boot/efi)"), "{out}");
        assert!(out.contains("bulbaos.efi 1234"), "{out}");
        assert!(out.contains("setup-mode: 0 (off)"), "{out}");
        assert!(out.contains("subvolumes: @root, @root-next"), "{out}");
        assert!(
            out.contains("slots: A present (@root), B present (@root-next)"),
            "{out}"
        );
    }

    #[test]
    fn status_assembly_root_resolved_via_blkid() {
        let mut input = fixture_input();
        input.blkid_note = None;
        input.blkid_output = Some(
            "/dev/nvme0n1p2: LABEL=\"BULBAOS-A\" UUID=\"u\" TYPE=\"btrfs\" PARTUUID=\"p\"\n"
                .to_string(),
        );
        let out = render_status(Path::new("/"), &input);
        assert!(
            out.contains(
                "root: LABEL=BULBAOS-A (resolved via blkid to /dev/nvme0n1p2, matches / mount)"
            ),
            "{out}"
        );
        assert!(out.contains("labels: BULBAOS-A (blkid)"), "{out}");
        assert!(
            out.contains("slots: A present (@root), B absent (not yet created)"),
            "{out}"
        );
    }

    #[test]
    fn status_assembly_labels_from_mounts_source() {
        let mut input = fixture_input();
        input.mounts = Some("LABEL=BULBAOS-A / btrfs rw,subvol=@root 0 0\n".to_string());
        let out = render_status(Path::new("/"), &input);
        assert!(out.contains("labels: BULBAOS-A (/proc/mounts)"), "{out}");
    }

    #[test]
    fn status_assembly_no_data_is_unknown_not_panic() {
        let out = render_status(Path::new("/nonexistent-root"), &StatusInput::default());
        assert!(
            out.contains("root-slot: unknown (cmdline unavailable)"),
            "{out}"
        );
        assert!(out.contains("root: unknown (cmdline unavailable)"), "{out}");
        assert!(out.contains("esp: unknown (no /proc/mounts)"), "{out}");
        assert!(
            out.contains("slots: A unknown (no slot data), B unknown (no subvolume enumeration)"),
            "{out}"
        );

        let garbage = StatusInput {
            cmdline: Some("\u{1} garbage rootflags=,,, root=".to_string()),
            mounts: Some("\u{0} not a mount line\n".to_string()),
            blkid_output: Some("::: ===\n\"unterminated".to_string()),
            subvolume_output: Some("path \npath".to_string()),
            esp_mounted: Some(true),
            setup_mode_bytes: Some(vec![0xff]),
            ..Default::default()
        };
        let out = render_status(Path::new("/"), &garbage);
        assert!(
            out.contains("setup-mode: unknown (malformed efivar, 1 byte(s))"),
            "{out}"
        );
        // Verifier v2: garbage mounts/list parse to no btrfs enumeration,
        // so slots are unknown, not absent.
        assert!(
            out.contains("slots: A unknown (no slot data), B unknown (no subvolume enumeration)"),
            "{out}"
        );

        // Live gathering against a missing root must not panic either.
        let out = status_string(Path::new("/nonexistent-root-bulba-test"));
        assert!(
            out.contains("os status (root: /nonexistent-root-bulba-test)"),
            "{out}"
        );
    }

    #[test]
    fn status_assembly_live_squashfs_unknowns_cmdline_subvol_not_present() {
        let mut input = fixture_input();
        input.cmdline = Some("root=LABEL=BULBAOS-ROOT rootflags=subvol=@root rw".to_string());
        input.mounts = Some(
            "/dev/loop0 /run/archiso/airootfs squashfs ro 0 0\noverlay / overlay rw,lowerdir=/run/archiso/airootfs 0 0\ntmpfs /run tmpfs rw 0 0\n".to_string(),
        );
        input.esp_mounted = Some(false);
        let out = render_status(Path::new("/"), &input);
        assert!(
            out.contains("root-slot: @root (cmdline rootflags=subvol=@root)"),
            "{out}"
        );
        assert!(!out.contains("A present"), "{out}");
        // Mounts parsed fine, so ESP absence is known even though slots are not.
        assert!(out.contains("esp: not mounted"), "{out}");
        assert!(
            out.contains("slots: A unknown (no slot data), B unknown (no subvolume enumeration)"),
            "{out}"
        );
    }

    #[test]
    fn status_assembly_garbage_mounts_esp_unknown() {
        let mut input = fixture_input();
        input.cmdline = Some("root=LABEL=BULBAOS-ROOT rw".to_string());
        input.mounts = Some("garbage\nx y\n".to_string());
        input.esp_mounted = Some(false);
        let out = render_status(Path::new("/"), &input);
        assert!(out.contains("esp: unknown (no /proc/mounts)"), "{out}");
        assert!(
            out.contains("slots: A unknown (no slot data), B unknown (no subvolume enumeration)"),
            "{out}"
        );
    }

    #[test]
    fn status_assembly_cmdline_label_b_present() {
        let mut input = fixture_input();
        input.cmdline = Some("root=LABEL=BULBAOS-B rootflags=subvol=@root rw".to_string());
        input.mounts = Some(
            "UUID=1111-2222-3333 / btrfs rw,relatime,subvol=/@root,subvolid=257 0 0\nUUID=1111-2222-3333 /home btrfs rw,subvol=/@home 0 0\n".to_string(),
        );
        let out = render_status(Path::new("/"), &input);
        assert!(
            out.contains("slots: A present (@root), B present (label BULBAOS-B)"),
            "{out}"
        );
    }

    #[test]
    fn sbverify_not_probed_for_non_host_root() {
        let mut input = fixture_input();
        input.sbverify_present = true;
        input.sbverify_note = Some("not probed for non-host --root".to_string());
        let out = render_status(Path::new("/some-fixture"), &input);
        assert!(
            out.contains("secure-boot: unknown (not probed for non-host --root)"),
            "{out}"
        );
        assert!(!out.contains("sbverify present"), "{out}");
        // Live gathering for a non-host root must not consult host PATH.
        let out = status_string(Path::new("/nonexistent-root-bulba-test"));
        assert!(
            out.contains("secure-boot: unknown (not probed for non-host --root)"),
            "{out}"
        );
    }

    use ed25519_dalek::{Signer, SigningKey};

    fn write_bundle(
        mutate: impl FnOnce(&mut BundleManifest),
        image: &[u8],
    ) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = tmp.path().join("bulba-update-0.3.0.bundle");
        std::fs::create_dir_all(&bundle).unwrap();
        let mut m = BundleManifest {
            version: "0.3.0".to_string(),
            target_slot: "B".to_string(),
            image: "rootfs.img.zst".to_string(),
            image_blake3: blake3::hash(image).to_hex().to_string(),
            image_size: image.len() as u64,
            min_bulba_version: "0.1.0".to_string(),
        };
        mutate(&mut m);
        let bytes = serde_json::to_vec_pretty(&m).unwrap();
        std::fs::write(bundle.join("manifest.json"), &bytes).unwrap();
        if crate::util::safe_file_name(&m.image).is_ok()
            && !matches!(m.image.as_str(), "manifest.json" | "manifest.json.sig")
        {
            std::fs::write(bundle.join(&m.image), image).unwrap();
        }
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        std::fs::write(
            bundle.join("manifest.json.sig"),
            hex::encode(sk.sign(&bytes).to_bytes()),
        )
        .unwrap();
        let pubkey = tmp.path().join("pubkey.hex");
        std::fs::write(&pubkey, hex::encode(sk.verifying_key().to_bytes())).unwrap();
        (tmp, bundle, pubkey)
    }

    fn ready_input() -> PlanInput {
        PlanInput {
            current_slot: Some('A'),
            free_bytes: Some(1 << 30),
            bulb_version: "0.2.0".to_string(),
        }
    }

    fn tree_hashes(root: &Path) -> Vec<(String, String)> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, String)>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            entries.sort();
            for p in entries {
                if p.is_dir() {
                    walk(&p, base, out);
                } else {
                    let rel = p.strip_prefix(base).unwrap().display().to_string();
                    out.push((rel, crate::util::sha256_file(&p).unwrap().0));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    }

    #[test]
    fn bundle_manifest_parse_variants() {
        let m = parse_manifest(
            br#"{"version":"0.3.0","target_slot":"B","image":"rootfs.img.zst","image_blake3":"0000000000000000000000000000000000000000000000000000000000000000","image_size":12,"min_bulba_version":"0.1.0"}"#,
        )
        .unwrap();
        assert_eq!(m.version, "0.3.0");
        assert_eq!(m.target_slot, "B");
        assert!(parse_manifest(b"not json").is_err());
        assert!(parse_manifest(br#"{"version":"0.3.0"}"#).is_err());
        assert!(parse_manifest(
            br#"{"version":"0.3.0","target_slot":"B","image":"x","image_blake3":"00","image_size":"12","min_bulba_version":"0.1.0"}"#
        ).is_err());
        assert!(parse_manifest(
            br#"{"version":"0.3.0","target_slot":"B","image":"x","image_blake3":"00","image_size":1,"min_bulba_version":"0.1.0","extra":true}"#
        ).is_err());
    }

    #[test]
    fn current_slot_from_cmdline_and_mounts_variants() {
        assert_eq!(current_slot_from_cmdline(CMDLINE_A), Some('A'));
        assert_eq!(
            current_slot_from_cmdline("root=LABEL=BULBAOS-B rootflags=subvol=@root-next"),
            Some('B')
        );
        assert_eq!(
            current_slot_from_cmdline("root=LABEL=BULBAOS-B rw"),
            Some('B')
        );
        assert_eq!(current_slot_from_cmdline("root=UUID=x subvol=/@"), None);
        assert_eq!(current_slot_from_cmdline(""), None);
        assert_eq!(current_slot_from_mounts(MOUNTS_A), Some('A'));
        assert_eq!(current_slot_from_mounts("garbage\n"), None);
    }

    #[test]
    fn plan_ready_fixture_and_zero_write() {
        let (tmp, bundle, pubkey) = write_bundle(|_| {}, b"rootfs-image-bytes");
        let before = tree_hashes(tmp.path());
        let out = plan_update(&bundle, &pubkey, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_READY, "{}", out.text);
        assert!(out.text.contains("verdict: READY"), "{}", out.text);
        assert!(
            out.text
                .contains("target-slot=B (subvol @root-next, label BULBAOS-B)"),
            "{}",
            out.text
        );
        assert!(out.text.contains("current-slot: A"), "{}", out.text);
        assert!(out.text.contains("  1. verify"), "{}", out.text);
        assert!(out.text.contains("NOT performed"), "{}", out.text);
        assert_eq!(tree_hashes(tmp.path()), before);
    }

    #[test]
    fn plan_blake3_and_tampered_image_blocked() {
        let (_tmp, bundle, pubkey) =
            write_bundle(|m| m.image_blake3 = "0".repeat(64), b"rootfs-image-bytes");
        let out = plan_update(&bundle, &pubkey, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(out.text.contains("verdict: BLOCKED"), "{}", out.text);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("BLAKE3 mismatch")),
            "{}",
            out.text
        );

        let (_tmp2, bundle2, pubkey2) = write_bundle(|_| {}, b"rootfs-image-bytes");
        std::fs::write(bundle2.join("rootfs.img.zst"), b"tampered").unwrap();
        let out = plan_update(&bundle2, &pubkey2, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("BLAKE3 mismatch")),
            "{}",
            out.text
        );
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("size mismatch")),
            "{}",
            out.text
        );
    }

    #[test]
    fn plan_signature_mismatch_blocked() {
        let (_tmp, bundle, pubkey) = write_bundle(|_| {}, b"img");
        let manifest_path = bundle.join("manifest.json");
        let mut m: BundleManifest =
            serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
        m.version = "9.9.9".to_string();
        std::fs::write(&manifest_path, serde_json::to_vec_pretty(&m).unwrap()).unwrap();
        let out = plan_update(&bundle, &pubkey, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("signature: mismatch")),
            "{}",
            out.text
        );
    }

    #[test]
    fn plan_wrong_slot_and_unknown_current_blocked() {
        let (_tmp, bundle, pubkey) = write_bundle(|m| m.target_slot = "A".to_string(), b"img");
        let out = plan_update(&bundle, &pubkey, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("current slot")),
            "{}",
            out.text
        );

        let (_tmp2, bundle2, pubkey2) = write_bundle(|_| {}, b"img");
        let mut input = ready_input();
        input.current_slot = None;
        let out = plan_update(&bundle2, &pubkey2, &input).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("current-slot: unknown")),
            "{}",
            out.text
        );

        let (_tmp3, bundle3, pubkey3) = write_bundle(|m| m.target_slot = "C".to_string(), b"img");
        let out = plan_update(&bundle3, &pubkey3, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("target-slot")),
            "{}",
            out.text
        );
    }

    #[test]
    fn plan_space_and_min_version_blocked() {
        let (_tmp, bundle, pubkey) = write_bundle(|_| {}, b"img");
        let mut input = ready_input();
        input.free_bytes = Some(1);
        let out = plan_update(&bundle, &pubkey, &input).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons.iter().any(|r| r.contains("free-space")),
            "{}",
            out.text
        );

        let mut input = ready_input();
        input.free_bytes = None;
        let out = plan_update(&bundle, &pubkey, &input).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("free-space: unknown")),
            "{}",
            out.text
        );

        let (_t2, bundle2, pubkey2) =
            write_bundle(|m| m.min_bulba_version = "99.0".to_string(), b"img");
        let out = plan_update(&bundle2, &pubkey2, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert!(
            out.blocked_reasons
                .iter()
                .any(|r| r.contains("min-bulba-version")),
            "{}",
            out.text
        );
    }

    #[test]
    fn plan_missing_key_and_usage_exit2() {
        let (_tmp, bundle, pubkey) = write_bundle(|_| {}, b"img");
        let root = Path::new("/nonexistent-root-bulba-test");
        let _ = pubkey;
        assert_eq!(
            run(
                root,
                &["plan-update".into(), bundle.display().to_string()],
                false
            )
            .unwrap(),
            PLAN_USAGE
        );
        assert_eq!(
            run(root, &["plan-update".into()], false).unwrap(),
            PLAN_USAGE
        );
        assert_eq!(
            run(
                root,
                &[
                    "plan-update".into(),
                    bundle.display().to_string(),
                    "--key".into()
                ],
                false
            )
            .unwrap(),
            PLAN_USAGE
        );
        assert_eq!(
            run(root, &["plan-update".into(), "--bogus".into()], false).unwrap(),
            PLAN_USAGE
        );
        // Missing bundle dir is an io error (exit 2), never READY.
        let key = bundle.join("../pubkey.hex");
        assert_eq!(
            run(
                root,
                &[
                    "plan-update".into(),
                    "/nonexistent-bundle".into(),
                    "--key".into(),
                    key.display().to_string()
                ],
                false
            )
            .unwrap(),
            PLAN_USAGE
        );
    }

    #[test]
    fn plan_manifest_oversize_and_bad_key_are_errors() {
        let (tmp, bundle, pubkey) = write_bundle(|_| {}, b"img");
        std::fs::write(
            bundle.join("manifest.json"),
            vec![b'x'; BUNDLE_MANIFEST_MAX as usize + 1],
        )
        .unwrap();
        assert!(plan_update(&bundle, &pubkey, &ready_input()).is_err());

        let (_t2, bundle2, pubkey2) = write_bundle(|_| {}, b"img");
        let bad_key = tmp.path().join("bad.hex");
        std::fs::write(&bad_key, "not-hex").unwrap();
        assert!(plan_update(&bundle2, &bad_key, &ready_input()).is_err());
        std::fs::write(&bad_key, "aabb").unwrap();
        assert!(plan_update(&bundle2, &bad_key, &ready_input()).is_err());
        let _ = pubkey2;
    }

    #[test]
    fn plan_zero_write_on_blocked_too() {
        let (tmp, bundle, pubkey) = write_bundle(|_| {}, b"img");
        std::fs::write(bundle.join("rootfs.img.zst"), b"tampered").unwrap();
        let before = tree_hashes(tmp.path());
        let out = plan_update(&bundle, &pubkey, &ready_input()).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED);
        assert_eq!(tree_hashes(tmp.path()), before);
    }

    #[test]
    fn entry_names_roundtrip() {
        assert_eq!(
            counted_entry_name(
                ENTRY_B,
                &EntryState::Counted {
                    tries_left: 3,
                    tries_done: 0
                }
            ),
            "bulba-b+3.conf"
        );
        assert_eq!(
            counted_entry_name(
                ENTRY_B,
                &EntryState::Counted {
                    tries_left: 2,
                    tries_done: 1
                }
            ),
            "bulba-b+2-1.conf"
        );
        assert_eq!(counted_entry_name(ENTRY_A, &EntryState::Good), "bulba.conf");
        assert_eq!(
            parse_entry_name("bulba+3.conf"),
            Some((
                "bulba".to_string(),
                EntryState::Counted {
                    tries_left: 3,
                    tries_done: 0
                }
            ))
        );
        assert_eq!(
            parse_entry_name("bulba+0-3.conf"),
            Some((
                "bulba".to_string(),
                EntryState::Counted {
                    tries_left: 0,
                    tries_done: 3
                }
            ))
        );
        assert_eq!(
            parse_entry_name("bulba.conf"),
            Some(("bulba".to_string(), EntryState::Good))
        );
        assert_eq!(
            parse_entry_name("bulba-recovery.conf"),
            Some(("bulba-recovery".to_string(), EntryState::Good))
        );
        assert_eq!(parse_entry_name("bulba+3"), None);
        assert_eq!(parse_entry_name("+3.conf"), None);
        assert_eq!(parse_entry_name("bulba+x.conf"), None);
        assert_eq!(parse_entry_name("bulba+3-.conf"), None);
        assert!(parse_entry_name("bulba-b+0-3.conf").unwrap().1.is_bad());
        assert!(!parse_entry_name("bulba-b+1-2.conf").unwrap().1.is_bad());
        assert!(has_bad_entry(&["bulba-b+0-3.conf".to_string()]));
        assert!(!has_bad_entry(&[
            "bulba-b+3.conf".to_string(),
            "bulba-b.conf".to_string()
        ]));
        assert!(!has_bad_entry(&[]));
    }

    #[test]
    fn boot_entry_and_loader_text() {
        assert_eq!(
            boot_entry_text('A'),
            "title BulbaOS (slot A)\nlinux /EFI/Linux/bulbaos.efi\n"
        );
        assert_eq!(
            boot_entry_text('B'),
            "title BulbaOS (slot B)\nlinux /EFI/Linux/bulbaos-b.efi\n"
        );
        assert_eq!(boot_entry_text('C'), "title BulbaOS (slot C)\n");
        assert_eq!(
            loader_conf_text('B').unwrap(),
            "default bulba-b*.conf\ntimeout 0\neditor no\n"
        );
        assert_eq!(loader_conf_text('C'), None);
        assert_eq!(default_glob('A'), Some("bulba*.conf"));
        assert_eq!(other_slot('A'), Some('B'));
        assert_eq!(other_slot('B'), Some('A'));
        assert_eq!(other_slot('C'), None);
    }

    #[test]
    fn boot_entry_writer_fixture() {
        let tmp = tempfile::tempdir().unwrap();
        let esp = tmp.path();
        write_boot_entry(esp, "bulba-b+3.conf", &boot_entry_text('B')).unwrap();
        assert_eq!(
            std::fs::read_to_string(esp.join("loader/entries/bulba-b+3.conf")).unwrap(),
            "title BulbaOS (slot B)\nlinux /EFI/Linux/bulbaos-b.efi\n"
        );
        write_loader_conf(esp, 'B').unwrap();
        assert!(std::fs::read_to_string(esp.join("loader/loader.conf"))
            .unwrap()
            .contains("default bulba-b*.conf"));
        write_boot_entry(esp, "bulba-b.conf", "good\n").unwrap();
        assert_eq!(
            boot_entries(esp, ENTRY_B).unwrap(),
            ["bulba-b+3.conf", "bulba-b.conf"]
        );
        assert_eq!(
            remove_boot_entries(esp, ENTRY_B).unwrap(),
            ["bulba-b+3.conf", "bulba-b.conf"]
        );
        assert!(boot_entries(esp, ENTRY_B).unwrap().is_empty());

        // Slot A entries are a different id and stay untouched.
        write_boot_entry(esp, "bulba+3.conf", "a\n").unwrap();
        assert_eq!(
            remove_boot_entries(esp, ENTRY_B).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(boot_entries(esp, ENTRY_A).unwrap(), ["bulba+3.conf"]);

        // A missing entries directory is empty, not an error; traversal refused.
        let empty = tempfile::tempdir().unwrap();
        assert!(boot_entries(empty.path(), ENTRY_B).unwrap().is_empty());
        assert!(write_boot_entry(esp, "../evil.conf", "x").is_err());
    }

    #[test]
    fn rotation_plans_are_pure_and_ordered() {
        let plan = confirm_plan("@snapshots/prev-1700000000");
        assert_eq!(
            plan[0],
            SlotOp::RenameSubvol {
                from: "@root".into(),
                to: "@snapshots/prev-1700000000".into()
            }
        );
        assert_eq!(
            plan[1],
            SlotOp::RenameSubvol {
                from: "@root-next".into(),
                to: "@root".into()
            }
        );
        assert!(plan
            .iter()
            .any(|op| matches!(op, SlotOp::RemoveEntries { id } if id == ENTRY_B)));
        assert!(plan
            .iter()
            .any(|op| matches!(op, SlotOp::SetDefault { slot: 'A' })));

        let pending = rollback_plan(&RollbackSource::PendingNext, 42);
        assert_eq!(
            pending[0],
            SlotOp::RenameSubvol {
                from: "@root-next".into(),
                to: "@snapshots/failed-42".into()
            }
        );

        let prev = rollback_plan(
            &RollbackSource::PreviousSnapshot("@snapshots/prev-7".into()),
            42,
        );
        assert_eq!(
            prev[0],
            SlotOp::RenameSubvol {
                from: "@root".into(),
                to: "@snapshots/reverted-42".into()
            }
        );
        assert_eq!(
            prev[1],
            SlotOp::RenameSubvol {
                from: "@snapshots/prev-7".into(),
                to: "@root".into()
            }
        );

        // Renames happen before entry changes in every plan.
        for plan in [confirm_plan("@snapshots/prev-1"), pending, prev] {
            let last_rename = plan
                .iter()
                .rposition(|op| matches!(op, SlotOp::RenameSubvol { .. }))
                .unwrap();
            let first_entry = plan
                .iter()
                .position(|op| {
                    matches!(
                        op,
                        SlotOp::RemoveEntries { .. }
                            | SlotOp::WriteEntry { .. }
                            | SlotOp::SetDefault { .. }
                    )
                })
                .unwrap();
            assert!(last_rename < first_entry);
        }
    }

    #[test]
    fn rotation_journal_roundtrip_and_recovery() {
        assert_eq!(parse_ab_state(""), AbState::Idle);
        assert_eq!(
            parse_ab_state("garbage\n"),
            AbState::Broken {
                line: "garbage".into()
            }
        );
        assert_eq!(parse_ab_state("pending\n"), AbState::Pending);
        assert_eq!(
            parse_ab_state("rotating @snapshots/prev-7\n"),
            AbState::Rotating {
                prev: "@snapshots/prev-7".into()
            }
        );
        assert_eq!(
            parse_ab_state("confirmed @snapshots/prev-7\n"),
            AbState::Confirmed {
                prev: "@snapshots/prev-7".into()
            }
        );
        // Foreign or traversal paths are reported, never trusted as Idle.
        assert_eq!(
            parse_ab_state("confirmed ../../etc\n"),
            AbState::Broken {
                line: "confirmed ../../etc".into()
            }
        );
        assert_eq!(
            parse_ab_state("confirmed @home/x\n"),
            AbState::Broken {
                line: "confirmed @home/x".into()
            }
        );
        for state in [
            AbState::Idle,
            AbState::Pending,
            AbState::Rotating {
                prev: "@snapshots/prev-1".into(),
            },
            AbState::Confirmed {
                prev: "@snapshots/prev-1".into(),
            },
            AbState::Restoring {
                prev: "@snapshots/prev-1".into(),
            },
            AbState::Broken {
                line: "garbage".into(),
            },
        ] {
            assert_eq!(parse_ab_state(&render_ab_state(&state)), state);
        }

        // Power cut after the first rename: promote and remember the snapshot.
        let rec = recover_ab_state(
            &AbState::Rotating {
                prev: "@snapshots/prev-7".into(),
            },
            false,
            true,
            true,
        );
        assert!(rec.promote_next);
        assert_eq!(
            rec.state,
            AbState::Confirmed {
                prev: "@snapshots/prev-7".into()
            }
        );
        // Power cut before any rename: the candidate is still pending.
        let rec = recover_ab_state(
            &AbState::Rotating {
                prev: "@snapshots/prev-7".into(),
            },
            true,
            true,
            false,
        );
        assert!(!rec.promote_next);
        assert_eq!(rec.state, AbState::Pending);
        // Renames done but the journal write was lost.
        let rec = recover_ab_state(
            &AbState::Rotating {
                prev: "@snapshots/prev-7".into(),
            },
            true,
            false,
            true,
        );
        assert_eq!(
            rec.state,
            AbState::Confirmed {
                prev: "@snapshots/prev-7".into()
            }
        );
        // A stale pending state with no candidate is cleared.
        assert_eq!(
            recover_ab_state(&AbState::Pending, true, false, false).state,
            AbState::Idle
        );

        // Interrupted rollback after the first rename: finish by restoring.
        let rec = recover_ab_state(
            &AbState::Restoring {
                prev: "@snapshots/prev-7".into(),
            },
            false,
            false,
            true,
        );
        assert!(rec.promote_prev);
        assert_eq!(rec.state, AbState::Idle);
        // Kill between the journal write and the first rename: @root is
        // still the old slot and the snapshot is intact. Reset to Confirmed
        // so `bulb os rollback` retries the restore instead of dead-ending.
        let prev = "@snapshots/prev-7".to_string();
        let rec = recover_ab_state(
            &AbState::Restoring { prev: prev.clone() },
            true,
            false,
            true,
        );
        assert!(!rec.promote_prev);
        assert_eq!(rec.state, AbState::Confirmed { prev: prev.clone() });
        // The retry now has a source and the next recovery pass is stable.
        assert_eq!(
            rollback_source(&rec.state, false, true),
            Ok(Some(RollbackSource::PreviousSnapshot(prev.clone())))
        );
        let retry = recover_ab_state(&rec.state, true, false, true);
        assert_eq!(retry.state, rec.state);
        assert!(!retry.broken);
        // A stale @root-next does not change that decision.
        assert_eq!(
            recover_ab_state(&AbState::Restoring { prev: prev.clone() }, true, true, true).state,
            AbState::Confirmed { prev: prev.clone() }
        );
        // Restore completed but the journal was not cleared.
        let rec = recover_ab_state(
            &AbState::Restoring {
                prev: "@snapshots/prev-7".into(),
            },
            true,
            false,
            false,
        );
        assert_eq!(rec.state, AbState::Idle);

        // Missing both roots is broken, never silently consistent.
        assert!(recover_ab_state(&AbState::Idle, false, false, false).broken);
        assert!(
            recover_ab_state(
                &AbState::Confirmed {
                    prev: "@snapshots/prev-7".into()
                },
                false,
                false,
                true
            )
            .broken
        );
        // A corrupt journal is always reported, never promoted from.
        for bits in 0..8u8 {
            let rec = recover_ab_state(
                &AbState::Broken {
                    line: "garbage".into(),
                },
                bits & 1 != 0,
                bits & 2 != 0,
                bits & 4 != 0,
            );
            assert!(rec.broken);
            assert!(!rec.promote_next && !rec.promote_prev);
        }
    }

    #[test]
    fn corrupt_journal_inputs_from_the_v2_harness_are_broken() {
        // Every input printed by the v2 harness: valid lines keep their
        // state, corrupt/foreign text is Broken with the raw first line.
        let cases: [(&str, AbState); 11] = [
            ("", AbState::Idle),
            (
                "garbage\n",
                AbState::Broken {
                    line: "garbage".into(),
                },
            ),
            (
                "{\"state\": \"rotating\"}\n",
                AbState::Broken {
                    line: "{\"state\": \"rotating\"}".into(),
                },
            ),
            (
                "rotating\n",
                AbState::Broken {
                    line: "rotating".into(),
                },
            ),
            (
                "rotating ../../etc\n",
                AbState::Broken {
                    line: "rotating ../../etc".into(),
                },
            ),
            (
                "rotating @snapshots/prev-1 extra\n",
                AbState::Broken {
                    line: "rotating @snapshots/prev-1 extra".into(),
                },
            ),
            (
                "rotating @snapshots/prev-1\nconfirmed @snapshots/prev-2\n",
                AbState::Rotating {
                    prev: "@snapshots/prev-1".into(),
                },
            ),
            (
                "PENDING\n",
                AbState::Broken {
                    line: "PENDING".into(),
                },
            ),
            ("pending\n", AbState::Pending),
            (
                "restoring @snapshots/prev-9\n",
                AbState::Restoring {
                    prev: "@snapshots/prev-9".into(),
                },
            ),
            (
                "confirmed @home/x\n",
                AbState::Broken {
                    line: "confirmed @home/x".into(),
                },
            ),
        ];
        for (text, want) in cases {
            assert_eq!(parse_ab_state(text), want, "input {text:?}");
        }
    }

    #[test]
    fn recovery_decides_every_journal_state() {
        let prev = "@snapshots/prev-7".to_string();
        // Idle: promote a stray candidate, report a missing root, else stable.
        assert!(recover_ab_state(&AbState::Idle, false, true, false).promote_next);
        assert!(recover_ab_state(&AbState::Idle, false, false, false).broken);
        assert_eq!(
            recover_ab_state(&AbState::Idle, true, true, false).state,
            AbState::Idle
        );
        // Pending: promote the candidate, clear when it is gone, broken with neither.
        assert!(recover_ab_state(&AbState::Pending, false, true, false).promote_next);
        assert_eq!(
            recover_ab_state(&AbState::Pending, true, false, false).state,
            AbState::Idle
        );
        assert!(recover_ab_state(&AbState::Pending, false, false, false).broken);
        // Rotating: promote after the first rename, stay pending before it,
        // confirm when the renames finished, broken with neither root.
        assert!(
            recover_ab_state(&AbState::Rotating { prev: prev.clone() }, false, true, true)
                .promote_next
        );
        assert_eq!(
            recover_ab_state(&AbState::Rotating { prev: prev.clone() }, true, true, false).state,
            AbState::Pending
        );
        assert_eq!(
            recover_ab_state(&AbState::Rotating { prev: prev.clone() }, true, false, true).state,
            AbState::Confirmed { prev: prev.clone() }
        );
        assert!(
            recover_ab_state(
                &AbState::Rotating { prev: prev.clone() },
                false,
                false,
                false
            )
            .broken
        );
        // Confirmed: promote a lost root, broken when nothing is left, else stable.
        assert!(
            recover_ab_state(
                &AbState::Confirmed { prev: prev.clone() },
                false,
                true,
                false
            )
            .promote_next
        );
        assert!(
            recover_ab_state(
                &AbState::Confirmed { prev: prev.clone() },
                false,
                false,
                false
            )
            .broken
        );
        assert_eq!(
            recover_ab_state(&AbState::Confirmed { prev }, true, false, false).state,
            AbState::Confirmed {
                prev: "@snapshots/prev-7".into()
            }
        );
    }

    #[test]
    fn recovery_matrix_has_no_restoring_dead_end() {
        let prev = "@snapshots/prev-1".to_string();
        for bits in 0..8u8 {
            let (root, next, prev_exists) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let state = AbState::Restoring { prev: prev.clone() };
            let rec = recover_ab_state(&state, root, next, prev_exists);
            let stuck = rec.state == state && !rec.promote_next && !rec.promote_prev && !rec.broken;
            assert!(
                !stuck,
                "Restoring root={root} next={next} prev={prev_exists} made no progress"
            );
        }
    }

    #[test]
    fn rollback_plan_from_restoring_predicts_the_restore_retry() {
        let prev = "@snapshots/prev-7".to_string();
        // Kill between write_state(Restoring) and the first rename: @root and
        // the journaled snapshot are both still there, with or without a
        // stale @root-next from an earlier update.
        for stale_next in [false, true] {
            let mut subvols = vec![SLOT_A_SUBVOL.to_string(), prev.clone()];
            if stale_next {
                subvols.push(SLOT_B_SUBVOL.to_string());
            }
            let journal = AbState::Restoring { prev: prev.clone() };
            let (state, after) = rollback_view(&journal, &subvols).unwrap();
            assert_eq!(
                state,
                AbState::Confirmed { prev: prev.clone() },
                "stale_next={stale_next}"
            );

            // --plan must report the restore apply takes: never PendingNext
            // (parking @root-next) and never "nothing to roll back".
            let has_next = after.iter().any(|s| s == SLOT_B_SUBVOL);
            let prev_exists = after.iter().any(|s| s == &prev);
            let source = rollback_source(&state, has_next, prev_exists).unwrap();
            assert_eq!(
                source,
                Some(RollbackSource::PreviousSnapshot(prev.clone())),
                "stale_next={stale_next}"
            );
            let plan = rollback_plan(&source.unwrap(), 1000);
            assert!(
                plan.contains(&SlotOp::RenameSubvol {
                    from: prev.clone(),
                    to: SLOT_A_SUBVOL.to_string(),
                }),
                "{plan:?}"
            );
            assert!(
                !plan.iter().any(|op| matches!(
                    op,
                    SlotOp::RenameSubvol { from, .. } if from == SLOT_B_SUBVOL
                )),
                "{plan:?}"
            );
        }

        // The same view follows the renames apply's reconcile would do: a
        // lone @root-next is promoted, so --plan must not park it.
        let (state, after) =
            rollback_view(&AbState::Pending, &[SLOT_B_SUBVOL.to_string()]).unwrap();
        assert_eq!(state, AbState::Pending);
        assert!(after.iter().any(|s| s == SLOT_A_SUBVOL));
        let has_next = after.iter().any(|s| s == SLOT_B_SUBVOL);
        assert_eq!(rollback_source(&state, has_next, false), Ok(None));
        // After the first restore rename, the snapshot is already @root:
        // the retry view is Idle, not a stale PreviousSnapshot.
        let (state, after) = rollback_view(
            &AbState::Restoring { prev: prev.clone() },
            std::slice::from_ref(&prev),
        )
        .unwrap();
        assert_eq!(state, AbState::Idle);
        assert!(after.iter().any(|s| s == SLOT_A_SUBVOL));
        assert!(!after.iter().any(|s| s == &prev));
    }

    #[test]
    fn root_mount_and_esp_detection() {
        let mounts = "/dev/nvme0n1p3 / btrfs rw,relatime,subvol=/@root 0 0\n\
            /dev/nvme0n1p3 /home btrfs rw,subvol=/@home 0 0\n\
            /dev/nvme0n1p1 /boot/efi vfat rw 0 0\n";
        assert_eq!(
            root_btrfs_mount(mounts),
            Some(("/dev/nvme0n1p3".to_string(), "@root".to_string()))
        );
        assert_eq!(
            mountpoint_of(mounts, "/boot/efi").as_deref(),
            Some("/boot/efi")
        );
        assert_eq!(mountpoint_of(mounts, "/boot"), None);
        assert_eq!(root_btrfs_mount("overlay / overlay rw 0 0\n"), None);
        assert_eq!(
            root_btrfs_mount("/dev/sda2 / btrfs rw,subvol=/@root-next 0 0\n"),
            Some(("/dev/sda2".to_string(), "@root-next".to_string()))
        );
    }

    #[test]
    fn image_kind_detection_and_unpack() {
        assert_eq!(rootfs_image_kind(b"hsqs...."), RootfsImageKind::Squashfs);
        let mut tar_head = vec![0u8; 512];
        tar_head[257..262].copy_from_slice(b"ustar");
        assert_eq!(rootfs_image_kind(&tar_head), RootfsImageKind::Tar);
        assert_eq!(rootfs_image_kind(b"nope"), RootfsImageKind::Unknown);

        let tmp = tempfile::tempdir().unwrap();
        let image = tmp.path().join("rootfs.tar");
        let data = b"NAME=BulbaOS\n";
        {
            let mut builder = tar::Builder::new(std::fs::File::create(&image).unwrap());
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_entry_type(tar::EntryType::Regular);
            builder
                .append_data(&mut header, "etc/os-release", &data[..])
                .unwrap();
            builder.finish().unwrap();
        }
        let dest = tmp.path().join("slot");
        std::fs::create_dir_all(&dest).unwrap();
        assert_eq!(unpack_rootfs(&image, &dest).unwrap(), RootfsImageKind::Tar);
        assert_eq!(
            std::fs::read_to_string(dest.join("etc/os-release")).unwrap(),
            "NAME=BulbaOS\n"
        );
        // A plain tar is measured exactly from its entry sizes.
        let (need, how) = image_required_space(&image, std::fs::metadata(&image).unwrap().len());
        assert_eq!(need, data.len() as u64);
        assert!(how.contains("tar"), "{how}");

        let zst = tmp.path().join("rootfs.tar.zst");
        {
            let out = std::fs::File::create(&zst).unwrap();
            let mut encoder = zstd::stream::write::Encoder::new(out, 3).unwrap();
            std::io::copy(&mut std::fs::File::open(&image).unwrap(), &mut encoder).unwrap();
            encoder.finish().unwrap();
        }
        let dest2 = tmp.path().join("slot2");
        std::fs::create_dir_all(&dest2).unwrap();
        assert_eq!(unpack_rootfs(&zst, &dest2).unwrap(), RootfsImageKind::Tar);
        assert!(dest2.join("etc/os-release").is_file());

        let junk = tmp.path().join("junk.bin");
        std::fs::write(&junk, b"not a rootfs image at all").unwrap();
        let dest3 = tmp.path().join("slot3");
        std::fs::create_dir_all(&dest3).unwrap();
        assert!(unpack_rootfs(&junk, &dest3).is_err());
        assert_eq!(std::fs::read_dir(&dest3).unwrap().count(), 0);
    }

    #[test]
    fn fstab_root_subvol_stripped() {
        let text = "# comment\nPARTUUID=p / btrfs rw,subvol=@root,noatime 0 0\nPARTUUID=p /home btrfs rw,subvol=@home 0 0\n";
        let (out, changed) = strip_root_subvol(text);
        assert!(changed);
        assert!(out.contains("PARTUUID=p / btrfs rw,noatime 0 0"), "{out}");
        assert!(out.contains("/home btrfs rw,subvol=@home"), "{out}");
        assert!(out.contains("# comment"), "{out}");

        let (same, changed) = strip_root_subvol("PARTUUID=p / btrfs rw 0 0\n");
        assert!(!changed);
        assert_eq!(same, "PARTUUID=p / btrfs rw 0 0\n");
    }

    #[test]
    fn update_dry_run_writes_nothing() {
        let (tmp, bundle, pubkey) = write_bundle(|_| {}, b"rootfs-image-bytes");
        let root = tmp.path().join("root");
        std::fs::create_dir_all(root.join("proc")).unwrap();
        std::fs::write(root.join("proc/cmdline"), CMDLINE_A).unwrap();
        let before = tree_hashes(tmp.path());
        let out = update(&root, &bundle, &pubkey, true).unwrap();
        assert_eq!(out.code, PLAN_READY, "{}", out.text);
        assert!(out.text.contains("planned only"), "{}", out.text);
        assert!(out.text.contains("bulba-b+3.conf"), "{}", out.text);
        assert_eq!(tree_hashes(tmp.path()), before);
    }

    #[test]
    fn update_refuses_to_clobber_the_running_slot() {
        // Running from slot B while the bundle targets A: the apply
        // foundation writes @root-next only, so it must refuse instead of
        // deleting the running root.
        let (tmp, bundle, pubkey) = write_bundle(|m| m.target_slot = "A".to_string(), b"img");
        let root = tmp.path().join("root");
        std::fs::create_dir_all(root.join("proc")).unwrap();
        std::fs::write(
            root.join("proc/cmdline"),
            "root=LABEL=BULBAOS-A rootflags=subvol=@root-next rw",
        )
        .unwrap();
        let out = update(&root, &bundle, &pubkey, true).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED, "{}", out.text);
        assert!(
            out.text.contains("writes slot B from slot A only"),
            "{}",
            out.text
        );
    }

    #[test]
    fn confirm_plan_from_a_reads_the_pending_b_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        std::fs::create_dir_all(root.join("proc")).unwrap();
        std::fs::write(root.join("proc/cmdline"), CMDLINE_A).unwrap();
        std::fs::write(
            root.join("proc/mounts"),
            "/dev/sda2 / btrfs rw,subvol=/@root 0 0\n/dev/sda1 /boot/efi vfat rw 0 0\n",
        )
        .unwrap();
        let esp = root.join("boot/efi");
        std::fs::create_dir_all(esp.join("loader/entries")).unwrap();

        // No candidate entry: the dry run plans the A entry and writes nothing.
        let before = tree_hashes(&root);
        let out = confirm(&root, true).unwrap();
        assert_eq!(out.code, PLAN_READY, "{}", out.text);
        assert!(out.text.contains("marking it good"), "{}", out.text);
        assert_eq!(tree_hashes(&root), before);

        // A pending B entry makes --plan refuse exactly like apply would,
        // after reading (never modifying) the ESP.
        std::fs::write(esp.join("loader/entries/bulba-b+3.conf"), "title b\n").unwrap();
        let before = tree_hashes(&root);
        let out = confirm(&root, true).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED, "{}", out.text);
        assert!(out.text.contains("slot B entry is pending"), "{}", out.text);
        assert!(out.text.contains("bulba-b+3.conf"), "{}", out.text);
        assert_eq!(tree_hashes(&root), before);
    }

    #[test]
    fn free_space_uses_unpacked_size_not_the_compressed_image() {
        // The v2 harness case: an 8 MiB payload compressed to a few hundred
        // bytes must not be planned READY on a 64 KiB filesystem.
        let payload = vec![0u8; 8 * 1024 * 1024];
        let compressed = zstd::stream::encode_all(&payload[..], 3).unwrap();
        assert!(compressed.len() < 4096, "{} bytes", compressed.len());
        let (_tmp, bundle, pubkey) = write_bundle(|_| {}, &compressed);

        let mut input = ready_input();
        input.free_bytes = Some(64 * 1024);
        let out = plan_update(&bundle, &pubkey, &input).unwrap();
        assert_eq!(out.code, PLAN_BLOCKED, "{}", out.text);
        assert!(
            out.blocked_reasons.iter().any(|r| r.contains("free-space")),
            "{}",
            out.text
        );
        assert!(
            out.text.contains("measured zstd payload size"),
            "{}",
            out.text
        );

        // Enough room for the unpacked payload is READY again.
        let mut input = ready_input();
        input.free_bytes = Some(16 * 1024 * 1024);
        let out = plan_update(&bundle, &pubkey, &input).unwrap();
        assert_eq!(out.code, PLAN_READY, "{}", out.text);
    }

    #[test]
    fn space_blocked_plan_is_reclaimed_before_refusing() {
        // A partial update left snapshots behind and the disk is nearly full.
        let payload = vec![0u8; 8 * 1024 * 1024];
        let compressed = zstd::stream::encode_all(&payload[..], 3).unwrap();
        let (_tmp, bundle, pubkey) = write_bundle(|_| {}, &compressed);
        let mut input = ready_input();
        input.free_bytes = Some(64 * 1024);
        let blocked = plan_update(&bundle, &pubkey, &input).unwrap();
        assert_eq!(blocked.code, PLAN_BLOCKED);
        assert!(space_blocked_only(&blocked), "{}", blocked.text);

        // Only a free-space block is reclaimable; the prune keeps the newest
        // two per family and drops the older failed-*/reverted-* snapshots.
        let snapshots: Vec<String> = [
            "@snapshots/failed-1",
            "@snapshots/failed-2",
            "@snapshots/failed-3",
            "@snapshots/reverted-1",
            "@snapshots/reverted-2",
            "@snapshots/reverted-3",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            snapshots_to_prune(&snapshots, None),
            vec![
                "@snapshots/failed-1".to_string(),
                "@snapshots/reverted-1".to_string(),
            ]
        );

        // After the prune frees the space the same plan is READY.
        input.free_bytes = Some(16 * 1024 * 1024);
        let after = plan_update(&bundle, &pubkey, &input).unwrap();
        assert_eq!(after.code, PLAN_READY, "{}", after.text);

        // A block for another reason is final: no prune is attempted for it.
        let mut input = ready_input();
        input.bulb_version = "0.0.1".to_string();
        let blocked = plan_update(&bundle, &pubkey, &input).unwrap();
        assert_eq!(blocked.code, PLAN_BLOCKED);
        assert!(!space_blocked_only(&blocked), "{}", blocked.text);
    }

    #[test]
    fn squashfs_listing_sums_entry_sizes() {
        let listing = "drwxr-xr-x root/root              339 2026-11-25 23:25 squashfs-root\n\
            -rw-r--r-- root/root             5000 2026-11-25 19:17 squashfs-root/a\n\
            lrwxrwxrwx root/root                7 2026-11-25 19:17 squashfs-root/b -> a\n\
            crw-rw-rw- root/root              1,  3 2026-11-25 19:17 squashfs-root/null\n";
        // 339, 7 and the device node round to one 4 KiB block; 5000 to two.
        assert_eq!(parse_unsquashfs_listing(listing), Some(4096 * 3 + 8192));
        assert_eq!(parse_unsquashfs_listing("not a listing\n"), None);
        assert_eq!(parse_unsquashfs_listing(""), None);
    }

    #[test]
    fn wrapped_squashfs_space_uses_the_documented_factor() {
        let tmp = tempfile::tempdir().unwrap();
        let image = tmp.path().join("rootfs.img.zst");
        let mut payload = b"hsqs".to_vec();
        payload.resize(4096, 0);
        let compressed = zstd::stream::encode_all(&payload[..], 3).unwrap();
        std::fs::write(&image, &compressed).unwrap();
        let (need, how) = image_required_space(&image, compressed.len() as u64);
        // A wrapped squashfs cannot be listed, so the factor is explicit.
        assert_eq!(need, payload.len() as u64 * IMAGE_SPACE_FACTOR);
        assert!(how.contains("squashfs"), "{how}");
    }

    #[test]
    fn snapshots_are_pruned_to_two_per_family_plus_the_current_marker() {
        let snapshots: Vec<String> = [
            "@snapshots/prev-1",
            "@snapshots/prev-2",
            "@snapshots/prev-3",
            "@snapshots/prev-4",
            "@snapshots/prev-5",
            "@snapshots/reverted-1",
            "@snapshots/reverted-2",
            "@snapshots/reverted-3",
            "@snapshots/failed-1",
            "@snapshots/manual",
            "@snapshots/prev-9/nested",
            "@home",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        // Newest two of each family survive, unrelated subvolumes never move.
        assert_eq!(
            snapshots_to_prune(&snapshots, None),
            vec![
                "@snapshots/prev-1".to_string(),
                "@snapshots/prev-2".to_string(),
                "@snapshots/prev-3".to_string(),
                "@snapshots/reverted-1".to_string(),
            ]
        );
        // The journaled marker is kept even when it is not the newest.
        assert_eq!(
            snapshots_to_prune(&snapshots, Some("@snapshots/prev-1")),
            vec![
                "@snapshots/prev-2".to_string(),
                "@snapshots/prev-3".to_string(),
                "@snapshots/reverted-1".to_string(),
            ]
        );
        assert!(snapshots_to_prune(&[], None).is_empty());
    }

    #[test]
    fn rollback_prune_keeps_the_just_parked_marker() {
        // rollback parks @root-next as failed-<ts> (or @root as reverted-<ts>)
        // and then prunes: what it just created is the newest of its family,
        // so it survives while older snapshots reclaim their space.
        let snapshots: Vec<String> = [
            "@snapshots/failed-1700001000",
            "@snapshots/failed-1700000900",
            "@snapshots/failed-1700000800",
            "@snapshots/reverted-1700001000",
            "@snapshots/reverted-1700000900",
            "@snapshots/reverted-1700000800",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let doomed = snapshots_to_prune(&snapshots, None);
        assert_eq!(doomed.len(), 2, "{doomed:?}");
        assert!(
            !doomed.contains(&"@snapshots/failed-1700001000".to_string())
                && !doomed.contains(&"@snapshots/reverted-1700001000".to_string()),
            "{doomed:?}"
        );
        // A journaled marker older than the newest two is kept as well.
        let doomed = snapshots_to_prune(&snapshots, Some("@snapshots/failed-1700000800"));
        assert!(
            !doomed.contains(&"@snapshots/failed-1700000800".to_string()),
            "{doomed:?}"
        );
    }

    #[test]
    fn slot_lock_is_exclusive_and_reports_contention() {
        let tmp = tempfile::tempdir().unwrap();
        let first = AbLock::acquire(tmp.path()).unwrap();
        let err = AbLock::acquire(tmp.path()).unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("another bulb os operation is running"),
            "{msg}"
        );
        drop(first);
        let second = AbLock::acquire(tmp.path()).unwrap();
        drop(second);
        assert!(tmp.path().join(format!("{AB_STATE_FILE}.lock")).is_file());
    }
}
