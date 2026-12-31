mod onboarding;
use anyhow::{Context, Result, ensure};
use berth::{
    apps,
    config::{self, Manifest},
    runtime::{self, Status},
    state,
};
use clap::{CommandFactory, Parser, Subcommand};
use std::io::Write;
use std::{env, path::PathBuf};

#[derive(Parser)]
#[command(name = "berth", version, about)]
struct Cli {
    /// Select a manifest instead of searching parent directories
    #[arg(long, global = true)]
    file: Option<PathBuf>,
    /// Emit JSON (logs use one object per line)
    #[arg(long, global = true)]
    json: bool,
    /// Show operation context on stderr
    #[arg(short, long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Cmd,
}
fn seconds(s: &str) -> Result<u64, String> {
    s.strip_suffix('s')
        .unwrap_or(s)
        .parse()
        .ok()
        .filter(|v| (1..=3600).contains(v))
        .ok_or("expected 1 to 3600 seconds, e.g. 60s".into())
}
fn index(s: &str) -> Result<u8, String> {
    s.strip_prefix("node-")
        .and_then(|v| v.parse().ok())
        .filter(|i| *i > 0)
        .ok_or("expected node-N".into())
}
#[derive(Subcommand)]
enum Injection {
    /// Block peer UDP between this group and its complement.
    Partition {
        #[arg(long,value_delimiter=',',value_parser=index,required=true)]
        group: Vec<u8>,
    },
    /// Delay peer UDP in both directions.
    Delay {
        #[arg(long,value_parser=index)]
        node: u8,
        #[arg(long)]
        ms: u16,
    },
    /// Drop a percentage of peer UDP in both directions.
    Loss {
        #[arg(long,value_parser=index)]
        node: u8,
        #[arg(long)]
        percent: u8,
    },
    /// Abruptly kill a managed node. Recover with restart --node.
    Crash {
        #[arg(long,value_parser=index)]
        node: u8,
    },
}
impl From<Injection> for berth::fault::Fault {
    fn from(i: Injection) -> Self {
        use berth::fault::Traffic;
        Self::Apply(match i {
            Injection::Partition { group } => Traffic::Partition { group },
            Injection::Delay { node, ms } => Traffic::Delay { node, ms },
            Injection::Loss { node, percent } => Traffic::Loss { node, percent },
            Injection::Crash { node } => return Self::Crash(node),
        })
    }
}
#[derive(Subcommand)]
enum ExperimentCmd {
    /// Validate all cases offline and show the effective trial order
    Plan { file_path: PathBuf },
    /// Execute sequential trials in disposable networks
    Run {
        file_path: PathBuf,
        #[arg(long)]
        output: PathBuf,
        /// Refuse changes since an inspected plan
        #[arg(long)]
        expect_plan: Option<String>,
    },
    /// Rebuild a Markdown or JSON report without starting peers
    Report { directory: PathBuf },
    /// Compare two result directories offline
    Compare {
        baseline: PathBuf,
        candidate: PathBuf,
    },
}

