use super::*;
use serde_json::{Value, json};

#[derive(Serialize, Debug)]
pub struct Phase {
    pub n: usize,
    pub median_ms: f64,
    pub range_ms: [u64; 2],
}
#[derive(Serialize, Debug, Default)]
pub struct Counts {
    pub planned: usize,
    pub attempted: usize,
    pub passed: usize,
    pub failed: usize,
    pub blocked: usize,
    pub timed_out: usize,
    pub canceled: usize,
    pub unstarted: usize,
    pub cleanup_failed: usize,
    pub samples: usize,
    pub phases: std::collections::BTreeMap<String, Phase>,
    pub median_ms: Option<f64>,
    pub range_ms: Option<[u64; 2]>,
    pub lines: Vec<usize>,
    pub reasons: std::collections::BTreeMap<String, usize>,
}
#[derive(Serialize)]
pub struct Summary {
    pub schema_version: u8,
    pub passed: bool,
    pub cases: std::collections::BTreeMap<String, Counts>,
    pub plan: Plan,
    pub binary: String,
    pub berth: String,
    pub platform: String,
    pub kernel: String,
    pub revision: Option<String>,
    pub dirty: Option<bool>,
    pub versions: BTreeSet<Vec<String>>,
    pub tool_digests: BTreeSet<std::collections::BTreeMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    digest: String,
    data: T,
}
fn decode<T: serde::de::DeserializeOwned + Serialize>(text: &str) -> Result<T> {
    let record: Envelope<T> = serde_json::from_str(text)?;
    ensure!(
        digest(&record.data)? == record.digest,
        "corrupt experiment evidence"
    );
    Ok(record.data)
}
fn read(root: &Path, name: &str) -> Result<String> {
    let p = root.join(name);
    let m = p.symlink_metadata()?;
    ensure!(m.is_file() && m.len() <= 1024 * 1024, "invalid {name}");
    Ok(fs::read_to_string(p)?)
}
pub fn report(root: &Path) -> Result<Summary> {
    let run: Run = decode(&read(root, "run.json")?)?;
    let p = &run.plan;
    let run_digest = digest(&run)?;
    ensure!(
        p.schema_version == 1
            && p.case_count == p.cases.len()
            && p.case_count > 0
            && usize::from(p.repetitions) * p.case_count <= MAX
            && p.repetitions > 0
            && p.order == schedule(&p.cases, p.repetitions, p.seed)
            && p.cases
                .iter()
                .all(|c| c.id == format!("n{}-h{}", c.nodes, c.hold_ms)),
        "invalid plan"
    );
    let records = read(root, "trials.jsonl")?;
    let mut trials = vec![];
    for (i, line) in records.lines().enumerate() {
        let t: Trial = decode(line).with_context(|| format!("invalid trial line {}", i + 1))?;
        ensure!(
            t.run_digest == run_digest && p.order.get(i).is_some_and(|s| s.id == t.id),
            "unexpected trial at line {}",
            i + 1
        );
        ensure!(
            t.status != "passed"
                || (t.cleanup
                    && t.drops_observed
                    && t.healed
                    && t.rejoined
                    && t.versions.len() == 2
                    && t.restart_ms.is_some()
                    && TOOLS.iter().all(|key| t.tools.contains_key(*key))
                    && t.startup_ms.is_some()
                    && t.shutdown_ms.is_some()
                    && t.exposure_ms.is_some()
                    && t.recovery_ms
                        .is_some_and(|v| p.limits.max_recovery_ms.is_none_or(|b| v <= b))),
            "invalid passing trial"
        );
        trials.push(t);
    }
    let mut cases = std::collections::BTreeMap::new();
    for (index, case) in p.cases.iter().enumerate() {
        let mut c = Counts {
            planned: p.repetitions as usize,
            ..Default::default()
        };
        let mut samples = vec![];
        let mut columns = std::collections::BTreeMap::<&str, Vec<u64>>::new();
        for (i, t) in trials
            .iter()
            .enumerate()
            .filter(|(i, _)| p.order[*i].case == index)
        {
            c.lines.push(i + 1);
            if t.status != "passed" {
                *c.reasons.entry(t.reason.clone()).or_default() += 1;
            }
            c.attempted += 1;
            c.cleanup_failed += usize::from(!t.cleanup);
            match t.status.as_str() {
                "passed" => c.passed += 1,
                "failed" => c.failed += 1,
                "blocked" => c.blocked += 1,
                "timed_out" => c.timed_out += 1,
                "canceled" => c.canceled += 1,
                _ => anyhow::bail!("unknown trial status"),
            }
            for (key, value) in [
                ("startup", t.startup_ms),
                ("exposure", t.exposure_ms),
                ("restart", t.restart_ms),
                ("shutdown", t.shutdown_ms),
            ] {
                if let Some(ms) = value {
                    columns.entry(key).or_default().push(ms);
                }
            }
            if let Some(ms) = t.recovery_ms {
                samples.push(ms);
            }
        }
        for (key, values) in columns {
            if let Some(stats) = crate::bench::stats(values) {
                c.phases.insert(
                    key.into(),
                    Phase {
                        n: stats.samples,
                        median_ms: stats.median,
                        range_ms: [stats.min, stats.max],
                    },
                );
            }
        }
        c.unstarted = c.planned - c.attempted;
        if let Some(stats) = crate::bench::stats(samples) {
            c.samples = stats.samples;
            c.median_ms = Some(stats.median);
            c.range_ms = Some([stats.min, stats.max]);
        }
        ensure!(cases.insert(case.id.clone(), c).is_none(), "duplicate case");
    }
    let tool_digests = trials.iter().map(|t| t.tools.clone()).collect();
    let versions = trials
        .into_iter()
        .map(|t| t.versions)
        .filter(|v| !v.is_empty())
        .collect();
    Ok(Summary {
        schema_version: 1,
        passed: cases
            .values()
            .all(|c| c.passed == c.planned && c.cleanup_failed == 0),
        cases,
        plan: run.plan,
        binary: run.binary,
        berth: run.berth,
        platform: run.platform,
        kernel: run.kernel,
        revision: run.revision,
        dirty: run.dirty,
        versions,
        tool_digests,
    })
}

