//! `pruf logout`

use anstream::println;
use anyhow::Result;

use crate::api::Client;
use crate::auth;

pub async fn run() -> Result<()> {
    if auth::load_credentials().is_some()
        && let Ok(client) = Client::from_env()
    {
        // Best effort: ends a browser session; API keys stay valid until
        // revoked in the console.
        let _ = client.logout().await;
    }
    if auth::clear_credentials()? {
        println!("Logged out. Everything except publishing and cloud CI keeps working.");
    } else {
        println!("Not logged in.");
    }
    Ok(())
}
