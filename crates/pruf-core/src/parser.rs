//! SKILL.md parser

use crate::error::{PrufError, Result};
use crate::token::count_tokens;
use crate::types::{Frontmatter, Skill, SkillMetadata};

/// Parse a SKILL.md file into a Skill struct
pub fn parse_skill(content: &str) -> Result<Skill> {
    // Same result whichever line endings the file was saved with.
    let normalized;
    let content = if content.contains('\r') {
        normalized = content.replace("\r\n", "\n");
        normalized.as_str()
    } else {
        content
    };
    let (metadata, markdown) = parse_frontmatter(content)?;
    let name = extract_name(&markdown, &metadata)?;
    let description = metadata
        .custom
        .get("description")
        .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
        .or_else(|| extract_description(&markdown));
    let token_count = count_tokens(&markdown)?;
    let declared = |key: &str| {
        metadata
            .custom
            .get(key)
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty())
    };
    let frontmatter = Frontmatter {
        present: content.trim_start().starts_with("---"),
        name: declared("name"),
        description: declared("description"),
    };

    Ok(Skill {
        name,
        description,
        author: metadata
            .custom
            .get("author")
            .and_then(|v| v.as_str().map(String::from)),
        version: metadata
            .custom
            .get("version")
            .and_then(|v| v.as_str().map(String::from)),
        content: markdown,
        metadata,
        token_count,
        frontmatter,
        source_path: None,
    })
}

/// Parse YAML frontmatter from markdown content
fn parse_frontmatter(content: &str) -> Result<(SkillMetadata, String)> {
    let content = content.trim();

    // Check for frontmatter delimiter
    if !content.starts_with("---") {
        // No frontmatter, return default metadata
        return Ok((SkillMetadata::default(), content.to_string()));
    }

    // Find end of frontmatter
    let rest = &content[3..];
    let end = rest
        .find("\n---")
        .ok_or_else(|| PrufError::YamlParse("Unclosed frontmatter".to_string()))?;

    let yaml_content = &rest[..end].trim();
    let markdown = rest[end + 4..].trim().to_string();

    // Parse YAML
    let docs = yaml_rust2::YamlLoader::load_from_str(yaml_content)
        .map_err(|e| PrufError::YamlParse(e.to_string()))?;

    if docs.is_empty() {
        return Ok((SkillMetadata::default(), markdown));
    }

    let doc = &docs[0];
    let metadata = parse_metadata(doc)?;

    Ok((metadata, markdown))
}

/// Parse metadata from YAML document
fn parse_metadata(doc: &yaml_rust2::Yaml) -> Result<SkillMetadata> {
    use yaml_rust2::Yaml;

    let mut metadata = SkillMetadata::default();

    if let Yaml::Hash(hash) = doc {
        for (key, value) in hash {
            if let Yaml::String(key_str) = key {
                match key_str.as_str() {
                    "triggers" => {
                        metadata.triggers = yaml_to_string_vec(value);
                    }
                    "tools" => {
                        metadata.tools = yaml_to_string_vec(value);
                    }
                    "env_vars" | "envVars" => {
                        metadata.env_vars = yaml_to_string_vec(value);
                    }
                    "dependencies" => {
                        metadata.dependencies = yaml_to_string_vec(value);
                    }
                    "tags" => {
                        metadata.tags = yaml_to_string_vec(value);
                    }
                    _ => {
                        // Store as custom metadata
                        if let Ok(json_value) = yaml_to_json(value) {
                            metadata.custom.insert(key_str.clone(), json_value);
                        }
                    }
                }
            }
        }
    }

    Ok(metadata)
}

