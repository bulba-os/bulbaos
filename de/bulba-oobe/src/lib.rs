use std::{
    fmt::Write as _,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    path::Path,
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

pub mod i18n;
mod validation;

use i18n::{Key, Language};

pub use validation::{
    valid_full_name, valid_hostname, valid_password, valid_timezone, valid_username,
    validate_timezone,
};

pub const REQUEST_PATH: &str = "/var/lib/bulba/oobe-request.json";
pub const DONE_PATH: &str = "/etc/bulba/oobe-done";
pub const ERROR_PATH: &str = "/etc/bulba/oobe-error";
pub const APPLY_SERVICE: &str = "bulba-oobe-apply.service";

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);
static SUBMIT_LOCK: Mutex<()> = Mutex::new(());

pub struct OobeRequest {
    pub language: String,
    pub timezone: String,
    pub keyboard: String,
    pub full_name: String,
    pub username: String,
    pub password: String,
}

impl OobeRequest {
    pub fn to_json(&self) -> String {
        format!(
            "{{\n  \"version\": 1,\n  \"language\": \"{}\",\n  \"timezone\": \"{}\",\n  \"keyboard\": \"{}\",\n  \"account\": {{\n    \"full_name\": \"{}\",\n    \"username\": \"{}\",\n    \"password\": \"{}\"\n  }}\n}}\n",
            json_escape(&self.language),
            json_escape(&self.timezone),
            json_escape(&self.keyboard),
            json_escape(&self.full_name),
            json_escape(&self.username),
            json_escape(&self.password),
        )
    }
}

pub fn validate_welcome(timezone: &str, language: Language) -> Result<(), String> {
    validate_timezone(timezone, language).map(|_| ())
}

