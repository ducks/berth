use crate::{freenet, state};
use anyhow::{Result, ensure};
use std::io::Write;
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    os::unix::fs::MetadataExt,
    path::Path,
    thread,
    time::Duration,
};

#[derive(Default)]
struct Cursor {
    inode: u64,
    offset: u64,
}
fn read(i: u8, pos: &mut Cursor, tail: Option<usize>, json: bool) -> Result<()> {
    let home = freenet::home(i);
    if !home.try_exists()? {
        return Ok(());
    }
    state::private_dir(&home)?;
    let log = home.join("log");
    let mut files = vec![];
    if log.try_exists()? {
        state::private_dir(&log)?;
        for ent in fs::read_dir(log)? {
            let e = ent?;
            if e.file_name().to_string_lossy().starts_with("freenet.2") {
                files.push(e.path())
            }
        }
    }
    files.sort();
    let path = files.pop().unwrap_or_else(|| home.join("startup.log"));
    if !path.try_exists()? {
        return Ok(());
    }
    state::regular(&path)?;
    let mut f = File::open(path)?;
    let m = f.metadata()?;
    if m.ino() != pos.inode || m.len() < pos.offset {
        pos.inode = m.ino();
        pos.offset = 0;
    }
    if tail.is_some() {
        pos.offset = m.len().saturating_sub(1024 * 1024);
    }
    f.seek(SeekFrom::Start(pos.offset))?;
    let mut buffer = VecDeque::new();
    let mut reader = BufReader::new(f.take((m.len() - pos.offset).min(1024 * 1024)));
    loop {
        let mut line = vec![];
        let n = (&mut reader).take(16384).read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        pos.offset += n as u64;
        if tail == Some(buffer.len()) {
            buffer.pop_front();
        }
        if tail != Some(0) {
            buffer.push_back(line);
        }
    }
    for bytes in buffer {
        let s = String::from_utf8_lossy(&bytes);
        let msg = s.trim_end();
        let lower = msg.to_ascii_lowercase();
        let msg = if [
            "private_key",
            "private key",
            "bearer ",
            "password",
            "secret=",
            "token=",
        ]
        .iter()
        .any(|k| lower.contains(k))
        {
            "[redacted]"
        } else {
            msg
        };
        if json {
            writeln!(
                std::io::stdout(),
                "{}",
                serde_json::json!({"node":format!("node-{i}"),"message":msg})
            )?;
        } else {
            writeln!(std::io::stdout(), "node-{i} | {msg}")?;
        }
    }
    Ok(())
}
pub fn show(count: u8, index: Option<u8>, tail: usize, follow: bool, json: bool) -> Result<()> {
    ensure!(index.is_none_or(|i| i > 0 && i <= count), "unknown node");
    let mut cursors: Vec<_> = (1..=count)
        .filter(|i| index.is_none_or(|v| v == *i))
        .map(|i| (i, Cursor::default()))
        .collect();
    let mut initial = Some(tail);
    loop {
        for dir in [state::ROOT, state::NODES] {
            if !Path::new(dir).try_exists()? {
                return Ok(());
            }
            state::private_dir(Path::new(dir))?;
        }
        for (i, pos) in &mut cursors {
            read(*i, pos, initial, json)?;
        }
        if !follow {
            return Ok(());
        }
        initial = None;
        thread::sleep(Duration::from_millis(400));
    }
}
