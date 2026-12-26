use super::*;
use build::Build;

pub(super) const VOLUME: &str = ".berth/nodes/node-1/apps";
#[derive(Serialize, Deserialize)]
pub struct Deployment {
    version: u8,
    gateway: String,
    pub key: String,
    pub build: Build,
    pub writer: String,
    pub reader: String,
    pub kind: String,
    versions: Vec<String>,
    pub verified_at: u64,
}
pub fn record(name: &str, pending: bool) -> PathBuf {
    Path::new(VOLUME).join(format!(
        "{name}.{}",
        if pending { "pending" } else { "json" }
    ))
}
pub fn volume() -> Result<()> {
    for dir in [state::NODES, ".berth/nodes/node-1", VOLUME] {
        state::private_dir(Path::new(dir))?;
    }
    Ok(())
}
pub fn load(name: &str, pending: bool) -> Result<Option<Deployment>> {
    let file = record(name, pending);
    if !file.try_exists()? {
        return Ok(None);
    }
    let d: Deployment = read(&file)?;
    ensure!(
        d.version == 1
            && d.gateway == freenet::gateway()?
            && d.build.app == name
            && valid_key(&d.key),
        "stale deployment for {name}. Restore matching metadata"
    );
    Ok(Some(d))
}
fn valid_key(key: &str) -> bool {
    (32..=44).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric())
}

struct Client<'a> {
    job: &'a Job,
    dir: PathBuf,
}
impl Client<'_> {
    fn call(&self, node: u8, args: &[&str]) -> Result<String> {
        ensure!(
            !self.job.cancelled(),
            "project stopped or operation cancelled"
        );
        let mut cmd = Command::new(env::current_exe()?);
        cmd.arg("--file")
            .arg(&self.job.path)
            .args(["exec", "--node", &format!("node-{node}"), "--", "fdev"])
            .args(args)
            .env(
                "BERTH_EXPECT_NET",
                self.job.session.as_ref().context("no session")?,
            )
            .current_dir(&self.dir);
        freenet::checked(&mut cmd, Duration::from_secs(18))
    }
    fn get(&self, node: u8, key: &str) -> Result<Option<Vec<u8>>> {
        let dir = tempfile::tempdir_in(state::ROOT)?;
        let path = dir.path().canonicalize()?.join("result");
        match self.call(
            node,
            &[
                "network",
                "execute",
                "get",
                key,
                "-o",
                path.to_str().context("non UTF-8 path")?,
                "--timeout",
                "6",
            ],
        ) {
            Ok(output) => {
                let data = fs::read(path)?;
                ensure!(
                    output
                        .lines()
                        .any(|l| l == format!("Contract {key}: {} bytes", data.len())),
                    "unverified GET response from node-{node}"
                );
                Ok(Some(data))
            }
            Err(e)
                if e.to_string()
                    .lines()
                    .any(|l| l == format!("Error: Contract not found: {key}")) =>
            {
                Ok(None)
            }
            Err(_) => bail!("node-{node} GET failed. Check berth ps and logs before retrying"),
        }
    }
    fn confirm(&self, node: u8, key: &str, expected: &[u8]) -> Result<()> {
        for _ in 0..4 {
            if self.get(node, key).ok().flatten().as_deref() == Some(expected) {
                return Ok(());
            }
            ensure!(!self.job.cancelled(), "deployment interrupted");
            thread::sleep(Duration::from_millis(350));
        }
        bail!("node-{node} did not confirm matching state for {key}. Retry berth deploy")
    }
    fn key(&self) -> Result<String> {
        let id = self
            .call(
                2,
                &[
                    "get-contract-id",
                    "--code",
                    "contract.wasm",
                    "--parameters",
                    "parameters.bin",
                ],
            )
            .context("derive contract ID")?;
        let key = id.trim();
        ensure!(valid_key(key), "unexpected fdev contract identifier");
        Ok(key.into())
    }
}
pub fn publish(job: &Job, b: Build) -> Result<String> {
    let name = b.app.clone();
    let client = Client {
        job,
        dir: b.dir().canonicalize()?,
    };
    let key = client.key()?;
    let reader = if job.manifest.network.nodes >= 3 {
        3
    } else {
        1
    };
    let (old, mut d) = {
        let _lock = job.guard()?;
        job.validate_builds()?;
        let status = runtime::inspect()?;
        ensure!(
            status.status == "running",
            "network degraded. See berth peers"
        );
        volume()?;
        let old = load(&name, false)?;
        let pending = load(&name, true)?;
        for prior in old.iter().chain(&pending) {
            ensure!(
                prior.key == key,
                "{name}: contract identity changed. Restore the code and parameters or migrate explicitly in a separate lab"
            );
        }
        if let Some(active) = status.previews.get(&name) {
            ensure!(
                b.files.get("preview.py") == Some(&active.adapter),
                "preview adapter changed. Run berth stop then berth up"
            );
        }
        let kind = if b.files.contains_key("preview.py") {
            "local-preview"
        } else {
            "contract"
        };
        let d = Deployment {
            version: 1,
            gateway: freenet::gateway()?,
            key: key.clone(),
            build: b,
            writer: "node-2".into(),
            reader: format!("node-{reader}"),
            versions: status.versions,
            verified_at: 0,
            kind: kind.into(),
        };
        (old, d)
    };
    let expected = match client.get(2, &key)? {
        Some(data) => data,
        None => {
            ensure!(
                old.is_none(),
                "known contract unavailable. Restore connectivity or data before retrying"
            );
            ensure!(
                client.get(reader, &key)?.is_none(),
                "reader already has this contract. Retry after convergence"
            );
            {
                let _lock = job.guard()?;
                job.validate_builds()?;
                save(&record(&name, true), &d)?;
            }
            if client
                .call(
                    2,
                    &[
                        "network",
                        "execute",
                        "put",
                        "--code",
                        "contract.wasm",
                        "--parameters",
                        "parameters.bin",
                        "--timeout",
                        "10",
                        "contract",
                        "--state",
                        "initial.bin",
                    ],
                )
                .is_err()
            {
                eprintln!("{name}: PUT unconfirmed. Checking state before retry");
            }
            let initial = fs::read(client.dir.join("initial.bin"))?;
            client.confirm(2, &key, &initial)?;
            initial
        }
    };
    client.confirm(reader, &key, &expected)?;
    let _lock = job.guard()?;
    job.validate_builds()?;
    d.verified_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    save(&record(&name, false), &d)?;
    let pending = record(&name, true);
    if pending.try_exists()? {
        fs::remove_file(pending)?;
    }
    Ok(key)
}
pub fn available(job: &Job, name: &str) -> Result<Deployment> {
    let d = {
        let _lock = job.guard()?;
        volume()?;
        load(name, false)?.context("no verified deployment. Run berth up")?
    };
    d.build.verify(name)?;
    ensure!(
        d.kind == "local-preview",
        "contract only. No local preview entrypoint"
    );
    let client = Client {
        job,
        dir: d.build.dir().canonicalize()?,
    };
    ensure!(
        client.key()? == d.key && client.get(2, &d.key)?.is_some(),
        "deployed state unavailable. Run berth deploy"
    );
    Ok(d)
}
