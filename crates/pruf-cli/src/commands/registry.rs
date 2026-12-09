//! Installing skills from AgentSkillsPro: download, verify, unpack, record.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::api::Client;
use crate::auth;

/// Where installed skills go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// `~/.claude/skills`: available in every project.
    Personal,
    /// `./.claude/skills`: this project only.
    Project,
}

impl Scope {
    pub fn dir(self) -> Result<PathBuf> {
        Ok(match self {
            Scope::Personal => crate::discover::home_dir()
                .context("couldn't find your home directory")?
                .join(".claude/skills"),
            Scope::Project => std::env::current_dir()?.join(".claude/skills"),
        })
    }
}

/// One installed skill, recorded in `$PRUF_HOME/installed.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Installed {
    pub slug: String,
    pub version: String,
    pub path: PathBuf,
    #[serde(default)]
    pub sha256: Option<String>,
    pub installed_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    #[serde(default)]
    skills: Vec<Installed>,
}

fn record_path() -> Result<PathBuf> {
    Ok(auth::pruf_home()?.join("installed.json"))
}

pub fn installed() -> Result<Vec<Installed>> {
    let path = record_path()?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(serde_json::from_str::<Record>(&s)
            .with_context(|| format!("{} is corrupt", path.display()))?
            .skills),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e).with_context(|| format!("couldn't read {}", path.display())),
    }
}

fn save(skills: Vec<Installed>) -> Result<()> {
    let path = record_path()?;
    std::fs::create_dir_all(path.parent().expect("has parent"))?;
    std::fs::write(&path, serde_json::to_string_pretty(&Record { skills })?)
        .with_context(|| format!("couldn't write {}", path.display()))
}

/// Download, verify and unpack `slug` into `scope`, replacing any existing copy.
pub async fn install(client: &Client, slug: &str, scope: Scope) -> Result<Installed> {
    let dl = client.download(slug).await?;
    let bytes = client.fetch_bundle(&dl.bundle_url).await?;

    let actual = sha256_hex(&bytes);
    match &dl.sha256 {
        Some(expected) if !expected.eq_ignore_ascii_case(&actual) => {
            bail!("checksum mismatch for {slug}: the download is corrupt or was tampered with")
        }
        Some(_) => {}
        None => anstream::eprintln!(
            "\x1b[33mnote:\x1b[0m {slug} has no published checksum; installed unverified"
        ),
    }

    let target = scope.dir()?.join(slug_dir(slug)?);
    let parent = target.parent().expect("has parent");
    std::fs::create_dir_all(parent)
        .with_context(|| format!("couldn't create {}", parent.display()))?;

    // Unpack beside the target, then swap, so a failed install never leaves a
    // half-written skill where Claude would load it.
    let staging = tempfile::Builder::new()
        .prefix(".pruf-install-")
        .tempdir_in(parent)?;
    unpack(&bytes, staging.path())?;
    anyhow::ensure!(
        staging.path().join("SKILL.md").is_file(),
        "the bundle for {slug} has no SKILL.md at its root"
    );
    if target.exists() {
        std::fs::remove_dir_all(&target)
            .with_context(|| format!("couldn't replace {}", target.display()))?;
    }
    std::fs::rename(staging.keep(), &target)
        .with_context(|| format!("couldn't move the skill into {}", target.display()))?;

    let entry = Installed {
        slug: slug.to_string(),
        version: dl.version.unwrap_or_else(|| "unknown".into()),
        path: target,
        sha256: Some(actual),
        installed_at: now(),
    };
    let mut all: Vec<Installed> = installed()?
        .into_iter()
        .filter(|i| !(i.slug == entry.slug && i.path == entry.path))
        .collect();
    all.push(entry.clone());
    save(all)?;
    Ok(entry)
}

