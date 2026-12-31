use super::*;
use crate::{fault::Fault, freenet, runtime, state};
use std::{
    collections::BTreeMap,
    env,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

struct Runner<'a> {
    lab: &'a Manifest,
    cancelled: &'a AtomicBool,
    session: String,
    keys: BTreeMap<String, String>,
    timeout: Duration,
}

fn elapsed(start: Instant) -> u64 {
    start.elapsed().as_millis() as u64
}
impl Report {
    fn record(&mut self, action: &str, start: Instant, result: Option<Result<String>>) {
        let (status, detail) = match result {
            Some(Ok(detail)) => ("passed", detail),
            Some(Err(e)) => {
                self.passed = false;
                ("failed", format!("{e:#}"))
            }
            None => ("skipped", String::new()),
        };
        self.steps.push(Outcome {
            index: self.steps.len() + 1,
            action: action.into(),
            duration_ms: elapsed(start),
            status: status.into(),
            detail,
        });
    }
}

impl Scenario {
    /// CLI entry point in an empty private working directory. Rust clients
    /// should call [super::run] to avoid process-wide cwd changes.
    #[doc(hidden)]
    pub fn execute(&self, lab: &Manifest, cancelled: &AtomicBool) -> Result<Report> {
        self.observed(lab, cancelled, |_| {})
    }

    pub(crate) fn observed(
        &self,
        lab: &Manifest,
        cancelled: &AtomicBool,
        ready: impl FnOnce(&runtime::Status),
    ) -> Result<Report> {
        let start = Instant::now();
        let path = env::current_dir()?.join("berth.toml");
        ensure!(
            fs::read_dir(".")?.next().is_none(),
            "trial requires an empty directory"
        );
        use std::io::Write;
        fs::File::create_new(&path)?.write_all(toml::to_string(lab)?.as_bytes())?;
        let lock = state::acquire(&path)?;
        let mut trial = runtime::Trial::default();
        let mut report = Report {
            schema_version: 1,
            project: lab.project.name.clone(),
            scenario: self.name.clone(),
            configured_nodes: lab.network.nodes,
            versions: vec![],
            passed: true,
            duration_ms: 0,
            steps: vec![],
        };
        let mut runner = Runner {
            lab,
            cancelled,
            session: String::new(),
            keys: BTreeMap::new(),
            timeout: Duration::from_secs(self.timeout_seconds),
        };
        let launch = trial.launch(lab);
        let setup = launch
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e:#}"))
            .and_then(|status| {
                report.versions.clone_from(&status.versions);
                runner.session = runtime::instance()?;
                runner.check()?;
                Ok(format!("{} connected nodes", status.nodes.len()))
            });
        drop(lock);
        report.record("startup", start, Some(setup));
        if let Ok(status) = launch {
            ready(&status);
        }
        let mut fault_pending = false;
        for step in &self.steps {
            let action = serde_json::to_value(step)?;
            let now = Instant::now();
            let result = report.passed.then(|| {
                if step.traffic().is_some() {
                    fault_pending = true;
                }
                runner
                    .check()
                    .and_then(|_| runner.step(step))
                    .and_then(|msg| runner.check().map(|_| msg))
            });
            if matches!(step, Step::Heal {}) && matches!(result, Some(Ok(_))) {
                fault_pending = false;
            }
            report.record(
                action["action"].as_str().context("step action")?,
                now,
                result,
            );
        }
        let now = Instant::now();
        // A failed assertion or cancellation may have skipped a planned heal.
        // This private trial still owns the worker. Always finish it even if
        // the traffic controller is unavailable.
        let heal = if !report.passed && fault_pending {
            runtime::fault(Fault::Heal).map(|_| ())
        } else {
            Ok(())
        };
        report.record(
            "shutdown",
            now,
            Some(trial.finish().and_then(|_| {
                ensure!(!state::active()?, "trial still active");
                heal?;
                Ok("no active supervisor".into())
            })),
        );
        report.duration_ms = elapsed(start);
        Ok(report)
    }
}