pub fn validate_account(
    full_name: &str,
    username: &str,
    password: &str,
    confirm: &str,
    language: Language,
) -> Result<(), String> {
    if full_name.trim().is_empty() {
        return Err(language.text(Key::ValidationFullNameRequired).into());
    }
    if !valid_full_name(full_name) {
        return Err(language.text(Key::ValidationFullNameInvalid).into());
    }
    if !valid_username(username) {
        return Err(language.text(Key::ValidationUsernameInvalid).into());
    }
    if !valid_password(password) {
        return Err(language.text(Key::ValidationPasswordInvalid).into());
    }
    if password != confirm {
        return Err(language.text(Key::ValidationPasswordMismatch).into());
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
}

pub fn parse_wifi_radio(output: &str, language: Language) -> Result<bool, String> {
    match output.trim() {
        "enabled" => Ok(true),
        "disabled" => Ok(false),
        other => Err(language.format(Key::UnexpectedRadioOutput, &[&format!("{other:?}")])),
    }
}

pub fn parse_wifi_networks(output: &str) -> Vec<WifiNetwork> {
    let mut networks: Vec<WifiNetwork> = Vec::new();
    for line in output.lines() {
        let fields = split_escaped(line);
        if fields.len() < 2 || fields[0].is_empty() {
            continue;
        }
        let Ok(signal) = fields[1].parse::<u16>() else {
            continue;
        };
        let signal = signal.min(100) as u8;
        if let Some(existing) = networks.iter_mut().find(|item| item.ssid == fields[0]) {
            existing.signal = existing.signal.max(signal);
        } else {
            networks.push(WifiNetwork {
                ssid: fields[0].clone(),
                signal,
            });
        }
    }
    networks.sort_by(|a, b| b.signal.cmp(&a.signal).then_with(|| a.ssid.cmp(&b.ssid)));
    networks
}

#[derive(Clone, Debug)]
struct UnitState {
    active: String,
    result: String,
    condition: String,
}

impl UnitState {
    fn parse(output: &str, language: Language) -> Result<Self, String> {
        let mut active = None;
        let mut result = None;
        let mut condition = None;
        for line in output.lines() {
            if let Some(value) = line.strip_prefix("ActiveState=") {
                active = Some(value.trim().to_string());
            } else if let Some(value) = line.strip_prefix("Result=") {
                result = Some(value.trim().to_string());
            } else if let Some(value) = line.strip_prefix("ConditionResult=") {
                condition = Some(value.trim().to_string());
            }
        }
        Ok(Self {
            active: active.ok_or_else(|| language.text(Key::MissingActiveState).to_string())?,
            result: result.unwrap_or_default(),
            condition: condition.unwrap_or_default(),
        })
    }

    fn failure(&self, language: Language) -> Option<String> {
        if self.active == "failed" || !matches!(self.result.as_str(), "" | "success") {
            Some(language.format(Key::UnitFailure, &[&self.active, &self.result]))
        } else if self.condition == "no" {
            Some(language.text(Key::UnitConditionsNotMet).into())
        } else {
            None
        }
    }
}

fn wait_for_apply_state<Done, Inspect, Pause>(
    mut done: Done,
    mut inspect: Inspect,
    mut pause: Pause,
    language: Language,
) -> Result<(), String>
where
    Done: FnMut() -> bool,
    Inspect: FnMut() -> Result<UnitState, String>,
    Pause: FnMut(),
{
    loop {
        if done() {
            return Ok(());
        }
        let state = inspect()?;
        if let Some(failure) = state.failure(language) {
            return Err(failure);
        }
        pause();
    }
}

fn service_failure(service: &str, reason: &str, language: Language) -> String {
    let helper_error = fs::read_to_string(ERROR_PATH)
        .ok()
        .map(|error| error.trim().to_string())
        .filter(|error| !error.is_empty())
        .map(|error| language.format(Key::HelperError, &[&error]))
        .unwrap_or_default();
    let detail = run_command(
        "/usr/bin/systemctl",
        ["status", "--no-pager", "--full", "--lines=30", service],
        None,
        language,
    )
    .err()
    .unwrap_or_else(|| language.text(Key::NoStatusOutput).into());
    language.format(
        Key::SetupHelperDidNotComplete,
        &[&reason, &helper_error, &detail],
    )
}

pub fn submit_request(request: &OobeRequest, path: &str) -> Result<(), String> {
    let language = Language::from_code(&request.language).unwrap_or_default();
    let _guard = SUBMIT_LOCK
        .lock()
        .map_err(|_| language.text(Key::SubmissionLockUnavailable).to_string())?;
    if Path::new(DONE_PATH).exists() {
        return Err(language.text(Key::SetupAlreadyCompleted).into());
    }
    let _ = fs::remove_file(ERROR_PATH);

    let result = (|| {
        write_private_file(path, &request.to_json())
            .map_err(|error| language.format(Key::CouldNotWriteRequest, &[&path, &error]))?;
        run_command(
            "sudo",
            ["-n", "/usr/bin/systemctl", "start", APPLY_SERVICE],
            None,
            language,
        )
        .map_err(|error| language.format(Key::SetupServiceStartFailed, &[&error]))?;
        wait_for_apply_state(
            || Path::new(DONE_PATH).exists(),
            || {
                let output = run_command(
                    "/usr/bin/systemctl",
                    [
                        "show",
                        "--property=ActiveState",
                        "--property=Result",
                        "--property=ConditionResult",
                        APPLY_SERVICE,
                    ],
                    None,
                    language,
                )?;
                UnitState::parse(&String::from_utf8_lossy(&output.stdout), language)
            },
            || thread::sleep(Duration::from_millis(100)),
            language,
        )
        .map_err(|error| service_failure(APPLY_SERVICE, &error, language))
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

pub fn run_command<I, S>(
    program: &str,
    args: I,
    stdin: Option<&str>,
    language: Language,
) -> Result<Output, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect();
    let mut command = Command::new(program);
    command
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .spawn()
        .map_err(|error| language.format(Key::CouldNotRun, &[&program, &error]))?;

    if let Some(input) = stdin {
        let write_result = child.stdin.take().map_or(Ok(()), |mut stdin| {
            stdin
                .write_all(input.as_bytes())
                .and_then(|_| writeln!(stdin))
        });
        if let Err(error) = write_result {
            let _ = child.kill();
            let _ = child.wait();
            return Err(language.format(Key::CouldNotSendInput, &[&program, &error]));
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|error| language.format(Key::CouldNotWait, &[&program, &error]))?;
    if output.status.success() {
        return Ok(output);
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
    let status = output.status.code().map_or_else(
        || language.text(Key::TerminatedBySignal).to_string(),
        |code| language.format(Key::ExitStatus, &[&code]),
    );
    Err(language.format(
        Key::CommandFailed,
        &[&program, &args.join(" "), &status, &detail],
    ))
}

pub fn write_private_file(path: &str, content: &str) -> io::Result<()> {
    let path = Path::new(path);
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "file path has no parent directory",
        )
    })?;
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "file path has no file name"))?;
    let mut directories = DirBuilder::new();
    directories.recursive(true);
    #[cfg(unix)]
    directories.mode(0o700);
    directories.create(parent)?;

    let sequence = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    let temporary = parent.join(format!(
        ".{}.{}.{}.tmp",
        file_name.to_string_lossy(),
        std::process::id(),
        sequence
    ));
    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn split_escaped(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            field.push(match ch {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            });
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ':' {
            fields.push(std::mem::take(&mut field));
        } else {
            field.push(ch);
        }
    }
    if escaped {
        field.push('\\');
    }
    fields.push(field);
    fields
}

