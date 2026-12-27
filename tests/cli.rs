use std::{fs, os::unix::fs::symlink, path::Path, process::Command};
use tempfile::tempdir;

fn call(dir: &Path, args: &[&str], ok: bool) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_berth"))
        .current_dir(dir)
        .env_clear()
        .env("HOME", dir)
        .env("PATH", "/missing")
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.success(), ok, "{args:?}: {stdout} {stderr}");
    if ok {
        stdout
    } else {
        assert!(stdout.is_empty());
        stderr
    }
}
#[test]
fn public_interface() {
    let temp = tempdir().unwrap();
    let d = temp.path();
    assert!(call(d, &["--help"], true).contains("doctor"));
    assert_eq!(
        call(d, &["--version"], true).trim(),
        concat!("berth ", env!("CARGO_PKG_VERSION"))
    );
    assert!(call(d, &["validate"], false).contains("berth init"));
    assert!(call(d, &["doctor"], false).contains("freenet missing"));
    assert!(call(d, &["completions", "nushell"], true).contains("berth"));
    assert_eq!(
        call(d, &["schema"], true),
        include_str!("../berth.schema.json")
    );
}
#[test]
fn init_validate_and_discover() {
    let temp = tempdir().unwrap();
    let d = temp.path();
    fs::write(d.join(".gitignore"), "target/").unwrap();
    call(d, &["init", "--name", "demo", "--nodes", "3"], true);
    call(d, &["init", "--name", "changed"], false);
    call(d, &["--file", "custom.toml", "init"], true);
    assert_eq!(
        fs::read_to_string(d.join(".gitignore")).unwrap(),
        "target/\n.berth/\n"
    );
    fs::create_dir(d.join("src")).unwrap();
    let s = call(&d.join("src"), &["config", "--json"], true);
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert_eq!(v["network"]["nodes"], 3);
    assert_eq!(v["project"]["name"], "demo");
    call(d, &["validate"], true);
    assert!(!d.join(".berth").exists());
    for text in ["[bad", "schema_version=2\n[project]\nname='abc'"] {
        fs::write(d.join("berth.toml"), text).unwrap();
        assert!(call(d, &["up"], false).contains("berth.toml"));
    }
}
#[test]
fn idle_lock_corruption_and_drift() {
    let temp = tempdir().unwrap();
    let d = temp.path();
    call(d, &["init"], true);
    for cmd in ["ps", "down", "stop", "down"] {
        call(d, &[cmd], true);
    }
    let lock = fs::File::open(d.join(".berth/lock")).unwrap();
    lock.try_lock().unwrap();
    assert!(call(d, &["up"], false).contains("lock"));
    // Release explicitly before other test threads finish any concurrent fork/exec.
    lock.unlock().unwrap();
    drop(lock);
    let path = d.join(".berth/state.json");
    fs::write(&path, "{").unwrap();
    let err = call(d, &["ps"], false);
    assert!(err.contains("corrupt"), "{err}");
    call(d, &["stop"], true);
    let m: serde_json::Value = serde_json::from_str(&call(d, &["config", "--json"], true)).unwrap();
    for version in [2, 1] {
        let record = serde_json::json!({"version":version,"manifest":m});
        fs::write(&path, record.to_string()).unwrap();
        if version == 2 {
            assert!(call(d, &["up"], false).contains("state version"));
        }
    }
    assert_eq!(call(d, &["ps"], true), "stopped\n");
    fs::write(
        d.join("berth.toml"),
        "schema_version=1\n[project]\nname='other'",
    )
    .unwrap();
    assert!(call(d, &["up"], false).contains("manifest changed"));
    let outside = tempdir().unwrap();
    let safe = outside.path().join("safe");
    fs::write(&safe, "retained").unwrap();
    symlink(outside.path(), d.join(".berth/nodes")).unwrap();
    call(d, &["down", "--volumes"], false);
    assert!(safe.exists());
    fs::remove_file(d.join(".berth/nodes")).unwrap();
    call(d, &["down", "--volumes"], true);
    assert!(d.join("berth.toml").exists());
}
#[test]
fn reject_foreign_state_and_symlinks() {
    let temp = tempdir().unwrap();
    let d = temp.path();
    let other = tempdir().unwrap();
    symlink(other.path(), d.join(".berth")).unwrap();
    call(d, &["init"], true);
    call(d, &["down", "--volumes"], false);
    assert_eq!(other.path().read_dir().unwrap().count(), 0);
    fs::remove_file(d.join(".berth")).unwrap();
    call(d, &["ps"], true);
    call(d, &["--file", "alt.toml", "init"], true);
    assert!(call(d, &["--file", "alt.toml", "down"], false).contains("another manifest"));
}

