//! Finding SKILL.md files on disk.

use anyhow::{Result, bail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Directories never worth descending into.
const SKIP_DIRS: &[&str] = &["node_modules", "target", "dist", "build", "vendor"];

/// Hidden directories that commonly hold skills.
const HIDDEN_SKILL_DIRS: &[&str] = &[".claude", ".agents", ".cursor", ".codex"];

/// Maximum directory depth for a project-wide scan.
const MAX_DEPTH: usize = 8;

/// The user's home directory. `$HOME` wins when set (also on Windows, where
/// Git Bash sets it and `dirs` would otherwise ignore it).
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::home_dir)
}

/// Where a discovered skill came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Inside the current project.
    Project,
    /// The user's personal skills (`~/.claude/skills`).
    User,
}

#[derive(Debug, Clone)]
pub struct Found {
    pub path: PathBuf,
    pub source: Source,
}

/// Find SKILL.md files under `path` (a file or directory).
///
/// Errors if `path` doesn't exist, so typos aren't reported as "no skills".
pub fn skill_files(path: &Path) -> Result<Vec<PathBuf>> {
    if !path.exists() {
        bail!("path not found: {}", path.display());
    }
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    Ok(project(path, &mut HashSet::new()))
}

/// Project skills under `dir`: the explicit skill roots (scanned even if
/// gitignored), then everything else that isn't gitignored.
fn project(dir: &Path, seen: &mut HashSet<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let roots = [".claude/skills", "skills"]
        .iter()
        .map(|r| dir.join(r))
        .filter(|d| d.is_dir());
    for p in roots.flat_map(|d| walk(&d, false)).chain(walk(dir, true)) {
        let key = p.canonicalize().unwrap_or_else(|_| p.clone());
        if seen.insert(key) {
            out.push(p);
        }
    }
    out
}

/// Accept either a SKILL.md path or the skill's directory.
pub fn skill_file(path: PathBuf) -> Result<PathBuf> {
    if path.is_dir() {
        let file = path.join("SKILL.md");
        anyhow::ensure!(file.is_file(), "no SKILL.md in {}", path.display());
        return Ok(file);
    }
    Ok(path)
}

/// The skills an agent would see from `cwd`: project skills (respecting
/// .gitignore) plus personal skills in `home/.claude/skills`. Deduplicated.
pub fn installed(cwd: &Path, home: Option<&Path>) -> Vec<Found> {
    let mut seen = HashSet::new();
    let mut out: Vec<Found> = project(cwd, &mut seen)
        .into_iter()
        .map(|path| Found {
            path,
            source: Source::Project,
        })
        .collect();
    if let Some(dir) = home
        .map(|h| h.join(".claude/skills"))
        .filter(|d| d.is_dir())
    {
        for path in walk(&dir, false) {
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            if seen.insert(key) {
                out.push(Found {
                    path,
                    source: Source::User,
                });
            }
        }
    }
    out
}

/// Places [`installed`] looks, for "nothing found" messages.
pub fn searched_locations(cwd: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut v = vec![cwd.join(".claude/skills"), cwd.to_path_buf()];
    if let Some(h) = home {
        v.push(h.join(".claude/skills"));
    }
    v
}

fn walk(root: &Path, respect_gitignore: bool) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(respect_gitignore)
        .git_global(false)
        .git_exclude(respect_gitignore)
        .require_git(false)
        .max_depth(Some(MAX_DEPTH))
        .follow_links(true)
        .filter_entry(|e| {
            if e.depth() == 0 || !e.file_type().is_some_and(|t| t.is_dir()) {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if name.starts_with('.') {
                HIDDEN_SKILL_DIRS.contains(&name.as_ref())
            } else {
                !SKIP_DIRS.contains(&name.as_ref())
            }
        })
        .build()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()) && e.file_name() == "SKILL.md")
        .map(|e| {
            let p = e.into_path();
            // `./x/SKILL.md` -> `x/SKILL.md`
            match p.strip_prefix(".") {
                Ok(rel) if !rel.as_os_str().is_empty() => rel.to_path_buf(),
                _ => p,
            }
        })
        .collect();
    files.sort();
    files
}

/// A path for display: forward slashes on every OS, so commands can be
/// copy-pasted and GitHub annotations resolve.
pub fn slash(path: &Path) -> String {
    let s = path.display().to_string();
    if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s
    }
}

/// A path relative to `base` when possible, for compact display.
pub fn display_path(path: &Path, base: &Path, home: Option<&Path>) -> String {
    if let Ok(rel) = path.strip_prefix(base) {
        return slash(rel);
    }
    if let Some(h) = home
        && let Ok(rel) = path.strip_prefix(h)
    {
        return format!("~/{}", slash(rel));
    }
    slash(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn skill(dir: &Path, rel: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "---\nname: x\ndescription: y\n---\n").unwrap();
    }

    #[test]
    fn finds_hidden_claude_skills_but_skips_other_hidden_dirs() {
        let t = tempfile::tempdir().unwrap();
        skill(t.path(), ".claude/skills/a/SKILL.md");
        skill(t.path(), ".git/x/SKILL.md");
        skill(t.path(), "node_modules/pkg/SKILL.md");
        skill(t.path(), "docs/b/SKILL.md");
        let found = skill_files(t.path()).unwrap();
        let names: Vec<_> = found
            .iter()
            .map(|p| {
                p.strip_prefix(t.path())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(names, vec![".claude/skills/a/SKILL.md", "docs/b/SKILL.md"]);
    }

    #[test]
    fn missing_path_is_an_error() {
        assert!(skill_files(Path::new("/definitely/not/here")).is_err());
    }

    #[test]
    fn installed_dedupes_and_tags_sources() {
        let proj = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        skill(proj.path(), ".claude/skills/a/SKILL.md");
        skill(home.path(), ".claude/skills/b/SKILL.md");
        let found = installed(proj.path(), Some(home.path()));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].source, Source::Project);
        assert_eq!(found[1].source, Source::User);
    }

    #[test]
    fn gitignored_dirs_skipped_in_project_scan_but_not_skill_roots() {
        let proj = tempfile::tempdir().unwrap();
        fs::write(proj.path().join(".gitignore"), ".claude/\nignored/\n").unwrap();
        skill(proj.path(), ".claude/skills/a/SKILL.md");
        skill(proj.path(), "ignored/c/SKILL.md");
        let found = installed(proj.path(), None);
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with(".claude/skills/a/SKILL.md"));
    }
}
