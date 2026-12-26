//! Host builds and private deployments have separate lifetimes and locks.
mod build;
mod deploy;
use crate::{config::Manifest, freenet, preview, runtime, state};
use anyhow::{Context, Result, bail, ensure};
use build::Build;
pub use build::approve;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn read<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T> {
    state::regular(p)?;
    serde_json::from_reader(
        File::open(p).with_context(|| format!("open {}. Run berth build", p.display()))?,
    )
    .with_context(|| format!("invalid {}", p.display()))
}
fn save(p: &Path, v: &impl Serialize) -> Result<()> {
    state::regular(p)?;
    let parent = p.parent().context("no parent")?;
    let tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&tmp, v)?;
    tmp.as_file().sync_all()?;
    tmp.persist(p)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}
pub struct Job {
    path: PathBuf,
    manifest: Manifest,
    names: Vec<String>,
    session: Option<String>,
    stop: Arc<AtomicBool>,
}
impl Job {
    pub fn new(path: &Path, manifest: Manifest, name: Option<&str>, live: bool) -> Result<Self> {
        let names = manifest.order(name)?;
        ensure!(!names.is_empty(), "no applications configured");
        let session = if live {
            ensure!(
                state::load()? == Some(manifest.network_only()),
                "start the matching project with berth up"
            );
            Some(runtime::instance()?)
        } else {
            None
        };
        let stop = Arc::new(AtomicBool::new(false));
        for sig in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            signal_hook::flag::register(sig, stop.clone())?;
        }
        state::private_dir(Path::new(build::ROOT))?;
        Ok(Self {
            path: path.to_owned(),
            manifest,
            names,
            session,
            stop,
        })
    }
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
            || self
                .session
                .as_ref()
                .is_some_and(|id| runtime::instance().as_ref().ok() != Some(id))
    }
    fn guard(&self) -> Result<File> {
        let f = state::acquire(&self.path)?;
        ensure!(!self.cancelled(), "cancelled or project stopped");
        ensure!(
            Manifest::load(&self.path)? == self.manifest,
            "manifest changed. Restart the command"
        );
        Ok(f)
    }
    fn exclusive(&self) -> Result<File> {
        let f = state::lock_file("apps.lock")?;
        f.try_lock()
            .context("another application operation is active")?;
        Ok(f)
    }
    fn deps(&self, n: &str) -> Result<BTreeMap<String, String>> {
        self.manifest.applications[n]
            .depends_on
            .iter()
            .map(|d| {
                let b: Build = read(&Build::index(d))?;
                Ok((d.clone(), b.identity()?))
            })
            .collect()
    }
    fn validate_builds(&self) -> Result<Vec<Build>> {
        self.names
            .iter()
            .map(|n| {
                let b: Build = read(&Build::index(n))?;
                b.verify(n)?;
                b.current(&self.manifest.applications[n], &self.deps(n)?)?;
                Ok(b)
            })
            .collect()
    }
    pub fn batch(&self, compile: bool, mut emit: impl FnMut(Value)) -> Result<()> {
        let _exclusive = self.exclusive()?;
        drop(self.guard()?);
        let mut event = |operation: &str, n: &str, start: Instant, r: Result<String>| {
            let result = if r.is_ok() { "ok" } else { "failed" };
            emit(
                json!({"schema_version":1, "operation":operation, "app":n, "duration_ms":start.elapsed().as_millis(), "result":result, "id":r.as_ref().ok()}),
            );
            r.with_context(|| format!("{operation} {n}"))
        };
        if compile {
            for n in &self.names {
                let start = Instant::now();
                event(
                    "build",
                    n,
                    start,
                    build::run(self, n, self.deps(n)?).map(|b| b.revision),
                )?;
            }
        }
        if self.session.is_some() {
            for b in self.validate_builds()? {
                let n = b.app.clone();
                event("deploy", &n, Instant::now(), deploy::publish(self, b))?;
            }
        }
        Ok(())
    }
    pub fn open(&self) -> Result<String> {
        let _exclusive = self.exclusive()?;
        let n = self.names.last().context("missing application")?;
        let d = deploy::available(self, n)?;
        let lock = self.guard()?;
        let (info, ack) = runtime::preview(
            n,
            &d.key,
            &d.build.revision,
            d.build
                .files
                .get("preview.py")
                .context("missing preview entrypoint")?,
        )?;
        drop(lock);
        preview::ready(&info)?;
        ensure!(!self.cancelled(), "open cancelled or project stopped");
        if let Some(mut stream) = ack {
            use std::io::Write;
            stream.write_all(&[1]).context("commit preview listener")?;
        }
        Ok(format!("http://{}/", info.host))
    }
    pub fn watch(&self, mut emit: impl FnMut(Value)) -> Result<()> {
        let mut prev = None;
        let mut changed = Instant::now();
        let mut pending = true;
        while !self.cancelled() {
            let current = self
                .names
                .iter()
                .map(|n| {
                    build::inputs(&self.manifest.applications[n]).map_err(|e| format!("{e:#}"))
                })
                .collect::<Vec<_>>();
            if prev.as_ref() != Some(&current) {
                prev = Some(current);
                pending = true;
                changed = Instant::now();
            } else if pending && changed.elapsed() >= Duration::from_millis(300) {
                pending = false;
                if let Err(e) = self.batch(true, &mut emit) {
                    eprintln!("watch: {e:#}. Save again to retry");
                }
            }
            thread::sleep(Duration::from_millis(250));
        }
        ensure!(self.stop.load(Ordering::Relaxed), "watched project stopped");
        Ok(())
    }
}
pub fn list(m: &Manifest) -> Result<Value> {
    let s = runtime::inspect()?;
    let mut rows = vec![];
    let volume = state::load()?.is_some() && Path::new(deploy::VOLUME).try_exists()?;
    if volume {
        deploy::volume()?;
    }
    for (n, a) in &m.applications {
        let file = Build::index(n);
        let b = if file.try_exists()? {
            state::private_dir(Path::new(build::ROOT))?;
            let b: Build = read(&file)?;
            b.verify(n)?;
            Some(b)
        } else {
            None
        };
        let d = if volume {
            deploy::load(n, false)?
        } else {
            None
        };
        rows.push(json!({
            "app": n,
            "built": b.as_ref().map(|b|&b.revision),
            "inputs_match": b.as_ref().map(|b|build::inputs(a).ok().as_ref()==Some(&b.inputs)),
            "deployed": d.as_ref().map(|v|&v.build.revision),
            "key": d.as_ref().map(|v|&v.key),
            "kind": d.as_ref().map(|v|&v.kind),
            "writer": d.as_ref().map(|v|&v.writer),
            "reader": d.as_ref().map(|v|&v.reader),
            "verified_at": d.as_ref().map(|v|v.verified_at),
            "pending": deploy::record(n,true).try_exists()?,
            "listener": s.previews.contains_key(n)
        }));
    }
    Ok(json!({"schema_version":1,"network":s.status,"applications":rows}))
}