fn markdown(s: &berth::experiment::Summary) -> String {
    use std::fmt::Write;
    let mut text = format!(
        "# {}\n\n{} · {} · Berth {}\n\n{}\n\n",
        s.plan.name, s.platform, s.kernel, s.berth, s.plan.metric
    );
    text.push_str("| Case | Attempts / planned | Passed | Failed | Blocked | Timed out | Canceled | Unstarted | Cleanup failures | Samples | Median ms | Range ms | Raw lines |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    for (id, c) in &s.cases {
        let median = c.median_ms.map_or("—".into(), |v| v.to_string());
        let range = c.range_ms.map_or("—".into(), |[a, b]| format!("{a}–{b}"));
        let lines = c
            .lines
            .iter()
            .map(|n| format!("[{n}](trials.jsonl#L{n})"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(text,"| {id} | {} / {} | {} | {} | {} | {} | {} | {} | {} | {} | {median} | {range} | {lines} |",c.attempted,c.planned,c.passed,c.failed,c.blocked,c.timed_out,c.canceled,c.unstarted,c.cleanup_failed,c.samples).unwrap();
    }
    text.push_str("\nPhase medians in ms, with range and sample count\n\n| Case | Startup | Exposure | Restart | Shutdown |\n|---|---|---|---|---|\n");
    for (id, c) in &s.cases {
        write!(text, "| {id} |").unwrap();
        for phase in ["startup", "exposure", "restart", "shutdown"] {
            if let Some(v) = c.phases.get(phase) {
                write!(
                    text,
                    " {} ({}–{}, n={}) |",
                    v.median_ms, v.range_ms[0], v.range_ms[1], v.n
                )
                .unwrap();
            } else {
                text.push_str(" — |");
            }
        }
        text.push('\n');
    }
    for (id, c) in &s.cases {
        for (reason, count) in &c.reasons {
            writeln!(text, "\n{id} · {reason} × {count}").unwrap();
        }
    }
    text.push_str("\nSamples cover completed recovery probes only. See [trial evidence](trials.jsonl) for startup, fault exposure, restart and shutdown.\n");
    text
}
fn experiments(cmd: ExperimentCmd, file: Option<PathBuf>, json: bool) -> Result<()> {
    use berth::experiment::{compare, plan, report, run};
    let summary = match cmd {
        ExperimentCmd::Plan { file_path } => {
            let w = plan(&file_path, file.as_deref())?;
            let p = w.plan();
            let fingerprint = p.fingerprint()?;
            if json {
                let mut value = serde_json::to_value(p)?;
                value["fingerprint"] = fingerprint.into();
                println!("{value}");
            } else {
                println!(
                    "{} · {} cases · {} trials · seed {}\n{}\nTools {} · no external helpers\nSequential · {}s per trial · {}s scheduling budget · {}s probe deadline · ceiling {}\n{}\nAssertions {}",
                    p.name,
                    p.case_count,
                    p.order.len(),
                    p.seed,
                    p.metric,
                    p.tools.join(", "),
                    p.limits.trial_seconds,
                    p.scheduling_budget_seconds,
                    p.step_timeout_seconds,
                    p.limits
                        .max_recovery_ms
                        .map_or("none".into(), |n| format!("{n}ms")),
                    p.output_policy,
                    p.assertions.join(", ")
                );
                for slot in &p.order {
                    let c = &p.cases[slot.case];
                    println!(
                        "{}  {} peers  {:?} vs {:?}  hold {}ms  restart node-{}",
                        slot.id, c.nodes, c.group, c.complement, c.hold_ms, c.restart
                    );
                }
                println!(
                    "Require ≥ {} drops and ≥ {} dequeued packets",
                    p.min_drops, p.min_packets
                );
                println!("Plan digest {fingerprint}");
            }
            return Ok(());
        }
        ExperimentCmd::Run {
            file_path,
            output,
            expect_plan,
        } => {
            let w = plan(&file_path, file.as_deref())?;
            if let Some(expected) = expect_plan {
                ensure!(
                    expected == w.plan().fingerprint()?,
                    "plan changed. Review the new plan"
                );
            }
            let cancel = cancellation()?;
            let s = run(w, &output, &cancel)?;
            std::fs::write(output.join("report.md"), markdown(&s))?;
            s
        }
        ExperimentCmd::Report { directory } => {
            ensure!(
                file.is_none(),
                "report reads run evidence only. Omit --file"
            );
            report(&directory)?
        }
        ExperimentCmd::Compare {
            baseline,
            candidate,
        } => {
            ensure!(
                file.is_none(),
                "compare reads run evidence only. Omit --file"
            );
            let diff = compare(&report(&baseline)?, &report(&candidate)?);
            if json {
                println!("{diff}");
            } else {
                for row in diff["cases"].as_array().unwrap() {
                    println!(
                        "{}  {}  median Δ {} ms",
                        row["case"].as_str().unwrap(),
                        row["status"].as_str().unwrap(),
                        row["delta_ms"]
                    );
                }
                for (k, v) in diff["baseline"].as_object().unwrap() {
                    let next = &diff["candidate"][k];
                    if v != next {
                        println!("{k}  {v} → {next}");
                    }
                }
            }
            ensure!(
                diff["passed"] == true,
                "experiment comparison requires attention"
            );
            return Ok(());
        }
    };
    if json {
        println!("{}", serde_json::to_string(&summary)?);
    } else {
        print!("{}", markdown(&summary));
    }
    ensure!(summary.passed, "experiment incomplete or failed");
    Ok(())
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the opt-in two-host Placeville exercise (plan, run, status, down)
    #[command(disable_help_flag = true)]
    Lighthouse {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Plan, run and compare disposable recovery experiments
    Experiment {
        #[command(subcommand)]
        action: ExperimentCmd,
    },
    /// Measure fresh private networks with an optional scenario
    Bench {
        /// Scenario TOML. Defaults to connectivity, restart node 2 and reconnect
        scenario: Option<PathBuf>,
        /// Number of measured repetitions (1–30)
        #[arg(long, default_value_t = 3)]
        runs: u8,
        /// Discard this many successful warmup runs (0–5)
        #[arg(long, default_value_t = 0)]
        warmup: u8,
        /// Fail when a measured sample exceeds a TOML budget
        #[arg(long)]
        budget: Option<PathBuf>,
        /// Compare medians with a previous successful JSON report
        #[arg(long)]
        baseline: Option<PathBuf>,
    },
    /// Exercise installed Freenet tool pairs in disposable restart tests
    Compat {
        /// Comma-separated peer counts
        #[arg(long, value_delimiter = ',', default_value = "3,5")]
        nodes: Vec<u8>,
        /// Trusted directory containing both freenet and fdev. Repeat for multiple pairs
        #[arg(long)]
        runtime_bin: Vec<PathBuf>,
    },
    /// List built-in project starters and their default network sizes
    Templates,
    /// Create a new project offline. Omit DIRECTORY for guided terminal setup.
    New {
        directory: Option<PathBuf>,
        /// Built-in starter (see berth templates)
        #[arg(long,value_parser=onboarding::choices())]
        template: Option<String>,
        /// Override the project name derived from DIRECTORY
        #[arg(long)]
        name: Option<String>,
        /// Override the template's network size
        #[arg(long)]
        nodes: Option<u8>,
        /// Show the file list without writing anything
        #[arg(long)]
        dry_run: bool,
    },
    /// Save a stopped network to a new private directory (contains keys)
    Snapshot { directory: PathBuf },
    /// Import a trusted snapshot into an empty lab, leaving it stopped
    Restore { directory: PathBuf },
    /// Check a snapshot or experiment bundle without starting nodes
    Verify { directory: PathBuf },
    /// Repeat a trusted bundled experiment on fresh peers
    Replay {
        directory: PathBuf,
        #[arg(long, conflicts_with = "json")]
        junit: bool,
    },
    /// Run a declarative scenario in a disposable private network
    Test {
        scenario: PathBuf,
        /// Preserve private stopped state, inputs and report even on assertion failure
        #[arg(long, conflicts_with = "check")]
        bundle: Option<PathBuf>,
        /// Validate all steps without starting any processes
        #[arg(long, conflicts_with = "junit")]
        check: bool,
        /// Emit a JUnit XML suite on stdout
        #[arg(long, conflicts_with = "json")]
        junit: bool,
    },
    /// Inject a failure into this private network. May disrupt writes.
    Fault {
        #[command(subcommand)]
        action: Injection,
    },
    /// Remove the active traffic fault. Check reconnection with peers.
    Heal,
    /// Observe this lab without changing its lifecycle. JSON implies --once.
    Top {
        /// Print one snapshot without terminal controls.
        #[arg(long)]
        once: bool,
        /// Use ASCII separators.
        #[arg(long)]
        ascii: bool,
        #[arg(long,default_value="dark",value_parser=["dark","light","mono"])]
        theme: String,
    },
    /// Create a manifest and ignore local runtime files
    Init {
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value_t = 5)]
        nodes: u8,
    },
    /// Check the manifest without starting processes
    Validate,
    /// Print resolved configuration and defaults
    Config,
    /// Verify binaries, namespaces and project access
    Doctor {
        /// Also check tools for a built-in starter
        #[arg(long,value_parser=onboarding::choices())]
        template: Option<String>,
    },
    /// Generate JSON Schema for berth.toml
    Schema,
    /// Write shell completions to stdout
    Completions {
        #[arg(value_parser=["bash","zsh","fish","powershell","elvish","nushell"])]
        shell: String,
    },
    /// Provision or resume an isolated network (alias start)
    #[command(visible_alias = "start")]
    Up {
        /// Skip builds and private deployments
        #[arg(long)]
        network_only: bool,
        #[arg(long,default_value="60s",value_parser=seconds)]
        timeout: u64,
    },
    /// Approve host build argv and preview code for this trusted checkout
    Trust,
    /// Build validated application artifacts on the host
    Build { app: Option<String> },
    /// Verify or publish current artifacts in the private network
    Deploy { app: Option<String> },
    /// Show built revisions, last verified deployments and active previews
    Apps,
    /// Open a local preview or explicitly launch disposable lab Firefox
    Open {
        app: Option<String>,
        #[arg(long)]
        print_url: bool,
        /// Use the real Freenet shell in a fresh lab Firefox profile
        #[arg(long, conflicts_with = "print_url")]
        lab_browser: bool,
        /// Check shell and frame loading without a display
        #[arg(long, requires = "lab_browser")]
        headless: bool,
    },
    /// Rebuild and deploy on saves until interrupted (JSON Lines)
    Watch { app: Option<String> },
    /// Query each node and verify the peer graph
    Ps,
    /// Run a trusted program inside the live project namespaces
    Exec {
        #[arg(long,value_parser=index,default_value="node-1")]
        node: u8,
        #[arg(last = true, required = true)]
        command: Vec<std::ffi::OsString>,
    },
    /// Relay a private app port (8000–8999) to host loopback in the foreground
    Forward {
        #[arg(long,value_parser=index,requires="port")]
        node: Option<u8>,
        #[arg(long,required_unless_present_any=["list","stop"])]
        port: Option<u16>,
        #[arg(long, requires = "port")]
        local_port: Option<u16>,
        #[arg(long,conflicts_with_all=["port","stop"])]
        list: bool,
        /// Stop by host port
        #[arg(long, conflicts_with = "port")]
        stop: Option<u16>,
    },
    /// Inspect project settings, live runtime and private endpoints
    Inspect {
        #[arg(long,value_parser=index)]
        node: Option<u8>,
    },
    /// Show peer observations and reciprocal components
    Peers {
        #[arg(long,value_parser=index)]
        node: Option<u8>,
    },
    /// Export the observed graph (reciprocal links only in diagrams)
    Topology {
        #[arg(long, value_enum, default_value = "table")]
        format: Format,
    },
    /// Read current Freenet logs, optionally following new lines
    Logs {
        #[arg(short, long)]
        follow: bool,
        #[arg(long,value_parser=index)]
        node: Option<u8>,
        #[arg(long, default_value_t = 100)]
        tail: usize,
    },
    /// Stop all nodes and retain data
    Stop {
        #[arg(long,default_value="8s",value_parser=seconds)]
        timeout: u64,
    },
    /// Restart all nodes or one node and wait for recovery
    Restart {
        #[arg(long,value_parser=index)]
        node: Option<u8>,
        #[arg(long,default_value="60s",value_parser=seconds)]
        timeout: u64,
    },
    /// Tear down the network and discard ephemeral data
    Down {
        /// Permanently delete managed node identities, data and logs
        #[arg(long)]
        volumes: bool,
        #[arg(long,default_value="8s",value_parser=seconds)]
        timeout: u64,
    },
}
fn print_status(s: Status, json: bool) -> Result<()> {
    if json {
        writeln!(std::io::stdout(), "{}", serde_json::to_string(&s)?)?;
        return Ok(());
    }
    writeln!(std::io::stdout(), "{}", s.status)?;
    if let Some(ref fault) = s.fault {
        writeln!(std::io::stdout(), "Traffic: {fault}")?
    }
    if let Some(pid) = s.supervisor_pid {
        writeln!(
            std::io::stdout(),
            "Private namespace (supervisor {pid})\nNODE      PROCESS   PEERS   API              UPTIME"
        )?;
        for n in s.nodes {
            let peers = n
                .peers
                .map(|p| p.len().to_string())
                .unwrap_or_else(|| "?".into());
            writeln!(
                std::io::stdout(),
                "{:<9} {:<9} {:<7} 127.0.0.1:{:<6} {}s",
                n.name,
                if n.namespace_pid.is_some() {
                    "alive"
                } else {
                    "exited"
                },
                peers,
                n.api,
                n.uptime_secs
            )?;
            if let Some(e) = n.error {
                eprintln!("{}: {e}", n.name);
            }
        }
    }
    Ok(())
}
fn snapshot_info(action: &str, info: berth::snapshot::Info, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string(&info)?);
    } else {
        println!(
            "{} · {} · {} nodes · {} files · {} bytes",
            action, info.project, info.nodes, info.files, info.bytes
        );
        println!("BLAKE3 {}", info.digest);
        if let Some(passed) = info.scenario_passed {
            println!(
                "Original scenario {}",
                if passed { "passed" } else { "failed" }
            );
        }
        if action == "restored" {
            println!("Stopped. Run berth up --network-only to start.");
        }
    }
    Ok(())
}

