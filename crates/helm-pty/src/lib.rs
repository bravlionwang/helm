mod error;
mod manager;
mod session;
mod wsl;

pub use error::PtyError;
pub use manager::{PtyManager, SpawnConfig};
pub use session::{PtyEvent, PtySession};
pub use wsl::win_to_wsl_path;

use serde::{Deserialize, Serialize};

/// The host shell environment to launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellTarget {
    Windows,
    Wsl2,
}
