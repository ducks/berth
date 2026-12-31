//! Adapter for the paired Linux binaries from Freenet v1.0.0.
use crate::state::{self, NODES};
use anyhow::{Context, Result, bail, ensure};
use curve25519_dalek::montgomery::MontgomeryPoint;
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use wait_timeout::ChildExt;

pub fn checked(cmd: &mut Command, budget: Duration) -> Result<String> {
    let output = tempfile::tempfile()?;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(output.try_clone()?)
        .spawn()
        .with_context(|| format!("launch {:?}", cmd.get_program()))?;
    let Some(status) = child.wait_timeout(budget)? else {
        child.kill()?;
        child.wait()?;
        bail!("{:?} timed out", cmd.get_program())
    };
    use std::io::Seek;
    let mut f = output;
    f.rewind()?;
    let mut s = String::new();
    f.take(65536).read_to_string(&mut s)?;
    // fdev output can include tokens or terminal controls. Preserve the
    // exit status without embedding arbitrary subprocess output in JSON.
    if !status.success()
        && cmd
            .get_args()
            .any(|a| a == "diagnostics" || a == "--version")
    {
        bail!(
            "{:?} {status}. Check berth logs and runtime compatibility",
            cmd.get_program()
        );
    }
    ensure!(status.success(), "{:?} {status}: {s}", cmd.get_program());
    Ok(s)
}
pub const TOOLS: [(&str, &str, &str); 2] = [
    ("freenet", "Freenet version: ", "1.0.0"),
    ("fdev", "Freenet Development Tool ", "0.3.344"),
];

fn classify(line: &str, prefix: &str, tested: &str) -> Result<String> {
    let v = line
        .strip_prefix(prefix)
        .and_then(|s| s.split_whitespace().next())
        .context("unsupported version banner")?;
    let parse = |s: &str| -> Result<[u32; 3]> {
        let parts = s
            .split('.')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()?;
        parts
            .try_into()
            .map_err(|_| anyhow::anyhow!("expected numeric major.minor.patch"))
    };
    ensure!(
        parse(v)? >= parse(tested)?,
        "unsupported {v}, minimum supported {tested}. Use nix develop"
    );
    Ok(format!(
        "{v} ({})",
        if v == tested { "tested" } else { "unverified" }
    ))
}
pub fn version((exe, prefix, tested): (&str, &str, &str)) -> Result<String> {
    let home = tempfile::tempdir()?;
    let out = checked(
        program(exe)?
            .env_clear()
            .env("HOME", home.path())
            .current_dir(home.path())
            .arg("--version"),
        Duration::from_secs(3),
    )?;
    let v = classify(out.lines().next().unwrap_or_default(), prefix, tested)
        .with_context(|| format!("{exe} version"))?;
    Ok(format!("{exe} {v}"))
}
pub fn versions() -> Result<Vec<String>> {
    TOOLS.into_iter().map(version).collect()
}
pub fn home(i: u8) -> PathBuf {
    PathBuf::from(NODES).join(format!("node-{i}"))
}
pub fn api(i: u8) -> u16 {
    7500 + u16::from(i)
}
pub fn udp(i: u8) -> u16 {
    31000 + u16::from(i)
}
pub(crate) fn gateway() -> Result<String> {
    let mut secret = [0u8; 32];
    hex::decode_to_slice(
        fs::read(home(1).join("data/secrets/transport_keypair"))?,
        &mut secret,
    )?;
    let public = MontgomeryPoint::mul_base_clamped(secret);
    Ok(format!(
        "127.0.0.1:{},{}",
        udp(1),
        hex::encode(public.as_bytes())
    ))
}