impl Runner<'_> {
    fn check(&self) -> Result<()> {
        ensure!(
            !self.cancelled.load(Ordering::Relaxed),
            "scenario interrupted"
        );
        Ok(())
    }

    fn eventually(&self, mut observe: impl FnMut(Instant) -> Result<String>) -> Result<String> {
        let end = Instant::now() + self.timeout;
        let mut last = None;
        loop {
            self.check()?;
            let observation = observe(end);
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                // Do not replace a completed observation with the timeout
                // from a final request that ran out of its remaining budget.
                return Err(last
                    .or_else(|| observation.err())
                    .unwrap_or_else(|| anyhow::anyhow!("observation arrived late")))
                .context(format!("timed out after {}s", self.timeout.as_secs()));
            }
            match observation {
                Ok(detail) => return Ok(detail),
                Err(e) => last = Some(e),
            }
            thread::sleep(remaining.min(Duration::from_millis(300)));
            if Instant::now() >= end {
                return Err(last.context("no observation")?)
                    .context(format!("timed out after {}s", self.timeout.as_secs()));
            }
        }
    }

    fn call(&self, node: u8, args: &[&str], budget: Duration) -> Result<String> {
        self.check()?;
        let mut cmd = Command::new(env::current_exe()?);
        cmd.env("BERTH_EXPECT_NET", &self.session)
            .args([
                "exec",
                "--node",
                &format!("node-{node}"),
                "--",
                "fdev",
                "network",
                "execute",
            ])
            .args(args);
        freenet::checked(&mut cmd,budget).map_err(|_|{
            anyhow::anyhow!("node-{node}: fdev request failed or timed out. Check contract validity, connectivity and runtime versions")
        })
    }

    fn get(&self, node: u8, key: &str, end: Instant) -> Result<Vec<u8>> {
        let dir = tempfile::tempdir_in(state::ROOT)?;
        let out = dir.path().join("state");
        let response = self.call(
            node,
            &[
                "get",
                key,
                "-o",
                out.to_str().context("output path")?,
                "--timeout",
                "6",
            ],
            Duration::from_secs(10).min(end.saturating_duration_since(Instant::now())),
        )?;
        let data = fs::read(out)?;
        ensure!(
            response
                .lines()
                .any(|l| l == format!("Contract {key}: {} bytes", data.len())),
            "unconfirmed GET on node-{node}"
        );
        Ok(data)
    }

    fn step(&mut self, step: &Step) -> Result<String> {
        if let Some(t) = step.traffic() {
            let status = runtime::fault(Fault::Apply(t))?;
            let effect = status
                .fault
                .filter(|e| e.installed)
                .context("traffic control missing")?;
            return Ok(effect.to_string());
        }
        match step {
            Step::Traffic {
                min_packets,
                min_drops,
            } => self.eventually(|_| {
                let effect = runtime::inspect()?
                    .fault
                    .filter(|e| e.installed)
                    .context("traffic fault unavailable")?;
                let c = effect
                    .counters
                    .as_ref()
                    .context("missing kernel counters")?;
                ensure!(
                    c.packets >= *min_packets && c.drops >= *min_drops,
                    "thresholds not met: {effect}"
                );
                Ok(effect.to_string())
            }),
            Step::Connected {} => self.eventually(|_| {
                let status = runtime::inspect()?;
                ensure!(status.status == "running", "network {}", status.status);
                Ok("connected diagnostic graph".into())
            }),
            Step::Wait { ms } => {
                let end = Instant::now() + Duration::from_millis((*ms).into());
                while Instant::now() < end {
                    self.check()?;
                    thread::sleep(
                        Duration::from_millis(100)
                            .min(end.saturating_duration_since(Instant::now())),
                    );
                }
                Ok(format!("waited {ms} ms"))
            }
            Step::Heal {} => {
                ensure!(
                    runtime::fault(Fault::Heal)?.fault.is_none(),
                    "fault remains"
                );
                Ok("traffic restored".into())
            }
            Step::Crash { node } => {
                let status = runtime::fault(Fault::Crash(*node))?;
                ensure!(
                    status
                        .nodes
                        .get(*node as usize - 1)
                        .is_some_and(|n| n.namespace_pid.is_none()),
                    "node-{node} still running"
                );
                Ok(format!("node-{node} exited"))
            }
            Step::Restart { node } => {
                let s = runtime::up(self.lab, self.timeout.as_secs(), true, Some(*node))?;
                ensure!(s.status == "running", "network degraded");
                Ok(format!("node-{node} rejoined"))
            }
            Step::Put {
                node,
                contract,
                code,
                state_hex,
                parameters_hex,
            } => {
                fs::write("initial.bin", hex::decode(state_hex)?)?;
                fs::write("parameters.bin", hex::decode(parameters_hex)?)?;
                let output = self.call(
                    *node,
                    &[
                        "put",
                        "--code",
                        code.to_str().context("WASM path")?,
                        "--parameters",
                        "parameters.bin",
                        "--timeout",
                        "12",
                        "contract",
                        "--state",
                        "initial.bin",
                    ],
                    Duration::from_secs(18),
                )?;
                let key = output
                    .lines()
                    .find_map(|l| l.strip_prefix("Publishing contract "))
                    .and_then(|s| s.split_whitespace().next())
                    .context("missing PUT identity")?;
                ensure!(
                    bs58::decode(key).into_vec()?.len() == 32,
                    "invalid PUT identity"
                );
                self.keys.insert(contract.clone(), key.to_owned());
                Ok(format!("node-{node} PUT {contract} {key}"))
            }
            Step::Update {
                node,
                contract,
                state_hex,
            } => {
                let key = self.keys.get(contract).context("unknown contract")?;
                fs::write("update.bin", hex::decode(state_hex)?)?;
                self.call(
                    *node,
                    &["update", key, "update.bin", "--as-state", "--timeout", "12"],
                    Duration::from_secs(18),
                )?;
                Ok(format!("node-{node} UPDATE {contract}"))
            }
            Step::Converge {
                nodes,
                contract,
                expected_hex,
            } => {
                let key = self.keys.get(contract).context("unknown contract")?;
                let expected = hex::decode(expected_hex)?;
                let mut mismatch = None;
                let result = self.eventually(|end| {
                    for &node in nodes {
                        let data = self.get(node, key, end)?;
                        if data != expected {
                            mismatch = Some((node, data.len()));
                            anyhow::bail!("GET returned different bytes");
                        }
                    }
                    Ok(format!(
                        "{contract}: {} bytes matched through nodes {nodes:?}",
                        expected.len()
                    ))
                });
                if let Some((node, len)) = mismatch {
                    result.with_context(|| {
                        format!("observed node-{node} state mismatch ({len} bytes)")
                    })
                } else {
                    result
                }
            }
            _ => unreachable!("traffic steps handled above"),
        }
    }
}
