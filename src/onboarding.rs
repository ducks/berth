use anyhow::{Result, ensure};
use berth::templates::{self, CATALOG};
use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

pub fn choices() -> clap::builder::PossibleValuesParser {
    clap::builder::PossibleValuesParser::new(CATALOG.iter().map(|t| t.id))
}

pub fn list(json: bool) -> Result<()> {
    if json {
        println!(
            "{}",
            serde_json::json!({"schema_version":1,"templates":CATALOG})
        );
    } else {
        for t in CATALOG {
            println!("{:<12} {} nodes   {}", t.id, t.default_nodes, t.description);
        }
        println!("\nRun berth new DIRECTORY --template NAME or berth new for guided setup.");
    }
    Ok(())
}

fn ask(label: &str, default: &str) -> Result<String> {
    eprint!("{label} [{default}] ");
    io::stderr().flush()?;
    let mut line = String::new();
    ensure!(
        io::stdin().read_line(&mut line)? > 0,
        "setup cancelled. No project created"
    );
    Ok(if line.trim().is_empty() {
        default.into()
    } else {
        line.trim().into()
    })
}

pub fn new(
    directory: Option<PathBuf>,
    template: Option<String>,
    name: Option<String>,
    nodes: Option<u8>,
    dry_run: bool,
    json: bool,
) -> Result<()> {
    let guided = directory.is_none();
    if guided {
        ensure!(
            !json && io::stdin().is_terminal() && io::stderr().is_terminal(),
            "provide a new directory, e.g. berth new demo --template guestbook"
        );
    }
    let id = match template {
        Some(t) => t,
        None if guided => {
            for t in CATALOG {
                eprintln!("{:<12} {}", t.id, t.description);
            }
            loop {
                let answer = ask("Template", "network")?;
                if templates::lookup(&answer).is_ok() {
                    break answer;
                }
                eprintln!("Choose a template from the list above.");
            }
        }
        None => "network".into(),
    };
    let starter = templates::lookup(&id)?;
    let path = match directory {
        Some(d) => d,
        None => PathBuf::from(ask("Directory", &format!("my-{id}"))?),
    };
    let count = if guided && nodes.is_none() {
        loop {
            let answer = ask(
                &format!("Nodes ({}–16)", starter.min_nodes),
                &starter.default_nodes.to_string(),
            )?;
            if let Ok(n) = answer.parse::<u8>()
                && (starter.min_nodes..=16).contains(&n)
            {
                break Some(n);
            }
            eprintln!("Enter a whole number between {} and 16.", starter.min_nodes);
        }
    } else {
        nodes
    };
    let plan = starter.plan(&std::env::current_dir()?.join(path), name, count)?;
    if guided && !dry_run {
        eprintln!(
            "{} · {} nodes · {} files in {}",
            plan.project,
            plan.nodes,
            plan.files.len(),
            plan.directory.display()
        );
        ensure!(
            matches!(
                ask("Create project?", "N")?.to_lowercase().as_str(),
                "y" | "yes"
            ),
            "setup cancelled. No project created"
        );
    }
    if !dry_run {
        plan.create()?;
    }
    if json {
        let mut value = serde_json::to_value(&plan)?;
        value["created"] = (!dry_run).into();
        println!("{value}");
    } else {
        let label = if dry_run { "Planned" } else { "Created" };
        println!(
            "{label} {} · {} nodes · {}\n{}",
            plan.project,
            plan.nodes,
            id,
            plan.directory.display()
        );
        if dry_run {
            for file in &plan.files {
                println!("  {file}");
            }
        }
        if !starter.extra_tools.is_empty() {
            println!("Additional tools    {}", starter.extra_tools.join(", "));
        }
        if starter.extra_tools.contains(&"rustc") {
            println!(
                "Use Rust with wasm32-unknown-unknown. Review the host build in README.md before granting trust."
            );
        }
        println!("\nIn the new directory run\n  berth doctor --template {id}");
        for cmd in starter.steps {
            if *cmd == "berth down" {
                println!("\nWhen finished");
            }
            println!("  {cmd}");
        }
    }
    Ok(())
}
