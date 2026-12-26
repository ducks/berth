//! Hand a single bound loopback listener to an isolated supervisor child.
// No host-side forwarding service and no node API endpoint on the host.
use crate::{config, freenet, state};
use anyhow::{Context, Result, bail, ensure};
use nix::sys::socket::{ControlMessage, ControlMessageOwned, MsgFlags, recvmsg, sendmsg};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::{BufRead, BufReader, IoSlice, IoSliceMut, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
        unix::net::UnixStream,
    },
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info {
    pub host: String,
    pub adapter: String,
}
#[derive(Serialize, Deserialize)]
pub struct Launch {
    pub name: String,
    pub key: String,
    pub revision: String,
    pub adapter: String,
}
pub type Children = BTreeMap<String, (Child, Info)>;

pub fn send(mut stream: &UnixStream) -> Result<()> {
    let mut ack = [0];
    stream
        .read_exact(&mut ack)
        .context("preview handshake failed. Restart with this CLI")?;
    ensure!(ack == [1], "unsupported preview handshake");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    sendmsg::<()>(
        stream.as_raw_fd(),
        &[IoSlice::new(b"L")],
        &[ControlMessage::ScmRights(&[listener.as_raw_fd()])],
        MsgFlags::empty(),
        None,
    )?;
    Ok(())
}
fn receive(mut stream: &UnixStream) -> Result<TcpListener> {
    stream.write_all(&[1])?;
    let mut buf = nix::cmsg_space!([RawFd; 1]);
    let mut data = [0];
    let mut iov = [IoSliceMut::new(&mut data)];
    let msg = recvmsg::<()>(
        stream.as_raw_fd(),
        &mut iov,
        Some(&mut buf),
        MsgFlags::MSG_CMSG_CLOEXEC,
    )?;
    let mut fds = vec![];
    for c in msg.cmsgs()? {
        if let ControlMessageOwned::ScmRights(raw) = c {
            for fd in raw {
                // SAFETY: SCM_RIGHTS created a fresh owned descriptor for each entry.
                fds.push(unsafe { OwnedFd::from_raw_fd(fd) });
            }
        }
    }
    ensure!(fds.len() == 1, "expected one listener");
    let listener = TcpListener::from(fds.remove(0));
    ensure!(
        listener.local_addr()?.ip() == Ipv4Addr::LOCALHOST
            && nix::sys::socket::getsockopt(&listener, nix::sys::socket::sockopt::AcceptConn)?,
        "expected loopback listener"
    );
    Ok(listener)
}
pub fn launch(s: &UnixStream, p: &Launch, children: &mut Children) -> Result<()> {
    let listener = receive(s)?;
    ensure!(
        config::valid_name(&p.name)
            && p.revision.len() == 64
            && p.revision.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid preview"
    );
    if let Some((_, i)) = children.get(&p.name) {
        ensure!(i.adapter == p.adapter, "adapter changed. Restart project");
        return Ok(());
    }
    ensure!(children.len() < 32, "preview limit reached");
    let mut nonce = [0; 16];
    File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    let host = format!(
        "{}.localhost:{}",
        hex::encode(nonce),
        listener.local_addr()?.port()
    );
    let home = freenet::home(2).join("client");
    state::private_dir(&home)?;
    let index = Path::new(".berth/nodes/node-1/apps").join(format!("{}.json", p.name));
    let child = Command::new("python3")
        .args(["-I", "-B"])
        .arg(format!(".berth/builds/{}/preview.py", p.revision))
        .arg(&host)
        .arg(&p.key)
        .arg(index)
        .stdin(Stdio::from(OwnedFd::from(listener)))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_clear()
        .env("PATH", env::var_os("PATH").context("missing PATH")?)
        .env("HOME", home.canonicalize()?)
        .env("WS_API_PORT", freenet::api(2).to_string())
        .env("MODE", "network")
        .env("TMPDIR", home.canonicalize()?)
        .spawn()
        .context("start preview with python3 from supervisor PATH")?;
    children.insert(
        p.name.clone(),
        (
            child,
            Info {
                host,
                adapter: p.adapter.clone(),
            },
        ),
    );
    Ok(())
}
pub fn ready(i: &Info) -> Result<()> {
    let (name, port) = i.host.split_once(':').context("invalid preview address")?;
    ensure!(
        name.strip_suffix(".localhost")
            .is_some_and(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit())),
        "invalid origin"
    );
    let port = port.parse::<u16>()?;
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        let timeout = Duration::from_millis(600);
        if let Ok(mut sock) =
            TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), timeout)
        {
            sock.set_read_timeout(Some(timeout))?;
            let mut line = String::new();
            if write!(sock, "GET / HTTP/1.0\r\nHost: {}\r\n\r\n", i.host).is_ok()
                && BufReader::new(sock.take(256)).read_line(&mut line).is_ok()
                && line.split_whitespace().nth(1) == Some("200")
            {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(80));
    }
    bail!("preview did not serve index.html. Check preview.py and restart")
}
