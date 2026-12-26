use berth::config::Manifest;
use std::{fs, os::unix::fs::symlink, path::Path, process::Command, time::Duration};
use tempfile::tempdir;
const BASE: &str = "schema_version=1\n[project]\nname='test'\n";
fn call(d: &Path, args: &[&str], success: bool) -> String {
    let result = command(d).args(args).output().unwrap();
    let err = String::from_utf8(result.stderr).unwrap();
    assert_eq!(result.status.success(), success, "{args:?} {err}");
    if success {
        String::from_utf8(result.stdout).unwrap()
    } else {
        err
    }
}
fn command(d: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_berth"));
    cmd.current_dir(d)
        .env("XDG_STATE_HOME", d.parent().unwrap().join("trust"))
        .stdin(std::process::Stdio::null());
    cmd
}
fn app(n: &str, deps: &str) -> String {
    format!(
        "[applications.{n}]\nbuild=['sh','make it','{n}']\nwatch=['make it']\ndepends_on=[{deps}]\n"
    )
}
#[test]
fn strict_graph() {
    let parse = |s: String| toml::from_str::<Manifest>(&format!("{BASE}{s}")).unwrap();
    let m = parse(app("a", "'b','c'") + &app("b", "'d'") + &app("c", "'d'") + &app("d", ""));
    assert_eq!(m.order(Some("a")).unwrap(), ["d", "b", "c", "a"]);
    assert_eq!(m.network_only(), parse(String::new()));
    assert!(
        !serde_json::to_string(&m.network_only())
            .unwrap()
            .contains("applications")
    );
    assert!(m.order(Some("e")).is_err());
    assert!(
        parse(app("a", "'b'") + &app("b", "'c'") + &app("c", "'a'"))
            .validate()
            .unwrap_err()
            .to_string()
            .contains("a -> b -> c -> a")
    );
    for s in [
        app("a", "'b'"),
        app("a", "'a'"),
        app("a", "'b','b'") + &app("b", ""),
        app("BAD", ""),
        app("a", "").replace("'make it']", "'../outside']"),
        app("a", "").replace("'sh'", "''"),
        app("a", "") + "path='/tmp'",
    ] {
        assert!(parse(s).validate().is_err())
    }
    for s in [
        app("a", "") + &app("a", ""),
        app("a", "") + "unsupported=true",
        app("a", "").replace("'sh'", "42"),
    ] {
        assert!(toml::from_str::<Manifest>(&format!("{BASE}{s}")).is_err())
    }
}
fn project(root: &Path) -> std::path::PathBuf {
    let d = root.join("with spaces");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("berth.toml"), BASE.to_owned() + &app("a", "")).unwrap();
    fs::write(d.join("make it"), "touch ran; exit 9").unwrap();
    d
}
#[test]
fn approval_and_passive_commands() {
    let tmp = tempdir().unwrap();
    let d = project(tmp.path());
    assert!(call(&d, &["up"], false).contains("unapproved"));
    assert!(!d.join(".berth").exists());
    for c in ["validate", "config", "ps", "inspect", "apps"] {
        call(&d, &[c], true);
    }
    call(&d, &["trust"], true);
    call(&d, &["build", "unknown"], false);
    assert!(!d.join("ran").exists());
    assert!(call(&d, &["build"], false).contains("exit status: 9"));
    assert_eq!(
        command(&d).arg("build").output().unwrap().status.code(),
        Some(9)
    );
    fs::write(
        d.join("berth.toml"),
        BASE.to_owned() + &app("a", "").replace("'sh'", "'missing-tool-berth'"),
    )
    .unwrap();
    assert!(call(&d, &["build"], false).contains("unapproved"));
    call(&d, &["trust"], true);
    assert!(call(&d, &["build"], false).contains("launch missing-tool"));
    fs::remove_file(d.join("make it")).unwrap();
    symlink(tmp.path(), d.join("make it")).unwrap();
    assert!(call(&d, &["validate"], false).contains("symlink"));
}
#[test]
fn promotion_and_rejection() {
    let tmp = tempdir().unwrap();
    let d = project(tmp.path());
    // Minimal structural fixture with four exported functions, never deployed.
    let mut wasm = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\x03\x02\x01\0".to_vec();
    let mut exports = vec![4];
    for name in [
        "validate_state",
        "update_state",
        "summarize_state",
        "get_state_delta",
    ] {
        exports.push(name.len() as u8);
        exports.extend(name.as_bytes());
        exports.extend([0, 0]);
    }
    wasm.extend([7, exports.len() as u8]);
    wasm.extend(exports);
    wasm.extend([10, 4, 1, 2, 0, 11]);
    fs::write(d.join("fixture"), wasm).unwrap();
    let script = r#"set -e
echo "$1" >> runs
cp fixture "$BERTH_OUT/contract.wasm"
touch "$BERTH_OUT/initial.bin" "$BERTH_OUT/parameters.bin"
"#;
    fs::write(d.join("make it"), script).unwrap();
    call(&d, &["trust"], true);
    for _ in 0..2 {
        let v: serde_json::Value =
            serde_json::from_str(&call(&d, &["build", "--json"], true)).unwrap();
        assert_eq!(v["events"][0]["result"], "ok")
    }
    let index = d.join(".berth/builds/a.json");
    let saved = fs::read(&index).unwrap();
    for bad in [
        "ln -s / x; ln -s x \"$BERTH_OUT/bad\"",
        "echo bad > \"$BERTH_OUT/contract.wasm\"",
        "rm \"$BERTH_OUT/parameters.bin\"",
        "exit 3",
    ] {
        fs::write(d.join("make it"), format!("{script}{bad}")).unwrap();
        call(&d, &["build"], false);
        assert_eq!(fs::read(&index).unwrap(), saved);
    }
    let v: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    fs::write(
        d.join(".berth/builds")
            .join(v["revision"].as_str().unwrap())
            .join("contract.wasm"),
        "bad",
    )
    .unwrap();
    call(&d, &["apps"], false);
}
#[test]
fn cancelled_build() {
    let tmp = tempdir().unwrap();
    let d = project(tmp.path());
    fs::write(d.join("make it"), "touch started; sleep 30").unwrap();
    call(&d, &["trust"], true);
    let mut child = command(&d).arg("build").spawn().unwrap();
    for _ in 0..100 {
        if d.join("started").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    use nix::{
        sys::signal::{Signal, kill},
        unistd::Pid,
    };
    kill(Pid::from_raw(child.id() as i32), Signal::SIGINT).unwrap();
    assert!(!child.wait().unwrap().success());
    assert!(d.join("started").exists());
    assert!(!d.join(".berth/builds/a.json").exists());
}

#[test]
fn legacy_volume_ownership() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempdir().unwrap();
    let d = project(tmp.path());
    call(&d, &["ps"], true);
    let root = d.join(".berth");
    let manifest: Manifest = toml::from_str(BASE).unwrap();
    fs::write(
        root.join("state.json"),
        serde_json::to_vec(&serde_json::json!({"version":1,"manifest":manifest})).unwrap(),
    )
    .unwrap();
    for dir in ["nodes", "nodes/node-1", "nodes/node-1/apps"] {
        fs::create_dir(root.join(dir)).unwrap();
        fs::set_permissions(root.join(dir), fs::Permissions::from_mode(0o700)).unwrap();
    }
    let unknown = root.join("nodes/node-1/apps/personal.txt");
    fs::write(&unknown, "keep").unwrap();
    call(&d, &["down"], true);
    assert!(call(&d, &["down", "--volumes"], false).contains("unexpected deployment"));
    assert_eq!(fs::read_to_string(&unknown).unwrap(), "keep");
    fs::remove_file(unknown).unwrap();
    call(&d, &["down", "--volumes"], true);
    assert!(!root.join("nodes").exists())
}

