use std::{fs, process::Command};
const BIN: &str = env!("CARGO_BIN_EXE_berth");

fn check(steps: &str) -> bool {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("berth.toml"),
        "schema_version=1\n[project]\nname='isolated'\n[network]\nnodes=3",
    )
    .unwrap();
    fs::write(
        d.path().join("case.toml"),
        format!("schema_version=1\nname='test'\n{steps}"),
    )
    .unwrap();
    let output = Command::new(BIN)
        .env("PATH", "")
        .current_dir(d.path())
        .args(["test", "case.toml", "--check", "--json"])
        .output()
        .unwrap();
    assert!(!d.path().join(".berth").exists());
    if output.status.success() {
        assert_eq!(output.stdout, b"{\"valid\":true}\n");
        true
    } else {
        assert!(output.stdout.is_empty() && !output.stderr.is_empty());
        false
    }
}
#[test]
fn validates_sequence_without_runtime() {
    assert!(check(
        "steps=[{action='delay',node=3,ms=20},{action='traffic',min_packets=1},{action='heal'},{action='crash',node=1},{action='restart',node=1},{action='connected'}]"
    ));
    for s in [
        "steps=[]",
        "extra=1\nsteps=[{action='connected'}]",
        "timeout_seconds=0\nsteps=[{action='connected'}]",
        "steps=[{action='connected',unknown=3}]",
        "steps=[{action='restart',node=4}]",
        "steps=[{action='partition',group=[1,1]}]",
        "steps=[{action='loss',node=2,percent=0}]",
        "steps=[{action='traffic',min_drops=1}]",
        "steps=[{action='heal'}]",
        "steps=[{action='delay',node=1,ms=30},{action='partition',group=[1]}]",
        "steps=[{action='crash',node=2},{action='restart',node=1}]",
        "steps=[{action='crash',node=2},{action='connected'}]",
        "steps=[{action='converge',nodes=[1],contract='missing',expected_hex='00'}]",
        "steps=[{action='put',node=2,contract='x',state_hex='00',code='../other.wasm'}]",
        "steps=[{action='exec',command='true'}]",
    ] {
        assert!(!check(s), "{s}");
    }
}

#[test]
fn missing_runtime_is_a_failed_suite_with_cleanup() {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("berth.toml"),
        "schema_version=1\n[project]\nname='test'",
    )
    .unwrap();
    fs::write(
        d.path().join("case.toml"),
        "schema_version=1\nname='suite'\nsteps=[{action='connected'}]",
    )
    .unwrap();
    for format in ["--json", "--junit"] {
        let out = Command::new(BIN)
            .current_dir(d.path())
            .env("PATH", "")
            .env("TMPDIR", d.path())
            .args(["test", "case.toml", format])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
        if format == "--json" {
            let r: berth::testkit::Report = serde_json::from_slice(&out.stdout).unwrap();
            assert!(!r.passed);
            assert_eq!(
                r.steps
                    .iter()
                    .map(|s| s.status.as_str())
                    .collect::<Vec<_>>(),
                ["failed", "skipped", "passed"]
            );
        } else {
            let xml = String::from_utf8(out.stdout).unwrap();
            assert!(
                xml.contains("failures=\"1\" skipped=\"1\"")
                    && xml.contains("<failure>")
                    && xml.contains("<skipped/>")
            );
        }
    }
}
