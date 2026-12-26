//! Built-in starters. No input from a template is executed during creation.
use crate::config::{self, Manifest};
use anyhow::{Context, Result, ensure};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
pub struct Template {
    pub id: &'static str,
    pub description: &'static str,
    pub default_nodes: u8,
    pub min_nodes: u8,
    pub extra_tools: &'static [&'static str],
    pub steps: &'static [&'static str],
    #[serde(skip)]
    manifest: &'static str,
    #[serde(skip)]
    assets: &'static [(&'static str, &'static [u8])],
    #[serde(skip)]
    guide: &'static str,
}

macro_rules! contract {
    ($template:literal,$file:literal) => {
        include_bytes!(concat!("../templates/", $template, "/", $file, ".in"))
    };
}

pub const CATALOG: &[Template] = &[
    Template {
        id: "network",
        description: "Explore a private Freenet network without an application.",
        default_nodes: 5,
        min_nodes: 2,
        extra_tools: &[],
        steps: &[
            "berth up",
            "berth peers",
            "berth exec -- fdev query",
            "berth down",
        ],
        manifest: include_str!("../examples/five-node/berth.toml"),
        assets: &[],
        guide: "Node 1 is the gateway. Use berth exec to reach private endpoints. Change network.nodes before your first start.",
    },
    Template {
        id: "recovery",
        description: "Test a partition and a peer crash in a disposable lab.",
        default_nodes: 5,
        min_nodes: 3,
        extra_tools: &["tc"],
        steps: &[
            "berth test recovery.toml --check",
            "berth test recovery.toml",
        ],
        manifest: include_str!("../examples/distributed/berth.toml"),
        assets: &[(
            "recovery.toml",
            include_bytes!("../examples/distributed/recovery.toml"),
        )],
        guide: "Linux needs prio, flower and netem support. Check the reported packet drops before interpreting recovery. The test shuts itself down. Try --junit for CI or --bundle ../run for a private replay bundle. Bundles contain unencrypted keys.",
    },
    Template {
        id: "counter",
        description: "Build a one-byte Rust contract and test publisher disappearance.",
        default_nodes: 3,
        min_nodes: 3,
        extra_tools: &["cargo", "rustc", "python3"],
        steps: &[
            "berth build",
            "berth test disappearance.toml",
            "berth up",
            "berth apps",
            "berth down",
        ],
        manifest: include_str!("../templates/counter/berth.toml"),
        assets: &[
            ("contract/Cargo.toml", contract!("counter", "Cargo.toml")),
            ("contract/Cargo.lock", contract!("counter", "Cargo.lock")),
            ("contract/src/lib.rs", contract!("counter", "lib.rs")),
            ("build.py", include_bytes!("../templates/counter/build.py")),
            ("initial.bin", b"A"),
            ("parameters.bin", b""),
            (
                "disappearance.toml",
                include_bytes!("../templates/counter/disappearance.toml"),
            ),
        ],
        guide: "The contract keeps the larger of two bytes. Edit contract/src/lib.rs and rebuild before testing. The disposable test writes 41 hex, updates to 42 and checks both readers after node 2 exits. The persistent lab starts separately from initial.bin. This example has no browser UI.",
    },
    Template {
        id: "guestbook",
        description: "Sign a local guestbook backed by a Rust state contract.",
        default_nodes: 5,
        min_nodes: 3,
        extra_tools: &["cargo", "rustc", "python3", "node"],
        steps: &[
            "berth up",
            "berth apps",
            "berth open --print-url",
            "berth down",
        ],
        manifest: include_str!("../examples/guestbook/berth.toml"),
        assets: &[
            ("contract/Cargo.toml", contract!("guestbook", "Cargo.toml")),
            ("contract/Cargo.lock", contract!("guestbook", "Cargo.lock")),
            ("contract/src/lib.rs", contract!("guestbook", "lib.rs")),
            ("build.py", include_bytes!("../examples/guestbook/build.py")),
            (
                "initial.bin",
                include_bytes!("../examples/guestbook/initial.bin"),
            ),
            (
                "parameters.bin",
                include_bytes!("../examples/guestbook/parameters.bin"),
            ),
            (
                "preview.py",
                include_bytes!("../examples/guestbook/preview.py"),
            ),
            (
                "web/index.html",
                include_bytes!("../examples/guestbook/web/index.html"),
            ),
            (
                "web/style.css",
                include_bytes!("../examples/guestbook/web/style.css"),
            ),
            (
                "web/app.js",
                include_bytes!("../examples/guestbook/web/app.js"),
            ),
            (
                "web/transport.js",
                include_bytes!("../examples/guestbook/web/transport.js"),
            ),
        ],
        guide: "Before shutdown, visit the exact local preview URL. Sign with a made-up name and refresh. Names are unverified and data is visible within the lab. Edit web/ and run berth watch to rebuild. The preview uses node 2. Inspect the key with berth apps.",
    },
];

pub fn lookup(id: &str) -> Result<&'static Template> {
    CATALOG
        .iter()
        .find(|t| t.id == id)
        .context("unknown template. Run berth templates")
}

#[derive(Serialize)]
pub struct Plan {
    pub schema_version: u8,
    pub template: &'static Template,
    pub directory: PathBuf,
    pub project: String,
    pub nodes: u8,
    pub files: Vec<String>,
    #[serde(skip)]
    content: BTreeMap<&'static str, Vec<u8>>,
}

