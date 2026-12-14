use crate::{error::PtyError, session::PtySession, win_to_wsl_path, ShellTarget};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, Mutex}};
use uuid::Uuid;

/// Configuration for launching a local shell or command in a PTY.
#[derive(Clone, Debug)]
pub struct SpawnConfig {
    pub target: ShellTarget,
    /// Program override. Defaults to PowerShell or `wsl.exe` by target.
    pub program: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env: HashMap<String, String>,
    pub rows: u16,
    pub cols: u16,
    pub event_capacity: usize,
}

impl SpawnConfig {
    pub fn new(target: ShellTarget) -> Self {
        Self { target, program: None, args: Vec::new(), cwd: None, env: HashMap::new(), rows: 24, cols: 80, event_capacity: 256 }
    }

    pub(crate) fn command(&self) -> (String, Vec<String>) {
        let program = self.program.clone().unwrap_or_else(|| match self.target {
            ShellTarget::Windows => "powershell.exe".into(),
            ShellTarget::Wsl2 => "wsl.exe".into(),
        });
        let mut args = Vec::new();
        if self.target == ShellTarget::Wsl2 {
            if let Some(cwd) = &self.cwd {
                if let Some(path) = cwd.to_str() {
                    if let Ok(path) = win_to_wsl_path(path) {
                        args.extend(["--cd".into(), path]);
                    }
                }
            }
        }
        args.extend(self.args.clone());
        (program, args)
    }
}

/// Thread-safe registry for active PTY sessions.
#[derive(Default)]
pub struct PtyManager {
    sessions: Mutex<HashMap<Uuid, Arc<PtySession>>>,
}

impl PtyManager {
    pub fn new() -> Self { Self::default() }

    pub fn spawn(&self, config: SpawnConfig) -> Result<Arc<PtySession>, PtyError> {
        let session = PtySession::start(&config)?;
        self.sessions.lock().map_err(|_| PtyError::Poisoned("sessions"))?.insert(session.id(), Arc::clone(&session));
        Ok(session)
    }

    pub fn get(&self, id: Uuid) -> Result<Arc<PtySession>, PtyError> {
        self.sessions.lock().map_err(|_| PtyError::Poisoned("sessions"))?.get(&id).cloned().ok_or(PtyError::SessionNotFound(id))
    }

    pub fn write(&self, id: Uuid, bytes: &[u8]) -> Result<(), PtyError> { self.get(id)?.write(bytes) }
    pub fn resize(&self, id: Uuid, rows: u16, cols: u16) -> Result<(), PtyError> { self.get(id)?.resize(rows, cols) }
    pub fn kill(&self, id: Uuid) -> Result<(), PtyError> { self.get(id)?.kill() }

    pub fn remove(&self, id: Uuid) -> Result<Option<Arc<PtySession>>, PtyError> {
        Ok(self.sessions.lock().map_err(|_| PtyError::Poisoned("sessions"))?.remove(&id))
    }

    pub fn session_ids(&self) -> Result<Vec<Uuid>, PtyError> {
        Ok(self.sessions.lock().map_err(|_| PtyError::Poisoned("sessions"))?.keys().copied().collect())
    }
}
