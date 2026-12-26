use super::*;
use ratatui::{
    Frame,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};

fn flag(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "yes",
        Some(false) => "no",
        None => "?",
    }
}
fn short(s: &str) -> String {
    s.chars().take(10).collect()
}
fn clock(ms: u64) -> String {
    let t = ms / 1000;
    format!("{:02}:{:02}:{:02}", t / 3600 % 24, t / 60 % 60, t % 60)
}
fn age(ms: Option<u64>, elapsed: Duration) -> String {
    ms.map_or("?".into(), |n| {
        let d = Duration::from_millis(n).saturating_add(elapsed);
        if d.as_secs() >= 3 {
            format!("STALE {}s", d.as_secs())
        } else {
            format!("{}ms", d.as_millis())
        }
    })
}
struct Row {
    id: String,
    text: String,
    detail: String,
    bad: bool,
}
fn node(n: &Node, elapsed: Duration) -> Row {
    let peers = n.neighbors.as_ref().map_or("?".into(), |v| {
        if v.is_empty() {
            "none".into()
        } else {
            v.join(",")
        }
    });
    let count = n.reported.map_or("?".into(), |v| v.to_string());
    let age = age(n.age_ms, elapsed);
    let status = match n.responsive {
        Some(true) => "ok",
        Some(false) => "failed",
        None => "?",
    };
    Row {
        id: n.name.clone(),
        bad: n.error.is_some(),
        text: format!(
            "{:<8} {:<7} {:<7} {:<6} {:>2}  {:<9} {}",
            n.name, n.role, n.process, status, count, age, peers
        ),
        detail: format!(
            "{} / {} / {}\nSupervisor child + fdev diagnostics at {} UTC ({age})\n{}\nPeer ID {}\nReported {count} / matched outgoing {peers}",
            n.name,
            n.role,
            n.process,
            status_time(n.observed_at_ms),
            n.error.unwrap_or(if n.responsive == Some(true) {
                "responsive"
            } else {
                "no probe"
            }),
            n.peer_id.as_deref().unwrap_or("?")
        ),
    }
}
fn status_time(t: Option<u64>) -> String {
    t.map_or("?".into(), clock)
}
fn app(a: &App) -> Row {
    let failed = |v: &Option<Attempt>| {
        v.as_ref()
            .is_some_and(|a| a.result == activity::Outcome::Failed)
    };
    let bad =
        failed(&a.build) || failed(&a.deploy) || a.incomplete == Some(true) || a.pending.is_some();
    let mut detail = format!(
        "{} / build index {}\nIncomplete {} / preview listener {} / availability unknown",
        a.name,
        a.built.as_deref().unwrap_or("?"),
        flag(a.incomplete),
        flag(a.preview_listener)
    );
    for job in [&a.build, &a.deploy].into_iter().flatten() {
        detail.push_str(&format!(
            "\n{} #{} at {} UTC, end {} UTC\n{}",
            attempt_label(job),
            job.id,
            clock(job.started_ms),
            status_time(job.finished_ms),
            job.revision.as_deref().unwrap_or("no revision")
        ));
    }
    let mut deployed = "?".into();
    if let Some(d) = &a.deployed {
        let t = d.verified_at_s.map(|v| v.saturating_mul(1000));
        let reader = d.reader.as_deref().unwrap_or("?");
        deployed = format!(
            "{} {} / {} {} UTC",
            short(&d.revision),
            d.mode,
            reader,
            status_time(t)
        );
        detail.push_str(&format!(
            "\nLast verified {} (browser {}) via {} / {} at {} UTC (Unix {}s)\n{}\n{}",
            d.mode,
            d.browser_location.unwrap_or("none"),
            d.writer,
            reader,
            status_time(t),
            d.verified_at_s.unwrap_or_default(),
            d.key,
            d.revision
        ));
    }
    if let Some(d) = &a.pending {
        detail.push_str(&format!(
            "\nPending / unconfirmed\n{}\n{}",
            d.key, d.revision
        ))
    }
    let build = a.build.as_ref().map_or_else(
        || {
            if a.incomplete == Some(true) {
                "incomplete".into()
            } else {
                "?".into()
            }
        },
        |v| format!("{:?}", v.result),
    );
    let issue = if a.pending.is_some() {
        "pending "
    } else if failed(&a.deploy) {
        "deploy failed "
    } else {
        ""
    };
    Row {
        id: format!("app-{}", a.name),
        bad,
        text: format!("{:<12} {:<10} {issue}{deployed}", a.name, build),
        detail,
    }
}
fn event(e: &Event) -> Row {
    let text = format!(
        "{} {:<5} {:<10} {}",
        clock(e.time_ms),
        e.severity,
        e.source,
        e.description
    );
    Row {
        id: e.id.clone(),
        detail: format!("{text}\n{} / Unix {} ms", e.id, e.time_ms),
        bad: e.severity == "error",
        text,
    }
}
fn issues(s: &Snapshot) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(f) = &s.fault {
        out.push(f.to_string())
    }
    for a in &s.applications {
        for j in [&a.build, &a.deploy].into_iter().flatten() {
            if j.result == activity::Outcome::Failed {
                out.push(format!("{}  {}", a.name, attempt_label(j)))
            }
        }
        if a.pending.is_some() {
            out.push(format!("{}  pending, unverified", a.name))
        }
    }
    for (key, result) in &s.sources {
        if matches!(*result, "failed" | "unavailable") {
            out.push(format!("{key} {result}"))
        }
    }
    out
}
fn links(s: &Snapshot) -> String {
    if s.generation.is_none() {
        return format!(
            "{} requested / no live peer observations",
            s.configured_nodes
        );
    }

    format!(
        "connected {}   {} reciprocal   {} one-sided   {} unmatched",
        flag(s.connected),
        s.reciprocal.len(),
        s.one_sided.len(),
        s.unmatched
    )
}
const NODES: &str = "NODE     ROLE    PROCESS PROBE   N  AGE       OBSERVED";
const APPS: &str = "APP          BUILD      LAST VERIFIED / MODE / READER";
pub(super) fn plain(s: &Snapshot) -> String {
    let mut lines = vec![
        format!(
            "{} {}  {}  {} UTC  {}ms",
            s.project,
            s.project_id,
            s.state,
            clock(s.sampled_at_ms),
            s.duration_ms
        ),
        links(s),
    ];
    lines.extend(issues(s));
    lines.push(NODES.into());
    lines.extend(s.nodes.iter().map(|n| node(n, Duration::ZERO).text));
    lines.push(APPS.into());
    lines.extend(s.applications.iter().map(|a| app(a).text));
    lines.push(format!(
        "EVENTS UTC / {} dropped / {} bytes skipped",
        s.dropped_events, s.skipped_bytes
    ));
    lines.extend(s.events.iter().map(|e| event(e).text));
    lines.join("\n").replace('·', "-")
}
#[derive(Default)]
pub(super) struct View {
    tab: usize,
    selected: Option<String>,
    pos: usize,
    filter: String,
    editing: Option<String>,
    detail: bool,
    offset: u16,
    help: bool,
    paused: bool,
    pub frozen: bool,
    pub ascii: bool,
    pub theme: String,
}
pub(super) enum Action {
    Draw,
    Refresh,
    Quit,
}
impl View {
    fn rows(&self, s: &Snapshot, elapsed: Duration) -> Vec<Row> {
        let matches = |n: &str| n.contains(&self.filter);
        let mut rows = Vec::new();
        if self.tab == 0 || self.tab == 1 {
            rows.extend(
                s.nodes
                    .iter()
                    .filter(|n| matches(&n.name))
                    .map(|n| node(n, elapsed)),
            )
        }
        if self.tab == 0 || self.tab == 2 {
            rows.extend(s.applications.iter().filter(|a| matches(&a.name)).map(app))
        }
        if self.tab == 3 {
            rows.extend(s.events.iter().filter(|e| matches(&e.source)).map(event))
        }
        rows
    }
    fn select(&mut self, rows: &[Row], delta: isize) {
        if self.tab == 3 && !self.paused {
            self.pos = rows.len().saturating_sub(1)
        } else if let Some(i) = rows
            .iter()
            .position(|r| Some(&r.id) == self.selected.as_ref())
        {
            self.pos = i
        }
        self.pos = self
            .pos
            .saturating_add_signed(delta)
            .min(rows.len().saturating_sub(1));
        self.selected = rows.get(self.pos).map(|r| r.id.clone());
    }
    pub fn key(&mut self, k: KeyEvent, s: Option<&Snapshot>) -> Action {
        use KeyCode::*;
        if k.code == Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Quit;
        }
        if let Some(buf) = &mut self.editing {
            match k.code {
                Esc => self.editing = None,
                Enter => {
                    self.filter = std::mem::take(buf);
                    self.editing = None;
                    self.pos = 0;
                    self.selected = None
                }
                Backspace => {
                    buf.pop();
                }
                Char(c) if !c.is_control() && buf.len() < 64 => buf.push(c),
                _ => {}
            }
            return Action::Draw;
        }
        match k.code {
            Char('q') => return Action::Quit,
            Char('?') => self.help = !self.help,
            Esc if self.help => self.help = false,
            Esc if self.detail => self.detail = false,
            Esc => self.filter.clear(),
            Char('/') => self.editing = Some(self.filter.clone()),
            Char(' ') => self.frozen = !self.frozen,
            Char('r') => return Action::Refresh,
            Char('f') => self.paused = false,
            PageDown if self.detail => self.offset = self.offset.saturating_add(5),
            PageUp if self.detail => self.offset = self.offset.saturating_sub(5),
            Enter => {
                self.offset = 0;
                self.detail = !self.detail;
                self.paused = true
            }
            Tab | Char('1'..='4') => {
                self.tab = match k.code {
                    Char(c) => c as usize - '1' as usize,
                    _ => (self.tab + 1) % 4,
                };
                self.detail = false;
                self.help = false;
                self.selected = None;
                self.pos = 0;
                self.paused = false;
            }
            Down | Up | Char('j' | 'k') => {
                self.offset = 0;
                self.paused = true;
                let delta = if matches!(k.code, Down | Char('j')) {
                    1
                } else {
                    -1
                };
                if let Some(s) = s {
                    self.select(&self.rows(s, Duration::ZERO), delta)
                }
            }
            _ => {}
        }
        Action::Draw
    }
    pub fn render(&mut self, f: &mut Frame, m: &Manifest, s: Option<&Snapshot>, elapsed: Duration) {
        let area = f.area();
        let (w, h) = (area.width as usize, area.height as usize);
        let mono = self.theme == "mono";
        let light = self.theme == "light";
        let style = |bad: bool| {
            let b = Style::new().add_modifier(Modifier::BOLD);
            if mono {
                b
            } else {
                b.fg(match (bad, light) {
                    (true, true) => Color::Red,
                    (true, false) => Color::Yellow,
                    (false, true) => Color::Blue,
                    _ => Color::Cyan,
                })
            }
        };
        let normal = Style::new();
        let draw = |frame: &mut Frame<'_>, text: &str| {
            frame.render_widget(
                Paragraph::new(text.to_string()).wrap(Wrap { trim: false }),
                area,
            )
        };
        if w < 60 || h < 16 {
            return draw(f, "Resize to 60x16 / q quit");
        }
        if self.help {
            return draw(
                f,
                "Berth / keys\n1 Overview   2 Nodes   3 Apps   4 Events   Tab next\nj/k or arrows move   Enter detail   Esc back / clear\n/ filter by source   Enter apply   Esc cancel\nf follow events   Space freeze display   r refresh\n? help   q or Ctrl-C quit viewer\n\nN = reported peers. Lists show matched outgoing links.\n? = unknown. STALE = at least 3s old. Times UTC.\nVerified = historical reader check, not availability.\nStarted = no completion recorded yet.",
            );
        }
        let Some(s) = s else {
            return draw(
                f,
                &format!("BERTH  {}  Sampling...   q quit", m.project.name),
            );
        };
        let rows = self.rows(s, elapsed);
        self.select(&rows, 0);
        let mut lines = Vec::new();
        let mut add = |text: String, st: Style| {
            lines.push(Line::styled(
                if self.ascii {
                    text.replace('·', "-")
                } else {
                    text
                },
                st,
            ))
        };
        let stale = elapsed >= Duration::from_secs(3);
        let state = if self.frozen { "FROZEN " } else { "" };
        add(
            format!(
                "{state}{}  {}  {}  {}  {}ms",
                s.state,
                age(Some(0), elapsed),
                if w < 100 {
                    short(&s.project)
                } else {
                    s.project.clone()
                },
                s.project_id,
                s.duration_ms
            ),
            style(stale || self.frozen || s.state != "running"),
        );
        add(
            format!(
                "1 Overview   2 Nodes   3 Apps   4 Events     [{}]",
                ["Overview", "Nodes", "Apps", "Events"][self.tab]
            ),
            normal,
        );
        let summary = if w >= 100 {
            format!(
                "{}    {} requested    {}   {} UTC",
                links(s),
                s.configured_nodes,
                s.generation.as_deref().unwrap_or("?"),
                clock(s.sampled_at_ms)
            )
        } else {
            links(s)
        };
        add(summary, normal);
        let issues = issues(s);
        for text in issues.iter().take(2) {
            add(text.clone(), style(true))
        }
        let used = 3 + issues.len().min(2);
        let footer = if let Some(buf) = &self.editing {
            format!("Filter /{buf}_  Enter apply  Esc cancel")
        } else if self.detail {
            "PgUp/PgDn scroll   Esc back   q quit".into()
        } else if !self.filter.is_empty() {
            format!("/{}   Esc clear  ? help  q quit", self.filter)
        } else {
            "j/k move  Enter detail  / filter  Space freeze  ?  q quit".into()
        };
        if self.detail
            && let Some(row) = rows.get(self.pos)
        {
            let text = if self.ascii {
                row.detail.replace('·', "-")
            } else {
                row.detail.clone()
            };
            // Identifiers and labels in this projection are single-column.
            // Split long hashes without dropping the tail in a narrow pane.
            let wrapped: Vec<Line> = text
                .lines()
                .flat_map(|line| {
                    line.chars()
                        .collect::<Vec<_>>()
                        .chunks(w)
                        .map(|chunk| Line::from(chunk.iter().collect::<String>()))
                        .collect::<Vec<_>>()
                })
                .collect();
            let count = wrapped.len();
            let paragraph = Paragraph::new(wrapped);
            let height = h - used - 1;
            self.offset = self.offset.min(count.saturating_sub(height) as u16);
            f.render_widget(
                paragraph.scroll((self.offset, 0)),
                Rect::new(0, used as u16, area.width, (h - used - 1) as u16),
            );
        } else {
            let heading = match self.tab {
                2 => APPS.to_string(),
                3 => format!(
                    "UTC {} / {} dropped / {} bytes skipped",
                    if self.paused { "scroll" } else { "follow" },
                    s.dropped_events,
                    s.skipped_bytes
                ),
                _ => NODES.to_string(),
            };
            add(format!("  {heading}"), style(false));
            let overview = self.tab == 0;
            let extra = if overview && h >= 24 { 6 } else { 0 };
            let room = h - used - 2 - extra - usize::from(overview);
            let start = self.pos.saturating_add(1).saturating_sub(room);
            if rows.is_empty() {
                add("No observations".into(), normal)
            }
            let mut heading = false;
            for (i, row) in rows.iter().enumerate().skip(start).take(room) {
                if overview && !heading && row.id.starts_with("app-") {
                    heading = true;
                    add(format!("  {APPS}"), style(false))
                }
                let prefix = if self.pos != i {
                    "  "
                } else if self.ascii {
                    "> "
                } else {
                    "› "
                };
                add(
                    format!("{prefix}{}", row.text),
                    if row.bad {
                        style(true)
                    } else if self.pos == i {
                        style(false)
                    } else {
                        normal
                    },
                );
            }
            if extra > 0 {
                add(
                    format!(
                        "RECENT UTC   {} dropped   {} bytes skipped",
                        s.dropped_events, s.skipped_bytes
                    ),
                    style(false),
                );
                for e in s
                    .events
                    .iter()
                    .filter(|e| e.source.contains(&self.filter))
                    .rev()
                    .take(extra - 1)
                {
                    add(
                        event(e).text,
                        if e.severity == "error" {
                            style(true)
                        } else {
                            normal
                        },
                    );
                }
            }
        }
        f.render_widget(Paragraph::new(lines), area);
        f.render_widget(
            Paragraph::new(footer).style(style(false)),
            Rect::new(0, area.height - 1, area.width, 1),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};
    fn frame(v: &mut View, s: &Snapshot, w: u16, h: u16, seconds: u64) -> String {
        let m = toml::from_str("schema_version=1\n[project]\nname='lab'").unwrap();
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| v.render(f, &m, Some(s), Duration::from_secs(seconds)))
            .unwrap();
        let buf = t.backend().buffer();
        buf.content
            .iter()
            .map(|c| {
                assert_eq!(c.fg, Color::Reset);
                c.symbol()
            })
            .collect()
    }
    fn press(v: &mut View, s: &Snapshot, key: KeyCode) {
        v.key(KeyEvent::new(key, KeyModifiers::NONE), Some(s));
    }
    #[test]
    fn resize_age_selection_and_input() {
        use KeyCode::*;
        let mut s = Snapshot {
            state: "stopped",
            project: "harbor".into(),
            ..Default::default()
        };
        let mut v = View {
            theme: "mono".into(),
            ascii: true,
            ..Default::default()
        };
        assert!(frame(&mut v, &s, 40, 12, 0).contains("Resize"));
        assert!(frame(&mut v, &s, 60, 16, 0).contains("stopped"));
        s.applications = vec![
            App {
                name: "first".into(),
                ..Default::default()
            },
            App {
                name: "second".into(),
                ..Default::default()
            },
        ];
        press(&mut v, &s, Char('3'));
        press(&mut v, &s, Down);
        s.applications.insert(
            0,
            App {
                name: "early".into(),
                ..Default::default()
            },
        );
        let text = frame(&mut v, &s, 80, 24, 1);
        assert!(text.contains("> second"));
        s.applications.pop();
        assert!(frame(&mut v, &s, 120, 36, 2).contains("> first"));
        press(&mut v, &s, Char(' '));
        assert!(frame(&mut v, &s, 60, 16, 4).contains("FROZEN stopped  STALE"));
        for key in [Char('/'), Char('q'), Char(' '), Char('海')] {
            press(&mut v, &s, key)
        }
        assert!(frame(&mut v, &s, 60, 16, 4).contains("q 海"));
        press(&mut v, &s, Enter);
        assert!(frame(&mut v, &s, 60, 16, 4).contains("No observations"));
        assert!(v.frozen);
    }
    #[test]
    fn scroll_anchor_and_limit() {
        let mut c = Collector::default();
        let mut v = View {
            tab: 3,
            ..Default::default()
        };
        for i in 0..1000 {
            c.event("node-1", "warn", format!("record {i}"))
        }
        assert_eq!(c.dropped, 936);
        let mut s = Snapshot {
            events: c.events.into(),
            ..Default::default()
        };
        let mut rows = v.rows(&s, Duration::ZERO);
        v.select(&rows, 0);
        assert_eq!(v.pos, 63);
        press(&mut v, &s, KeyCode::Up);
        s.events.remove(0);
        rows = v.rows(&s, Duration::ZERO);
        v.select(&rows, 0);
        assert_eq!(v.pos, 61);
        press(&mut v, &s, KeyCode::Char('f'));
        v.select(&rows, 0);
        assert_eq!(v.pos, 62);
    }
}
