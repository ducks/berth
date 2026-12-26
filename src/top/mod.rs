//! Read-only projection. No command dispatch, trust prompts or lifecycle locks.
mod log;
mod terminal;
mod view;
use crate::{
    apps::{
        activity::{self, Attempt, Phase},
        build, deploy,
    },
    config::Manifest,
    freenet,
    graph::Graph,
    runtime, state,
};
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File, OpenOptions},
    io::{IsTerminal, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn directory(path: &Path) -> Result<bool> {
    let mut cur = PathBuf::new();
    for part in path {
        cur.push(part);
        let m = match cur.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            m => m?,
        };
        ensure!(
            m.is_dir()
                && m.uid() == nix::unistd::geteuid().as_raw()
                && (cur != Path::new(state::ROOT) || m.mode() & 0o077 == 0),
            "unsafe state directory"
        );
    }
    Ok(true)
}
fn open(path: &Path) -> Result<Option<File>> {
    if !directory(path.parent().context("missing directory")?)? {
        return Ok(None);
    }
    state::regular(path)?;
    match OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)
    {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        f => Ok(Some(f?)),
    }
}
fn record<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let Some(f) = open(path)? else {
        return Ok(None);
    };
    ensure!(f.metadata()?.len() <= 262144, "large record");
    Ok(Some(serde_json::from_reader(f.take(262145))?))
}
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Serialize, Default)]
struct Snapshot {
    fault: Option<crate::fault::Effect>,
    schema_version: u8,
    project: String,
    project_id: String,
    configured_nodes: u8,
    sampled_at_ms: u64,
    duration_ms: u64,
    state: &'static str,
    generation: Option<String>,
    connected: Option<bool>,
    reciprocal: Vec<(String, String)>,
    one_sided: Vec<(String, String)>,
    unmatched: usize,
    nodes: Vec<Node>,
    applications: Vec<App>,
    events: Vec<Event>,
    dropped_events: u64,
    skipped_bytes: u64,
    sources: BTreeMap<String, &'static str>,
}
#[derive(Serialize, Default)]
struct Node {
    name: String,
    role: &'static str,
    process: &'static str,
    responsive: Option<bool>,
    peer_id: Option<String>,
    reported: Option<usize>,
    neighbors: Option<Vec<String>>,
    observed_at_ms: Option<u64>,
    age_ms: Option<u64>,
    error: Option<&'static str>,
    #[serde(skip)]
    pid: Option<u32>,
}
#[derive(Serialize, Default)]
struct App {
    name: String,
    built: Option<String>,
    incomplete: Option<bool>,
    build: Option<Attempt>,
    deploy: Option<Attempt>,
    deployed: Option<Publication>,
    pending: Option<Publication>,
    preview_listener: Option<bool>,
    available: Option<bool>,
}
#[derive(Serialize)]
struct Publication {
    key: String,
    revision: String,
    mode: String,
    browser_location: Option<&'static str>,
    writer: String,
    reader: Option<String>,
    verified_at_s: Option<u64>,
}
#[derive(Serialize, Clone)]
struct Event {
    id: String,
    time_ms: u64,
    source: String,
    severity: &'static str,
    description: String,
}