fn json_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0c}' => escaped.push_str("\\f"),
            ch if ch < '\u{20}' => write!(escaped, "\\u{:04x}", ch as u32).unwrap(),
            ch => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn sample_request() -> OobeRequest {
        OobeRequest {
            language: "ru".into(),
            timezone: "Europe/Moscow".into(),
            keyboard: "dvorak".into(),
            full_name: "Ada \"A\"\nLovelace".into(),
            username: "ada".into(),
            password: "p\\ass\"word".into(),
        }
    }

    #[test]
    fn wifi_parser_unescapes_deduplicates_and_sorts() {
        let networks = parse_wifi_networks(
            "Home\\:Lan:82\nOffice\\\\Lab:41\nHome\\:Lan:55\n:90\nBroken\nNoSignal:wat\n",
        );
        assert_eq!(
            networks,
            vec![
                WifiNetwork {
                    ssid: "Home:Lan".into(),
                    signal: 82,
                },
                WifiNetwork {
                    ssid: "Office\\Lab".into(),
                    signal: 41,
                },
            ]
        );
        assert_eq!(parse_wifi_radio("enabled\n", Language::English), Ok(true));
        assert_eq!(parse_wifi_radio("disabled\n", Language::English), Ok(false));
        assert!(parse_wifi_radio("unknown", Language::English).is_err());
    }

    #[test]
    fn account_validation_checks_boundaries() {
        let language = Language::English;
        assert_eq!(
            validate_account(
                "Ada Lovelace",
                "ada",
                "secret-pass",
                "secret-pass",
                language
            ),
            Ok(())
        );
        let max_name = "a".repeat(128);
        let max_password = "a".repeat(128);
        let max_username = "a".repeat(32);
        assert_eq!(
            validate_account(
                &max_name,
                &max_username,
                &max_password,
                &max_password,
                language
            ),
            Ok(())
        );
        assert!(validate_account("", "ada", "secret", "secret", language).is_err());
        assert!(validate_account("Ada", "Ada", "secret", "secret", language).is_err());
        assert!(validate_account("Ada", "ada", "secret-pass", "other", language).is_err());
        assert!(validate_account("Ada", "ada", "short", "short", language).is_err());
        assert!(validate_account("Ada", "ada", "secret\nmore", "secret\nmore", language).is_err());
        assert!(validate_account(
            "Ada: Lovelace",
            "ada",
            "secret-pass",
            "secret-pass",
            language
        )
        .is_err());
        assert!(validate_account(
            &"a".repeat(129),
            "ada",
            "secret-pass",
            "secret-pass",
            language
        )
        .is_err());
        assert!(validate_account("Ada", "ada", "secret:pass", "secret:pass", language).is_err());
        assert!(validate_account("Ada", "ada", "secret\tpass", "secret\tpass", language).is_err());
        assert!(
            validate_account("Ada", "ada", &"a".repeat(129), &"a".repeat(129), language).is_err()
        );
        assert!(validate_welcome("Etc/UTC", language).is_ok());
        assert!(validate_welcome("  ", language).is_err());
        assert!(validate_welcome("../UTC", language).is_err());
        assert!(validate_welcome("/etc/passwd", language).is_err());
        assert!(validate_welcome("Etc/NotAZone", language).is_err());
    }

    #[test]
    fn request_json_escapes_user_values() {
        let json = sample_request().to_json();
        assert!(json.contains("\"language\": \"ru\""));
        assert!(json.contains("\"full_name\": \"Ada \\\"A\\\"\\nLovelace\""));
        assert!(json.contains("\"password\": \"p\\\\ass\\\"word\""));
        assert!(!json.contains("hostname"));
        assert!(json.ends_with("}\n"));
    }

    #[test]
    fn private_request_write_replaces_file_with_owner_only_permissions() {
        let path = std::env::temp_dir().join(format!(
            "bulba-oobe-test-{}-{}.json",
            std::process::id(),
            NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        write_private_file(path.to_str().unwrap(), "first\n").unwrap();
        write_private_file(path.to_str().unwrap(), "second\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second\n");
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn command_errors_keep_the_real_diagnostic() {
        let error = run_command(
            "sh",
            ["-c", "printf 'permission denied' >&2; exit 9"],
            None,
            Language::English,
        )
        .unwrap_err();
        assert!(error.contains("exited with exit status: 9: permission denied"));
    }

    #[test]
    fn apply_wait_does_not_succeed_until_the_marker_exists() {
        let mut marker_checks = 0;
        let mut inspections = 0;
        let states = [
            UnitState {
                active: "inactive".into(),
                result: "success".into(),
                condition: "yes".into(),
            },
            UnitState {
                active: "activating".into(),
                result: "success".into(),
                condition: "yes".into(),
            },
        ];
        let result = wait_for_apply_state(
            || {
                marker_checks += 1;
                marker_checks == 3
            },
            || {
                let state = states[inspections].clone();
                inspections += 1;
                Ok(state)
            },
            || {},
            Language::English,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(marker_checks, 3);
        assert_eq!(inspections, 2);
    }

    #[test]
    fn apply_wait_surfaces_failed_and_skipped_units() {
        let failed = UnitState::parse(
            "ActiveState=failed\nResult=exit-code\nConditionResult=yes\n",
            Language::English,
        )
        .unwrap();
        let error = wait_for_apply_state(
            || false,
            || Ok(failed.clone()),
            || panic!("a failed unit must not keep waiting"),
            Language::English,
        )
        .unwrap_err();
        assert!(error.contains("failed"));
        assert!(error.contains("exit-code"));

        let skipped = UnitState::parse(
            "ActiveState=inactive\nResult=success\nConditionResult=no\n",
            Language::English,
        )
        .unwrap();
        assert!(wait_for_apply_state(
            || false,
            || Ok(skipped.clone()),
            || panic!("a skipped unit must not keep waiting"),
            Language::English,
        )
        .is_err());
    }
}
