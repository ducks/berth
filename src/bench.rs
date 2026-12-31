//! Bounded workload measurements over isolated scenario trials.
use crate::{
    config::{self, Manifest},
    runtime,
    testkit::{Report, Scenario},
};
use anyhow::{Context, Result, ensure};
use nix::sys::{
    resource::{UsageWho, getrusage},
    time::TimeValLike,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

type Map<T> = BTreeMap<String, T>;
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    pub samples: usize,
    pub min: u64,
    pub median: f64,
    pub p95: u64,
    pub max: u64,
}
pub(crate) fn stats(mut v: Vec<u64>) -> Option<Stats> {
    let n = v.len();
    if n == 0 {
        return None;
    }
    v.sort_unstable();
    Some(Stats {
        samples: n,
        min: v[0],
        median: (v[(n - 1) / 2] as f64 + v[n / 2] as f64) / 2.,
        p95: v[(95 * n).div_ceil(100) - 1],
        max: v[n - 1],
    })
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Budget {
    schema_version: u8,
    max: Map<u64>,
}
impl Budget {
    fn load(path: &Path, scenario: &Scenario) -> Result<Self> {
        let b: Self = toml::from_str(&read(path)?)?;
        ensure!(
            b.schema_version == 1 && !b.max.is_empty(),
            "expected budget schema_version 1 and nonempty [max]"
        );
        let actions = scenario.actions()?;
        for key in b.max.keys() {
            ensure!(
                matches!(
                    key.as_str(),
                    "total_ms"
                        | "startup_ms"
                        | "shutdown_ms"
                        | "child_cpu_ms"
                        | "ready_rss_bytes"
                        | "storage_bytes"
                ) || actions
                    .iter()
                    .enumerate()
                    .any(|(i, a)| key == &step_name(i + 1, a)),
                "unknown budget metric {key}"
            );
        }
        Ok(b)
    }
}
fn step_name(n: usize, action: &str) -> String {
    format!("step_{n}_{action}_ms")
}
fn read(path: &Path) -> Result<String> {
    let file = fs::File::open(path).with_context(|| format!("read {}", path.display()))?;
    ensure!(file.metadata()?.is_file(), "expected a regular file");
    let mut s = String::new();
    file.take(8_388_609).read_to_string(&mut s)?;
    ensure!(s.len() <= 8_388_608, "input exceeds 8 MiB");
    Ok(s)
}
fn cpu_us() -> Option<i64> {
    let u = getrusage(UsageWho::RUSAGE_CHILDREN).ok()?;
    Some(u.user_time().num_microseconds() + u.system_time().num_microseconds())
}
fn storage(dir: &Path, depth: u8) -> Result<u64> {
    ensure!(depth < 48, "deep node tree");
    let mut total = 0;
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        let m = p.symlink_metadata()?;
        if m.is_dir() {
            total += storage(&p, depth + 1)?;
        } else if m.is_file() {
            total += m.blocks() * 512;
        } else {
            anyhow::bail!("unexpected node file")
        }
    }
    Ok(total)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Sample {
    pub warmup: bool,
    pub values: Map<u64>,
    pub failure: Option<String>,
}
impl Sample {
    fn from_trial(r: &Report, warmup: bool) -> Self {
        let mut values = Map::from([("total_ms".into(), r.duration_ms)]);
        let mut failure = None;
        for s in &r.steps {
            if s.status == "failed" && failure.is_none() {
                failure = Some(format!("{}: {}", s.action, s.detail));
            }
            if s.status != "passed" {
                continue;
            }
            let key = match s.action.as_str() {
                "startup" | "shutdown" => format!("{}_ms", s.action),
                _ => step_name(s.index - 1, &s.action),
            };
            values.insert(key, s.duration_ms);
        }
        Self {
            warmup,
            values,
            failure,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(test, derive(Default))]
pub struct Benchmark {
    pub schema_version: u8,
    pub berth: String,
    pub platform: String,
    pub kernel: Option<String>,
    pub parallelism: Option<usize>,
    pub nodes: u8,
    pub scenario: String,
    pub workload: String,
    pub versions: Vec<String>,
    pub runs: u8,
    pub warmup: u8,
    pub samples: Vec<Sample>,
    pub metrics: Map<Stats>,
    pub limits: Map<u64>,
    pub median_delta: Map<f64>,
    pub errors: Vec<String>,
    pub passed: bool,
}
impl Benchmark {
    fn summarize(&mut self) {
        let mut columns: Map<Vec<u64>> = Map::new();
        for s in &self.samples {
            if s.warmup || s.failure.is_some() {
                continue;
            }
            for (key, v) in &s.values {
                columns.entry(key.clone()).or_default().push(*v);
            }
        }
        self.metrics = columns
            .into_iter()
            .filter_map(|(key, v)| Some((key, stats(v)?)))
            .collect();
        for (k, limit) in &self.limits {
            match self.metrics.get(k) {
                Some(stat) if stat.samples == usize::from(self.runs) => {
                    if stat.max > *limit {
                        self.errors
                            .push(format!("{k} maximum {} exceeds {limit}", stat.max));
                    }
                }
                _ => self
                    .errors
                    .push(format!("{k} unavailable for one or more runs")),
            }
        }
        self.passed = self.errors.is_empty()
            && self
                .metrics
                .get("total_ms")
                .is_some_and(|s| s.samples == usize::from(self.runs));
    }
}

pub struct Options {
    pub runs: u8,
    pub warmup: u8,
    pub budget: Option<PathBuf>,
    pub baseline: Option<PathBuf>,
}

fn fingerprint(root: &Path) -> Result<String> {
    let mut paths = fs::read_dir(root)?
        .map(|e| e.map(|e| e.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    let mut h = blake3::Hasher::new();
    for p in paths {
        h.update(p.file_name().context("fixture name")?.as_encoded_bytes());
        h.update(&[0]);
        let mut file = fs::File::open(p)?;
        h.update(&file.metadata()?.len().to_le_bytes());
        io::copy(&mut file, &mut h)?;
    }
    Ok(h.finalize().to_string())
}

/// Single-threaded CLI only. Each trial uses its own fresh cwd.
#[doc(hidden)]
pub fn measure(
    manifest: &Path,
    case: Option<&Path>,
    opts: Options,
    cancel: &AtomicBool,
) -> Result<Benchmark> {
    ensure!(
        (1..=30).contains(&opts.runs) && opts.warmup <= 5,
        "expected 1–30 runs and 0–5 warmups"
    );
    let (scenario, mut lab) = match case {
        Some(p) => Scenario::load(p, manifest)?,
        None => (Scenario::smoke(), Manifest::load(manifest)?.network_only()),
    };
    lab.network.persistent = false;
    let budget = opts
        .budget
        .as_deref()
        .map(|p| Budget::load(p, &scenario))
        .transpose()?
        .unwrap_or_default();
    let inputs = tempfile::tempdir()?;
    let dir = inputs.path().canonicalize()?;
    fs::write(dir.join("network.toml"), toml::to_string(&lab)?)?;
    let scenario = scenario.stage(&dir)?;
    let mut b = Benchmark {
        schema_version: 1,
        berth: env!("CARGO_PKG_VERSION").into(),
        platform: format!("{}-{}", env::consts::ARCH, env::consts::OS),
        kernel: fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|v| v.trim().into()),
        parallelism: std::thread::available_parallelism().ok().map(usize::from),
        nodes: lab.network.nodes,
        scenario: scenario.name().into(),
        workload: fingerprint(&dir)?,
        versions: vec![],
        runs: opts.runs,
        warmup: opts.warmup,
        samples: vec![],
        metrics: Map::new(),
        limits: budget.max,
        median_delta: Map::new(),
        errors: vec![],
        passed: false,
    };
    let baseline = opts
        .baseline
        .as_deref()
        .map(|path| -> Result<Benchmark> {
            let mut previous: Benchmark = serde_json::from_str(&read(path)?)?;
            ensure!(
                previous.passed
                    && (1..=30).contains(&previous.runs)
                    && previous.warmup <= 5
                    && previous.samples.len() == usize::from(previous.runs + previous.warmup)
                    && previous
                        .samples
                        .iter()
                        .enumerate()
                        .all(|(i, s)| s.failure.is_none()
                            && s.warmup == (i < usize::from(previous.warmup))),
                "invalid baseline samples"
            );
            let supplied = std::mem::take(&mut previous.metrics);
            previous.summarize();
            ensure!(
                previous.metrics == supplied,
                "baseline metrics do not match samples"
            );
            ensure!(
                previous.schema_version == 1
                    && previous.passed
                    && previous.workload == b.workload
                    && previous.nodes == b.nodes
                    && previous.platform == b.platform,
                "baseline must be a passing report for this platform and identical staged inputs"
            );
            Ok(previous)
        })
        .transpose()?;
    let cwd = env::current_dir()?;
    for i in 0..opts.runs + opts.warmup {
        if cancel.load(Ordering::Relaxed) {
            b.errors.push("benchmark interrupted".into());
            break;
        }
        let tmp = tempfile::Builder::new().prefix("berth-bench-").tempdir()?;
        env::set_current_dir(tmp.path())?;
        let cpu = cpu_us();
        let mut rss = None;
        let trial = scenario.observed(&lab, cancel, |s| rss = runtime::ready_rss(s).ok());
        let used = cpu
            .zip(cpu_us())
            .and_then(|(a, z)| u64::try_from(z - a).ok())
            .map(|us| us.div_ceil(1000));
        let disk = storage(Path::new(crate::state::NODES), 0).ok();
        env::set_current_dir(&cwd)?;
        tmp.close().context("remove benchmark lab")?;
        let report = trial?;
        let mut sample = Sample::from_trial(&report, i < opts.warmup);
        for (key, value) in [
            ("ready_rss_bytes", rss),
            ("child_cpu_ms", used),
            ("storage_bytes", disk),
        ] {
            if let Some(v) = value {
                sample.values.insert(key.into(), v);
            }
        }
        if b.versions.is_empty() {
            b.versions = report.versions;
        } else if report.passed && b.versions != report.versions {
            b.errors
                .push("runtime versions changed between trials".into());
        }
        if let Some(error) = &sample.failure {
            b.errors.push(format!("trial {}: {error}", i + 1));
        }
        b.samples.push(sample);
        if !b.errors.is_empty() {
            break;
        }
    }
    if cancel.load(Ordering::Relaxed) && b.errors.is_empty() {
        b.errors.push("benchmark interrupted".into());
    }
    b.summarize();
    if let Some(old) = baseline {
        if old.versions != b.versions {
            b.passed = false;
            b.errors.push("baseline runtime pair differs".into());
            return Ok(b);
        }
        for (k, v) in &b.metrics {
            if let Some(base) = old.metrics.get(k) {
                b.median_delta.insert(k.clone(), v.median - base.median);
            }
        }
    }
    Ok(b)
}

#[derive(Serialize)]
pub struct Matrix {
    pub schema_version: u8,
    pub passed: bool,
    pub cells: Vec<Cell>,
}
#[derive(Serialize)]
pub struct Cell {
    pub runtime: String,
    pub nodes: u8,
    pub versions: Vec<String>,
    pub passed: bool,
    pub error: Option<String>,
    pub duration_ms: Option<u64>,
}

fn smoke(path: Option<&Path>, nodes: u8, cancel: &AtomicBool) -> Result<Benchmark> {
    use nix::{
        sys::signal::{Signal, kill},
        unistd::Pid,
    };
    use wait_timeout::ChildExt;
    let root = tempfile::tempdir()?;
    let manifest = root.path().canonicalize()?.join("berth.toml");
    config::init(&manifest, Some("compatibility".into()), nodes)?;
    let mut cmd = Command::new(env::current_exe()?);
    if let Some(path) = path {
        use std::os::unix::fs::PermissionsExt;
        let dir = path.canonicalize().context("missing runtime directory")?;
        let isolated = root.path().canonicalize()?.join("bin");
        fs::create_dir(&isolated)?;
        for (exe, _, _) in crate::freenet::TOOLS {
            ensure!(
                dir.join(exe)
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0),
                "expected executable {exe} in selected runtime directory"
            );
            std::os::unix::fs::symlink(dir.join(exe), isolated.join(exe))?;
        }
        let path = env::var_os("PATH").context("missing PATH")?;
        cmd.env(
            "PATH",
            env::join_paths(std::iter::once(isolated).chain(env::split_paths(&path)))?,
        );
    }
    // A file avoids filling a pipe while the parent waits for cancellation.
    let output = root.path().join("report.json");
    let mut child = cmd
        .arg("--file")
        .arg(manifest)
        .args(["bench", "--runs", "1", "--json"])
        .stdin(std::process::Stdio::null())
        .stdout(fs::File::create(&output)?)
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let status = loop {
        if let Some(status) = child.wait_timeout(std::time::Duration::from_millis(100))? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) {
            // We alone reap this direct child. Let it finish trial cleanup.
            let _ = kill(Pid::from_raw(child.id() as i32), Signal::SIGTERM);
            break child.wait()?;
        }
    };
    let report: Benchmark = serde_json::from_reader(fs::File::open(output)?)
        .context("benchmark failed without a report")?;
    ensure!(
        report.passed == status.success() && report.nodes == nodes && report.schema_version == 1,
        "inconsistent compatibility result"
    );
    Ok(report)
}

/// Exercise each explicitly selected local tool pair in a separate process.
pub fn matrix(dirs: &[PathBuf], counts: &[u8], cancel: &AtomicBool) -> Result<Matrix> {
    ensure!(
        !counts.is_empty()
            && counts.iter().all(|n| (2..=16).contains(n))
            && counts.len() * dirs.len().max(1) <= 32,
        "expected up to 32 combinations of 2–16 nodes"
    );
    let mut cells = Vec::new();
    let mut pairs: Vec<_> = dirs.iter().map(|p| Some(p.as_path())).collect();
    if pairs.is_empty() {
        pairs.push(None);
    }
    for pair in pairs {
        for &nodes in counts {
            if cancel.load(Ordering::Relaxed) {
                return Ok(Matrix {
                    schema_version: 1,
                    passed: false,
                    cells,
                });
            }
            let mut cell = Cell {
                runtime: pair.map_or_else(|| "PATH".into(), |p| p.display().to_string()),
                nodes,
                passed: false,
                versions: vec![],
                error: None,
                duration_ms: None,
            };
            match smoke(pair, nodes, cancel) {
                Ok(b) => {
                    cell.versions = b.versions;
                    cell.passed = b.passed;
                    cell.error = b.errors.into_iter().next();
                    cell.duration_ms = b
                        .samples
                        .first()
                        .and_then(|s| s.values.get("total_ms").copied());
                }
                Err(e) => cell.error = Some(format!("{e:#}")),
            }
            if cancel.load(Ordering::Relaxed) {
                cell.passed = false;
                cell.error
                    .get_or_insert_with(|| "matrix interrupted".into());
            }
            cells.push(cell);
        }
    }
    Ok(Matrix {
        schema_version: 1,
        passed: cells.iter().all(|c| c.passed),
        cells,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_rank_and_median() {
        assert!(stats(vec![]).is_none());
        let single = stats(vec![7]).unwrap();
        assert_eq!(single.median, 7.);
        assert_eq!(single.p95, 7);
        assert_eq!(stats(vec![9, 1, 3]).unwrap().median, 3.);
        assert_eq!(
            stats((1..=20).rev().collect()).unwrap(),
            Stats {
                samples: 20,
                min: 1,
                median: 10.5,
                p95: 19,
                max: 20
            }
        );
    }
    #[test]
    fn budget_requires_every_measured_observation_and_accepts_equality() {
        let sample = |warmup, rss| Sample {
            warmup,
            values: Map::from([("total_ms".into(), 1), ("ready_rss_bytes".into(), rss)]),
            failure: None,
        };
        let mut report = Benchmark {
            runs: 2,
            warmup: 1,
            samples: vec![sample(true, 100), sample(false, 10), sample(false, 8)],
            limits: Map::from([("ready_rss_bytes".into(), 10)]),
            ..Default::default()
        };
        report.summarize();
        assert!(report.passed);
        report.samples[2].values.remove("ready_rss_bytes");
        report.summarize();
        assert!(!report.passed);
        assert_eq!(report.metrics["ready_rss_bytes"].samples, 1);
        assert!(report.errors[0].contains("unavailable"));
    }

    #[test]
    fn workload_hash_covers_names_and_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a");
        fs::write(&p, "first").unwrap();
        let hash = fingerprint(dir.path()).unwrap();
        fs::write(&p, "other").unwrap();
        assert_ne!(hash, fingerprint(dir.path()).unwrap());
        fs::write(&p, "first").unwrap();
        fs::rename(&p, dir.path().join("b")).unwrap();
        assert_ne!(hash, fingerprint(dir.path()).unwrap());
    }
}
