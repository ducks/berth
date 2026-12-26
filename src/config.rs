use anyhow::{Context, Result, bail, ensure};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[schemars(range(min = 1, max = 1))]
    pub schema_version: u32,
    pub project: Project,
    #[serde(default)]
    pub network: Network,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub applications: BTreeMap<String, Application>,
}
fn here() -> PathBuf {
    ".".into()
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Application {
    #[serde(default = "here")]
    pub path: PathBuf,
    pub build: Vec<String>,
    pub watch: Vec<PathBuf>,
    /// Files whose contents must be approved again when edited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub review: Vec<PathBuf>,
    #[serde(default)]
    pub depends_on: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Project {
    #[schemars(regex(pattern = "^[a-z0-9][a-z0-9_-]{0,62}$"))]
    pub name: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Network {
    #[schemars(range(min = 2, max = 16))]
    pub nodes: u8,
    pub persistent: bool,
    pub isolation: Isolation,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Isolation {
    Local,
}
impl Default for Network {
    fn default() -> Self {
        Self {
            nodes: 5,
            persistent: true,
            isolation: Isolation::Local,
        }
    }
}
impl Manifest {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let m: Self = toml::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
        m.validate()
            .with_context(|| format!("invalid {}", path.display()))?;
        let root = path
            .canonicalize()?
            .parent()
            .context("manifest directory")?
            .to_owned();
        for (name, a) in &m.applications {
            let dir = root.join(&a.path);
            ensure!(
                dir.is_dir() && dir.canonicalize()? == dir,
                "{name}: missing directory or symlink in path"
            );
            for watch in a.watch.iter().chain(&a.review) {
                let file = dir.join(watch);
                for p in file.ancestors().take_while(|p| *p != dir) {
                    ensure!(!p.is_symlink(), "{name}: symlink in {}", watch.display());
                }
            }
        }
        Ok(m)
    }
    pub fn network_only(&self) -> Self {
        Self {
            applications: Default::default(),
            ..self.clone()
        }
    }
    pub fn order(&self, selected: Option<&str>) -> Result<Vec<String>> {
        let mut out = vec![];
        fn visit(
            m: &Manifest,
            n: &str,
            stack: &mut Vec<String>,
            out: &mut Vec<String>,
        ) -> Result<()> {
            if out.iter().any(|s| s == n) {
                return Ok(());
            }
            let a = m
                .applications
                .get(n)
                .with_context(|| format!("unknown application {n}"))?;
            if stack.iter().any(|s| s == n) {
                bail!("dependency cycle: {} -> {n}", stack.join(" -> "))
            }
            stack.push(n.into());
            for d in &a.depends_on {
                visit(m, d, stack, out)?;
            }
            stack.pop();
            out.push(n.into());
            Ok(())
        }
        if let Some(n) = selected {
            visit(self, n, &mut vec![], &mut out)?
        } else {
            for n in self.applications.keys() {
                visit(self, n, &mut vec![], &mut out)?
            }
        }
        Ok(out)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.schema_version == 1,
            "unsupported schema_version {}, expected 1",
            self.schema_version
        );
        let n = &self.project.name;
        ensure!(
            n.len() <= 63
                && n.starts_with(|c: char| c.is_ascii_alphanumeric())
                && n.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_".contains(&c)),
            "project.name must match [a-z0-9][a-z0-9_-]{{0,62}}"
        );
        ensure!(
            (2..=16).contains(&self.network.nodes),
            "network.nodes must be between 2 and 16"
        );
        ensure!(self.applications.len() <= 32, "maximum 32 applications");
        for (name, a) in &self.applications {
            ensure!(valid_name(name), "invalid application name {name}");
            ensure!(
                a.build.first().is_some_and(|v| !v.trim().is_empty())
                    && a.build.iter().all(|v| !v.contains('\0')),
                "{name}: expected a nonempty build argv"
            );
            ensure!(!a.watch.is_empty(), "{name}: declare watch inputs");
            for p in &a.review {
                ensure!(
                    a.watch.contains(p),
                    "{name}: review files must also appear in watch"
                );
            }
            for p in std::iter::once(&a.path).chain(&a.watch) {
                ensure!(!p.as_os_str().is_empty() && p.components().all(|c|matches!(c,std::path::Component::Normal(v) if v!=".berth" && v!=".git")||matches!(c,std::path::Component::CurDir)),"{name}: unsafe path {}",p.display())
            }
            for (i, d) in a.depends_on.iter().enumerate() {
                ensure!(
                    !a.depends_on[..i].contains(d),
                    "{name}: duplicate dependency {d}"
                );
            }
        }
        self.order(None)?;
        Ok(())
    }
}
pub fn valid_name(n: &str) -> bool {
    n.len() <= 63
        && n.starts_with(|c: char| c.is_ascii_alphanumeric())
        && n.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_".contains(&c))
}
pub fn discover(dir: &Path, file: Option<&Path>) -> Result<PathBuf> {
    if let Some(f) = file {
        return dir
            .join(f)
            .canonicalize()
            .with_context(|| format!("locate {}", f.display()));
    }
    for p in dir.ancestors() {
        let candidate = p.join("berth.toml");
        if candidate.try_exists()? {
            return Ok(candidate.canonicalize()?);
        }
    }
    bail!("no berth.toml found here or in a parent directory. Run 'berth init'")
}
pub fn init(path: &Path, name: Option<String>, nodes: u8) -> Result<Manifest> {
    let dir = path
        .parent()
        .context("invalid manifest path")?
        .canonicalize()?;
    let name = name.unwrap_or_else(|| {
        let raw = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let label: String = raw
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let label = label.trim_matches('-');
        if label.is_empty() {
            "project".into()
        } else {
            label.chars().take(63).collect()
        }
    });
    let m = Manifest {
        schema_version: 1,
        project: Project { name },
        applications: Default::default(),
        network: Network {
            nodes,
            ..Default::default()
        },
    };
    m.validate()?;
    let ignore = dir.join(".gitignore");
    ensure!(!ignore.is_symlink(), "refusing .gitignore symlink");
    crate::state::regular(&ignore)?;
    let old = if ignore.try_exists()? {
        fs::read_to_string(&ignore)?
    } else {
        String::new()
    };
    let mut file = fs::File::create_new(path)
        .with_context(|| format!("create {} without overwriting", path.display()))?;
    file.write_all(toml::to_string_pretty(&m)?.as_bytes())?;
    if !old
        .lines()
        .any(|l| matches!(l.trim(), ".berth" | ".berth/" | "/.berth/" | "/.berth"))
    {
        let mut f = OpenOptions::new().create(true).append(true).open(ignore)?;
        if !old.is_empty() && !old.ends_with('\n') {
            writeln!(f)?;
        }
        writeln!(f, ".berth/")?;
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_constraints() {
        let base = "schema_version=1\n[project]\nname='x'";
        let parse = |s: &str| toml::from_str::<Manifest>(s);
        let mut m = parse(base).unwrap();
        assert_eq!(m.network, Network::default());
        assert!(m.validate().is_ok());
        for name in [
            "",
            "_oops",
            "A",
            "x/y",
            "..",
            "two words",
            "möwe",
            &"x".repeat(64),
        ] {
            m.project.name = name.to_string();
            assert!(m.validate().is_err());
        }
        for suffix in [
            "\nextra=1",
            "\n[network]\nunknown=2",
            "\n[network]\nisolation='public'",
            "\n[network]\nnodes=-1",
            "\n[network]\nnodes=256",
            "\n[network]\nnodes=2.2",
        ] {
            assert!(parse(&format!("{base}{suffix}")).is_err());
        }
        for count in [0, 1, 2, 5, 16, 17] {
            let m = parse(&format!("{base}\n[network]\nnodes={count}")).unwrap();
            assert_eq!(m.validate().is_ok(), (2..=16).contains(&count));
        }
        let mut m = parse(base).unwrap();
        m.schema_version = 2;
        assert!(m.validate().is_err());
    }
    #[test]
    fn nearest_and_explicit() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().canonicalize().unwrap();
        fs::create_dir_all(p.join("a/b")).unwrap();
        for f in ["berth.toml", "a/berth.toml"] {
            fs::write(p.join(f), "").unwrap();
        }
        assert_eq!(
            discover(&p.join("a/b"), None).unwrap(),
            p.join("a/berth.toml")
        );
        assert_eq!(
            discover(&p.join("a/b"), Some(Path::new("../../berth.toml"))).unwrap(),
            p.join("berth.toml")
        );
    }
}
