//! Skill linting
//!
//! Rules come from two sources, and messages say which: the Agent Skills
//! specification (agentskills.io) and pruf's own quality policies. Claude
//! Code itself is more lenient than the spec (it falls back to the directory
//! name and the first paragraph), so a spec error means "not portable", not
//! necessarily "Claude Code ignores it".

use crate::types::Skill;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Configuration for the linter
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintConfig {
    /// Maximum allowed token count
    pub max_tokens: usize,

    /// Require a description
    pub require_description: bool,

    /// Require at least one trigger
    pub require_triggers: bool,

    /// Minimum description length
    pub min_description_length: usize,

    /// Maximum description length
    pub max_description_length: usize,

    /// Warn on missing author
    pub warn_missing_author: bool,

    /// Warn on missing version
    pub warn_missing_version: bool,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            max_tokens: 10000,
            require_description: true,
            require_triggers: false, // Many skills don't use explicit triggers
            min_description_length: 10,
            max_description_length: 500,
            warn_missing_author: false, // `author` isn't part of the Agent Skills spec
            warn_missing_version: false,
        }
    }
}

/// Result of linting a skill
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintResult {
    /// Whether the skill is valid (no errors)
    pub valid: bool,

    /// Lint errors (must fix)
    pub errors: Vec<LintError>,

    /// Lint warnings (should fix)
    pub warnings: Vec<LintWarning>,

    /// Token count
    pub token_count: usize,

    /// Quality score (0-100)
    pub quality_score: u8,
}

