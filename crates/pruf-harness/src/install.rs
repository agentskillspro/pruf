//! Installing skills into an agent's throwaway project.
//!
//! A skill loaded from disk is installed as-is: its SKILL.md bytes and the
//! regular files next to it, so the agent sees exactly what users install.
//! Skills built in memory (or edited after loading, as `improve` does) are
//! written out from their parsed fields, keeping every frontmatter key.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pruf_core::Skill;

use crate::error::{HarnessError, Result};

/// Most bytes copied from one skill directory.
pub const MAX_SKILL_BYTES: u64 = 5 * 1024 * 1024;
/// Most files copied from one skill directory.
pub const MAX_SKILL_FILES: usize = 1_000;

/// Install `target` and its `competitors` under `skills_root` (a project's
/// `.claude/skills`). Returns the name the agent will know `target` by.
///
/// Fails before writing anything if two skills would land in the same
/// directory or share a name, since the agent would then see only one.
pub fn install_all(skills_root: &Path, target: &Skill, competitors: &[Skill]) -> Result<String> {
    let all: Vec<&Skill> = std::iter::once(target).chain(competitors).collect();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for skill in &all {
        let dir = dir_name(skill);
        let mut keys = vec![dir.to_lowercase()];
        let id = identity(skill).to_lowercase();
        if id != keys[0] {
            keys.push(id);
        }
        for key in keys {
            if let Some(other) = seen.insert(key.clone(), origin(skill)) {
                return Err(HarnessError::Config(format!(
                    "{other} and {} would both install as skill '{key}'; \
                     the agent would only see one of them",
                    origin(skill)
                )));
            }
        }
    }

    for skill in &all {
        install(skills_root, skill)?;
    }
    Ok(identity(target))
}

/// The name the agent knows a skill by: its frontmatter `name`, or its
/// directory name when the frontmatter doesn't declare one.
pub fn identity(skill: &Skill) -> String {
    if skill.frontmatter.name {
        skill.name.clone()
    } else {
        dir_name(skill)
    }
}

/// The directory the skill is installed into: the one it came from, or one
/// derived from its name.
pub fn dir_name(skill: &Skill) -> String {
    skill
        .source_path
        .as_deref()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")
        .map(String::from)
        .unwrap_or_else(|| sanitize(&skill.name))
}

fn sanitize(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "skill".into() } else { s }
}

fn origin(skill: &Skill) -> String {
    match &skill.source_path {
        Some(p) => p.display().to_string(),
        None => format!("skill '{}'", skill.name),
    }
}

fn install(skills_root: &Path, skill: &Skill) -> Result<()> {
    let dest = skills_root.join(dir_name(skill));
    std::fs::create_dir_all(&dest)?;
    let Some(source) = skill.source_path.as_deref() else {
        std::fs::write(dest.join("SKILL.md"), skill_file(skill))?;
        return Ok(());
    };

    let bytes = std::fs::read(source)
        .map_err(|e| HarnessError::Config(format!("couldn't read {}: {e}", source.display())))?;
    // `improve` edits a loaded skill before testing it; install the edit.
    let unchanged = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| pruf_core::parse_skill(s).ok())
        .is_some_and(|on_disk| same_definition(&on_disk, skill));
    if unchanged {
        std::fs::write(dest.join("SKILL.md"), &bytes)?;
    } else {
        std::fs::write(dest.join("SKILL.md"), skill_file(skill))?;
    }

    let dir = match source.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    copy_supporting_files(&dir, &dest, source)
}

fn same_definition(a: &Skill, b: &Skill) -> bool {
    a.name == b.name
        && a.description == b.description
        && a.content == b.content
        && serde_json::to_value(&a.metadata).ok() == serde_json::to_value(&b.metadata).ok()
}

