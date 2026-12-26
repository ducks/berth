use super::*;
use crate::config::Application;
use sha2::{Digest, Sha256};
use std::os::fd::OwnedFd;
use std::{os::unix::process::CommandExt, process::Stdio};

pub const ROOT: &str = ".berth/builds";
type Hashes = BTreeMap<String, String>;
pub fn hash(data: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(data))
}
pub fn approval(path: &Path, m: &Manifest) -> Result<String> {
    let mut data = serde_json::to_vec(&(path, &m.applications))?;
    for a in m.applications.values() {
        for p in &a.review {
            let file = a.path.join(p);
            state::regular(&file)?;
            data.extend_from_slice(
                hash(fs::read(&file).with_context(|| format!("review {}", file.display()))?)
                    .as_bytes(),
            );
        }
    }
    Ok(hash(data))
}
pub fn approve(path: &Path, m: &Manifest, explicit: bool) -> Result<String> {
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .context("set XDG_STATE_HOME")?;
    ensure!(base.is_absolute(), "expected absolute state path");
    let dir = base.join("berth");
    let token = approval(path, m)?;
    let file = dir.join(hash(path.as_os_str().as_encoded_bytes()));
    if !explicit {
        if dir.try_exists()? {
            state::private_dir(&dir)?;
            ensure!(
                !dir.canonicalize()?.starts_with(env::current_dir()?),
                "approval must live outside project"
            );
            state::regular(&file)?;
            if file.try_exists()? && read::<String>(&file)? == token {
                return Ok(token);
            }
        }
        use std::io::IsTerminal;
        ensure!(
            std::io::stdin().is_terminal() && std::io::stderr().is_terminal(),
            "unapproved host build. Review the checkout and run berth trust, or use up --network-only"
        );
        eprintln!(
            "Trust host builds and preview code in {} including future source edits? [y/N]",
            path.display()
        );
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        ensure!(matches!(answer.trim(), "yes" | "y"), "build declined");
    }
    fs::create_dir_all(&base)?;
    state::private_dir(&dir)?;
    ensure!(
        !dir.canonicalize()?.starts_with(env::current_dir()?),
        "approval must live outside project"
    );
    save(&file, &token)?;
    Ok(token)
}

fn collect(path: &Path, files: &mut Hashes) -> Result<()> {
    let kind = path
        .symlink_metadata()
        .with_context(|| format!("watch {}", path.display()))?
        .file_type();
    if kind.is_dir() {
        for item in fs::read_dir(path)? {
            let item = item?;
            let name = item.file_name();
            let n = name.to_str().context("watch paths must be UTF-8")?;
            if matches!(
                n,
                ".git"
                    | ".berth"
                    | ".cache"
                    | "target"
                    | "dist"
                    | "node_modules"
                    | "__pycache__"
                    | ".direnv"
            ) || n.ends_with(['~', '#'])
                || n.ends_with(".swp")
            {
                continue;
            }
            collect(&item.path(), files)?;
        }
    } else {
        ensure!(kind.is_file(), "unsupported watch path {}", path.display());
        let mut f = File::open(path)?;
        let mut h = Sha256::new();
        std::io::copy(&mut f, &mut h)?;
        files.insert(
            path.to_str().context("invalid watch path")?.into(),
            hex::encode(h.finalize()),
        );
    }
    Ok(())
}