#[test]
fn access_fails_closed_and_idle_json_is_stable() {
    let temp = tempdir().unwrap();
    let d = temp.path();
    call(d, &["init", "--name", "sample"], true);
    for args in [
        &["exec", "--", "touch", "oops"][..],
        &["exec", "--node", "node-7", "--", "touch", "oops"],
        &["forward", "--port", "8080"],
        &["forward", "--list", "--port", "8000"],
        &["inspect", "--node", "node-6"],
    ] {
        call(d, args, false);
    }
    assert!(!d.join("oops").exists());
    let graph = serde_json::json!({"adjacency":{},"asymmetric":[],"components":[],"connected":false,"edges":[],"missing":[],"unexpected":[]});
    let expected = serde_json::json!({"schema_version":1,"status":"absent","project":"sample","nodes":[],"selected_node":null,"network":graph});
    for cmd in ["peers", "topology"] {
        let value: serde_json::Value =
            serde_json::from_str(&call(d, &[cmd, "--json"], true)).unwrap();
        assert_eq!(value, expected);
    }
    let nu = call(d, &["completions", "nushell"], true);
    for cmd in ["exec", "forward", "inspect", "peers", "topology"] {
        assert!(nu.contains(cmd));
    }
    let result = Command::new(env!("CARGO_BIN_EXE_berth"))
        .current_dir(d)
        .env_clear()
        .env("PATH", "/missing")
        .args(["doctor", "--json"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let doctor: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(doctor["ready"], false);
    assert_eq!(doctor["checks"].as_array().unwrap().len(), 5);
}

#[test]
fn refuse_unexpected_volume_and_changed_policy() {
    use std::os::unix::fs::DirBuilderExt;
    let temp = tempdir().unwrap();
    let d = temp.path();
    call(d, &["init", "--name", "project"], true);
    call(d, &["ps"], true);
    let nodes = d.join(".berth/nodes");
    fs::DirBuilder::new().mode(0o700).create(&nodes).unwrap();
    let foreign = nodes.join("keep");
    fs::write(&foreign, "safe").unwrap();
    let mut m: serde_json::Value =
        serde_json::from_str(&call(d, &["config", "--json"], true)).unwrap();
    m["network"]["persistent"] = false.into();
    fs::write(
        d.join(".berth/state.json"),
        serde_json::json!({"version":1,"manifest":m}).to_string(),
    )
    .unwrap();
    assert!(call(d, &["down"], false).contains("automatic removal"));
    assert!(call(d, &["down", "--volumes"], false).contains("unexpected resource"));
    assert_eq!(fs::read(&foreign).unwrap(), b"safe");
    fs::remove_file(foreign).unwrap();
    symlink(d.join("berth.toml"), nodes.join("node-1")).unwrap();
    call(d, &["down", "--volumes"], false);
    assert!(d.join("berth.toml").exists());
}

#[test]
fn passive_top_and_partial_json() {
    let dir = tempdir().unwrap();
    let d = dir.path();
    assert!(call(d, &["top", "--json"], false).contains("berth init"));
    call(d, &["init", "--nodes", "3"], true);
    let snapshot =
        || serde_json::from_str::<serde_json::Value>(&call(d, &["top", "--json"], true)).unwrap();
    let absent = snapshot();
    assert_eq!(absent["schema_version"], 1);
    assert_eq!(absent["state"], "absent");
    assert_eq!(absent["connected"], serde_json::Value::Null);
    assert_eq!(
        absent["nodes"][0],
        serde_json::json!({"name":"node-1","role":"gateway","process":"stopped","responsive":null,"reported":null,"neighbors":null,"peer_id":null,"observed_at_ms":null,"age_ms":null,"error":null})
    );
    assert!(call(d, &["top"], false).contains("--once"));
    assert!(!call(d, &["top", "--once"], true).contains('\x1b'));
    assert!(!d.join(".berth").exists());
    call(d, &["ps"], true);
    let lock = fs::File::open(d.join(".berth/lock")).unwrap();
    lock.try_lock().unwrap();
    fs::write(d.join(".berth/control"), "CANARY").unwrap();
    let partial = snapshot();
    assert_eq!(partial["state"], "unavailable");
    assert_eq!(partial["sources"]["runtime"], "failed");
    assert!(!partial.to_string().contains("CANARY"));
    fs::write(d.join("berth.toml"), "\x1b]52;c;CANARY").unwrap();
    assert!(!call(d, &["top", "--json"], false).contains("CANARY"));
    assert!(call(d, &["completions", "nushell"], true).contains("berth top"));
}

#[test]
fn offline_bundle_integrity_and_failure_report() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    call(root, &["init", "--name", "lab"], true);
    fs::write(
        root.join("trial.toml"),
        "schema_version=1\nname='failed-start'\nsteps=[{action='connected'}]",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_berth"))
        .current_dir(root)
        .env_clear()
        .env("PATH", "/missing")
        .env("TMPDIR", root)
        .args(["test", "trial.toml", "--bundle", "saved", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["passed"], false);
    let saved = root.join("saved");
    assert_eq!(
        saved.metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(fs::read_to_string(saved.join(".gitignore")).unwrap(), "*\n");
    assert!(!root.join(".berth").exists());
    let info: serde_json::Value =
        serde_json::from_str(&call(root, &["verify", "saved", "--json"], true)).unwrap();
    assert_eq!(info["has_state"], false);
    assert_eq!(info["scenario_passed"], false);
    assert!(call(root, &["restore", "saved"], false).contains("stateful"));
    assert!(
        call(root, &["test", "trial.toml", "--bundle", "saved"], false).contains("already exists")
    );
    let index = saved.join("snapshot.json");
    let original = fs::read(&index).unwrap();
    let mut edited = info.clone();
    edited["schema_version"] = 2.into();
    fs::write(&index, edited.to_string()).unwrap();
    assert!(call(root, &["verify", "saved"], false).contains("unsupported snapshot"));
    fs::write(&index, original).unwrap();
    let link = saved.join("link");
    symlink(root.join("trial.toml"), &link).unwrap();
    assert!(call(root, &["verify", "saved"], false).contains("unsafe file"));
    fs::remove_file(&link).unwrap();
    fs::hard_link(root.join("trial.toml"), &link).unwrap();
    assert!(call(root, &["verify", "saved"], false).contains("unsafe file"));
    fs::remove_file(link).unwrap();
    fs::write(saved.join("scenario.toml"), "edited").unwrap();
    assert!(call(root, &["verify", "saved"], false).contains("checksum"));
    assert!(call(root, &["replay", "saved"], false).contains("checksum"));
}

#[test]
fn protected_snapshot_destinations() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    call(root, &["init"], true);
    assert!(call(root, &["snapshot", ".berth/nodes"], false).contains("outside"));
    assert!(call(root, &["snapshot", "empty"], false).contains("launch state"));
    assert!(!root.join("empty").exists());
    assert!(!root.join(".berth/nodes").exists());
}

#[test]
fn every_starter_is_complete_offline() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let catalog: serde_json::Value =
        serde_json::from_str(&call(root, &["templates", "--json"], true)).unwrap();
    let entries = catalog["templates"].as_array().unwrap();
    assert_eq!(entries.len(), 4);
    for t in entries {
        let id = t["id"].as_str().unwrap();
        let path = root.join(id);
        let mut args = vec!["new", id, "--template", id, "--json", "--dry-run"];
        let mut plan: serde_json::Value = serde_json::from_str(&call(root, &args, true)).unwrap();
        assert_eq!(plan["created"], false);
        assert!(!path.exists());
        args.pop();
        let made: serde_json::Value = serde_json::from_str(&call(root, &args, true)).unwrap();
        plan["created"] = true.into();
        assert_eq!(plan, made);
        assert_eq!(made["nodes"], t["default_nodes"]);
        for file in made["files"].as_array().unwrap() {
            let p = path.join(file.as_str().unwrap());
            assert!(p.is_file() && !p.is_symlink());
        }
        call(&path, &["validate"], true);
        assert!(!path.join(".berth").exists());
        assert!(
            fs::read_to_string(path.join(".gitignore"))
                .unwrap()
                .contains(".berth/")
        );
        if id == "recovery" {
            call(&path, &["test", "recovery.toml", "--check"], true);
        }
        if matches!(id, "guestbook" | "counter") {
            assert!(call(&path, &["build"], false).contains("unapproved"));
            assert!(path.join("contract/Cargo.lock").is_file());
            let m = berth::config::Manifest::load(&path.join("berth.toml")).unwrap();
            assert!(m.applications[id].review.contains(&"build.py".into()));
            for input in &m.applications[id].watch {
                assert!(path.join(input).exists());
            }
        }
    }
}

#[test]
fn creation_refuses_conflicts_and_unsafe_input() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    for args in [
        &["new", "bad", "--template", "alien"][..],
        &["new", "bad", "--nodes", "17"],
        &["new", "bad", "--name", ".."],
        &["new", "bad", "--template", "counter", "--nodes", "2"],
        &["new", "bad", "--file", "different"],
        &["new", "--json"],
        &["new", ".git"],
    ] {
        call(root, args, false);
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    call(root, &["new", "Lab One", "--nodes", "2"], true);
    let m = berth::config::Manifest::load(&root.join("Lab One/berth.toml")).unwrap();
    assert_eq!(m.project.name, "lab-one");
    assert_eq!(m.network.nodes, 2);
    symlink(root.join("nowhere"), root.join("link")).unwrap();
    call(root, &["new", "link"], false);
    assert!(!root.join("nowhere").exists());
    let plan = berth::templates::lookup("guestbook")
        .unwrap()
        .plan(&root.join("race"), None, None)
        .unwrap();
    fs::create_dir(root.join("race")).unwrap();
    assert!(plan.create().is_err());
    assert_eq!(fs::read_dir(root.join("race")).unwrap().count(), 0);
    call(root, &["new", "race"], false);
    assert_eq!(fs::read_dir(root).unwrap().count(), 3);
}

#[test]
fn template_doctor_reports_missing_executables() {
    let tmp = tempdir().unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_berth"))
        .current_dir(tmp.path())
        .env_clear()
        .env("PATH", "/missing")
        .args(["doctor", "--json", "--template", "guestbook"])
        .output()
        .unwrap();
    let checks: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(!result.status.success());
    for tool in ["cargo", "rustc", "node", "python3"] {
        assert!(
            checks["checks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["name"] == tool && c["ok"] == false)
        );
    }
}

#[test]
fn benchmark_validation_and_missing_prerequisites() {
    let d = tempdir().unwrap();
    let root = d.path();
    call(root, &["init"], true);
    for args in [
        &["bench", "--runs", "0"][..],
        &["bench", "--warmup", "6"],
        &["compat", "--nodes", "1,4"],
    ] {
        call(root, args, false);
    }
    for budget in [
        "schema_version=2\n[max]\ntotal_ms=1",
        "schema_version=1\n[max]\nstep_2_connected_ms=1",
        "schema_version=1\n[max]\nstartup_ms=-1",
        "schema_version=1\n[max]",
    ] {
        fs::write(root.join("limits.toml"), budget).unwrap();
        call(root, &["bench", "--budget", "limits.toml"], false);
    }
    for args in [
        &["bench", "--warmup", "1", "--runs", "2"][..],
        &["compat", "--nodes", "3,5", "--runtime-bin", "missing"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_berth"))
            .args(args)
            .arg("--json")
            .current_dir(root)
            .env_clear()
            .env("PATH", "/missing")
            .env("TMPDIR", root)
            .output()
            .unwrap();
        assert!(!out.status.success());
        let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(result["passed"], false);
        if args[0] == "bench" {
            assert_eq!(result["samples"].as_array().unwrap().len(), 1);
            assert_eq!(result["samples"][0]["warmup"], true);
            assert_eq!(result["metrics"], serde_json::json!({}));
        } else {
            assert_eq!(result["cells"].as_array().unwrap().len(), 2);
        }
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 3);
    assert!(!root.join(".berth").exists());
}
