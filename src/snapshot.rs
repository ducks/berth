//! Cold snapshots and self-contained, trusted scenario inputs.
//! Paths in serialized metadata are never used as copy instructions.
use crate::{
    config::Manifest,
    freenet, state,
    testkit::{Report, Scenario},
};
use anyhow::{Context, Result, ensure};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;

const INDEX: &str = "snapshot.json";
const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Info {
    pub schema_version: u8,
    pub berth: String,
    pub versions: Vec<String>,
    pub created_unix: u64,
    pub project: String,
    pub nodes: u8,
    pub has_state: bool,
    pub scenario_passed: Option<bool>,
    pub files: usize,
    pub bytes: u64,
    pub digest: String,
}

fn directory(path: &Path) -> Result<()> {
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "expected directory without links: {}",
        path.display()
    );
    state::private_dir(path)
}

fn input(path: &Path) -> Result<File> {
    state::regular(path)?;
    Ok(OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(path)?)
}
fn copy_file(src: &Path, dst: &Path) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dst)?;
    io::copy(&mut input(src)?, &mut file)?;
    file.sync_all()?;
    Ok(())
}

// Iterate real directory entries only. Reject links, aliases, special files,
// foreign ownership and unbounded recursion before traversing children.
fn walk(
    src: &Path,
    dest: Option<&Path>,
    depth: u8,
    visit: &mut impl FnMut(&Path) -> Result<()>,
) -> Result<()> {
    ensure!(depth < 48, "snapshot tree too deep");
    directory(src)?;
    if let Some(dst) = dest {
        state::private_dir(dst)?;
    }
    for item in fs::read_dir(src)? {
        let item = item?;
        let path = item.path();
        let target = dest.map(|d| d.join(item.file_name()));
        if item.file_type()?.is_dir() {
            walk(&path, target.as_deref(), depth + 1, visit)?;
        } else {
            state::regular(&path)?;
            if let Some(dst) = target {
                copy_file(&path, &dst)?;
            }
        }
        visit(&path)?;
    }
    if let Some(dst) = dest {
        File::open(dst)?.sync_all()?;
    }
    Ok(())
}

fn inventory(root: &Path, info: &mut Info) -> Result<()> {
    let mut entries = BTreeMap::new();
    let mut bytes = 0u64;
    let mut files = 0;
    walk(root, None, 0, &mut |path| {
        let rel = path
            .strip_prefix(root)?
            .to_str()
            .context("non UTF-8 snapshot path")?;
        if rel == INDEX {
            return Ok(());
        }
        ensure!(entries.len() < 100_000, "too many snapshot entries");
        let hash = if path.is_dir() {
            String::from("dir")
        } else {
            let mut h = blake3::Hasher::new();
            bytes = bytes
                .checked_add(io::copy(&mut input(path)?, &mut h)?)
                .context("snapshot too large")?;
            files += 1;
            h.finalize().to_string()
        };
        entries.insert(rel.to_string(), hash);
        Ok(())
    })?;
    info.files = files;
    info.bytes = bytes;
    info.digest.clear();
    let mut digest = blake3::Hasher::new();
    serde_json::to_writer(&mut digest, &(&info, entries))?;
    info.digest = digest.finalize().to_string();
    Ok(())
}

fn volumes(src: &Path, dest: &Path, count: u8) -> Result<()> {
    directory(src)?;
    state::private_dir(dest)?;
    for i in 1..=count {
        let name = format!("node-{i}");
        let node = src.join(&name);
        let target = dest.join(name);
        directory(&node)?;
        state::private_dir(&target)?;
        // Never import generated config, logs, executable caches or sockets.
        for part in ["data", "client", "apps"] {
            let from = node.join(part);
            if part == "apps" && i != 1 {
                continue;
            }
            if part != "data" && !from.try_exists()? && !from.is_symlink() {
                continue;
            }
            if part == "data" {
                directory(&from)?;
                let data = target.join("data");
                state::private_dir(&data)?;
                for item in fs::read_dir(&from)? {
                    let item = item?;
                    let dst = data.join(item.file_name());
                    match item.file_name().to_str() {
                        Some(
                            "wasmtime-cache" | "compile-accepted" | "_EVENT_LOG"
                            | "_EVENT_LOG_LOCAL",
                        ) => continue,
                        _ if item.file_type()?.is_dir() => {
                            walk(&item.path(), Some(&dst), 0, &mut |_| Ok(()))?
                        }
                        _ => copy_file(&item.path(), &dst)?,
                    }
                }
                File::open(data)?.sync_all()?;
            } else {
                walk(&from, Some(&target.join(part)), 0, &mut |_| Ok(()))?;
            }
        }
        File::open(&target)?.sync_all()?;
    }
    File::open(dest)?.sync_all()?;
    identities(dest, count)
}

