//! Corpus serialization to/from JSONL files.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use crate::error::CorpusError;
use crate::types::{Corpus, Prompt};

/// Save a corpus to a JSONL file (one prompt per line).
pub fn save_corpus(corpus: &Corpus, path: &Path) -> Result<(), CorpusError> {
    let file = std::fs::File::create(path)?;
    let mut writer = std::io::BufWriter::new(file);

    for prompt in corpus.all_prompts() {
        let line = serde_json::to_string(prompt)
            .map_err(|e| CorpusError::GenerationFailed(e.to_string()))?;
        writeln!(writer, "{}", line)?;
    }

    Ok(())
}

/// Load a corpus from a JSONL file.
pub fn load_corpus(path: &Path, skill_name: &str) -> Result<Corpus, CorpusError> {
    let file = std::fs::File::open(path)?;
    let reader = BufReader::new(file);

    let mut explicit = Vec::new();
    let mut implicit = Vec::new();
    let mut negative = Vec::new();
    let mut edge_cases = Vec::new();
    let mut boundary = Vec::new();

    for line in reader.lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let prompt: Prompt = serde_json::from_str(line)
            .map_err(|e| CorpusError::GenerationFailed(format!("Invalid JSONL: {}", e)))?;

        match prompt.category {
            crate::types::PromptCategory::Explicit => explicit.push(prompt),
            crate::types::PromptCategory::Implicit => implicit.push(prompt),
            crate::types::PromptCategory::Negative => negative.push(prompt),
            crate::types::PromptCategory::EdgeCase => edge_cases.push(prompt),
            crate::types::PromptCategory::Boundary => boundary.push(prompt),
        }
    }

    Ok(Corpus {
        skill_name: skill_name.to_string(),
        explicit_triggers: explicit,
        implicit_triggers: implicit,
        negative_triggers: negative,
        edge_cases,
        boundary_prompts: boundary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PromptCategory;

    fn make_test_corpus() -> Corpus {
        Corpus {
            skill_name: "test-skill".to_string(),
            explicit_triggers: vec![Prompt {
                text: "use test skill".to_string(),
                category: PromptCategory::Explicit,
                expected_trigger: true,
                generated_by: "test".to_string(),
                metadata: None,
            }],
            implicit_triggers: vec![Prompt {
                text: "I need help testing".to_string(),
                category: PromptCategory::Implicit,
                expected_trigger: true,
                generated_by: "test".to_string(),
                metadata: None,
            }],
            negative_triggers: vec![Prompt {
                text: "unrelated question".to_string(),
                category: PromptCategory::Negative,
                expected_trigger: false,
                generated_by: "test".to_string(),
                metadata: None,
            }],
            edge_cases: vec![],
            boundary_prompts: vec![],
        }
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let corpus = make_test_corpus();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("corpus.jsonl");

        save_corpus(&corpus, &path).unwrap();
        let loaded = load_corpus(&path, "test-skill").unwrap();

        assert_eq!(loaded.skill_name, "test-skill");
        assert_eq!(loaded.explicit_triggers.len(), 1);
        assert_eq!(loaded.implicit_triggers.len(), 1);
        assert_eq!(loaded.negative_triggers.len(), 1);
        assert_eq!(loaded.edge_cases.len(), 0);
        assert_eq!(loaded.explicit_triggers[0].text, "use test skill");
    }

    #[test]
    fn test_load_empty_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.jsonl");
        std::fs::write(&path, "").unwrap();

        let loaded = load_corpus(&path, "empty").unwrap();
        assert_eq!(loaded.total_count(), 0);
    }
}