/// A lint error
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintError {
    /// Error code
    pub code: String,

    /// Error message
    pub message: String,

    /// Line number (if applicable)
    pub line: Option<usize>,

    /// A concrete edit that resolves it, when pruf can name one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// A lint warning
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintWarning {
    /// Warning code
    pub code: String,

    /// Warning message
    pub message: String,

    /// Line number (if applicable)
    pub line: Option<usize>,

    /// A concrete edit that resolves it, when pruf can name one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// Lint a skill against the configuration
pub fn lint_skill(skill: &Skill, config: &LintConfig) -> LintResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    // Check token count
    if skill.token_count > config.max_tokens {
        errors.push(LintError {
            code: "E001".to_string(),
            message: format!(
                "Token count {} exceeds pruf's limit of {}",
                skill.token_count, config.max_tokens
            ),
            line: None,
            fix: None,
        });
    }

    // Frontmatter: the spec requires one, with a name.
    if !skill.frontmatter.present {
        errors.push(LintError {
            code: "E005".to_string(),
            message: "No YAML frontmatter (required by the Agent Skills spec). Claude Code and \
                      Codex may still load this skill, named after its folder, but agents \
                      that follow the spec skip it and none can read a description to match \
                      prompts against"
                .to_string(),
            line: Some(1),
            fix: None,
        });
    } else if !skill.frontmatter.name {
        errors.push(LintError {
            code: "E005".to_string(),
            message: "Frontmatter has no `name` (required by the spec; Claude Code uses the directory name)".to_string(),
            line: Some(1),
            fix: None,
        });
    } else {
        check_name(&skill.name, &mut errors, &mut warnings);
    }

    // Check description (only the frontmatter description is shown to Claude)
    if config.require_description {
        match skill
            .description
            .as_deref()
            .filter(|_| skill.frontmatter.description)
        {
            None => {
                errors.push(LintError {
                    code: "E002".to_string(),
                    message: "No `description` in frontmatter (required by the spec; agents match prompts against it)"
                        .to_string(),
                    line: None,
                    fix: None,
                });
            }
            Some(desc) => {
                let len = desc.chars().count();
                if len < config.min_description_length {
                    errors.push(LintError {
                        code: "E003".to_string(),
                        message: format!(
                            "Description too short ({} chars; pruf's minimum is {})",
                            len, config.min_description_length
                        ),
                        line: None,
                        fix: None,
                    });
                }
                if len > MAX_DESCRIPTION_CHARS {
                    errors.push(LintError {
                        code: "E007".to_string(),
                        message: format!(
                            "Description is {len} chars; the Agent Skills spec allows at most {MAX_DESCRIPTION_CHARS}"
                        ),
                        line: None,
                        fix: None,
                    });
                } else if len > config.max_description_length {
                    warnings.push(LintWarning {
                        code: "W001".to_string(),
                        message: format!(
                            "Description may be too long ({} chars; pruf recommends at most {})",
                            len, config.max_description_length
                        ),
                        line: None,
                        fix: None,
                    });
                }
                if has_xml_tag(desc) {
                    errors.push(LintError {
                        code: "E007".to_string(),
                        message: "Description can't contain XML tags (the Claude API rejects them)"
                            .to_string(),
                        line: None,
                        fix: None,
                    });
                }
                if !says_when_to_use(desc) {
                    warnings.push(LintWarning {
                        code: "W007".to_string(),
                        message: "Description doesn't say when to use it (add \"Use when ...\")"
                            .to_string(),
                        line: None,
                        fix: None,
                    });
                }
            }
        }
    }

    // Body size: Claude recommends keeping SKILL.md under ~5k tokens.
    if skill.token_count > RECOMMENDED_MAX_TOKENS && skill.token_count <= config.max_tokens {
        warnings.push(LintWarning {
            code: "W008".to_string(),
            message: format!(
                "SKILL.md body is {} tokens; keep it under {RECOMMENDED_MAX_TOKENS} and move detail into referenced files",
                skill.token_count
            ),
            line: None,
            fix: None,
        });
    }

    // Check triggers
    if config.require_triggers && skill.metadata.triggers.is_empty() {
        errors.push(LintError {
            code: "E004".to_string(),
            message: "No triggers defined".to_string(),
            line: None,
            fix: None,
        });
    }

    // Check author
    if config.warn_missing_author && skill.author.is_none() {
        warnings.push(LintWarning {
            code: "W002".to_string(),
            message: "Missing author field".to_string(),
            line: None,
            fix: None,
        });
    }

    // Check version
    if config.warn_missing_version && skill.version.is_none() {
        warnings.push(LintWarning {
            code: "W003".to_string(),
            message: "Missing version field".to_string(),
            line: None,
            fix: None,
        });
    }

    // Check for common issues in content
    check_content_issues(
        &skill.content,
        skill.frontmatter.body_line_offset,
        &mut warnings,
    );

    fill_fixes(skill, None, &mut errors, &mut warnings);

    // Calculate quality score
    let quality_score = calculate_quality_score(skill, &errors, &warnings);

    LintResult {
        valid: errors.is_empty(),
        errors,
        warnings,
        token_count: skill.token_count,
        quality_score,
    }
}

/// Lint a skill read from `path` (its SKILL.md file or skill directory).
///
/// Adds the checks that need the file's location, such as the spec's rule
/// that `name` matches the skill's directory (W010).
pub fn lint_skill_at(skill: &Skill, config: &LintConfig, path: &Path) -> LintResult {
    let mut result = lint_skill(skill, config);
    if let Some(dir) = skill_dir_name(path)
        && skill.frontmatter.name
        && skill.name != dir
    {
        result.warnings.push(LintWarning {
            code: "W010".to_string(),
            message: format!(
                "Name `{}` doesn't match its directory `{dir}` (the Agent Skills spec requires them to match)",
                skill.name
            ),
            line: None,
            fix: None,
        });
        result.quality_score = calculate_quality_score(skill, &result.errors, &result.warnings);
    }
    let dir = skill_dir_name(path);
    fill_fixes(
        skill,
        dir.as_deref(),
        &mut result.errors,
        &mut result.warnings,
    );
    result
}

/// `raw` turned into a name the spec accepts: lowercase ASCII letters, digits
/// and single hyphens, at most 64 chars. Empty if nothing usable remains.
pub fn suggested_name(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut out: String = out.trim_matches('-').chars().take(MAX_NAME_CHARS).collect();
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Attach a concrete fix to each finding. `dir` is the skill's directory
/// name when known: the spec wants `name` to match it.
fn fill_fixes(
    skill: &Skill,
    dir: Option<&str>,
    errors: &mut [LintError],
    warnings: &mut [LintWarning],
) {
    // The name to suggest: the directory's (the spec wants them equal), else
    // the skill's own, made valid.
    let name = Some(dir.map(suggested_name).unwrap_or_default())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| suggested_name(&skill.name));
    let name = if name.is_empty() {
        "my-skill".to_string()
    } else {
        name
    };
    const DESCRIPTION: &str = "<what it does>. Use when <the requests it should handle>.";
    for e in errors.iter_mut() {
        e.fix = match e.code.as_str() {
            "E001" => Some(
                "Move detail out of SKILL.md into files it links to (e.g. references/details.md)"
                    .to_string(),
            ),
            // With no frontmatter at all, E005's fix already adds one.
            "E002" if !skill.frontmatter.present => None,
            "E002" => Some(format!(
                "Add to the frontmatter: description: {DESCRIPTION}"
            )),
            "E003" => Some(format!(
                "Say what the skill does and when to use it: description: {DESCRIPTION}"
            )),
            "E004" => Some("Add `triggers:` with example requests".to_string()),
            // Without frontmatter the name comes from the heading, which says
            // what the skill is better than a placeholder directory name does.
            "E005" if !skill.frontmatter.present => {
                let titled = suggested_name(&skill.name);
                let block = |n: &str| {
                    format!("Start SKILL.md with:\n---\nname: {n}\ndescription: {DESCRIPTION}\n---")
                };
                Some(match dir.map(suggested_name) {
                    Some(d) if !titled.is_empty() && !d.is_empty() && d != titled => format!(
                        "{}\nand rename the directory to {titled} (or keep it and use name: {d})",
                        block(&titled)
                    ),
                    _ => block(&name),
                })
            }
            "E005" => Some(format!("Add to the frontmatter: name: {name}")),
            "E006" => {
                let fixed = suggested_name(&skill.name);
                Some(if fixed.is_empty() {
                    "Use only lowercase letters, numbers and single hyphens".to_string()
                } else if dir.is_some_and(|d| d != fixed) {
                    format!("Set name: {fixed} and rename the directory to {fixed}")
                } else {
                    format!("Set name: {fixed}")
                })
            }
            "E007" if e.message.contains("XML") => {
                Some("Remove the <...> tags from the description".to_string())
            }
            "E007" => Some(
                "Shorten the description to at most 1024 characters; move detail into the body"
                    .to_string(),
            ),
            _ => None,
        };
    }
    for w in warnings.iter_mut() {
        w.fix = match w.code.as_str() {
            "W001" => Some(
                "Cut the description down to what the skill does and when to use it".to_string(),
            ),
            "W002" => Some("Add to the frontmatter: author: <you>".to_string()),
            "W003" => Some("Add to the frontmatter: version: 1.0.0".to_string()),
            "W004" => Some("Finish or remove the TODO/FIXME notes".to_string()),
            "W005" => w.line.map(|n| format!("Break line {n} into shorter lines")),
            "W006" => w
                .line
                .map(|n| format!("Add content under the heading on line {n}, or remove it")),
            "W007" => Some(
                "End the description with \"Use when ...\" naming the requests it should handle"
                    .to_string(),
            ),
            "W008" => Some(
                "Move detail into files SKILL.md links to (e.g. references/details.md)".to_string(),
            ),
            "W009" => {
                let lower = skill.name.to_lowercase();
                let renamed = suggested_name(&lower.replace("anthropic", "").replace("claude", ""));
                Some(if renamed.is_empty() {
                    "Rename the skill without `claude` or `anthropic`".to_string()
                } else {
                    format!("Rename the skill without `claude` or `anthropic`, e.g. {renamed}")
                })
            }
            "W010" => dir.map(|d| {
                let target = suggested_name(&skill.name);
                if suggested_name(d) == d {
                    format!("Rename the directory to {target}, or set name: {d}")
                } else {
                    format!("Rename the directory to {target}")
                }
            }),
            _ => None,
        };
    }
}

/// The name of the directory holding the skill, if `path` locates one.
fn skill_dir_name(path: &Path) -> Option<String> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let dir = if path.is_dir() {
        path.as_path()
    } else if path
        .file_name()
        .is_some_and(|f| f.eq_ignore_ascii_case("SKILL.md"))
    {
        path.parent()?
    } else {
        // A loose `foo.md`: there's no skill directory to compare against.
        return None;
    };
    dir.file_name()?.to_str().map(String::from)
}

