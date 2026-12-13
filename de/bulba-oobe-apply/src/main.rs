#[allow(dead_code)]
#[path = "../../bulba-oobe/src/i18n.rs"]
mod i18n;
#[path = "../../bulba-oobe/src/validation.rs"]
mod validation;

use i18n::{Key, Language};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use validation::{
    valid_full_name, valid_hostname, valid_password, valid_username, validate_timezone,
};

// On-disk contract shared with de/bulba-oobe/src/lib.rs (writes the
// request, polls the done marker, reads the error marker) and
// installer/bulba-install.sh (seeds OOBE mode). Keep the names in sync:
//   /var/lib/bulba/oobe-request.json  UI writes; this helper unlinks it before parsing
//   /etc/bulba/oobe-pending          installer touches; this helper removes it on success
//   /etc/bulba/oobe-account          placeholder claimed by this helper; removed on success
//   /etc/bulba/oobe-done             this helper writes; UI and bulba-session poll it
//   /etc/bulba/oobe-error            this helper writes on failure; the UI reads it
// The old /var/lib/bulba/oobe-done location is legacy and read by nothing.
const REQUEST_PATH: &str = "/var/lib/bulba/oobe-request.json";
const PENDING_PATH: &str = "/etc/bulba/oobe-pending";
const ACCOUNT_PATH: &str = "/etc/bulba/oobe-account";
const DONE_PATH: &str = "/etc/bulba/oobe-done";
const ERROR_PATH: &str = "/etc/bulba/oobe-error";
const LOCALTIME_TMP: &str = "/etc/.localtime.oobe";

fn field<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name).and_then(Value::as_str)
}

fn run<I, S>(args: I, language: Language) -> Result<(), String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect();
    let output = Command::new(&args[0])
        .args(&args[1..])
        .output()
        .map_err(|error| language.format(Key::CouldNotRun, &[&args[0], &error]))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if !stderr.trim().is_empty() {
        stderr.trim()
    } else if !stdout.trim().is_empty() {
        stdout.trim()
    } else {
        language.text(Key::NoDiagnosticOutput)
    };
    Err(language.format(
        Key::CommandFailed,
        &[
            &args[0],
            &args[1..].join(" "),
            &exit_status(output.status, language),
            &detail,
        ],
    ))
}

fn exit_status(status: std::process::ExitStatus, language: Language) -> String {
    status.code().map_or_else(
        || language.text(Key::TerminatedBySignal).into(),
        |code| language.format(Key::ExitStatus, &[&code]),
    )
}

fn entry_exists(path: &str, name: &str) -> io::Result<bool> {
    Ok(fs::read_to_string(path)?
        .lines()
        .any(|line| line.split_once(':').is_some_and(|(entry, _)| entry == name)))
}

fn validate_account_availability(
    username: &str,
    account_exists: bool,
    claimed: bool,
    group_exists: bool,
    language: Language,
) -> Result<(), String> {
    if account_exists {
        if username != "bulba" && !claimed {
            return Err(language.text(Key::UsernameExists).into());
        }
    } else if group_exists {
        return Err(language.text(Key::UsernameGroupConflict).into());
    }
    Ok(())
}

fn load_request(path: &Path, language: Language) -> Result<Value, Box<dyn std::error::Error>> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .inspect_err(|_| {
            let _ = fs::remove_file(path);
        })?;
    let metadata = file.metadata()?;
    if !metadata.file_type().is_file() || metadata.len() > 64 * 1024 {
        let _ = fs::remove_file(path);
        return Err(language.text(Key::RequestInvalid).into());
    }
    let mut raw = Vec::with_capacity(metadata.len() as usize);
    file.take(64 * 1024 + 1).read_to_end(&mut raw)?;
    fs::remove_file(path)
        .map_err(|error| language.format(Key::CouldNotRemoveRequest, &[&path.display(), &error]))?;
    Ok(serde_json::from_slice(&raw)?)
}

