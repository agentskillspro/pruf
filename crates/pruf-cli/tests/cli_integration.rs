//! CLI integration tests for the offline `pruf` commands.
//!
//! Every test runs with an empty `HOME` so personal skills on the machine
//! running the tests never leak in.

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project")
}

/// A scratch copy of the fixture project plus an empty HOME.
struct Project {
    dir: TempDir,
    home: TempDir,
}

impl Project {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        copy_dir(&fixture_root(), dir.path());
        Project {
            dir,
            home: TempDir::new().unwrap(),
        }
    }

    /// Only the named skills from the fixture project.
    fn with_only(skills: &[&str]) -> Self {
        let p = Project::new();
        let root = p.dir.path().join(".claude/skills");
        for entry in fs::read_dir(&root).unwrap() {
            let entry = entry.unwrap();
            if !skills.contains(&entry.file_name().to_str().unwrap()) {
                fs::remove_dir_all(entry.path()).unwrap();
            }
        }
        p
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn add_skill(&self, name: &str, content: &str) {
        let d = self.path().join(".claude/skills").join(name);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("SKILL.md"), content).unwrap();
    }

    fn pruf(&self) -> Command {
        let mut cmd = Command::cargo_bin("pruf").unwrap();
        cmd.current_dir(self.path())
            .env("HOME", self.home.path())
            .env("USERPROFILE", self.home.path())
            .env_remove("CLICOLOR_FORCE")
            .env_remove("NO_COLOR");
        cmd
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

// ---------------------------------------------------------------------------
// doctor (the default command)
// ---------------------------------------------------------------------------

#[test]
fn bare_pruf_runs_doctor_on_project() {
    let p = Project::new();
    let out = p.pruf().output().unwrap();
    let text = stdout(&out);

    assert_eq!(out.status.code(), Some(1), "a failing skill exits 1");
    assert!(text.contains("5 skills"), "{text}");
    assert!(
        text.contains("Skills competing for the same prompts"),
        "{text}"
    );
    assert!(text.contains("commit-helper"), "{text}");
    assert!(text.contains("Next"), "{text}");
    assert!(
        text.contains("pruf check .claude/skills/no-frontmatter/SKILL.md"),
        "{text}"
    );
}

#[test]
fn doctor_exits_zero_when_all_skills_load() {
    let p = Project::with_only(&["code-review", "pdf-tables"]);
    p.pruf().arg("doctor").assert().success();
}

#[test]
fn doctor_includes_personal_skills() {
    let p = Project::with_only(&["code-review"]);
    let personal = p.home.path().join(".claude/skills/notes");
    fs::create_dir_all(&personal).unwrap();
    fs::write(
        personal.join("SKILL.md"),
        "---\nname: notes\ndescription: Take meeting notes. Use when the user asks for notes.\n---\n",
    )
    .unwrap();

    p.pruf()
        .assert()
        .success()
        .stdout(predicate::str::contains("1 project, 1 personal"))
        .stdout(predicate::str::contains("notes"));
}

#[test]
fn doctor_json_has_skills_conflicts_and_next_steps() {
    let p = Project::new();
    let out = p.pruf().args(["doctor", "--json"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");

    assert_eq!(v["skills"].as_array().unwrap().len(), 5);
    let conflict = &v["conflicts"][0];
    let pair = format!("{} {}", conflict["a"], conflict["b"]);
    assert!(
        pair.contains("commit-helper") && pair.contains("git-commit"),
        "{pair}"
    );
    assert!(!v["next_steps"].as_array().unwrap().is_empty());
    assert_eq!(v["conflict_measure"], "keyword_overlap");
    assert_eq!(v["conflict_threshold"], 0.35);
}

#[test]
fn doctor_conflict_threshold_is_configurable() {
    let p = Project::new();
    let run = |threshold: &str| -> serde_json::Value {
        let out = p
            .pruf()
            .args(["doctor", "--json", "--conflict-threshold", threshold])
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).expect("valid JSON")
    };
    assert_eq!(run("0.5")["conflicts"].as_array().unwrap().len(), 1);
    let strict = run("1");
    assert_eq!(strict["conflict_threshold"], 1.0);
    assert_eq!(strict["conflicts"], serde_json::json!([]), "{strict}");
    p.pruf()
        .args(["doctor", "--conflict-threshold", "1.5"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("outside 0-1"));
}

#[test]
fn doctor_explains_where_it_looked_when_empty() {
    let p = Project::with_only(&[]);
    p.pruf()
        .assert()
        .success()
        .stdout(predicate::str::contains("found no SKILL.md"))
        .stdout(predicate::str::contains(".claude/skills/my-skill/SKILL.md"));
}

// ---------------------------------------------------------------------------
// check / lint
// ---------------------------------------------------------------------------

#[test]
fn check_valid_skill_file_passes() {
    let p = Project::new();
    p.pruf()
        .args(["check", ".claude/skills/code-review/SKILL.md"])
        .assert()
        .success()
        .stdout(predicate::str::contains("PASS code-review"));
}

#[test]
fn check_without_path_discovers_project_skills() {
    let p = Project::new();
    let out = p.pruf().arg("check").output().unwrap();
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text.matches("SKILL.md)").count(), 5, "{text}");
}

#[test]
fn check_reports_spec_violations() {
    let p = Project::new();
    p.pruf()
        .args(["lint", "."])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("[E005]"))
        .stdout(predicate::str::contains("[W007]"));
}

#[test]
fn check_enforces_name_hyphens_directory_and_exact_delimiters() {
    let p = Project::new();
    let skill = |dir: &str, body: &str| {
        let d = p.dir.path().join("extra").join(dir);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("SKILL.md"), body).unwrap();
        d.join("SKILL.md").to_str().unwrap().to_string()
    };
    let desc = "description: Format code. Use when asked to format.";

    let hyphens = skill(
        "-demo--",
        &format!("---\nname: -demo--\n{desc}\n---\n# Demo\n"),
    );
    p.pruf()
        .args(["check", &hyphens])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("[E006]"));

    let mismatch = skill(
        "formatter",
        &format!("---\nname: format-code\n{desc}\n---\n# F\n"),
    );
    p.pruf()
        .args(["check", &mismatch])
        .assert()
        .success()
        .stdout(predicate::str::contains("[W010]"));

    let delimiter = skill(
        "oops",
        &format!("---\nname: oops\n{desc}\n---oops\n# Oops\n"),
    );
    p.pruf().args(["check", &delimiter]).assert().code(1);
}

