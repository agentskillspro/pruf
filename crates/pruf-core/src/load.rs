//! Loading a skill from disk.

use std::path::Path;

use crate::error::Result;
use crate::parser::parse_skill;
use crate::types::Skill;

/// Read and parse a SKILL.md, remembering where it came from so runtime tests
/// can install the real file and its supporting files.
pub fn load_skill(path: &Path) -> Result<Skill> {
    let content = std::fs::read_to_string(path)?;
    let mut skill = parse_skill(&content)?;
    skill.source_path = Some(path.to_path_buf());
    Ok(skill)
}
