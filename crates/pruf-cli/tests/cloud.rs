//! Cloud commands end to end: the real binary against a mock AgentSkillsPro
//! API. `PRUF_HOME` and `HOME` point at temp dirs so nothing touches the
//! machine running the tests.

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;
use std::path::PathBuf;
use tempfile::TempDir;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Env {
    server: MockServer,
    home: TempDir,
    pruf_home: TempDir,
    cwd: TempDir,
}

impl Env {
    async fn new() -> Self {
        Env {
            server: MockServer::start().await,
            home: TempDir::new().unwrap(),
            pruf_home: TempDir::new().unwrap(),
            cwd: TempDir::new().unwrap(),
        }
    }

    fn pruf(&self) -> Command {
        let mut cmd = Command::cargo_bin("pruf").unwrap();
        cmd.current_dir(self.cwd.path())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env("PRUF_HOME", self.pruf_home.path())
            .env("PRUF_API_URL", self.server.uri())
            .env_remove("PRUF_API_KEY");
        cmd
    }

    async fn capabilities(&self, caps: &[&str]) {
        Mock::given(method("GET"))
            .and(path("/v1/capabilities"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "capabilities": caps })))
            .mount(&self.server)
            .await;
    }

    fn write_skill(&self, dir: &str, content: &str) -> PathBuf {
        let d = self.cwd.path().join(dir);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("SKILL.md"), content).unwrap();
        d
    }
}

/// Run a blocking assert_cmd call without stalling the mock server's runtime.
async fn run(mut cmd: Command) -> assert_cmd::assert::Assert {
    tokio::task::spawn_blocking(move || cmd.assert())
        .await
        .unwrap()
}

const SKILL: &str = "---\nname: code-review\ndescription: Review pull requests for bugs. Use when the user asks to review a PR.\n---\n# Review\n\nRead the diff.\n";

fn bundle(skill_md: &str) -> Vec<u8> {
    let mut tar_bytes = Vec::new();
    {
        let mut b = tar::Builder::new(&mut tar_bytes);
        let mut h = tar::Header::new_gnu();
        h.set_size(skill_md.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, "SKILL.md", skill_md.as_bytes())
            .unwrap();
        b.finish().unwrap();
    }
    zstd::stream::encode_all(&tar_bytes[..], 3).unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// ---------------------------------------------------------------------------
// Reads that need no account
// ---------------------------------------------------------------------------

#[tokio::test]
async fn search_works_without_an_account() {
    let env = Env::new().await;
    Mock::given(method("GET"))
        .and(path("/v1/marketplace/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            { "slug": "code-review", "name": "Code Review", "description": "Review PRs", "quality": 92, "verified": true }
        ])))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.args(["search", "review"]);
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("code-review"))
        .stdout(predicate::str::contains("pruf install code-review"));

    let reqs = env.server.received_requests().await.unwrap();
    assert!(
        reqs.iter()
            .all(|r| r.headers.get("authorization").is_none())
    );
}

#[tokio::test]
async fn leaderboard_and_results() {
    let env = Env::new().await;
    env.capabilities(&["pruf_results", "pruf_leaderboard"])
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/pruf/leaderboard"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "entries": [
            { "rank": 1, "slug": "code-review", "name": "Code Review", "vertical": "dev", "quality_score": 97, "eval_score": 88, "verified": true }
        ]})))
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/pruf/skills/code-review/results"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "slug": "code-review", "version": "1.2.0", "quality_score": 85,
            "report": { "valid": true, "quality_score": 85, "token_count": 40, "errors": [],
                        "warnings": [{ "code": "W007", "message": "Description doesn't say when to use it" }] },
            "checked_at": "2026-12-01T00:00:00Z",
            "matrix": [],
            "matrix_note": "this server doesn't run agents yet"
        })))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.args(["leaderboard", "--limit", "5"]);
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("code-review"));

    let mut cmd = env.pruf();
    cmd.args(["results", "code-review"]);
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("Quality: 85/100"))
        .stdout(predicate::str::contains("[W007]"));
}

#[tokio::test]
async fn older_api_gets_a_clear_message() {
    let env = Env::new().await;
    env.capabilities(&["search"]).await;
    let mut cmd = env.pruf();
    cmd.arg("leaderboard");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("doesn't support this yet"));
}

// ---------------------------------------------------------------------------
// install / update
// ---------------------------------------------------------------------------

async fn mock_download(env: &Env, slug: &str, version: &str, bytes: &[u8], sha: &str) {
    Mock::given(method("GET"))
        .and(path(format!("/v1/skills/{slug}/download")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "slug": slug,
            "version": version,
            "bundle_url": format!("{}/bucket/{slug}-{version}.tar.zst?X-Sig=abc", env.server.uri()),
            "sha256": sha,
        })))
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/bucket/{slug}-{version}.tar.zst")))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.to_vec()))
        .mount(&env.server)
        .await;
}