fn cancellation() -> Result<std::sync::Arc<std::sync::atomic::AtomicBool>> {
    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for signal in [nix::libc::SIGINT, nix::libc::SIGTERM] {
        signal_hook::flag::register(signal, cancelled.clone())?;
    }
    Ok(cancelled)
}

fn experiment(
    plan: berth::testkit::Scenario,
    lab: Manifest,
    capture: Option<berth::snapshot::Capture>,
    json: bool,
    junit: bool,
) -> Result<()> {
    let cwd = env::current_dir()?;
    let cancelled = cancellation()?;
    let tmp = tempfile::Builder::new().prefix("berth-trial-").tempdir()?;
    env::set_current_dir(tmp.path())?;
    let report = plan.execute(&lab, &cancelled).and_then(|report| {
        if let Some(c) = capture {
            let _lock = state::acquire(&env::current_dir()?.join("berth.toml"))?;
            c.finish(Some(&report)).context("capture experiment")?;
        }
        Ok(report)
    });
    env::set_current_dir(cwd)?;
    tmp.close().context("remove scenario directory")?;
    let report = report?;
    if json {
        println!("{}", serde_json::to_string(&report)?);
    } else if junit {
        println!("{}", report.junit());
    } else {
        println!("{} · {} nodes", report.scenario, report.configured_nodes);
        for step in &report.steps {
            println!(
                "{:>2} {:<11} {:<7} {:>6}ms  {}",
                step.index, step.action, step.status, step.duration_ms, step.detail
            );
        }
    }
    ensure!(report.passed, "scenario {} failed", report.scenario);
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    let cwd = env::current_dir()?;
    let json = cli.json;
    match cli.command {
        Cmd::Lighthouse { args } => return lighthouse(args),
        Cmd::Experiment { action } => return experiments(action, cli.file, json),
        Cmd::Bench {
            scenario,
            runs,
            warmup,
            budget,
            baseline,
        } => {
            let manifest = config::discover(&cwd, cli.file.as_deref())?;
            let cancel = cancellation()?;
            let b = berth::bench::measure(
                &manifest,
                scenario.as_deref(),
                berth::bench::Options {
                    runs,
                    warmup,
                    budget,
                    baseline,
                },
                &cancel,
            )?;
            if json {
                println!("{}", serde_json::to_string(&b)?);
            } else {
                println!(
                    "{} · {} nodes · {} measured runs requested · {} warmups",
                    b.scenario, b.nodes, b.runs, b.warmup
                );
                println!("{}", b.versions.join(" · "));
                println!(
                    "{:<29} {:>3} {:>11} {:>12} {:>11} {:>11} {:>12}",
                    "METRIC", "N", "MIN", "MEDIAN", "P95", "MAX", "MEDIAN Δ"
                );
                for (k, v) in &b.metrics {
                    let delta = b
                        .median_delta
                        .get(k)
                        .map_or_else(|| "—".into(), |d| format!("{d:+.1}"));
                    println!(
                        "{k:<29} {:>3} {:>11} {:>12.1} {:>11} {:>11} {delta:>12}",
                        v.samples, v.min, v.median, v.p95, v.max
                    );
                }
                for error in &b.errors {
                    eprintln!("{error}");
                }
            }
            ensure!(b.passed, "benchmark failed");
            return Ok(());
        }
        Cmd::Compat { nodes, runtime_bin } => {
            ensure!(
                cli.file.is_none(),
                "compat uses temporary projects. Omit --file"
            );
            let cancel = cancellation()?;
            let matrix = berth::bench::matrix(&runtime_bin, &nodes, &cancel)?;
            if json {
                println!("{}", serde_json::to_string(&matrix)?);
            } else {
                for c in &matrix.cells {
                    println!(
                        "{}  {:>2} nodes  {}  {}  {}",
                        c.runtime,
                        c.nodes,
                        if c.passed { "PASS" } else { "FAIL" },
                        c.versions.join(" · "),
                        c.error.as_deref().unwrap_or_default()
                    );
                }
            }
            ensure!(matrix.passed, "compatibility checks failed");
            return Ok(());
        }
        Cmd::Templates => return onboarding::list(json),
        Cmd::New {
            directory,
            template,
            name,
            nodes,
            dry_run,
        } => {
            ensure!(
                cli.file.is_none(),
                "new creates DIRECTORY/berth.toml. Omit --file"
            );
            return onboarding::new(directory, template, name, nodes, dry_run, json);
        }
        Cmd::Test {
            scenario,
            bundle,
            check,
            junit,
        } => {
            let path = config::discover(&cwd, cli.file.as_deref())?;
            let (plan, lab) = berth::testkit::Scenario::load(&scenario, &path)?;
            if check {
                println!(
                    "{}",
                    if json {
                        r#"{"valid":true}"#
                    } else {
                        "Valid scenario"
                    }
                );
                return Ok(());
            }
            let (capture, plan) = if let Some(dir) = bundle {
                let (c, p) = berth::snapshot::Capture::prepare(&cwd.join(dir), &lab, &plan)?;
                eprintln!(
                    "Private bundle includes node keys and contract state. Keep it out of version control."
                );
                (Some(c), p)
            } else {
                (None, plan)
            };
            return experiment(plan, lab, capture, json, junit);
        }
        Cmd::Replay { directory, junit } => {
            let (plan, lab) = berth::snapshot::replay(&directory)?;
            return experiment(plan, lab, None, json, junit);
        }
        Cmd::Verify { directory } => {
            return snapshot_info("verified", berth::snapshot::verify(&directory)?, json);
        }
        Cmd::Top { once, ascii, theme } => {
            let path = config::discover(&cwd, cli.file.as_deref()).map_err(|_| {
                anyhow::anyhow!("no berth.toml found. Run berth init or specify --file")
            })?;
            return berth::top::run(&path, once, json, &theme, ascii);
        }
        Cmd::Init { name, nodes } => {
            let p = cwd.join(cli.file.unwrap_or_else(|| "berth.toml".into()));
            config::init(&p, name, nodes)?;
            if json {
                writeln!(std::io::stdout(), "{}", serde_json::json!({"created":p}))?
            } else {
                writeln!(
                    std::io::stdout(),
                    "Created {}\nRun 'berth doctor' then 'berth up'.",
                    p.display()
                )?
            }
            return Ok(());
        }
        Cmd::Schema => {
            writeln!(
                std::io::stdout(),
                "{}",
                serde_json::to_string_pretty(&schemars::schema_for!(Manifest))?
            )?;
            return Ok(());
        }
        Cmd::Completions { shell } => {
            let mut c = Cli::command();
            if shell == "nushell" {
                clap_complete::generate(
                    clap_complete_nushell::Nushell,
                    &mut c,
                    "berth",
                    &mut std::io::stdout(),
                )
            } else {
                clap_complete::generate(
                    shell
                        .parse::<clap_complete::Shell>()
                        .map_err(anyhow::Error::msg)?,
                    &mut c,
                    "berth",
                    &mut std::io::stdout(),
                )
            }
            return Ok(());
        }
        _ => {}
    }
    let found = config::discover(&cwd, cli.file.as_deref());
    if let Cmd::Doctor { template } = cli.command {
        return doctor(found, cli.file.is_some(), json, template.as_deref());
    }
    let path = found?;
    if cli.verbose {
        eprintln!("manifest {}", path.display());
    }
    env::set_current_dir(path.parent().context("missing manifest directory")?)?;
    if matches!(cli.command, Cmd::Config | Cmd::Validate) {
        let m = Manifest::load(&path)?;
        if matches!(cli.command, Cmd::Validate) {
            writeln!(
                std::io::stdout(),
                "{}",
                if json {
                    r#"{"valid":true}"#
                } else {
                    "Valid manifest"
                }
            )?;
        } else if json {
            writeln!(std::io::stdout(), "{}", serde_json::to_string_pretty(&m)?)?
        } else {
            write!(std::io::stdout(), "{}", toml::to_string_pretty(&m)?)?
        }
        return Ok(());
    }
    match &cli.command {
        Cmd::Trust
        | Cmd::Build { .. }
        | Cmd::Deploy { .. }
        | Cmd::Open { .. }
        | Cmd::Watch { .. }
        | Cmd::Up {
            network_only: false,
            ..
        } => {
            let m = Manifest::load(&path)?;
            if !m.applications.is_empty() || !matches!(cli.command, Cmd::Up { .. }) {
                return application(&path, m, cli.command, json);
            }
        }
        _ => {}
    }
    let lock = state::acquire(&path)?;
    let status = match cli.command {
        Cmd::Snapshot { directory } => {
            let info = berth::snapshot::capture(
                &cwd.join(directory),
                &Manifest::load(&path)?.network_only(),
            )?;
            eprintln!(
                "Private snapshot includes node keys and contract state. Keep it out of version control."
            );
            return snapshot_info("saved", info, json);
        }
        Cmd::Restore { directory } => {
            let info = berth::snapshot::restore(
                &cwd.join(directory),
                &Manifest::load(&path)?.network_only(),
            )?;
            return snapshot_info("restored", info, json);
        }
        Cmd::Up { timeout, .. } => {
            runtime::up(&Manifest::load(&path)?.network_only(), timeout, false, None)?
        }
        Cmd::Restart { timeout, node } => {
            runtime::up(&Manifest::load(&path)?.network_only(), timeout, true, node)?
        }
        Cmd::Exec { node, command } => std::process::exit(berth::access::execute(
            lock,
            &Manifest::load(&path)?.network_only(),
            node,
            &cwd,
            &command,
        )?),
        Cmd::Forward {
            port,
            local_port,
            node,
            stop,
            list: _,
        } => {
            if let Some(port) = port {
                return berth::access::forward(
                    lock,
                    &Manifest::load(&path)?.network_only(),
                    node.unwrap_or(1),
                    port,
                    local_port.unwrap_or(0),
                    json,
                );
            }
            if let Some(id) = stop {
                runtime::unregister(id)?
            } else {
                let entries = runtime::inspect()?.forwards;
                if json {
                    writeln!(std::io::stdout(), "{}", serde_json::to_string(&entries)?)?;
                } else {
                    for f in entries {
                        writeln!(
                            std::io::stdout(),
                            "127.0.0.1:{} -> node-{} project port {}",
                            f.local_port,
                            f.node,
                            f.port
                        )?;
                    }
                }
                return Ok(());
            }
        }
        Cmd::Inspect { node } => return report(&path, node, true, Format::Table, json),
        Cmd::Peers { node } => return report(&path, node, false, Format::Table, json),
        Cmd::Topology { format } => return report(&path, None, false, format, json),
        Cmd::Apps => {
            let value = apps::list(&Manifest::load(&path)?)?;
            if json {
                println!("{value}")
            } else {
                println!("Network {}", value["network"].as_str().unwrap_or("unknown"));
                for row in value["applications"].as_array().context("missing apps")? {
                    let text = |k: &str| row[k].as_str().unwrap_or("—");
                    let short = |k: &str| text(k).get(..12).unwrap_or(text(k));
                    println!(
                        "{} · {} · built {} · deployed {}",
                        text("app"),
                        text("kind"),
                        short("built"),
                        short("deployed")
                    );
                    println!("  {} → {}  {}", text("writer"), text("reader"), text("key"));
                    if row["kind"] == "web-container" {
                        println!("  Lab Firefox only · berth open --lab-browser")
                    }
                    if row["listener"] == true {
                        println!("  Preview active")
                    }
                    if row["build_incomplete"] == true {
                        println!("  Build incomplete. Fix errors and run berth build")
                    } else if row["inputs_match"] == false {
                        println!("  Inputs changed. Run berth build")
                    }
                    if row["pending"] == true {
                        println!("  Unconfirmed deployment. Retry berth deploy")
                    }
                }
            }
            return Ok(());
        }
        Cmd::Heal => runtime::fault(berth::fault::Fault::Heal)?,
        Cmd::Fault { action } => {
            ensure!(
                state::load()? == Some(Manifest::load(&path)?.network_only()),
                "start a matching lab with berth up first"
            );
            runtime::fault(action.into())?
        }
        Cmd::Ps => runtime::inspect()?,
        Cmd::Stop { timeout } => runtime::stop(timeout)?,
        Cmd::Down { timeout, volumes } => runtime::down(timeout, volumes, &path)?,
        Cmd::Logs { follow, node, tail } => {
            let count = state::load()?
                .context("no provisioned network")?
                .network
                .nodes;
            drop(lock);
            return berth::logs::show(count, node, tail, follow, json);
        }
        _ => anyhow::bail!("invalid operation"),
    };
    print_status(status, json)
}
fn lighthouse(args: Vec<String>) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let error = std::process::Command::new("python3")
        .args(["-I", "-c", include_str!("runtime/lighthouse.py")])
        .arg(env::current_exe()?)
        .arg(env!("CARGO_PKG_VERSION"))
        .arg(include_str!("../ci/baseline.json"))
        .arg(include_str!("../examples/lighthouse/bulletin.json"))
        .args(args)
        .exec();
    Err(error).context("lighthouse requires Python 3.11+")
}
fn entry() -> Result<()> {
    // SAFETY: close_range with CLOEXEC only marks inherited descriptors for
    // closure on exec. It takes three integer arguments and closes no Rust FDs.
    let rc = unsafe {
        nix::libc::syscall(
            nix::libc::SYS_close_range,
            3u32,
            u32::MAX,
            nix::libc::CLOSE_RANGE_CLOEXEC,
        )
    };
    ensure!(
        rc == 0,
        "cannot protect inherited descriptors: {}",
        std::io::Error::last_os_error()
    );
    match env::args_os().nth(1).as_deref().and_then(|s| s.to_str()) {
        Some("__lighthouse") => lighthouse(vec!["worker".into()]),
        Some("__island") => runtime::lighthouse::island(),
        Some("__supervise") => runtime::worker(false),
        Some("__probe") => runtime::worker(true),
        _ => run(Cli::parse()),
    }
}
fn main() {
    if let Err(e) = entry() {
        if e.downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe)
        {
            return;
        }
        eprintln!("berth: {e:#}");
        let code = e
            .downcast_ref::<apps::BuildExit>()
            .and_then(|status| status.0.code())
            .unwrap_or(1);
        std::process::exit(code)
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Format {
    Table,
    Dot,
    Mermaid,
}

fn report(
    path: &std::path::Path,
    node: Option<u8>,
    inspect: bool,
    format: Format,
    json: bool,
) -> Result<()> {
    use berth::graph::Graph;
    let m = Manifest::load(path)?;
    let mut s = runtime::inspect()?;
    let (saved, metadata_error) = match state::load() {
        Ok(saved) => (saved, None),
        Err(e) if s.supervisor_pid.is_some() => (None, Some(format!("{e:#}"))),
        Err(e) => return Err(e),
    };
    if let Some(ref error) = metadata_error {
        eprintln!("{error}");
    }
    let count = if !s.nodes.is_empty() {
        s.nodes.len() as u8
    } else {
        saved.as_ref().unwrap_or(&m).network.nodes
    };
    let graph = Graph::new(&s.nodes);
    if let Some(i) = node {
        ensure!(i <= count, "unknown node-{i}");
        s.nodes.retain(|n| n.name == format!("node-{i}"));
    }
    if json {
        let mut value = serde_json::json!({
            "schema_version":1,"project":m.project.name,"status":s.status,
            "network":graph,"nodes":s.nodes,"selected_node":node.map(|i|format!("node-{i}"))
        });
        if inspect {
            value["runtime"] = serde_json::json!({
                "backend":"native","isolation":"linux namespaces","supervisor_pid":s.supervisor_pid,
                "berth":env!("CARGO_PKG_VERSION"),"versions":s.versions,"forwards":s.forwards,
                "manifest":path,"state":path.with_file_name(".berth"),"configured":m.network,
                "provisioned":saved,"metadata_error":metadata_error
            });
        }
        writeln!(std::io::stdout(), "{value}")?;
        return Ok(());
    }
    if !matches!(format, Format::Table) {
        write!(
            std::io::stdout(),
            "{}",
            graph.diagram(matches!(format, Format::Dot))
        )?;
        if !graph.connected || !graph.asymmetric.is_empty() {
            eprintln!(
                "{}: reciprocal edges only. See berth peers for details",
                s.status
            );
        }
        return Ok(());
    }
    if inspect {
        writeln!(
            std::io::stdout(),
            "{} · {} · native Linux namespaces\nManifest {}\nState {} (nodes/node-N/log)\nConfigured {} nodes, persistent {}\nBerth {} · {}\nSupervisor {} · {} active forwards",
            m.project.name,
            s.status,
            path.display(),
            path.with_file_name(".berth").display(),
            m.network.nodes,
            m.network.persistent,
            env!("CARGO_PKG_VERSION"),
            s.versions.join(", "),
            s.supervisor_pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "inactive".into()),
            s.forwards.len()
        )?;
        if let Some(i) = node {
            writeln!(
                std::io::stdout(),
                "Selected node-{i} · .berth/nodes/node-{i}"
            )?;
        }
        if let Some(ref old) = saved {
            writeln!(
                std::io::stdout(),
                "Provisioned {} nodes · {} reciprocal components",
                old.network.nodes,
                graph.components.len()
            )?;
        }
        if saved.is_some_and(|old| old != m.network_only()) {
            eprintln!("manifest differs from provisioned configuration");
        }
        return print_status(s, false);
    }
    writeln!(
        std::io::stdout(),
        "NODE      PEER ID                 OBSERVED NEIGHBORS"
    )?;
    for n in &s.nodes {
        let links = graph.adjacency[&n.name].iter().cloned().collect::<Vec<_>>();
        writeln!(
            std::io::stdout(),
            "{:<9} {:<23} {} ({})",
            n.name,
            n.peer_id.as_deref().unwrap_or("?"),
            links.join(", "),
            n.peers
                .as_ref()
                .map(|p| p.len().to_string())
                .unwrap_or_else(|| "?".into())
        )?;
        if let Some(e) = &n.error {
            eprintln!("{}: {e}", n.name);
        }
    }
    let count = graph.components.len();
    let suffix = if count == 1 { "" } else { "s" };
    writeln!(
        std::io::stdout(),
        "{} · {count} reciprocal component{suffix}",
        s.status
    )?;
    for warning in graph.unexpected {
        eprintln!("{warning}");
    }
    for (a, b) in graph.asymmetric {
        eprintln!("one-sided observation {a} -> {b}");
    }
    Ok(())
}

