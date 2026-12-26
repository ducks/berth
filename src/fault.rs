//! Controlled failures. Only the isolated supervisor owns this controller.
use crate::freenet::{self, Node};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{io::Write, time::Duration};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Traffic {
    Partition { group: Vec<u8> },
    Delay { node: u8, ms: u16 },
    Loss { node: u8, percent: u8 },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Fault {
    Apply(Traffic),
    Heal,
    Crash(u8),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Counters {
    pub packets: u64,
    pub drops: u64,
    pub backlog_packets: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Effect {
    pub traffic: Traffic,
    pub counters: Option<Counters>,
    pub installed: bool,
}
impl std::fmt::Display for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.traffic {
            Traffic::Partition { group } => write!(f, "Partition {group:?} vs rest")?,
            Traffic::Delay { node, ms } => write!(f, "node-{node} delay {ms}ms")?,
            Traffic::Loss { node, percent } => write!(f, "node-{node} loss {percent}%")?,
        }
        if !self.installed {
            return write!(f, " (incomplete, run berth heal)");
        }
        if let Some(c) = &self.counters {
            write!(
                f,
                " / {} sent, {} dropped, {} queued",
                c.packets, c.drops, c.backlog_packets
            )
        } else {
            write!(f, " / counters unavailable")
        }
    }
}
impl Traffic {
    pub fn validate(&self, count: u8) -> Result<()> {
        let valid = |i: &u8| (1..=count).contains(i);
        match self {
            Self::Partition { group } => {
                ensure!(
                    !group.is_empty()
                        && group.len() < count as usize
                        && group.iter().all(valid)
                        && group
                            .iter()
                            .enumerate()
                            .all(|(i, n)| !group[..i].contains(n)),
                    "partition requires a nonempty, unique, proper subset of nodes 1..={count}"
                );
            }
            Self::Delay { node, ms } => ensure!(
                valid(node) && (1..=5000).contains(ms),
                "delay needs a configured node and 1..=5000 ms"
            ),
            Self::Loss { node, percent } => ensure!(
                valid(node) && (1..=100).contains(percent),
                "loss needs a configured node and 1..=100 percent"
            ),
        }
        Ok(())
    }
    fn batch(&self, count: u8) -> Result<String> {
        self.validate(count)?;
        let (group, options) = match self {
            Self::Partition { group } => (group.clone(), "loss 100%".to_string()),
            Self::Delay { node, ms } => (vec![*node], format!("delay {ms}ms")),
            Self::Loss { node, percent } => (vec![*node], format!("loss {percent}%")),
        };
        let mut batch =
            format!("qdisc add dev lo parent b374:2 handle b375: netem limit 1000 {options}\n");
        for src in 1..=count {
            for dst in 1..=count {
                if group.contains(&src) != group.contains(&dst) {
                    batch.push_str(&format!("filter add dev lo parent b374: protocol ip pref 1 flower ip_proto udp src_port {} dst_port {} classid b374:2\n",freenet::udp(src),freenet::udp(dst)))
                }
            }
        }
        Ok(batch)
    }
}
fn tc(args: &[&str]) -> Result<String> {
    // No tc command is reachable from the CLI outside the worker context.
    ensure!(
        std::process::id() == 1,
        "traffic control requires private PID 1"
    );
    freenet::checked(
        freenet::program("tc")?.env_clear().args(args),
        Duration::from_secs(3),
    )
    .context(
        "private loopback tc failed. Check iproute2, sch_prio, sch_netem and cls_flower support",
    )
}

#[derive(Default)]
pub(crate) struct Controller(Option<Effect>);
impl Controller {
    fn counters() -> Result<Counters> {
        let output = tc(&["-s", "-j", "qdisc", "show", "dev", "lo"])?;
        let rows: Vec<serde_json::Value> = serde_json::from_str(&output)?;
        let q = rows
            .iter()
            .find(|q| q["kind"] == "netem" && q["handle"] == "b375:" && q["parent"] == "b374:2")
            .context("missing Berth netem queue")?;
        Ok(Counters {
            packets: q["packets"].as_u64().context("missing packets")?,
            drops: q["drops"].as_u64().context("missing drops")?,
            backlog_packets: q["qlen"].as_u64().context("missing qlen")?,
        })
    }
    pub fn observe(&self) -> Option<Effect> {
        let mut effect = self.0.clone()?;
        effect.counters = Self::counters().ok();
        Some(effect)
    }
    fn heal(&mut self) -> Result<()> {
        if self.0.is_some() {
            tc(&["qdisc", "del", "dev", "lo", "root", "handle", "b374:"])
                .context("could not remove private queue. Retry berth heal or restart the lab")?;
            self.0 = None;
        }
        Ok(())
    }
    pub fn apply(&mut self, action: &Fault, nodes: &mut [Node]) -> Result<()> {
        match action {
            Fault::Heal => self.heal(),
            Fault::Crash(i) => {
                let n = nodes
                    .iter_mut()
                    .find(|n| n.index == *i)
                    .context("unknown node")?;
                n.crash()
            }
            Fault::Apply(rule) => {
                ensure!(
                    self.0.is_none(),
                    "traffic fault already active. Run berth heal first"
                );
                let batch = rule.batch(nodes.len() as u8)?;
                let mut file = tempfile::NamedTempFile::new_in(".berth")?;
                file.write_all(batch.as_bytes())?;
                let path = file.path().to_str().context("non-UTF8 temporary path")?;
                // Exclusive add: never replace a pre-existing root. Unmatched
                // traffic maps to the unchanged first band, including API TCP.
                tc(&[
                    "qdisc", "add", "dev", "lo", "root", "handle", "b374:", "prio", "bands", "2",
                    "priomap", "0", "0", "0", "0", "0", "0", "0", "0", "0", "0", "0", "0", "0",
                    "0", "0", "0",
                ])?;
                self.0 = Some(Effect {
                    traffic: rule.clone(),
                    installed: false,
                    counters: None,
                });
                if let Err(e) = tc(&["-batch", path]).and_then(|_| Self::counters()) {
                    if let Err(clean) = self.heal() {
                        bail!("{e:#}. Rollback failed: {clean:#}")
                    }
                    return Err(e);
                }
                if let Some(effect) = &mut self.0 {
                    effect.installed = true
                }
                Ok(())
            }
        }
    }
}
#[test]
fn only_crossing_pairs() {
    let rule = Traffic::Partition { group: vec![1, 3] };
    let b = rule.batch(4).unwrap();
    assert_eq!(b.lines().count(), 9);
    for (a, z) in [(1, 2), (2, 1), (3, 4), (4, 3)] {
        assert!(b.contains(&format!("udp src_port 3100{a} dst_port 3100{z}")))
    }
    assert!(!b.contains("31001 dst_port 31003"));
    for group in [vec![], vec![1, 1], vec![0], vec![5], vec![1, 2, 3, 4]] {
        assert!(Traffic::Partition { group }.batch(4).is_err())
    }
    assert!(Traffic::Delay { node: 1, ms: 0 }.batch(2).is_err());
    assert!(
        Traffic::Loss {
            node: 1,
            percent: 101
        }
        .batch(2)
        .is_err()
    );
}