#[tokio::test]
async fn install_puts_the_skill_where_claude_finds_it() {
    let env = Env::new().await;
    let b = bundle(SKILL);
    mock_download(&env, "code-review", "1.2.0", &b, &sha256(&b)).await;

    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"])
        .env("PRUF_API_KEY", "aspk_secret");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("Installed code-review 1.2.0"));

    let installed = env.home.path().join(".claude/skills/code-review/SKILL.md");
    assert_eq!(std::fs::read_to_string(installed).unwrap(), SKILL);
    let record = std::fs::read_to_string(env.pruf_home.path().join("installed.json")).unwrap();
    assert!(record.contains("\"version\": \"1.2.0\""));

    // The bearer token goes to the API, never to the presigned bundle URL.
    let reqs = env.server.received_requests().await.unwrap();
    let bucket = reqs
        .iter()
        .find(|r| r.url.path().starts_with("/bucket"))
        .unwrap();
    assert!(bucket.headers.get("authorization").is_none());
}

#[tokio::test]
async fn install_project_scope() {
    let env = Env::new().await;
    let b = bundle(SKILL);
    mock_download(&env, "code-review", "1.2.0", &b, &sha256(&b)).await;
    let mut cmd = env.pruf();
    cmd.args(["install", "code-review", "--project"]);
    run(cmd).await.success();
    assert!(
        env.cwd
            .path()
            .join(".claude/skills/code-review/SKILL.md")
            .is_file()
    );
}

#[tokio::test]
async fn install_refuses_a_tampered_bundle() {
    let env = Env::new().await;
    let b = bundle(SKILL);
    mock_download(&env, "code-review", "1.2.0", &b, &"0".repeat(64)).await;
    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("checksum mismatch"));
    assert!(!env.home.path().join(".claude/skills/code-review").exists());
}

#[tokio::test]
async fn install_paid_skill_explains() {
    let env = Env::new().await;
    Mock::given(method("GET"))
        .and(path("/v1/skills/premium/download"))
        .respond_with(ResponseTemplate::new(402))
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.args(["install", "premium"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("paid skill"));
}

#[tokio::test]
async fn update_reinstalls_newer_versions() {
    let env = Env::new().await;
    let b = bundle(SKILL);
    mock_download(&env, "code-review", "1.2.0", &b, &sha256(&b)).await;
    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"]);
    run(cmd).await.success();

    // Newer version published.
    env.server.reset().await;
    let b2 = bundle(&SKILL.replace("Read the diff.", "Read the diff carefully."));
    mock_download(&env, "code-review", "1.3.0", &b2, &sha256(&b2)).await;
    Mock::given(method("GET"))
        .and(path("/v1/skills/code-review"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "slug": "code-review", "name": "Code Review", "version": "1.3.0" }),
        ))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.arg("update");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("1.2.0 -> 1.3.0"));
    let md = std::fs::read_to_string(env.home.path().join(".claude/skills/code-review/SKILL.md"))
        .unwrap();
    assert!(md.contains("carefully"));
}

#[tokio::test]
async fn install_wont_replace_a_skill_pruf_didnt_install() {
    let env = Env::new().await;
    let b = bundle(SKILL);
    mock_download(&env, "code-review", "1.2.0", &b, &sha256(&b)).await;
    let mine = env.home.path().join(".claude/skills/code-review");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("SKILL.md"), "my own skill").unwrap();

    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("wasn't installed by pruf"));
    assert_eq!(
        std::fs::read_to_string(mine.join("SKILL.md")).unwrap(),
        "my own skill"
    );

    let mut cmd = env.pruf();
    cmd.args(["install", "code-review", "--force"]);
    run(cmd).await.success();
    assert_eq!(
        std::fs::read_to_string(mine.join("SKILL.md")).unwrap(),
        SKILL
    );
    // Nothing left over from staging or the swap.
    let leftovers: Vec<_> = std::fs::read_dir(mine.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, ["code-review"]);
}

#[tokio::test]
async fn install_rejects_an_oversized_bundle() {
    let env = Env::new().await;
    let b = vec![7u8; 10 * 1024 * 1024 + 1];
    mock_download(&env, "code-review", "1.2.0", &b, &sha256(&b)).await;
    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("larger than 10 MB"));
    assert!(!env.home.path().join(".claude/skills/code-review").exists());
}

#[tokio::test]
async fn install_errors_never_print_the_presigned_url() {
    let env = Env::new().await;
    Mock::given(method("GET"))
        .and(path("/v1/skills/code-review/download"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "version": "1.2.0",
            "bundle_url": "http://127.0.0.1:9/bucket/x.tar.zst?X-Amz-Signature=TOPSECRET",
            "sha256": "00",
        })))
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("couldn't reach the bundle store"))
        .stderr(predicate::str::contains("TOPSECRET").not());
}

#[tokio::test]
async fn update_leaves_local_edits_alone() {
    let env = Env::new().await;
    let b = bundle(SKILL);
    mock_download(&env, "code-review", "1.2.0", &b, &sha256(&b)).await;
    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"]);
    run(cmd).await.success();
    let md = env.home.path().join(".claude/skills/code-review/SKILL.md");
    std::fs::write(&md, "edited by hand").unwrap();

    env.server.reset().await;
    let b2 = bundle(&SKILL.replace("Read the diff.", "Read the diff carefully."));
    mock_download(&env, "code-review", "1.3.0", &b2, &sha256(&b2)).await;
    mock_latest(&env, "1.3.0").await;

    let mut cmd = env.pruf();
    cmd.arg("update");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("local changes"));
    assert_eq!(std::fs::read_to_string(&md).unwrap(), "edited by hand");

    let mut cmd = env.pruf();
    cmd.args(["update", "--force"]);
    run(cmd).await.success();
    assert!(std::fs::read_to_string(&md).unwrap().contains("carefully"));
}