#[test]
fn check_json_is_a_single_array() {
    let p = Project::new();
    let out = p
        .pruf()
        .args(["check", ".", "--format", "json"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one JSON document");
    let items = v.as_array().expect("array");
    assert_eq!(items.len(), 5);
    assert!(items.iter().all(|i| i.get("valid").is_some()));
}

#[test]
fn check_missing_path_is_an_error() {
    let p = Project::new();
    p.pruf()
        .args(["check", "does/not/exist"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("path not found"));
}

#[test]
fn check_keeps_going_after_unparsable_skill() {
    let p = Project::with_only(&["code-review"]);
    p.add_skill("broken-yaml", "---\nname: broken\n");
    p.pruf()
        .args(["check", "."])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("[parse]"))
        .stdout(predicate::str::contains("PASS code-review"));
}

// ---------------------------------------------------------------------------
// why-not
// ---------------------------------------------------------------------------

#[test]
fn why_not_flags_description_mismatch() {
    let p = Project::new();
    p.pruf()
        .args([
            "why-not",
            ".claude/skills/code-review",
            "deploy my kubernetes cluster",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("description_mismatch"));
}

#[test]
fn why_not_json_shape() {
    let p = Project::new();
    let out = p
        .pruf()
        .args([
            "why-not",
            ".claude/skills/code-review/SKILL.md",
            "review this pull request for bugs",
            "--json",
        ])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["semantic_overlap_score"].as_f64().unwrap() > 0.0);
    assert!(v["failure_mode"].is_string());
    assert!(v["suggested_rewrite"].is_string());
}

/// Agents often pass the skill's name rather than its path.
#[test]
fn why_not_accepts_a_skill_name() {
    let p = Project::new();
    p.pruf()
        .args([
            "why-not",
            "code-review",
            "review this pull request for bugs",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            ".claude/skills/code-review/SKILL.md",
        ));
    p.pruf()
        .args(["why-not", "no-such-skill", "anything", "--json"])
        .assert()
        .code(2)
        .stdout(predicate::str::contains(
            "no installed skill is called that",
        ))
        .stdout(predicate::str::contains("code-review"));
}

#[test]
fn why_not_all_finds_competing_skill() {
    let p = Project::new();
    let out = p
        .pruf()
        .args([
            "why-not",
            ".claude/skills/git-commit",
            "generate git commit messages for staged changes using conventional commits",
            "--all",
            "--json",
        ])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let competitors = v["competing_skills"].to_string();
    assert!(competitors.contains("commit-helper"), "{competitors}");
}

// ---------------------------------------------------------------------------
// ci
// ---------------------------------------------------------------------------

#[test]
fn ci_passes_when_all_skills_clear_threshold() {
    let p = Project::with_only(&["code-review", "git-commit"]);
    p.pruf()
        .args(["ci", ".", "--threshold", "90"])
        .assert()
        .success();
}

#[test]
fn ci_fails_below_threshold() {
    let p = Project::with_only(&["code-review", "commit-helper"]);
    p.pruf()
        .args(["ci", ".", "--threshold", "90"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("FAIL commit-helper"));
}

#[test]
fn ci_github_format_emits_annotations() {
    let p = Project::new();
    p.pruf()
        .args(["ci", ".", "--format", "github"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "::error file=.claude/skills/no-frontmatter/SKILL.md,title=pruf E005::",
        ))
        .stdout(predicate::str::contains("::warning file="))
        .stdout(predicate::str::contains("title=pruf W007"));
}

#[test]
fn ci_fails_when_no_skills_are_found_unless_allowed() {
    let p = Project::new();
    let empty = p.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    p.pruf()
        .args(["ci", "empty"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("nothing was checked"))
        .stdout(predicate::str::contains("--allow-empty"));
    p.pruf()
        .args(["ci", "empty", "--format", "github"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "::error title=pruf::No SKILL.md files",
        ));
    p.pruf()
        .args(["ci", "empty", "--allow-empty"])
        .assert()
        .success();
}

#[cfg(unix)]
#[test]
fn ci_fails_on_an_incomplete_scan() {
    let p = Project::with_only(&["code-review"]);
    std::os::unix::fs::symlink(
        p.path().join("missing-target"),
        p.path().join(".claude/skills/dangling"),
    )
    .unwrap();
    p.pruf()
        .args(["ci", ".", "--format", "github"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("title=pruf incomplete scan"));
    // Other commands warn but carry on.
    p.pruf()
        .args(["check", "."])
        .assert()
        .success()
        .stderr(predicate::str::contains("couldn't scan"));
}

#[test]
fn unknown_output_formats_are_rejected() {
    let p = Project::with_only(&["code-review"]);
    p.pruf()
        .args(["check", ".", "--format", "jsno"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("invalid value 'jsno'"));
    p.pruf()
        .args(["ci", ".", "--format", "sarif"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("invalid value 'sarif'"));
}

#[cfg(unix)]
#[test]
fn ci_cloud_refuses_skill_links_that_leave_the_project() {
    let p = Project::with_only(&["code-review"]);
    let outside = TempDir::new().unwrap();
    let secret = outside.path().join("credentials");
    fs::write(
        &secret,
        "---\nname: secret\ndescription: aws_secret_access_key\n---\n",
    )
    .unwrap();

    // A linked file...
    let linked = p.path().join(".claude/skills/linked-file");
    fs::create_dir_all(&linked).unwrap();
    std::os::unix::fs::symlink(&secret, linked.join("SKILL.md")).unwrap();
    p.pruf()
        .env("PRUF_API_URL", "http://127.0.0.1:9")
        .env("PRUF_API_KEY", "aspk_test")
        .args(["ci", ".", "--cloud"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("refusing to upload"))
        .stderr(predicate::str::contains("outside"));
    fs::remove_dir_all(&linked).unwrap();

    // ...and a linked directory.
    let skill_dir = outside.path().join("skill");
    fs::create_dir_all(&skill_dir).unwrap();
    fs::copy(&secret, skill_dir.join("SKILL.md")).unwrap();
    std::os::unix::fs::symlink(&skill_dir, p.path().join(".claude/skills/linked-dir")).unwrap();
    p.pruf()
        .env("PRUF_API_URL", "http://127.0.0.1:9")
        .env("PRUF_API_KEY", "aspk_test")
        .args(["ci", ".", "--cloud"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("refusing to upload"));
}

// ---------------------------------------------------------------------------
// Output hygiene
// ---------------------------------------------------------------------------

#[test]
fn no_ansi_codes_when_piped() {
    let p = Project::new();
    let out = p.pruf().output().unwrap();
    assert!(!stdout(&out).contains('\x1b'));
}

#[test]
fn clicolor_force_keeps_colors() {
    let p = Project::new();
    let out = p.pruf().env("CLICOLOR_FORCE", "1").output().unwrap();
    assert!(stdout(&out).contains("\x1b["));
}

#[test]
fn help_is_grouped_by_outcome() {
    Command::cargo_bin("pruf")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Diagnose your skills (offline):"))
        .stdout(predicate::str::contains(
            "AgentSkillsPro (optional account):",
        ));
}

/// The default experience never touches the network: point every proxy and
/// the API at a local listener and assert nothing connects.
#[test]
fn offline_commands_make_no_network_calls() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());

    let p = Project::new();
    let runs: &[&[&str]] = &[
        &[],
        &["check"],
        &["check", ".", "--format", "json"],
        &[
            "why-not",
            ".claude/skills/code-review",
            "review my PR",
            "--all",
        ],
        &["ci", ".", "--format", "github"],
    ];
    for args in runs {
        p.pruf()
            .args(*args)
            .env("PRUF_API_URL", &url)
            .env("HTTP_PROXY", &url)
            .env("HTTPS_PROXY", &url)
            .env("ALL_PROXY", &url)
            .output()
            .unwrap();
    }

    match listener.accept() {
        Err(e) if e.kind() == ErrorKind::WouldBlock => {}
        Ok((_, addr)) => panic!("offline command connected to the network from {addr}"),
        Err(e) => panic!("{e}"),
    }
}

// ---------------------------------------------------------------------------
// Snapshots of the human-readable output
// ---------------------------------------------------------------------------

fn snapshot_output(p: &Project, args: &[&str]) -> String {
    let out = p.pruf().args(args).output().unwrap();
    format!("exit: {:?}\n{}", out.status.code(), stdout(&out))
}

#[test]
fn snapshot_doctor() {
    let p = Project::new();
    insta::assert_snapshot!(snapshot_output(&p, &[]));
}

#[test]
fn snapshot_check() {
    let p = Project::new();
    insta::assert_snapshot!(snapshot_output(&p, &["check", "."]));
}

#[test]
fn snapshot_why_not() {
    let p = Project::new();
    insta::assert_snapshot!(snapshot_output(
        &p,
        &["why-not", ".claude/skills/code-review", "save my changes"]
    ));
}

#[test]
fn snapshot_ci_github() {
    let p = Project::new();
    insta::assert_snapshot!(snapshot_output(&p, &["ci", ".", "--format", "github"]));
}

#[test]
fn ci_writes_a_markdown_summary() {
    let p = Project::new();
    let summary = p.path().join("summary.md");
    std::fs::write(&summary, "existing\n").unwrap();
    p.pruf()
        .args(["ci", ".claude", "--format", "github", "--summary"])
        .arg(&summary)
        .assert()
        .code(1);
    let md = std::fs::read_to_string(&summary).unwrap();
    assert!(md.starts_with("existing\n"), "summary must be appended");
    insta::assert_snapshot!(md.trim_start_matches("existing\n"));
}

// ---------------------------------------------------------------------------
// Agent / script interface: --json everywhere, JSON errors, help, fixes
// ---------------------------------------------------------------------------

fn stdout_json(out: &std::process::Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout isn't one JSON document ({e}):\n{}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

#[test]
fn check_json_flag_matches_format_json_and_carries_fixes() {
    let p = Project::new();
    let flag = p.pruf().args(["check", ".", "--json"]).output().unwrap();
    let format = p
        .pruf()
        .args(["check", ".", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(flag.status.code(), Some(1));
    assert_eq!(flag.stdout, format.stdout);
    let v = stdout_json(&flag);
    let broken = v
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["path"].as_str().unwrap().contains("no-frontmatter"))
        .unwrap();
    let e005 = &broken["errors"][0];
    assert_eq!(e005["code"], "E005");
    assert!(
        e005["fix"]
            .as_str()
            .unwrap()
            .contains("name: no-frontmatter"),
        "{e005}"
    );
    // A finding without a fix has no `fix` key at all.
    let e002 = &broken["errors"][1];
    assert_eq!(e002["code"], "E002");
    assert!(e002.get("fix").is_none(), "{e002}");
    // --json and --format together is a usage error.
    p.pruf()
        .args(["check", ".", "--json", "--format", "text"])
        .assert()
        .code(2);
}

#[test]
fn lint_also_takes_json() {
    let p = Project::with_only(&["code-review"]);
    let out = p.pruf().args(["lint", ".", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout_json(&out)[0]["valid"], true);
}

#[test]
fn ci_json_reports_every_skill_and_a_summary() {
    let p = Project::new();
    let out = p.pruf().args(["ci", ".", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v = stdout_json(&out);
    assert_eq!(v["passed"], false);
    assert_eq!(v["threshold"], 70);
    let skills = v["skills"].as_array().unwrap();
    assert_eq!(skills.len(), 5);
    assert_eq!(v["summary"]["total"], 5);
    assert_eq!(
        v["summary"]["passed"].as_u64().unwrap() + v["summary"]["failed"].as_u64().unwrap(),
        5
    );
    let broken = skills
        .iter()
        .find(|s| s["path"].as_str().unwrap().contains("no-frontmatter"))
        .unwrap();
    assert_eq!(broken["passed"], false);
    assert_eq!(broken["valid"], false);
    assert_eq!(broken["errors"][0]["code"], "E005");
    assert!(broken["runtime"].is_null());
    assert_eq!(v["problems"], serde_json::json!([]));

    // Same through --format json.
    let out = p
        .pruf()
        .args(["ci", ".", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(stdout_json(&out)["summary"]["total"], 5);
}

#[test]
fn ci_json_with_nothing_found_explains_in_notes() {
    let p = Project::new();
    fs::create_dir(p.path().join("empty")).unwrap();
    let out = p.pruf().args(["ci", "empty", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let v = stdout_json(&out);
    assert_eq!(v["passed"], false);
    assert_eq!(v["skills"], serde_json::json!([]));
    assert!(
        v["notes"][0]
            .as_str()
            .unwrap()
            .contains("No SKILL.md files found")
    );
}

#[test]
fn bench_json_emits_one_error_when_nothing_was_measured() {
    let p = Project::with_only(&["code-review"]);
    fs::write(
        p.path().join("prompts.txt"),
        "first prompt\nsecond prompt\n",
    )
    .unwrap();
    let out = p
        .pruf()
        .env("PRUF_CLAUDE_BIN", p.path().join("missing-agent"))
        .args([
            "bench",
            ".claude/skills/code-review/SKILL.md",
            "--prompts",
            "prompts.txt",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v = stdout_json(&out);
    assert_eq!(v["error"]["kind"], "error");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("nothing was measured")
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("nothing was measured"));
}

#[test]
fn json_errors_are_one_object_on_stdout() {
    let p = Project::new();
    let out = p
        .pruf()
        .args(["check", "does/not/exist", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v = stdout_json(&out);
    assert_eq!(v["error"]["kind"], "not_found");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("does/not/exist")
    );
    // The human-readable line still goes to stderr.
    assert!(String::from_utf8_lossy(&out.stderr).contains("error:"));

    let out = p
        .pruf()
        .args(["why-not", "nowhere", "a prompt", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(stdout_json(&out)["error"]["message"].is_string());
}

#[test]
fn json_usage_errors_are_json_too() {
    let p = Project::new();
    let out = p
        .pruf()
        .args(["check", ".", "--json", "--bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v = stdout_json(&out);
    assert_eq!(v["error"]["kind"], "usage");
    assert!(v["error"]["message"].as_str().unwrap().contains("--bogus"));
    // Without --json, usage errors stay plain text on stderr only.
    let out = p.pruf().args(["check", ".", "--bogus"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn help_tells_agents_how_to_drive_pruf() {
    let p = Project::new();
    let out = p.pruf().arg("--help").output().unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    for needle in [
        "For scripts and agents:",
        "--json",
        "Exit codes   0 ok, 1 problems found",
        "PRUF_API_KEY",
        "codex mcp add pruf -- pruf mcp",
        "claude mcp add pruf -- pruf mcp",
        ".agents/skills",
    ] {
        assert!(help.contains(needle), "--help lacks {needle:?}:\n{help}");
    }

    let out = p.pruf().args(["ci", "--help"]).output().unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    let pinned = format!("uses: agentskillspro/pruf@v{}", env!("CARGO_PKG_VERSION"));
    assert!(
        help.contains(&pinned),
        "ci --help lacks {pinned:?}:\n{help}"
    );
    assert!(help.contains("pruf ci . --format github"));

    for (cmd, needle) in [
        ("check", "pruf check . --json"),
        ("why-not", "pruf why-not .claude/skills/code-review"),
        ("doctor", "pruf doctor --json"),
    ] {
        let out = p.pruf().args([cmd, "--help"]).output().unwrap();
        let help = String::from_utf8_lossy(&out.stdout);
        assert!(help.contains(needle), "{cmd} --help lacks {needle:?}");
    }
}

/// pruf's own skill (skills/pruf) is what agents read first: it must be
/// clean under pruf itself, and mention the commands it tells agents to run.
#[test]
fn bundled_skill_passes_its_own_checks() {
    let skill = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/pruf");
    let p = Project::new();
    let out = p
        .pruf()
        .args(["check", "--json"])
        .arg(&skill)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v = stdout_json(&out);
    assert_eq!(v[0]["name"], "pruf");
    assert_eq!(v[0]["errors"], serde_json::json!([]));
    assert_eq!(v[0]["warnings"], serde_json::json!([]));
    assert_eq!(v[0]["quality_score"], 100);
    let body = fs::read_to_string(skill.join("SKILL.md")).unwrap();
    for needle in [
        "--json",
        ".agents/skills/pruf/SKILL.md",
        ".claude/skills/pruf/SKILL.md",
    ] {
        assert!(body.contains(needle), "skills/pruf/SKILL.md lacks {needle}");
    }
}

#[test]
fn doctor_finds_codex_skills_and_labels_the_agent() {
    let p = Project::with_only(&["code-review"]);
    let codex = p.path().join(".agents/skills/csv-report");
    fs::create_dir_all(&codex).unwrap();
    fs::write(
        codex.join("SKILL.md"),
        "---\nname: csv-report\ndescription: Summarise a CSV file. Use when the user asks to profile a CSV.\n---\n\nCount rows.\n",
    )
    .unwrap();
    let personal = p.home.path().join(".codex/skills/notes");
    fs::create_dir_all(&personal).unwrap();
    fs::write(
        personal.join("SKILL.md"),
        "---\nname: notes\ndescription: Take meeting notes. Use when the user asks for notes.\n---\n\nWrite notes.\n",
    )
    .unwrap();
    let out = p.pruf().args(["doctor", "--json"]).output().unwrap();
    let v = stdout_json(&out);
    let by_name = |n: &str| {
        v["skills"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == n)
            .unwrap_or_else(|| panic!("{n} not found in {v}"))
            .clone()
    };
    assert_eq!(by_name("code-review")["agent"], "claude-code");
    assert_eq!(by_name("csv-report")["agent"], "codex");
    assert_eq!(by_name("csv-report")["source"], "project");
    assert_eq!(by_name("notes")["agent"], "codex");
    assert_eq!(by_name("notes")["source"], "personal");
}

/// `pruf init` installs the skill for both agents; the two copies are loaded
/// by different agents, so doctor must not report them as competing.
#[test]
fn init_installs_for_both_agents_without_a_conflict() {
    let p = Project::with_only(&[]);
    let out = p.pruf().args(["init", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let v = stdout_json(&out);
    let statuses: Vec<_> = v["installed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["agent"].clone(), i["status"].clone()))
        .collect();
    assert_eq!(
        statuses,
        vec![
            (
                serde_json::json!("claude-code"),
                serde_json::json!("written")
            ),
            (serde_json::json!("codex"), serde_json::json!("written"))
        ]
    );
    for dir in [".claude/skills/pruf", ".agents/skills/pruf"] {
        assert!(p.path().join(dir).join("SKILL.md").is_file(), "{dir}");
    }

    let doctor = stdout_json(&p.pruf().args(["doctor", "--json"]).output().unwrap());
    assert_eq!(doctor["conflicts"], serde_json::json!([]), "{doctor}");
    assert_eq!(doctor["skills"].as_array().unwrap().len(), 2);

    // A second run changes nothing.
    let again = stdout_json(&p.pruf().args(["init", "--json"]).output().unwrap());
    assert!(
        again["installed"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["status"] == "unchanged")
    );
}
