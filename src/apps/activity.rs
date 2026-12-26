//! Best-effort, bounded observation journal. Never used for deployment decisions.
use super::*;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

const PATH: &str = ".berth/builds/activity-v1";
const LIMIT: usize = 96;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Build,
    Deploy,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Started,
    Ok,
    Failed,
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    #[default]
    Command,
    Syntax,
    Frontend,
    Rust,
    MissingTool,
    Review,
    Artifact,
    Identity,
    Network,
    Verification,
}
impl Reason {
    pub fn label(self) -> &'static str {
        match self {
            Self::Command => "command failed; check watcher stderr",
            Self::Syntax => "syntax error in build input",
            Self::Frontend => "frontend compilation error",
            Self::Rust => "Rust compilation error",
            Self::MissingTool => "missing build tool or input",
            Self::Review => "review changed inputs and run berth trust",
            Self::Artifact => "invalid or incomplete artifacts",
            Self::Identity => "contract identity changed",
            Self::Network => "network unavailable",
            Self::Verification => "deployment unconfirmed",
        }
    }
    fn detect(&mut self, line: &str) {
        let s = line.to_ascii_lowercase();
        if s.contains("syntaxerror")
            || s.contains("syntax error")
            || s.contains("unexpected token")
            || s.contains("expected identifier")
            || s.contains("unexpected keyword")
            || s.contains("expected a valid")
        {
            *self = Self::Syntax
        } else if *self == Self::Command {
            if s.contains("vite:") || s.contains("error ts") || s.contains("error during build") {
                *self = Self::Frontend
            } else if s.contains("error[e") || s.contains("could not compile") {
                *self = Self::Rust
            } else if s.contains("not found") || s.contains("no such file") {
                *self = Self::MissingTool
            }
        }
    }
}

// Tee bytes to the existing diagnostic stream. Never store a line or arguments
// in metadata. Poll nonblocking so a grandchild holding stderr cannot delay exit.
pub(super) struct Output {
    input: UnixStream,
    line: Vec<u8>,
    pub reason: Reason,
}
impl Output {
    pub fn pair() -> std::io::Result<(Self, UnixStream)> {
        let (input, out) = UnixStream::pair()?;
        input.set_nonblocking(true)?;
        Ok((
            Self {
                input,
                line: Vec::new(),
                reason: Reason::Command,
            },
            out,
        ))
    }
    pub fn drain(&mut self) -> bool {
        let mut buf = [0; 8192];
        for _ in 0..64 {
            let Ok(n) = self.input.read(&mut buf) else {
                return false;
            };
            if n == 0 {
                return false;
            }
            let _ = std::io::stderr().write_all(&buf[..n]);
            for &b in &buf[..n] {
                if b == b'\n' || self.line.len() == 4096 {
                    self.reason.detect(&String::from_utf8_lossy(&self.line));
                    self.line.clear();
                } else {
                    self.line.push(b)
                }
            }
        }
        true
    }
    pub fn finish(mut self) -> Reason {
        self.drain();
        self.reason.detect(&String::from_utf8_lossy(&self.line));
        self.reason
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attempt {
    pub id: u64,
    pub app: String,
    pub phase: Phase,
    pub started_ms: u64,
    pub finished_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub result: Outcome,
    pub reason: Option<Reason>,
    pub exit_code: Option<i32>,
    pub revision: Option<String>,
    pub generation: Option<String>,
}
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct History {
    pub dropped: u64,
    pub attempts: Vec<Attempt>,
}
pub(crate) fn history() -> Result<History> {
    let p = Path::new(PATH);
    state::regular(p)?;
    if !p.try_exists()? {
        return Ok(History::default());
    }
    ensure!(
        p.metadata()?.len() <= 128 * 1024,
        "oversize activity record"
    );
    let h: History = read(p)?;
    ensure!(h.attempts.len() <= LIMIT, "too many attempts");
    Ok(h)
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(super) fn track(
    job: &Job,
    n: &str,
    phase: Phase,
    revision: Option<String>,
    run: impl FnOnce() -> Result<String>,
) -> Result<String> {
    // Job::batch holds the application writer lock, even across watch rebuilds.
    let mut h = history().unwrap_or_default();
    if h.attempts.len() == LIMIT {
        h.attempts.remove(0);
        h.dropped = h.dropped.saturating_add(1);
    }
    let start = Instant::now();
    let started_ms = now();
    let id = h
        .attempts
        .last()
        .map_or(started_ms, |e| started_ms.max(e.id.saturating_add(1)));
    h.attempts.push(Attempt {
        id,
        app: n.into(),
        phase,
        started_ms,
        finished_ms: None,
        duration_ms: None,
        result: Outcome::Started,
        reason: None,
        exit_code: None,
        revision,
        generation: job.session.clone(),
    });
    let path = Path::new(PATH);
    let _ = save(path, &h);
    let result = run();
    if let Some(a) = h.attempts.last_mut() {
        a.finished_ms = Some(now());
        a.duration_ms = Some(start.elapsed().as_millis() as u64);
        match &result {
            Ok(value) => {
                a.result = Outcome::Ok;
                if phase == Phase::Build {
                    a.revision = Some(value.clone())
                }
            }
            Err(e) => {
                a.result = Outcome::Failed;
                let msg = e.to_string();
                a.reason = Some(if let Some(exit) = e.downcast_ref::<BuildExit>() {
                    a.exit_code = exit.0.code();
                    exit.1
                } else if msg.contains("identity changed") {
                    Reason::Identity
                } else if msg.contains("review files") {
                    Reason::Review
                } else if msg.starts_with("launch ") || msg.starts_with("watch ") {
                    Reason::MissingTool
                } else if msg.contains("network") {
                    Reason::Network
                } else if phase == Phase::Deploy {
                    Reason::Verification
                } else {
                    Reason::Artifact
                });
            }
        }
    }
    if save(path, &h).is_err() {
        eprintln!("activity unavailable. Check .berth/builds permissions")
    }
    result
}
