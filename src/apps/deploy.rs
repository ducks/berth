use super::*;
use build::Build;

pub(super) const VOLUME: &str = ".berth/nodes/node-1/apps";
#[derive(Serialize, Deserialize)]
pub struct Deployment {
    pub(crate) version: u8,
    pub(crate) gateway: String,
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
        // Re-enter this exact CLI even if Cargo replaced its on-disk path.
        let mut cmd = Command::new("/proc/self/exe");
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
    fn website_key(&self, name: &str, known: bool) -> Result<String> {
        let alias = format!("berth-{name}");
        let list = self
            .call(2, &["network", "website", "list"])
            .map_err(|_| anyhow::anyhow!("cannot list local website keys"))?;
        if let Some(key) = list.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            (fields.next()? == alias).then(|| fields.next()).flatten()
        }) {
            ensure!(valid_key(key), "invalid website id");
            return Ok(key.into());
        }
        ensure!(
            !known,
            "missing local website key. Restore node-2 client data"
        );
        let init = self
            .call(2, &["network", "website", "init", &alias])
            .map_err(|_| {
                anyhow::anyhow!("cannot initialize website key. Check node-2 client permissions")
            })?;
        Ok(init
            .lines()
            .find_map(|l| l.strip_prefix("Your website contract key: "))
            .filter(|k| valid_key(k))
            .context("invalid fdev website response")?
            .into())
    }
    fn website(
        &self,
        d: &Deployment,
        old: Option<&Deployment>,
        pending: Option<&Deployment>,
        reader: u8,
    ) -> Result<Vec<u8>> {
        let name = &d.build.app;
        let desired = &d.build.files["website"];
        let observed = self.get(2, &d.key)?;
        let actual = observed.as_deref().map(website::remote).transpose()?;
        if let Some(ref actual) = actual {
            ensure!(
                actual == desired
                    || old
                        .into_iter()
                        .chain(pending)
                        .any(|prior| prior.build.files.get("website") == Some(actual)),
                "website conflict. Inspect existing deployment before retrying"
            );
        } else {
            ensure!(
                old.is_none(),
                "known website unavailable. Restore node data"
            );
        }
        let matches = actual.as_ref() == Some(desired);
        if !matches {
            ensure!(
                self.get(reader, &d.key)? == observed,
                "reader disagrees. Retry berth deploy after convergence"
            );
        }
        {
            let _lock = self.job.guard()?;
            self.job.validate_builds()?;
            save(&record(name, true), d)?;
        }
        if d.build.files.contains_key("delegate")
            && old.is_none()
            && !(matches && pending.is_some())
        {
            self.call(
                2,
                &[
                    "network",
                    "execute",
                    "put",
                    "--code",
                    "delegate",
                    "--timeout",
                    "10",
                    "delegate",
                ],
            )
            .map_err(|_| {
                anyhow::anyhow!(
                    "node-2 delegate registration unconfirmed. Check node and retry berth deploy"
                )
            })?;
        }
        if matches {
            return observed.context("missing website response");
        }
        let action = if observed.is_some() {
            "update"
        } else {
            "publish"
        };
        if self
            .call(
                2,
                &[
                    "network",
                    "website",
                    action,
                    "website",
                    "--key",
                    &format!("berth-{name}"),
                    "--timeout",
                    "10",
                ],
            )
            .is_err()
        {
            eprintln!("{name}: website {action} unconfirmed. Checking state");
        }
        for _ in 0..5 {
            if let Some(bytes) = self.get(2, &d.key)?
                && website::remote(&bytes)? == *desired
            {
                return Ok(bytes);
            }
            thread::sleep(Duration::from_millis(400));
        }
        bail!("node-2 did not return the requested website. Check berth ps and retry berth deploy")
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
    let web = b.files.contains_key("website");
    let key = if web {
        let known = {
            let _lock = job.guard()?;
            volume()?;
            let mut keys = freenet::home(2);
            state::private_dir(&keys)?;
            for part in ["client", ".config", "freenet", "website-keys"] {
                keys.push(part);
                state::private_dir(&keys)?;
            }
            for entry in fs::read_dir(keys)? {
                state::regular(&entry?.path())?;
            }
            load(&name, false)?.is_some() || load(&name, true)?.is_some()
        };
        client.website_key(&name, known)?
    } else {
        client.key()?
    };
    let reader = if job.manifest.network.nodes >= 3 {
        3
    } else {
        1
    };
    let (old, pending, mut d) = {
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
                prior.key == key && prior.build.files.get("delegate") == b.files.get("delegate"),
                "{name}: contract identity changed. Check delegate too. Restore the code and parameters or migrate explicitly in a separate lab"
            );
        }
        if let Some(active) = status.previews.get(&name) {
            ensure!(
                b.files.get("preview.py") == Some(&active.adapter),
                "preview adapter changed. Run berth stop then berth up"
            );
        }
        let kind = if web {
            "web-container"
        } else if b.files.contains_key("preview.py") {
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
        (old, pending, d)
    };
    let expected = if web {
        client.website(&d, old.as_ref(), pending.as_ref(), reader)?
    } else {
        match client.get(2, &key)? {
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
        matches!(d.kind.as_str(), "local-preview" | "web-container"),
        "contract only. No local preview entrypoint"
    );
    let client = Client {
        job,
        dir: d.build.dir().canonicalize()?,
    };
    if d.kind == "web-container" {
        let state = client
            .get(2, &d.key)?
            .context("website unavailable. Retry berth deploy")?;
        ensure!(
            d.build.files.get("website") == Some(&website::remote(&state)?),
            "website differs from verified deployment"
        );
        return Ok(d);
    }
    ensure!(
        client.key()? == d.key && client.get(2, &d.key)?.is_some(),
        "deployed state unavailable. Run berth deploy"
    );
    Ok(d)
}
