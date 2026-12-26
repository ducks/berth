//! One worker, one pending refresh and one latest snapshot. Terminal I/O stays
//! on the calling thread even when the supervisor is busy.
use super::*;
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    crossterm::{
        cursor::{Hide, Show},
        event::{self, Event, KeyEventKind},
        execute,
        terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
    },
};
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use std::sync::{
    Arc, Mutex,
    mpsc::{self, SyncSender},
};

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(std::io::stdout(), Show, LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}
struct Stop<'a>(&'a AtomicBool, &'a SyncSender<()>);
impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
        let _ = self.1.try_send(());
    }
}
fn collect(
    cancel: &AtomicBool,
    rx: mpsc::Receiver<()>,
    latest: &Mutex<Option<(Instant, Arc<Snapshot>)>>,
    mut sample: impl FnMut() -> Snapshot,
) {
    let mut delay = 1;
    while !cancel.load(Ordering::Relaxed) {
        let start = Instant::now();
        let s = sample();
        let unavailable = s.state == "unavailable";
        let Ok(mut slot) = latest.lock() else { return };
        *slot = Some((Instant::now(), Arc::new(s)));
        drop(slot);
        if !unavailable {
            delay = 1
        }
        let wait = Duration::from_secs(delay)
            .saturating_sub(start.elapsed())
            .max(Duration::from_millis(100));
        if unavailable {
            delay = (delay * 2).min(4)
        }
        // Coalesce requests during the in-flight sample. Limit key repeat.
        if rx.recv_timeout(wait).is_ok() && !cancel.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}
pub(super) fn run(path: &Path, m: &Manifest, theme: &str, ascii: bool) -> Result<()> {
    let cancel = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM, SIGHUP] {
        signal_hook::flag::register(signal, cancel.clone())?;
    }
    enable_raw_mode()?;
    let _screen = Screen;
    execute!(std::io::stdout(), EnterAlternateScreen, Hide)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    let mut view = view::View::default();
    view.ascii = ascii;
    view.theme = if std::env::var_os("NO_COLOR").is_some() {
        "mono"
    } else {
        theme
    }
    .into();
    terminal.draw(|f| view.render(f, m, None, Duration::ZERO))?;
    let latest = Mutex::new(None);
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::scope(|scope| -> Result<()> {
        let stop = &*cancel;
        let slot = &latest;
        let worker = scope.spawn(move || {
            let mut collector = Collector::default();
            collect(stop, rx, slot, || collector.sample(path, m, stop))
        });
        let _stop = Stop(stop, &tx);
        let mut displayed = None;
        let mut timestamp = Instant::now();
        let mut redraw = Instant::now();
        let mut dirty = false;
        while !stop.load(Ordering::Relaxed) {
            ensure!(
                !worker.is_finished() || stop.load(Ordering::Relaxed),
                "observation worker failed"
            );
            if (!view.frozen || displayed.is_none())
                && let Some((at, s)) = latest
                    .lock()
                    .map_err(|_| anyhow::anyhow!("worker stopped"))?
                    .take()
            {
                displayed = Some(s);
                timestamp = at;
                dirty = true;
            }
            if dirty || redraw.elapsed() >= Duration::from_secs(1) {
                terminal.draw(|f| view.render(f, m, displayed.as_deref(), timestamp.elapsed()))?;
                redraw = Instant::now();
                dirty = false;
            }
            if event::poll(Duration::from_millis(30))? {
                dirty = true;
                if let Event::Key(k) = event::read()?
                    && k.kind != KeyEventKind::Release
                {
                    match view.key(k, displayed.as_deref()) {
                        view::Action::Quit => break,
                        view::Action::Refresh => {
                            let _ = tx.try_send(());
                        }
                        view::Action::Draw => {}
                    }
                }
            }
        }
        Ok(())
    })
}

#[test]
fn requests_coalesce_and_stop() {
    let (tx, rx) = mpsc::sync_channel(1);
    let slot = Mutex::new(None);
    let cancel = AtomicBool::new(false);
    let mut calls = 0;
    collect(&cancel, rx, &slot, || {
        calls += 1;
        if calls == 1 {
            tx.try_send(()).unwrap();
            for _ in 0..100 {
                assert!(tx.try_send(()).is_err())
            }
        } else {
            drop(Stop(&cancel, &tx))
        }
        Snapshot::default()
    });
    assert_eq!(calls, 2);
}
