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

/// The result of a scan: the SKILL.md files found, plus whatever couldn't be
/// scanned (unreadable directories, broken links, link loops), so a partial
/// scan isn't mistaken for a complete one.
#[derive(Debug, Default)]
pub struct Scan {
    pub files: Vec<PathBuf>,
    pub problems: Vec<String>,
}

impl Scan {
    /// Print each problem to stderr as a warning.
    pub fn warn(&self) {
        for p in &self.problems {
            anstream::eprintln!("\x1b[33mwarning:\x1b[0m couldn't scan {p}");
        }
    }

    fn problem(&mut self, p: String) {
        if !self.problems.contains(&p) {
            self.problems.push(p);
        }
    }
}

/// Find SKILL.md files under `path` (a file or directory), warning on stderr
/// about anything that couldn't be scanned.
///
/// Errors if `path` doesn't exist, so typos aren't reported as "no skills".
pub fn skill_files(path: &Path) -> Result<Vec<PathBuf>> {
    let scan = scan(path)?;
    scan.warn();
    Ok(scan.files)
}

/// Like [`skill_files`], but returns the problems instead of printing them.
pub fn scan(path: &Path) -> Result<Scan> {
    if !path.exists() {
        bail!("path not found: {}", path.display());
    }
    let mut scan = Scan::default();
    if path.is_file() {
        scan.files.push(path.to_path_buf());
    } else {
        project(path, &mut HashSet::new(), &mut scan);
    }
    Ok(scan)
}

/// Project skills under `dir`: the explicit skill roots (scanned even if
/// gitignored), then everything else that isn't gitignored.
fn project(dir: &Path, seen: &mut HashSet<PathBuf>, scan: &mut Scan) {
    let roots: Vec<PathBuf> = [".claude/skills", "skills"]
        .iter()
        .map(|r| dir.join(r))
        .filter(|d| d.is_dir())
        .collect();
    let mut found = Vec::new();
    for root in &roots {
        found.extend(walk(root, false, scan));
    }
    found.extend(walk(dir, true, scan));
    for p in found {
        let key = p.canonicalize().unwrap_or_else(|_| p.clone());
        if seen.insert(key) {
            scan.files.push(p);
        }
    }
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
/// Anything that couldn't be scanned is reported on stderr.
pub fn installed(cwd: &Path, home: Option<&Path>) -> Vec<Found> {
    let mut seen = HashSet::new();
    let mut scan = Scan::default();
    project(cwd, &mut seen, &mut scan);
    let mut out: Vec<Found> = std::mem::take(&mut scan.files)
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
        for path in walk(&dir, false, &mut scan) {
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            if seen.insert(key) {
                out.push(Found {
                    path,
                    source: Source::User,
                });
            }
        }
    }
    scan.warn();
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

fn walk(root: &Path, respect_gitignore: bool, scan: &mut Scan) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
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
        .build();
    for entry in walker {
        let e = match entry {
            Ok(e) => e,
            Err(err) => {
                scan.problem(err.to_string());
                continue;
            }
        };
        if !(e.file_type().is_some_and(|t| t.is_file()) && e.file_name() == "SKILL.md") {
            continue;
        }
        let p = e.into_path();
        // `./x/SKILL.md` -> `x/SKILL.md`
        files.push(match p.strip_prefix(".") {
            Ok(rel) if !rel.as_os_str().is_empty() => rel.to_path_buf(),
            _ => p,
        });
    }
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

    #[cfg(unix)]
    #[test]
    fn broken_links_are_reported_once_not_silently_dropped() {
        let proj = tempfile::tempdir().unwrap();
        skill(proj.path(), ".claude/skills/a/SKILL.md");
        std::os::unix::fs::symlink(
            proj.path().join("nowhere"),
            proj.path().join(".claude/skills/broken"),
        )
        .unwrap();
        let scan = scan(proj.path()).unwrap();
        assert_eq!(scan.files.len(), 1);
        assert_eq!(scan.problems.len(), 1, "{:?}", scan.problems);
        assert!(scan.problems[0].contains("broken"), "{:?}", scan.problems);
    }
}