fn doctor(
    found: Result<PathBuf>,
    explicit: bool,
    json: bool,
    template: Option<&str>,
) -> Result<()> {
    let mut checks = vec![];
    if let Some(id) = template {
        for &tool in berth::templates::lookup(id)?.extra_tools {
            checks.push((tool, berth::templates::prerequisite(tool)));
        }
    }
    if explicit
        || found.is_ok()
        || found
            .as_ref()
            .is_err_and(|e| e.downcast_ref::<std::io::Error>().is_some())
    {
        checks.push((
            "project",
            (|| -> Result<String> {
                let path = found?;
                let m = Manifest::load(&path)?;
                env::set_current_dir(path.parent().context("missing parent")?)?;
                let _lock = state::acquire(&path)?;
                ensure!(
                    state::load()?.is_none_or(|old| old == m.network_only()),
                    "manifest changed"
                );
                let s = runtime::inspect()?;
                ensure!(s.status != "degraded", "degraded environment, see berth ps");
                Ok(format!("{} · {}", m.project.name, s.status))
            })(),
        ));
    }
    for tool in berth::freenet::TOOLS {
        checks.push((tool.0, berth::freenet::version(tool)));
    }
    checks.push(("linux",runtime::probe().map(|_|{
        "setsid, unshare, ip, user/network/PID/mount namespaces and isolated loopback TCP/UDP verified".into()
    })));
    checks.push((
        "filesystem",
        tempfile::tempfile_in(".")
            .map(|_| "writable".into())
            .context("cannot write working directory"),
    ));
    let ready = checks.iter().all(|(_, r)| r.is_ok());
    let version = env!("CARGO_PKG_VERSION");
    let mut rows = vec![];
    for (name, result) in checks {
        let ok = result.is_ok();
        let detail = result.unwrap_or_else(|e| format!("{e:#}"));
        if !ok {
            eprintln!("{name}: {detail}");
        } else if !json && ready {
            writeln!(std::io::stdout(), "{name}: {detail}")?;
        }
        rows.push(serde_json::json!({"name":name,"ok":ok,"detail":detail}));
    }
    if json {
        writeln!(
            std::io::stdout(),
            "{}",
            serde_json::json!({"schema_version":1,"berth":version,"ready":ready,"checks":rows})
        )?;
    } else if ready {
        writeln!(std::io::stdout(), "Berth {version}")?;
    }
    ensure!(ready, "doctor found failed checks");
    Ok(())
}

