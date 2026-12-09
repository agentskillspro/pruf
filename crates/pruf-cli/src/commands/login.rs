//! `pruf login`: connect pruf to an AgentSkillsPro account (optional).

use anstream::{eprintln, println};
use anyhow::{Result, bail};
use std::time::{Duration, Instant};

use crate::api::{Client, DevicePoll};
use crate::auth;

pub async fn run(api_key: Option<String>) -> Result<()> {
    // Log in to wherever pruf is pointed; the saved login doesn't matter here.
    let base = crate::api::endpoint_from_env(auth::load_credentials().as_ref());
    let key = api_key.or_else(crate::api::env_api_key);

    if let Some(key) = key {
        let client = Client::new(&base, Some(key))?;
        let session = client.session().await?;
        return save(&client, &session, false);
    }

    // Device flow: show a code, the user approves it in a browser anywhere.
    let anon = Client::new(&base, None)?;
    let start = anon.device_start().await?;
    println!("\nTo connect pruf to AgentSkillsPro, open:\n");
    println!("  \x1b[36m{}\x1b[0m\n", start.verification_uri);
    println!("and enter the code  \x1b[1m{}\x1b[0m\n", start.user_code);
    eprintln!("Waiting for approval (Ctrl-C to cancel)...");

    let deadline = Instant::now() + Duration::from_secs(start.expires_in);
    let mut interval = Duration::from_secs(start.interval.max(1));
    loop {
        if Instant::now() >= deadline {
            bail!("the code expired before it was approved; run `pruf login` again");
        }
        tokio::time::sleep(interval).await;
        match anon.device_poll(&start.device_code).await? {
            DevicePoll::Granted(grant) => {
                let client = Client::new(&base, Some(grant.token))?;
                let session = client
                    .session()
                    .await
                    .unwrap_or_else(|_| serde_json::json!({ "workspace_id": grant.workspace_id }));
                return save(&client, &session, true);
            }
            DevicePoll::Pending => {}
            DevicePoll::SlowDown => interval += Duration::from_secs(5),
            DevicePoll::Denied => bail!("the login was denied"),
            DevicePoll::Expired => bail!("the code expired; run `pruf login` again"),
        }
    }
}

fn save(client: &Client, session: &serde_json::Value, created_by_login: bool) -> Result<()> {
    let workspace = session["workspace_id"].as_str().map(String::from);
    let creds = client
        .credentials(workspace.clone(), created_by_login)
        .expect("client has a token");
    let path = auth::save_credentials(&creds)?;
    let who = session["email"]
        .as_str()
        .map(String::from)
        .or(workspace)
        .unwrap_or_else(|| "your workspace".into());
    println!(
        "\x1b[32m✓\x1b[0m Logged in as {who}. Credentials saved to {}",
        path.display()
    );
    Ok(())
}