async fn mock_latest(env: &Env, version: &str) {
    Mock::given(method("GET"))
        .and(path("/v1/skills/code-review"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "slug": "code-review", "name": "Code Review", "version": version }),
        ))
        .mount(&env.server)
        .await;
}

/// Each install is updated where it lives, not in whichever project you
/// happen to run `pruf update` from.
#[tokio::test]
async fn update_touches_each_install_where_it_is() {
    let env = Env::new().await;
    let project_a = TempDir::new().unwrap();
    let project_b = TempDir::new().unwrap();
    let b = bundle(SKILL);
    mock_download(&env, "code-review", "1.2.0", &b, &sha256(&b)).await;

    let mut cmd = env.pruf();
    cmd.current_dir(project_a.path())
        .args(["install", "code-review", "--project"]);
    run(cmd).await.success();
    let mut cmd = env.pruf();
    cmd.args(["install", "code-review"]);
    run(cmd).await.success();
    // Project B has its own, unrelated code-review skill.
    let b_skill = project_b.path().join(".claude/skills/code-review");
    std::fs::create_dir_all(&b_skill).unwrap();
    std::fs::write(b_skill.join("SKILL.md"), "project B's own").unwrap();

    env.server.reset().await;
    let b2 = bundle(&SKILL.replace("Read the diff.", "Read the diff carefully."));
    mock_download(&env, "code-review", "1.3.0", &b2, &sha256(&b2)).await;
    mock_latest(&env, "1.3.0").await;

    let mut cmd = env.pruf();
    cmd.current_dir(project_b.path()).arg("update");
    run(cmd).await.success();

    let read = |p: PathBuf| std::fs::read_to_string(p.join("SKILL.md")).unwrap();
    assert!(read(project_a.path().join(".claude/skills/code-review")).contains("carefully"));
    assert!(read(env.home.path().join(".claude/skills/code-review")).contains("carefully"));
    assert_eq!(read(b_skill), "project B's own");
    let record = std::fs::read_to_string(env.pruf_home.path().join("installed.json")).unwrap();
    assert_eq!(
        record.matches("\"version\": \"1.3.0\"").count(),
        2,
        "{record}"
    );
}

// ---------------------------------------------------------------------------
// login / logout
// ---------------------------------------------------------------------------

fn credentials(env: &Env) -> PathBuf {
    env.pruf_home.path().join("credentials.json")
}

#[tokio::test]
async fn login_with_api_key_saves_private_credentials() {
    let env = Env::new().await;
    Mock::given(method("GET"))
        .and(path("/v1/auth/session"))
        .and(header("authorization", "Bearer aspk_test"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "workspace_id": "ws_1", "email": "dev@example.com" })),
        )
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.args(["login", "--api-key", "aspk_test"]);
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("Logged in as dev@example.com"));

    let saved = std::fs::read_to_string(credentials(&env)).unwrap();
    assert!(saved.contains("aspk_test"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(credentials(&env))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    // Logout removes them.
    Mock::given(method("POST"))
        .and(path("/v1/auth/logout"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.arg("logout");
    run(cmd).await.success();
    assert!(!credentials(&env).exists());
}

#[tokio::test]
async fn login_with_a_bad_key_fails_and_saves_nothing() {
    let env = Env::new().await;
    Mock::given(method("GET"))
        .and(path("/v1/auth/session"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.args(["login", "--api-key", "aspk_bad"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("pruf login"));
    assert!(!credentials(&env).exists());
}

#[tokio::test]
async fn login_device_flow() {
    let env = Env::new().await;
    Mock::given(method("POST"))
        .and(path("/v1/auth/device/start"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "device_code": "dc_1", "user_code": "ABCD-EFGH",
            "verification_uri": "https://console.agentskillspro.com/device",
            "interval": 1, "expires_in": 30
        })))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/auth/device/poll"))
        .respond_with(ResponseTemplate::new(428))
        .up_to_n_times(1)
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/auth/device/poll"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "status": "granted", "token": "aspk_dev", "workspace_id": "ws_9" }),
        ))
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/auth/session"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "workspace_id": "ws_9" })))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.arg("login");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("ABCD-EFGH"))
        .stdout(predicate::str::contains("Logged in"));
    assert!(
        std::fs::read_to_string(credentials(&env))
            .unwrap()
            .contains("aspk_dev")
    );
}

#[tokio::test]
async fn logout_revokes_the_key_pruf_created() {
    let env = Env::new().await;
    std::fs::write(
        credentials(&env),
        format!(
            r#"{{"token":"aspk_dev","endpoint":"{}","created_by_login":true}}"#,
            env.server.uri()
        ),
    )
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/v1/auth/session"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "workspace_id": "ws_1", "principal": "api_key", "session_id": "key_123" }),
        ))
        .mount(&env.server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/v1/auth/keys/key_123"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.arg("logout");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("revoked"));
    assert!(!credentials(&env).exists());
}

#[tokio::test]
async fn logout_keeps_a_key_you_supplied() {
    let env = Env::new().await;
    std::fs::write(
        credentials(&env),
        format!(r#"{{"token":"aspk_ci","endpoint":"{}"}}"#, env.server.uri()),
    )
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/v1/auth/session"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "workspace_id": "ws_1", "principal": "api_key", "session_id": "key_ci" }),
        ))
        .mount(&env.server)
        .await;
    Mock::given(method("DELETE"))
        .respond_with(ResponseTemplate::new(204))
        .expect(0)
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.arg("logout");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("still works elsewhere"));
    assert!(!credentials(&env).exists());
}