fn publication(name: &str, pending: bool) -> Result<Option<Publication>> {
    let Some(d) = record::<deploy::Deployment>(&deploy::record(name, pending))? else {
        return Ok(None);
    };
    let secret = freenet::home(1).join("data/secrets/transport_keypair");
    ensure!(
        open(&secret)?
            .context("missing identity")?
            .metadata()?
            .len()
            == 64
            && d.version == 1
            && d.gateway == freenet::gateway()?
            && d.build.app == name
            && d.build.version == 1
            && d.build.revision == build::hash(serde_json::to_vec(&d.build.files)?)
            && d.key.len() <= 44
            && bs58::decode(&d.key).into_vec()?.len() == 32
            && matches!(
                d.kind.as_str(),
                "local-preview" | "web-container" | "contract"
            )
            && d.writer == "node-2"
            && matches!(d.reader.as_str(), "node-1" | "node-3")
            && (pending || d.verified_at > 0),
        "invalid journal"
    );
    Ok(Some(Publication {
        key: d.key,
        revision: d.build.revision,
        browser_location: match d.kind.as_str() {
            "local-preview" => Some("host"),
            "web-container" => Some("lab"),
            _ => None,
        },
        mode: d.kind,
        writer: d.writer,
        reader: (!pending).then_some(d.reader),
        verified_at_s: (!pending).then_some(d.verified_at),
    }))
}
fn index(name: &str) -> Result<Option<String>> {
    let Some(b) = record::<build::Build>(&build::Build::index(name))? else {
        return Ok(None);
    };
    ensure!(
        b.version == 1 && b.app == name && b.revision == build::hash(serde_json::to_vec(&b.files)?),
        "invalid index"
    );
    Ok(Some(b.revision))
}
fn attempt_label(a: &Attempt) -> String {
    let mut label = format!("{:?} {:?}", a.phase, a.result);
    if let Some(reason) = a.reason {
        label.push_str(&format!(" · {}", reason.label()))
    }
    if let Some(code) = a.exit_code {
        label.push_str(&format!(" (exit {code})"))
    }
    label
}
impl Snapshot {
    fn source<T: Default>(&mut self, name: &str, result: Result<T>) -> T {
        self.sources
            .insert(name.into(), if result.is_ok() { "ok" } else { "failed" });
        result.unwrap_or_default()
    }
    fn applications(
        &mut self,
        m: &Manifest,
        s: Option<&runtime::Status>,
        safe: bool,
        cancel: &AtomicBool,
    ) {
        let history = if safe {
            self.source(
                "activity",
                directory(Path::new(build::ROOT)).and_then(|_| activity::history()),
            )
        } else {
            activity::History::default()
        };
        self.dropped_events = self.dropped_events.saturating_add(history.dropped);
        for name in m.applications.keys() {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut row = App {
                name: name.clone(),
                preview_listener: s.map(|x| x.previews.contains_key(name)),
                ..Default::default()
            };
            if safe {
                row.built = self.source(&format!("{name}/index"), index(name));
                row.incomplete = self.source(
                    &format!("{name}/marker"),
                    open(&build::incomplete(name)).map(|v| Some(v.is_some())),
                );
                row.deployed = self.source(&format!("{name}/journal"), publication(name, false));
                row.pending = self.source(&format!("{name}/pending"), publication(name, true));
            }
            for a in history.attempts.iter().filter(|a| {
                a.app == *name && (a.generation.is_none() || a.generation == self.generation)
            }) {
                if a.revision.as_deref().is_some_and(|r| !digest(r)) {
                    self.sources.insert("activity".into(), "failed");
                    continue;
                }
                self.events.push(Event {
                    id: format!("job-{}", a.id),
                    time_ms: a.finished_ms.unwrap_or(a.started_ms),
                    source: name.clone(),
                    severity: if a.result == activity::Outcome::Failed {
                        "error"
                    } else {
                        "info"
                    },
                    description: attempt_label(a),
                });
                match a.phase {
                    Phase::Build => row.build = Some(a.clone()),
                    Phase::Deploy => row.deploy = Some(a.clone()),
                }
            }
            self.applications.push(row)
        }
    }
    fn network(&mut self, status: &runtime::Status) {
        self.fault = status.fault.clone();
        let g = Graph::new(&status.nodes);
        self.connected = (!status.nodes.is_empty() && g.missing.is_empty()).then_some(g.connected);
        self.state = if g.connected { "running" } else { "degraded" };
        self.reciprocal = g.edges.into_iter().collect();
        self.one_sided = g.asymmetric.into_iter().collect();
        self.unmatched = g.unexpected.len();
        for (row, n) in self.nodes.iter_mut().zip(&status.nodes) {
            row.pid = n.namespace_pid;
            row.process = if row.pid.is_some() {
                "running"
            } else {
                "exited"
            };
            row.responsive = row.pid.map(|_| n.peers.is_some());
            row.error = match row.responsive {
                Some(true) => None,
                Some(false) => Some("diagnostics failed or timed out"),
                None => Some("supervisor observed process exit"),
            };
            row.peer_id = n.peer_id.clone();
            row.reported = n.peers.as_ref().map(Vec::len);
            row.neighbors = row
                .reported
                .map(|_| g.adjacency[&row.name].iter().cloned().collect());
            row.observed_at_ms = n.observed_at_ms;

            self.sources.insert(
                format!("{}/probe", row.name),
                match row.responsive {
                    Some(true) => "ok",
                    Some(false) => "failed",
                    None => "inactive",
                },
            );
        }
    }
}
const LIMIT: usize = 64;
#[derive(Default)]
struct Collector {
    generation: Option<String>,
    logs: BTreeMap<String, (Option<u32>, log::Cursor, &'static str)>,
    events: VecDeque<Event>,
    seq: u64,
    dropped: u64,
    skipped: u64,
}
fn owned(path: &Path) -> Result<bool> {
    if !directory(Path::new(state::ROOT))? {
        return Ok(false);
    }
    let marker = open(Path::new(".berth/owner"))?.context("missing owner")?;
    let mut buf = Vec::new();
    marker.take(8192).read_to_end(&mut buf)?;
    ensure!(buf == path.as_os_str().as_encoded_bytes(), "owner mismatch");
    Ok(true)
}
fn live(cancel: &AtomicBool) -> Result<Option<(String, runtime::Status)>> {
    state::regular(Path::new(".berth/lease"))?;
    match Path::new(state::SOCKET).symlink_metadata() {
        Ok(m) => {
            use std::os::unix::fs::FileTypeExt;
            ensure!(m.file_type().is_socket(), "unsafe socket");
            let (generation, status) = runtime::sample(cancel)?;
            ensure!(
                (2..=16).contains(&status.nodes.len())
                    && status
                        .nodes
                        .iter()
                        .enumerate()
                        .all(|(i, n)| n.name == format!("node-{}", i + 1)
                            && n.udp == freenet::udp(i as u8 + 1)),
                "invalid observations"
            );
            Ok(Some((generation, status)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            for name in [".berth/owner", ".berth/lease"] {
                if let Some(f) = open(Path::new(name))? {
                    f.try_lock_shared()?
                }
            }
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}
impl Collector {
    fn event(&mut self, name: &str, severity: &'static str, description: String) {
        if self.events.len() == LIMIT {
            self.events.pop_front();
            self.dropped += 1
        }
        self.seq += 1;
        self.events.push_back(Event {
            id: format!("local-{}", self.seq),
            source: name.into(),
            time_ms: now(),
            severity,
            description,
        });
    }
    fn scan(&mut self, s: &mut Snapshot) {
        if s.generation.is_none() {
            return;
        }
        if self.generation != s.generation {
            *self = Self {
                generation: s.generation.clone(),
                seq: self.seq,
                ..Default::default()
            };
        }
        for (i, n) in s.nodes.iter().enumerate() {
            let current = n.error.unwrap_or("diagnostics responsive");
            let (pid, cursor, last) = self.logs.entry(n.name.clone()).or_default();
            let changed = !last.is_empty() && (*last != current || *pid != n.pid);
            if *pid != n.pid {
                *cursor = Default::default();
                *pid = n.pid;
                self.events.retain(|e| e.source != n.name);
            }
            *last = current;
            let result = log::file(i as u8 + 1).and_then(|p| cursor.scan(&p));
            if changed {
                self.event(
                    &n.name,
                    if n.error.is_some() { "error" } else { "info" },
                    current.into(),
                )
            }
            let key = format!("{}/log", n.name);
            if let Ok((warn, err, skip)) = result {
                self.skipped = self.skipped.saturating_add(skip);
                s.sources.insert(key, "ok");
                for (count, level) in [(warn, "warn"), (err, "error")] {
                    if count > 0 {
                        self.event(&n.name, level, format!("{count} historical log records"))
                    }
                }
            } else {
                s.sources.insert(key, "unavailable");
            }
        }
        s.events.extend(self.events.iter().cloned());
        s.dropped_events = self.dropped;
        s.skipped_bytes = self.skipped;
    }
    fn sample(&mut self, path: &Path, m: &Manifest, cancel: &AtomicBool) -> Snapshot {
        let start = Instant::now();
        let mut s = Snapshot {
            schema_version: 1,
            project: m.project.name.clone(),
            project_id: build::hash(path.as_os_str().as_encoded_bytes())[..12].into(),
            configured_nodes: m.network.nodes,
            state: "unavailable",
            ..Default::default()
        };
        let safe = s.source("ownership", owned(path));
        let mut status = None;
        if safe {
            let saved = s.source(
                "metadata",
                open(Path::new(".berth/state.json")).and_then(|f| {
                    if let Some(f) = f {
                        ensure!(f.metadata()?.len() <= 1048576, "large metadata")
                    }
                    state::load()
                }),
            );
            match live(cancel) {
                Ok(Some((generation, observed))) => {
                    s.generation = Some(generation);
                    status = Some(observed);
                    s.sources.insert("runtime".into(), "ok");
                }
                Ok(None) if s.sources["metadata"] == "ok" => {
                    s.state = if saved.is_some() { "stopped" } else { "absent" };
                    s.sources.insert("runtime".into(), "inactive");
                }
                _ => {
                    s.sources.insert("runtime".into(), "failed");
                }
            }
        } else if s.sources["ownership"] == "ok" {
            s.state = "absent";
            s.sources.insert("runtime".into(), "inactive");
        } else {
            s.sources.insert("runtime".into(), "unavailable");
        }
        let count = status
            .as_ref()
            .map_or(m.network.nodes as usize, |r| r.nodes.len());
        for i in 1..=count {
            s.nodes.push(Node {
                name: format!("node-{i}"),
                role: if i == 1 { "gateway" } else { "peer" },
                process: if s.state == "unavailable" {
                    "unknown"
                } else {
                    "stopped"
                },
                ..Default::default()
            })
        }
        if let Some(ref r) = status {
            s.network(r)
        }
        self.scan(&mut s);
        s.applications(m, status.as_ref(), safe, cancel);
        s.events.sort_by_key(|e| e.time_ms);
        s.sampled_at_ms = now();
        s.duration_ms = start.elapsed().as_millis() as u64;
        for n in &mut s.nodes {
            n.age_ms = n
                .observed_at_ms
                .and_then(|t| s.sampled_at_ms.checked_sub(t))
                .filter(|ms| *ms <= s.duration_ms + 1);
        }
        s
    }
}

pub fn run(path: &Path, once: bool, json: bool, theme: &str, ascii: bool) -> Result<()> {
    let m = Manifest::load(path)
        .map_err(|_| anyhow::anyhow!("invalid manifest. Run berth validate"))?;
    std::env::set_current_dir(path.parent().context("manifest directory")?)?;
    if once || json {
        let s = Collector::default().sample(path, &m, &AtomicBool::new(false));
        if json {
            writeln!(std::io::stdout(), "{}", serde_json::to_string(&s)?)?
        } else {
            writeln!(std::io::stdout(), "{}", view::plain(&s))?
        }
        return Ok(());
    }
    ensure!(
        std::io::stdout().is_terminal() && std::io::stdin().is_terminal(),
        "interactive terminal required. Use berth top --once"
    );
    terminal::run(path, &m, theme, ascii)
}

#[test]
fn observations_are_directed_and_ephemeral() {
    let mut s = Snapshot::default();
    let mut r = runtime::Status::idle("running");
    for i in 1..=2 {
        let name = format!("node-{i}");
        s.nodes.push(Node {
            name: name.clone(),
            ..Default::default()
        });
        r.nodes.push(freenet::Observation {
            name,
            namespace_pid: Some(i.into()),
            api: freenet::api(i),
            udp: freenet::udp(i),
            uptime_secs: 1,
            observed_at_ms: Some(u64::MAX),
            peer_id: Some(i.to_string()),
            peers: Some(vec![freenet::udp(3 - i)]),
            peer_ids: BTreeMap::from([(freenet::udp(3 - i), (3 - i).to_string())]),
            error: None,
        });
    }
    s.network(&r);
    assert_eq!(s.connected, Some(true));
    assert_eq!(s.reciprocal.len(), 1);
    assert_eq!(s.nodes[0].age_ms, None);
    r.nodes[1].peers = Some(vec![]);
    s.network(&r);
    assert_eq!(s.nodes[1].reported, Some(0));
    assert_eq!(s.connected, Some(false));
    assert_eq!(s.one_sided.len(), 1);
    r.nodes[1].peers = None;
    r.nodes[1].peer_id = None;
    r.nodes[1].error = Some("CANARY\x1b]52;c;secret".into());
    s.network(&r);
    assert_eq!(s.connected, None);
    assert_eq!(s.nodes[1].responsive, Some(false));
    assert!(s.nodes[0].neighbors.as_ref().unwrap().is_empty());
    assert!(!view::plain(&s).contains("CANARY"));
    assert!(!serde_json::to_string(&s).unwrap().contains("CANARY"));
    r.nodes[1].namespace_pid = None;
    s.network(&r);
    assert_eq!(s.nodes[1].process, "exited");
    let mut c = Collector::default();
    s.generation = Some("first".into());
    c.scan(&mut s);
    c.event("node-1", "info", "old".into());
    s.nodes[0].pid = Some(98);
    c.scan(&mut s);
    assert!(c.events.iter().all(|e| e.description != "old"));
    s.generation = Some("second".into());
    c.scan(&mut s);
    assert!(c.events.is_empty());
}