pub fn inputs(a: &Application) -> Result<String> {
    let mut files = Hashes::new();
    for p in &a.watch {
        let file = env::current_dir()?.join(&a.path).join(p);
        ensure!(
            file.canonicalize()
                .with_context(|| format!("watch {}", file.display()))?
                == file,
            "symlink in watch path {}",
            file.display()
        );
        collect(&a.path.join(p), &mut files)?;
    }
    Ok(hash(serde_json::to_vec(&(a, files))?))
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Build {
    pub(crate) version: u8,
    pub app: String,
    pub revision: String,
    pub inputs: String,
    dependencies: Hashes,
    tools: Hashes,
    pub files: Hashes,
}
fn artifacts(dir: &Path) -> Result<Hashes> {
    ensure!(dir.is_dir(), "missing build directory");
    state::private_dir(dir)?;
    let mut files = Hashes::new();
    for item in fs::read_dir(dir)? {
        let p = item?.path();
        let n = p
            .file_name()
            .and_then(|v| v.to_str())
            .context("invalid artifact name")?;
        ensure!(
            n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                && files.len() < 64,
            "invalid artifact or too many files"
        );
        if n == "website" {
            files.insert(n.into(), website::local(&p)?);
            continue;
        }
        state::regular(&p)?;
        ensure!(p.metadata()?.len() <= 8 * 1024 * 1024, "oversize {n}");
        let data = fs::read(&p)?;
        ensure!(
            !data.is_empty() || matches!(n, "parameters.bin" | "initial.bin"),
            "empty {n}"
        );
        if n == "delegate" {
            ensure!(
                data.len() > 40
                    && data[..8] == [0; 8]
                    && blake3::hash(&data[40..]).as_bytes() == &data[8..40],
                "invalid packaged delegate"
            );
            wasmparser::Validator::new()
                .validate_all(&data[40..])
                .context("invalid delegate Wasm")?;
        } else if n == "contract.wasm" {
            wasmparser::Validator::new()
                .validate_all(&data)
                .context("invalid Wasm")?;
            let mut exports = vec![];
            for payload in wasmparser::Parser::new(0).parse_all(&data) {
                if let wasmparser::Payload::ExportSection(section) = payload? {
                    for e in section {
                        let e = e?;
                        if e.kind == wasmparser::ExternalKind::Func {
                            exports.push(e.name)
                        }
                    }
                }
            }
            for function in [
                "validate_state",
                "update_state",
                "summarize_state",
                "get_state_delta",
            ] {
                ensure!(
                    exports.contains(&function),
                    "missing contract export {function}"
                )
            }
        } else if n.ends_with(".py")
            || n.ends_with(".html")
            || n.ends_with(".js")
            || n.ends_with(".css")
        {
            std::str::from_utf8(&data)?;
        }
        files.insert(n.to_owned(), hash(data));
    }
    if files.contains_key("website") {
        ensure!(
            files
                .keys()
                .all(|k| matches!(k.as_str(), "website" | "delegate")),
            "website cannot include contract or preview artifacts"
        );
        return Ok(files);
    }
    ensure!(!files.contains_key("delegate"), "delegate requires website");
    for n in ["contract.wasm", "parameters.bin", "initial.bin"] {
        ensure!(files.contains_key(n), "missing artifact {n}")
    }
    ensure!(
        files.contains_key("preview.py") == files.contains_key("index.html"),
        "preview requires preview.py and index.html"
    );
    Ok(files)
}

impl Build {
    pub fn index(name: &str) -> PathBuf {
        Path::new(ROOT).join(format!("{name}.json"))
    }
    pub fn dir(&self) -> PathBuf {
        Path::new(ROOT).join(&self.revision)
    }
    pub fn verify(&self, name: &str) -> Result<()> {
        ensure!(
            self.version == 1
                && self.app == name
                && self.revision == hash(serde_json::to_vec(&self.files)?),
            "invalid build metadata for {name}"
        );
        ensure!(
            self.files == artifacts(&self.dir())?,
            "{name}: modified artifacts. Inspect .berth/builds and rebuild"
        );
        Ok(())
    }
    pub fn current(&self, a: &Application, deps: &Hashes) -> Result<()> {
        ensure!(
            self.inputs == inputs(a)? && self.dependencies == *deps,
            "{}: inputs changed. Run berth build",
            self.app
        );
        Ok(())
    }
    pub fn identity(&self) -> Result<String> {
        Ok(hash(serde_json::to_vec(self)?))
    }
}

fn tools() -> Hashes {
    let mut tools = Hashes::from([("berth".into(), env!("CARGO_PKG_VERSION").into())]);
    for name in ["cargo", "rustc", "node", "python3"] {
        if let Ok(v) = freenet::checked(Command::new(name).arg("--version"), Duration::from_secs(4))
        {
            tools.insert(name.into(), v.trim().into());
        }
    }
    tools
}

#[derive(Debug)]
pub struct BuildExit(pub std::process::ExitStatus, pub activity::Reason);
impl std::fmt::Display for BuildExit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "build failed ({}). Previous deployment retained. Fix the build and retry",
            self.0
        )
    }
}
impl std::error::Error for BuildExit {}

pub fn incomplete(name: &str) -> PathBuf {
    Path::new(ROOT).join(format!("{name}.incomplete"))
}

pub fn run(job: &Job, name: &str, deps: Hashes) -> Result<Build> {
    let a = &job.manifest.applications[name];
    // Keep the last verified set for open, but never deploy it as the
    // output of a failed build, even if its watched inputs are identical.
    let marker = incomplete(name);
    save(&marker, &true)?;
    let inputs = inputs(a)?;
    ensure!(
        approval(&job.path, &job.manifest)? == job.approval,
        "review files changed. Review and run berth trust again"
    );
    let stage = tempfile::tempdir_in(ROOT)?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o700))?;
    let (mut output, writer) = activity::Output::pair()?;
    let mut child = Command::new(&a.build[0])
        .args(&a.build[1..])
        .current_dir(&a.path)
        .env("BERTH_OUT", stage.path().canonicalize()?)
        .stdin(Stdio::null())
        .stdout(Stdio::from(OwnedFd::from(writer.try_clone()?)))
        .stderr(Stdio::from(OwnedFd::from(writer)))
        .process_group(0)
        .spawn()
        .with_context(|| format!("launch {}", a.build[0]))?;
    let start = Instant::now();
    let mut check = Instant::now();
    let status = loop {
        let busy = output.drain();
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if (check.elapsed() >= Duration::from_millis(100) && {
            check = Instant::now();
            job.cancelled()
        }) || start.elapsed() > Duration::from_secs(900)
        {
            // Only signal the group of our own still-unreaped child.
            use nix::{
                sys::signal::{Signal, killpg},
                unistd::Pid,
            };
            let group = Pid::from_raw(child.id() as i32);
            let _ = killpg(group, Signal::SIGTERM);
            thread::sleep(Duration::from_millis(300));
            let _ = killpg(group, Signal::SIGKILL);
            child.wait()?;
            bail!("build interrupted, timed out or network stopped")
        }
        if !busy {
            thread::sleep(Duration::from_millis(20));
        }
    };
    let reason = output.finish();
    if !status.success() {
        return Err(BuildExit(status, reason).into());
    }
    let files = artifacts(stage.path())?;
    let b = Build {
        version: 1,
        app: name.into(),
        revision: hash(serde_json::to_vec(&files)?),
        files,
        inputs,
        dependencies: deps,
        tools: tools(),
    };
    let _lock = job.guard()?;
    b.current(a, &b.dependencies)?;
    if !b.dir().try_exists()? {
        fs::rename(stage.path(), b.dir())?;
    }
    b.verify(name)?;
    save(&Build::index(name), &b)?;
    fs::remove_file(marker)?;
    Ok(b)
}