#[test]
fn web_build_review_and_artifacts() {
    let tmp = tempdir().unwrap();
    let d = project(tmp.path());
    let manifest = BASE.to_owned() + &app("a", "") + "review=['make it']\n";
    fs::write(
        d.join("berth.toml"),
        manifest.replace("review=['make it']", "review=['other']"),
    )
    .unwrap();
    assert!(call(&d, &["validate"], false).contains("review files"));
    fs::write(d.join("berth.toml"), &manifest).unwrap();
    let script = r#"set -eu
mkdir -p "$BERTH_OUT/website/my assets"
echo '<h1>Hi</h1>' > "$BERTH_OUT/website/index.html"
echo css > "$BERTH_OUT/website/my assets/index.css"
"#;
    fs::write(d.join("make it"), script).unwrap();
    call(&d, &["trust"], true);
    call(&d, &["build"], true);
    let first = call(&d, &["apps", "--json"], true);
    let json: serde_json::Value = serde_json::from_str(&first).unwrap();
    let row = &json["applications"][0];
    assert!(row["artifacts"]["website"].is_string());
    assert!(row["browser_verified"].is_null());
    assert!(row["independent_read"].is_null());
    assert_eq!(row["listener"], false);
    fs::write(d.join("make it"), format!("{script}touch ran\n")).unwrap();
    assert!(call(&d, &["build"], false).contains("unapproved"));
    assert!(!d.join("ran").exists());
    call(&d, &["trust"], true);
    fs::write(
        d.join("berth.toml"),
        manifest.replace("'make it','a'", "'make it','pin2'"),
    )
    .unwrap();
    assert!(call(&d, &["build"], false).contains("unapproved"));
    for extra in [
        "rm \"$BERTH_OUT/website/index.html\"",
        "ln -s / \"$BERTH_OUT/website/link\"",
        "touch \"$BERTH_OUT/initial.bin\"",
        "echo no > \"$BERTH_OUT/delegate\"",
    ] {
        fs::write(d.join("make it"), format!("{script}{extra}")).unwrap();
        call(&d, &["trust"], true);
        call(&d, &["build"], false);
        let after: serde_json::Value =
            serde_json::from_str(&call(&d, &["apps", "--json"], true)).unwrap();
        assert_eq!(after["applications"][0]["built"], row["built"]);
        assert_eq!(after["applications"][0]["build_incomplete"], true);
    }
    for args in [
        vec!["open", "--print-url", "--lab-browser"],
        vec!["open", "--headless"],
    ] {
        assert_eq!(
            command(&d).args(args).output().unwrap().status.code(),
            Some(2)
        );
    }
}