/// The spec's limit on `description` length.
const MAX_DESCRIPTION_CHARS: usize = 1024;

/// The spec's limit on `name` length.
const MAX_NAME_CHARS: usize = 64;

/// Recommended upper bound for the SKILL.md body.
const RECOMMENDED_MAX_TOKENS: usize = 5000;

/// Validate `name` against the Agent Skills spec.
fn check_name(name: &str, errors: &mut Vec<LintError>, warnings: &mut Vec<LintWarning>) {
    let problem = if name.chars().count() > MAX_NAME_CHARS {
        Some(format!(
            "is {} chars (max {MAX_NAME_CHARS})",
            name.chars().count()
        ))
    } else if has_xml_tag(name) {
        Some("contains XML tags".to_string())
    } else if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        Some("must use only lowercase letters, numbers and hyphens".to_string())
    } else if name.starts_with('-') || name.ends_with('-') {
        Some("must not start or end with a hyphen".to_string())
    } else if name.contains("--") {
        Some("must not contain consecutive hyphens".to_string())
    } else {
        None
    };
    if let Some(problem) = problem {
        errors.push(LintError {
            code: "E006".to_string(),
            message: format!("Name `{name}` {problem} (Agent Skills spec)"),
            line: None,
            fix: None,
        });
    }

    let lower = name.to_lowercase();
    if let Some(word) = ["anthropic", "claude"].iter().find(|w| lower.contains(*w)) {
        warnings.push(LintWarning {
            code: "W009".to_string(),
            message: format!(
                "Name contains the reserved word `{word}`; the Claude API rejects it on upload"
            ),
            line: None,
            fix: None,
        });
    }
}

