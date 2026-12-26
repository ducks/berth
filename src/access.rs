//! Single-threaded CLI namespace entry. Only the foreground relay ever
//! holds sockets on both sides, and it cannot choose a different destination.
use crate::{config::Manifest, freenet, runtime, state};
use anyhow::{Context, Result, ensure};
use nix::{
    poll::{PollFd, PollFlags, poll},
    sched::{CloneFlags as Ns, setns},
    sys::{
        signal::{SigSet, Signal, kill},
        signalfd::SignalFd,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    env,
    ffi::OsString,
    fs::File,
    io::{self, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    os::{
        fd::AsFd,
        unix::process::{CommandExt, ExitStatusExt},
    },
    path::Path,
    process::Command,
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Forward {
    pub node: u8,
    pub port: u16,
    pub local_port: u16,
}

fn verify(m: &Manifest, node: u8) -> Result<()> {
    ensure!((1..=m.network.nodes).contains(&node), "unknown node-{node}");
    ensure!(
        state::active()?,
        "project {:?} is not running. Run berth up",
        m.project.name
    );
    ensure!(
        state::load()?.as_ref() == Some(m),
        "missing or changed launch state. Restore the original manifest and metadata"
    );
    Ok(())
}

pub fn execute(lock: File, m: &Manifest, node: u8, cwd: &Path, argv: &[OsString]) -> Result<i32> {
    verify(m, node)?;
    if let Ok(expected) = env::var("BERTH_EXPECT_NET") {
        ensure!(runtime::instance()? == expected, "project network changed");
    }
    let (fd, _link) = runtime::attach(m, node, None)?;
    let root = env::current_dir()?;
    let base = root.join(freenet::home(node));
    state::private_dir(Path::new(state::NODES))?;
    state::private_dir(&base)?;
    let home = base.join("client");
    state::private_dir(&home)?;
    let mut cmd = Command::new(argv.first().context("expected -- PROGRAM [ARGS]")?);
    cmd.args(&argv[1..]).current_dir(cwd).env_clear();
    for key in [
        "PATH",
        "TERM",
        "COLORTERM",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "NO_COLOR",
        "TZ",
        "NIX_PROFILES",
        "SSL_CERT_FILE",
    ] {
        if let Some(v) = env::var_os(key) {
            cmd.env(key, v);
        }
    }
    let port = freenet::api(node).to_string();
    cmd.env("HOME", home)
        .env("BERTH_PROJECT", &m.project.name)
        .env("BERTH_PROJECT_ROOT", root)
        .env("BERTH_RUNTIME", "native")
        .env("BERTH_NODE", format!("node-{node}"))
        .env("BERTH_NODE_ID", node.to_string())
        .env("BERTH_API_ADDRESS", "127.0.0.1")
        .env("BERTH_API_PORT", &port)
        .env("WS_API_PORT", port)
        .env("MODE", "network");

    nix::sys::stat::umask(nix::sys::stat::Mode::from_bits_truncate(0o077));
    let mut signals = SigSet::empty();
    for sig in [
        Signal::SIGINT,
        Signal::SIGHUP,
        Signal::SIGTERM,
        Signal::SIGQUIT,
    ] {
        signals.add(sig);
    }
    let old = signals.thread_swap_mask(nix::sys::signal::SigmaskHow::SIG_BLOCK)?;
    let receiver = SignalFd::new(&signals)?;
    setns(
        fd,
        Ns::CLONE_NEWUSER | Ns::CLONE_NEWNET | Ns::CLONE_NEWNS | Ns::CLONE_NEWPID,
    )
    .context(
        "cannot enter project namespaces. Check Linux setns permissions and run berth doctor",
    )?;
    // SAFETY: the child performs only mask restoration and prctl before
    // exec. No allocation, shared locks or access to mutable parent state.
    unsafe {
        cmd.pre_exec(move || {
            old.thread_set_mask().map_err(io::Error::from)?;
            nix::sys::prctl::set_pdeathsig(Signal::SIGKILL).map_err(io::Error::from)
        });
    }
    let mut child = cmd.spawn().with_context(|| {
        format!(
            "cannot execute {:?} in node-{node}. Check PATH and permissions",
            cmd.get_program()
        )
    })?;
    drop(lock);
    // Only this thread waits. Even after exit the PID stays reserved until wait.
    let pid = nix::unistd::Pid::from_raw(child.id() as i32);
    use rustix::process::{Pid, PidfdFlags, pidfd_open};
    let child_fd =
        Pid::from_raw(pid.as_raw()).and_then(|id| pidfd_open(id, PidfdFlags::empty()).ok());
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status
                .code()
                .unwrap_or_else(|| 128 + status.signal().unwrap_or(1)));
        }
        let mut fds = vec![PollFd::new(receiver.as_fd(), PollFlags::POLLIN)];
        if let Some(ref child_fd) = child_fd {
            fds.push(PollFd::new(child_fd.as_fd(), PollFlags::POLLIN));
        }
        poll(&mut fds, child_fd.is_none().then_some(100u16))?;
        if fds[0].revents() == Some(PollFlags::POLLIN)
            && let Some(info) = receiver.read_signal()?
        {
            kill(pid, Signal::try_from(info.ssi_signo as i32)?)?;
        }
    }
}