impl Template {
    pub fn plan(
        &'static self,
        path: &Path,
        name: Option<String>,
        nodes: Option<u8>,
    ) -> Result<Plan> {
        let path = std::env::current_dir()?.join(path);
        let parent = path
            .parent()
            .context("choose a new project directory")?
            .canonicalize()
            .context("project parent must exist")?;
        let directory = parent.join(path.file_name().context("choose a new project directory")?);
        ensure!(
            !directory.try_exists()? && !directory.is_symlink(),
            "{} already exists. Choose a new directory or use berth init inside an existing project",
            directory.display()
        );
        ensure!(
            !directory
                .components()
                .any(|c| matches!(c.as_os_str().to_str(), Some(".git" | ".berth"))),
            "choose a directory outside .git and .berth"
        );
        let mut m: Manifest = toml::from_str(self.manifest)?;
        m.project.name = name.unwrap_or_else(|| config::default_name(&directory));
        m.network.nodes = nodes.unwrap_or(self.default_nodes);
        ensure!(
            m.network.nodes >= self.min_nodes,
            "{} requires at least {} nodes",
            self.id,
            self.min_nodes
        );
        let mut readme = format!(
            "# {}\n\n{}\n\n{}\n\n## Try it\n\nGenerated by Berth {}. Use this build on x86_64 Linux with Freenet 1.0.0, fdev 0.3.344, util-linux and iproute2.\n\n",
            m.project.name,
            self.description,
            self.guide,
            env!("CARGO_PKG_VERSION")
        );
        if !self.extra_tools.is_empty() {
            readme.push_str(&format!(
                "Additional tools include {}.\n\n",
                self.extra_tools.join(", ")
            ));
        }
        if !m.applications.is_empty() {
            for app in m.applications.values_mut() {
                app.review = app
                    .watch
                    .iter()
                    .filter(|p| {
                        p.extension()
                            .is_some_and(|s| s == "py" || s == "toml" || s == "lock")
                    })
                    .cloned()
                    .collect();
            }
            readme.push_str("Review berth.toml, the scripts and contract before approving the first build. Builds execute on your host and Cargo may fetch dependencies. Install the wasm32-unknown-unknown target with your Rust toolchain. With rustup run rustup target add wasm32-unknown-unknown. Use berth trust only after review for noninteractive use.\n\n");
        }
        m.validate()?;
        readme.push_str(&format!("    berth doctor --template {}\n", self.id));
        for step in self.steps {
            if *step == "berth down" {
                readme.push_str("\nWhen finished\n\n");
            }
            readme.push_str(&format!("    {step}\n"));
        }
        readme.push_str("\nNode endpoints live in the lab namespace. Keep .berth private. Down preserves persistent node data. Down --volumes deletes it.\n");
        let mut content = BTreeMap::from([
            ("berth.toml", toml::to_string_pretty(&m)?.into_bytes()),
            (".gitignore", b".berth/\ntarget/\n__pycache__/\n".to_vec()),
            ("README.md", readme.into_bytes()),
        ]);
        for &(file, data) in self.assets {
            content.insert(file, data.to_vec());
        }
        Ok(Plan {
            schema_version: 1,
            template: self,
            directory,
            project: m.project.name,
            nodes: m.network.nodes,
            files: content.keys().map(|p| p.to_string()).collect(),
            content,
        })
    }
}

impl Plan {
    /// Stage the complete tree beside the requested path, then publish once.
    pub fn create(&self) -> Result<()> {
        let stage = tempfile::Builder::new()
            .prefix(".berth-new-")
            .tempdir_in(self.directory.parent().context("missing parent")?)?;
        for (name, data) in &self.content {
            let dest = stage.path().join(name);
            fs::create_dir_all(dest.parent().context("missing file parent")?)?;
            fs::write(dest, data)?;
        }
        Manifest::load(&stage.path().join("berth.toml"))?;
        renameat_with(
            CWD,
            stage.path(),
            CWD,
            &self.directory,
            RenameFlags::NOREPLACE,
        )
        .context("publish new project without overwriting")?;
        Ok(())
    }
}

/// Optional checks only when explicitly requested. Never run build scripts.
pub fn prerequisite(tool: &str) -> Result<String> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH").context("missing PATH")?;
    let exe = std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(tool))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .with_context(|| {
            format!("{tool} missing from absolute PATH entries. Use the Berth development shell")
        })?;
    if tool == "rustc" {
        let dir = tempfile::tempdir()?;
        let output = crate::freenet::checked(
            std::process::Command::new(&exe)
                .current_dir(dir.path())
                .env("RUSTUP_AUTO_INSTALL", "0")
                .args([
                    "--print",
                    "target-libdir",
                    "--target",
                    "wasm32-unknown-unknown",
                ]),
            std::time::Duration::from_secs(5),
        )
        .context("check Rust toolchain for wasm32-unknown-unknown")?;
        let ok = fs::read_dir(output.trim()).is_ok_and(|mut entries| {
            entries.any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().starts_with("libstd-")))
        });
        ensure!(
            ok,
            "missing wasm32-unknown-unknown standard library. Use nix develop or rustup target add wasm32-unknown-unknown"
        );
        return Ok("Rust wasm32-unknown-unknown standard library found".into());
    }
    Ok(format!("{tool} executable found"))
}