fn replace_symlink(link: &Path, target: &Path, temporary: &Path) -> io::Result<()> {
    let _ = fs::remove_file(temporary);
    let result =
        std::os::unix::fs::symlink(target, temporary).and_then(|()| fs::rename(temporary, link));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn complete(done: &Path, account: &Path, pending: &Path) -> io::Result<()> {
    fs::write(done, "done\n")?;
    let _ = fs::remove_file(account);
    let _ = fs::remove_file(pending);
    Ok(())
}

fn select_hostname(
    requested: Option<&str>,
    installed: &str,
    language: Language,
) -> Result<String, String> {
    let hostname = requested.unwrap_or(installed.trim());
    if !valid_hostname(hostname) {
        return Err(language.text(Key::InvalidHostname).into());
    }
    Ok(hostname.to_string())
}

fn useradd_args(username: &str, full_name: &str, home: &str) -> Vec<String> {
    [
        "useradd",
        "-m",
        "-U",
        "-d",
        home,
        "-K",
        "HOME_MODE=0700",
        "-c",
        full_name,
        "-s",
        "/bin/bash",
        username,
    ]
    .map(String::from)
    .into_iter()
    .collect()
}

fn chpasswd_command() -> Command {
    let mut command = Command::new("chpasswd");
    command
        .args(["-c", "SHA512", "-s", "100000"])
        .stdin(Stdio::piped());
    command
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Err(error) = apply() {
        let _ = fs::write(ERROR_PATH, format!("{error}\n"));
        let _ = fs::set_permissions(ERROR_PATH, fs::Permissions::from_mode(0o644));
        return Err(error);
    }
    Ok(())
}

fn apply() -> Result<(), Box<dyn std::error::Error>> {
    let _ = fs::remove_file(ERROR_PATH);
    let path = PathBuf::from(env::args().nth(1).unwrap_or_else(|| REQUEST_PATH.into()));
    let fallback_language = Language::from_system_locale();
    let request = load_request(&path, fallback_language)?;
    let language = Language::from_code(field(&request, "language").unwrap_or("en"))
        .ok_or_else(|| fallback_language.text(Key::UnsupportedLanguage).to_string())?;
    let account = request
        .get("account")
        .ok_or_else(|| language.text(Key::MissingAccount).to_string())?;

    let username = field(account, "username")
        .ok_or_else(|| language.text(Key::MissingUsername).to_string())?;
    let password = field(account, "password")
        .ok_or_else(|| language.text(Key::MissingPassword).to_string())?;
    let full_name = field(account, "full_name")
        .ok_or_else(|| language.text(Key::MissingFullName).to_string())?;
    let hostname = match request.get("hostname") {
        Some(value) => {
            let hostname = value
                .as_str()
                .ok_or_else(|| language.text(Key::InvalidHostname).to_string())?;
            select_hostname(Some(hostname), "", language)?
        }
        None => {
            let installed = fs::read_to_string("/etc/hostname")?;
            select_hostname(None, &installed, language)?
        }
    };
    let timezone = field(&request, "timezone").unwrap_or("UTC");
    let keymap = field(&request, "keyboard").unwrap_or("us");

    if !valid_username(username) {
        return Err(language.text(Key::InvalidUsername).into());
    }
    if !valid_full_name(full_name) {
        return Err(language.text(Key::InvalidFullName).into());
    }
    if !valid_password(password) {
        return Err(language.text(Key::ValidationPasswordInvalid).into());
    }
    if !matches!(
        keymap,
        "us" | "ru" | "de" | "fr" | "es" | "dvorak" | "colemak"
    ) {
        return Err(language.text(Key::UnsupportedKeymap).into());
    }
    let zoneinfo = validate_timezone(timezone, language)?;

    let account_exists = entry_exists("/etc/passwd", username)?;
    let claimed = fs::read_to_string(ACCOUNT_PATH)
        .map(|value| value.trim() == username)
        .unwrap_or(false);
    let group_exists = if account_exists {
        false
    } else {
        entry_exists("/etc/group", username)?
    };
    validate_account_availability(username, account_exists, claimed, group_exists, language)?;

    let home = format!("/home/{username}");
    if account_exists {
        run(["usermod", "-c", full_name, username], language)?;
    } else {
        run(useradd_args(username, full_name, &home), language)?;
        fs::write(ACCOUNT_PATH, format!("{username}\n"))?;
    }
    run(["chmod", "0700", &home], language)?;
    for group in ["wheel", "video", "render", "audio", "input"] {
        run(["usermod", "-aG", group, username], language)?;
    }

    let mut child = chpasswd_command().spawn()?;
    let output = {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| language.text(Key::ChpasswdStdin).to_string())?;
        if let Err(error) = writeln!(stdin, "{username}:{password}") {
            let _ = child.kill();
            let _ = child.wait();
            return Err(language.format(Key::CouldNotSendPassword, &[&error]).into());
        }
        child.wait_with_output()?
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if !stderr.trim().is_empty() {
            stderr.trim()
        } else if !stdout.trim().is_empty() {
            stdout.trim()
        } else {
            language.text(Key::NoDiagnosticOutput)
        };
        return Err(language
            .format(
                Key::ChpasswdFailed,
                &[&exit_status(output.status, language), &detail],
            )
            .into());
    }

    fs::write("/etc/hostname", format!("{hostname}\n"))?;
    let hosts = fs::read_to_string("/etc/hosts")?;
    let hosts = hosts
        .lines()
        .map(|line| {
            if line.starts_with("127.0.1.1 ") {
                format!("127.0.1.1 {hostname}.localdomain {hostname}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write("/etc/hosts", format!("{hosts}\n"))?;
    fs::write("/etc/locale.conf", format!("LANG={}\n", language.locale()))?;
    fs::write("/etc/vconsole.conf", format!("KEYMAP={keymap}\n"))?;
    let (xkb_layout, xkb_variant) = match keymap {
        "dvorak" => ("us", "dvorak"),
        "colemak" => ("us", "colemak"),
        other => (other, ""),
    };
    fs::create_dir_all("/etc/bulba")?;
    fs::write(
        "/etc/bulba/keyboard.conf",
        format!("XKB_DEFAULT_LAYOUT={xkb_layout}\nXKB_DEFAULT_VARIANT={xkb_variant}\n"),
    )?;
    replace_symlink(
        Path::new("/etc/localtime"),
        &zoneinfo,
        Path::new(LOCALTIME_TMP),
    )?;
    fs::write("/etc/timezone", format!("{timezone}\n"))?;

    fs::create_dir_all("/etc/systemd/system/bulba-session.service.d")?;
    fs::write(
        "/etc/systemd/system/bulba-session.service.d/10-oobe-user.conf",
        format!(
            "[Service]\nUser={username}\nGroup={username}\nEnvironment=HOME=/home/{username}\nEnvironment=USER={username}\nEnvironment=LOGNAME={username}\n"
        ),
    )?;
    run(["systemctl", "daemon-reload"], language)?;
    complete(
        Path::new(DONE_PATH),
        Path::new(ACCOUNT_PATH),
        Path::new(PENDING_PATH),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "bulba-oobe-apply-{}-{label}.json",
            std::process::id()
        ))
    }

    fn temp_dir(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("bulba-oobe-apply-{}-{label}", std::process::id()))
    }

    #[test]
    fn account_boundaries_are_enforced() {
        assert!(valid_username("bulba"));
        assert!(valid_username("_service"));
        assert!(!valid_username("9user"));
        assert!(!valid_username("user name"));
        assert!(valid_hostname("bulba"));
        assert!(valid_hostname("host.example.local"));
        assert!(valid_hostname(&format!("{}.b", "a".repeat(62))));
        assert!(!valid_hostname(&format!("{}.b", "a".repeat(63))));
        assert!(!valid_hostname("-host"));
        assert!(!valid_hostname("host..local"));
        assert!(valid_full_name("Ada Lovelace"));
        assert!(!valid_full_name("Ada:Lovelace"));
        assert!(!valid_full_name("Ada\nLovelace"));
        assert!(valid_password("secret-pass"));
        assert!(!valid_password("short"));
        assert!(!valid_password("secret\nmore"));
        assert!(!valid_password("secret:pass"));
        assert!(!valid_password("secret\tpass"));
        assert!(!valid_password(&"a".repeat(129)));
        assert!(validate_timezone("Europe/Moscow", Language::English).is_ok());
        assert!(validate_timezone("../UTC", Language::English).is_err());
        assert!(validate_timezone("/etc/passwd", Language::English).is_err());
        assert!(validate_timezone("Etc/NotAZone", Language::English).is_err());
    }

    #[test]
    fn request_is_unlinked_before_parsing() {
        let invalid = temp_path("invalid");
        fs::write(&invalid, "{not json").unwrap();
        assert!(load_request(&invalid, Language::English).is_err());
        assert!(!invalid.exists());

        let valid = temp_path("valid");
        fs::write(&valid, "{}").unwrap();
        assert_eq!(
            load_request(&valid, Language::English).unwrap(),
            Value::Object(Default::default())
        );
        assert!(!valid.exists());
    }

    #[test]
    fn request_rejects_symlinks_and_oversized_files() {
        let target = temp_path("symlink-target");
        let link = temp_path("symlink");
        fs::write(&target, "{}").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(load_request(&link, Language::English).is_err());
        assert!(target.exists());
        assert!(!link.exists());
        fs::remove_file(target).unwrap();

        let oversized = temp_path("oversized");
        fs::write(&oversized, vec![b' '; 64 * 1024 + 1]).unwrap();
        assert!(load_request(&oversized, Language::English).is_err());
        assert!(!oversized.exists());
    }

    #[test]
    fn omitted_hostname_preserves_the_installer_value() {
        assert_eq!(
            select_hostname(None, "installer-host\n", Language::English).unwrap(),
            "installer-host"
        );
        assert_eq!(
            select_hostname(Some("oobe-host"), "installer-host\n", Language::English).unwrap(),
            "oobe-host"
        );
        assert!(select_hostname(None, "bad..hostname\n", Language::English).is_err());
    }

    #[test]
    fn entry_checks_match_whole_account_names() {
        let path = temp_path("entries");
        fs::write(
            &path,
            "ada:x:1000:1000::/home/ada:/bin/bash\nother:x:1001:1001::/home/other:/bin/bash\n",
        )
        .unwrap();
        assert!(entry_exists(path.to_str().unwrap(), "ada").unwrap());
        assert!(!entry_exists(path.to_str().unwrap(), "ad").unwrap());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn existing_private_groups_are_not_reused() {
        assert!(
            validate_account_availability("ada", false, false, false, Language::English).is_ok()
        );
        assert!(
            validate_account_availability("ada", false, false, true, Language::English).is_err()
        );
        assert!(
            validate_account_availability("ada", true, false, true, Language::English).is_err()
        );
        assert!(validate_account_availability("ada", true, true, true, Language::English).is_ok());
        assert!(
            validate_account_availability("bulba", true, false, true, Language::English).is_ok()
        );
    }

    #[test]
    fn account_commands_request_private_home_and_sha512() {
        let args = useradd_args("ada", "Ada Lovelace", "/home/ada");
        assert!(args.join(" ").contains("-K HOME_MODE=0700"));
        assert!(args.join(" ").contains("-d /home/ada"));
        let hash_args = chpasswd_command()
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(hash_args, ["-c", "SHA512", "-s", "100000"]);
    }

    #[test]
    fn marker_paths_match_the_oobe_contract() {
        assert_eq!(REQUEST_PATH, "/var/lib/bulba/oobe-request.json");
        assert_eq!(PENDING_PATH, "/etc/bulba/oobe-pending");
        assert_eq!(ACCOUNT_PATH, "/etc/bulba/oobe-account");
        assert_eq!(DONE_PATH, "/etc/bulba/oobe-done");
        assert_eq!(ERROR_PATH, "/etc/bulba/oobe-error");
    }

    #[test]
    fn oobe_request_shape_carries_every_field_the_helper_reads() {
        // Exactly what de/bulba-oobe/src/lib.rs OobeRequest::to_json emits:
        // account fields are nested, hostname is omitted.
        let raw = r#"{
  "version": 1,
  "language": "ru",
  "timezone": "Europe/Moscow",
  "keyboard": "dvorak",
  "account": {
    "full_name": "Ada Lovelace",
    "username": "ada",
    "password": "secret-pass"
  }
}
"#;
        let request: Value = serde_json::from_str(raw).unwrap();
        assert_eq!(field(&request, "language"), Some("ru"));
        assert_eq!(field(&request, "timezone"), Some("Europe/Moscow"));
        assert_eq!(field(&request, "keyboard"), Some("dvorak"));
        assert_eq!(field(&request, "hostname"), None);
        let account = request.get("account").unwrap();
        assert_eq!(field(account, "username"), Some("ada"));
        assert_eq!(field(account, "password"), Some("secret-pass"));
        assert_eq!(field(account, "full_name"), Some("Ada Lovelace"));
    }

    #[test]
    fn localtime_replacement_leaves_no_temporary_behind() {
        let dir = temp_dir("localtime");
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("zoneinfo");
        fs::write(&target, "").unwrap();
        let link = dir.join("localtime");
        let temporary = dir.join(".localtime.oobe");

        replace_symlink(&link, &target, &temporary).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert!(!temporary.exists());

        // rename() fails when the link's parent is missing; the temporary
        // symlink created just before it must not survive.
        let orphan = dir.join("missing").join("localtime");
        assert!(replace_symlink(&orphan, &target, &temporary).is_err());
        assert!(!temporary.exists());
        assert!(!orphan.exists());

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn complete_writes_done_and_drops_retry_markers() {
        let dir = temp_dir("complete");
        fs::create_dir_all(&dir).unwrap();
        let done = dir.join("oobe-done");
        let account = dir.join("oobe-account");
        let pending = dir.join("oobe-pending");
        fs::write(&account, "ada\n").unwrap();
        fs::write(&pending, "").unwrap();

        complete(&done, &account, &pending).unwrap();

        assert_eq!(fs::read_to_string(&done).unwrap(), "done\n");
        assert!(!account.exists());
        assert!(!pending.exists());
        // A retry after a partial run must not fail on already-clean markers.
        complete(&done, &account, &pending).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}
