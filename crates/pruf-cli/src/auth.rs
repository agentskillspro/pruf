//! Where pruf keeps its state, and the optional AgentSkillsPro credentials.
//!
//! Nothing here is needed for the offline commands.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Default AgentSkillsPro API.
pub const DEFAULT_ENDPOINT: &str = "https://api.agentskillspro.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Credentials {
    /// Session or API key (`aspk_…`). The token is opaque to pruf, so
    /// legacy: pre-rename `cspk_…` keys are stored and sent unchanged.
    /// `api_key` is the pre-0.1 field name.
    #[serde(alias = "api_key")]
    pub token: String,
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    /// The key was created by `pruf login` (device flow), so `pruf logout`
    /// revokes it. Keys you passed with `--api-key` are only forgotten.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub created_by_login: bool,
}

/// pruf's state directory: `$PRUF_HOME`, else `~/.pruf`.
pub fn pruf_home() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("PRUF_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    crate::discover::home_dir()
        .map(|h| h.join(".pruf"))
        .context("couldn't find your home directory; set PRUF_HOME")
}

pub fn credentials_path() -> Result<PathBuf> {
    Ok(pruf_home()?.join("credentials.json"))
}

/// Saved credentials, or `None` if not logged in (or the file is unreadable).
pub fn load_credentials() -> Option<Credentials> {
    let data = std::fs::read_to_string(credentials_path().ok()?).ok()?;
    serde_json::from_str(&data).ok()
}

/// Write credentials readable only by the current user.
pub fn save_credentials(creds: &Credentials) -> Result<PathBuf> {
    let path = credentials_path()?;
    let dir = path.parent().expect("credentials path has a parent");
    create_private_dir(dir)?;
    write_private(&path, serde_json::to_string_pretty(creds)?.as_bytes())?;
    Ok(path)
}

/// Remove saved credentials. Returns whether there were any.
pub fn clear_credentials() -> Result<bool> {
    let path = credentials_path()?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("couldn't remove {}", path.display())),
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .with_context(|| format!("couldn't create {}", dir.display()))?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
fn create_private_dir(dir: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .with_context(|| format!("couldn't write {}", path.display()))?;
    // An existing file keeps its old mode; tighten it.
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(bytes)?;
    Ok(())
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("couldn't write {}", path.display()))
}