/// A slug is used as a directory name: refuse anything that isn't a plain name.
fn slug_dir(slug: &str) -> Result<&str> {
    let ok = !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && slug != "."
        && slug != "..";
    anyhow::ensure!(ok, "`{slug}` isn't a valid skill name");
    Ok(slug)
}

/// Unpack a tar.zst bundle, refusing absolute paths, `..` and links.
pub fn unpack(bundle: &[u8], into: &Path) -> Result<()> {
    let raw = zstd::stream::decode_all(bundle).context("the bundle isn't valid tar.zst")?;
    let mut archive = tar::Archive::new(std::io::Cursor::new(raw));
    archive.set_overwrite(false);
    for entry in archive.entries().context("couldn't read the bundle")? {
        let mut entry = entry.context("couldn't read a bundle entry")?;
        let path = entry
            .path()
            .context("bundle entry has no path")?
            .into_owned();
        let kind = entry.header().entry_type();
        if path.is_absolute()
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            bail!("bundle contains an unsafe path: {}", path.display());
        }
        if kind.is_symlink() || kind.is_hard_link() {
            bail!("bundle contains a link: {}", path.display());
        }
        entry
            .unpack_in(into)
            .with_context(|| format!("couldn't unpack {}", path.display()))?;
    }
    Ok(())
}

/// Build a tar.zst bundle of a skill directory with SKILL.md at its root.
pub fn pack(dir: &Path) -> Result<Vec<u8>> {
    const SKIP: &[&str] = &[".git", "node_modules", "target", ".DS_Store"];
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        builder.follow_symlinks(false);
        let walker = ignore::WalkBuilder::new(dir)
            .hidden(false)
            .git_ignore(true)
            .require_git(false)
            .filter_entry(|e| !SKIP.contains(&e.file_name().to_string_lossy().as_ref()))
            .build();
        let mut files: Vec<PathBuf> = walker
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
            .map(|e| e.into_path())
            .collect();
        files.sort();
        for file in files {
            let rel = file.strip_prefix(dir).expect("walked from dir");
            builder
                .append_path_with_name(&file, rel)
                .with_context(|| format!("couldn't add {}", file.display()))?;
        }
        builder.finish()?;
    }
    zstd::stream::encode_all(&tar_bytes[..], 19).context("couldn't compress the bundle")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    secs.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_unpack_round_trip() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("SKILL.md"), "---\nname: x\n---\n").unwrap();
        std::fs::create_dir(src.path().join("scripts")).unwrap();
        std::fs::write(src.path().join("scripts/run.py"), "print(1)").unwrap();
        std::fs::create_dir(src.path().join(".git")).unwrap();
        std::fs::write(src.path().join(".git/HEAD"), "x").unwrap();

        let bundle = pack(src.path()).unwrap();
        let dst = tempfile::tempdir().unwrap();
        unpack(&bundle, dst.path()).unwrap();
        assert!(dst.path().join("SKILL.md").is_file());
        assert!(dst.path().join("scripts/run.py").is_file());
        assert!(!dst.path().join(".git").exists());
    }

    #[test]
    fn unpack_rejects_traversal() {
        let mut tar_bytes = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_bytes);
            let mut h = tar::Header::new_gnu();
            h.set_size(1);
            h.set_mode(0o644);
            // Write the name bytes directly: `set_path` refuses `..` itself.
            h.as_gnu_mut().unwrap().name[..9].copy_from_slice(b"../evil.x");
            h.set_cksum();
            b.append(&h, &b"x"[..]).unwrap();
            b.finish().unwrap();
        }
        let bundle = zstd::stream::encode_all(&tar_bytes[..], 3).unwrap();
        let dst = tempfile::tempdir().unwrap();
        assert!(unpack(&bundle, dst.path()).is_err());
    }

    #[test]
    fn slug_must_be_a_plain_name() {
        assert!(slug_dir("code-review").is_ok());
        assert!(slug_dir("../x").is_err());
        assert!(slug_dir("a/b").is_err());
        assert!(slug_dir("..").is_err());
    }
}
