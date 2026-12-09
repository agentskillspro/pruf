//! `pruf logout`

use anstream::println;
use anyhow::Result;

use crate::api::Client;
use crate::auth;

pub async fn run() -> Result<()> {
    let Some(creds) = auth::load_credentials() else {
        println!("Not logged in.");
        return Ok(());
    };

    // Best effort: forget locally even if the server can't be reached.
    let revoked = match Client::new(&creds.endpoint, Some(creds.token.clone())) {
        Ok(client) => revoke(&client, creds.created_by_login).await,
        Err(_) => Revoked::Unreachable,
    };
    auth::clear_credentials()?;

    match revoked {
        Revoked::Key => println!("Logged out. The key pruf created at login is revoked."),
        Revoked::Session => println!("Logged out."),
        Revoked::KeptYourKey => println!(
            "Logged out. The API key you gave pruf still works elsewhere; revoke it in the console if it leaked."
        ),
        Revoked::Unreachable => println!(
            "Logged out locally, but AgentSkillsPro couldn't be reached to revoke the key. Revoke it in the console."
        ),
    }
    println!("Everything except publishing and cloud CI keeps working without an account.");
    Ok(())
}

enum Revoked {
    Key,
    Session,
    KeptYourKey,
    Unreachable,
}

async fn revoke(client: &Client, created_by_login: bool) -> Revoked {
    let Ok(session) = client.session().await else {
        return Revoked::Unreachable;
    };
    match (
        session["principal"].as_str(),
        session["session_id"].as_str(),
    ) {
        (Some("api_key"), Some(key_id)) if created_by_login => {
            match client.revoke_key(key_id).await {
                Ok(()) => Revoked::Key,
                Err(_) => Revoked::Unreachable,
            }
        }
        (Some("api_key"), _) => Revoked::KeptYourKey,
        _ => match client.logout().await {
            Ok(()) => Revoked::Session,
            Err(_) => Revoked::Unreachable,
        },
    }
}
