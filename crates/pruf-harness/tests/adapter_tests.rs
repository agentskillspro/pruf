use std::time::Duration;

use pruf_harness::{
    AiderHarness, ClaudeCodeHarness, CodexHarness, CursorHarness, DroidHarness, ExecutionResult,
    Harness, HarnessConfig, HarnessError, HarnessType, OpencodeHarness, create_harness,
};

// ---------------------------------------------------------------------------
// 1. Factory tests
// ---------------------------------------------------------------------------

#[test]
fn factory_creates_claude_code_harness() {
    let h = create_harness(HarnessType::ClaudeCode, HarnessConfig::default());
    assert_eq!(h.harness_type(), HarnessType::ClaudeCode);
}

#[test]
fn factory_creates_codex_harness() {
    let h = create_harness(HarnessType::Codex, HarnessConfig::default());
    assert_eq!(h.harness_type(), HarnessType::Codex);
}

#[test]
fn factory_creates_opencode_harness() {
    let h = create_harness(HarnessType::Opencode, HarnessConfig::default());
    assert_eq!(h.harness_type(), HarnessType::Opencode);
}

#[test]
fn factory_creates_cursor_harness() {
    let h = create_harness(HarnessType::Cursor, HarnessConfig::default());
    assert_eq!(h.harness_type(), HarnessType::Cursor);
}

#[test]
fn factory_creates_aider_harness() {
    let h = create_harness(HarnessType::Aider, HarnessConfig::default());
    assert_eq!(h.harness_type(), HarnessType::Aider);
}

#[test]
fn factory_creates_droid_harness() {
    let h = create_harness(HarnessType::Droid, HarnessConfig::default());
    assert_eq!(h.harness_type(), HarnessType::Droid);
}

#[test]
fn direct_construction_matches_harness_type() {
    assert_eq!(
        ClaudeCodeHarness::new(HarnessConfig::default()).harness_type(),
        HarnessType::ClaudeCode
    );
    assert_eq!(
        CodexHarness::new(HarnessConfig::default()).harness_type(),
        HarnessType::Codex
    );
    assert_eq!(
        OpencodeHarness::new(HarnessConfig::default()).harness_type(),
        HarnessType::Opencode
    );
    assert_eq!(
        CursorHarness::new(HarnessConfig::default()).harness_type(),
        HarnessType::Cursor
    );
    assert_eq!(
        AiderHarness::new(HarnessConfig::default()).harness_type(),
        HarnessType::Aider
    );
    assert_eq!(
        DroidHarness::new(HarnessConfig::default()).harness_type(),
        HarnessType::Droid
    );
}

// ---------------------------------------------------------------------------
// 2. HarnessType parsing
// ---------------------------------------------------------------------------

#[test]
fn parse_claude_code_variants() {
    assert_eq!(
        "claude-code".parse::<HarnessType>().unwrap(),
        HarnessType::ClaudeCode
    );
    assert_eq!(
        "claude".parse::<HarnessType>().unwrap(),
        HarnessType::ClaudeCode
    );
    assert_eq!(
        "claudecode".parse::<HarnessType>().unwrap(),
        HarnessType::ClaudeCode
    );
}

#[test]
fn parse_codex_variants() {
    assert_eq!("codex".parse::<HarnessType>().unwrap(), HarnessType::Codex);
    assert_eq!(
        "codex-cli".parse::<HarnessType>().unwrap(),
        HarnessType::Codex
    );
}

#[test]
fn parse_opencode() {
    assert_eq!(
        "opencode".parse::<HarnessType>().unwrap(),
        HarnessType::Opencode
    );
}

#[test]
fn parse_cursor() {
    assert_eq!(
        "cursor".parse::<HarnessType>().unwrap(),
        HarnessType::Cursor
    );
}

#[test]
fn parse_aider() {
    assert_eq!("aider".parse::<HarnessType>().unwrap(), HarnessType::Aider);
}

#[test]
fn parse_droid() {
    assert_eq!("droid".parse::<HarnessType>().unwrap(), HarnessType::Droid);
}