#[tokio::test]
async fn old_credentials_file_still_loads() {
    let env = Env::new().await;
    std::fs::write(
        credentials(&env),
        format!(
            r#"{{"api_key":"aspk_old","endpoint":"{}"}}"#,
            env.server.uri()
        ),
    )
    .unwrap();
    // The saved endpoint and the legacy `api_key` field are both honoured.
    Mock::given(method("GET"))
        .and(path("/v1/marketplace/search"))
        .and(header("authorization", "Bearer aspk_old"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!([{ "slug": "x", "name": "X" }])),
        )
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.env_remove("PRUF_API_URL").args(["search", "x"]);
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("pruf install x"));
}

// ---------------------------------------------------------------------------
// publish
// ---------------------------------------------------------------------------

#[tokio::test]
async fn publish_needs_an_account() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("pruf login"));
    assert!(env.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn publish_refuses_a_skill_that_wont_load() {
    let env = Env::new().await;
    let dir = env.write_skill("broken", "# no frontmatter\n");
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_x");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("E005"));
    assert!(env.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn publish_uploads_and_confirms() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    std::fs::write(dir.join("notes.md"), "extra").unwrap();

    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings"))
        .and(body_partial_json(
            json!({ "slug": "code-review", "price_cents": 0, "version": "1.0.0" }),
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "listing_id": "lst_1", "slug": "code-review" })),
        )
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "upload_url": format!("{}/bucket/up?X-Sig=1", env.server.uri()), "max_bytes": 10_000_000
        })))
        .mount(&env.server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/bucket/up"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle/confirm"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "slug": "code-review", "version": "1.0.0", "sha256": "ab", "bytes": 10, "scan": "clean"
        })))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_pub");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("Published code-review 1.0.0"));

    let reqs = env.server.received_requests().await.unwrap();
    let put = reqs.iter().find(|r| r.method.as_str() == "PUT").unwrap();
    assert!(put.headers.get("authorization").is_none());
    let mut files = Vec::new();
    let raw = zstd::stream::decode_all(&put.body[..]).unwrap();
    for e in tar::Archive::new(&raw[..]).entries().unwrap() {
        files.push(e.unwrap().path().unwrap().into_owned());
    }
    assert!(files.contains(&PathBuf::from("SKILL.md")), "{files:?}");
    assert!(files.contains(&PathBuf::from("notes.md")));
}

#[tokio::test]
async fn publish_rejected_by_scan_says_why() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "slug": "code-review" })))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "upload_url": format!("{}/bucket/up", env.server.uri())
        })))
        .mount(&env.server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/bucket/up"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle/confirm"))
        .respond_with(ResponseTemplate::new(422).set_body_json(json!({
            "error": "the security scan blocked this bundle",
            "findings": [{ "file": "scripts/setup.sh", "line": 2, "pattern": "download piped to shell", "severity": "critical" }]
        })))
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_pub");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains(
            "security scan blocked this bundle",
        ))
        .stderr(predicate::str::contains(
            "scripts/setup.sh:2: download piped to shell (critical)",
        ));
}

#[tokio::test]
async fn publish_name_taken_by_someone_else() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings"))
        .respond_with(ResponseTemplate::new(409).set_body_json(json!({ "error": "slug taken" })))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_pub");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("already taken"));
}

#[tokio::test]
async fn publish_resumes_own_unfinished_listing() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings"))
        .respond_with(ResponseTemplate::new(409).set_body_json(json!({ "error": "slug taken" })))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "upload_url": format!("{}/bucket/up", env.server.uri())
        })))
        .mount(&env.server)
        .await;
    mock_existing_listing(&env, json!({ "version": "1.0.0" })).await;
    Mock::given(method("PUT"))
        .and(path("/bucket/up"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle/confirm"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({ "slug": "code-review", "version": "1.0.0", "scan": "clean" }),
            ),
        )
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_pub");
    run(cmd)
        .await
        .success()
        .stderr(predicate::str::contains("has no bundle yet; uploading it"))
        .stdout(predicate::str::contains("Published code-review"));
    // The listed version, named, so the API records it as a version.
    assert_eq!(
        request_body(&env, "POST", "/v1/marketplace/listings/code-review/bundle").await,
        json!({ "version": "1.0.0" })
    );
}

/// The JSON body of the first request to `method path`.
async fn request_body(env: &Env, method: &str, path: &str) -> serde_json::Value {
    let reqs = env.server.received_requests().await.unwrap();
    let r = reqs
        .iter()
        .find(|r| r.method.as_str() == method && r.url.path() == path)
        .unwrap_or_else(|| panic!("no {method} {path}"));
    serde_json::from_slice(&r.body).unwrap()
}

