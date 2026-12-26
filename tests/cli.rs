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
