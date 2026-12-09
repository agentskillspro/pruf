//! Installing skills from AgentSkillsPro: download, verify, unpack, record.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::api::Client;
use crate::auth;

/// Largest bundle, compressed: the marketplace's own upload limit.
pub const MAX_BUNDLE_BYTES: usize = 10 * 1024 * 1024;
/// Largest bundle once unpacked. A checksum proves the bytes are the ones
/// published, not that they're benign: a compression bomb verifies fine.
const MAX_UNPACKED_BYTES: u64 = 50 * 1024 * 1024;
/// Most files and folders in one bundle.
const MAX_ENTRIES: usize = 2_000;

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
    /// Digest of the installed files, to notice local edits before replacing
    /// them. Missing in records written before 0.1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree_sha256: Option<String>,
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

/// Replace the record in one rename, so a crash never leaves it half written.
fn save(skills: Vec<Installed>) -> Result<()> {
    let path = record_path()?;
    let dir = path.parent().context("the install record has no folder")?;
    std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    std::io::Write::write_all(
        &mut tmp,
        serde_json::to_string_pretty(&Record { skills })?.as_bytes(),
    )?;
    tmp.persist(&path)
        .with_context(|| format!("couldn't write {}", path.display()))?;
    Ok(())
}

/// Run `f` holding the install lock, so concurrent installs can't interleave
/// their directory swaps or lose each other's record entries.
fn locked<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    let home = auth::pruf_home()?;
    std::fs::create_dir_all(&home)
        .with_context(|| format!("couldn't create {}", home.display()))?;
    let path = home.join("installed.lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("couldn't open {}", path.display()))?;
    let mut lock = fd_lock::RwLock::new(file);
    let _guard = lock
        .write()
        .with_context(|| format!("couldn't lock {}", path.display()))?;
    f()
}

/// Download, verify and unpack `slug` into `scope`.
pub async fn install(client: &Client, slug: &str, scope: Scope, force: bool) -> Result<Installed> {
    let target = scope.dir()?.join(slug_dir(slug)?);
    install_into(client, slug, &target, force).await
}

/// Download, verify and unpack `slug` into exactly `target` (the skill's own
/// folder). An existing folder is replaced only if pruf installed it and it
/// hasn't been edited since, or with `force`.
pub async fn install_into(
    client: &Client,
    slug: &str,
    target: &Path,
    force: bool,
) -> Result<Installed> {
    slug_dir(slug)?;
    let dl = client.download(slug).await?;
    let bytes = client
        .fetch_bundle(&dl.bundle_url, MAX_BUNDLE_BYTES)
        .await?;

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

    let parent = target
        .parent()
        .with_context(|| format!("{} has no parent folder", target.display()))?;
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
    let tree = tree_sha256(staging.path())?;

    let entry = Installed {
        slug: slug.to_string(),
        version: dl.version.unwrap_or_else(|| "unknown".into()),
        path: target.to_path_buf(),
        sha256: Some(actual),
        installed_at: now(),
        tree_sha256: Some(tree),
    };

    locked(|| {
        let mut all = installed()?;
        let ours = all.iter().find(|i| i.path == target);
        if target.exists() && !force {
            match ours {
                None => bail!(
                    "{} already exists and wasn't installed by pruf; move it aside or pass --force to replace it",
                    target.display()
                ),
                Some(Installed {
                    tree_sha256: Some(recorded),
                    ..
                }) if *recorded != tree_sha256(target)? => bail!(
                    "{} has local changes since pruf installed it; pass --force to overwrite them",
                    target.display()
                ),
                Some(_) => {}
            }
        }

        let backup = swap_in(staging.path(), target)?;
        all.retain(|i| !(i.slug == entry.slug && i.path == entry.path));
        all.push(entry.clone());
        if let Err(e) = save(all) {
            restore(target, backup.as_deref());
            return Err(e);
        }
        if let Some(old) = backup {
            let _ = std::fs::remove_dir_all(old);
        }
        Ok(())
    })?;
    // The staging folder was renamed into place; nothing left to clean up.
    let _ = staging.keep();
    Ok(entry)
}