fn identities(nodes: &Path, count: u8) -> Result<()> {
    for n in 1..=count {
        let dir = nodes.join(format!("node-{n}/data"));
        let key = dir.join("secrets/transport_keypair");
        ensure!(
            input(&key)
                .with_context(|| format!("missing identity for node-{n}"))?
                .metadata()?
                .len()
                == 64,
            "invalid node-{n} identity"
        );
        ensure!(
            input(&dir.join("db/db"))?.metadata()?.len() > 0,
            "empty database on node-{n}"
        );
    }
    Ok(())
}

pub struct Capture {
    staging: TempDir,
    destination: PathBuf,
    manifest: Manifest,
}

impl Capture {
    fn new(dst: &Path, m: &Manifest) -> Result<Self> {
        let parent = dst
            .parent()
            .context("expected a new directory")?
            .canonicalize()?;
        let destination = parent.join(dst.file_name().context("invalid snapshot destination")?);
        ensure!(
            !destination.try_exists()? && !destination.is_symlink(),
            "snapshot destination already exists"
        );
        ensure!(
            !destination
                .components()
                .any(|c| c.as_os_str() == state::ROOT || c.as_os_str() == ".git"),
            "choose a destination outside .berth and .git"
        );
        let staging = tempfile::Builder::new()
            .prefix(".berth-capture-")
            .tempdir_in(parent)?;
        fs::set_permissions(staging.path(), fs::Permissions::from_mode(0o700))?;
        // Protect a capture placed beneath an ordinary Git checkout.
        fs::write(staging.path().join(".gitignore"), "*\n")?;
        fs::write(staging.path().join("network.toml"), toml::to_string(m)?)?;
        Ok(Self {
            staging,
            destination,
            manifest: m.clone(),
        })
    }
    pub fn prepare(dst: &Path, m: &Manifest, plan: &Scenario) -> Result<(Self, Scenario)> {
        let capture = Self::new(dst, m)?;
        let plan = plan.stage(capture.staging.path())?;
        Ok((capture, plan))
    }

    pub fn finish(self, report: Option<&Report>) -> Result<Info> {
        ensure!(
            !state::active()?,
            "stop the lab with berth stop before capture"
        );
        let root = self.staging.path();
        let has_state =
            report.is_none_or(|r| r.steps.first().is_some_and(|s| s.status == "passed"));
        if let Some(r) = report {
            fs::write(root.join("report.json"), serde_json::to_vec_pretty(r)?)?;
        }
        let versions = if has_state {
            ensure!(
                state::load()?.as_ref() == Some(&self.manifest),
                "missing or changed launch state. Restore the matching manifest"
            );
            volumes(
                Path::new(state::NODES),
                &root.join("nodes"),
                self.manifest.network.nodes,
            )?;
            state::versions()?
        } else {
            vec![]
        };
        let mut info = Info {
            schema_version: 1,
            berth: env!("CARGO_PKG_VERSION").into(),
            created_unix: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
            project: self.manifest.project.name.clone(),
            nodes: self.manifest.network.nodes,
            versions,
            scenario_passed: report.map(|r| r.passed),
            has_state,
            files: 0,
            bytes: 0,
            digest: String::new(),
        };
        inventory(root, &mut info)?;
        fs::write(root.join(INDEX), serde_json::to_vec_pretty(&info)?)?;
        for item in fs::read_dir(root)? {
            let path = item?.path();
            if path.is_file() {
                fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
                File::open(path)?.sync_all()?;
            }
        }
        File::open(root)?.sync_all()?;
        publish(root, &self.destination)?;
        Ok(info)
    }
}