/// Copy the regular files under `dir` (except the SKILL.md itself and
/// `.git`) into `dest`. Symlinks are skipped so a skill can't pull in files
/// from elsewhere on the machine.
fn copy_supporting_files(dir: &Path, dest: &Path, skill_md: &Path) -> Result<()> {
    let skill_md = skill_md.file_name();
    let too_big = || {
        HarnessError::Config(format!(
            "{} holds more than {} files or {} MB; runtime tests install the whole \
             skill directory, so keep each skill in its own directory",
            dir.display(),
            MAX_SKILL_FILES,
            MAX_SKILL_BYTES / (1024 * 1024)
        ))
    };
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        for entry in std::fs::read_dir(dir.join(&rel))? {
            let entry = entry?;
            let name = entry.file_name();
            let rel_path = rel.join(&name);
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                tracing::warn!(path = %dir.join(&rel_path).display(), "skipping symlink in skill directory");
            } else if kind.is_dir() {
                if name != ".git" {
                    std::fs::create_dir_all(dest.join(&rel_path))?;
                    stack.push(rel_path);
                }
            } else if kind.is_file() {
                // The skill's own file (possibly not named SKILL.md, as in
                // `compare SKILL.md SKILL.v2.md`) was already written.
                if rel.as_os_str().is_empty()
                    && (Some(name.as_os_str()) == skill_md || name == "SKILL.md")
                {
                    continue;
                }
                files += 1;
                bytes += entry.metadata()?.len();
                if files > MAX_SKILL_FILES || bytes > MAX_SKILL_BYTES {
                    return Err(too_big());
                }
                std::fs::copy(entry.path(), dest.join(&rel_path))?;
            }
        }
    }
    Ok(())
}

