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

/// Project skill roots, relative to the project (and, for the hidden ones,
/// each parent directory up to the repository root).
const PROJECT_ROOTS: &[&str] = &[".claude/skills", ".agents/skills", "skills"];

/// Skill roots agents also read from parent directories up to the repo root:
/// Claude Code (`.claude/skills`) and Codex (`.agents/skills`).
const INHERITED_ROOTS: &[&str] = &[".claude/skills", ".agents/skills"];

/// Personal skill roots under the home directory: Claude Code, Codex (shared
/// `.agents` convention), and Codex's own home (whose `.system` skills are
/// Codex's bundled ones and are skipped like any hidden directory).
const PERSONAL_ROOTS: &[&str] = &[".claude/skills", ".agents/skills", ".codex/skills"];

/// Where a discovered skill came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Inside the current project (or a parent directory up to the repo root).
    Project,
    /// The user's personal skills (`~/.claude/skills`, `~/.agents/skills`,
    /// `~/.codex/skills`).
    User,
}

#[derive(Debug, Clone)]
pub struct Found {
    pub path: PathBuf,
    pub source: Source,
}

/// The agent that loads a skill from where it sits, judged by its path:
/// `claude-code` for `.claude/skills`, `codex` for `.agents/skills` and
/// `.codex/skills`. `None` for a skill no agent picks up from there by
/// default (e.g. a top-level `skills/` folder).
pub fn agent_for(path: &Path) -> Option<&'static str> {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.windows(2).rev().find_map(|w| {
        if w[1] != "skills" {
            return None;
        }
        match w[0].as_str() {
            ".claude" => Some("claude-code"),
            ".agents" | ".codex" => Some("codex"),
            _ => None,
        }
    })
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
    let roots: Vec<PathBuf> = PROJECT_ROOTS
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
    if !path.exists()
        && let Some(name) = path.to_str().filter(|n| !n.contains(['/', '\\']))
    {
        let cwd = std::env::current_dir()?;
        return by_name(name, &installed(&cwd, home_dir().as_deref()), &cwd);
    }
    Ok(path)
}

/// Resolve a bare skill name (`code-review`) to the installed skill whose
/// directory or frontmatter `name` it is, so `pruf why-not code-review ...`
/// works as well as the path. Agents often pass the name.
fn by_name(name: &str, found: &[Found], cwd: &Path) -> Result<PathBuf> {
    let matches: Vec<&PathBuf> = found
        .iter()
        .map(|f| &f.path)
        .filter(|p| {
            let dir = p
                .parent()
                .and_then(Path::file_name)
                .and_then(|d| d.to_str());
            dir.is_some_and(|d| d.eq_ignore_ascii_case(name))
                || std::fs::read_to_string(p)
                    .ok()
                    .and_then(|c| pruf_core::parse_skill(&c).ok())
                    .is_some_and(|s| s.frontmatter.name && s.name == name)
        })
        .collect();
    let shown = |p: &Path| slash(p.strip_prefix(cwd).unwrap_or(p));
    match matches.as_slice() {
        [one] => Ok((*one).clone()),
        [] => {
            let mut names: Vec<String> = found
                .iter()
                .filter_map(|f| {
                    f.path
                        .parent()
                        .and_then(Path::file_name)
                        .map(|d| d.to_string_lossy().into_owned())
                })
                .collect();
            names.sort();
            names.dedup();
            bail!(
                "{name}: no such file, and no installed skill is called that (installed: {}). \
                 Pass the skill's directory or its SKILL.md",
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            )
        }
        many => bail!(
            "{name} matches more than one installed skill ({}); pass the one you mean by path",
            many.iter().map(|p| shown(p)).collect::<Vec<_>>().join(", ")
        ),
    }
}

