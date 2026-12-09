use serde_json::json;
use std::path::PathBuf;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[tokio::test]
async fn test_audit_valid_skill() {
    let skill_path = fixtures_dir().join("review.skill.md");
    let args = json!({
        "skill_path": skill_path.to_str().unwrap(),
        "include_runtime": false
    });

    let result = pruf_mcp::tools::audit::handle(args).await.unwrap();

    // Should return MCP content format
    let content = result["content"].as_array().unwrap();
    assert!(!content.is_empty());

    let text = content[0]["text"].as_str().unwrap();
    let analysis: serde_json::Value = serde_json::from_str(text).unwrap();

    // Valid skill should pass
    assert!(analysis["static_analysis"]["valid"].as_bool().unwrap());
    assert!(
        analysis["static_analysis"]["quality_score"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    assert_eq!(
        analysis["static_analysis"]["errors"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
}

#[tokio::test]
async fn test_audit_minimal_skill() {
    let skill_path = fixtures_dir().join("minimal.skill.md");
    let args = json!({
        "skill_path": skill_path.to_str().unwrap(),
        "include_runtime": false
    });

    let result = pruf_mcp::tools::audit::handle(args).await.unwrap();
    let content = result["content"].as_array().unwrap();
    let text = content[0]["text"].as_str().unwrap();
    let analysis: serde_json::Value = serde_json::from_str(text).unwrap();

    // Minimal skill should have warnings
    let warnings = analysis["static_analysis"]["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty());
}

#[tokio::test]
async fn test_audit_low_trigger_skill() {
    let skill_path = fixtures_dir().join("low_trigger.skill.md");
    let args = json!({
        "skill_path": skill_path.to_str().unwrap(),
        "include_runtime": false
    });

    let result = pruf_mcp::tools::audit::handle(args).await.unwrap();
    let content = result["content"].as_array().unwrap();
    let text = content[0]["text"].as_str().unwrap();
    let analysis: serde_json::Value = serde_json::from_str(text).unwrap();

    // Low trigger skill should have warnings about missing fields
    let warnings = analysis["static_analysis"]["warnings"].as_array().unwrap();
    assert!(
        !warnings.is_empty(),
        "Low-trigger skill should have warnings"
    );
}

#[tokio::test]
async fn test_runtime_skipped_when_agent_missing() {
    let content = std::fs::read_to_string(fixtures_dir().join("review.skill.md")).unwrap();
    let skill = pruf_core::parse_skill(&content).unwrap();
    let config = pruf_harness::HarnessConfig {
        binary_path: Some("/nonexistent/pruf-test-agent".into()),
        ..Default::default()
    };

    let runtime = pruf_mcp::tools::audit::runtime_analysis(&skill, "claude", config)
        .await
        .unwrap();

    assert_eq!(runtime["status"], "skipped");
    assert!(runtime.get("smoke_test_passed").is_none());
}

#[tokio::test]
async fn test_audit_nonexistent_file() {
    let args = json!({
        "skill_path": "/nonexistent/path/SKILL.md",
        "include_runtime": false
    });

    let result = pruf_mcp::tools::audit::handle(args).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_audit_invalid_arguments() {
    let args = json!({});

    let result = pruf_mcp::tools::audit::handle(args).await;
    assert!(result.is_err());
}
