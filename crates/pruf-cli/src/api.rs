//! Client for the optional AgentSkillsPro API (`/v1/*`).
//!
//! Only the cloud commands construct this; the offline commands never touch
//! the network.

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::auth::{self, Credentials};

/// A marketplace listing (`SkillRow` on the server).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub vertical: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub price_cents: i64,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub quality: i64,
    #[serde(default)]
    pub eval_score: Option<i64>,
    /// Visible only to the publisher's workspace.
    #[serde(default)]
    pub private: bool,
    /// Set once a bundle has been uploaded and confirmed for `version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_sha256: Option<String>,
}

impl Skill {
    pub fn price(&self) -> String {
        if self.price_cents == 0 {
            "free".into()
        } else {
            format!("${:.2}", self.price_cents as f64 / 100.0)
        }
    }
}

/// `GET /v1/skills/:slug/download`.
#[derive(Debug, Clone, Deserialize)]
pub struct Download {
    pub bundle_url: String,
    #[serde(default)]
    pub version: Option<String>,
    /// `None` means unverified, never valid.
    #[serde(default)]
    pub sha256: Option<String>,
}

/// `POST /v1/auth/device/start`.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default = "default_interval")]
    pub interval: u64,
    #[serde(default = "default_expires")]
    pub expires_in: u64,
}

fn default_interval() -> u64 {
    5
}
fn default_expires() -> u64 {
    600
}

/// A granted device login.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceGrant {
    pub token: String,
    #[serde(default)]
    pub workspace_id: Option<String>,
}

/// One poll of a device login.
#[derive(Debug)]
pub enum DevicePoll {
    Granted(DeviceGrant),
    Pending,
    SlowDown,
    Denied,
    Expired,
}

/// `GET /v1/pruf/skills/:slug/results`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillResults {
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub quality_score: i64,
    #[serde(default)]
    pub eval_score: Option<i64>,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub report: Option<ListingReport>,
    #[serde(default)]
    pub checked_at: Option<String>,
    #[serde(default)]
    pub matrix: Vec<Cell>,
    #[serde(default)]
    pub matrix_note: Option<String>,
}

/// A listing's stored pruf report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListingReport {
    #[serde(default)]
    pub valid: bool,
    #[serde(default)]
    pub quality_score: i64,
    #[serde(default)]
    pub token_count: i64,
    #[serde(default)]
    pub errors: Vec<Finding>,
    #[serde(default)]
    pub warnings: Vec<Finding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub code: String,
    pub message: String,
    /// The edit that resolves it (an API on a recent pruf-core sends this).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// One agent × model measurement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cell {
    pub harness: String,
    pub model: String,
    #[serde(default)]
    pub trigger_rate: Option<f64>,
    #[serde(default)]
    pub runs: u32,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub reason: Option<String>,
}

/// `GET /v1/pruf/leaderboard`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Leaderboard {
    #[serde(default)]
    pub entries: Vec<LeaderboardEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardEntry {
    pub rank: u32,
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub vertical: String,
    #[serde(default)]
    pub quality_score: i64,
    #[serde(default)]
    pub eval_score: Option<i64>,
    #[serde(default)]
    pub verified: bool,
}

/// `POST /v1/pruf/similar`: marketplace skills that compete with yours.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Similar {
    #[serde(default)]
    pub results: Vec<SimilarSkill>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarSkill {
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub overlap: f64,
    #[serde(default)]
    pub quality: i64,
    #[serde(default)]
    pub verified: bool,
}

/// `POST /v1/pruf/submissions`: a repo queued for crawling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Submission {
    #[serde(default)]
    pub id: String,
    pub repo_url: String,
    #[serde(default)]
    pub status: String,
}

/// One SKILL.md sent to cloud CI.
#[derive(Debug, Clone, Serialize)]
pub struct SkillInput {
    pub path: String,
    pub content: String,
}