fn has_xml_tag(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.iter().enumerate().any(|(i, &b)| {
        b == b'<'
            && bytes
                .get(i + 1)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/')
            && s[i..].contains('>')
    })
}

/// Whether a description tells Claude when to reach for the skill.
fn says_when_to_use(desc: &str) -> bool {
    let d = desc.to_lowercase();
    [
        "when",
        "use for",
        "use it for",
        "use this for",
        "use to",
        "use on",
        "use with",
        "if the user",
        "if you",
        "for tasks",
        "trigger",
        "invoke",
        "asks",
    ]
    .iter()
    .any(|cue| d.contains(cue))
}

/// Lines longer than this get W005 unless they are prose.
const LONG_LINE: usize = 200;

/// A word longer than this (a URL, a hash, base64) makes a line hard to read
/// and diff, so a line containing one isn't treated as prose.
const LONG_TOKEN: usize = 80;

/// Whether `line` (leading whitespace removed, outside a code block) is
/// ordinary prose: a paragraph, list item or quote rather than a heading, a
/// table row or a line held together by one long token.
fn is_prose_line(line: &str) -> bool {
    !line.starts_with('#')
        && !line.starts_with('|')
        && line.split_whitespace().count() > 1
        && line.split_whitespace().all(|w| w.len() <= LONG_TOKEN)
}

/// Check for common content issues. `offset` turns body line numbers into
/// file line numbers.
fn check_content_issues(content: &str, offset: usize, warnings: &mut Vec<LintWarning>) {
    // Check for TODO/FIXME
    if content.contains("TODO") || content.contains("FIXME") {
        warnings.push(LintWarning {
            code: "W004".to_string(),
            message: "Contains TODO or FIXME comments".to_string(),
            line: None,
            fix: None,
        });
    }

    // Check for very long lines. A paragraph (or list item) written on one
    // line reads the same to an agent as a hard-wrapped one, so only lines
    // where length hurts count: code, tables, headings and long unbroken
    // tokens.
    let mut in_fence = false;
    for (i, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        let fence = trimmed.starts_with("```") || trimmed.starts_with("~~~");
        let code = in_fence || fence;
        if fence {
            in_fence = !in_fence;
        }
        if line.len() > LONG_LINE && (code || !is_prose_line(trimmed)) {
            let n = offset + i + 1;
            let kind = if code { "code line" } else { "line" };
            warnings.push(LintWarning {
                code: "W005".to_string(),
                message: format!("Line {n} is a very long {kind} ({} chars)", line.len()),
                line: Some(n),
                fix: None,
            });
            break; // Only warn once
        }
    }

    // Check for empty sections
    let lines: Vec<&str> = content.lines().collect();
    for i in 0..lines.len().saturating_sub(1) {
        if lines[i].starts_with('#') && lines.get(i + 1).is_some_and(|l| l.starts_with('#')) {
            let n = offset + i + 1;
            warnings.push(LintWarning {
                code: "W006".to_string(),
                message: format!("Empty section at line {n}"),
                line: Some(n),
                fix: None,
            });
        }
    }
}