pub struct Node {
    pub index: u8,
    child: Child,
    started: Instant,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Observation {
    pub name: String,
    pub namespace_pid: Option<u32>,
    pub api: u16,
    pub udp: u16,
    pub uptime_secs: u64,
    #[serde(default)]
    pub peer_id: Option<String>,
    #[serde(default)]
    pub observed_at_ms: Option<u64>,
    #[serde(default)]
    pub peer_ids: std::collections::BTreeMap<u16, String>,
    pub peers: Option<Vec<u16>>,
    pub error: Option<String>,
}
impl Node {
    pub fn launch(index: u8) -> Result<Self> {
        Self::launch_at(index, None)
    }
    pub(crate) fn launch_at(index: u8, bootstrap: Option<&str>) -> Result<Self> {
        state::private_dir(std::path::Path::new(NODES))?;
        let base = home(index);
        state::check_tree(&base)?;
        let base = base.canonicalize()?;
        for name in ["config", "data", "log", "tmp"] {
            state::private_dir(&base.join(name))?;
        }
        // Generated config contains absolute paths. Recreate it from the
        // pinned flags, retaining only the data directory and key material.
        let config = base.join("config/config.toml");
        if config.try_exists()? {
            state::regular(&config)?;
            fs::remove_file(config)?;
        }
        state::regular(&base.join("startup.log"))?;
        let mut cmd = program("freenet")?;
        cmd.env_clear()
            .env("HOME", &base)
            .env("TMPDIR", base.join("tmp"))
            .current_dir(&base)
            .args([
                "network",
                "--network-address",
                "127.0.0.1",
                "--public-network-address",
                "127.0.0.1",
                "--ws-api-address",
                "127.0.0.1",
                "--skip-load-from-network",
                "--disable-auto-update",
                "--telemetry-enabled=false",
                "--otel-telemetry-enabled=false",
                "--shutdown-drain-secs",
                "1",
                "--transport-quic",
                "off",
            ])
            .arg("--network-port")
            .arg(udp(index).to_string())
            .arg("--public-network-port")
            .arg(udp(index).to_string())
            .arg("--ws-api-port")
            .arg(api(index).to_string());
        for dir in ["config", "data", "log"] {
            cmd.arg(format!("--{dir}-dir")).arg(base.join(dir));
        }
        if index == 1 {
            cmd.arg("--is-gateway");
        } else {
            let address = match bootstrap {
                Some(key) => {
                    ensure!(hex::decode(key)?.len() == 32, "invalid gateway");
                    format!("127.0.0.1:{},{}", udp(1), key)
                }
                None => gateway()?,
            };
            cmd.arg("--gateway").arg(address);
        }
        let out = fs::File::create(base.join("startup.log"))?;
        let child = cmd
            .stdin(Stdio::null())
            .stdout(out.try_clone()?)
            .stderr(out)
            .spawn()
            .context("spawn freenet")?;
        Ok(Self {
            index,
            child,
            started: Instant::now(),
        })
    }
    pub(crate) fn crash(&mut self) -> Result<()> {
        ensure!(self.alive()?, "node-{} already exited", self.index);
        // Only PID 1 reaps this direct child. Its PID cannot be reused
        // between try_wait and kill, even if it exits on its own.
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn alive(&mut self) -> Result<bool> {
        Ok(self.child.try_wait()?.is_none())
    }
    pub fn observe(&mut self, budget: Duration) -> Result<Observation> {
        let i = self.index;
        let exit = self.child.try_wait()?;
        let alive = exit.is_none();
        let probe = if let Some(status) = exit {
            let log = home(i).join("startup.log");
            let mut detail = String::new();
            fs::File::open(&log)?
                .take(4096)
                .read_to_string(&mut detail)?;
            let hint = if detail
                .to_ascii_lowercase()
                .contains("address already in use")
            {
                "address already in use"
            } else {
                "see berth logs"
            };
            Err(anyhow::anyhow!(
                "process exited ({status}), {hint} and {}",
                log.display()
            ))
        } else {
            diagnose(i, budget)
        };
        Ok(Observation {
            name: format!("node-{i}"),
            namespace_pid: alive.then(|| self.child.id()),
            api: api(i),
            udp: udp(i),
            uptime_secs: self.started.elapsed().as_secs(),
            error: probe.as_ref().err().map(|e| format!("{e:#}")),
            observed_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|d| d.as_millis() as u64),
            peer_id: probe.as_ref().ok().map(|d| d.id.clone()),
            peers: probe
                .as_ref()
                .ok()
                .map(|d| d.peers.keys().copied().collect()),
            peer_ids: probe.map(|d| d.peers).unwrap_or_default(),
        })
    }
}
struct Diagnostic {
    id: String,
    peers: std::collections::BTreeMap<u16, String>,
}
fn diagnose(i: u8, budget: Duration) -> Result<Diagnostic> {
    let base = home(i).canonicalize()?;
    let out = checked(
        program("fdev")?
            .env_clear()
            .env("HOME", &base)
            .current_dir(&base)
            .args(["-p", &api(i).to_string(), "network", "diagnostics"]),
        budget.min(Duration::from_secs(2)),
    )?;
    parse(i, &out)
}
fn parse(i: u8, out: &str) -> Result<Diagnostic> {
    ensure!(
        out.contains(&format!("Listening Address: 127.0.0.1:{}\n", udp(i))),
        "unexpected diagnostic identity for node-{i}"
    );
    let count: usize = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("Active connections: "))
        .context("missing connection count")?
        .parse()?;
    let id = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("Peer ID: "))
        .context("missing peer ID")?;
    let valid =
        |s: &str| !s.is_empty() && s.len() <= 128 && s.bytes().all(|c| c.is_ascii_alphanumeric());
    ensure!(valid(id), "invalid peer ID");
    let mut peers = std::collections::BTreeMap::new();
    // A second table of contract states follows the first blank line.
    for row in out
        .lines()
        .skip_while(|l| !l.contains("Active connections:"))
        .take_while(|l| !l.trim().is_empty())
        .filter(|l| l.starts_with('|'))
    {
        let mut fields = row.split('|').skip(1).map(str::trim);
        let key = fields.next().context("missing peer")?;
        if key == "Peer ID" {
            continue;
        }
        let addr = fields
            .next()
            .and_then(|v| v.strip_prefix("127.0.0.1:"))
            .context("unexpected non-local peer")?
            .parse()?;
        ensure!(
            valid(key) && peers.insert(addr, key.to_owned()).is_none(),
            "duplicate or invalid peer"
        );
    }
    ensure!(
        count == peers.len(),
        "incomplete diagnostics, expected {count} peers"
    );
    Ok(Diagnostic {
        id: id.to_owned(),
        peers,
    })
}
pub fn connected(nodes: &[Observation]) -> bool {
    crate::graph::Graph::new(nodes).connected
}
pub fn stop(nodes: &mut [Node], timeout: Duration) -> Result<()> {
    for node in nodes.iter_mut() {
        // Only this thread reaps direct children. An exited, unreaped child's PID cannot be reused.
        if node.alive()? {
            kill(Pid::from_raw(node.child.id() as i32), Signal::SIGTERM)?;
        }
    }
    let end = Instant::now() + timeout;
    for node in nodes {
        while node.alive()? {
            if Instant::now() >= end {
                node.child.kill()?;
                node.child.wait()?;
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }
    }
    Ok(())
}
pub(crate) fn program(name: &str) -> Result<Command> {
    let path = std::env::var_os("PATH").context("PATH is missing")?;
    let exe = std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(name))
        .find(|p| p.is_file())
        .with_context(|| format!("{name} missing from PATH. Use nix develop"))?;
    Ok(Command::new(exe))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn obs(i: u8, peers: &[u8]) -> Observation {
        Observation {
            name: format!("node-{i}"),
            namespace_pid: Some(i.into()),
            api: api(i),
            udp: udp(i),
            uptime_secs: 0,
            observed_at_ms: None,
            peer_id: Some(i.to_string()),
            peer_ids: peers.iter().map(|&i| (udp(i), i.to_string())).collect(),
            peers: Some(peers.iter().copied().map(udp).collect()),
            error: None,
        }
    }
    #[test]
    fn reciprocal_paths_only() {
        let mut graph = [obs(1, &[2]), obs(2, &[1, 3]), obs(3, &[2])];
        assert!(connected(&graph));
        graph[2] = obs(3, &[]);
        assert!(!connected(&graph));
        graph[2] = obs(3, &[2, 4]);
        assert!(!connected(&graph));
        graph[2].peers = None;
        assert!(!connected(&graph));
        assert!(!connected(&[]));
    }
    #[test]
    fn diagnostics_require_identity_and_complete_table() {
        let s = "  Peer ID: abc\n  Listening Address: 127.0.0.1:31001\n  Active connections: 1\n| key | 127.0.0.1:31002 |";
        assert_eq!(parse(1, s).unwrap().peers[&31002], "key");
        assert!(
            parse(
                1,
                &format!("{s}\n\nContract States:\n| Contract Key | Subscribers |")
            )
            .is_ok()
        );
        assert!(parse(2, s).is_err());
        assert!(parse(1, &s.replace("31002", "bad")).is_err());
        assert!(parse(1, "healthy").is_err());
    }
    #[test]
    fn topology_observations() {
        use crate::graph::Graph;
        let mut ring = [obs(1, &[2, 3, 2]), obs(2, &[3, 1]), obs(3, &[1, 2])];
        let graph = Graph::new(&ring);
        assert!(graph.connected);
        assert_eq!(graph.edges.len(), 3);
        assert_eq!(graph.adjacency["node-1"].len(), 2);
        ring.reverse();
        for dot in [true, false] {
            assert_eq!(graph.diagram(dot), Graph::new(&ring).diagram(dot));
        }
        ring[0].peers = None;
        let missing = Graph::new(&ring);
        assert!(!missing.connected && missing.diagram(false).contains("(missing)"));
        assert_eq!(missing.components.len(), 2);
        let mut split = [obs(1, &[2]), obs(2, &[1, 3]), obs(3, &[4]), obs(4, &[3])];
        let g = Graph::new(&split);
        assert!(!g.connected && g.asymmetric.len() == 1 && g.components.len() == 2);
        split[1].peer_id = Some("1".into());
        assert!(!Graph::new(&split).unexpected.is_empty());
        let mut n = obs(1, &[]);
        n.name = "a\"b]".into();
        let isolated = Graph::new(&[n]);
        assert!(!isolated.connected);
        assert!(isolated.diagram(true).contains(r#"a\"b]"#));
        assert!(isolated.diagram(false).contains("a#34;b#93;"));
    }
    #[test]
    fn banners() {
        assert!(
            classify("v 1.0.0 (a)", "v ", "1.0.0")
                .unwrap()
                .contains("tested")
        );
        assert!(
            classify("v 1.0.10", "v ", "1.0.0")
                .unwrap()
                .contains("unverified")
        );
        for v in ["v 1.0", "v 1.0.0-beta", "v 0.9.9", "unknown"] {
            assert!(classify(v, "v ", "1.0.0").is_err());
        }
    }
    #[test]
    fn unique_ports() {
        let ports: std::collections::HashSet<_> = (1..=16).flat_map(|i| [udp(i), api(i)]).collect();
        assert_eq!(ports.len(), 32);
    }
}
