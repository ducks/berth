//! One interpretation of fdev observations for readiness and presentation.
use crate::freenet::Observation;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize, Debug, Default)]
pub struct Graph {
    pub connected: bool,
    pub components: Vec<Vec<String>>,
    pub adjacency: BTreeMap<String, BTreeSet<String>>,
    pub missing: BTreeSet<String>,
    pub unexpected: BTreeSet<String>,
    pub asymmetric: BTreeSet<(String, String)>,
    pub edges: BTreeSet<(String, String)>,
}
impl Graph {
    pub fn new(nodes: &[Observation]) -> Self {
        let mut g = Self::default();
        let mut ids = BTreeSet::new();
        let mut ports = BTreeSet::new();
        for n in nodes {
            let name = &n.name;
            if !ports.insert(n.udp) || g.adjacency.insert(name.clone(), BTreeSet::new()).is_some() {
                g.unexpected.insert(format!("{name}: duplicate node"));
            }
            if n.peers.is_none() || n.peer_id.is_none() || n.namespace_pid.is_none() {
                g.missing.insert(name.clone());
                continue;
            }
            if !ids.insert(&n.peer_id) {
                g.unexpected.insert(format!("{name}: duplicate identity"));
            }
            for &port in n.peers.iter().flatten() {
                let other = nodes.iter().find(|o| o.udp == port && port != n.udp);
                match other {
                    Some(o)
                        if o.peer_id.is_some() && o.peer_id.as_ref() == n.peer_ids.get(&port) =>
                    {
                        g.adjacency
                            .entry(name.clone())
                            .or_default()
                            .insert(o.name.clone());
                    }
                    Some(o) if o.peer_id.is_none() => {
                        g.missing.insert(o.name.clone());
                    }
                    _ => {
                        g.unexpected
                            .insert(format!("{name}: unknown or mismatched peer on UDP {port}"));
                    }
                }
            }
        }
        for (a, peers) in &g.adjacency {
            for b in peers {
                if !g.adjacency[b].contains(a) {
                    g.asymmetric.insert((a.clone(), b.clone()));
                } else if a < b {
                    g.edges.insert((a.clone(), b.clone()));
                }
            }
        }
        let mut unseen: BTreeSet<_> = g.adjacency.keys().cloned().collect();
        while let Some(first) = unseen.pop_first() {
            let mut part = vec![first];
            let mut i = 0;
            while i < part.len() {
                for b in &g.adjacency[&part[i]] {
                    if g.adjacency[b].contains(&part[i]) && unseen.remove(b) {
                        part.push(b.clone());
                    }
                }
                i += 1;
            }
            g.components.push(part);
        }
        g.connected = nodes.len() > 1
            && g.components.len() == 1
            && g.missing.is_empty()
            && g.unexpected.is_empty();
        g
    }

    pub fn diagram(&self, dot: bool) -> String {
        let mut s = String::from(if dot { "graph berth {\n" } else { "graph LR\n" });
        let mut names = BTreeMap::new();
        for (i, (name, peers)) in self.adjacency.iter().enumerate() {
            let suffix = if self.missing.contains(name) {
                " (missing)"
            } else if peers.is_empty() {
                " (isolated)"
            } else {
                ""
            };
            let label = format!("{name}{suffix}");
            let id = format!("n{i}");
            names.insert(name, id.clone());
            if dot {
                s += &format!("  {id} [label={:?}];\n", label);
            } else {
                let escaped: String = label
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || " -()".contains(c) {
                            c.to_string()
                        } else {
                            format!("#{};", c as u32)
                        }
                    })
                    .collect();
                s += &format!("  {id}[\"{escaped}\"]\n");
            }
        }
        for (a, b) in &self.edges {
            s += &format!(
                "  {} {} {}\n",
                names[a],
                if dot { "--" } else { "---" },
                names[b]
            );
        }
        if dot {
            s += "}\n";
        }
        s
    }
}
