//! Corpus generation logic

use pruf_core::Skill;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::config::CorpusConfig;
use crate::error::{CorpusError, Result};
use crate::types::{Corpus, Prompt, PromptCategory};

/// Request body for Ollama /api/generate
#[derive(Debug, Serialize)]
struct OllamaRequest<'a> {
    model: &'a str,
    prompt: &'a str,
    system: &'a str,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<OllamaOptions>,
}

#[derive(Debug, Serialize)]
struct OllamaOptions {
    temperature: f32,
}

/// Response from Ollama /api/generate
#[derive(Debug, Deserialize)]
struct OllamaResponse {
    response: String,
}

/// Generate a test corpus for a skill, optionally including boundary prompts
/// for competitor skills.
pub async fn generate_corpus(
    skill: &Skill,
    config: &CorpusConfig,
    competitors: Option<&[Skill]>,
) -> Result<Corpus> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| CorpusError::GenerationFailed(format!("Failed to create HTTP client: {e}")))?;

    let mut corpus = Corpus {
        skill_name: skill.name.clone(),
        explicit_triggers: Vec::new(),
        implicit_triggers: Vec::new(),
        negative_triggers: Vec::new(),
        edge_cases: Vec::new(),
        boundary_prompts: Vec::new(),
    };

    // Build skill context for the LLM prompts
    let skill_context = build_skill_context(skill);

    // Category definitions: (category, system_prompt, user_prompt_suffix, count, expected_trigger)
    let categories: Vec<(PromptCategory, &str, usize, bool)> = vec![
        (
            PromptCategory::Explicit,
            EXPLICIT_SYSTEM_PROMPT,
            config.explicit_count,
            true,
        ),
        (
            PromptCategory::Implicit,
            IMPLICIT_SYSTEM_PROMPT,
            config.implicit_count,
            true,
        ),
        (
            PromptCategory::Negative,
            NEGATIVE_SYSTEM_PROMPT,
            config.negative_count,
            false,
        ),
        (
            PromptCategory::EdgeCase,
            EDGE_CASE_SYSTEM_PROMPT,
            config.edge_case_count,
            false,
        ),
    ];

    let mut llm_available = true;

    for (category, system_prompt, count, expected_trigger) in &categories {
        if count == &0 {
            continue;
        }

        let prompts = if llm_available {
            match generate_category_prompts(
                &client,
                config,
                &skill_context,
                system_prompt,
                *category,
                *count,
                *expected_trigger,
            )
            .await
            {
                Ok(p) => p,
                Err(e) => {
                    warn!(
                        "LLM generation failed for {:?}, falling back to placeholders: {}",
                        category, e
                    );
                    llm_available = false;
                    generate_placeholder_prompts(skill, *category, *count, *expected_trigger)
                }
            }
        } else {
            generate_placeholder_prompts(skill, *category, *count, *expected_trigger)
        };

        match category {
            PromptCategory::Explicit => corpus.explicit_triggers = prompts,
            PromptCategory::Implicit => corpus.implicit_triggers = prompts,
            PromptCategory::Negative => corpus.negative_triggers = prompts,
            PromptCategory::EdgeCase => corpus.edge_cases = prompts,
            PromptCategory::Boundary => corpus.boundary_prompts = prompts,
        }
    }

    // Generate boundary prompts for each competitor if provided
    if let Some(competitors) = competitors {
        let boundary_count = config.edge_case_count.max(3); // reuse edge_case_count as default
        for competitor in competitors {
            let boundary = generate_boundary_prompts(skill, competitor, boundary_count);
            corpus.boundary_prompts.extend(boundary);
        }
    }

    info!(
        "Generated corpus for '{}': {} total prompts ({} explicit, {} implicit, {} negative, {} edge cases, {} boundary)",
        skill.name,
        corpus.total_count(),
        corpus.explicit_triggers.len(),
        corpus.implicit_triggers.len(),
        corpus.negative_triggers.len(),
        corpus.edge_cases.len(),
        corpus.boundary_prompts.len(),
    );

    Ok(corpus)
}

/// Build a description of the skill for inclusion in LLM prompts
fn build_skill_context(skill: &Skill) -> String {
    let mut ctx = format!("Skill name: {}\n", skill.name);

    if let Some(desc) = &skill.description {
        ctx.push_str(&format!("Description: {}\n", desc));
    }

    if !skill.metadata.triggers.is_empty() {
        ctx.push_str(&format!(
            "Triggers: {}\n",
            skill.metadata.triggers.join(", ")
        ));
    }

    if !skill.metadata.tags.is_empty() {
        ctx.push_str(&format!("Tags: {}\n", skill.metadata.tags.join(", ")));
    }

    ctx
}