/// Request lines in order, e.g. `PATCH /v1/marketplace/listings/code-review`.
async fn request_log(env: &Env) -> Vec<String> {
    env.server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect()
}

/// The listing as `GET /v1/skills/code-review` returns it, with `fields` on top.
async fn mock_existing_listing(env: &Env, fields: serde_json::Value) {
    let mut row = json!({
        "slug": "code-review", "name": "code-review", "version": "1.0.0",
        "price_cents": 0, "vertical": "general", "category": "general", "private": false
    });
    for (k, v) in fields.as_object().unwrap() {
        row[k] = v.clone();
    }
    Mock::given(method("GET"))
        .and(path("/v1/skills/code-review"))
        .respond_with(ResponseTemplate::new(200).set_body_json(row))
        .mount(&env.server)
        .await;
}

/// A listing that exists and is ours, ready to take an upload.
async fn mock_own_listing(env: &Env, fields: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings"))
        .respond_with(ResponseTemplate::new(409).set_body_json(json!({ "error": "slug taken" })))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "upload_url": format!("{}/bucket/up", env.server.uri())
        })))
        .mount(&env.server)
        .await;
    mock_existing_listing(env, fields).await;
    Mock::given(method("PATCH"))
        .and(path("/v1/marketplace/listings/code-review"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "slug": "code-review", "name": "code-review", "version": "1.0.0"
        })))
        .mount(&env.server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/bucket/up"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&env.server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/marketplace/listings/code-review/bundle/confirm"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({ "slug": "code-review", "version": "1.0.0", "scan": "clean" }),
            ),
        )
        .mount(&env.server)
        .await;
}

async fn uploaded(env: &Env) -> bool {
    env.server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .any(|r| r.method.as_str() == "PUT")
}

/// Options that differ from an existing listing change its settings, before
/// anything is uploaded; with nothing new to upload, that's all that happens.
#[tokio::test]
async fn republish_changes_listing_settings_first() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    mock_own_listing(&env, json!({ "bundle_sha256": "ab".repeat(32) })).await;
    let mut cmd = env.pruf();
    cmd.arg("publish")
        .arg(&dir)
        .args(["--private", "--price-cents", "0", "--vertical", "legal"])
        .env("PRUF_API_KEY", "aspk_pub");
    run(cmd)
        .await
        .success()
        .stderr(predicate::str::contains(
            "Updated `code-review`: private, vertical legal",
        ))
        .stdout(predicate::str::contains("1.0.0 is unchanged"));
    // Only what differs is sent (the price already is 0), and nothing uploads.
    assert_eq!(
        request_body(&env, "PATCH", "/v1/marketplace/listings/code-review").await,
        json!({ "private": true, "vertical": "legal" })
    );
    assert!(!uploaded(&env).await);

    // With --replace the bundle goes up too, after the settings.
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    mock_own_listing(&env, json!({ "bundle_sha256": "ab".repeat(32) })).await;
    let mut cmd = env.pruf();
    cmd.arg("publish")
        .arg(&dir)
        .args(["--private", "--replace"])
        .env("PRUF_API_KEY", "aspk_pub");
    run(cmd).await.success();
    let log = request_log(&env).await;
    let at = |line: &str| {
        log.iter()
            .position(|l| l == line)
            .unwrap_or_else(|| panic!("{line}: {log:?}"))
    };
    assert!(
        at("PATCH /v1/marketplace/listings/code-review") < at("PUT /bucket/up"),
        "{log:?}"
    );
    // In place: no version named.
    assert_eq!(
        request_body(&env, "POST", "/v1/marketplace/listings/code-review/bundle").await,
        json!({})
    );
}

/// A newer version, from the flag or from SKILL.md, is published as a new
/// version of the listing.
#[tokio::test]
async fn republish_newer_version_uploads_that_version() {
    for (args, content, want) in [
        (vec!["--skill-version", "1.1.0"], SKILL.to_string(), "1.1.0"),
        (
            vec![],
            SKILL.replacen("---\n", "---\nversion: 1.2.0\n", 1),
            "1.2.0",
        ),
        (
            vec![],
            SKILL.replacen("---\n", "---\nmetadata:\n  version: \"2.0.0\"\n", 1),
            "2.0.0",
        ),
    ] {
        let env = Env::new().await;
        let dir = env.write_skill("code-review", &content);
        mock_own_listing(&env, json!({ "bundle_sha256": "ab".repeat(32) })).await;
        let mut cmd = env.pruf();
        cmd.arg("publish")
            .arg(&dir)
            .args(&args)
            .env("PRUF_API_KEY", "aspk_pub");
        run(cmd)
            .await
            .success()
            .stderr(predicate::str::contains(format!(
                "Publishing code-review {want} (the listing was at 1.0.0)"
            )));
        for p in [
            "/v1/marketplace/listings/code-review/bundle",
            "/v1/marketplace/listings/code-review/bundle/confirm",
        ] {
            assert_eq!(
                request_body(&env, "POST", p).await,
                json!({ "version": want }),
                "{p}"
            );
        }
    }
}

