use serde_json::Value;
use std::{fs, path::Path, process::Command};
const SPEC: &str = include_str!("../examples/distributed/experiment.toml");
fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for (name, text) in [
        (
            "berth.toml",
            include_str!("../examples/distributed/berth.toml"),
        ),
        (
            "recovery.toml",
            include_str!("../examples/distributed/recovery.toml"),
        ),
        ("lab.toml", SPEC),
    ] {
        fs::write(tmp.path().join(name), text).unwrap();
    }
    tmp
}
fn cli(root: &Path, args: &[&str], success: bool) -> Option<Value> {
    let p = Command::new(env!("CARGO_BIN_EXE_berth"))
        .current_dir(root)
        .env_clear()
        .env("PATH", "/missing")
        .env("TMPDIR", root)
        .arg("experiment")
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(
        p.status.success(),
        success,
        "{}",
        String::from_utf8_lossy(&p.stderr)
    );
    if p.stdout.is_empty() {
        assert!(!success);
        None
    } else {
        Some(serde_json::from_slice(&p.stdout).unwrap())
    }
}
#[test]
fn offline_expansion_and_guard() {
    let d = fixture();
    let root = d.path();
    let spec = SPEC
        .replace("[5]", "[7,5]")
        .replace("repetitions = 2", "repetitions = 3")
        .replace("max_trials = 4", "max_trials = 12");
    let plan = |s: &str| {
        fs::write(root.join("lab.toml"), s).unwrap();
        cli(root, &["plan", "lab.toml"], true).unwrap()
    };
    let a = plan(&spec);
    assert_eq!(a["order"].as_array().unwrap().len(), 12);
    assert_eq!(
        a["cases"][2]["complement"],
        serde_json::json!([2, 4, 5, 6, 7])
    );
    assert_eq!(
        a,
        plan(&spec.replace("[7,5]", "[5,7]").replace("2s", "2000ms"))
    );
    let b = plan(&spec.replace("42", "77"));
    assert_eq!(a["cases"], b["cases"]);
    assert_ne!(a["order"], b["order"]);
    cli(
        root,
        &[
            "run",
            "lab.toml",
            "--expect-plan",
            a["fingerprint"].as_str().unwrap(),
            "--output",
            "new",
        ],
        false,
    );
    assert!(!root.join("new").exists() && !root.join(".berth").exists());
}
#[test]
fn refuse_unsupported_or_excessive_inputs_before_allocation() {
    let d = fixture();
    let root = d.path();
    for (old, new) in [
        ("[5]", "[]"),
        ("[5]", "[5, 5]"),
        ("[5]", "[2]"),
        ("[5]", "[17]"),
        ("500ms", "2000ms"),
        ("500ms", "4294967296000s"),
        ("2s", "-2s"),
        ("2s", "0ms"),
        ("recovery.toml", "../recovery.toml"),
        ("parallelism = 1", "parallelism = 2"),
        ("repetitions = 2", "repetitions = 255"),
        ("30000", "30001"),
        ("seed", "helper"),
        ("nodes", "rate"),
        ("schema_version = 1", "schema_version = 2"),
    ] {
        fs::write(root.join("lab.toml"), SPEC.replace(old, new)).unwrap();
        assert!(
            cli(root, &["run", "lab.toml", "--output", "bad"], false).is_none(),
            "{old}"
        );
        assert!(!root.join("bad").exists() && !root.join(".berth").exists());
    }
}
#[test]
fn missing_tools_are_readable_and_corruption_is_rejected() {
    let d = fixture();
    let root = d.path();
    let a = cli(root, &["run", "lab.toml", "--output", "a"], false).unwrap();
    assert_eq!(a["cases"]["n5-h500"]["blocked"], 2);
    assert_eq!(cli(root, &["report", "a"], false).unwrap(), a);
    assert!(cli(root, &["run", "lab.toml", "--output", "a"], false).is_none());
    let log = root.join("a/trials.jsonl");
    let text = fs::read_to_string(&log).unwrap();
    fs::write(&log, "").unwrap();
    let incomplete = cli(root, &["compare", "a", "a"], false).unwrap();
    assert_eq!(incomplete["cases"][0]["status"], "incomplete");
    fs::write(&log, text.replace("blocked", "passed")).unwrap();
    assert!(cli(root, &["report", "a"], false).is_none());
}