/// Quality score: how likely the skill is to load and fire reliably.
///
/// Starts at 100; errors cost 20, warnings 5. A thin description (<50 chars)
/// costs 10 and a missing "when to use" clause a further 10, because those
/// are what Claude matches prompts against.
fn calculate_quality_score(skill: &Skill, errors: &[LintError], warnings: &[LintWarning]) -> u8 {
    let mut score: i32 = 100;

    score -= (errors.len() * 20) as i32;
    score -= (warnings.len() * 5) as i32;

    if let Some(desc) = skill
        .description
        .as_deref()
        .filter(|_| skill.frontmatter.description)
    {
        if desc.chars().count() < 50 {
            score -= 10;
        }
        if !says_when_to_use(desc) {
            score -= 10;
        }
    }

    if skill.token_count > RECOMMENDED_MAX_TOKENS {
        score -= 10;
    }

    score.clamp(0, 100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_skill;

    #[test]
    fn test_lint_valid_skill() {
        let content = r#"---
name: test-skill
description: Validate test fixtures. Use when the user asks to check fixture files.
author: Test Author
---

# Test Skill

This is a valid skill with a reasonable description."#;

        let skill = parse_skill(content).unwrap();
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.valid);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_lint_missing_description() {
        let content = "# Test Skill";

        let skill = parse_skill(content).unwrap();
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E002"));
    }

    fn make_skill(
        name: &str,
        description: Option<&str>,
        author: Option<&str>,
        version: Option<&str>,
        triggers: Vec<&str>,
        content: &str,
        token_count: usize,
    ) -> Skill {
        use crate::types::SkillMetadata;
        Skill {
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            author: author.map(|s| s.to_string()),
            version: version.map(|s| s.to_string()),
            content: content.to_string(),
            metadata: SkillMetadata {
                triggers: triggers.into_iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            token_count,
            frontmatter: Default::default(),
            source_path: None,
        }
    }

    #[test]
    fn test_lint_empty_content() {
        let skill = make_skill(
            "test",
            Some("A valid description for this skill"),
            None,
            None,
            vec![],
            "",
            0,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);
        // Empty content itself doesn't produce an error, but token_count=0 is fine
        // The skill is valid if description is present and tokens are within limit
        assert!(result.valid);
    }

    #[test]
    fn test_lint_token_count_exceeding_limit() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            15000,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E001"));
        assert!(result.errors.iter().any(|e| e.message.contains("15000")));
    }

    #[test]
    fn test_lint_missing_author_warning() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            warn_missing_author: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W002"));
    }

    #[test]
    fn test_lint_missing_version_warning() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            warn_missing_version: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W003"));
    }

    #[test]
    fn test_lint_no_version_warning_when_disabled() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            warn_missing_version: false,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.warnings.iter().any(|w| w.code == "W003"));
    }

    #[test]
    fn test_lint_missing_triggers_error_when_required() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            require_triggers: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E004"));
    }

    #[test]
    fn test_lint_triggers_present_no_error() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            None,
            None,
            vec!["build", "test"],
            "content",
            100,
        );
        let config = LintConfig {
            require_triggers: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.errors.iter().any(|e| e.code == "E004"));
    }

    #[test]
    fn test_lint_very_short_description_error() {
        let skill = make_skill("Test", Some("Short"), None, None, vec![], "content", 100);
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E003"));
    }

    #[test]
    fn test_lint_todo_in_content_warning() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "Some content with TODO items",
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W004"));
    }

    #[test]
    fn test_lint_fixme_in_content_warning() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "Some content with FIXME items",
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W004"));
    }

    #[test]
    fn test_lint_long_line_warning() {
        let long_line = "x".repeat(250);
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            &long_line,
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W005"));
    }

    #[test]
    fn long_prose_lines_are_not_w005() {
        let paragraph = "Read the release notes in full before you write anything, then group \
            the changes by area, keep each bullet to one sentence, and name the pull request for \
            every change so the reader can follow it up later without searching.";
        assert!(paragraph.len() > LONG_LINE);
        let quiet = [
            paragraph.to_string(),
            format!("- {paragraph}"),
            format!("1. {paragraph}"),
            format!("> {paragraph}"),
        ];
        for body in quiet {
            let r = lint(&format!(
                "---\nname: x\ndescription: Format code. Use when asked to format.\n---\n\n# X\n\n{body}\n"
            ));
            assert!(!r.warnings.iter().any(|w| w.code == "W005"), "{body}");
        }

        let url = format!("See https://example.com/{}", "a".repeat(200));
        let loud = [
            format!("```sh\n{paragraph}\n```"),
            format!("| {paragraph} | x |"),
            format!("## {paragraph}"),
            url,
        ];
        for body in loud {
            let r = lint(&format!(
                "---\nname: x\ndescription: Format code. Use when asked to format.\n---\n\n# X\n\n{body}\n"
            ));
            assert!(r.warnings.iter().any(|w| w.code == "W005"), "{body}");
        }
    }

    #[test]
    fn test_lint_empty_section_warning() {
        let content = "# Heading One\n## Heading Two";
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            content,
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W006"));
    }

    #[test]
    fn test_lint_quality_score_valid_skill() {
        let skill = make_skill(
            "good-skill",
            Some(
                "Write release notes from merged pull requests. Use when the user asks for a changelog.",
            ),
            Some("Author Name"),
            Some("1.0.0"),
            vec!["build", "test"],
            "Some good content here.",
            500,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.valid);
        assert!(result.quality_score > 0);
        // Detailed description with a "when" clause and no errors/warnings => full score
        assert!(
            result.quality_score >= 100,
            "Expected >= 100, got {}",
            result.quality_score
        );
    }

    #[test]
    fn test_lint_quality_score_decreases_with_errors() {
        let skill = make_skill("Test", None, None, None, vec![], "content", 100);
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        // Missing description is an error, missing author is a warning
        assert!(result.quality_score < 100);
    }

    #[test]
    fn test_lint_w008_token_boundaries() {
        let default = LintConfig::default();
        let custom = LintConfig {
            max_tokens: 100,
            ..LintConfig::default()
        };
        for (tokens, config, expected) in [
            (5_000, &default, None),
            (5_001, &default, Some("W008")),
            (10_000, &default, Some("W008")),
            (10_001, &default, Some("E001")),
            (6_000, &custom, Some("E001")),
        ] {
            let skill = make_skill(
                "test",
                Some("Format code. Use when asked to format."),
                None,
                None,
                vec![],
                "content",
                tokens,
            );
            let result = lint_skill(&skill, config);
            let warning = result.warnings.iter().find(|w| w.code == "W008");
            let error = result.errors.iter().any(|e| e.code == "E001");
            assert_eq!(warning.is_some(), expected == Some("W008"), "{tokens}");
            assert_eq!(error, expected == Some("E001"), "{tokens}");
            if let Some(warning) = warning {
                assert!(warning.fix.is_some(), "{tokens}");
            }
        }
    }

    #[test]
    fn test_lint_custom_max_tokens() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            500,
        );
        let config = LintConfig {
            max_tokens: 100,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E001"));
    }

    #[test]
    fn test_lint_custom_high_max_tokens() {
        let skill = make_skill(
            "test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "content",
            50000,
        );
        let config = LintConfig {
            max_tokens: 100000,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.errors.iter().any(|e| e.code == "E001"));
    }

    #[test]
    fn test_lint_long_description_warning() {
        let long_desc = "a".repeat(600);
        let skill = make_skill(
            "test",
            Some(&long_desc),
            Some("Author"),
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W001"));
    }

    fn lint(content: &str) -> LintResult {
        lint_skill(&parse_skill(content).unwrap(), &LintConfig::default())
    }

    fn codes(r: &LintResult) -> Vec<&str> {
        r.errors
            .iter()
            .map(|e| e.code.as_str())
            .chain(r.warnings.iter().map(|w| w.code.as_str()))
            .collect()
    }

    #[test]
    fn no_frontmatter_is_e005() {
        let r = lint("# Bad Skill\n\nDoes stuff.\n");
        assert!(!r.valid);
        assert!(codes(&r).contains(&"E005"));
        assert!(codes(&r).contains(&"E002"), "body text isn't a description");
        let e005 = r.errors.iter().find(|e| e.code == "E005").unwrap();
        assert!(
            e005.message
                .contains("Claude Code and Codex may still load this skill"),
            "{}",
            e005.message
        );
    }

    #[test]
    fn frontmatter_without_name_is_e005() {
        let r = lint("---\ndescription: Format code. Use when asked to format.\n---\n# X\n");
        assert!(codes(&r).contains(&"E005"));
    }

    #[test]
    fn invalid_name_is_e006() {
        let r =
            lint("---\nname: My Skill\ndescription: Format code. Use when asked to format.\n---\n");
        assert!(codes(&r).contains(&"E006"));
        let long = "a".repeat(65);
        let r = lint(&format!(
            "---\nname: {long}\ndescription: Format code. Use when asked to format.\n---\n"
        ));
        assert!(codes(&r).contains(&"E006"));
    }

    #[test]
    fn hyphen_rules_are_e006() {
        for name in ["-demo--", "-demo", "demo-", "de--mo"] {
            let r = lint(&format!(
                "---\nname: {name}\ndescription: Format code. Use when asked to format.\n---\n"
            ));
            assert!(codes(&r).contains(&"E006"), "{name}: {:?}", codes(&r));
            assert!(!r.valid);
        }
        let r =
            lint("---\nname: de-mo\ndescription: Format code. Use when asked to format.\n---\n");
        assert!(!codes(&r).contains(&"E006"));
    }

    #[test]
    fn name_must_match_directory_w010() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("formatter");
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("SKILL.md");
        let skill = |name: &str| {
            parse_skill(&format!(
                "---\nname: {name}\ndescription: Format code. Use when asked to format.\n---\n"
            ))
            .unwrap()
        };
        let config = LintConfig::default();
        let r = lint_skill_at(&skill("format-code"), &config, &file);
        assert!(codes(&r).contains(&"W010"), "{:?}", codes(&r));
        let matching = lint_skill_at(&skill("formatter"), &config, &file);
        assert!(!codes(&matching).contains(&"W010"));
        assert_eq!(r.quality_score + 5, matching.quality_score);
        let r = lint_skill_at(&skill("format-code"), &config, &dir);
        assert!(codes(&r).contains(&"W010"), "a skill directory works too");
        // A loose markdown file has no directory to compare.
        let r = lint_skill_at(&skill("format-code"), &config, &tmp.path().join("x.md"));
        assert!(!codes(&r).contains(&"W010"));
    }

    fn fix_for<'a>(r: &'a LintResult, code: &str) -> Option<&'a str> {
        r.errors
            .iter()
            .filter(|e| e.code == code)
            .map(|e| e.fix.as_deref())
            .chain(
                r.warnings
                    .iter()
                    .filter(|w| w.code == code)
                    .map(|w| w.fix.as_deref()),
            )
            .next()
            .flatten()
    }

    #[test]
    fn suggested_names_are_spec_valid() {
        assert_eq!(suggested_name("Release_Notes"), "release-notes");
        assert_eq!(suggested_name("  My  Skill!! "), "my-skill");
        assert_eq!(suggested_name("-demo--x-"), "demo-x");
        assert_eq!(suggested_name("Déploy"), "d-ploy");
        assert_eq!(suggested_name("___"), "");
        assert_eq!(suggested_name(&"a".repeat(70)).len(), 64);
        assert_eq!(
            suggested_name(&format!("{}-b", "a".repeat(63))),
            "a".repeat(63)
        );
    }

    #[test]
    fn findings_carry_concrete_fixes() {
        let tmp = tempfile::tempdir().unwrap();
        let at = |dir: &str, content: &str| {
            let d = tmp.path().join(dir);
            std::fs::create_dir_all(&d).unwrap();
            let f = d.join("SKILL.md");
            std::fs::write(&f, content).unwrap();
            lint_skill_at(&parse_skill(content).unwrap(), &LintConfig::default(), &f)
        };

        // E006 in a directory of the same (invalid) name: fix both.
        let r = at(
            "Release_Notes",
            "---\nname: Release_Notes\ndescription: Writes release notes\n---\n",
        );
        assert_eq!(
            fix_for(&r, "E006"),
            Some("Set name: release-notes and rename the directory to release-notes")
        );
        assert!(fix_for(&r, "W007").unwrap().contains("Use when"));

        // W010: either side can move when the directory is a valid name.
        let r = at(
            "csv-summary",
            "---\nname: csv-report\ndescription: Summarise a CSV. Use when asked to profile a CSV.\n---\n",
        );
        assert_eq!(
            fix_for(&r, "W010"),
            Some("Rename the directory to csv-report, or set name: csv-summary")
        );

        // E005 without frontmatter: a full block, named after the directory.
        let r = at("deploy-helper", "# Deploy helper\n\nDeploys things.\n");
        let fix = fix_for(&r, "E005").unwrap();
        assert!(fix.starts_with("Start SKILL.md with:\n---\nname: deploy-helper\n"));
        assert!(fix.ends_with("\n---"));
        // ...unless the heading names it better than its directory does.
        let r = at("no-frontmatter", "# Deploy helper\n\nDeploys things.\n");
        let fix = fix_for(&r, "E005").unwrap();
        assert!(
            fix.starts_with("Start SKILL.md with:\n---\nname: deploy-helper\n"),
            "{fix}"
        );
        assert!(
            fix.ends_with("\nand rename the directory to deploy-helper (or keep it and use name: no-frontmatter)"),
            "{fix}"
        );
        // ...and E002 doesn't repeat it.
        assert_eq!(fix_for(&r, "E002"), None);

        // E005 with frontmatter but no name.
        let r = at(
            "formatter",
            "---\ndescription: Format code. Use when asked to format.\n---\n# Formatter\n",
        );
        assert_eq!(
            fix_for(&r, "E005"),
            Some("Add to the frontmatter: name: formatter")
        );

        // Without a path, the name comes from the skill itself.
        let r =
            lint("---\nname: My Skill\ndescription: Format code. Use when asked to format.\n---\n");
        assert_eq!(fix_for(&r, "E006"), Some("Set name: my-skill"));

        // W009 suggests a name without the reserved word.
        let r =
            lint("---\nname: claude-helper\ndescription: Help. Use when asked for help.\n---\n");
        assert_eq!(
            fix_for(&r, "W009"),
            Some("Rename the skill without `claude` or `anthropic`, e.g. helper")
        );

        // Every finding on a clean skill: none. Every finding pruf emits by
        // default on a messy one: has a fix.
        let messy = lint(&format!(
            "---\nname: Bad_Name\ndescription: short\n---\n\nTODO\n{}\n## A\n## B\n",
            "x".repeat(250)
        ));
        for e in &messy.errors {
            assert!(e.fix.is_some(), "{} has no fix", e.code);
        }
        for w in &messy.warnings {
            assert!(w.fix.is_some(), "{} has no fix", w.code);
        }
    }

    #[test]
    fn line_numbers_are_file_relative() {
        let long = "x".repeat(250);
        let r = lint(&format!(
            "---\nname: x\ndescription: Format code. Use when asked to format.\n---\n\n# X\n\n{long}\n## A\n## B\n"
        ));
        let w005 = r.warnings.iter().find(|w| w.code == "W005").unwrap();
        assert_eq!(w005.line, Some(8));
        assert!(w005.message.contains("Line 8"));
        let w006 = r.warnings.iter().find(|w| w.code == "W006").unwrap();
        assert_eq!(w006.line, Some(9));
    }

    #[test]
    fn messages_say_where_a_rule_comes_from() {
        let r = lint("---\nname: x\ndescription: Short\n---\n");
        let e003 = r.errors.iter().find(|e| e.code == "E003").unwrap();
        assert!(e003.message.contains("pruf"), "{}", e003.message);
        let r = lint("---\nname: x\n---\n");
        let e002 = r.errors.iter().find(|e| e.code == "E002").unwrap();
        assert!(e002.message.contains("spec"), "{}", e002.message);
    }

    #[test]
    fn reserved_word_in_name_is_w009() {
        let r = lint(
            "---\nname: claude-helper\ndescription: Format code. Use when asked to format.\n---\n",
        );
        assert!(r.valid);
        assert!(codes(&r).contains(&"W009"));
    }

    #[test]
    fn overlong_or_xml_description_is_e007() {
        let long = "word ".repeat(220);
        let r = lint(&format!("---\nname: x\ndescription: {long}\n---\n"));
        assert!(codes(&r).contains(&"E007"));
        let r = lint("---\nname: x\ndescription: Use when <b>bold</b> is needed\n---\n");
        assert!(codes(&r).contains(&"E007"));
        let r = lint("---\nname: x\ndescription: Use when a < b and c > d in comparisons\n---\n");
        assert!(!codes(&r).contains(&"E007"));
    }

    #[test]
    fn missing_when_clause_is_w007_and_costs_quality() {
        let without =
            lint("---\nname: x\ndescription: Formats Python source files with black.\n---\n");
        let with = lint(
            "---\nname: x\ndescription: Formats Python source files with black. Use when the user asks to format Python.\n---\n",
        );
        assert!(codes(&without).contains(&"W007"));
        assert!(!codes(&with).contains(&"W007"));
        assert!(with.quality_score > without.quality_score);
        assert_eq!(with.quality_score, 100);
    }
}