fn application(path: &std::path::Path, m: Manifest, cmd: Cmd, json: bool) -> Result<()> {
    use serde_json::{Value, json};
    let selected = match &cmd {
        Cmd::Open { app, .. } => {
            ensure!(
                app.is_some() || m.applications.len() == 1,
                "select one application with berth open APP"
            );
            app.as_deref()
        }
        Cmd::Build { app } | Cmd::Deploy { app } | Cmd::Watch { app } => app.as_deref(),
        _ => None,
    };
    ensure!(!m.order(selected)?.is_empty(), "no applications configured");
    let approval = apps::approve(path, &m, matches!(cmd, Cmd::Trust))?;
    if matches!(cmd, Cmd::Trust) {
        if json {
            println!("{}", json!({"trusted":true}))
        } else {
            println!("Approved application commands for {}", path.display())
        }
        return Ok(());
    }
    let lock = state::acquire(path)?;
    let network = if let Cmd::Up { timeout, .. } = cmd {
        Some(runtime::up(&m.network_only(), timeout, false, None)?)
    } else {
        None
    };
    let job = apps::Job::new(
        path,
        m,
        selected,
        !matches!(cmd, Cmd::Build { .. }),
        approval,
    )?;
    drop(lock);
    if let Cmd::Open {
        print_url,
        lab_browser,
        headless,
        ..
    } = cmd
    {
        if lab_browser {
            job.browser(headless)?;
            if json {
                println!(
                    "{}",
                    json!({"schema_version":1,"kind":"web-container","browser_location":"lab","frame_loaded":true,"browser_authority":null})
                )
            } else {
                println!(
                    "Private Firefox loaded the Freenet frame. Application behavior unverified."
                )
            }
            return Ok(());
        }
        if !print_url {
            ensure!(
                env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some(),
                "no display. Use --print-url for previews or --lab-browser --headless for websites"
            )
        }
        let url = job.open()?;
        if !print_url {
            let status = std::process::Command::new("xdg-open")
                .arg(&url)
                .stdout(std::process::Stdio::null())
                .status()
                .context("run xdg-open or use berth open --print-url")?;
            ensure!(
                status.success(),
                "browser launch failed. Use berth open --print-url"
            );
        }
        if json {
            println!(
                "{}",
                json!({"schema_version":1,"kind":"local-preview","url":url})
            )
        } else {
            println!("{url}")
        }
        return Ok(());
    }
    let watch = matches!(cmd, Cmd::Watch { .. });
    let mut events = vec![];
    let mut emit = |v: Value| {
        if !json {
            eprintln!(
                "{} {} · {} ({}ms) {}",
                v["operation"].as_str().unwrap_or_default(),
                v["app"].as_str().unwrap_or_default(),
                v["result"].as_str().unwrap_or_default(),
                v["duration_ms"],
                v["id"].as_str().unwrap_or_default()
            );
        } else if watch {
            println!("{v}")
        } else {
            events.push(v)
        }
    };
    if watch {
        return job.watch(emit);
    }
    let result = job.batch(!matches!(cmd, Cmd::Deploy { .. }), &mut emit);
    if json {
        let mut value = if let Some(s) = network {
            serde_json::to_value(s)?
        } else {
            json!({})
        };
        value["schema_version"] = json!(1);
        value["events"] = json!(events);
        println!("{value}");
    } else if let Some(s) = network {
        print_status(s, false)?;
    }
    result?;
    if !json {
        eprintln!("Run berth apps to inspect revisions and preview availability.")
    }
    Ok(())
}