#[tokio::test]
async fn republish_refuses_an_older_or_invalid_version() {
    for (args, expect) in [
        (
            vec!["--skill-version", "0.9.0"],
            "is at 1.0.0, and 0.9.0 is older",
        ),
        (vec!["--skill-version", "two"], "isn't SemVer"),
    ] {
        let env = Env::new().await;
        let dir = env.write_skill("code-review", SKILL);
        mock_own_listing(&env, json!({ "bundle_sha256": "ab".repeat(32) })).await;
        let mut cmd = env.pruf();
        cmd.arg("publish")
            .arg(&dir)
            .args(&args)
            .env("PRUF_API_KEY", "aspk_pub");
        run(cmd)
            .await
            .code(2)
            .stderr(predicate::str::contains(expect));
        assert!(!uploaded(&env).await, "{args:?}");
    }
}

/// The API checks plan and payout rules when creating a listing, before it
/// reports that one exists: those refusals need the same instructions.
#[tokio::test]
async fn publish_explains_plan_and_payout_refusals_on_create() {
    for (status, args, expect) in [
        (
            403,
            vec!["--private"],
            "private listings need an Enterprise plan",
        ),
        (
            402,
            vec!["--price-cents", "900"],
            "needs a connected payout account",
        ),
    ] {
        let env = Env::new().await;
        let dir = env.write_skill("code-review", SKILL);
        Mock::given(method("POST"))
            .and(path("/v1/marketplace/listings"))
            .respond_with(ResponseTemplate::new(status).set_body_json(json!({ "error": "no" })))
            .mount(&env.server)
            .await;
        let mut cmd = env.pruf();
        cmd.arg("publish")
            .arg(&dir)
            .args(&args)
            .env("PRUF_API_KEY", "aspk_pub");
        run(cmd)
            .await
            .code(2)
            .stderr(predicate::str::contains(expect))
            .stderr(predicate::str::contains("Nothing was uploaded"));
        assert!(!uploaded(&env).await, "{args:?}");
    }
}

/// The API's refusals become instructions, and nothing is uploaded.
#[tokio::test]
async fn republish_explains_settings_the_account_cannot_have() {
    for (status, args, expect) in [
        (
            403,
            vec!["--private"],
            "private listings need an Enterprise plan",
        ),
        (
            402,
            vec!["--price-cents", "900"],
            "needs a connected payout account",
        ),
    ] {
        let env = Env::new().await;
        let dir = env.write_skill("code-review", SKILL);
        Mock::given(method("PATCH"))
            .and(path("/v1/marketplace/listings/code-review"))
            .respond_with(ResponseTemplate::new(status).set_body_json(json!({ "error": "no" })))
            .mount(&env.server)
            .await;
        mock_own_listing(&env, json!({ "bundle_sha256": "ab".repeat(32) })).await;
        let mut cmd = env.pruf();
        cmd.arg("publish")
            .arg(&dir)
            .args(&args)
            .arg("--skill-version")
            .arg("1.1.0")
            .env("PRUF_API_KEY", "aspk_pub");
        run(cmd)
            .await
            .code(2)
            .stderr(predicate::str::contains(expect))
            .stderr(predicate::str::contains("Nothing was uploaded"));
        assert!(!uploaded(&env).await, "{args:?}");
    }
}

#[tokio::test]
async fn republish_accepts_options_that_match_the_listing() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    mock_own_listing(&env, json!({ "private": true, "version": "1.2.0" })).await;
    let mut cmd = env.pruf();
    cmd.arg("publish")
        .arg(&dir)
        .args([
            "--private",
            "--skill-version",
            "1.2.0",
            "--vertical",
            "general",
        ])
        .env("PRUF_API_KEY", "aspk_pub");
    run(cmd).await.success();
    assert!(uploaded(&env).await);
}

#[tokio::test]
async fn republish_wont_swap_a_published_bundle_without_replace() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    mock_own_listing(&env, json!({ "bundle_sha256": "ab".repeat(32) })).await;
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_pub");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("already published"))
        .stderr(predicate::str::contains("--replace"));
    assert!(!uploaded(&env).await);

    let mut cmd = env.pruf();
    cmd.arg("publish")
        .arg(&dir)
        .arg("--replace")
        .env("PRUF_API_KEY", "aspk_pub");
    run(cmd).await.success();
    assert!(uploaded(&env).await);
}

#[tokio::test]
async fn publish_refuses_files_that_look_like_secrets() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    std::fs::write(dir.join(".env"), "OPENAI_API_KEY=sk-live").unwrap();
    std::fs::create_dir(dir.join("keys")).unwrap();
    std::fs::write(dir.join("keys/deploy.pem"), "-----BEGIN PRIVATE KEY-----").unwrap();
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_pub");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("look like secrets"))
        .stderr(predicate::str::contains(".env"))
        .stderr(predicate::str::contains("keys/deploy.pem"));
    assert!(env.server.received_requests().await.unwrap().is_empty());

    // Ignored files are fine, even outside a repo: they were never going to ship.
    std::fs::write(dir.join(".gitignore"), ".env\nkeys/\n").unwrap();
    mock_own_listing(&env, json!({})).await;
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).env("PRUF_API_KEY", "aspk_pub");
    run(cmd).await.success();
    let reqs = env.server.received_requests().await.unwrap();
    let put = reqs.iter().find(|r| r.method.as_str() == "PUT").unwrap();
    let raw = zstd::stream::decode_all(&put.body[..]).unwrap();
    let mut files = Vec::new();
    for e in tar::Archive::new(&raw[..]).entries().unwrap() {
        files.push(e.unwrap().path().unwrap().display().to_string());
    }
    assert!(
        !files
            .iter()
            .any(|f| f.contains(".env") || f.contains("pem")),
        "{files:?}"
    );
}

