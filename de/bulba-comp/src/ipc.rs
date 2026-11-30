use std::{
    fs::Permissions,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
    time::Duration,
};

use smithay::reexports::calloop::Interest;
use smithay::reexports::calloop::{LoopHandle, Mode, PostAction, generic::Generic};

use crate::{AnvilState, state::Backend, workspace::WORKSPACE_COUNT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Workspace(usize),
    Query,
    CloseFocused,
}

fn parse_command(line: &str) -> Option<Command> {
    let mut words = line.split_whitespace();
    match (words.next()?, words.next(), words.next()) {
        ("workspace", None, None) => Some(Command::Query),
        ("workspace", Some(index), None) => {
            let index = index.parse::<usize>().ok()?.checked_sub(1)?;
            (index < WORKSPACE_COUNT).then_some(Command::Workspace(index))
        }
        ("close", None, None) => Some(Command::CloseFocused),
        _ => None,
    }
}

pub fn init<BackendData: Backend + 'static>(
    handle: LoopHandle<'static, AnvilState<BackendData>>,
) -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let path = PathBuf::from(runtime).join("bulba-comp.sock");

    if path.exists() {
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            tracing::warn!(?path, "another compositor is already listening");
            return None;
        }
        let _ = std::fs::remove_file(&path);
    }

    let listener = UnixListener::bind(&path).ok()?;
    listener.set_nonblocking(true).ok()?;
    std::fs::set_permissions(&path, Permissions::from_mode(0o600)).ok()?;

    handle
        .insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            |_, listener, state| {
                loop {
                    let Ok((mut stream, _)) = listener.accept() else {
                        break;
                    };
                    stream
                        .set_read_timeout(Some(Duration::from_millis(100)))
                        .ok();
                    let mut line = String::new();
                    let read = BufReader::new((&stream).take(128)).read_line(&mut line);
                    let response = match read.ok().and_then(|_| parse_command(line.trim())) {
                        Some(Command::Workspace(index)) => {
                            if state.switch_workspace(index) {
                                state.workspace_status()
                            } else {
                                "error\n".to_string()
                            }
                        }
                        Some(Command::Query) => state.workspace_status(),
                        Some(Command::CloseFocused) => {
                            state.close_focused_window();
                            state.workspace_status()
                        }
                        None => "error\n".to_string(),
                    };
                    let _ = stream.write_all(response.as_bytes());
                }
                Ok(PostAction::Continue)
            },
        )
        .ok()?;

    tracing::info!(?path, "compositor control socket ready");
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_workspace_commands() {
        assert_eq!(parse_command("workspace"), Some(Command::Query));
        assert_eq!(parse_command("workspace 1"), Some(Command::Workspace(0)));
        assert_eq!(
            parse_command(&format!("workspace {WORKSPACE_COUNT}")),
            Some(Command::Workspace(WORKSPACE_COUNT - 1))
        );
        assert_eq!(parse_command("close"), Some(Command::CloseFocused));
        assert_eq!(parse_command("workspace 0"), None);
        assert_eq!(parse_command("workspace 5"), None);
        assert_eq!(parse_command("workspace 1 extra"), None);
        assert_eq!(parse_command("spawn sh"), None);
    }
}