/// Convert YAML array to Vec<String>
fn yaml_to_string_vec(yaml: &yaml_rust2::Yaml) -> Vec<String> {
    use yaml_rust2::Yaml;

    match yaml {
        Yaml::Array(arr) => arr
            .iter()
            .filter_map(|v| match v {
                Yaml::String(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        Yaml::String(s) => vec![s.clone()],
        _ => vec![],
    }
}

/// Convert YAML value to JSON value
fn yaml_to_json(yaml: &yaml_rust2::Yaml) -> Result<serde_json::Value> {
    use yaml_rust2::Yaml;

    match yaml {
        Yaml::String(s) => Ok(serde_json::Value::String(s.clone())),
        Yaml::Integer(i) => Ok(serde_json::Value::Number((*i).into())),
        Yaml::Real(r) => {
            let f: f64 = r.parse().unwrap_or(0.0);
            Ok(serde_json::Number::from_f64(f)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null))
        }
        Yaml::Boolean(b) => Ok(serde_json::Value::Bool(*b)),
        Yaml::Array(arr) => {
            let vec: Result<Vec<_>> = arr.iter().map(yaml_to_json).collect();
            Ok(serde_json::Value::Array(vec?))
        }
        Yaml::Hash(hash) => {
            let mut map = serde_json::Map::new();
            for (k, v) in hash {
                if let Yaml::String(key) = k {
                    map.insert(key.clone(), yaml_to_json(v)?);
                }
            }
            Ok(serde_json::Value::Object(map))
        }
        _ => Ok(serde_json::Value::Null),
    }
}

/// Extract skill name from markdown or metadata
fn extract_name(markdown: &str, metadata: &SkillMetadata) -> Result<String> {
    // Check metadata first
    if let Some(name) = metadata.custom.get("name").and_then(|v| v.as_str()) {
        return Ok(name.to_string());
    }

    // Look for first H1 heading
    for line in markdown.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("# ") {
            return Ok(heading.trim().to_string());
        }
    }

    Err(PrufError::MissingField("name".to_string()))
}

/// Extract description from markdown
fn extract_description(markdown: &str) -> Option<String> {
    let lines: Vec<&str> = markdown.lines().collect();

    // Find first H1, then get first paragraph after it
    let mut found_h1 = false;
    let mut description_lines = Vec::new();

    for line in lines {
        let trimmed = line.trim();

        if trimmed.starts_with("# ") {
            found_h1 = true;
            continue;
        }

        if found_h1 {
            // Skip empty lines before description
            if trimmed.is_empty() && description_lines.is_empty() {
                continue;
            }

            // Stop at next heading or empty line after content
            if trimmed.starts_with('#') || (trimmed.is_empty() && !description_lines.is_empty()) {
                break;
            }

            description_lines.push(trimmed);
        }
    }

    if description_lines.is_empty() {
        None
    } else {
        Some(description_lines.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_skill_no_frontmatter() {
        let content = "# My Skill\n\nThis is a test skill.";
        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.name, "My Skill");
        assert_eq!(skill.description, Some("This is a test skill.".to_string()));
    }

    #[test]
    fn test_parse_skill_with_frontmatter() {
        let content = r#"---
name: Test Skill
triggers:
  - test
  - example
---

# Test Skill

This skill does testing."#;

        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.name, "Test Skill");
        assert_eq!(skill.metadata.triggers, vec!["test", "example"]);
    }

    #[test]
    fn test_parse_skill_all_metadata_fields() {
        let content = r#"---
name: Full Skill
author: Jane Doe
version: 1.2.3
triggers:
  - deploy
  - rollback
tools:
  - bash
  - git
env_vars:
  - API_KEY
  - SECRET
dependencies:
  - auth-skill
tags:
  - devops
  - ci
---

# Full Skill

A comprehensive skill with all metadata fields populated."#;

        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.name, "Full Skill");
        assert_eq!(skill.author, Some("Jane Doe".to_string()));
        assert_eq!(skill.version, Some("1.2.3".to_string()));
        assert_eq!(skill.metadata.triggers, vec!["deploy", "rollback"]);
        assert_eq!(skill.metadata.tools, vec!["bash", "git"]);
        assert_eq!(skill.metadata.env_vars, vec!["API_KEY", "SECRET"]);
        assert_eq!(skill.metadata.dependencies, vec!["auth-skill"]);
        assert_eq!(skill.metadata.tags, vec!["devops", "ci"]);
    }

    #[test]
    fn test_parse_skill_empty_frontmatter() {
        let content = "---\n---\n# Empty FM Skill\n\nSome content here.";
        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.name, "Empty FM Skill");
        assert_eq!(skill.description, Some("Some content here.".to_string()));
        assert!(skill.metadata.triggers.is_empty());
    }

    #[test]
    fn test_parse_skill_no_content_after_frontmatter() {
        let content = "---\nname: Bare Skill\n---\n";
        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.name, "Bare Skill");
        assert!(skill.content.is_empty() || skill.content.trim().is_empty());
    }

    #[test]
    fn test_parse_skill_special_characters_in_name() {
        let content = r#"---
name: "Skill: The (Re)builder — v2.0!"
---

# Skill: The (Re)builder — v2.0!

Handles special chars."#;

        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.name, "Skill: The (Re)builder — v2.0!");
    }

    #[test]
    fn test_parse_skill_special_characters_in_description() {
        let content = "# My Skill\n\nHandles quotes \"like this\" & ampersands <tags> too.";
        let skill = parse_skill(content).unwrap();
        assert_eq!(
            skill.description,
            Some("Handles quotes \"like this\" & ampersands <tags> too.".to_string())
        );
    }

    #[test]
    fn test_parse_skill_multiple_triggers_yaml_list() {
        let content = r#"---
triggers:
  - build
  - test
  - lint
  - format
---

# Multi Trigger

This skill has many triggers."#;

        let skill = parse_skill(content).unwrap();
        assert_eq!(
            skill.metadata.triggers,
            vec!["build", "test", "lint", "format"]
        );
    }

    #[test]
    fn test_parse_skill_single_trigger_string() {
        let content = r#"---
triggers: deploy
---

# Single Trigger

Only one trigger as a plain string."#;

        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.metadata.triggers, vec!["deploy"]);
    }

    #[test]
    fn test_parse_skill_env_vars_and_dependencies() {
        let content = r#"---
env_vars:
  - DATABASE_URL
  - REDIS_URL
dependencies:
  - logging-skill
  - metrics-skill
---

# Infra Skill

Infrastructure management skill."#;

        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.metadata.env_vars, vec!["DATABASE_URL", "REDIS_URL"]);
        assert_eq!(
            skill.metadata.dependencies,
            vec!["logging-skill", "metrics-skill"]
        );
    }

    #[test]
    fn test_extract_description_first_paragraph() {
        let content =
            "# My Skill\n\nFirst paragraph is the description.\n\n## Details\n\nMore info here.";
        let skill = parse_skill(content).unwrap();
        assert_eq!(
            skill.description,
            Some("First paragraph is the description.".to_string())
        );
    }

    #[test]
    fn test_extract_description_multiline_paragraph() {
        let content = "# My Skill\n\nLine one of the description.\nLine two of the description.";
        let skill = parse_skill(content).unwrap();
        assert_eq!(
            skill.description,
            Some("Line one of the description. Line two of the description.".to_string())
        );
    }

    #[test]
    fn test_parse_skill_no_h1_uses_metadata_name() {
        let content = r#"---
name: Metadata Name
---

Some content without a heading."#;

        let skill = parse_skill(content).unwrap();
        assert_eq!(skill.name, "Metadata Name");
    }

    #[test]
    fn test_parse_skill_no_name_anywhere() {
        let content = "---\ntriggers:\n  - test\n---\nSome content without any name.";
        let result = parse_skill(content);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_skill_unclosed_frontmatter() {
        let content = "---\nname: Bad\nNo closing delimiter";
        let result = parse_skill(content);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_skill_token_count_positive() {
        let content = "# Token Skill\n\nThis has some content that should produce tokens.";
        let skill = parse_skill(content).unwrap();
        assert!(skill.token_count > 0);
    }

    #[test]
    fn crlf_and_lf_parse_identically() {
        let lf = "---\nname: x\ndescription: Review PRs. Use when asked to review.\n---\n\n# X\n\nBody line.\n";
        let crlf = lf.replace('\n', "\r\n");
        let a = parse_skill(lf).unwrap();
        let b = parse_skill(&crlf).unwrap();
        assert_eq!(a.token_count, b.token_count);
        assert_eq!(a.description, b.description);
        assert_eq!(a.content, b.content);
    }
}