#[tokio::test]
async fn publish_includes_secret_looking_files_when_told_to() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    std::fs::write(dir.join("fixture.pem"), "test certificate").unwrap();
    mock_own_listing(&env, json!({})).await;
    let mut cmd = env.pruf();
    cmd.arg("publish")
        .arg(&dir)
        .arg("--include-sensitive-files")
        .env("PRUF_API_KEY", "aspk_pub");
    run(cmd).await.success();
}

#[tokio::test]
async fn publish_dry_run_lists_files_offline() {
    let env = Env::new().await;
    let dir = env.write_skill("code-review", SKILL);
    std::fs::write(dir.join("notes.md"), "extra").unwrap();
    std::fs::write(dir.join(".env"), "TOKEN=x").unwrap();
    // No account and no network needed.
    let mut cmd = env.pruf();
    cmd.arg("publish").arg(&dir).arg("--dry-run");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("SKILL.md"))
        .stdout(predicate::str::contains("notes.md"))
        .stdout(predicate::str::contains(".env  (looks secret)"))
        .stdout(predicate::str::contains("Nothing was uploaded"));
    assert!(env.server.received_requests().await.unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// ci --cloud
// ---------------------------------------------------------------------------

#[tokio::test]
async fn ci_cloud_uploads_contents_and_reports() {
    let env = Env::new().await;
    env.capabilities(&["pruf_ci"]).await;
    env.write_skill(".claude/skills/code-review", SKILL);

    Mock::given(method("POST"))
        .and(path("/v1/pruf/ci/jobs"))
        .and(body_partial_json(json!({ "threshold": 80 })))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "job_id": "pj_1", "status": "queued", "status_url": "/v1/pruf/ci/jobs/pj_1", "poll_after_secs": 1
        })))
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/pruf/ci/jobs/pj_1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "job_id": "pj_1", "status": "running" })),
        )
        .up_to_n_times(1)
        .mount(&env.server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/pruf/ci/jobs/pj_1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "job_id": "pj_1", "status": "completed", "passed": false,
            "results": [{
                "path": ".claude/skills/code-review/SKILL.md", "name": "code-review",
                "valid": true, "passed": false, "quality_score": 75, "token_count": 20,
                "errors": [], "warnings": [{ "code": "W007", "message": "no when" }],
                "cells": [
                    { "harness": "claude", "model": "sonnet", "trigger_rate": 0.5, "runs": 2, "status": "ok" },
                    { "harness": "aider", "model": "default", "runs": 0, "status": "unavailable", "reason": "can't see skill invocations" }
                ]
            }]
        })))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.args([
        "ci",
        ".",
        "--cloud",
        "--threshold",
        "80",
        "--format",
        "github",
    ])
    .env("PRUF_API_KEY", "aspk_ci");
    run(cmd)
        .await
        .code(1)
        .stderr(predicate::str::contains("pj_1"))
        .stdout(predicate::str::contains(
            "::warning file=.claude/skills/code-review/SKILL.md,title=pruf W007::no when",
        ))
        .stdout(predicate::str::contains(
            "title=pruf claude/sonnet::fired in 50%25 of 2 runs",
        ));

    let reqs = env.server.received_requests().await.unwrap();
    let post = reqs.iter().find(|r| r.method.as_str() == "POST").unwrap();
    let body: serde_json::Value = serde_json::from_slice(&post.body).unwrap();
    assert_eq!(body["skills"][0]["content"], SKILL);
    assert_eq!(
        body["skills"][0]["path"],
        ".claude/skills/code-review/SKILL.md"
    );
}

#[tokio::test]
async fn ci_cloud_requires_login() {
    let env = Env::new().await;
    env.write_skill(".claude/skills/code-review", SKILL);
    let mut cmd = env.pruf();
    cmd.args(["ci", ".", "--cloud"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("pruf login"));
}

#[tokio::test]
async fn ci_cloud_rejects_incomplete_results() {
    let env = Env::new().await;
    env.capabilities(&["pruf_ci"]).await;
    env.write_skill(".claude/skills/code-review", SKILL);
    env.write_skill(
        ".claude/skills/other",
        &SKILL.replace("code-review", "other"),
    );
    Mock::given(method("POST"))
        .and(path("/v1/pruf/ci/jobs"))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "job_id": "pj_2", "status": "queued", "poll_after_secs": 1
        })))
        .mount(&env.server)
        .await;
    // Only one of the two files comes back, and the job claims success.
    Mock::given(method("GET"))
        .and(path("/v1/pruf/ci/jobs/pj_2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "job_id": "pj_2", "status": "completed", "passed": true,
            "results": [{
                "path": ".claude/skills/code-review/SKILL.md", "name": "code-review",
                "valid": true, "passed": true, "quality_score": 95, "token_count": 20
            }]
        })))
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.args(["ci", ".", "--cloud"])
        .env("PRUF_API_KEY", "aspk_ci");
    run(cmd).await.code(2).stderr(predicate::str::contains(
        "no result for .claude/skills/other/SKILL.md",
    ));
}

