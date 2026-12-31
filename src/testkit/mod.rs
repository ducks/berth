//! Run a scenario from a Rust test with [run]. Inspect [Report::passed]
//! before accepting the result, including when the subprocess exited nonzero.
mod execute;
use crate::{
    config::{Manifest, valid_name},
    fault::Traffic,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

/// Execute a separate Berth CLI, preserving the caller's cwd and signal handlers.
pub fn run(binary: &Path, manifest: &Path, scenario: &Path) -> Result<Report> {
    let result = Command::new(binary)
        .arg("--file")
        .arg(manifest)
        .arg("test")
        .arg(scenario)
        .arg("--json")
        .output()?;
    let report: Report = serde_json::from_slice(&result.stdout).with_context(|| {
        format!(
            "no scenario report: {}",
            String::from_utf8_lossy(&result.stderr)
        )
    })?;
    ensure!(
        report.schema_version == 1 && report.passed == result.status.success(),
        "inconsistent test report"
    );
    Ok(report)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub schema_version: u8,
    pub project: String,
    pub scenario: String,
    pub configured_nodes: u8,
    pub versions: Vec<String>,
    pub passed: bool,
    pub duration_ms: u64,
    pub steps: Vec<Outcome>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Outcome {
    pub index: usize,
    pub action: String,
    pub status: String,
    pub duration_ms: u64,
    pub detail: String,
}
impl Report {
    pub fn junit(&self) -> String {
        let mut xml = format!(
            r#"<testsuite name="{}" tests="{}" failures="{}" skipped="{}" time="{:.3}">"#,
            self.scenario,
            self.steps.len(),
            self.steps.iter().filter(|x| x.status == "failed").count(),
            self.steps.iter().filter(|x| x.status == "skipped").count(),
            self.duration_ms as f64 / 1000.
        );
        for s in &self.steps {
            xml.push_str(&format!(
                r#"<testcase classname="{}" name="{}-{}" time="{:.3}">"#,
                self.project,
                s.index,
                s.action,
                s.duration_ms as f64 / 1000.
            ));
            if s.status == "skipped" {
                xml.push_str("<skipped/>");
            } else {
                let tag = if s.status == "failed" {
                    "failure"
                } else {
                    "system-out"
                };
                let detail = s
                    .detail
                    .replace(char::is_control, " ")
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                xml.push_str(&format!("<{tag}>{detail}</{tag}>"));
            }
            xml.push_str("</testcase>");
        }
        xml + "</testsuite>"
    }
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    schema_version: u8,
    name: String,
    #[serde(default = "default_timeout")]
    timeout_seconds: u64,
    steps: Vec<Step>,
}
fn default_timeout() -> u64 {
    30
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Partition {
        group: Vec<u8>,
    },
    Delay {
        node: u8,
        ms: u16,
    },
    Loss {
        node: u8,
        percent: u8,
    },
    Traffic {
        #[serde(default)]
        min_drops: u64,
        #[serde(default)]
        min_packets: u64,
    },
    Heal {},
    Crash {
        node: u8,
    },
    Restart {
        node: u8,
    },
    Connected {},
    Wait {
        ms: u32,
    },
    Put {
        node: u8,
        contract: String,
        code: PathBuf,
        state_hex: String,
        #[serde(default)]
        parameters_hex: String,
    },
    Update {
        node: u8,
        contract: String,
        state_hex: String,
    },
    Converge {
        nodes: Vec<u8>,
        contract: String,
        expected_hex: String,
    },
}
impl Step {
    fn traffic(&self) -> Option<Traffic> {
        match self {
            Self::Partition { group } => Some(Traffic::Partition {
                group: group.clone(),
            }),
            Self::Delay { node, ms } => Some(Traffic::Delay {
                node: *node,
                ms: *ms,
            }),
            Self::Loss { node, percent } => Some(Traffic::Loss {
                node: *node,
                percent: *percent,
            }),
            _ => None,
        }
    }
}

impl Scenario {
    /// Only bind the verified partition/restart protocol. Extra peers
    /// join the complement of the partition and both full graph checks.
    pub(crate) fn recovery(&self, nodes: u8, hold_ms: u32) -> Result<(Self, Vec<u8>, u8, u64)> {
        let [
            Step::Partition { group },
            Step::Traffic { min_drops, .. },
            Step::Heal {},
            Step::Connected {},
            Step::Crash { node },
            Step::Restart { node: restart },
            Step::Connected {},
        ] = self.steps.as_slice()
        else {
            anyhow::bail!(
                "scenario must partition, verify drops, heal, probe, crash, restart and probe"
            )
        };
        ensure!(
            *min_drops > 0 && node == restart && *node <= nodes,
            "scenario needs positive min_drops and a valid restart peer for matrix.nodes"
        );
        self.steps[0].traffic().unwrap().validate(nodes)?;
        let mut bound = self.clone();
        bound.steps.insert(1, Step::Wait { ms: hold_ms });
        Ok((bound, group.clone(), *node, self.timeout_seconds))
    }

    pub(crate) fn drop_thresholds(&self) -> (u64, u64) {
        match self.steps.get(1) {
            Some(Step::Traffic {
                min_drops,
                min_packets,
            }) => (*min_drops, *min_packets),
            _ => (0, 0),
        }
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }
    pub(crate) fn smoke() -> Self {
        Self {
            schema_version: 1,
            name: "peer-restart".into(),
            timeout_seconds: default_timeout(),
            steps: vec![
                Step::Connected {},
                Step::Restart { node: 2 },
                Step::Connected {},
            ],
        }
    }

    pub(crate) fn actions(&self) -> Result<Vec<String>> {
        self.steps
            .iter()
            .map(|s| {
                Ok(serde_json::to_value(s)?["action"]
                    .as_str()
                    .context("step action")?
                    .to_owned())
            })
            .collect()
    }
    // Execute the same captured inputs that will be replayed, even if the
    // caller rebuilds or removes the original contract during the test.
    pub(crate) fn stage(&self, dir: &Path) -> Result<Self> {
        let mut copy = self.clone();
        for (i, step) in copy.steps.iter_mut().enumerate() {
            if let Step::Put { code, .. } = step {
                let target = PathBuf::from(format!("fixture-{i}.wasm"));
                // Cargo may hard-link build outputs. Copy the validated input
                // bytes to a fresh inode and validate the staged module again.
                fs::copy(code.as_path(), dir.join(&target))?;
                *code = target;
            }
        }
        fs::write(dir.join("scenario.toml"), toml::to_string(&copy)?)?;
        Ok(Self::load(&dir.join("scenario.toml"), &dir.join("network.toml"))?.0)
    }

    /// Validate the entire plan before creating any runtime resources.
    pub fn load(path: &Path, manifest: &Path) -> Result<(Self, Manifest)> {
        let mut lab = Manifest::load(manifest)?.network_only();
        lab.network.persistent = false;
        let root = manifest
            .canonicalize()?
            .parent()
            .context("manifest directory")?
            .to_owned();
        let mut text = String::new();
        let file = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
        ensure!(file.metadata()?.is_file(), "expected scenario file");
        file.take(1048577).read_to_string(&mut text)?;
        ensure!(text.len() <= 1048576, "scenario exceeds 1 MiB");
        let mut plan: Self = toml::from_str(&text).context("invalid scenario")?;
        ensure!(
            plan.schema_version == 1 && valid_name(&plan.name),
            "expected scenario schema_version 1 and a valid name"
        );
        ensure!(
            (1..=128).contains(&plan.steps.len()) && (1..=300).contains(&plan.timeout_seconds),
            "expected 1..128 steps and timeout_seconds 1..300"
        );
        let count = lab.network.nodes;
        let mut active = false;
        let mut crashed = None;
        let mut contracts = BTreeSet::new();
        for (i, step) in plan.steps.iter_mut().enumerate() {
            let live = |n: &u8| (1..=count).contains(n) && Some(*n) != crashed;
            let bytes = |s: &str| hex::decode(s).is_ok();
            let error = format!(
                "step {}: check node, contract reference, hex data and fault order",
                i + 1
            );
            if let Some(t) = step.traffic() {
                ensure!(!active, "step {}: heal before another traffic fault", i + 1);
                t.validate(count).with_context(|| error.clone())?;
                active = true;
                continue;
            }
            match step {
                Step::Traffic {
                    min_drops,
                    min_packets,
                } => ensure!(
                    active && (*min_drops > 0 || *min_packets > 0),
                    "step {} needs an active traffic fault and a positive threshold",
                    i + 1
                ),
                Step::Heal {} => {
                    ensure!(active, error);
                    active = false;
                }
                Step::Crash { node } => {
                    ensure!(crashed.is_none() && live(node), error);
                    crashed = Some(*node);
                }
                Step::Restart { node } => {
                    ensure!(
                        !active && (1..=count).contains(node) && crashed.is_none_or(|n| n == *node),
                        error
                    );
                    crashed = None;
                }
                Step::Connected {} => ensure!(crashed.is_none(), error),
                Step::Wait { ms } => ensure!((1..=60000).contains(ms), "wait requires 1..60000 ms"),
                Step::Put {
                    node,
                    contract,
                    code,
                    state_hex,
                    parameters_hex,
                } => {
                    ensure!(
                        live(node)
                            && valid_name(contract)
                            && contracts.insert(contract.clone())
                            && bytes(state_hex)
                            && bytes(parameters_hex),
                        error
                    );
                    ensure!(
                        code.is_relative()
                            && code
                                .components()
                                .all(|c| matches!(c, std::path::Component::Normal(_))),
                        "use a project-relative WASM path"
                    );
                    let full = root.join(&code);
                    ensure!(
                        full.canonicalize().with_context(|| format!(
                            "read {}. Build the fixture first",
                            full.display()
                        ))? == full
                            && full.extension().is_some_and(|x| x == "wasm")
                            && full.is_file()
                            && full.metadata()?.len() <= 16 * 1024 * 1024,
                        "expected a regular project WASM file up to 16 MiB"
                    );
                    let mut magic = [0; 8];
                    fs::File::open(&full)?.read_exact(&mut magic)?;
                    ensure!(&magic == b"\0asm\x01\0\0\0", "invalid WASM header");
                    *code = full;
                }
                Step::Update {
                    node,
                    contract,
                    state_hex,
                } => ensure!(
                    live(node) && contracts.contains(contract) && bytes(state_hex),
                    error
                ),
                Step::Converge {
                    nodes,
                    contract,
                    expected_hex,
                } => ensure!(
                    !nodes.is_empty()
                        && nodes.iter().all(live)
                        && nodes.iter().collect::<BTreeSet<_>>().len() == nodes.len()
                        && contracts.contains(contract)
                        && bytes(expected_hex),
                    error
                ),
                _ => unreachable!("traffic steps handled above"),
            }
        }
        Ok((plan, lab))
    }
}