pub fn compare(a: &Summary, b: &Summary) -> Value {
    let same = a.platform == b.platform
        && a.kernel == b.kernel
        && a.plan.metric == b.plan.metric
        && a.plan.step_timeout_seconds == b.plan.step_timeout_seconds
        && a.plan.limits.trial_seconds == b.plan.limits.trial_seconds
        && a.plan.limits.max_recovery_ms == b.plan.limits.max_recovery_ms
        && a.plan.scenario_digest == b.plan.scenario_digest;
    let mut rows = vec![];
    let mut valid = same;
    for id in a
        .cases
        .keys()
        .chain(b.cases.keys())
        .collect::<BTreeSet<_>>()
    {
        let (status, delta) = match (a.cases.get(id), b.cases.get(id)) {
            (None, _) => ("new", None),
            (_, None) => ("missing", None),
            (Some(x), Some(y)) => {
                let effective = |s: &Summary| {
                    s.plan
                        .cases
                        .iter()
                        .find(|c| &c.id == id)
                        .map(|c| c.effective_digest.clone())
                };
                if !same || effective(a) != effective(b) {
                    ("incompatible", None)
                } else if x.attempted < x.planned
                    || y.attempted < y.planned
                    || x.canceled + y.canceled + x.blocked + y.blocked > 0
                {
                    ("incomplete", None)
                } else if x.passed == x.planned && y.passed < y.planned {
                    ("regression", None)
                } else if x.passed < x.planned {
                    ("invalid_baseline", None)
                } else {
                    (
                        "comparable",
                        y.median_ms.zip(x.median_ms).map(|(y, x)| y - x),
                    )
                }
            }
        };
        valid &= status == "comparable";
        rows.push(json!({
            "case":id,"status":status,"delta_ms":delta,
            "before":a.cases.get(id),"after":b.cases.get(id)
        }));
    }
    let context = |s: &Summary| {
        json!({
            "berth":s.berth, "binary":s.binary, "versions":s.versions, "tools":s.tool_digests,
            "platform":s.platform, "kernel":s.kernel, "revision":s.revision, "dirty":s.dirty,
            "metric":s.plan.metric, "seed":s.plan.seed, "scenario":s.plan.scenario_digest,
            "limits":s.plan.limits, "step_timeout_seconds":s.plan.step_timeout_seconds,
            "repetitions":s.plan.repetitions
        })
    };
    json!({"schema_version":1,"passed":valid,"cases":rows,"baseline":context(a),"candidate":context(b)})
}
