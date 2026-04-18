//! Shared authentication utilities

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub struct Credentials {
    pub api_key: String,
    pub endpoint: String,
}

/// Returns the path to `~/.pruf/credentials.json`.
pub fn credentials_path() -> PathBuf {
    let home = dirs::home_dir().expect("could not determine home directory");
    home.join(".pruf").join("credentials.json")
}

/// Load and parse credentials from disk, returning `None` if the file
/// doesn't exist or cannot be parsed.
pub fn load_credentials() -> Option<Credentials> {
    let path = credentials_path();
    let data = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&data).ok()
}

/// Returns `true` if a valid credentials file exists.
pub fn is_logged_in() -> bool {
    load_credentials().is_some()
}
