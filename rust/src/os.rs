//! Read-only OS status (`bulb os status`).
//!
//! Design: `docs/AB-UPDATES.md` (A/B slots `@root` / `@root-next` on one
//! btrfs partition; `systemd-sysupdate` rejected as experimental). The
//! installer currently creates a single `BULBAOS-A` partition with
//! `@root`, `@home`, `@var`, `@snapshots` subvolumes, so slot B normally
//! reports absent until `bulb os update` lands (TASKS E15).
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
//! flow above (E15-full, which writes the inactive slot, comes later):
//! it verifies a signed offline bundle and prints a numbered plan with
//! a READY/BLOCKED verdict. It writes nothing anywhere.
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
use std::io::Read as _;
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
                if size != manifest.image_size {
                    reasons.push(format!(
                        "image: size mismatch (manifest {} bytes, actual {size} bytes)",
                        manifest.image_size
                    ));
                }
                if crate::pkg::valid_blake3(&manifest.image_blake3)
                    && !hash.eq_ignore_ascii_case(&manifest.image_blake3)
                {
                    reasons.push(format!(
                        "image: BLAKE3 mismatch (manifest {}, actual {hash})",
                        manifest.image_blake3
                    ));
                }
            }
        }
    }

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
            if manifest.image_size > 0 && free < manifest.image_size {
                reasons.push(format!(
                    "free-space: {free} bytes available, image needs {} bytes",
                    manifest.image_size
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
    let free_desc = input
        .free_bytes
        .map(|n| format!("{n} bytes"))
        .unwrap_or_else(|| "unknown".to_string());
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
        "  4. check free space on root filesystem >= image size".to_string(),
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
    let current_slot = std::fs::read_to_string(root.join("proc/cmdline"))
        .ok()
        .as_deref()
        .and_then(current_slot_from_cmdline)
        .or_else(|| {
            std::fs::read_to_string(root.join("proc/mounts"))
                .ok()
                .as_deref()
                .and_then(current_slot_from_mounts)
        });
    let input = PlanInput {
        current_slot,
        free_bytes: free_bytes_on(root),
        bulb_version: crate::VERSION.to_string(),
    };
    plan_update(bundle, key_path, &input)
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

/// Returns the process exit code: 0 for status/READY/help, 1 BLOCKED,
/// 2 usage/io/parse errors from `plan-update` (printed to stderr).
pub fn run(root: &Path, args: &[String]) -> Result<i32> {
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
        Some("--help" | "-h") => {
            println!(
                "usage: bulb os [status]\nRead-only A/B slot status (os alone = status).\n{PLAN_UPDATE_USAGE}"
            );
            Ok(PLAN_READY)
        }
        _ => bail!(
            "usage: bulb os status | bulb os plan-update <bundle-dir> --key <pubkey-hex-file>"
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
            run(root, &["plan-update".into(), bundle.display().to_string()]).unwrap(),
            PLAN_USAGE
        );
        assert_eq!(run(root, &["plan-update".into()]).unwrap(), PLAN_USAGE);
        assert_eq!(
            run(
                root,
                &[
                    "plan-update".into(),
                    bundle.display().to_string(),
                    "--key".into()
                ]
            )
            .unwrap(),
            PLAN_USAGE
        );
        assert_eq!(
            run(root, &["plan-update".into(), "--bogus".into()]).unwrap(),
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
                ]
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
}
