//! GitLab Code Quality reports. Only findings belong on stdout.
use super::{check::FileReport, discover, with_fix};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub(super) fn root(scan: &Path) -> anyhow::Result<PathBuf> {
    let cwd = std::env::current_dir()?;
    let absolute = std::path::absolute(scan)?;
    let dir = if scan.is_file() {
        absolute.parent().unwrap_or(&cwd)
    } else {
        &absolute
    };
    // Keep nested scans relative to the checkout. For standalone fixture
    // trees outside the working directory, use the scanned directory.
    let fallback = if dir.starts_with(&cwd) { &cwd } else { dir };
    Ok(dir
        .ancestors()
        .find(|p| p.join(".git").exists())
        .unwrap_or(fallback)
        .to_owned())
}

fn relative(path: &Path, root: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let mut relative = PathBuf::new();
    for component in absolute.strip_prefix(root).unwrap_or(path).components() {
        match component {
            std::path::Component::ParentDir => {
                relative.pop();
            }
            std::path::Component::Normal(name) => relative.push(name),
            _ => {}
        }
    }
    discover::slash(&relative)
}

fn finding(
    path: &str,
    code: &str,
    severity: &str,
    message: &str,
    fix: Option<&str>,
    line: Option<usize>,
) -> Value {
    // Neither line moves nor updated fix suggestions should reopen a finding.
    let fingerprint = Sha256::digest(format!("{path}\0{code}\0{message}"));
    json!({
        "check_name": format!("pruf/{code}"),
        "description": with_fix(message, fix),
        "fingerprint": format!("{fingerprint:x}"),
        "severity": severity,
        "location": {"path": path, "lines": {"begin": line.unwrap_or(1).max(1)}},
    })
}

fn quality(path: &str, score: u8, threshold: u8) -> Value {
    finding(
        path,
        "quality",
        "critical",
        &format!("quality {score} < {threshold}"),
        None,
        None,
    )
}

pub(super) fn local(reports: &[FileReport], threshold: u8, root: &Path) -> Vec<Value> {
    let mut entries = Vec::new();
    for report in reports {
        let path = relative(&report.path, root);
        let Some(lint) = &report.lint else {
            let message = report.parse_error.as_deref().unwrap_or("unknown error");
            entries.push(finding(&path, "parse", "blocker", message, None, None));
            continue;
        };
        for e in &lint.errors {
            entries.push(finding(
                &path,
                &e.code,
                "major",
                &e.message,
                e.fix.as_deref(),
                e.line,
            ));
        }
        for w in &lint.warnings {
            entries.push(finding(
                &path,
                &w.code,
                "minor",
                &w.message,
                w.fix.as_deref(),
                w.line,
            ));
        }
        if lint.quality_score < threshold {
            entries.push(quality(&path, lint.quality_score, threshold));
        }
    }
    entries
}

pub(super) fn cloud(
    results: &[crate::api::CiFileResult],
    threshold: u8,
    root: &Path,
) -> Vec<Value> {
    let mut entries = Vec::new();
    for result in results {
        let path = relative(Path::new(&result.path), root);
        if let Some(message) = &result.parse_error {
            entries.push(finding(&path, "parse", "blocker", message, None, None));
            continue;
        }
        // The cloud API's findings have no source locations.
        for (items, severity) in [(&result.errors, "major"), (&result.warnings, "minor")] {
            for item in items {
                entries.push(finding(
                    &path,
                    &item.code,
                    severity,
                    &item.message,
                    item.fix.as_deref(),
                    None,
                ));
            }
        }
        if result.quality_score < threshold {
            entries.push(quality(&path, result.quality_score, threshold));
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use pruf_core::{
        LintResult,
        lint::{LintError, LintWarning},
    };

    #[test]
    fn gitlab_lint_levels_locations_and_fingerprints() {
        let root = std::env::current_dir().unwrap();
        let mut report = FileReport {
            path: root.join("skills/example/SKILL.md"),
            name: None,
            parse_error: None,
            lint: Some(LintResult {
                valid: false,
                token_count: 5,
                quality_score: 54,
                errors: vec![LintError {
                    code: "E002".into(),
                    message: "Missing description".into(),
                    line: Some(7),
                    fix: Some("Add one".into()),
                }],
                warnings: vec![LintWarning {
                    code: "W005".into(),
                    message: "Long line".into(),
                    line: Some(7),
                    fix: None,
                }],
            }),
        };
        let entries = local(std::slice::from_ref(&report), 70, &root);
        let bytes = serde_json::to_vec(&entries).unwrap();
        let parsed: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(parsed.len(), 3);
        for (item, (level, line)) in
            parsed
                .iter()
                .zip([("major", 7), ("minor", 7), ("critical", 1)])
        {
            assert_eq!(item["location"]["path"], "skills/example/SKILL.md");
            assert_eq!(item["location"]["lines"]["begin"], line);
            assert_eq!(item["severity"], level);
        }
        assert_eq!(
            parsed[0]["description"],
            "Missing description\nFix: Add one"
        );
        assert_eq!(parsed[0]["check_name"], "pruf/E002");
        assert_eq!(parsed[2]["description"], "quality 54 < 70");
        assert_ne!(parsed[0]["fingerprint"], parsed[1]["fingerprint"]);
        report.lint.as_mut().unwrap().errors[0].line = Some(12);
        let moved = local(&[report], 70, &root);
        assert_eq!(parsed[0]["fingerprint"], moved[0]["fingerprint"]);
    }

    #[test]
    fn gitlab_parse_errors_are_not_also_quality_failures() {
        let root = std::env::current_dir().unwrap();
        let report = FileReport {
            path: "./skills/broken/SKILL.md".into(),
            name: None,
            parse_error: Some("bad YAML".into()),
            lint: None,
        };
        let entries = local(&[report], 70, &root);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["severity"], "blocker");
        assert_eq!(entries[0]["location"]["lines"]["begin"], 1);
        assert_eq!(entries[0]["location"]["path"], "skills/broken/SKILL.md");
    }

    #[test]
    fn gitlab_clean_cloud_report_is_empty_at_threshold() {
        let result = serde_json::from_value(json!({
            "path": "skills/example/SKILL.md", "passed": true, "quality_score": 70
        }))
        .unwrap();
        assert!(cloud(&[result], 70, &root(Path::new(".")).unwrap()).is_empty());
    }
}
