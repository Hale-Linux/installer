//! The program as the screens use it.

use std::io::Write;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn hale(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hale-install"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It may end before it has read everything.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

fn plan() -> Value {
    json!({
        "version": 1, "language": "tr", "locale": "tr_TR.UTF-8", "timezone": "Europe/Istanbul",
        "keyboard": {"layout": "tr", "variant": ""},
        "disk": {"mode": "erase", "path": "/dev/not-there", "start": 0, "size": 0,
                 "encrypt": true, "passphrase": "disk-parolasi"},
        "user": {"name": "deniz", "full_name": "Deniz Kaya", "password": "kisi-parolasi", "autologin": false},
        "hostname": "hale", "apps": [],
        "memo": {"mode": "free", "provider": "", "api_key": "", "model": ""},
        "image": {"source": "docker://127.0.0.1:1/hale:45", "target": "127.0.0.1:1/hale:45", "insecure": true}
    })
}

#[test]
fn check_answers_with_the_field_and_both_languages() {
    let output = hale(&["check"], &plan().to_string());
    assert!(output.status.success());
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["ok"], false);
    let errors = answer["errors"].as_array().unwrap();
    assert_eq!(errors.last().unwrap()["field"], "disk.path");
    for error in errors {
        assert!(error["text"]["tr"].is_string() && error["text"]["en"].is_string());
    }
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains("parolasi"));
}

#[test]
fn check_does_not_repeat_a_broken_plan() {
    let mut plan = plan();
    plan["user"]["password"] = json!(["kisi-parolasi"]);
    for input in [plan.to_string(), "{".into(), String::new()] {
        let output = hale(&["check"], &input);
        let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(answer["errors"][0]["field"], "plan");
        assert!(!String::from_utf8_lossy(&output.stderr).contains("parolasi"));
    }
}

#[test]
fn probe_answers_on_any_computer() {
    let output = hale(&["probe"], "");
    assert!(output.status.success());
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    for field in
        ["firmware", "secure_boot", "memory_mb", "cpu", "gpus", "battery", "network", "disks"]
    {
        assert!(!answer[field].is_null(), "{field}");
    }
    assert!(answer["memory_mb"].as_u64().unwrap() > 0);
}

#[test]
fn unknown_words_explain_the_program() {
    for args in [&[][..], &["install"], &["run", "--force"], &["probe", "x"]] {
        let output = hale(args, "");
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("--dry-run"));
    }
    assert!(hale(&["--help"], "").status.success());
    let version = hale(&["--version"], "");
    assert_eq!(
        String::from_utf8_lossy(&version.stdout),
        format!("hale-install {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn stands_in_for_podman() {
    let place = std::env::temp_dir().join(format!("hale-podman-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&place);
    std::fs::create_dir_all(&place).unwrap();
    let podman = place.join("podman");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_hale-install"), &podman).unwrap();
    let ask = |args: &[&str]| Command::new(&podman).args(args).output().unwrap().status.code();
    assert_eq!(ask(&["--root", "/x", "--runroot", "/proc/self/fd/3", "images"]), Some(0));
    assert_eq!(ask(&["pull", "x"]), Some(125));
    std::fs::remove_dir_all(&place).unwrap();
}

/// Compares the catalogue with Flathub. Needs the internet: `cargo test -- --ignored flathub`.
#[test]
#[ignore = "needs the internet"]
fn flathub_still_has_every_application() {
    let get = |what: &str| -> Value {
        let url = format!("https://flathub.org/api/v2/{what}");
        let output =
            Command::new("curl").args(["-fsS", "--retry", "3", "--max-time", "30", &url]).output();
        serde_json::from_slice(&output.unwrap().stdout).unwrap_or_else(|e| panic!("{url}: {e}"))
    };
    let catalogue: Value = serde_json::from_str(include_str!("../../../data/apps.json")).unwrap();
    let mut wrong = Vec::new();
    for app in catalogue["apps"].as_array().unwrap() {
        let id = app["id"].as_str().unwrap();
        let (now, about) = (get(&format!("summary/{id}")), get(&format!("appstream/{id}")));
        if about["is_eol"] == true || now["metadata"]["runtimeIsEol"] == true {
            wrong.push(format!("{id} is no longer maintained"));
        }
        let runtime =
            now["metadata"]["runtime"].as_str().unwrap_or_default().replace("/x86_64/", "//");
        if app["needs"][0] != runtime.as_str() {
            wrong.push(format!("{id} needs {runtime} now"));
        }
        for (ours, theirs) in [("download", "download_size"), ("installed", "installed_size")] {
            let (old, new) = (app[ours].as_f64().unwrap(), now[theirs].as_f64().unwrap_or(0.0));
            if !(0.7..1.4).contains(&(new / old)) {
                wrong.push(format!("{id}: {ours} is {new} now, not {old}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