#[test]
fn parse_case_insensitive() {
    assert_eq!(
        "Claude-Code".parse::<HarnessType>().unwrap(),
        HarnessType::ClaudeCode
    );
    assert_eq!("CODEX".parse::<HarnessType>().unwrap(), HarnessType::Codex);
    assert_eq!("AIDER".parse::<HarnessType>().unwrap(), HarnessType::Aider);
}

#[test]
fn parse_invalid_returns_error() {
    let result = "not-a-harness".parse::<HarnessType>();
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(
        matches!(err, HarnessError::UnknownHarness(ref s) if s == "not-a-harness"),
        "Expected UnknownHarness error, got: {err:?}"
    );
}

#[test]
fn parse_empty_string_returns_error() {
    assert!("".parse::<HarnessType>().is_err());
}

// ---------------------------------------------------------------------------
// 3. HarnessType Display round-trips
// ---------------------------------------------------------------------------

#[test]
fn display_round_trip() {
    let types = [
        HarnessType::ClaudeCode,
        HarnessType::Codex,
        HarnessType::Opencode,
        HarnessType::Cursor,
        HarnessType::Aider,
        HarnessType::Droid,
    ];
    for t in types {
        let s = t.to_string();
        let parsed: HarnessType = s.parse().unwrap();
        assert_eq!(parsed, t, "Round-trip failed for {t:?}");
    }
}

// ---------------------------------------------------------------------------
// 4. Config tests
// ---------------------------------------------------------------------------

#[test]
fn default_config_has_reasonable_values() {
    let cfg = HarnessConfig::default();
    assert!(cfg.binary_path.is_none());
    assert!(cfg.working_dir.is_none());
    assert!(cfg.env.is_empty());
    assert_eq!(cfg.timeout, Duration::from_secs(120));
    assert!(cfg.model.is_none());
    assert!(cfg.api_key.is_none());
    assert!(cfg.extra_args.is_empty());
}

#[test]
fn config_builder_model() {
    let cfg = HarnessConfig::default().model("claude-sonnet-4");
    assert_eq!(cfg.model.as_deref(), Some("claude-sonnet-4"));
}

#[test]
fn config_builder_api_key() {
    let cfg = HarnessConfig::default().api_key("sk-test-key");
    assert_eq!(cfg.api_key.as_deref(), Some("sk-test-key"));
}

#[test]
fn config_builder_timeout() {
    let cfg = HarnessConfig::default().timeout(Duration::from_secs(300));
    assert_eq!(cfg.timeout, Duration::from_secs(300));
}

#[test]
fn config_builder_env() {
    let cfg = HarnessConfig::default().env("FOO", "bar").env("BAZ", "qux");
    assert_eq!(cfg.env.get("FOO").unwrap(), "bar");
    assert_eq!(cfg.env.get("BAZ").unwrap(), "qux");
}

#[test]
fn config_builder_chaining() {
    let cfg = HarnessConfig::default()
        .model("gpt-4")
        .api_key("key123")
        .timeout(Duration::from_secs(60))
        .env("DEBUG", "true");

    assert_eq!(cfg.model.as_deref(), Some("gpt-4"));
    assert_eq!(cfg.api_key.as_deref(), Some("key123"));
    assert_eq!(cfg.timeout, Duration::from_secs(60));
    assert_eq!(cfg.env.get("DEBUG").unwrap(), "true");
}

#[test]
fn config_with_binary() {
    let cfg = HarnessConfig::with_binary("/usr/local/bin/claude".into());
    assert_eq!(
        cfg.binary_path.as_ref().unwrap().to_str().unwrap(),
        "/usr/local/bin/claude"
    );
    // Other fields remain at defaults
    assert_eq!(cfg.timeout, Duration::from_secs(120));
    assert!(cfg.model.is_none());
}

// ---------------------------------------------------------------------------
// 5. ExecutionResult defaults
// ---------------------------------------------------------------------------

#[test]
fn execution_result_fields() {
    let result = ExecutionResult {
        triggered: true,
        output: "Hello, world!".to_string(),
        tokens_used: 42,
        latency_ms: 1500,
        trace: None,
        invoked_skills: Vec::new(),
        failed_invocations: Vec::new(),
    };

    assert!(result.triggered);
    assert_eq!(result.output, "Hello, world!");
    assert_eq!(result.tokens_used, 42);
    assert_eq!(result.latency_ms, 1500);
    assert!(result.trace.is_none());
}