fn connect(addr: SocketAddr) -> io::Result<TcpStream> {
    TcpStream::connect_timeout(&addr, Duration::from_secs(1))
}
fn pump(mut from: &TcpStream, mut to: &TcpStream) {
    if io::copy(&mut from, &mut to).is_err() {
        let _ = from.shutdown(Shutdown::Both);
    }
    let _ = to.shutdown(Shutdown::Write);
}
fn relay(client: TcpStream, addr: SocketAddr) -> io::Result<()> {
    let server = connect(addr)?;
    for stream in [&client, &server] {
        stream.set_read_timeout(Some(Duration::from_secs(120)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
    }
    thread::scope(|scope| -> io::Result<()> {
        thread::Builder::new().spawn_scoped(scope, || pump(&client, &server))?;
        pump(&server, &client);
        Ok(())
    })
}

pub fn forward(
    lock: File,
    m: &Manifest,
    node: u8,
    port: u16,
    local: u16,
    json: bool,
) -> Result<()> {
    verify(m, node)?;
    ensure!(
        (8000..=8999).contains(&port),
        "only development TCP ports 8000–8999 may be forwarded"
    );
    let host = TcpListener::bind((Ipv4Addr::LOCALHOST, local)).with_context(|| {
        format!("cannot bind host 127.0.0.1:{local}. Omit --local-port for automatic allocation")
    })?;
    host.set_nonblocking(true)?;
    let local_port = host.local_addr()?.port();
    let f = Forward {
        node,
        port,
        local_port,
    };
    let (fd, link) = runtime::attach(m, node, Some(f))?;
    setns(fd, Ns::CLONE_NEWUSER | Ns::CLONE_NEWNET)
        .context("cannot enter private network for forwarding")?;
    let dest = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    drop(
        connect(dest)
            .with_context(|| format!("no development listener at {dest} inside project"))?,
    );
    drop(lock);
    if json {
        writeln!(std::io::stdout(), "{}", serde_json::to_string(&f)?)?;
    } else {
        writeln!(
            std::io::stdout(),
            "Forwarding 127.0.0.1:{local_port} to project {dest} (node-{node}). Press Ctrl-C to stop."
        )?;
    }
    io::stdout().flush()?;
    let mut workers: Vec<thread::JoinHandle<()>> = vec![];
    loop {
        let mut fds = [
            PollFd::new(link.as_fd(), PollFlags::POLLIN),
            PollFd::new(host.as_fd(), PollFlags::POLLIN),
        ];
        poll(&mut fds, None::<u16>)?;
        if fds[0].revents() != Some(PollFlags::empty()) {
            break;
        }
        let (client, _) = match host.accept() {
            Ok(c) => c,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
            Err(e) => return Err(e.into()),
        };
        workers.retain(|h| !h.is_finished());
        if workers.len() < 16 {
            workers.push(thread::Builder::new().spawn(move || {
                if let Err(e) = relay(client, dest) {
                    eprintln!("forward to {dest}: {e}");
                }
            })?);
        }
    }
    drop(host);
    Ok(())
}