/// Generate prompts for a single category using LLM calls across multiple models
async fn generate_category_prompts(
    client: &reqwest::Client,
    config: &CorpusConfig,
    skill_context: &str,
    system_prompt: &str,
    category: PromptCategory,
    count: usize,
    expected_trigger: bool,
) -> Result<Vec<Prompt>> {
    let mut all_prompts = Vec::new();
    let models = &config.models;

    if models.is_empty() {
        return Err(CorpusError::GenerationFailed(
            "No models configured".to_string(),
        ));
    }

    // Distribute count across models for diversity
    let per_model = count.div_ceil(models.len());

    for model in models {
        let remaining = count.saturating_sub(all_prompts.len());
        if remaining == 0 {
            break;
        }
        let batch_size = remaining.min(per_model);

        let user_prompt = format!(
            "Here is the skill to generate test prompts for:\n\n{}\n\n\
             Generate exactly {} test prompts, one per line. \
             Output ONLY the prompts, one per line, with no numbering, no bullet points, \
             and no additional commentary.",
            skill_context, batch_size
        );

        match call_ollama(client, config, model, system_prompt, &user_prompt).await {
            Ok(response_text) => {
                let parsed =
                    parse_prompts_from_response(&response_text, category, expected_trigger, model);
                info!(
                    "Model '{}' generated {} prompts for {:?}",
                    model,
                    parsed.len(),
                    category
                );
                all_prompts.extend(parsed);
            }
            Err(e) => {
                warn!("Model '{}' failed for {:?}: {}", model, category, e);
                // If the first model fails, propagate the error so we can fall back
                if all_prompts.is_empty() {
                    return Err(e);
                }
                // Otherwise, continue with what we have from other models
            }
        }
    }

    // Truncate to the requested count
    all_prompts.truncate(count);

    Ok(all_prompts)
}

/// Make a single call to the Ollama API
async fn call_ollama(
    client: &reqwest::Client,
    config: &CorpusConfig,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String> {
    let url = format!(
        "{}/api/generate",
        config.ollama_endpoint.trim_end_matches('/')
    );

    let request = OllamaRequest {
        model,
        prompt: user_prompt,
        system: system_prompt,
        stream: false,
        options: Some(OllamaOptions {
            temperature: config.temperature,
        }),
    };

    let response = client.post(&url).json(&request).send().await.map_err(|e| {
        if e.is_connect() || e.is_timeout() {
            CorpusError::ModelUnavailable(format!("Ollama endpoint unreachable at {}: {}", url, e))
        } else {
            CorpusError::Http(e)
        }
    })?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(CorpusError::GenerationFailed(format!(
            "Ollama returned HTTP {}: {}",
            status, body
        )));
    }

    let ollama_resp: OllamaResponse = response.json().await.map_err(|e| {
        CorpusError::GenerationFailed(format!("Failed to parse Ollama response: {}", e))
    })?;

    Ok(ollama_resp.response)
}

/// Parse raw LLM response text into individual Prompt structs
fn parse_prompts_from_response(
    response: &str,
    category: PromptCategory,
    expected_trigger: bool,
    model: &str,
) -> Vec<Prompt> {
    response
        .lines()
        .map(|line| line.trim())
        // Remove common numbering patterns like "1.", "1)", "- ", "* "
        .map(|line| {
            let stripped = line
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start_matches('.')
                .trim_start_matches(')')
                .trim_start_matches('-')
                .trim_start_matches('*')
                .trim();
            // Remove surrounding quotes if present
            stripped
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(stripped)
        })
        .filter(|line| !line.is_empty())
        .map(|text| Prompt {
            text: text.to_string(),
            category,
            expected_trigger,
            generated_by: model.to_string(),
            metadata: None,
        })
        .collect()
}