fn publish(src: &Path, dst: &Path) -> Result<()> {
    renameat_with(CWD, src, CWD, dst, RenameFlags::NOREPLACE)?;
    File::open(dst.parent().context("missing destination parent")?)?.sync_all()?;
    Ok(())
}

/// Caller holds the project's lifecycle lock.
pub fn capture(path: &Path, m: &Manifest) -> Result<Info> {
    Capture::new(path, m)?.finish(None)
}

pub fn verify(dir: &Path) -> Result<Info> {
    directory(dir)?;
    let index = input(&dir.join(INDEX))?;
    ensure!(
        index.metadata()?.len() <= LIMIT,
        "oversized snapshot metadata"
    );
    let mut info: Info = serde_json::from_reader(index.take(LIMIT))?;
    ensure!(info.schema_version == 1, "unsupported snapshot schema");
    let expected = info.digest.clone();
    let size = (info.files, info.bytes);
    inventory(dir, &mut info)?;
    ensure!(
        expected == info.digest && size == (info.files, info.bytes),
        "snapshot checksum mismatch. Use the original unmodified capture"
    );
    let m = Manifest::load(&dir.join("network.toml"))?;
    ensure!(
        m.applications.is_empty()
            && m.network.nodes == info.nodes
            && m.project.name == info.project,
        "inconsistent snapshot manifest"
    );
    if info.scenario_passed.is_some() {
        Scenario::load(&dir.join("scenario.toml"), &dir.join("network.toml"))?;
        let report: Report = serde_json::from_reader(input(&dir.join("report.json"))?.take(LIMIT))?;
        ensure!(
            report.schema_version == 1
                && report.project == info.project
                && report.configured_nodes == info.nodes
                && Some(report.passed) == info.scenario_passed,
            "inconsistent experiment report"
        );
    }
    if info.has_state {
        ensure!(info.versions.len() == 2, "snapshot lacks runtime versions");
        identities(&dir.join("nodes"), info.nodes)?;
    }
    Ok(info)
}

fn compatible(info: &Info) -> Result<()> {
    if !info.versions.is_empty() {
        ensure!(
            info.versions == freenet::versions()?,
            "runtime mismatch. Use {:?}",
            info.versions
        );
    }
    Ok(())
}

pub fn replay(dir: &Path) -> Result<(Scenario, Manifest)> {
    let info = verify(dir)?;
    ensure!(
        info.scenario_passed.is_some(),
        "snapshot has no experiment. Use berth restore"
    );
    compatible(&info)?;
    Scenario::load(&dir.join("scenario.toml"), &dir.join("network.toml"))
}

/// Caller holds the destination project's lifecycle lock.
pub fn restore(dir: &Path, m: &Manifest) -> Result<Info> {
    let nodes = Path::new(state::NODES);
    ensure!(
        !state::active()?
            && state::load()?.is_none()
            && !nodes.try_exists()?
            && !nodes.is_symlink(),
        "restore requires an empty lab. Use a fresh project with the same node count"
    );
    let info = verify(dir)?;
    ensure!(
        info.has_state && info.nodes == m.network.nodes,
        "expected a stateful snapshot with {} nodes",
        m.network.nodes
    );
    compatible(&info)?;
    let tmp = tempfile::tempdir_in(state::ROOT)?;
    let staged = tmp.path().join("nodes");
    volumes(&dir.join("nodes"), &staged, info.nodes)?;
    // An interruption between these commits leaves orphaned nodes. The
    // normal lifecycle rejects that state instead of generating new keys.
    publish(&staged, nodes)?;
    state::save(m, info.versions.clone()).context("nodes installed without metadata. Preserve this directory and restore into a fresh project")?;
    Ok(info)
}
