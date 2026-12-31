use super::*;
use crate::{freenet, testkit::Report};
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use std::{
    env,
    fs::File,
    io::Write,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .env_clear()
        .env("PATH", env::var_os("PATH")?)
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
        .args(args)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn evidence(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(&serde_json::json!({"digest":digest(value)?,"data":value}))?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub fn run(work: Work, out: &Path, cancel: &AtomicBool) -> Result<Summary> {
    let exe = env::current_exe()?;
    let run = Run {
        plan: work.plan,
        berth: env!("CARGO_PKG_VERSION").into(),
        platform: format!("{}-{}", env::consts::ARCH, env::consts::OS),
        kernel: fs::read_to_string("/proc/sys/kernel/osrelease")?
            .trim()
            .to_owned(),
        revision: git(&["rev-parse", "HEAD"])
            .filter(|s| s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit())),
        dirty: git(&["status", "--porcelain"]).map(|s| !s.is_empty()),
        binary: blake3::hash(&fs::read(&exe)?).to_hex().to_string(),
    };
    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::DirBuilder::new()
        .mode(0o700)
        .create(out)
        .context("choose a new output directory")?;
    fs::write(out.join("run.json"), evidence(&run)?)?;
    let run_digest = digest(&run)?;
    let mut log = File::create_new(out.join("trials.jsonl"))?;
    for slot in &run.plan.order {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut lab = work.lab.clone();
        lab.network.nodes = run.plan.cases[slot.case].nodes;
        let mut t = Trial {
            id: slot.id.clone(),
            run_digest: run_digest.clone(),
            status: "failed".into(),
            reason: "setup".into(),
            ..Default::default()
        };
        let started = Instant::now();
        let tmp = tempfile::Builder::new()
            .prefix("berth-experiment-")
            .tempdir()?;
        let result = execute(
            &mut t,
            tmp.path(),
            &lab,
            &work.scenarios[slot.case],
            &run.plan.limits,
            cancel,
        );
        let removed = tmp.close().is_ok();
        t.elapsed_ms = started.elapsed().as_millis() as u64;
        if result.is_err() {
            t.status = "failed".into();
        }
        t.cleanup &= removed;
        if !t.cleanup {
            t.status = "failed".into();
            t.reason = "cleanup_unconfirmed".into();
        }
        log.write_all(&evidence(&t)?)?;
        log.sync_data()?;
        if !t.cleanup || t.status == "canceled" {
            break;
        }
    }
    let summary = report(out)?;
    fs::write(
        out.join("summary.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    Ok(summary)
}

fn execute(
    t: &mut Trial,
    root: &Path,
    lab: &Manifest,
    scenario: &Scenario,
    limits: &Limits,
    cancel: &AtomicBool,
) -> Result<()> {
    t.cleanup = true;
    let root = root.canonicalize()?;
    let bin = root.join("bin");
    fs::create_dir(&bin)?;
    for name in TOOLS {
        let path =
            freenet::program(name).and_then(|cmd| Ok(Path::new(cmd.get_program()).canonicalize()?));
        let Ok(path) = path else {
            t.status = "blocked".into();
            t.reason = format!("missing_{name}");
            return Ok(());
        };
        if path.metadata()?.permissions().mode() & 0o111 == 0 {
            t.status = "blocked".into();
            t.reason = format!("not_executable_{name}");
            return Ok(());
        }
        let mut hash = blake3::Hasher::new();
        std::io::copy(&mut File::open(&path)?, &mut hash)?;
        t.tools
            .insert(name.into(), hash.finalize().to_hex().to_string());
        symlink(path, bin.join(name))?;
    }
    fs::write(root.join("berth.toml"), toml::to_string(lab)?)?;
    fs::write(root.join("scenario.toml"), toml::to_string(scenario)?)?;
    let output = root.join("trial.json");
    let mut cmd = Command::new(env::current_exe()?);
    cmd.current_dir(&root)
        .env_clear()
        .env("PATH", bin)
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .args(["test", "scenario.toml", "--json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(File::create(&output)?);
    if cancel.load(Ordering::Relaxed) {
        t.status = "canceled".into();
        t.reason = "canceled".into();
        return Ok(());
    }
    let mut child = cmd.spawn()?;
    t.cleanup = false;
    let deadline = Instant::now() + Duration::from_secs(limits.trial_seconds);
    let mut interrupted = None;
    let exit = loop {
        let status = child.wait_timeout(Duration::from_millis(50))?;
        if let Some(status) = status {
            if cancel.load(Ordering::Relaxed) {
                interrupted = Some("canceled");
            } else if Instant::now() >= deadline {
                interrupted = Some("timed_out");
            }
            break status;
        }
        if cancel.load(Ordering::Relaxed) || Instant::now() >= deadline {
            interrupted = Some(if cancel.load(Ordering::Relaxed) {
                "canceled"
            } else {
                "timed_out"
            });
            // Only this owner reaps the child. Allow the trial to heal and verify shutdown.
            let _ = kill(Pid::from_raw(child.id() as i32), Signal::SIGTERM);
            // The test CLI normally exits after the current bounded operation.
            // If it stalls, losing its scope pipe still tears down PID 1.
            if let Some(status) = child.wait_timeout(Duration::from_secs(360))? {
                break status;
            }
            child.kill()?;
            child.wait()?;
            anyhow::bail!("trial did not drain");
        }
    };
    ensure!(output.metadata()?.len() <= 1024 * 1024, "oversized trial");
    let r: Report = serde_json::from_reader(File::open(output)?)?;
    ensure!(
        r.schema_version == 1
            && r.passed == exit.success()
            && r.configured_nodes == lab.network.nodes,
        "inconsistent trial"
    );
    collect(t, r, limits, interrupted)
}

fn collect(t: &mut Trial, r: Report, limits: &Limits, interrupted: Option<&str>) -> Result<()> {
    let steps = r.steps;
    let expected = [
        "startup",
        "partition",
        "wait",
        "traffic",
        "heal",
        "connected",
        "crash",
        "restart",
        "connected",
        "shutdown",
    ];
    ensure!(
        steps.len() == expected.len() && steps.iter().zip(expected).all(|(s, a)| s.action == a),
        "unexpected trial actions"
    );
    let ms = |i: usize| (steps[i].status == "passed").then_some(steps[i].duration_ms);
    t.versions = r.versions;
    t.startup_ms = ms(0);
    t.drops_observed = ms(3).is_some();
    t.healed = ms(4).is_some();
    if t.healed {
        t.exposure_ms = Some(steps[2..=4].iter().map(|s| s.duration_ms).sum());
    }
    t.recovery_ms = ms(5);
    t.restart_ms = ms(7);
    t.rejoined = ms(8).is_some();
    t.shutdown_ms = ms(9);
    t.cleanup = t.shutdown_ms.is_some();
    if let Some(reason) = interrupted {
        t.status = reason.into();
        t.reason = reason.into();
    } else if let Some(s) = steps.iter().find(|s| s.status == "failed") {
        t.status = if s.detail.contains("timed out") || s.detail.contains("deadline") {
            "timed_out"
        } else if s.action == "startup" {
            "blocked"
        } else {
            "failed"
        }
        .into();
        t.reason = format!("step_{}_{}", s.index, s.action);
    } else if limits
        .max_recovery_ms
        .is_some_and(|limit| t.recovery_ms.is_none_or(|v| v > limit))
    {
        t.reason = "recovery_budget".into();
    } else if r.passed && steps.iter().all(|s| s.status == "passed") {
        t.status = "passed".into();
        t.reason = "ok".into();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::Outcome;

    // Inject elapsed values instead of sampling the wall clock.
    fn simulated(ms: u64, interrupted: Option<&str>) -> Trial {
        let steps = [
            "startup",
            "partition",
            "wait",
            "traffic",
            "heal",
            "connected",
            "crash",
            "restart",
            "connected",
            "shutdown",
        ]
        .iter()
        .enumerate()
        .map(|(i, a)| Outcome {
            index: i + 1,
            action: (*a).into(),
            status: "passed".into(),
            duration_ms: ms,
            detail: "PRIVATE_CANARY".into(),
        })
        .collect();
        let report = Report {
            schema_version: 1,
            project: "synthetic".into(),
            scenario: "synthetic".into(),
            configured_nodes: 5,
            versions: vec!["test".into(), "test".into()],
            passed: true,
            duration_ms: 10 * ms,
            steps,
        };
        let mut t = Trial {
            status: "failed".into(),
            tools: TOOLS.map(|k| (k.to_string(), "synthetic".into())).into(),
            ..Default::default()
        };
        let limits = Limits {
            max_trials: 4,
            parallelism: 1,
            trial_seconds: 60,
            max_recovery_ms: Some(10),
        };
        collect(&mut t, report, &limits, interrupted).unwrap();
        assert!(
            !String::from_utf8(evidence(&t).unwrap())
                .unwrap()
                .contains("CANARY")
        );
        t
    }

    #[test]
    fn gate_and_interruption() {
        assert_eq!(simulated(10, None).status, "passed");
        assert_eq!(simulated(11, None).reason, "recovery_budget");
        for status in ["timed_out", "canceled"] {
            assert_eq!(simulated(0, Some(status)).status, status);
        }
    }

    #[test]
    fn persisted_comparison_handles_zero_and_incompatible_evidence() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut work = plan(Path::new("examples/distributed/experiment.toml"), None).unwrap();
        work.plan.limits.max_recovery_ms = Some(10);
        let run = Run {
            plan: work.plan,
            berth: "test".into(),
            platform: "test".into(),
            kernel: "test".into(),
            revision: None,
            dirty: None,
            binary: "test".into(),
        };
        fs::write(root.join("run.json"), evidence(&run).unwrap()).unwrap();
        let sample = |ms| {
            let mut bytes = vec![];
            for slot in &run.plan.order {
                let mut t = simulated(ms, None);
                t.id.clone_from(&slot.id);
                t.run_digest = digest(&run).unwrap();
                bytes.extend(evidence(&t).unwrap());
            }
            fs::write(root.join("trials.jsonl"), bytes).unwrap();
            report(root).unwrap()
        };
        let a = sample(0);
        let mut b = sample(10);
        b.berth = "candidate".into();
        assert_eq!(compare(&a, &b)["cases"][0]["delta_ms"], 10.);
        assert_eq!(compare(&a, &sample(11))["cases"][0]["status"], "regression");
        b.kernel = "other".into();
        assert_eq!(compare(&a, &b)["cases"][0]["status"], "incompatible");
    }
}