/// Body of `POST /v1/pruf/ci/jobs`.
#[derive(Debug, Clone, Serialize)]
pub struct CiJobRequest {
    pub skills: Vec<SkillInput>,
    pub threshold: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prompts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub harnesses: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CiJobCreated {
    pub job_id: String,
    #[serde(default = "default_poll")]
    pub poll_after_secs: u64,
}

fn default_poll() -> u64 {
    3
}

/// `GET /v1/pruf/ci/jobs/:id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CiJob {
    pub job_id: String,
    pub status: String,
    #[serde(default)]
    pub threshold: Option<u8>,
    #[serde(default)]
    pub passed: Option<bool>,
    #[serde(default)]
    pub results: Vec<CiFileResult>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default = "default_poll")]
    pub poll_after_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CiFileResult {
    pub path: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub valid: bool,
    #[serde(default)]
    pub passed: bool,
    #[serde(default)]
    pub quality_score: u8,
    #[serde(default)]
    pub token_count: usize,
    #[serde(default)]
    pub errors: Vec<Finding>,
    #[serde(default)]
    pub warnings: Vec<Finding>,
    #[serde(default)]
    pub parse_error: Option<String>,
    #[serde(default)]
    pub cells: Vec<Cell>,
}

/// Body of `POST /v1/marketplace/listings`.
#[derive(Debug, Clone, Serialize)]
pub struct NewListing {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub vertical: String,
    pub category: String,
    pub price_cents: i64,
    pub version: String,
    pub private: bool,
}

/// `PATCH /v1/marketplace/listings/:slug`: settings to change; `None` keeps one.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ListingSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

impl ListingSettings {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `POST /v1/marketplace/listings/:slug/bundle`.
#[derive(Debug, Clone, Deserialize)]
pub struct UploadUrl {
    pub upload_url: String,
    #[serde(default)]
    pub max_bytes: Option<u64>,
}

/// `POST /v1/marketplace/listings/:slug/bundle/confirm`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleConfirmed {
    pub slug: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub scan: String,
}

/// Errors a command may need to tell apart.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("not logged in, or your session expired. Run `pruf login` (or set PRUF_API_KEY)")]
    Unauthorized,
    #[error("your AgentSkillsPro plan doesn't allow this: {0}")]
    Forbidden(String),
    #[error(
        "`{0}` is a paid skill you haven't bought yet. Buy it at https://www.agentskillspro.com/skills/{0}"
    )]
    PaymentRequired(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    BadRequest(String),
    #[error("too many requests; try again later")]
    RateLimited,
    #[error("the API at {0} doesn't support this yet")]
    Unsupported(String),
    #[error("AgentSkillsPro returned {status}: {message}")]
    Server { status: u16, message: String },
    #[error("couldn't reach {url}: {source}")]
    Network {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("unexpected response from {0}: {1}")]
    Decode(String, String),
}

/// A configured client.
pub struct Client {
    http: reqwest::Client,
    base: String,
    token: Option<String>,
}

const RETRIES: u32 = 3;

impl Client {
    /// Base URL: `PRUF_API_URL`, else saved endpoint, else the default.
    /// Token: `PRUF_API_KEY`, else saved credentials, but only when they were
    /// saved for this same origin: pointing `PRUF_API_URL` at a mirror or a
    /// dev server must not hand it your production login.
    pub fn from_env() -> Result<Self> {
        let creds = auth::load_credentials();
        let base = endpoint_from_env(creds.as_ref());
        let token = match env_api_key() {
            Some(key) => Some(key),
            None => match creds {
                Some(c) if same_origin(&c.endpoint, &base) => Some(c.token),
                Some(c) => {
                    anstream::eprintln!(
                        "\x1b[33mnote:\x1b[0m your saved login is for {}, so pruf won't send it to {base}. Set PRUF_API_KEY to authenticate there.",
                        c.endpoint
                    );
                    None
                }
                None => None,
            },
        };
        Self::new(&base, token)
    }

