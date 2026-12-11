//! WebAssembly bindings for `pruf-core`.
//!
//! Thin `wasm_bindgen` wrappers over the pure (no-I/O) functions of `pruf-core`,
//! so a browser can lint a `SKILL.md`, diagnose triggers, and count tokens with
//! zero backend calls. Powers the `pruf.agentskillspro.com` playground.
//!
//! Only the fs-free surface is exposed — `SkillArena::from_directory` (which reads
//! a skills directory) is intentionally omitted.

use pruf_core::{
    LintConfig, count_tokens, lint_skill, parse_skill, prompt_coverage, skill_text, suggest_rewrite,
};
use wasm_bindgen::prelude::*;

fn err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

/// Parse + lint a SKILL.md with the default config. Returns JSON `{ skill, lint }`.
#[wasm_bindgen]
pub fn check(content: &str) -> Result<String, JsValue> {
    let skill = parse_skill(content).map_err(err)?;
    let lint = lint_skill(&skill, &LintConfig::default());
    serde_json::to_string(&serde_json::json!({ "skill": skill, "lint": lint })).map_err(err)
}

/// Parse a SKILL.md into a `Skill`. Returns the skill as JSON.
#[wasm_bindgen]
pub fn parse(content: &str) -> Result<String, JsValue> {
    let skill = parse_skill(content).map_err(err)?;
    serde_json::to_string(&skill).map_err(err)
}

/// Count tokens in text (tiktoken cl100k_base, embedded — no network).
#[wasm_bindgen]
pub fn tokens(text: &str) -> Result<usize, JsValue> {
    count_tokens(text).map_err(err)
}

/// How much of `prompt` a SKILL.md covers: `{ score, matched, missing }` as
/// JSON, the share of the prompt's key words its name and description use.
#[wasm_bindgen]
pub fn overlap(content: &str, prompt: &str) -> Result<String, JsValue> {
    let skill = parse_skill(content).map_err(err)?;
    serde_json::to_string(&prompt_coverage(&skill_text(&skill), prompt)).map_err(err)
}

/// Suggest a rewrite for a skill given prompts it failed to fire on.
/// `failed_prompts_json` is a JSON array of strings. Returns the suggestion as JSON.
#[wasm_bindgen]
pub fn rewrite(content: &str, failed_prompts_json: &str) -> Result<String, JsValue> {
    let skill = parse_skill(content).map_err(err)?;
    let prompts: Vec<String> = serde_json::from_str(failed_prompts_json).map_err(err)?;
    let refs: Vec<&str> = prompts.iter().map(String::as_str).collect();
    serde_json::to_string(&suggest_rewrite(&skill, &refs)).map_err(err)
}

/// Explain whether a skill will fire for a prompt — the same diagnosis as
/// `pruf why-not`. Returns `{ diagnosis, threshold, low_threshold }` as JSON.
#[wasm_bindgen]
pub fn why_not(content: &str, prompt: &str) -> Result<String, JsValue> {
    use pruf_core::diagnose::{LOW_OVERLAP_THRESHOLD, OVERLAP_THRESHOLD};
    let skill = parse_skill(content).map_err(err)?;
    let diagnosis = pruf_core::why_not(&skill, prompt, &[]);
    serde_json::to_string(&serde_json::json!({
        "diagnosis": diagnosis,
        "threshold": OVERLAP_THRESHOLD,
        "low_threshold": LOW_OVERLAP_THRESHOLD,
    }))
    .map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = "---\nname: code-review\ndescription: Review pull requests for bugs. Use when the user asks to review a PR.\n---\n# Review\n";

    #[test]
    fn check_returns_lint_json() {
        let v: serde_json::Value = serde_json::from_str(&check(SKILL).unwrap()).unwrap();
        assert_eq!(v["lint"]["valid"], true);
        assert_eq!(v["skill"]["name"], "code-review");
    }

    #[test]
    fn why_not_matches_cli_thresholds() {
        let v: serde_json::Value =
            serde_json::from_str(&why_not(SKILL, "save my changes").unwrap()).unwrap();
        assert_eq!(v["threshold"], 0.6);
        assert_eq!(v["diagnosis"]["failure_mode"], "description_mismatch");
    }
}
