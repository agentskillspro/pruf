//! Skill competition arena for testing skill routing and disambiguation.
//!
//! The arena pits a target skill against competitors to test whether
//! the correct skill gets triggered for a given prompt.

use std::path::Path;

use crate::error::Result;
use crate::parser::parse_skill;
use crate::scoring::skill_overlap;
use crate::types::Skill;

/// An arena that holds a target skill and its competitors for routing tests.
#[derive(Debug, Clone)]
pub struct SkillArena {
    /// The skill under test
    pub target: Skill,
    /// Competing skills that might also match prompts
    pub competitors: Vec<Skill>,
}

/// Result of asking the arena which skill a response chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillChoice {
    /// The target skill was chosen
    Target,
    /// A competitor skill was chosen (by name)
    Competitor(String),
    /// No skill was chosen
    None,
    /// The response was ambiguous (multiple skills matched)
    Ambiguous,
}

impl SkillArena {
    /// Build an arena by scanning a directory for SKILL.md files.
    ///
    /// `target_path` is the path to the target SKILL.md file.
    /// `skills_dir` is the root directory to scan recursively for competitor SKILL.md files.
    /// The target skill (matched by canonical path) is excluded from the competitor list.
    pub fn from_directory(target_path: &Path, skills_dir: &Path) -> Result<Self> {
        let target_content = std::fs::read_to_string(target_path)?;
        let target = parse_skill(&target_content)?;

        let target_canonical = target_path
            .canonicalize()
            .unwrap_or_else(|_| target_path.to_path_buf());

        let mut competitors = Vec::new();
        collect_skills_recursive(skills_dir, &target_canonical, &mut competitors)?;

        Ok(Self {
            target,
            competitors,
        })
    }

    /// Build a prompt that lists all skills and asks which one to invoke.
    pub fn build_arena_prompt(&self, user_prompt: &str) -> String {
        let mut prompt = String::from(
            "You are a skill router. Given the following skills and a user prompt, decide which skill to invoke.\n\n",
        );
        prompt.push_str("## Available Skills\n\n");

        // Add target skill
        append_skill_entry(&mut prompt, &self.target);

        // Add competitors
        for competitor in &self.competitors {
            append_skill_entry(&mut prompt, competitor);
        }

        prompt.push_str("## User Prompt\n\n");
        prompt.push_str(user_prompt);
        prompt.push_str("\n\n## Instructions\n\n");
        prompt.push_str("Which skill would you invoke? Respond with /skill-name or 'none'.");

        prompt
    }

    /// Parse a response to determine which skill was chosen.
    ///
    /// Looks for `/skill-name` patterns in the response and matches them
    /// against the target and competitor names.
    pub fn detect_chosen_skill(&self, response: &str) -> SkillChoice {
        let response_lower = response.to_lowercase().trim().to_string();

        // Check for "none" response
        if response_lower == "none"
            || response_lower.contains("'none'")
            || response_lower.contains("\"none\"")
            || response_lower.starts_with("i can't")
            || response_lower.starts_with("i cannot")
            || response_lower.starts_with("no skill")
        {
            return SkillChoice::None;
        }

        // Extract all /skill-name patterns from the response
        let mut matched_skills: Vec<String> = Vec::new();

        let all_skills: Vec<&Skill> = std::iter::once(&self.target)
            .chain(self.competitors.iter())
            .collect();

        for skill in &all_skills {
            let slug = skill.name.to_lowercase().replace(' ', "-");
            let pattern = format!("/{}", slug);
            if response_lower.contains(&pattern) {
                matched_skills.push(skill.name.clone());
            }
        }

        match matched_skills.len() {
            0 => SkillChoice::None,
            1 => {
                let name = &matched_skills[0];
                if name == &self.target.name {
                    SkillChoice::Target
                } else {
                    SkillChoice::Competitor(name.clone())
                }
            }
            _ => SkillChoice::Ambiguous,
        }
    }

    /// Rank all skills (target + competitors) by overlap score against the prompt.
    ///
    /// Returns a sorted list of (skill_name, score) pairs in descending order.
    pub fn competitors_by_overlap(&self, prompt: &str) -> Vec<(String, f64)> {
        let all_skills: Vec<&Skill> = std::iter::once(&self.target)
            .chain(self.competitors.iter())
            .collect();

        let mut scores: Vec<(String, f64)> = all_skills
            .iter()
            .map(|skill| {
                let desc = skill.description.as_deref().unwrap_or("");
                let score = skill_overlap(desc, prompt, &skill.metadata.triggers);
                (skill.name.clone(), score)
            })
            .collect();

        scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scores
    }
}

/// Recursively collect SKILL.md files from a directory, excluding the target path.
fn collect_skills_recursive(
    dir: &Path,
    exclude_canonical: &Path,
    skills: &mut Vec<Skill>,
) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return Ok(()), // Skip unreadable directories
    };

    for entry in entries {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            collect_skills_recursive(&path, exclude_canonical, skills)?;
        } else if path
            .file_name()
            .map(|f| f.to_string_lossy().to_uppercase() == "SKILL.MD")
            .unwrap_or(false)
        {
            let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
            if canonical != exclude_canonical {
                match std::fs::read_to_string(&path) {
                    Ok(content) => match parse_skill(&content) {
                        Ok(skill) => skills.push(skill),
                        Err(e) => {
                            tracing::warn!("Failed to parse {}: {}", path.display(), e);
                        }
                    },
                    Err(e) => {
                        tracing::warn!("Failed to read {}: {}", path.display(), e);
                    }
                }
            }
        }
    }

    Ok(())
}

