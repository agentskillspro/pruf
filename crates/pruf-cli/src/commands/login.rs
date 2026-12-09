//! `pruf login` command

use anstream::{eprint, println};
use anyhow::Result;
use std::io::{self, BufRead, Write};

use crate::auth::{self, Credentials};

pub async fn run(api_key: Option<String>) -> Result<()> {
    // If already logged in, ask to overwrite
    if auth::is_logged_in() {
        eprint!("Already logged in. Overwrite? [y/N] ");
        io::stderr().flush()?;
        let mut answer = String::new();
        io::stdin().lock().read_line(&mut answer)?;
        if !answer.trim().eq_ignore_ascii_case("y") {
            println!("Aborted.");
            return Ok(());
        }
    }

    // Get the API key from the flag or prompt for it
    let key = match api_key {
        Some(k) => k,
        None => {
            eprint!("Enter your API key: ");
            io::stderr().flush()?;
            let mut key = String::new();
            io::stdin().lock().read_line(&mut key)?;
            let key = key.trim().to_string();
            if key.is_empty() {
                anyhow::bail!("API key cannot be empty");
            }
            key
        }
    };

    let creds = Credentials {
        api_key: key,
        endpoint: std::env::var("PRUF_API_URL")
            .unwrap_or_else(|_| "https://api.claudeskillspro.com".to_string()),
    };

    let path = auth::credentials_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let json = serde_json::to_string_pretty(&creds)?;
    std::fs::write(&path, json)?;

    println!("Logged in to pruf.dev");
    Ok(())
}
