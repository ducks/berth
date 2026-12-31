//! Typed, sequential recovery experiments over the existing test command.
mod execute;
mod report;
use crate::{
    config::{self, Manifest},
    testkit::Scenario,
};
use anyhow::{Context, Result, ensure};
pub use execute::run;
pub use report::{Summary, compare, report};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Component, Path, PathBuf},
};

const TOOLS: [&str; 6] = ["setsid", "unshare", "ip", "tc", "freenet", "fdev"];
const METRIC: &str = "v1: first reciprocal graph probe after confirmed heal, milliseconds";
const MAX: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    schema_version: u8,
    experiment: Experiment,
    matrix: Matrix,
    limits: Limits,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Experiment {
    name: String,
    scenario: PathBuf,
    repetitions: u8,
    seed: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Matrix {
    nodes: Vec<u8>,
    partition_duration: Vec<String>,
}
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    max_trials: u8,
    parallelism: u8,
    pub trial_seconds: u64,
    pub max_recovery_ms: Option<u64>,
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub nodes: u8,
    pub hold_ms: u32,
    pub group: Vec<u8>,
    pub complement: Vec<u8>,
    pub restart: u8,
    pub effective_digest: String,
}
#[derive(Deserialize, Serialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub id: String,
    pub case: usize,
}
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub schema_version: u8,
    pub name: String,
    pub scenario_digest: String,
    pub metric: String,
    pub manifest_digest: String,
    pub min_drops: u64,
    pub min_packets: u64,
    pub repetitions: u8,
    pub seed: u64,
    pub limits: Limits,
    pub step_timeout_seconds: u64,
    pub case_count: usize,
    pub cases: Vec<Case>,
    pub order: Vec<Slot>,
    pub tools: Vec<String>,
    pub assertions: Vec<String>,
    pub output_policy: String,
    pub helpers: Vec<String>,
    pub scheduling_budget_seconds: u64,
}
pub struct Work {
    pub(crate) plan: Plan,
    lab: Manifest,
    scenarios: Vec<Scenario>,
}

impl Work {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }
}

fn digest(value: &impl Serialize) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(value)?)
        .to_hex()
        .to_string())
}
impl Plan {
    pub fn fingerprint(&self) -> Result<String> {
        digest(self)
    }
}
fn duration(s: &str) -> Result<u32> {
    let (n, factor) = if let Some(n) = s.strip_suffix("ms") {
        (n, 1)
    } else {
        (
            s.strip_suffix('s')
                .context("matrix.partition_duration needs ms or s")?,
            1000,
        )
    };
    ensure!(
        n.bytes().all(|c| c.is_ascii_digit()),
        "matrix.partition_duration requires whole units"
    );
    n.parse::<u32>()
        .ok()
        .and_then(|v| v.checked_mul(factor))
        .filter(|v| (1..=60000).contains(v))
        .context("matrix.partition_duration must be 1ms..60s")
}
fn schedule(cases: &[Case], repetitions: u8, seed: u64) -> Vec<Slot> {
    let mut slots = Vec::new();
    for (case, c) in cases.iter().enumerate() {
        for r in 1..=repetitions {
            slots.push(Slot {
                id: format!("{}-r{r}", c.id),
                case,
            });
        }
    }
    slots.sort_by_cached_key(|s| *blake3::hash(format!("{seed}/{}", s.id).as_bytes()).as_bytes());
    slots
}

