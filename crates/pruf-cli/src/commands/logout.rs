//! `pruf logout` command

use anstream::println;
use anyhow::Result;

use crate::auth;

pub async fn run() -> Result<()> {
    let path = auth::credentials_path();
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    println!("Logged out from pruf.dev");
    Ok(())
}
