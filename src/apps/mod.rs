//! Host builds and private deployments have separate lifetimes and locks.
pub mod activity;
pub(crate) mod build;
pub(crate) mod deploy;
mod website;
use crate::{config::Manifest, freenet, preview, runtime, state};
use anyhow::{Context, Result, bail, ensure};
use build::Build;
pub use build::{BuildExit, approve};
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
    approval: String,
    path: PathBuf,
    manifest: Manifest,
    names: Vec<String>,
    session: Option<String>,
    stop: Arc<AtomicBool>,
}
impl Job {
    pub fn new(
        path: &Path,
        manifest: Manifest,
        name: Option<&str>,
        live: bool,
        approval: String,
    ) -> Result<Self> {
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
            approval,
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
                ensure!(
                    !build::incomplete(n).try_exists()?,
                    "{n}: incomplete build. Retry berth build"
                );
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
                    activity::track(self, n, activity::Phase::Build, None, || {
                        build::run(self, n, self.deps(n)?).map(|b| b.revision)
                    }),
                )?;
            }
        }
        if self.session.is_some() {
            for b in self.validate_builds()? {
                let n = b.app.clone();
                event(
                    "deploy",
                    &n,
                    Instant::now(),
                    activity::track(
                        self,
                        &n,
                        activity::Phase::Deploy,
                        Some(b.revision.clone()),
                        || deploy::publish(self, b),
                    ),
                )?;
            }
        }
        Ok(())
    }
    pub fn browser(&self, headless: bool) -> Result<()> {
        let key = {
            let _exclusive = self.exclusive()?;
            let name = self.names.last().context("missing app")?;
            let d = deploy::available(self, name)?;
            ensure!(
                d.kind == "web-container",
                "no Freenet website. Use berth open for a local preview"
            );
            d.key
        };
        let driver = env::var_os("BERTH_PLAYWRIGHT")
            .context("set BERTH_PLAYWRIGHT to Playwright or enter nix develop .#guestbook")?;
        let driver = Path::new(&driver)
            .canonicalize()
            .context("missing Playwright module")?;
        let browsers = env::var("PLAYWRIGHT_BROWSERS_PATH")
            .context("set PLAYWRIGHT_BROWSERS_PATH or enter nix develop .#guestbook")?;
        let temp = tempfile::Builder::new()
            .prefix("berth-browser-")
            .tempdir()?;
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
        let base = temp.path().canonicalize()?;
        let script = base.join("browser.cjs");
        fs::write(&script, include_str!("browser.cjs"))?;
        // Re-enter this exact CLI even if Cargo replaced its on-disk path.
        let mut cmd = Command::new("/proc/self/exe");
        cmd.env(
            "BERTH_EXPECT_NET",
            self.session.as_ref().context("missing project session")?,
        )
        .arg("--file")
        .arg(&self.path)
        .args(["exec", "--node", "node-2", "--", "env"])
        .arg(format!("HOME={}", base.display()))
        .arg(format!("TMPDIR={}", base.display()))
        .arg(format!("PLAYWRIGHT_BROWSERS_PATH={browsers}"));
        if !headless {
            let display = env::var("DISPLAY")
                .context("no local X display. Add --headless for a frame check")?;
            ensure!(
                display.starts_with(':'),
                "expected a local X display. Try --headless"
            );
            cmd.arg(format!("DISPLAY={display}"));
        }
        let mut child = cmd
            .arg("node")
            .arg(script)
            .arg(driver)
            .arg(key)
            .arg(if headless { "headless" } else { "display" })
            .stdout(std::process::Stdio::null())
            .spawn()?;
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                ensure!(
                    status.success(),
                    "lab Firefox or web frame failed ({status}). Check berth ps, Playwright, Firefox and display access. Try --headless"
                );
                return Ok(());
            }
            if self.cancelled() || (headless && start.elapsed() > Duration::from_secs(65)) {
                // Unreaped direct child forwards TERM into the namespace.
                let _ = nix::sys::signal::kill(
                    nix::unistd::Pid::from_raw(child.id() as i32),
                    nix::sys::signal::Signal::SIGTERM,
                );
                use wait_timeout::ChildExt;
                if child.wait_timeout(Duration::from_secs(8))?.is_none() {
                    child.kill()?;
                    child.wait()?;
                }
                bail!("browser cancelled, timed out or lab stopped")
            }
            thread::sleep(Duration::from_millis(150));
        }
    }
    pub fn open(&self) -> Result<String> {
        let _exclusive = self.exclusive()?;
        let n = self.names.last().context("missing application")?;
        let d = deploy::available(self, n)?;
        ensure!(
            d.kind == "local-preview",
            "website is private. Use berth open --lab-browser, optionally with --headless"
        );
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
            "build_incomplete":build::incomplete(n).try_exists()?,
            "built": b.as_ref().map(|b|&b.revision),
            "inputs_match": b.as_ref().map(|b|build::inputs(a).ok().as_ref()==Some(&b.inputs)),
            "deployed": d.as_ref().map(|v|&v.build.revision),
            "key": d.as_ref().map(|v|&v.key),
            "kind": d.as_ref().map(|v|&v.kind),
            "delivery": d.as_ref().map(|v|&v.kind),
            "browser_location": d.as_ref().and_then(|v|match v.kind.as_str(){"local-preview"=>Some("host"),"web-container"=>Some("lab"),_=>None}),
            "browser_authority":null,
            "browser_verified":null,
            "independent_read":d.as_ref().map(|v|v.reader!=v.writer),
            "artifacts":b.as_ref().map(|v|&v.files),
            "writer": d.as_ref().map(|v|&v.writer),
            "reader": d.as_ref().map(|v|&v.reader),
            "verified_at": d.as_ref().map(|v|v.verified_at),
            "pending": deploy::record(n,true).try_exists()?,
            "listener": s.previews.contains_key(n)
        }));
    }
    Ok(json!({"schema_version":1,"network":s.status,"applications":rows}))
}