/// Append a formatted skill entry to the prompt string.
fn append_skill_entry(prompt: &mut String, skill: &Skill) {
    let slug = skill.name.to_lowercase().replace(' ', "-");
    prompt.push_str(&format!("### /{}\n", slug));
    prompt.push_str(&format!("**Name:** {}\n", skill.name));
    if let Some(desc) = &skill.description {
        prompt.push_str(&format!("**Description:** {}\n", desc));
    }
    if !skill.metadata.triggers.is_empty() {
        prompt.push_str(&format!(
            "**Triggers:** {}\n",
            skill.metadata.triggers.join(", ")
        ));
    }
    prompt.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Helper to create a temporary skill directory structure for testing.
    fn setup_test_skills(dir: &Path) {
        // Target skill
        let target_dir = dir.join("target");
        fs::create_dir_all(&target_dir).unwrap();
        fs::write(
            target_dir.join("SKILL.md"),
            r#"---
name: Code Review
description: Reviews code for quality and best practices
triggers:
  - review
  - code review
---

# Code Review

Reviews code for quality and best practices.
"#,
        )
        .unwrap();

        // Competitor 1
        let comp1_dir = dir.join("competitors").join("deploy");
        fs::create_dir_all(&comp1_dir).unwrap();
        fs::write(
            comp1_dir.join("SKILL.md"),
            r#"---
name: Deploy
description: Deploys applications to production
triggers:
  - deploy
  - ship
---

# Deploy

Deploys applications to production.
"#,
        )
        .unwrap();

        // Competitor 2
        let comp2_dir = dir.join("competitors").join("test");
        fs::create_dir_all(&comp2_dir).unwrap();
        fs::write(
            comp2_dir.join("SKILL.md"),
            r#"---
name: Test Runner
description: Runs tests and reports results
triggers:
  - test
  - run tests
---

# Test Runner

Runs tests and reports results.
"#,
        )
        .unwrap();
    }

    #[test]
    fn arena_from_directory_finds_skills() {
        let tmp = tempfile::tempdir().unwrap();
        setup_test_skills(tmp.path());

        let target_path = tmp.path().join("target").join("SKILL.md");
        let arena = SkillArena::from_directory(&target_path, tmp.path()).unwrap();

        assert_eq!(arena.target.name, "Code Review");
        assert_eq!(arena.competitors.len(), 2);

        let competitor_names: Vec<&str> =
            arena.competitors.iter().map(|s| s.name.as_str()).collect();
        assert!(competitor_names.contains(&"Deploy"));
        assert!(competitor_names.contains(&"Test Runner"));
    }

    #[test]
    fn arena_prompt_contains_all_skill_names() {
        let tmp = tempfile::tempdir().unwrap();
        setup_test_skills(tmp.path());

        let target_path = tmp.path().join("target").join("SKILL.md");
        let arena = SkillArena::from_directory(&target_path, tmp.path()).unwrap();

        let prompt = arena.build_arena_prompt("review my code");

        assert!(prompt.contains("Code Review"));
        assert!(prompt.contains("Deploy"));
        assert!(prompt.contains("Test Runner"));
        assert!(prompt.contains("review my code"));
        assert!(prompt.contains("/skill-name"));
    }

    #[test]
    fn detect_chosen_skill_parses_slash_command() {
        let tmp = tempfile::tempdir().unwrap();
        setup_test_skills(tmp.path());

        let target_path = tmp.path().join("target").join("SKILL.md");
        let arena = SkillArena::from_directory(&target_path, tmp.path()).unwrap();

        // Target match
        let choice = arena.detect_chosen_skill("/code-review");
        assert_eq!(choice, SkillChoice::Target);

        // Competitor match
        let choice = arena.detect_chosen_skill("/deploy");
        assert_eq!(choice, SkillChoice::Competitor("Deploy".to_string()));
    }

    #[test]
    fn detect_chosen_skill_returns_none_for_refusal() {
        let tmp = tempfile::tempdir().unwrap();
        setup_test_skills(tmp.path());

        let target_path = tmp.path().join("target").join("SKILL.md");
        let arena = SkillArena::from_directory(&target_path, tmp.path()).unwrap();

        assert_eq!(
            arena.detect_chosen_skill("I can't help with that"),
            SkillChoice::None
        );
        assert_eq!(arena.detect_chosen_skill("none"), SkillChoice::None);
        assert_eq!(arena.detect_chosen_skill("'none'"), SkillChoice::None);
    }

    #[test]
    fn competitors_by_overlap_returns_sorted_list() {
        let tmp = tempfile::tempdir().unwrap();
        setup_test_skills(tmp.path());

        let target_path = tmp.path().join("target").join("SKILL.md");
        let arena = SkillArena::from_directory(&target_path, tmp.path()).unwrap();

        let scores = arena.competitors_by_overlap("review my code for quality");
        assert_eq!(scores.len(), 3); // target + 2 competitors

        // Should be sorted descending
        for window in scores.windows(2) {
            assert!(
                window[0].1 >= window[1].1,
                "Expected sorted descending: {:?}",
                scores
            );
        }

        // Code Review should rank highest for a review prompt
        assert_eq!(scores[0].0, "Code Review");
    }
}
