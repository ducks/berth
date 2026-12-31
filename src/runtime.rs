//! PID 1 keeps exclusive ownership of all Child handles. No client signals stored PIDs.
pub mod lighthouse;
use crate::access::Forward;
use crate::preview;
use crate::{
    config::Manifest,
    freenet::{self, Node, Observation},
    state,
};
use anyhow::{Context, Result, bail, ensure};
use nix::poll::{PollFd, PollFlags, poll};
use nix::sys::socket::{getsockopt, sockopt::PeerCredentials};
use serde::{Deserialize, Serialize};
use std::os::fd::{AsFd, OwnedFd};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault: Option<crate::fault::Effect>,
    pub status: String,
    pub supervisor_pid: Option<i32>,
    #[serde(default)]
    pub previews: std::collections::BTreeMap<String, preview::Info>,
    #[serde(default)]
    pub forwards: Vec<Forward>,
    #[serde(default)]
    pub versions: Vec<String>,
    pub nodes: Vec<Observation>,
}
impl Status {
    pub fn idle(name: &str) -> Self {
        Self {
            status: name.into(),
            nodes: vec![],
            previews: Default::default(),
            forwards: vec![],
            versions: vec![],
            supervisor_pid: None,
            fault: None,
        }
    }
}
#[derive(Serialize, Deserialize)]
enum Action {
    Fault(crate::fault::Fault),
    Inspect,
    Stop,
    Restart(u8),
    Attach {
        protocol: u8,
        manifest: Manifest,
        node: u8,
        forward: Option<Forward>,
    },
    Preview(preview::Launch),
    Unregister(u16),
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
pub fn probe() -> Result<()> {
    freenet::checked(&mut namespace("__probe")?, Duration::from_secs(6))
        .context("need setsid, unshare, ip and unprivileged user/network/PID/mount namespaces. Check local namespace policy and nix develop")?;
    Ok(())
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
        previews: Default::default(),
        forwards: vec![],
        versions: vec![],
        supervisor_pid: None,
        fault: None,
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
        let healthy = s.status == "running" || (gateway && s.nodes[0].peers.is_some());
        let remaining = end.saturating_duration_since(Instant::now());
        ensure!(
            !remaining.is_zero() && (healthy || remaining > TICK),
            "readiness timed out. Check 'berth logs'. Last observation: {:?}",
            s.nodes
        );
        if healthy {
            return Ok(s);
        }
        thread::sleep(TICK);
    }
}
fn handle(nodes: &mut [Node], request: &Request) -> Result<Status> {
    let budget = Duration::from_secs(request.seconds.clamp(1, 3600));
    match request.action {
        Action::Fault(_) | Action::Preview(_) | Action::Attach { .. } | Action::Unregister(_) => {
            bail!("invalid dispatch")
        }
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
type Links = Vec<(Forward, UnixStream)>;

fn disconnect(stream: &UnixStream) -> Result<()> {
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut eof = [0];
    ensure!(
        stream.take(1).read(&mut eof)? == 0,
        "invalid forward acknowledgement"
    );
    Ok(())
}
fn dispatch(
    nodes: &mut [Node],
    manifest: &Manifest,
    links: &mut Links,
    req: &Request,
) -> Result<Status> {
    match &req.action {
        Action::Attach {
            protocol,
            manifest: expected,
            node,
            forward,
        } => {
            ensure!(
                *protocol == 1 && expected == manifest,
                "stale runtime configuration or protocol. Restart Berth"
            );
            let n = nodes
                .iter_mut()
                .find(|n| n.index == *node)
                .context("unknown node")?;
            ensure!(
                n.alive()?,
                "node-{node} exited. Run berth restart --node node-{node}"
            );
            if let Some(f) = forward {
                ensure!(
                    links.len() < 32
                        && f.node == *node
                        && (8000..=8999).contains(&f.port)
                        && !links.iter().any(|(old, _)| old.local_port == f.local_port),
                    "invalid or duplicate forward, or 32 forwards already active"
                );
            }
            Ok(Status::idle("attached"))
        }
        Action::Unregister(id) => {
            let pos = links
                .iter()
                .position(|(f, _)| f.local_port == *id)
                .context("no such forward")?;
            disconnect(&links.remove(pos).1)?;
            Ok(Status::idle("removed"))
        }
        Action::Stop => {
            // Signal every listener before draining nodes. Do not multiply
            // the shutdown deadline by the number of unresponsive clients.
            for (_, stream) in links.drain(..) {
                if let Err(e) = stream.shutdown(std::net::Shutdown::Write) {
                    eprintln!("forward disconnect: {e}");
                }
            }
            handle(nodes, req)
        }
        _ => handle(nodes, req),
    }
}

// PID 1 adopts orphaned grandchildren, including background tasks from exec.
// Never steal a Child wait status from the node adapter or an in-flight probe.
fn reap(nodes: &mut [Node], previews: &mut preview::Children) -> Result<()> {
    let mut managed = vec![];
    for (child, _) in previews.values_mut() {
        if child.try_wait()?.is_none() {
            managed.push(child.id());
        }
    }
    previews.retain(|_, (child, _)| managed.contains(&child.id()));
    for n in nodes {
        if n.alive()? {
            managed.push(n.pid());
        }
    }
    for word in fs::read_to_string("/proc/self/task/1/children")?.split_whitespace() {
        let pid = word.parse::<u32>()?;
        if !managed.contains(&pid) {
            use nix::sys::wait::{WaitPidFlag, waitpid};
            match waitpid(
                nix::unistd::Pid::from_raw(pid as i32),
                Some(WaitPidFlag::WNOHANG),
            ) {
                Ok(_) | Err(nix::errno::Errno::ECHILD | nix::errno::Errno::EINTR) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}
fn serve(
    nodes: &mut [Node],
    listener: UnixListener,
    manifest: &Manifest,
    versions: Vec<String>,
    scoped: bool,
) -> Result<()> {
    listener.set_nonblocking(true)?;
    let mut controller = crate::fault::Controller::default();
    let mut links = Links::new();
    let mut previews = preview::Children::new();
    loop {
        if scoped {
            let input = io::stdin();
            let mut pipe = [PollFd::new(input.as_fd(), PollFlags::POLLHUP)];
            if poll(&mut pipe, 0u16)? != 0 {
                freenet::stop(nodes, Duration::from_secs(5))?;
                return Ok(());
            }
        }
        reap(nodes, &mut previews)?;
        let mut fds = [PollFd::new(listener.as_fd(), PollFlags::POLLIN)];
        // wait_timeout installs a SIGCHLD handler. A node crash or an
        // adopted child exiting interrupts poll and is a reason to reap.
        match poll(&mut fds, 500u16) {
            Ok(0) | Err(nix::errno::Errno::EINTR) => continue,
            Ok(_) => {}
            Err(e) => return Err(e.into()),
        }
        let (mut stream, _) = match listener.accept() {
            Ok(s) => s,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        links.retain(|(_, s)| {
            matches!(
                poll(&mut [PollFd::new(s.as_fd(), PollFlags::POLLIN)], 0u16),
                Ok(0) | Err(nix::errno::Errno::EINTR)
            )
        });
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        if BufReader::new((&stream).take(4096))
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Request>(&line) else {
            continue;
        };
        if matches!(req.action, Action::Stop) {
            // Closing the lease alone races PID namespace teardown. Reap
            // listeners before advertising that the project has stopped.
            for (_, (mut child, _)) in std::mem::take(&mut previews) {
                if child.try_wait()?.is_none() {
                    child.kill()?;
                    child.wait()?;
                }
            }
        }
        let reply = match &req.action {
            Action::Fault(action) => controller
                .apply(action, nodes)
                .and_then(|_| snapshot(nodes, Instant::now() + Duration::from_secs(2))),
            Action::Preview(p) => {
                let existing = previews.contains_key(&p.name);
                preview::launch(&stream, p, &mut previews)
                    .map(|_| Status::idle(if existing { "preview" } else { "preview-new" }))
            }
            _ => dispatch(nodes, manifest, &mut links, &req),
        }
        .map(|mut s| {
            s.fault = controller.observe();
            s.previews = previews
                .iter()
                .map(|(n, (_, i))| (n.clone(), i.clone()))
                .collect();
            s.forwards = links.iter().map(|(f, _)| *f).collect();
            s.versions = versions.clone();
            s
        })
        .map_err(|e| format!("{e:#}"));
        let sent = writeln!(stream, "{}", serde_json::to_string(&reply)?).is_ok();
        if matches!(req.action, Action::Stop) {
            return Ok(());
        }
        if let Action::Preview(p) = &req.action
            && reply.as_ref().is_ok_and(|s| s.status == "preview-new")
        {
            // A new listener only survives the requesting CLI after its
            // host-side HTTP probe succeeds. Reopens never revoke a live URL.
            let mut ack = [0];
            let committed = sent
                && stream
                    .set_read_timeout(Some(Duration::from_secs(7)))
                    .is_ok()
                && stream.read_exact(&mut ack).is_ok()
                && ack == [1];
            if !committed
                && let Some((mut child, _)) = previews.remove(&p.name)
                && child.try_wait()?.is_none()
            {
                child.kill()?;
                child.wait()?;
            }
        }
        if sent
            && reply.is_ok()
            && let Action::Attach {
                forward: Some(f), ..
            } = req.action
        {
            links.push((f, stream));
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
    let marker = fs::File::open(".berth/owner")?;
    marker
        .try_lock()
        .context("another supervisor holds the owner marker")?;
    let versions = freenet::versions()?;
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
        let mut s = ready(&mut nodes, end, false, true)?;
        s.versions = versions.clone();
        serde_json::to_writer(io::stdout(), &s)?;
        writeln!(io::stdout())?;
        // EOF or a broken pipe before acknowledgement rolls back startup.
        let mut ack = [0];
        io::stdin().read_exact(&mut ack)?;
        ensure!(matches!(ack, [1] | [2]), "startup cancelled");
        serve(&mut nodes, listener, &manifest, versions, ack == [2])
    })();
    if outcome.is_err() {
        freenet::stop(&mut nodes, Duration::from_secs(5))?;
    }
    state::clear_socket()?;
    outcome
}
fn owner(seconds: u64) -> Result<(UnixStream, i32, OwnedFd)> {
    ensure!(state::active()?, "project is not running. Run berth up");

    let stream = UnixStream::connect(state::SOCKET)
        .context("cannot reach supervisor. Check .berth/supervisor.log")?;
    stream.set_read_timeout(Some(Duration::from_secs(seconds + 14)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    verified_owner(stream)
}
fn verified_owner(stream: UnixStream) -> Result<(UnixStream, i32, OwnedFd)> {
    use rustix::process::{Pid, PidfdFlags, pidfd_open};
    use std::os::unix::fs::MetadataExt;
    let creds = getsockopt(&stream, PeerCredentials)?;
    let pid = creds.pid();
    ensure!(
        pid > 1 && creds.uid() == nix::unistd::geteuid().as_raw(),
        "unexpected supervisor credentials"
    );
    let fd = pidfd_open(
        Pid::from_raw(pid).context("invalid supervisor PID")?,
        PidfdFlags::empty(),
    )?;
    let base = std::path::PathBuf::from(format!("/proc/{pid}"));
    let lease = fs::metadata(".berth/lease")?;
    let marker = fs::metadata(".berth/owner")?;
    let held = fs::read_dir(base.join("fd"))?
        .flatten()
        .filter_map(|e| fs::metadata(e.path()).ok())
        .any(|m| {
            [&lease, &marker]
                .iter()
                .any(|f| m.dev() == f.dev() && m.ino() == f.ino())
        });
    ensure!(
        held && fs::read_link(base.join("cwd"))? == env::current_dir()?
            && fs::read(base.join("cmdline"))?.split(|b| *b == 0).nth(1)
                == Some(b"__supervise".as_slice())
            && fs::read_to_string(base.join("status"))?
                .lines()
                .any(|l| l.starts_with("NSpid:") && l.split_whitespace().last() == Some("1")),
        "cannot verify project supervisor, check .berth/lease and control"
    );
    for kind in ["net", "pid", "user", "mnt"] {
        ensure!(
            fs::read_link(base.join("ns").join(kind))?
                != fs::read_link(Path::new("/proc/self/ns").join(kind))?,
            "expected private {kind} namespace"
        );
    }
    Ok((stream, pid, fd))
}
pub fn unregister(id: u16) -> Result<Status> {
    rpc(Action::Unregister(id), 3)
}
pub(crate) fn attach(
    manifest: &Manifest,
    node: u8,
    forward: Option<Forward>,
) -> Result<(OwnedFd, UnixStream)> {
    let (mut stream, _, fd) = owner(3).context("verify running namespace")?;
    let action = Action::Attach {
        protocol: 1,
        manifest: manifest.clone(),
        node,
        forward,
    };
    writeln!(
        stream,
        "{}",
        serde_json::to_string(&Request { action, seconds: 3 })?
    )?;
    let mut line = String::new();
    BufReader::new((&mut stream).take(65536)).read_line(&mut line)?;
    let reply: Reply = serde_json::from_str(&line)
        .context("access handshake failed. Run berth restart with this CLI")?;
    ensure!(
        reply.map_err(anyhow::Error::msg)?.status == "attached",
        "invalid access response"
    );
    Ok((fd, stream))
}
fn rpc(action: Action, seconds: u64) -> Result<Status> {
    let (mut stream, pid, _fd) = owner(seconds)?;

    serde_json::to_writer(&stream, &Request { action, seconds })?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let reply: Reply = serde_json::from_reader((&mut stream).take(1024 * 1024))?;
    let mut status = reply.map_err(anyhow::Error::msg)?;
    if matches!(status.status.as_str(), "running" | "degraded") {
        status.supervisor_pid = Some(pid);
    }
    Ok(status)
}
pub fn fault(action: crate::fault::Fault) -> Result<Status> {
    rpc(Action::Fault(action), 12)
        .context("fault request failed. Check berth ps and restart older supervisors")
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
pub fn down(seconds: u64, volumes: bool, path: &Path) -> Result<Status> {
    stop(seconds)?;
    if let Some(m) = state::load()?
        && (volumes || !m.network.persistent)
    {
        ensure!(
            volumes || Manifest::load(path)?.network_only() == m,
            "ephemeral state differs from manifest. Refusing automatic removal"
        );
        state::remove(&m)?;
    }
    inspect()
}
pub fn up(m: &Manifest, seconds: u64, restart: bool, index: Option<u8>) -> Result<Status> {
    start(m, seconds, restart, index, None)
}

// A scenario owns the write end until shutdown. Even SIGKILL of the
// runner closes this pipe, so a disposable supervisor cannot detach.
#[derive(Default)]
pub(crate) struct Trial(Option<(std::process::Child, std::process::ChildStdin)>);
impl Trial {
    pub fn launch(&mut self, m: &Manifest) -> Result<Status> {
        start(m, 90, false, None, Some(self))
    }
    pub fn finish(&mut self) -> Result<()> {
        use wait_timeout::ChildExt;
        if let Some((mut child, input)) = self.0.take() {
            let stopped = stop(8);
            drop(input);
            let exit = child
                .wait_timeout(Duration::from_secs(15))?
                .context("trial supervisor still exiting")?;
            stopped?;
            ensure!(
                exit.success() && !state::active()?,
                "trial shutdown failed: {exit}"
            );
        }
        Ok(())
    }
}
impl Drop for Trial {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn start(
    m: &Manifest,
    seconds: u64,
    restart: bool,
    index: Option<u8>,
    mut trial: Option<&mut Trial>,
) -> Result<Status> {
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
    let versions = freenet::versions()?;
    if restart {
        stop(8)?;
    }
    state::save(m, versions)?;
    state::private_dir(Path::new(state::NODES))?;
    let log = Path::new(".berth/supervisor.log");
    state::regular(log)?;
    let end = Instant::now() + Duration::from_secs(seconds);
    // Small isolated rings can stall after relay rejection even with
    // responsive APIs. Reserve one fresh bootstrap within a long deadline.
    let first = if seconds >= 40 { seconds / 2 } else { seconds };
    let mut launch = |log: &Path, budget| spawn(log, budget, trial.as_deref_mut());
    match launch(log, first) {
        Err(e)
            if (e
                .to_string()
                .to_ascii_lowercase()
                .contains("address already in use")
                || (first < seconds && e.to_string().contains("readiness timed out")))
                && Instant::now() < end
                && !state::active()? =>
        {
            eprintln!("Initial bootstrap failed. Retrying once in a fresh private namespace");
            launch(
                log,
                end.saturating_duration_since(Instant::now())
                    .as_secs()
                    .max(1),
            )
            .context("retry in a fresh namespace after failed bootstrap")
        }
        result => result,
    }
}
fn spawn(log: &Path, seconds: u64, trial: Option<&mut Trial>) -> Result<Status> {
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
    if let Some(owner) = trial {
        input.write_all(&[2])?;
        owner.0 = Some((proc, input));
    } else {
        input.write_all(&[1])?;
    }
    Ok(s)
}

pub fn instance() -> Result<String> {
    let (_socket, pid, _pin) = owner(3)?;
    generation(pid)
}

// Namespace inodes are reusable even immediately after stop/start. Bind
// observations and ongoing app operations to the same verified owner.
// The caller keeps the authenticated connection and pidfd open.
fn generation(pid: i32) -> Result<String> {
    let net = fs::read_link(format!("/proc/{pid}/ns/net"))?;
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    generation_id(&boot, pid, &stat, &net)
}

fn generation_id(boot: &str, pid: i32, stat: &str, net: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    // comm (field 2) may contain spaces or parentheses. Field 22 is
    // starttime in ticks since boot. Never export boot IDs or command names.
    let start: u64 = stat
        .rsplit_once(')')
        .context("missing process identity")?
        .1
        .split_ascii_whitespace()
        .nth(19)
        .context("missing process start time")?
        .parse()?;
    let id = Sha256::digest(format!("{} {pid} {start} {}", boot.trim(), net.display()));
    Ok(hex::encode(&id[..12]))
}

#[test]
fn namespace_reuse_does_not_alias_generations() {
    let net = Path::new("net:[111]");
    let stat = |t| format!("99 (berth) worker) S {} {t} 17", "0 ".repeat(18));
    let a = generation_id("boot1", 99, &stat(100), net).unwrap();
    assert_ne!(a, generation_id("boot1", 99, &stat(101), net).unwrap());
    assert_ne!(a, generation_id("boot2", 99, &stat(100), net).unwrap());
    assert_ne!(a, generation_id("boot1", 100, &stat(100), net).unwrap());
}

pub(crate) fn preview(
    name: &str,
    key: &str,
    revision: &str,
    adapter: &str,
) -> Result<(preview::Info, Option<UnixStream>)> {
    let (mut stream, _, _pin) = owner(3)?;
    let action = Action::Preview(preview::Launch {
        name: name.into(),
        key: key.into(),
        revision: revision.into(),
        adapter: adapter.into(),
    });
    writeln!(
        stream,
        "{}",
        serde_json::to_string(&Request { action, seconds: 3 })?
    )?;
    preview::send(&stream)?;
    let mut line = String::new();
    BufReader::new((&stream).take(65536)).read_line(&mut line)?;
    let reply: Reply = serde_json::from_str(&line)?;
    let mut status = reply.map_err(anyhow::Error::msg)?;
    let info = status
        .previews
        .remove(name)
        .context("missing preview listener")?;
    Ok((info, (status.status == "preview-new").then_some(stream)))
}

/// A single read-only Inspect request. Unlike owner(), this must never
/// create the lifecycle lease or queue indefinitely behind a restart.
pub(crate) fn sample(cancel: &std::sync::atomic::AtomicBool) -> Result<(String, Status)> {
    use nix::sys::socket::{AddressFamily, SockFlag, SockType, UnixAddr, connect, socket};
    let fd = socket(
        AddressFamily::Unix,
        SockType::Stream,
        SockFlag::SOCK_CLOEXEC | SockFlag::SOCK_NONBLOCK,
        None,
    )?;
    use std::os::fd::AsRawFd;
    connect(fd.as_raw_fd(), &UnixAddr::new(state::SOCKET)?)?;
    let (mut stream, pid, _pin) = verified_owner(fd.into())?;
    let generation = generation(pid)?;
    stream.write_all(&serde_json::to_vec(&Request {
        action: Action::Inspect,
        seconds: 1,
    })?)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut reply = Vec::new();
    let deadline = Instant::now() + Duration::from_millis(1450);
    loop {
        ensure!(
            !cancel.load(std::sync::atomic::Ordering::Relaxed) && Instant::now() < deadline,
            "sample interrupted"
        );
        let mut buf = [0; 8192];
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                ensure!(reply.len() + n <= 1024 * 1024, "oversize supervisor reply");
                reply.extend_from_slice(&buf[..n])
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                poll(&mut [PollFd::new(stream.as_fd(), PollFlags::POLLIN)], 40u16)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    let result: Reply = serde_json::from_slice(&reply)?;
    let status = result.map_err(|_| anyhow::anyhow!("supervisor failed"))?;
    Ok((generation, status))
}

/// Sample only direct children of the verified supervisor. Require an
/// exact match on namespace PIDs to avoid reporting a partial RSS total.
pub(crate) fn ready_rss(s: &Status) -> Result<u64> {
    let (_link, pid, _pin) = owner(3)?;
    ensure!(Some(pid) == s.supervisor_pid, "supervisor changed");
    let mut expected = std::collections::BTreeSet::new();
    for node in &s.nodes {
        expected.insert(node.namespace_pid.context("missing child")?);
    }
    let mut total = 0;
    let net = fs::read_link(format!("/proc/{pid}/ns/net"))?;
    for child in fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))?.split_whitespace()
    {
        let child = child.parse::<u32>()?;
        let status = fs::read_to_string(format!("/proc/{child}/status"))?;
        let field = |key: &str| {
            status
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .context("missing proc field")
        };
        let inner = field("NSpid:")?
            .split_whitespace()
            .last()
            .context("namespace PID")?
            .parse::<u32>()?;
        ensure!(
            expected.remove(&inner)
                && field("PPid:")?.trim() == pid.to_string()
                && fs::read_link(format!("/proc/{child}/ns/net"))? == net,
            "unexpected child"
        );
        total += field("VmRSS:")?
            .split_whitespace()
            .next()
            .context("VmRSS")?
            .parse::<u64>()?
            * 1024;
    }
    ensure!(expected.is_empty(), "missing child");
    Ok(total)
}
