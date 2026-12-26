//! All paths below the project are constructed locally. Metadata is never a deletion list.
use crate::config::Manifest;
use anyhow::{Context, Result, ensure};
use nix::unistd::geteuid;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
};

pub const ROOT: &str = ".berth";
pub const SOCKET: &str = ".berth/control";
pub const NODES: &str = ".berth/nodes";
const STATE: &str = ".berth/state.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    manifest: Manifest,
}
pub fn private_dir(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        DirBuilder::new().mode(0o700).create(path)?;
    }
    let m = path.symlink_metadata()?;
    ensure!(
        m.is_dir() && m.uid() == geteuid().as_raw() && m.mode() & 0o077 == 0,
        "{} must be a private owned directory (0700), no symlinks",
        path.display()
    );
    Ok(())
}
pub fn regular(path: &Path) -> Result<()> {
    if path.is_symlink() || path.try_exists()? {
        let m = path.symlink_metadata()?;
        ensure!(
            m.is_file() && m.nlink() == 1 && m.uid() == geteuid().as_raw(),
            "unsafe file {}",
            path.display()
        );
    }
    Ok(())
}
pub fn lock_file(name: &str) -> Result<File> {
    let path = Path::new(ROOT).join(name);
    regular(&path)?;
    Ok(OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(path)?)
}
pub fn acquire(manifest: &Path) -> Result<File> {
    let base = Path::new(ROOT);
    let fresh = !base.try_exists()?;
    private_dir(base)?;
    let f = lock_file("lock")?;
    f.try_lock()
        .context("another Berth operation holds the lifecycle lock")?;
    let marker = base.join("owner");
    if fresh {
        File::create_new(&marker)?.write_all(manifest.as_os_str().as_encoded_bytes())?;
    }
    regular(&marker)?;
    ensure!(
        fs::read(&marker)
            .context("missing Berth ownership marker. Inspect .berth before recovery")?
            == manifest.as_os_str().as_encoded_bytes(),
        "another manifest owns .berth or project moved"
    );
    Ok(f)
}
pub fn active() -> Result<bool> {
    match lock_file("lease")?.try_lock() {
        Ok(()) => Ok(false),
        Err(std::fs::TryLockError::WouldBlock) => Ok(true),
        Err(e) => Err(e.into()),
    }
}
pub fn load() -> Result<Option<Manifest>> {
    regular(Path::new(STATE))?;
    if !Path::new(STATE).try_exists()? {
        return Ok(None);
    }
    let r: Record = serde_json::from_reader(File::open(STATE)?)
        .context("corrupt .berth/state.json. Stop the network and restore metadata from backup")?;
    ensure!(r.version == 1, "unsupported state version {}", r.version);
    r.manifest.validate()?;
    Ok(Some(r.manifest))
}
pub fn save(m: &Manifest) -> Result<()> {
    let tmp = tempfile::NamedTempFile::new_in(ROOT)?;
    serde_json::to_writer(
        &tmp,
        &Record {
            version: 1,
            manifest: m.clone(),
        },
    )?;
    tmp.as_file().sync_all()?;
    tmp.persist(STATE)?;
    File::open(ROOT)?.sync_all()?;
    Ok(())
}
pub fn check_tree(dir: &Path) -> Result<()> {
    private_dir(dir)?;
    for entry in fs::read_dir(dir)? {
        let item = entry?;
        if item.file_type()?.is_dir() {
            check_tree(&item.path())?
        } else {
            regular(&item.path())?
        }
    }
    Ok(())
}
pub fn clear_socket() -> Result<()> {
    use std::os::unix::fs::FileTypeExt;
    if let Ok(m) = fs::symlink_metadata(SOCKET) {
        ensure!(m.file_type().is_socket(), "invalid control socket");
        fs::remove_file(SOCKET)?;
    }
    Ok(())
}
pub fn remove() -> Result<()> {
    ensure!(!active()?, "cannot remove live nodes");
    let dir = Path::new(NODES);
    if dir.try_exists()? {
        private_dir(dir)?;
        fs::remove_dir_all(dir)?;
    }
    fs::remove_file(STATE)?;
    Ok(())
}
