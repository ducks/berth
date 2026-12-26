use anyhow::{Context, Result, ensure};
use berth::{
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
enum Cmd {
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
    Doctor,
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
        #[arg(long,default_value="60s",value_parser=seconds)]
        timeout: u64,
    },
    /// Query each node and verify the peer graph
    Ps,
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
fn run(cli: Cli) -> Result<()> {
    let cwd = env::current_dir()?;
    let json = cli.json;
    match cli.command {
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
    if matches!(cli.command, Cmd::Doctor) {
        let mut checks = Vec::new();
        if found.is_ok() || cli.file.is_some() {
            let path = found?;
            let m = Manifest::load(&path)?;
            env::set_current_dir(path.parent().context("missing parent")?)?;
            let _lock = state::acquire(&path)?;
            ensure!(
                state::load()?.is_none_or(|old| old == m),
                "manifest changed"
            );
            let s = runtime::inspect()?;
            ensure!(s.status != "degraded", "degraded environment, see berth ps");
            checks.push(format!("project {}", s.status));
        }
        checks.extend(runtime::doctor()?);
        if json {
            writeln!(std::io::stdout(), "{}", serde_json::to_string(&checks)?)?
        } else {
            writeln!(std::io::stdout(), "{}", checks.join("\n"))?
        }
        return Ok(());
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
    let lock = state::acquire(&path)?;
    let status = match cli.command {
        Cmd::Up { timeout } => runtime::up(&Manifest::load(&path)?, timeout, false, None)?,
        Cmd::Restart { timeout, node } => {
            runtime::up(&Manifest::load(&path)?, timeout, true, node)?
        }
        Cmd::Ps => runtime::inspect()?,
        Cmd::Stop { timeout } => runtime::stop(timeout)?,
        Cmd::Down { timeout, volumes } => runtime::down(timeout, volumes)?,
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
        std::process::exit(1)
    }
}