#[test]
fn execution_result_not_triggered() {
    let result = ExecutionResult {
        triggered: false,
        output: String::new(),
        tokens_used: 0,
        latency_ms: 50,
        trace: None,
        invoked_skills: Vec::new(),
        failed_invocations: Vec::new(),
    };

    assert!(!result.triggered);
    assert!(result.output.is_empty());
    assert_eq!(result.tokens_used, 0);
}

#[test]
fn execution_result_clone() {
    let result = ExecutionResult {
        triggered: true,
        output: "test output".to_string(),
        tokens_used: 100,
        latency_ms: 200,
        trace: None,
        invoked_skills: Vec::new(),
        failed_invocations: Vec::new(),
    };

    let cloned = result.clone();
    assert_eq!(cloned.triggered, result.triggered);
    assert_eq!(cloned.output, result.output);
    assert_eq!(cloned.tokens_used, result.tokens_used);
    assert_eq!(cloned.latency_ms, result.latency_ms);
}

#[test]
fn execution_result_debug() {
    let result = ExecutionResult {
        triggered: true,
        output: "test".to_string(),
        tokens_used: 10,
        latency_ms: 100,
        trace: None,
        invoked_skills: Vec::new(),
        failed_invocations: Vec::new(),
    };
    let debug_str = format!("{result:?}");
    assert!(debug_str.contains("triggered: true"));
    assert!(debug_str.contains("tokens_used: 10"));
}

// ---------------------------------------------------------------------------
// 6. Availability tests (ignored -- require actual binaries installed)
// ---------------------------------------------------------------------------

#[tokio::test]
#[ignore]
async fn claude_code_is_available_does_not_panic() {
    let h = ClaudeCodeHarness::new(HarnessConfig::default());
    let _ = h.is_available().await;
}

#[tokio::test]
#[ignore]
async fn codex_is_available_does_not_panic() {
    let h = CodexHarness::new(HarnessConfig::default());
    let _ = h.is_available().await;
}

#[tokio::test]
#[ignore]
async fn opencode_is_available_does_not_panic() {
    let h = OpencodeHarness::new(HarnessConfig::default());
    let _ = h.is_available().await;
}

#[tokio::test]
#[ignore]
async fn cursor_is_available_does_not_panic() {
    let h = CursorHarness::new(HarnessConfig::default());
    let _ = h.is_available().await;
}

#[tokio::test]
#[ignore]
async fn aider_is_available_does_not_panic() {
    let h = AiderHarness::new(HarnessConfig::default());
    let _ = h.is_available().await;
}

#[tokio::test]
#[ignore]
async fn droid_is_available_does_not_panic() {
    let h = DroidHarness::new(HarnessConfig::default());
    let _ = h.is_available().await;
}

#[tokio::test]
#[ignore]
async fn claude_code_list_models_does_not_panic() {
    let h = ClaudeCodeHarness::new(HarnessConfig::default());
    let models = h.list_models().await;
    assert!(models.is_ok());
}

#[tokio::test]
#[ignore]
async fn factory_harness_is_available_does_not_panic() {
    let harness_types = [
        HarnessType::ClaudeCode,
        HarnessType::Codex,
        HarnessType::Opencode,
        HarnessType::Cursor,
        HarnessType::Aider,
        HarnessType::Droid,
    ];
    for ht in harness_types {
        let h = create_harness(ht, HarnessConfig::default());
        let _ = h.is_available().await;
    }
}

// ---------------------------------------------------------------------------
// 7. Error variant tests
// ---------------------------------------------------------------------------

#[test]
fn harness_error_display() {
    let err = HarnessError::UnknownHarness("foo".to_string());
    assert_eq!(err.to_string(), "Unknown harness: foo");

    let err = HarnessError::NotAvailable("claude".to_string());
    assert_eq!(err.to_string(), "Harness not available: claude");

    let err = HarnessError::Timeout(5000);
    assert_eq!(err.to_string(), "Timeout after 5000ms");

    let err = HarnessError::ExecutionFailed("bad exit".to_string());
    assert_eq!(err.to_string(), "Execution failed: bad exit");

    let err = HarnessError::Config("missing key".to_string());
    assert_eq!(err.to_string(), "Configuration error: missing key");
}
