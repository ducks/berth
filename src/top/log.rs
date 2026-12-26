//! The only information leaving a log cursor is the number of complete
//! WARN/ERROR records. Neither log bodies nor user-generated labels escape.
use super::*;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;

#[derive(Default)]
pub(super) struct Cursor {
    inode: Option<(u64, u64)>,
    pos: u64,
    prefix: Vec<u8>,
    skip: bool,
    anchor: Vec<u8>,
}
pub(super) const BYTES: u64 = 32768;
impl Cursor {
    pub fn scan(&mut self, path: &Path) -> Result<(usize, usize, u64)> {
        use std::io::ErrorKind;
        let Some(mut file) = open(path)? else {
            *self = Self::default();
            anyhow::bail!("log missing")
        };
        let m = file.metadata()?;
        let inode = Some((m.dev(), m.ino()));
        if self.inode != inode || self.pos > m.len() {
            *self = Self {
                inode,
                ..Default::default()
            };
        }
        // Also recognize copy-truncate followed by growth beyond the offset.
        if !self.anchor.is_empty() {
            file.seek(SeekFrom::Start(self.pos - self.anchor.len() as u64))?;
            let mut check = vec![0; self.anchor.len()];
            if let Err(e) = file.read_exact(&mut check)
                && e.kind() != ErrorKind::UnexpectedEof
            {
                return Err(e.into());
            }
            if self.anchor != check {
                *self = Self {
                    inode,
                    ..Default::default()
                }
            }
        }
        let skipped = m.len().saturating_sub(self.pos + BYTES);
        if skipped > 0 {
            self.pos += skipped;
            self.skip = true;
            self.prefix.clear();
            self.anchor.clear();
        }
        file.seek(SeekFrom::Start(self.pos))?;
        let mut buf = Vec::new();
        file.take(BYTES).read_to_end(&mut buf)?;
        self.pos += buf.len() as u64;
        self.anchor.extend_from_slice(&buf);
        self.anchor.drain(..self.anchor.len().saturating_sub(32));
        let (mut warnings, mut errors) = (0, 0);
        for b in buf {
            if b == b'\n' {
                if !self.skip {
                    let mut parts = self
                        .prefix
                        .split(|c| c.is_ascii_whitespace())
                        .filter(|s| !s.is_empty());
                    if parts.next().is_some_and(|s| {
                        s.len() >= 20 && s.get(10) == Some(&b'T') && s.ends_with(b"Z")
                    }) {
                        match parts.next() {
                            Some(b"WARN") => warnings += 1,
                            Some(b"ERROR") => errors += 1,
                            _ => {}
                        }
                    }
                }
                self.prefix.clear();
                self.skip = false
            } else if !self.skip && self.prefix.len() < 96 {
                self.prefix.push(b)
            }
        }
        Ok((warnings, errors, skipped))
    }
}
pub(super) fn file(i: u8) -> Result<PathBuf> {
    let base = crate::freenet::home(i);
    let log = base.join("log");
    if directory(&log)? {
        let mut newest = None;
        for (index, entry) in fs::read_dir(log)?.enumerate() {
            ensure!(index < 256, "too many log files");
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with("freenet.2") {
                newest = newest.max(Some(entry.path()))
            }
        }
        if let Some(path) = newest {
            return Ok(path);
        }
    }
    Ok(base.join("startup.log"))
}

#[test]
fn incremental_and_bounded() {
    use std::io::Write;
    let tmp = tempfile::tempdir_in(".").unwrap();
    let p = Path::new(tmp.path().file_name().unwrap()).join("node.log");
    let mut c = Cursor::default();
    let stamp = "2026-12-26T14:00:00Z";
    fs::write(&p, format!("{stamp} WARN canary\x1b]52;c;secret\x07")).unwrap();
    assert_eq!(c.scan(&p).unwrap(), (0, 0, 0));
    let mut f = OpenOptions::new().append(true).open(&p).unwrap();
    f.write_all(b"\xff\n").unwrap();
    assert_eq!(c.scan(&p).unwrap(), (1, 0, 0));
    assert_eq!(c.scan(&p).unwrap(), (0, 0, 0));
    fs::write(&p, format!("{stamp} ERROR {}\n", "a".repeat(100))).unwrap();
    assert_eq!(c.scan(&p).unwrap(), (0, 1, 0));
    fs::rename(&p, tmp.path().join("old")).unwrap();
    fs::write(
        &p,
        format!("{}\n{stamp} WARN safe\n", "x".repeat(8 * 1024 * 1024)),
    )
    .unwrap();
    let (w, e, n) = c.scan(&p).unwrap();
    assert_eq!((w, e), (1, 0));
    assert!(n > 8_000_000);
    fs::write(&p, b"").unwrap();
    assert_eq!(c.scan(&p).unwrap(), (0, 0, 0));
    fs::remove_file(&p).unwrap();
    assert!(c.scan(&p).is_err());
    std::os::unix::fs::symlink(tmp.path().join("old"), &p).unwrap();
    assert!(c.scan(&p).is_err());
}
