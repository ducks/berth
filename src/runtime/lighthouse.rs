//! Namespace PID 1. Only peer UDP crosses the framed stream.
use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    net::UdpSocket,
    sync::{Arc, mpsc},
};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
enum Frame {
    Datagram {
        from: u8,
        to: u8,
        body: String,
    },
    Start {
        node: u8,
        bootstrap: Option<String>,
    },
    Observe {},
    Crash {
        node: u8,
    },
    Put {
        node: u8,
        wasm: String,
        state: String,
    },
    Update {
        node: u8,
        key: String,
        state: String,
    },
    Get {
        node: u8,
        key: String,
    },
    Stop {},
}

fn emit(value: Value) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, &value)?;
    writeln!(out)?;
    out.flush()?;
    Ok(())
}

struct Relay {
    local: Vec<u8>,
    sockets: BTreeMap<u8, UdpSocket>,
}
impl Relay {
    fn open(local: Vec<u8>) -> Result<Self> {
        ensure!(
            !local.is_empty() && local.len() < 4 && local.iter().all(|n| (1..=4).contains(n)),
            "invalid placement"
        );
        let mut sockets = BTreeMap::new();
        for n in (1..=4).filter(|n| !local.contains(n)) {
            sockets.insert(n, UdpSocket::bind(("127.0.0.1", freenet::udp(n)))?);
        }
        Ok(Self { local, sockets })
    }
    fn forward(&self, to: u8) -> Result<()> {
        let mut bytes = [0; 65535];
        loop {
            let (len, source) = self.sockets[&to].recv_from(&mut bytes)?;
            if !source.ip().is_loopback() {
                continue;
            }
            if let Some(from) = self
                .local
                .iter()
                .find(|n| freenet::udp(**n) == source.port())
            {
                emit(
                    json!({"op":"datagram","from":from,"to":to,"body":hex::encode(&bytes[..len])}),
                )?;
            }
        }
    }
    fn read(&self, tx: mpsc::SyncSender<Frame>) -> Result<()> {
        let mut input = io::stdin().lock();
        loop {
            let mut line = Vec::new();
            let size = input.by_ref().take(8 << 20).read_until(b'\n', &mut line)?;
            ensure!(size > 0 && line.last() == Some(&b'\n'), "channel ended");
            match serde_json::from_slice(&line)? {
                Frame::Datagram { from, to, body } => {
                    ensure!(
                        self.local.contains(&to) && body.len() <= 131014,
                        "invalid destination"
                    );
                    self.sockets
                        .get(&from)
                        .context("invalid source")?
                        .send_to(&hex::decode(body)?, ("127.0.0.1", freenet::udp(to)))?;
                }
                frame => tx.try_send(frame)?,
            }
        }
    }
}

fn client(n: u8, args: &[&str]) -> Result<String> {
    freenet::checked(
        freenet::program("fdev")?
            .env_clear()
            .env("HOME", env::current_dir()?)
            .args(["-p", &freenet::api(n).to_string(), "network", "execute"])
            .args(args),
        Duration::from_secs(16),
    )
}
fn key_ok(key: &str) -> Result<()> {
    ensure!(bs58::decode(key).into_vec()?.len() == 32, "invalid key");
    Ok(())
}