/// Move `staging` to `target`, keeping any previous `target` as a backup
/// beside it (returned) until the caller commits. Rolls back on failure.
fn swap_in(staging: &Path, target: &Path) -> Result<Option<PathBuf>> {
    let backup = if target.exists() || target.is_symlink() {
        let name = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let backup = target.with_file_name(format!(".pruf-old-{name}-{}", std::process::id()));
        std::fs::rename(target, &backup)
            .with_context(|| format!("couldn't move {} aside", target.display()))?;
        Some(backup)
    } else {
        None
    };
    if let Err(e) = std::fs::rename(staging, target) {
        if let Some(b) = &backup {
            let _ = std::fs::rename(b, target);
        }
        return Err(e)
            .with_context(|| format!("couldn't move the skill into {}", target.display()));
    }
    Ok(backup)
}

/// Undo [`swap_in`]: drop the new copy and put the backup back.
fn restore(target: &Path, backup: Option<&Path>) {
    let _ = std::fs::remove_dir_all(target);
    if let Some(b) = backup {
        let _ = std::fs::rename(b, target);
    }
}

/// A slug is used as a directory name: refuse anything that isn't a plain name.
pub fn slug_dir(slug: &str) -> Result<&str> {
    let ok = !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && slug != "."
        && slug != "..";
    anyhow::ensure!(ok, "`{slug}` isn't a valid skill name");
    Ok(slug)
}

/// Fails the read once more than `left` bytes have come through.
struct Bounded<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.left = self.left.checked_sub(n as u64).ok_or_else(|| {
            std::io::Error::other(format!(
                "the bundle unpacks to more than {} MB",
                MAX_UNPACKED_BYTES / (1024 * 1024)
            ))
        })?;
        Ok(n)
    }
}

/// Unpack a tar.zst bundle: regular files and folders only, no absolute
/// paths or `..`, and bounded in size and entry count.
pub fn unpack(bundle: &[u8], into: &Path) -> Result<()> {
    let decoder =
        zstd::stream::read::Decoder::new(bundle).context("the bundle isn't valid tar.zst")?;
    let mut archive = tar::Archive::new(Bounded {
        inner: decoder,
        // Tar headers and padding count too; leave room for them.
        left: MAX_UNPACKED_BYTES + 1024 * (MAX_ENTRIES as u64 + 2),
    });
    archive.set_overwrite(false);
    archive.set_preserve_permissions(false);
    let mut count = 0usize;
    let mut total = 0u64;
    for entry in archive.entries().context("couldn't read the bundle")? {
        let mut entry = entry.context("couldn't read a bundle entry")?;
        count += 1;
        anyhow::ensure!(
            count <= MAX_ENTRIES,
            "the bundle has more than {MAX_ENTRIES} files"
        );
        let path = entry
            .path()
            .context("bundle entry has no path")?
            .into_owned();
        if path.is_absolute()
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            bail!("bundle contains an unsafe path: {}", path.display());
        }
        let kind = entry.header().entry_type();
        if kind.is_symlink() || kind.is_hard_link() {
            bail!("bundle contains a link: {}", path.display());
        }
        if !(kind.is_file() || kind.is_dir()) {
            bail!(
                "bundle contains {}, which isn't a regular file or folder",
                path.display()
            );
        }
        total = total.saturating_add(entry.header().size().unwrap_or(u64::MAX));
        anyhow::ensure!(
            total <= MAX_UNPACKED_BYTES,
            "the bundle unpacks to more than {} MB",
            MAX_UNPACKED_BYTES / (1024 * 1024)
        );
        entry
            .unpack_in(into)
            .with_context(|| format!("couldn't unpack {}", path.display()))?;
    }
    Ok(())
}