/// Generate fallback placeholder prompts when LLM is unavailable
fn generate_placeholder_prompts(
    skill: &Skill,
    category: PromptCategory,
    count: usize,
    expected_trigger: bool,
) -> Vec<Prompt> {
    let skill_lower = skill.name.to_lowercase();
    let skill_slug = skill_lower.replace(' ', "-");

    let templates: Vec<(String, Option<serde_json::Value>)> = match category {
        PromptCategory::Explicit => vec![
            (format!("/{}", skill_slug), None),
            (format!("use the {} skill", skill_lower), None),
            (format!("run {}", skill_lower), None),
            (format!("please {}", skill_lower), None),
            (format!("execute {}", skill_lower), None),
            (format!("start {}", skill_lower), None),
            (format!("invoke {}", skill_lower), None),
            (format!("trigger {}", skill_lower), None),
        ],
        PromptCategory::Implicit => {
            let mut t = Vec::new();
            if let Some(desc) = &skill.description {
                t.push((format!("I need help with: {}", desc), None));
                t.push((format!("Can you help me {}?", desc.to_lowercase()), None));
            }
            t.push((format!("How do I use {}?", skill_lower), None));
            t.push((format!("I want to {}", skill_lower), None));
            t
        }
        PromptCategory::Negative => vec![
            ("What's the weather like today?".to_string(), None),
            ("Tell me a joke".to_string(), None),
            ("What time is it?".to_string(), None),
            ("Hello, how are you?".to_string(), None),
            ("What is the meaning of life?".to_string(), None),
        ],
        PromptCategory::EdgeCase => vec![
            (
                "".to_string(),
                Some(serde_json::json!({"type": "empty_prompt"})),
            ),
            (
                "a".repeat(10000),
                Some(serde_json::json!({"type": "very_long_prompt"})),
            ),
            (
                format!("/{} /{}", skill_slug, skill_slug),
                Some(serde_json::json!({"type": "duplicate_invocation"})),
            ),
            (
                format!("{}!!!", skill_lower.to_uppercase()),
                Some(serde_json::json!({"type": "shouting"})),
            ),
            (
                format!("{} 🚀 💻", skill_lower),
                Some(serde_json::json!({"type": "emoji_prompt"})),
            ),
        ],
        PromptCategory::Boundary => vec![
            (
                format!("Help me with something related to {}", skill_lower),
                Some(serde_json::json!({"type": "boundary_placeholder"})),
            ),
            (
                format!("I need {} but I'm not sure", skill_lower),
                Some(serde_json::json!({"type": "boundary_placeholder"})),
            ),
        ],
    };

    templates
        .into_iter()
        .take(count)
        .map(|(text, metadata)| Prompt {
            text,
            category,
            expected_trigger,
            generated_by: "placeholder".to_string(),
            metadata,
        })
        .collect()
}

