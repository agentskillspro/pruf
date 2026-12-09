//! Harness configuration

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// Configuration for a harness
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessConfig {
    /// Path to the harness binary
    pub binary_path: Option<PathBuf>,

    /// Working directory for execution
    pub working_dir: Option<PathBuf>,

    /// Environment variables to set
    pub env: HashMap<String, String>,

    /// Execution timeout
    #[serde(with = "humantime_serde")]
    pub timeout: Duration,

    /// Model to use (if harness supports model selection)
    pub model: Option<String>,

    /// API key (if required by the harness)
    pub api_key: Option<String>,

    /// Additional arguments to pass to the harness
    pub extra_args: Vec<String>,

    /// Other skills installed alongside the one under test, so they compete
    /// for the prompt (only used by adapters that measure invocation).
    #[serde(skip)]
    pub competitors: Vec<pruf_core::Skill>,
}

impl Default for HarnessConfig {
    fn default() -> Self {
        Self {
            binary_path: None,
            working_dir: None,
            env: HashMap::new(),
            timeout: Duration::from_secs(120),
            model: None,
            api_key: None,
            extra_args: Vec::new(),
            competitors: Vec::new(),
        }
    }
}

impl HarnessConfig {
    /// Create a new config with a specific binary path
    pub fn with_binary(binary_path: PathBuf) -> Self {
        Self {
            binary_path: Some(binary_path),
            ..Default::default()
        }
    }

    /// Set the model to use
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Set the API key
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// Set the timeout
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Add an environment variable
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }
}

mod humantime_serde {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::Duration;

    pub fn serialize<S>(duration: &Duration, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_u64(duration.as_secs())
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Duration, D::Error>
    where
        D: Deserializer<'de>,
    {
        let secs = u64::deserialize(deserializer)?;
        Ok(Duration::from_secs(secs))
    }
}