#[test]
fn failed_attempt_is_sanitized_and_optional() {
    let tmp = tempdir().unwrap();
    let d = project(tmp.path());
    fs::write(
        d.join("make it"),
        "printf 'SyntaxError: CANARY\\033]52;c;private\\007' >&2; exit 13",
    )
    .unwrap();
    call(&d, &["top", "--once"], true);
    assert!(!d.join(".berth").exists());
    call(&d, &["trust"], true);
    call(&d, &["build"], false);
    let history = d.join(".berth/builds/activity-v1");
    let raw = call(&d, &["top", "--once", "--json"], true);
    let plain = call(&d, &["top", "--once"], true);
    for report in [&plain, &raw, &fs::read_to_string(&history).unwrap()] {
        for token in ["CANARY", "private", "\\u001b", "\x1b", "make it"] {
            assert!(!report.contains(token))
        }
    }
    let s: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let b = &s["applications"][0]["build"];
    assert_eq!(b["reason"], "syntax");
    assert_eq!(b["exit_code"], 13);
    assert!(plain.contains("syntax error"));
    fs::write(&history, "CANARY").unwrap();
    let s: serde_json::Value = serde_json::from_str(&call(&d, &["top", "--json"], true)).unwrap();
    assert_eq!(s["sources"]["activity"], "failed");
    assert!(s["applications"][0]["build"].is_null());
    fs::remove_file(&history).unwrap();
    symlink(d.join("make it"), &history).unwrap();
    assert_eq!(
        command(&d).arg("build").output().unwrap().status.code(),
        Some(13)
    );
    assert!(history.is_symlink());
}

#[test]
fn pending_revision_never_inherits_reader_evidence() {
    use curve25519_dalek::montgomery::MontgomeryPoint;
    use serde_json::{Value, json};
    let tmp = tempdir().unwrap();
    let d = project(tmp.path());
    call(&d, &["ps"], true);
    let base = d.join(".berth/nodes/node-1");
    fs::create_dir_all(base.join("data/secrets")).unwrap();
    fs::create_dir_all(base.join("apps")).unwrap();
    let secret = [42; 32];
    fs::write(
        base.join("data/secrets/transport_keypair"),
        hex::encode(secret),
    )
    .unwrap();
    let gateway = format!(
        "127.0.0.1:31001,{}",
        hex::encode(MontgomeryPoint::mul_base_clamped(secret).as_bytes())
    );
    for (byte, ext) in [(3, "json"), (4, "pending")] {
        let files = json!({"website":hex::encode([byte;32])});
        use sha2::{Digest, Sha256};
        let revision = hex::encode(Sha256::digest(serde_json::to_vec(&files).unwrap()));
        let record = json!({
          "version":1,"gateway":gateway,"key":bs58::encode([byte;32]).into_string(),
          "writer":"node-2","reader":"node-3","kind":"web-container",
          "verified_at":12345,"versions":["CANARY"],
          "build":{"version":1,"app":"a","revision":revision,"inputs":"CANARY",
                   "dependencies":{},"tools":{},"files":files}});
        fs::write(base.join(format!("apps/a.{ext}")), record.to_string()).unwrap();
    }
    let raw = call(&d, &["top", "--json"], true);
    assert!(!raw.contains("CANARY"));
    assert!(!raw.contains(&hex::encode(secret)));
    let s: Value = serde_json::from_str(&raw).unwrap();
    let a = &s["applications"][0];
    assert_eq!(a["deployed"]["verified_at_s"], 12345);
    assert_eq!(a["deployed"]["browser_location"], "lab");
    assert!(a["pending"]["key"].is_string());
    assert_ne!(a["pending"]["key"], a["deployed"]["key"]);
    assert_ne!(a["pending"]["revision"], a["deployed"]["revision"]);
    assert!(a["pending"]["reader"].is_null());
    assert!(a["pending"]["verified_at_s"].is_null());
    assert!(a["available"].is_null());
}