fn action(frame: Frame, nodes: &mut BTreeMap<u8, Node>, relay: &Relay) -> Result<Value> {
    match frame {
        Frame::Start { node, bootstrap } => {
            ensure!(
                relay.local.contains(&node)
                    && !nodes.contains_key(&node)
                    && (node == 1) == bootstrap.is_none()
                    && !freenet::home(node).exists(),
                "requires fresh local peer"
            );
            nodes.insert(node, Node::launch_at(node, bootstrap.as_deref())?);
        }
        Frame::Observe {} => {
            let mut observations = vec![];
            for node in nodes.values_mut() {
                let o = node.observe(Duration::from_secs(2))?;
                ensure!(o.namespace_pid.is_some(), "lost peer");
                observations.push(json!({"port":o.udp,"id":o.peer_id,"peers":o.peer_ids}));
            }
            let bootstrap = if nodes.contains_key(&1) {
                freenet::gateway()
                    .ok()
                    .and_then(|s| s.split_once(',').map(|v| v.1.to_owned()))
            } else {
                None
            };
            return Ok(json!({"observations":observations,"bootstrap":bootstrap}));
        }
        Frame::Crash { node } => nodes.remove(&node).context("unknown peer")?.crash()?,
        Frame::Put { node, wasm, state } => {
            ensure!(nodes.contains_key(&node), "unknown peer");
            fs::write("app.wasm", hex::decode(wasm)?)?;
            fs::write("parameters", b"placeville-v1")?;
            fs::write("initial", hex::decode(state)?)?;
            let out = client(
                node,
                &[
                    "put",
                    "--code",
                    "app.wasm",
                    "--parameters",
                    "parameters",
                    "--timeout",
                    "10",
                    "contract",
                    "--state",
                    "initial",
                ],
            )?;
            let key = out
                .lines()
                .find_map(|l| l.strip_prefix("Publishing contract "))
                .and_then(|s| s.split_whitespace().next())
                .context("no key")?;
            key_ok(key)?;
            return Ok(json!(key));
        }
        Frame::Update { node, key, state } => {
            ensure!(nodes.contains_key(&node), "unknown peer");
            key_ok(&key)?;
            fs::write("revision", hex::decode(state)?)?;
            client(
                node,
                &["update", &key, "revision", "--as-state", "--timeout", "10"],
            )?;
        }
        Frame::Get { node, key } => {
            ensure!(nodes.contains_key(&node), "unknown peer");
            key_ok(&key)?;
            let dir = tempfile::tempdir_in(".")?;
            let path = dir.path().join("read");
            let out = client(
                node,
                &[
                    "get",
                    &key,
                    "-o",
                    path.to_str().context("path")?,
                    "--timeout",
                    "5",
                ],
            )?;
            let bytes = fs::read(path)?;
            ensure!(
                out.lines()
                    .any(|l| l == format!("Contract {key}: {} bytes", bytes.len())),
                "unconfirmed GET"
            );
            return Ok(json!(hex::encode(Sha256::digest(bytes))));
        }
        _ => bail!("unexpected request"),
    }
    Ok(json!(true))
}

// Accounting is a stop threshold, not a filesystem quota. Never traverse links.
fn usage(dir: &Path) -> io::Result<u64> {
    let mut bytes = 0;
    for item in fs::read_dir(dir)? {
        let item = item?;
        if item.file_type()?.is_dir() {
            bytes += usage(&item.path())?;
        } else if item.file_type()?.is_file() {
            bytes += item.metadata()?.len();
        }
    }
    Ok(bytes)
}

pub fn island() -> Result<()> {
    super::isolate()?;
    let local = serde_json::from_slice(&fs::read("placement")?)?;
    let relay = Arc::new(Relay::open(local)?);
    state::private_dir(Path::new(state::ROOT))?;
    let lease = env::var("BERTH_LEASE")?.parse::<u64>()?.clamp(10, 650);
    let budget = env::var("BERTH_BUDGET")?.parse::<u64>()?;
    thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed().as_secs() < lease && !Path::new("stop").exists() {
            match usage(Path::new(".")) {
                Ok(size) if size <= budget => (),
                Err(err) if err.kind() == io::ErrorKind::NotFound => (),
                _ => break,
            }
            thread::sleep(Duration::from_millis(500));
        }
        std::process::exit(1);
    });
    for &to in relay.sockets.keys() {
        let side = relay.clone();
        thread::spawn(move || {
            let _ = side.forward(to);
            std::process::exit(1)
        });
    }
    let (tx, rx) = mpsc::sync_channel(2);
    let side = relay.clone();
    thread::spawn(move || {
        let _ = side.read(tx);
        std::process::exit(1)
    });
    let mut nodes = BTreeMap::new();
    emit(json!({"reply":"isolated"}))?;
    for frame in rx {
        if matches!(frame, Frame::Stop {}) {
            freenet::stop(
                &mut nodes.into_values().collect::<Vec<_>>(),
                Duration::from_secs(5),
            )?;
            return emit(json!({"reply":"stopped"}));
        }
        // Never copy client output, errors or key material into reports.
        emit(json!({"reply":action(frame,&mut nodes,&relay).ok()}))?;
    }
    bail!("lost channel")
}
