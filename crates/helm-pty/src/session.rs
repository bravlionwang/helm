use crate::{error::PtyError, SpawnConfig, ShellTarget};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::{io::{Read, Write}, sync::{Arc, Mutex}};
use tokio::sync::broadcast;
use uuid::Uuid;

/// Raw output and lifecycle notifications. Output is deliberately bytes rather
/// than text so ANSI sequences and split UTF-8 code points are preserved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum PtyEvent {
    Output(Vec<u8>),
    Exit(Option<u32>),
    Error(String),
}

pub struct PtySession {
    id: Uuid,
    target: ShellTarget,
    events: broadcast::Sender<PtyEvent>,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
}

impl PtySession {
    pub(crate) fn start(config: &SpawnConfig) -> Result<Arc<Self>, PtyError> {
        let system = portable_pty::native_pty_system();
        let pair = system.openpty(PtySize {
            rows: config.rows,
            cols: config.cols,
            pixel_width: 0,
            pixel_height: 0,
        }).map_err(|error| PtyError::Pty(format!("open failed: {error}")))?;

        let (program, args) = config.command();
        let mut command = CommandBuilder::new(program);
        command.args(args);
        if let Some(cwd) = &config.cwd {
            command.cwd(cwd);
        }
        for (key, value) in &config.env {
            command.env(key, value);
        }

        let child = pair.slave.spawn_command(command)
            .map_err(|error| PtyError::Pty(format!("spawn failed: {error}")))?;
        // Closing the parent's slave handle is required for the master reader to
        // observe EOF after the child exits on Windows ConPTY.
        drop(pair.slave);

        let reader = pair.master.try_clone_reader()
            .map_err(|error| PtyError::Pty(format!("open reader failed: {error}")))?;
        let writer = pair.master.take_writer()
            .map_err(|error| PtyError::Pty(format!("open writer failed: {error}")))?;
        let (events, _) = broadcast::channel(config.event_capacity.max(1));
        let session = Arc::new(Self {
            id: Uuid::new_v4(),
            target: config.target,
            events,
            writer: Mutex::new(writer),
            master: Mutex::new(pair.master),
            child: Mutex::new(child),
        });

        let tx = session.events.clone();
        let child = Arc::clone(&session);
        std::thread::Builder::new()
            .name(format!("helm-pty-reader-{}", session.id))
            .spawn(move || {
                let mut reader = reader;
                let mut buffer = [0_u8; 8192];
                loop {
                    match reader.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(count) => {
                            let _ = tx.send(PtyEvent::Output(buffer[..count].to_vec()));
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(error) => {
                            let _ = tx.send(PtyEvent::Error(error.to_string()));
                            break;
                        }
                    }
                }
                let code = child.child.lock().ok().and_then(|mut process| process.wait().ok()).map(|status| status.exit_code());
                let _ = tx.send(PtyEvent::Exit(code));
            })?;

        Ok(session)
    }

    pub fn id(&self) -> Uuid { self.id }
    pub fn target(&self) -> ShellTarget { self.target }
    pub fn subscribe(&self) -> broadcast::Receiver<PtyEvent> { self.events.subscribe() }

    pub fn write(&self, bytes: &[u8]) -> Result<(), PtyError> {
        let mut writer = self.writer.lock().map_err(|_| PtyError::Poisoned("writer"))?;
        writer.write_all(bytes)?;
        writer.flush()?;
        Ok(())
    }

    pub fn resize(&self, rows: u16, cols: u16) -> Result<(), PtyError> {
        let master = self.master.lock().map_err(|_| PtyError::Poisoned("master"))?;
        master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|error| PtyError::Pty(format!("resize failed: {error}")))?;
        Ok(())
    }

    pub fn kill(&self) -> Result<(), PtyError> {
        let mut child = self.child.lock().map_err(|_| PtyError::Poisoned("child"))?;
        child.kill()?;
        Ok(())
    }
}