/// Write a skill out from its parsed fields. Every frontmatter key is kept
/// (as JSON, which is valid YAML) so invocation controls such as
/// `disable-model-invocation` still apply.
pub fn skill_file(skill: &Skill) -> String {
    let json = |v: &serde_json::Value| serde_json::to_string(v).unwrap_or_default();
    let mut out = String::from("---\n");
    out += &format!("name: {}\n", json(&skill.name.clone().into()));
    if let Some(d) = &skill.description {
        out += &format!("description: {}\n", json(&d.clone().into()));
    }
    let m = &skill.metadata;
    let mut keys: Vec<&String> = m.custom.keys().collect();
    keys.sort();
    for key in keys {
        if key != "name" && key != "description" {
            out += &format!("{}: {}\n", json(&key.clone().into()), json(&m.custom[key]));
        }
    }
    for (key, list) in [
        ("triggers", &m.triggers),
        ("tools", &m.tools),
        ("env_vars", &m.env_vars),
        ("dependencies", &m.dependencies),
        ("tags", &m.tags),
    ] {
        if !list.is_empty() {
            out += &format!("{key}: {}\n", json(&list.clone().into()));
        }
    }
    out += "---\n\n";
    out += &skill.content;
    out += "\n";
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_skill(dir: &Path, name: &str, md: &str) -> PathBuf {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("SKILL.md");
        std::fs::write(&p, md).unwrap();
        p
    }

    const MD: &str = "---\nname: code-review\ndescription: Review a pull request\nallowed-tools: Read Grep\ndisable-model-invocation: true\n---\n\n# Code Review\n\nSee [the checklist](reference/checklist.md).\n";

    #[test]
    fn installs_original_bytes_and_supporting_files() {
        let src = tempfile::tempdir().unwrap();
        let path = write_skill(src.path(), "code-review", MD);
        let refs = src.path().join("code-review/reference");
        std::fs::create_dir_all(&refs).unwrap();
        std::fs::write(refs.join("checklist.md"), "- bugs\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", src.path().join("code-review/passwd")).unwrap();

        let skill = pruf_core::load_skill(&path).unwrap();
        let root = tempfile::tempdir().unwrap();
        let id = install_all(root.path(), &skill, &[]).unwrap();
        assert_eq!(id, "code-review");
        let dest = root.path().join("code-review");
        assert_eq!(std::fs::read_to_string(dest.join("SKILL.md")).unwrap(), MD);
        assert_eq!(
            std::fs::read_to_string(dest.join("reference/checklist.md")).unwrap(),
            "- bugs\n"
        );
        assert!(
            !dest.join("passwd").exists(),
            "symlinks must not be followed"
        );
    }

    #[test]
    fn edited_skill_is_written_from_its_fields_keeping_frontmatter() {
        let src = tempfile::tempdir().unwrap();
        let path = write_skill(src.path(), "code-review", MD);
        let mut skill = pruf_core::load_skill(&path).unwrap();
        skill.description = Some("Review a pull request: bugs first".into());

        let root = tempfile::tempdir().unwrap();
        install_all(root.path(), &skill, &[]).unwrap();
        let written = std::fs::read_to_string(root.path().join("code-review/SKILL.md")).unwrap();
        let again = pruf_core::parse_skill(&written).unwrap();
        assert_eq!(again.name, "code-review");
        assert_eq!(
            again.description.as_deref(),
            Some("Review a pull request: bugs first")
        );
        assert_eq!(again.metadata.custom["disable-model-invocation"], true);
        assert_eq!(again.metadata.custom["allowed-tools"], "Read Grep");
    }

    #[test]
    fn reconstructed_file_round_trips() {
        let skill = pruf_core::parse_skill(
            "---\nname: x\ndescription: \"Quote: yes\"\ntriggers: [a, b]\n---\n# X\nBody\n",
        )
        .unwrap();
        let again = pruf_core::parse_skill(&skill_file(&skill)).unwrap();
        assert_eq!(again.name, "x");
        assert_eq!(again.description.as_deref(), Some("Quote: yes"));
        assert_eq!(again.metadata.triggers, ["a", "b"]);
        assert_eq!(again.content, skill.content);
    }

    #[test]
    fn colliding_skills_are_rejected_before_writing() {
        let src = tempfile::tempdir().unwrap();
        let a = pruf_core::load_skill(&write_skill(src.path(), "code-review", MD)).unwrap();
        let other = tempfile::tempdir().unwrap();
        let b = pruf_core::load_skill(&write_skill(other.path(), "code-review", MD)).unwrap();

        let root = tempfile::tempdir().unwrap();
        let err = install_all(root.path(), &a, &[b]).unwrap_err().to_string();
        assert!(err.contains("would both install"), "{err}");
        assert!(err.contains(&src.path().display().to_string()), "{err}");
        assert!(err.contains(&other.path().display().to_string()), "{err}");
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);

        // Different directories, same declared name.
        let renamed = pruf_core::load_skill(&write_skill(
            other.path(),
            "reviewer",
            "---\nname: code-review\ndescription: Another\n---\nBody\n",
        ))
        .unwrap();
        assert!(install_all(root.path(), &a, &[renamed]).is_err());

        // Inline skills whose names sanitize to the same directory.
        let x = pruf_core::parse_skill("---\nname: My Skill\ndescription: d\n---\nB\n").unwrap();
        let y = pruf_core::parse_skill("---\nname: my-skill\ndescription: d\n---\nB\n").unwrap();
        assert!(install_all(root.path(), &x, &[y]).is_err());
    }

    #[test]
    fn oversized_skill_directory_is_rejected() {
        let src = tempfile::tempdir().unwrap();
        let path = write_skill(
            src.path(),
            "big",
            "---\nname: big\ndescription: d\n---\nB\n",
        );
        let f = std::fs::File::create(src.path().join("big/blob.bin")).unwrap();
        f.set_len(MAX_SKILL_BYTES + 1).unwrap();
        let skill = pruf_core::load_skill(&path).unwrap();
        let root = tempfile::tempdir().unwrap();
        let err = install_all(root.path(), &skill, &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("more than"), "{err}");
    }
}