/// The skills an agent would see from `cwd`, deduplicated:
/// - project skills (respecting .gitignore, plus the explicit skill roots);
/// - `.claude/skills` and `.agents/skills` in each parent directory up to the
///   repository root, which Claude Code and Codex also load;
/// - personal skills in `~/.claude/skills`, `~/.agents/skills` and
///   `~/.codex/skills`.
///
/// Anything that couldn't be scanned is reported on stderr.
pub fn installed(cwd: &Path, home: Option<&Path>) -> Vec<Found> {
    let mut seen = HashSet::new();
    let mut scan = Scan::default();
    project(cwd, &mut seen, &mut scan);
    for dir in parent_roots(cwd, home) {
        for path in walk(&dir, false, &mut scan) {
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            if seen.insert(key) {
                scan.files.push(path);
            }
        }
    }
    let mut out: Vec<Found> = std::mem::take(&mut scan.files)
        .into_iter()
        .map(|path| Found {
            path,
            source: Source::Project,
        })
        .collect();
    for dir in home
        .into_iter()
        .flat_map(|h| PERSONAL_ROOTS.iter().map(move |r| h.join(r)))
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

/// `.claude/skills` and `.agents/skills` in each parent of `cwd` up to and
/// including the repository root (the nearest ancestor with a `.git`). Empty
/// outside a repository, so pruf never wanders up into unrelated directories.
/// The home directory is left to the personal scan (a dotfiles repo in `~`
/// mustn't turn personal skills into project ones).
fn parent_roots(cwd: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let cwd = canon(cwd);
    let home = home.map(canon);
    let Some(repo_root) = cwd.ancestors().find(|a| a.join(".git").exists()) else {
        return Vec::new();
    };
    cwd.ancestors()
        .skip(1)
        .take_while(|a| a.starts_with(repo_root))
        .filter(|a| home.as_deref() != Some(*a))
        .flat_map(|a| INHERITED_ROOTS.iter().map(move |r| a.join(r)))
        .filter(|d| d.is_dir())
        .collect()
}

/// Places [`installed`] looks, for "nothing found" messages.
pub fn searched_locations(cwd: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = INHERITED_ROOTS.iter().map(|r| cwd.join(r)).collect();
    v.push(cwd.to_path_buf());
    if let Some(h) = home {
        v.extend(PERSONAL_ROOTS.iter().map(|r| h.join(r)));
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

    fn rel(found: &[Found], base: &Path) -> Vec<String> {
        let base = base.canonicalize().unwrap();
        found
            .iter()
            .map(|f| {
                let p = f.path.canonicalize().unwrap();
                p.strip_prefix(&base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn finds_codex_and_agents_skills_project_and_personal() {
        let proj = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        // Gitignored, like many projects ignore agent folders: still found.
        fs::write(proj.path().join(".gitignore"), ".agents/\n").unwrap();
        skill(proj.path(), ".agents/skills/a/SKILL.md");
        skill(home.path(), ".agents/skills/b/SKILL.md");
        skill(home.path(), ".codex/skills/c/SKILL.md");
        // Codex's bundled skills are its own, not the user's.
        skill(home.path(), ".codex/skills/.system/skill-creator/SKILL.md");
        let found = installed(proj.path(), Some(home.path()));
        assert_eq!(
            rel(&found[..1], proj.path()),
            vec![".agents/skills/a/SKILL.md"]
        );
        assert_eq!(found[0].source, Source::Project);
        assert_eq!(
            rel(&found[1..], home.path()),
            vec![".agents/skills/b/SKILL.md", ".codex/skills/c/SKILL.md"]
        );
        assert!(found[1..].iter().all(|f| f.source == Source::User));
    }

    #[test]
    fn parent_skill_roots_up_to_the_repo_root() {
        let repo = tempfile::tempdir().unwrap();
        fs::create_dir(repo.path().join(".git")).unwrap();
        skill(repo.path(), ".claude/skills/root-claude/SKILL.md");
        skill(repo.path(), ".agents/skills/root-agents/SKILL.md");
        // Not an agent skill root: only scanned when it's under the cwd.
        skill(repo.path(), "docs/other/SKILL.md");
        let pkg = repo.path().join("packages/web");
        skill(&pkg, ".claude/skills/web/SKILL.md");
        let found = installed(&pkg, None);
        let mut names = rel(&found, repo.path());
        names.sort();
        assert_eq!(
            names,
            vec![
                ".agents/skills/root-agents/SKILL.md",
                ".claude/skills/root-claude/SKILL.md",
                "packages/web/.claude/skills/web/SKILL.md",
            ]
        );
        assert!(found.iter().all(|f| f.source == Source::Project));
    }

    #[test]
    fn parent_scan_stops_at_the_repo_root() {
        let outer = tempfile::tempdir().unwrap();
        skill(outer.path(), ".claude/skills/outer/SKILL.md");
        let repo = outer.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let sub = repo.join("sub");
        skill(&sub, ".claude/skills/in/SKILL.md");
        let found = installed(&sub, None);
        assert_eq!(rel(&found, &sub), vec![".claude/skills/in/SKILL.md"]);
    }

    #[test]
    fn agent_labels_follow_the_skill_root() {
        assert_eq!(
            agent_for(Path::new(".claude/skills/a/SKILL.md")),
            Some("claude-code")
        );
        assert_eq!(
            agent_for(Path::new("/h/.agents/skills/a/SKILL.md")),
            Some("codex")
        );
        assert_eq!(
            agent_for(Path::new("/h/.codex/skills/a/SKILL.md")),
            Some("codex")
        );
        assert_eq!(agent_for(Path::new("skills/a/SKILL.md")), None);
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