pub fn plan(file: &Path, manifest: Option<&Path>) -> Result<Work> {
    build(file, manifest).with_context(|| format!("experiment {}", file.display()))
}
fn build(file: &Path, manifest: Option<&Path>) -> Result<Work> {
    let file = file.canonicalize()?;
    ensure!(
        file.is_file() && file.metadata()?.len() <= 65536,
        "expected a regular experiment file up to 64 KiB"
    );
    let spec: Spec = toml::from_str(&fs::read_to_string(&file)?)?;
    let x = spec.experiment;
    let limits = spec.limits;
    ensure!(
        spec.schema_version == 1 && config::valid_name(&x.name),
        "use schema_version 1 and a valid experiment.name"
    );
    ensure!(
        limits.parallelism == 1 && (1..=MAX).contains(&usize::from(limits.max_trials)),
        "limits.parallelism must be 1 and max_trials 1..64"
    );
    ensure!(
        (1..=900).contains(&limits.trial_seconds),
        "limits.trial_seconds must be 1..900"
    );
    let mut nodes = spec.matrix.nodes;
    let mut times = spec
        .matrix
        .partition_duration
        .iter()
        .map(|s| duration(s))
        .collect::<Result<Vec<_>>>()?;
    let count = nodes
        .len()
        .checked_mul(times.len())
        .and_then(|v| v.checked_mul(usize::from(x.repetitions)))
        .context("matrix product overflow")?;
    ensure!(
        count > 0 && count <= usize::from(limits.max_trials),
        "matrix axes and repetitions must be nonempty and product <= limits.max_trials"
    );
    nodes.sort_unstable();
    times.sort_unstable();
    ensure!(
        nodes.iter().all(|n| (2..=16).contains(n)) && nodes.windows(2).all(|w| w[0] != w[1]),
        "matrix.nodes must be unique, 2..16"
    );
    ensure!(
        times.windows(2).all(|w| w[0] != w[1]),
        "duplicate effective matrix.partition_duration"
    );
    ensure!(
        u64::from(*times.last().unwrap()) < limits.trial_seconds * 1000,
        "limits.trial_seconds must exceed partition_duration"
    );
    let root = file.parent().context("experiment parent")?;
    ensure!(
        x.scenario
            .components()
            .all(|c| matches!(c, Component::Normal(_))),
        "experiment.scenario must stay below experiment directory"
    );
    let path = root.join(x.scenario);
    ensure!(
        path.canonicalize().context("check experiment.scenario")? == path && path.is_file(),
        "experiment.scenario must be a regular file without symlinks"
    );
    let manifest = match manifest {
        Some(p) => p.canonicalize()?,
        None => config::discover(root, None)?,
    };
    let (scenario, lab) = Scenario::load(&path, &manifest).context("experiment.scenario")?;
    let mut cases = vec![];
    let mut scenarios = vec![];
    let mut step_timeout_seconds = 0;
    for n in nodes {
        for &ms in &times {
            let (bound, group, restart, timeout) = scenario
                .recovery(n, ms)
                .context("check matrix.nodes against scenario peers")?;
            step_timeout_seconds = timeout;
            let complement = (1..=n).filter(|i| !group.contains(i)).collect();
            let effective_digest = digest(&(n, &bound))?;
            cases.push(Case {
                id: format!("n{n}-h{ms}"),
                nodes: n,
                hold_ms: ms,
                group,
                complement,
                restart,
                effective_digest,
            });
            scenarios.push(bound);
        }
    }
    ensure!(
        limits
            .max_recovery_ms
            .is_none_or(|b| b <= 1000 * step_timeout_seconds.min(limits.trial_seconds)),
        "limits.max_recovery_ms exceeds step or trial deadline"
    );
    let order = schedule(&cases, x.repetitions, x.seed);
    let (min_drops, min_packets) = scenario.drop_thresholds();
    let output_policy = "Sanitized metrics only. No captures. Cancellation drain and cleanup may extend elapsed time.";
    let plan = Plan {
        schema_version: 1,
        name: x.name,
        scenario_digest: digest(&scenario)?,
        manifest_digest: digest(&lab)?,
        min_drops,
        min_packets,
        metric: METRIC.into(),
        repetitions: x.repetitions,
        seed: x.seed,
        scheduling_budget_seconds: count as u64 * limits.trial_seconds,
        limits,
        step_timeout_seconds,
        case_count: cases.len(),
        cases,
        order,
        tools: TOOLS.map(String::from).to_vec(),
        helpers: vec![],
        assertions: [
            "kernel drops",
            "heal",
            "connected",
            "crash",
            "restart",
            "connected",
            "cleanup",
        ]
        .map(String::from)
        .to_vec(),
        output_policy: output_policy.into(),
    };
    Ok(Work {
        plan,
        lab,
        scenarios,
    })
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Run {
    plan: Plan,
    berth: String,
    platform: String,
    kernel: String,
    revision: Option<String>,
    dirty: Option<bool>,
    binary: String,
}
#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
struct Trial {
    id: String,
    run_digest: String,
    status: String,
    reason: String,
    cleanup: bool,
    versions: Vec<String>,
    startup_ms: Option<u64>,
    exposure_ms: Option<u64>,
    restart_ms: Option<u64>,
    tools: std::collections::BTreeMap<String, String>,
    recovery_ms: Option<u64>,
    shutdown_ms: Option<u64>,
    elapsed_ms: u64,
    drops_observed: bool,
    healed: bool,
    rejoined: bool,
}
