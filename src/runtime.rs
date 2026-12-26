//! PID 1 keeps exclusive ownership of all Child handles. No client signals stored PIDs.
use crate::{
    config::Manifest,
    freenet::{self, Node, Observation},
    state,
};
use anyhow::{Context, Result, bail, ensure};
use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_millis(120);
#[derive(Serialize, Deserialize, Debug)]
pub struct Status {
    pub status: String,
    pub supervisor_pid: Option<i32>,
    pub nodes: Vec<Observation>,
}
impl Status {
    pub fn idle(name: &str) -> Self {
        Self {
            status: name.into(),
            nodes: vec![],
            supervisor_pid: None,
        }
    }
}
#[derive(Serialize, Deserialize)]
enum Action {
    Inspect,
    Stop,
    Restart(u8),
}
#[derive(Serialize, Deserialize)]
struct Request {
    action: Action,
    seconds: u64,
}
type Reply = Result<Status, String>;

fn namespace(mode: &str) -> Result<Command> {
    let mut cmd = Command::new("setsid");
    let path = env::var_os("PATH").context("missing PATH")?;
    let trusted = env::join_paths(env::split_paths(&path).filter(|p| p.is_absolute()))?;
    cmd.args([
        "unshare",
        "--user",
        "--map-root-user",
        "--net",
        "--pid",
        "--fork",
        "--kill-child",
        "--mount-proc",
    ])
    .arg(env::current_exe()?)
    .arg(mode)
    .env_clear()
    .env("PATH", trusted)
    .env("BERTH_PARENT_NET", fs::read_link("/proc/self/ns/net")?);
    Ok(cmd)
}
fn isolate() -> Result<()> {
    ensure!(
        std::process::id() == 1
            && fs::read_link("/proc/self/ns/net")?
                != Path::new(&env::var_os("BERTH_PARENT_NET").context("missing parent namespace")?),
        "missing private PID or network namespace"
    );
    freenet::checked(
        Command::new("ip").args(["link", "set", "lo", "up"]),
        Duration::from_secs(3),
    )?;
    let interfaces = fs::read_to_string("/proc/net/dev")?;
    ensure!(
        interfaces
            .lines()
            .skip(2)
            .map(|s| s.split(':').next().unwrap_or_default().trim())
            .eq(["lo"]),
        "unexpected network interfaces"
    );
    let socket = std::net::UdpSocket::bind("127.0.0.1:0")?;
    ensure!(
        socket.connect("192.0.2.1:9").is_err(),
        "external route available"
    );
    Ok(())
}
pub fn doctor() -> Result<Vec<String>> {
    let mut versions = freenet::versions()?;
    freenet::checked(&mut namespace("__probe")?, Duration::from_secs(6))
        .context("need setsid, unshare, ip and unprivileged user/network/PID namespaces")?;
    versions.push("isolated loopback namespace verified".into());
    tempfile::tempfile_in(".").context("project directory not writable")?;
    Ok(versions)
}
fn snapshot(nodes: &mut [Node], deadline: Instant) -> Result<Status> {
    let observed = thread::scope(|scope| {
        let jobs: Vec<_> = nodes
            .iter_mut()
            .map(|n| {
                thread::Builder::new().spawn_scoped(scope, move || {
                    n.observe(deadline.saturating_duration_since(Instant::now()))
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .map_err(|_| anyhow::anyhow!("probe thread failed"))?
            })
            .collect::<Result<Vec<_>>>()
    })?;
    Ok(Status {
        status: if freenet::connected(&observed) {
            "running"
        } else {
            "degraded"
        }
        .into(),
        nodes: observed,
        supervisor_pid: None,
    })
}
fn ready(nodes: &mut [Node], end: Instant, gateway: bool, starting: bool) -> Result<Status> {
    loop {
        if starting {
            use nix::poll::{PollFd, PollFlags, poll};
            use std::os::fd::AsFd;
            let input = io::stdin();
            let mut fds = [PollFd::new(input.as_fd(), PollFlags::POLLHUP)];
            ensure!(poll(&mut fds, 0u16)? == 0, "startup cancelled by client");
        }
        let s = snapshot(nodes, end)?;
        for n in &s.nodes {
            ensure!(n.namespace_pid.is_some(), "{}: {:?}", n.name, n.error);
        }
        ensure!(
            Instant::now() < end,
            "readiness timed out. Check 'berth logs'. Last observation: {:?}",
            s.nodes
        );
        if s.status == "running" || (gateway && s.nodes[0].peers.is_some()) {
            return Ok(s);
        }
        thread::sleep(TICK);
    }
}
fn handle(nodes: &mut [Node], request: &Request) -> Result<Status> {
    let budget = Duration::from_secs(request.seconds.clamp(1, 3600));
    match request.action {
        Action::Inspect => snapshot(nodes, Instant::now() + budget),
        Action::Stop => {
            freenet::stop(nodes, budget)?;
            Ok(Status::idle("stopped"))
        }
        Action::Restart(i) => {
            let n = nodes
                .iter_mut()
                .find(|n| n.index == i)
                .context("unknown node")?;
            freenet::stop(std::slice::from_mut(n), budget.min(Duration::from_secs(8)))?;
            *n = Node::launch(i)?;
            ready(nodes, Instant::now() + budget, false, false)
        }
    }
}
fn serve(nodes: &mut [Node], listener: UnixListener) -> Result<()> {
    listener.set_nonblocking(true)?;
    loop {
        for n in nodes.iter_mut() {
            n.alive()?;
        }
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(250));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let Ok(req) = serde_json::from_reader::<_, Request>((&stream).take(1024)) else {
            continue;
        };
        let reply = handle(nodes, &req).map_err(|e| format!("{e:#}"));
        if let Err(e) = serde_json::to_writer(&mut stream, &reply) {
            eprintln!("client disconnected: {e}");
        }
        if matches!(req.action, Action::Stop) {
            return Ok(());
        }
    }
}
pub fn worker(probe: bool) -> Result<()> {
    isolate()?;
    if probe {
        for i in 1..=16 {
            std::net::TcpListener::bind(("127.0.0.1", freenet::api(i)))
                .context("bind private TCP endpoint")?;
            std::net::UdpSocket::bind(("127.0.0.1", freenet::udp(i)))
                .context("bind private UDP endpoint")?;
        }
        return Ok(());
    }
    nix::sys::stat::umask(nix::sys::stat::Mode::from_bits_truncate(0o077));
    let lease = state::lock_file("lease")?;
    lease
        .try_lock()
        .context("another supervisor owns this project")?;
    let manifest = state::load()?.context("missing launch state")?;
    state::clear_socket()?;
    let listener = UnixListener::bind(state::SOCKET)?;
    let mut nodes = vec![];
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let seconds = input.trim().parse::<u64>()?.clamp(1, 3600);
    let end = Instant::now() + Duration::from_secs(seconds);
    let outcome = (|| -> Result<()> {
        for i in 1..=manifest.network.nodes {
            nodes.push(Node::launch(i).with_context(|| format!("launch node-{i}"))?);
            if i == 1 {
                ready(&mut nodes, end, true, true)?;
            }
        }
        let s = ready(&mut nodes, end, false, true)?;
        serde_json::to_writer(io::stdout(), &s)?;
        writeln!(io::stdout())?;
        // EOF or a broken pipe before acknowledgement rolls back startup.
        let mut ack = [0];
        io::stdin().read_exact(&mut ack)?;
        ensure!(ack == [1], "startup cancelled");
        serve(&mut nodes, listener)
    })();
    if outcome.is_err() {
        freenet::stop(&mut nodes, Duration::from_secs(5))?;
    }
    state::clear_socket()?;
    outcome
}
fn rpc(action: Action, seconds: u64) -> Result<Status> {
    let mut stream = UnixStream::connect(state::SOCKET)
        .context("cannot reach supervisor. Check .berth/supervisor.log")?;
    stream.set_read_timeout(Some(Duration::from_secs(seconds + 14)))?;
    let pid = getsockopt(&stream, PeerCredentials)?.pid();
    serde_json::to_writer(&stream, &Request { action, seconds })?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let reply: Reply = serde_json::from_reader((&mut stream).take(1024 * 1024))?;
    let mut status = reply.map_err(anyhow::Error::msg)?;
    if status.status != "stopped" {
        status.supervisor_pid = Some(pid);
    }
    Ok(status)
}
pub fn inspect() -> Result<Status> {
    if state::active()? {
        return rpc(Action::Inspect, 3);
    }
    let saved = state::load()?;
    ensure!(
        saved.is_some() || !Path::new(state::NODES).try_exists()?,
        "orphaned nodes directory. Restore .berth/state.json"
    );
    Ok(Status::idle(if saved.is_some() {
        "stopped"
    } else {
        "absent"
    }))
}
pub fn stop(seconds: u64) -> Result<Status> {
    if state::active()? {
        rpc(Action::Stop, seconds)?;
        let end = Instant::now() + Duration::from_secs(4);
        while state::active()? {
            ensure!(Instant::now() < end, "supervisor still exiting");
            thread::sleep(TICK);
        }
    }
    state::clear_socket()?;
    Ok(Status::idle("stopped"))
}
pub fn down(seconds: u64, volumes: bool) -> Result<Status> {
    stop(seconds)?;
    if let Some(m) = state::load()?
        && (volumes || !m.network.persistent)
    {
        state::remove()?;
    }
    inspect()
}
pub fn up(m: &Manifest, seconds: u64, restart: bool, index: Option<u8>) -> Result<Status> {
    let old = state::load()?;
    if let Some(ref prev) = old {
        ensure!(
            prev == m,
            "manifest changed. Restore the previous configuration or back up data and run 'berth down --volumes' to recreate"
        );
    } else {
        ensure!(
            !state::active()? && !Path::new(state::NODES).try_exists()?,
            "missing state for existing resources. Restore .berth/state.json"
        );
    }
    if let Some(i) = index {
        ensure!(
            i > 0 && i <= m.network.nodes && state::active()?,
            "node restart requires an existing active node"
        );
        return rpc(Action::Restart(i), seconds);
    }
    if state::active()? && !restart {
        let current = inspect()?;
        ensure!(
            current.status == "running",
            "network degraded. Use 'berth ps' and 'berth restart'"
        );
        return Ok(current);
    }
    freenet::versions()?;
    if restart {
        stop(8)?;
    }
    state::save(m)?;
    state::private_dir(Path::new(state::NODES))?;
    let log = Path::new(".berth/supervisor.log");
    state::regular(log)?;
    let end = Instant::now() + Duration::from_secs(seconds);
    match launch(log, seconds) {
        Err(e)
            if e.to_string()
                .to_ascii_lowercase()
                .contains("address already in use")
                && Instant::now() < end
                && !state::active()? =>
        {
            launch(
                log,
                end.saturating_duration_since(Instant::now())
                    .as_secs()
                    .max(1),
            )
            .context("retry in a fresh namespace after port conflict")
        }
        result => result,
    }
}
fn launch(log: &Path, seconds: u64) -> Result<Status> {
    let mut proc = namespace("__supervise")?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(fs::File::create(log)?)
        .spawn()
        .context("launch setsid and unshare")?;
    let mut input = proc.stdin.take().context("missing control pipe")?;
    writeln!(input, "{seconds}")?;
    let mut line = String::new();
    BufReader::new(proc.stdout.take().context("missing startup pipe")?).read_line(&mut line)?;
    if line.is_empty() {
        proc.wait()?;
        bail!(
            "network startup failed: {}. See 'berth logs' and 'berth doctor'",
            fs::read_to_string(log)?
        )
    }
    let mut s: Status = serde_json::from_str(&line)?;
    let stream = UnixStream::connect(state::SOCKET)?;
    s.supervisor_pid = Some(getsockopt(&stream, PeerCredentials)?.pid());
    input.write_all(&[1])?;
    Ok(s)
}
