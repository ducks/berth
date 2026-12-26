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
    ensure!(status.success(), "{:?} {status}: {s}", cmd.get_program());
    Ok(s)
}
pub fn versions() -> Result<Vec<String>> {
    let home = tempfile::tempdir()?;
    [
        ("freenet", "Freenet version: 1.0.0"),
        ("fdev", "Freenet Development Tool 0.3.344"),
    ]
    .into_iter()
    .map(|(exe, expected)| {
        let out = checked(
            program(exe)?
                .env_clear()
                .env("HOME", home.path())
                .current_dir(home.path())
                .arg("--version"),
            Duration::from_secs(3),
        )?;
        let line = out.lines().next().unwrap_or_default();
        ensure!(
            line == expected || line.starts_with(&format!("{expected} (")),
            "expected {expected}, got {line}"
        );
        Ok(line.into())
    })
    .collect()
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
fn gateway() -> Result<String> {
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
    pub peers: Option<Vec<u16>>,
    pub error: Option<String>,
}
impl Node {
    pub fn launch(index: u8) -> Result<Self> {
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
            cmd.arg("--gateway").arg(gateway()?);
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
            peers: probe.ok(),
        })
    }
}
fn diagnose(i: u8, budget: Duration) -> Result<Vec<u16>> {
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
fn parse(i: u8, out: &str) -> Result<Vec<u16>> {
    ensure!(
        out.contains(&format!("Listening Address: 127.0.0.1:{}\n", udp(i))),
        "unexpected diagnostic identity for node-{i}"
    );
    let count: usize = out
        .lines()
        .find_map(|l| l.trim().strip_prefix("Active connections: "))
        .context("missing connection count")?
        .parse()?;
    let peers: Vec<u16> = out
        .lines()
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| {
            l.split('|')
                .nth(2)?
                .trim()
                .strip_prefix("127.0.0.1:")?
                .parse()
                .ok()
        })
        .collect();
    ensure!(
        count == peers.len(),
        "unexpected peer table, expected {count} local addresses"
    );
    Ok(peers)
}
pub fn connected(nodes: &[Observation]) -> bool {
    let Some(first) = nodes.first() else {
        return false;
    };
    let mut seen = std::collections::HashSet::from([first.udp]);
    for _ in nodes {
        for n in nodes {
            let Some(peers) = &n.peers else { return false };
            for p in peers {
                if !nodes.iter().any(|o| o.udp == *p) {
                    return false;
                }
                if seen.contains(&n.udp)
                    && nodes.iter().any(|o| {
                        o.udp == *p && o.peers.as_ref().is_some_and(|ps| ps.contains(&n.udp))
                    })
                {
                    seen.insert(*p);
                }
            }
        }
    }
    seen.len() == nodes.len() && nodes.len() > 1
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
fn program(name: &str) -> Result<Command> {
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
        let s = "  Listening Address: 127.0.0.1:31001\n  Active connections: 1\n| key | 127.0.0.1:31002 |";
        assert_eq!(parse(1, s).unwrap(), vec![31002]);
        assert!(parse(2, s).is_err());
        assert!(parse(1, &s.replace("31002", "bad")).is_err());
        assert!(parse(1, "healthy").is_err());
    }
    #[test]
    fn unique_ports() {
        let ports: std::collections::HashSet<_> = (1..=16).flat_map(|i| [udp(i), api(i)]).collect();
        assert_eq!(ports.len(), 32);
    }
}
