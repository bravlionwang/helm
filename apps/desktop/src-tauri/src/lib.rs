use std::{path::PathBuf, str::FromStr};

use helm_pty::{PtyEvent, PtyManager, ShellTarget, SpawnConfig};
use serde::Serialize;
use tauri::{ipc::Channel, State};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PtySpawnResult {
    pub session_id: String,
}

fn parse_session_id(id: String) -> Result<Uuid, String> {
    Uuid::from_str(&id).map_err(|error| format!("invalid PTY session id: {error}"))
}

#[tauri::command]
pub fn pty_spawn(
    manager: State<'_, PtyManager>,
    target: ShellTarget,
    cwd: Option<String>,
    rows: Option<u16>,
    cols: Option<u16>,
    on_event: Channel<PtyEvent>,
) -> Result<PtySpawnResult, String> {
    let mut config = SpawnConfig::new(target);
    config.cwd = cwd.map(PathBuf::from);
    config.rows = rows.unwrap_or(24).max(1);
    config.cols = cols.unwrap_or(80).max(1);

    // PtyManager::spawn takes ownership of SpawnConfig. Keep all State access
    // synchronous; only the receiver and channel are moved into the async task.
    let session = manager.spawn(config).map_err(|error| error.to_string())?;
    let id = session.id();
    let mut rx = session.subscribe();

    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    let is_exit = matches!(event, PtyEvent::Exit(_));
                    if on_event.send(event).is_err() || is_exit {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    Ok(PtySpawnResult { session_id: id.to_string() })
}

#[tauri::command]
pub fn pty_write(
    manager: State<'_, PtyManager>,
    session_id: String,
    data: Vec<u8>,
) -> Result<(), String> {
    manager
        .write(parse_session_id(session_id)?, &data)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn pty_resize(
    manager: State<'_, PtyManager>,
    session_id: String,
    rows: u16,
    cols: u16,
) -> Result<(), String> {
    manager
        .resize(parse_session_id(session_id)?, rows.max(1), cols.max(1))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn pty_kill(manager: State<'_, PtyManager>, session_id: String) -> Result<(), String> {
    let id = parse_session_id(session_id)?;
    manager.kill(id).map_err(|error| error.to_string())?;
    let _ = manager.remove(id);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(PtyManager::new())
        .invoke_handler(tauri::generate_handler![pty_spawn, pty_write, pty_resize, pty_kill])
        .run(tauri::generate_context!())
        .expect("error while running Helm desktop application");
}