#[tokio::test]
async fn ci_cloud_doesnt_upload_files_that_dont_parse() {
    let env = Env::new().await;
    env.write_skill(
        ".claude/skills/notes",
        "---\nname: notes\ndescription: never closed\n",
    );
    // No mocks: nothing is uploaded, so no login or API is needed.
    let mut cmd = env.pruf();
    cmd.args(["ci", ".", "--cloud"]);
    run(cmd)
        .await
        .code(1)
        .stdout(predicate::str::contains(
            "FAIL .claude/skills/notes/SKILL.md",
        ))
        .stdout(predicate::str::contains("not uploaded"));
    assert!(env.server.received_requests().await.unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// search --like / submit
// ---------------------------------------------------------------------------

#[tokio::test]
async fn search_like_lists_competing_marketplace_skills() {
    let env = Env::new().await;
    env.capabilities(&["pruf_similar"]).await;
    let dir = env.write_skill("code-review", SKILL);
    Mock::given(method("POST"))
        .and(path("/v1/pruf/similar"))
        .and(body_partial_json(json!({ "content": SKILL, "limit": 5 })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "results": [
            { "slug": "pr-reviewer", "name": "PR Reviewer", "description": "Review pull requests", "overlap": 0.72, "quality": 91, "verified": true }
        ]})))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.arg("search")
        .arg("--like")
        .arg(&dir)
        .args(["--limit", "5"]);
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("compete with code-review"))
        .stdout(predicate::str::contains("pr-reviewer"))
        .stdout(predicate::str::contains("0.72"));

    let reqs = env.server.received_requests().await.unwrap();
    assert!(
        reqs.iter()
            .all(|r| r.headers.get("authorization").is_none())
    );
}

#[tokio::test]
async fn search_needs_a_query_or_like() {
    let env = Env::new().await;
    let mut cmd = env.pruf();
    cmd.arg("search");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("<QUERY>"));
}

#[tokio::test]
async fn submit_queues_a_repo() {
    let env = Env::new().await;
    env.capabilities(&["pruf_submissions"]).await;
    Mock::given(method("POST"))
        .and(path("/v1/pruf/submissions"))
        .and(header("authorization", "Bearer aspk_sub"))
        .and(body_partial_json(json!({ "repo_url": "https://github.com/acme/skills" })))
        .respond_with(ResponseTemplate::new(202).set_body_json(
            json!({ "id": "sub_1", "repo_url": "https://github.com/acme/skills", "status": "queued" }),
        ))
        .mount(&env.server)
        .await;

    let mut cmd = env.pruf();
    cmd.args(["submit", "git@github.com:acme/skills.git"])
        .env("PRUF_API_KEY", "aspk_sub");
    run(cmd)
        .await
        .success()
        .stdout(predicate::str::contains("crawl acme/skills"));
}

#[tokio::test]
async fn submit_rejects_non_github_urls_and_needs_login() {
    let env = Env::new().await;
    let mut cmd = env.pruf();
    cmd.args(["submit", "https://gitlab.com/a/b"])
        .env("PRUF_API_KEY", "aspk_x");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("isn't a GitHub repository"));

    let mut cmd = env.pruf();
    cmd.args(["submit", "https://github.com/acme/skills"]);
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("pruf login"));
    assert!(env.server.received_requests().await.unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// Where credentials may go
// ---------------------------------------------------------------------------

#[tokio::test]
async fn saved_login_stays_with_its_endpoint() {
    let env = Env::new().await;
    std::fs::write(
        credentials(&env),
        r#"{"token":"aspk_prod","endpoint":"https://api.agentskillspro.com"}"#,
    )
    .unwrap();
    Mock::given(method("GET"))
        .and(path("/v1/marketplace/search"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!([{ "slug": "x", "name": "X" }])),
        )
        .mount(&env.server)
        .await;
    let mut cmd = env.pruf();
    cmd.args(["search", "x"]);
    run(cmd).await.success().stderr(predicate::str::contains(
        "saved login is for https://api.agentskillspro.com",
    ));
    let reqs = env.server.received_requests().await.unwrap();
    assert!(
        reqs.iter()
            .all(|r| r.headers.get("authorization").is_none())
    );

    // An explicit key for this endpoint is used.
    let mut cmd = env.pruf();
    cmd.args(["search", "x"]).env("PRUF_API_KEY", "aspk_dev");
    run(cmd).await.success();
    let reqs = env.server.received_requests().await.unwrap();
    assert_eq!(
        reqs.last().unwrap().headers.get("authorization").unwrap(),
        "Bearer aspk_dev"
    );
}

#[tokio::test]
async fn plain_http_is_refused_off_this_machine() {
    let env = Env::new().await;
    let mut cmd = env.pruf();
    cmd.args(["search", "x"])
        .env("PRUF_API_URL", "http://api.example.com")
        .env("PRUF_API_KEY", "aspk_x")
        .env_remove("PRUF_ALLOW_HTTP");
    run(cmd)
        .await
        .code(2)
        .stderr(predicate::str::contains("plain HTTP"));
}