    /// Refuses plain HTTP except to this machine (or with `PRUF_ALLOW_HTTP=1`):
    /// the bearer token and install bundles travel over this connection.
    pub fn new(base: &str, token: Option<String>) -> Result<Self> {
        check_transport(base)?;
        let http = reqwest::Client::builder()
            .user_agent(format!(
                "pruf/{} ({}-{})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                std::env::consts::ARCH
            ))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .context("couldn't build the HTTP client")?;
        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_string(),
            token,
        })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// The credentials this client would save.
    pub fn credentials(
        &self,
        workspace_id: Option<String>,
        created_by_login: bool,
    ) -> Option<Credentials> {
        Some(Credentials {
            token: self.token.clone()?,
            endpoint: self.base.clone(),
            workspace_id,
            created_by_login,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let mut r = self.http.request(method, self.url(path));
        if let Some(t) = &self.token {
            r = r.bearer_auth(t);
        }
        r
    }

    /// Send, retrying idempotent requests on connect errors and 502/503/504
    /// (the API scales to zero, so the first request can hit a cold start).
    async fn send(
        &self,
        build: impl Fn() -> reqwest::RequestBuilder,
        idempotent: bool,
        path: &str,
    ) -> Result<reqwest::Response, ApiError> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let res = build().send().await;
            let retry = idempotent
                && attempt < RETRIES
                && match &res {
                    Ok(r) => matches!(r.status().as_u16(), 502..=504),
                    Err(e) => e.is_connect() || e.is_timeout(),
                };
            if retry {
                tokio::time::sleep(Duration::from_millis(500 * 2u64.pow(attempt))).await;
                continue;
            }
            // `url` is ours and safe to show; the error's own copy would repeat it.
            return res.map_err(|source| ApiError::Network {
                url: self.url(path),
                source: source.without_url(),
            });
        }
    }

    async fn decode<T: DeserializeOwned>(
        &self,
        res: reqwest::Response,
        subject: &str,
    ) -> Result<T, ApiError> {
        let status = res.status();
        let url = res.url().clone();
        let body = res.text().await.unwrap_or_default();
        if status.is_success() {
            return serde_json::from_str(&body).map_err(|e| {
                ApiError::Decode(format!("{}{}", self.base, url.path()), e.to_string())
            });
        }
        let parsed = serde_json::from_str::<serde_json::Value>(&body).ok();
        let mut message = parsed
            .as_ref()
            .and_then(|v| v["error"].as_str().map(String::from))
            .unwrap_or_else(|| status.canonical_reason().unwrap_or("error").to_string());
        // Scan rejections list what was found, file by file.
        if let Some(findings) = parsed.as_ref().and_then(|v| v["findings"].as_array()) {
            for f in findings {
                let at = match (f["file"].as_str(), f["line"].as_u64()) {
                    (Some(file), Some(line)) => format!("{file}:{line}"),
                    (Some(file), None) => file.to_string(),
                    _ => "SKILL.md".to_string(),
                };
                message.push_str(&format!(
                    "\n  {at}: {} ({})",
                    f["pattern"].as_str().unwrap_or("finding"),
                    f["severity"].as_str().unwrap_or("?")
                ));
            }
        }
        Err(match status.as_u16() {
            401 => ApiError::Unauthorized,
            402 => ApiError::PaymentRequired(subject.to_string()),
            403 => ApiError::Forbidden(message),
            404 => ApiError::NotFound(subject.to_string()),
            409 => ApiError::Conflict(message),
            400 | 413 | 422 => ApiError::BadRequest(message),
            429 => ApiError::RateLimited,
            501 => ApiError::Unsupported(self.base.clone()),
            s => ApiError::Server { status: s, message },
        })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, subject: &str) -> Result<T, ApiError> {
        let res = self
            .send(|| self.request(reqwest::Method::GET, path), true, path)
            .await?;
        self.decode(res, subject).await
    }

    async fn post<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        subject: &str,
    ) -> Result<T, ApiError> {
        let res = self
            .send(
                || self.request(reqwest::Method::POST, path).json(body),
                false,
                path,
            )
            .await?;
        self.decode(res, subject).await
    }

    /// Fail with a clear message if the API doesn't offer `capability`.
    pub async fn require(&self, capability: &str) -> Result<(), ApiError> {
        #[derive(Deserialize)]
        struct Caps {
            #[serde(default)]
            capabilities: Vec<String>,
        }
        let caps: Caps = self.get("/v1/capabilities", "capabilities").await?;
        if caps.capabilities.iter().any(|c| c == capability) {
            Ok(())
        } else {
            Err(ApiError::Unsupported(self.base.clone()))
        }
    }

    pub async fn session(&self) -> Result<serde_json::Value, ApiError> {
        self.get("/v1/auth/session", "session").await
    }

    pub async fn logout(&self) -> Result<(), ApiError> {
        let res = self
            .send(
                || self.request(reqwest::Method::POST, "/v1/auth/logout"),
                false,
                "/v1/auth/logout",
            )
            .await?;
        if res.status().is_success() || res.status().as_u16() == 404 {
            Ok(())
        } else {
            self.decode::<serde_json::Value>(res, "logout")
                .await
                .map(|_| ())
        }
    }

    /// Revoke an API key in the caller's workspace.
    pub async fn revoke_key(&self, id: &str) -> Result<(), ApiError> {
        let path = format!("/v1/auth/keys/{}", urlencode(id));
        let res = self
            .send(
                || self.request(reqwest::Method::DELETE, &path),
                false,
                &path,
            )
            .await?;
        if res.status().is_success() {
            Ok(())
        } else {
            self.decode::<serde_json::Value>(res, "key")
                .await
                .map(|_| ())
        }
    }

    pub async fn device_start(&self) -> Result<DeviceStart, ApiError> {
        self.post("/v1/auth/device/start", &serde_json::json!({}), "login")
            .await
    }

    pub async fn device_poll(&self, device_code: &str) -> Result<DevicePoll, ApiError> {
        let path = "/v1/auth/device/poll";
        let res = self
            .send(
                || {
                    self.http
                        .post(self.url(path))
                        .json(&serde_json::json!({ "device_code": device_code }))
                },
                false,
                path,
            )
            .await?;
        Ok(match res.status().as_u16() {
            200 => DevicePoll::Granted(self.decode(res, "login").await?),
            428 => DevicePoll::Pending,
            429 => DevicePoll::SlowDown,
            403 => DevicePoll::Denied,
            410 => DevicePoll::Expired,
            _ => {
                self.decode::<serde_json::Value>(res, "login").await?;
                DevicePoll::Pending
            }
        })
    }

    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<Skill>, ApiError> {
        let path = format!(
            "/v1/marketplace/search?q={}&limit={limit}",
            urlencode(query)
        );
        self.get(&path, "search").await
    }

    pub async fn skill(&self, slug: &str) -> Result<Skill, ApiError> {
        self.get(&format!("/v1/skills/{}", urlencode(slug)), slug)
            .await
    }

    pub async fn download(&self, slug: &str) -> Result<Download, ApiError> {
        self.get(&format!("/v1/skills/{}/download", urlencode(slug)), slug)
            .await
    }

    /// Fetch a presigned bundle URL, at most `max_bytes` of it. Never sends
    /// our token, and never echoes the URL: it carries its own credential, and
    /// `reqwest::Error` would print it, so every error drops it first.
    pub async fn fetch_bundle(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>> {
        let mut res = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| anyhow::Error::new(e.without_url()))
            .context("couldn't reach the bundle store")?;
        let status = res.status();
        anyhow::ensure!(
            status.is_success(),
            "the bundle store returned {status}{}",
            if status.as_u16() == 404 {
                " (this skill has no packaged bundle yet)"
            } else {
                ""
            }
        );
        let too_big = || {
            anyhow::anyhow!(
                "the bundle is larger than {} MB, the most pruf will install",
                max_bytes / (1024 * 1024)
            )
        };
        if res.content_length().is_some_and(|n| n > max_bytes as u64) {
            return Err(too_big());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res
            .chunk()
            .await
            .map_err(|e| anyhow::Error::new(e.without_url()))
            .context("couldn't read the bundle")?
        {
            if bytes.len() + chunk.len() > max_bytes {
                return Err(too_big());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    pub async fn results(&self, slug: &str) -> Result<SkillResults, ApiError> {
        self.get(
            &format!("/v1/pruf/skills/{}/results", urlencode(slug)),
            slug,
        )
        .await
    }

    pub async fn leaderboard(
        &self,
        limit: usize,
        vertical: Option<&str>,
    ) -> Result<Leaderboard, ApiError> {
        let mut path = format!("/v1/pruf/leaderboard?limit={limit}");
        if let Some(v) = vertical {
            path.push_str(&format!("&vertical={}", urlencode(v)));
        }
        self.get(&path, "leaderboard").await
    }

    /// Marketplace skills whose descriptions overlap `content`'s.
    pub async fn similar(&self, content: &str, limit: usize) -> Result<Similar, ApiError> {
        self.post(
            "/v1/pruf/similar",
            &serde_json::json!({ "content": content, "limit": limit }),
            "similar skills",
        )
        .await
    }

    /// Ask AgentSkillsPro to crawl a public GitHub repo for skills.
    pub async fn submit(&self, repo_url: &str) -> Result<Submission, ApiError> {
        self.post(
            "/v1/pruf/submissions",
            &serde_json::json!({ "repo_url": repo_url }),
            repo_url,
        )
        .await
    }

    pub async fn create_ci_job(&self, req: &CiJobRequest) -> Result<CiJobCreated, ApiError> {
        self.post("/v1/pruf/ci/jobs", req, "cloud CI").await
    }

    pub async fn ci_job(&self, id: &str) -> Result<CiJob, ApiError> {
        self.get(&format!("/v1/pruf/ci/jobs/{}", urlencode(id)), id)
            .await
    }

    pub async fn create_listing(&self, l: &NewListing) -> Result<serde_json::Value, ApiError> {
        self.post("/v1/marketplace/listings", l, &l.slug).await
    }

    /// A URL to upload a bundle to. With `version`, the bundle is that
    /// version (the current one, or a newer one that becomes current on
    /// confirm); without, it replaces the current version's bundle in place.
    pub async fn bundle_upload_url(
        &self,
        slug: &str,
        version: Option<&str>,
    ) -> Result<UploadUrl, ApiError> {
        self.post(
            &format!("/v1/marketplace/listings/{}/bundle", urlencode(slug)),
            &version_body(version),
            slug,
        )
        .await
    }

    /// Change an existing listing's settings (owner only).
    pub async fn update_listing(
        &self,
        slug: &str,
        settings: &ListingSettings,
    ) -> Result<Skill, ApiError> {
        let path = format!("/v1/marketplace/listings/{}", urlencode(slug));
        let res = self
            .send(
                || self.request(reqwest::Method::PATCH, &path).json(settings),
                false,
                &path,
            )
            .await?;
        self.decode(res, slug).await
    }

    /// PUT straight to object storage. No bearer token: the URL is the grant.
    pub async fn put_bundle(&self, url: &str, bytes: Vec<u8>) -> Result<()> {
        let res = self
            .http
            .put(url)
            .header("content-type", "application/zstd")
            .body(bytes)
            .send()
            .await
            .map_err(|e| anyhow::Error::new(e.without_url()))
            .context("couldn't reach the bundle store")?;
        anyhow::ensure!(
            res.status().is_success(),
            "the bundle store rejected the upload ({})",
            res.status()
        );
        Ok(())
    }

    pub async fn confirm_bundle(
        &self,
        slug: &str,
        version: Option<&str>,
    ) -> Result<BundleConfirmed, ApiError> {
        self.post(
            &format!(
                "/v1/marketplace/listings/{}/bundle/confirm",
                urlencode(slug)
            ),
            &version_body(version),
            slug,
        )
        .await
    }
}

/// `{"version": ...}` when a version is named, else `{}` (the current version).
fn version_body(version: Option<&str>) -> serde_json::Value {
    match version {
        Some(v) => serde_json::json!({ "version": v }),
        None => serde_json::json!({}),
    }
}

/// The API base URL: `PRUF_API_URL`, else the saved endpoint, else the default.
pub fn endpoint_from_env(creds: Option<&Credentials>) -> String {
    std::env::var("PRUF_API_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| creds.map(|c| c.endpoint.clone()))
        .unwrap_or_else(|| auth::DEFAULT_ENDPOINT.to_string())
}

/// `PRUF_API_KEY`, if set and non-empty.
pub fn env_api_key() -> Option<String> {
    std::env::var("PRUF_API_KEY").ok().filter(|k| !k.is_empty())
}

/// Whether two endpoints share scheme, host and port.
pub fn same_origin(a: &str, b: &str) -> bool {
    match (reqwest::Url::parse(a), reqwest::Url::parse(b)) {
        (Ok(a), Ok(b)) => a.origin() == b.origin() && a.origin().is_tuple(),
        _ => false,
    }
}

fn is_loopback(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

fn check_transport(base: &str) -> Result<()> {
    let url = reqwest::Url::parse(base)
        .with_context(|| format!("`{base}` isn't a valid API URL (check PRUF_API_URL)"))?;
    match url.scheme() {
        "https" => Ok(()),
        "http" if is_loopback(&url) => Ok(()),
        "http" if std::env::var_os("PRUF_ALLOW_HTTP").is_some_and(|v| v == "1") => Ok(()),
        "http" => anyhow::bail!(
            "refusing to talk to {base} over plain HTTP: your login and downloads would travel unencrypted. Use https, or set PRUF_ALLOW_HTTP=1 on a network you trust"
        ),
        other => anyhow::bail!("`{base}` uses {other}://; the API URL must be https"),
    }
}

/// Percent-encode a path segment or query value.
fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    async fn client(server: &MockServer, token: Option<&str>) -> Client {
        Client::new(&server.uri(), token.map(String::from)).unwrap()
    }

    #[tokio::test]
    async fn search_is_anonymous_and_typed() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/marketplace/search"))
            .and(query_param("q", "code review"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                { "slug": "code-review", "name": "Code Review", "quality": 92, "future_field": 1 }
            ])))
            .mount(&server)
            .await;
        let skills = client(&server, None)
            .await
            .search("code review", 5)
            .await
            .unwrap();
        assert_eq!(skills[0].slug, "code-review");
        assert_eq!(skills[0].price(), "free");
        let reqs = server.received_requests().await.unwrap();
        assert!(reqs[0].headers.get("authorization").is_none());
    }

    #[tokio::test]
    async fn status_codes_map_to_errors() {
        let server = MockServer::start().await;
        for (code, slug) in [
            (401, "a"),
            (402, "b"),
            (404, "c"),
            (409, "d"),
            (429, "e"),
            (501, "f"),
        ] {
            Mock::given(method("GET"))
                .and(path(format!("/v1/skills/{slug}")))
                .respond_with(
                    ResponseTemplate::new(code)
                        .set_body_json(serde_json::json!({ "error": "nope" })),
                )
                .mount(&server)
                .await;
        }
        let c = client(&server, Some("aspk_x")).await;
        assert!(matches!(c.skill("a").await, Err(ApiError::Unauthorized)));
        assert!(matches!(
            c.skill("b").await,
            Err(ApiError::PaymentRequired(_))
        ));
        assert!(matches!(c.skill("c").await, Err(ApiError::NotFound(_))));
        assert!(matches!(c.skill("d").await, Err(ApiError::Conflict(m)) if m == "nope"));
        assert!(matches!(c.skill("e").await, Err(ApiError::RateLimited)));
        assert!(matches!(c.skill("f").await, Err(ApiError::Unsupported(_))));
    }

    #[tokio::test]
    async fn retries_cold_start() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/skills/x"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/skills/x"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "slug": "x", "name": "X" })),
            )
            .mount(&server)
            .await;
        assert_eq!(
            client(&server, None).await.skill("x").await.unwrap().slug,
            "x"
        );
    }

    #[tokio::test]
    async fn bearer_sent_to_api_but_not_to_presigned_urls() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/auth/session"))
            .and(header("authorization", "Bearer aspk_secret"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "workspace_id": "ws_1" })),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/bucket/b.tar.zst"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"bytes".to_vec()))
            .mount(&server)
            .await;
        Mock::given(method("PUT"))
            .and(path("/bucket/up"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let c = client(&server, Some("aspk_secret")).await;
        c.session().await.unwrap();
        c.fetch_bundle(&format!("{}/bucket/b.tar.zst?sig=1", server.uri()), 1024)
            .await
            .unwrap();
        c.put_bundle(&format!("{}/bucket/up?sig=1", server.uri()), vec![1])
            .await
            .unwrap();

        let reqs: Vec<Request> = server.received_requests().await.unwrap();
        for r in reqs.iter().filter(|r| r.url.path().starts_with("/bucket")) {
            assert!(
                r.headers.get("authorization").is_none(),
                "token leaked to {}",
                r.url.path()
            );
        }
    }

    #[tokio::test]
    async fn device_poll_states() {
        let server = MockServer::start().await;
        for (code, dc) in [(428, "p"), (429, "s"), (403, "d"), (410, "e")] {
            Mock::given(method("POST"))
                .and(path("/v1/auth/device/poll"))
                .and(wiremock::matchers::body_json(
                    serde_json::json!({ "device_code": dc }),
                ))
                .respond_with(ResponseTemplate::new(code))
                .mount(&server)
                .await;
        }
        Mock::given(method("POST"))
            .and(path("/v1/auth/device/poll"))
            .and(wiremock::matchers::body_json(serde_json::json!({ "device_code": "g" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                serde_json::json!({ "status": "granted", "token": "aspk_new", "workspace_id": "ws_1" }),
            ))
            .mount(&server)
            .await;
        let c = client(&server, None).await;
        assert!(matches!(
            c.device_poll("p").await.unwrap(),
            DevicePoll::Pending
        ));
        assert!(matches!(
            c.device_poll("s").await.unwrap(),
            DevicePoll::SlowDown
        ));
        assert!(matches!(
            c.device_poll("d").await.unwrap(),
            DevicePoll::Denied
        ));
        assert!(matches!(
            c.device_poll("e").await.unwrap(),
            DevicePoll::Expired
        ));
        match c.device_poll("g").await.unwrap() {
            DevicePoll::Granted(g) => assert_eq!(g.token, "aspk_new"),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn require_checks_capabilities() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/capabilities"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(
                    serde_json::json!({ "capabilities": ["search", "pruf_results"] }),
                ),
            )
            .mount(&server)
            .await;
        let c = client(&server, None).await;
        assert!(c.require("pruf_results").await.is_ok());
        assert!(matches!(
            c.require("pruf_ci").await,
            Err(ApiError::Unsupported(_))
        ));
    }

    /// Presigned URLs carry their own credential; no error may print one.
    #[tokio::test]
    async fn transfer_errors_never_print_the_presigned_url() {
        let server = MockServer::start().await;
        // A redirect to a port nothing listens on, and a redirect loop.
        Mock::given(method("GET"))
            .and(path("/bucket/hop"))
            .respond_with(ResponseTemplate::new(302).insert_header(
                "location",
                "http://127.0.0.1:9/next?X-Amz-Signature=SECRET2",
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/bucket/loop"))
            .respond_with(ResponseTemplate::new(302).insert_header(
                "location",
                format!("{}/bucket/loop?X-Amz-Signature=SECRET3", server.uri()).as_str(),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/bucket/gone"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        let c = client(&server, Some("aspk_secret")).await;
        let urls = [
            "http://127.0.0.1:9/b.tar.zst?X-Amz-Signature=SECRET1".to_string(),
            format!("{}/bucket/hop?X-Amz-Signature=SECRET1", server.uri()),
            format!("{}/bucket/loop?X-Amz-Signature=SECRET1", server.uri()),
            format!("{}/bucket/gone?X-Amz-Signature=SECRET1", server.uri()),
        ];
        for url in &urls {
            let err = c.fetch_bundle(url, 1024).await.unwrap_err();
            for shown in [format!("{err:#}"), format!("{err:?}")] {
                assert!(!shown.contains("SECRET"), "leaked in: {shown}");
                assert!(!shown.contains("X-Amz"), "leaked in: {shown}");
            }
            let err = c.put_bundle(url, vec![1]).await.unwrap_err();
            for shown in [format!("{err:#}"), format!("{err:?}")] {
                assert!(!shown.contains("SECRET"), "leaked in: {shown}");
            }
        }
    }

    #[tokio::test]
    async fn fetch_bundle_stops_at_the_size_cap() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/bucket/big"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0u8; 4096]))
            .mount(&server)
            .await;
        let c = client(&server, None).await;
        let url = format!("{}/bucket/big", server.uri());
        assert!(c.fetch_bundle(&url, 4096).await.is_ok());
        let err = c.fetch_bundle(&url, 4095).await.unwrap_err();
        assert!(err.to_string().contains("larger than"), "{err:#}");
    }

    #[test]
    fn origins() {
        assert!(same_origin(
            "https://api.agentskillspro.com",
            "https://api.agentskillspro.com/"
        ));
        assert!(same_origin(
            "https://api.agentskillspro.com:443",
            "https://api.agentskillspro.com"
        ));
        assert!(!same_origin(
            "https://api.agentskillspro.com",
            "https://api.agentskillspro.com.evil.dev"
        ));
        assert!(!same_origin(
            "https://api.agentskillspro.com",
            "http://api.agentskillspro.com"
        ));
        assert!(!same_origin(
            "http://127.0.0.1:8080",
            "http://127.0.0.1:8081"
        ));
        assert!(!same_origin("not a url", "not a url"));
    }

    #[test]
    fn plain_http_only_to_this_machine() {
        assert!(check_transport("https://api.agentskillspro.com").is_ok());
        assert!(check_transport("http://localhost:8080").is_ok());
        assert!(check_transport("http://127.0.0.1:18086").is_ok());
        assert!(check_transport("http://[::1]:8080").is_ok());
        assert!(check_transport("ftp://api.agentskillspro.com").is_err());
        assert!(check_transport("api.agentskillspro.com").is_err());
        if std::env::var_os("PRUF_ALLOW_HTTP").is_none() {
            let err = check_transport("http://api.agentskillspro.com").unwrap_err();
            assert!(err.to_string().contains("plain HTTP"));
        }
    }

    #[test]
    fn urlencode_escapes() {
        assert_eq!(urlencode("code review/x"), "code%20review%2Fx");
    }
}