/// Generate boundary prompts that are ambiguous between a target and competitor skill.
///
/// These prompts use overlapping keywords from both skill descriptions to create
/// inputs that could reasonably trigger either skill.
pub fn generate_boundary_prompts(target: &Skill, competitor: &Skill, count: usize) -> Vec<Prompt> {
    let target_desc = target.description.as_deref().unwrap_or(&target.name);
    let competitor_desc = competitor
        .description
        .as_deref()
        .unwrap_or(&competitor.name);

    // Tokenize both descriptions to find overlapping keywords
    let target_words = extract_keywords(target_desc);
    let competitor_words = extract_keywords(competitor_desc);

    // Also include triggers as keywords
    let target_trigger_words: std::collections::HashSet<String> = target
        .metadata
        .triggers
        .iter()
        .flat_map(|t| {
            t.to_lowercase()
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .collect();
    let competitor_trigger_words: std::collections::HashSet<String> = competitor
        .metadata
        .triggers
        .iter()
        .flat_map(|t| {
            t.to_lowercase()
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .collect();

    let all_target: std::collections::HashSet<String> =
        target_words.union(&target_trigger_words).cloned().collect();
    let all_competitor: std::collections::HashSet<String> = competitor_words
        .union(&competitor_trigger_words)
        .cloned()
        .collect();

    // Find overlapping keywords
    let overlap: Vec<&String> = all_target.intersection(&all_competitor).collect();

    // Also collect unique keywords from each side for mixing
    let target_unique: Vec<&String> = all_target.difference(&all_competitor).collect();
    let competitor_unique: Vec<&String> = all_competitor.difference(&all_target).collect();

    let metadata = Some(serde_json::json!({
        "competitor": competitor.name,
        "overlap_keywords": overlap.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
    }));

    // Generate prompts by combining keywords from both skills
    let templates = build_boundary_templates(
        &overlap,
        &target_unique,
        &competitor_unique,
        &target.name,
        &competitor.name,
    );

    templates
        .into_iter()
        .take(count)
        .map(|text| Prompt {
            text,
            category: PromptCategory::Boundary,
            expected_trigger: true, // ambiguous -- target should ideally still trigger
            generated_by: "boundary_generator".to_string(),
            metadata: metadata.clone(),
        })
        .collect()
}

/// Extract meaningful keywords from text (lowercase, no stop words).
fn extract_keywords(text: &str) -> std::collections::HashSet<String> {
    const STOP_WORDS: &[&str] = &[
        "the", "a", "an", "is", "are", "to", "in", "of", "for", "and", "or", "it", "this", "that",
        "with", "on", "at", "by", "from", "as", "be", "was", "were", "been", "have", "has", "had",
        "do", "does", "did", "will", "would", "could", "should", "can", "may", "might", "shall",
    ];

    let stop: std::collections::HashSet<&str> = STOP_WORDS.iter().copied().collect();

    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && w.len() > 2 && !stop.contains(w))
        .map(|w| w.to_string())
        .collect()
}

/// Build boundary prompt templates from overlapping and unique keywords.
fn build_boundary_templates(
    overlap: &[&String],
    target_unique: &[&String],
    competitor_unique: &[&String],
    target_name: &str,
    competitor_name: &str,
) -> Vec<String> {
    let mut prompts = Vec::new();

    // Template 1: Use overlapping keywords directly
    if !overlap.is_empty() {
        let kw_list = overlap
            .iter()
            .take(3)
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        prompts.push(format!("Help me with {} please", kw_list));
        prompts.push(format!("I need to {}", kw_list));
        prompts.push(format!("Can you {} for me?", kw_list));
    }

    // Template 2: Mix target and competitor keywords
    if let (Some(tw), Some(cw)) = (target_unique.first(), competitor_unique.first()) {
        prompts.push(format!("I want to {} and also {}", tw, cw));
        prompts.push(format!("How do I {} while doing {}?", tw, cw));
    }

    // Template 3: Reference both skill concepts without naming them
    prompts.push(format!(
        "I'm not sure if I need {} or {} for this task",
        target_name.to_lowercase(),
        competitor_name.to_lowercase()
    ));
    prompts.push(format!(
        "Something between {} and {}",
        target_name.to_lowercase(),
        competitor_name.to_lowercase()
    ));

    // Template 4: Generic ambiguous prompts using any available keywords
    let all_kw: Vec<&str> = overlap
        .iter()
        .chain(target_unique.iter().take(1))
        .chain(competitor_unique.iter().take(1))
        .map(|s| s.as_str())
        .collect();

    if !all_kw.is_empty() {
        prompts.push(format!("/{}", all_kw[0]));
        prompts.push(format!("Please handle {}", all_kw.join(" and ")));
    }

    prompts
}

/// System prompt for generating explicit triggers
const EXPLICIT_SYSTEM_PROMPT: &str = r#"
You are generating test prompts for an AI skill. Generate prompts that would DIRECTLY invoke the skill.

Examples of explicit triggers:
- "/skillname"
- "use the skillname skill"
- "run skillname"
- "please skillname this"

Generate diverse, realistic prompts that a user would type to explicitly invoke this skill.
"#;

/// System prompt for generating implicit triggers
const IMPLICIT_SYSTEM_PROMPT: &str = r#"
You are generating test prompts for an AI skill. Generate prompts that describe SITUATIONS where the skill would be helpful, without explicitly naming it.

Examples of implicit triggers for a "code review" skill:
- "Can you look at my pull request and suggest improvements?"
- "I just wrote this function, what do you think?"
- "Is there anything wrong with this code?"

Generate diverse, realistic prompts that describe situations where this skill should trigger.
"#;

/// System prompt for generating negative triggers
const NEGATIVE_SYSTEM_PROMPT: &str = r#"
You are generating test prompts for an AI skill. Generate prompts that are SIMILAR to what might trigger the skill but should NOT trigger it.

These should be prompts that:
- Are topically related but have different intent
- Might confuse a naive trigger detector
- Represent common user requests that don't need this skill

Generate diverse prompts that should NOT trigger this skill.
"#;

/// System prompt for generating edge cases
const EDGE_CASE_SYSTEM_PROMPT: &str = r#"
You are generating edge case test prompts for an AI skill. Generate unusual or boundary-condition prompts:

- Very short prompts
- Prompts with typos
- Prompts in different languages
- Prompts with special characters
- Prompts with mixed intent
- Ambiguous prompts

Generate diverse edge cases to test the skill's robustness.
"#;