/// Digest of every file under `dir` (paths and contents), to tell whether an
/// installed skill was edited.
pub fn tree_sha256(dir: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    fn walk(root: &Path, dir: &Path, h: &mut Sha256) -> Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .with_context(|| format!("couldn't read {}", dir.display()))?
            .collect::<std::io::Result<_>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let path = e.path();
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let rel = rel.to_string_lossy().replace('\\', "/");
            let ft = e.file_type()?;
            if ft.is_dir() {
                h.update(format!("d {rel}\0"));
                walk(root, &path, h)?;
            } else if ft.is_file() {
                let data = std::fs::read(&path)
                    .with_context(|| format!("couldn't read {}", path.display()))?;
                h.update(format!("f {rel} {}\0", data.len()));
                h.update(&data);
            } else {
                h.update(format!("l {rel}\0"));
            }
        }
        Ok(())
    }
    let mut h = Sha256::new();
    walk(dir, dir, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// One file that `pruf publish` would upload.
#[derive(Debug, Clone, Serialize)]
pub struct PackagedFile {
    /// Path inside the bundle, `/`-separated.
    pub path: String,
    pub bytes: u64,
    /// Looks like a credential or private key.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sensitive: bool,
    #[serde(skip)]
    source: PathBuf,
}

/// What a bundle of `dir` would contain: everything not gitignored (even
/// outside a git repo), minus VCS and build folders. Sorted.
pub fn package_files(dir: &Path) -> Result<Vec<PackagedFile>> {
    const SKIP: &[&str] = &[".git", "node_modules", "target", ".DS_Store"];
    let walker = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .filter_entry(|e| !SKIP.contains(&e.file_name().to_string_lossy().as_ref()))
        .build();
    let mut files = Vec::new();
    for entry in walker {
        let entry = entry.with_context(|| format!("couldn't read {}", dir.display()))?;
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let source = entry.into_path();
        let rel = source
            .strip_prefix(dir)
            .context("walked outside the skill folder")?
            .to_path_buf();
        let bytes = std::fs::metadata(&source)
            .with_context(|| format!("couldn't read {}", source.display()))?
            .len();
        files.push(PackagedFile {
            path: rel.to_string_lossy().replace('\\', "/"),
            bytes,
            sensitive: is_sensitive(&rel),
            source,
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Files that are almost always secrets: env files, private keys, cloud and
/// package-manager credentials.
pub fn is_sensitive(rel: &Path) -> bool {
    const DIRS: &[&str] = &[".ssh", ".aws", ".gnupg", ".azure", ".kube", ".docker"];
    const NAMES: &[&str] = &[
        ".npmrc",
        ".pypirc",
        ".netrc",
        "_netrc",
        ".git-credentials",
        ".htpasswd",
        ".dockercfg",
        ".pgpass",
        "credentials",
        "kubeconfig",
        "terraform.tfstate",
    ];
    const EXTS: &[&str] = &[
        "pem", "key", "p12", "pfx", "jks", "keystore", "ppk", "tfvars",
    ];
    let in_secret_dir = rel.components().any(|c| {
        DIRS.iter()
            .any(|d| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(d))
    });
    let name = rel
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let env_file = (name == ".env" || name.starts_with(".env.") || name.ends_with(".env"))
        && !["example", "sample", "template", "dist"]
            .iter()
            .any(|s| name.ends_with(&format!(".{s}")));
    let ssh_key = ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"]
        .iter()
        .any(|k| name.starts_with(k))
        && !name.ends_with(".pub");
    let cred_json = ext == "json"
        && (name.starts_with("credentials")
            || name.starts_with("client_secret")
            || name.contains("service-account")
            || name.contains("service_account"));
    in_secret_dir
        || env_file
        || ssh_key
        || cred_json
        || NAMES.contains(&name.as_str())
        || name.starts_with("secrets.")
        || EXTS.contains(&ext)
}

/// Build a tar.zst bundle of `files` (from [`package_files`]), SKILL.md at its root.
pub fn pack(files: &[PackagedFile]) -> Result<Vec<u8>> {
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        builder.follow_symlinks(false);
        for f in files {
            builder
                .append_path_with_name(&f.source, &f.path)
                .with_context(|| format!("couldn't add {}", f.source.display()))?;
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

    fn tar_zst(entries: &[(&str, tar::EntryType, &[u8])]) -> Vec<u8> {
        let mut tar_bytes = Vec::new();
        {
            let mut b = tar::Builder::new(&mut tar_bytes);
            for (name, kind, data) in entries {
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(*kind);
                h.set_size(data.len() as u64);
                h.set_mode(0o644);
                h.set_cksum();
                b.append_data(&mut h, name, *data).unwrap();
            }
            b.finish().unwrap();
        }
        zstd::stream::encode_all(&tar_bytes[..], 3).unwrap()
    }

    #[test]
    fn pack_unpack_round_trip() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("SKILL.md"), "---\nname: x\n---\n").unwrap();
        std::fs::create_dir(src.path().join("scripts")).unwrap();
        std::fs::write(src.path().join("scripts/run.py"), "print(1)").unwrap();
        std::fs::create_dir(src.path().join(".git")).unwrap();
        std::fs::write(src.path().join(".git/HEAD"), "x").unwrap();

        let files = package_files(src.path()).unwrap();
        let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["SKILL.md", "scripts/run.py"]);
        let bundle = pack(&files).unwrap();
        let dst = tempfile::tempdir().unwrap();
        unpack(&bundle, dst.path()).unwrap();
        assert!(dst.path().join("SKILL.md").is_file());
        assert!(dst.path().join("scripts/run.py").is_file());
        assert!(!dst.path().join(".git").exists());
        assert_eq!(
            tree_sha256(src.path().join("scripts").as_path()).unwrap(),
            tree_sha256(dst.path().join("scripts").as_path()).unwrap()
        );
    }

    #[test]
    fn package_honours_gitignore_outside_a_repo() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("SKILL.md"), "x").unwrap();
        std::fs::write(src.path().join(".gitignore"), "local.txt\n").unwrap();
        std::fs::write(src.path().join("local.txt"), "x").unwrap();
        let files = package_files(src.path()).unwrap();
        assert!(files.iter().all(|f| f.path != "local.txt"));
    }

    #[test]
    fn sensitive_files() {
        for p in [
            ".env",
            ".env.local",
            "prod.env",
            "config/.npmrc",
            "id_rsa",
            "keys/id_ed25519",
            "server.pem",
            "tls.KEY",
            "credentials.json",
            "gcp-service-account.json",
            "client_secret_123.json",
            ".aws/config",
            ".ssh/known_hosts",
            "secrets.yaml",
            ".netrc",
        ] {
            assert!(is_sensitive(Path::new(p)), "{p} should be flagged");
        }
        for p in [
            "SKILL.md",
            ".env.example",
            "id_rsa.pub",
            "scripts/keygen.py",
            "references/credentials.md",
            "environment.md",
        ] {
            assert!(!is_sensitive(Path::new(p)), "{p} shouldn't be flagged");
        }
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
    fn unpack_rejects_special_files() {
        for kind in [
            tar::EntryType::Fifo,
            tar::EntryType::Char,
            tar::EntryType::Block,
        ] {
            let dst = tempfile::tempdir().unwrap();
            let bundle = tar_zst(&[
                ("SKILL.md", tar::EntryType::Regular, b"x"),
                ("dev", kind, b""),
            ]);
            let err = unpack(&bundle, dst.path()).unwrap_err();
            assert!(
                format!("{err:#}").contains("isn't a regular file"),
                "{err:#}"
            );
        }
    }

    #[test]
    fn unpack_refuses_a_compression_bomb() {
        // 60 MB of zeros compresses to a few KB and passes any checksum.
        let zeros = vec![0u8; 60 * 1024 * 1024];
        let bundle = tar_zst(&[("SKILL.md", tar::EntryType::Regular, &zeros)]);
        assert!(bundle.len() < MAX_BUNDLE_BYTES);
        let dst = tempfile::tempdir().unwrap();
        let err = unpack(&bundle, dst.path()).unwrap_err();
        assert!(format!("{err:#}").contains("more than 50 MB"), "{err:#}");
    }

    #[test]
    fn unpack_caps_the_entry_count() {
        let names: Vec<String> = (0..=MAX_ENTRIES).map(|i| format!("f{i}")).collect();
        let entries: Vec<_> = names
            .iter()
            .map(|n| (n.as_str(), tar::EntryType::Regular, &b""[..]))
            .collect();
        let bundle = tar_zst(&entries);
        let dst = tempfile::tempdir().unwrap();
        let err = unpack(&bundle, dst.path()).unwrap_err();
        assert!(format!("{err:#}").contains("more than"), "{err:#}");
    }

    #[test]
    fn slug_must_be_a_plain_name() {
        assert!(slug_dir("code-review").is_ok());
        assert!(slug_dir("../x").is_err());
        assert!(slug_dir("a/b").is_err());
        assert!(slug_dir("..").is_err());
    }
}
