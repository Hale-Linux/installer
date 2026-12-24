//! The large medium: the newer system of the registry is wanted, the one on the medium is the spare.

use super::tests::*;
use super::*;
use crate::testing::{Computer, Reply, is_bootc};

fn newer() -> Plan {
    plan(|p| {
        p["image"]["spare"] = serde_json::json!({
            "source": "docker://127.0.0.1:5000/hale-linux/hale:45", "insecure": true});
    })
}

fn sources(computer: &Computer) -> Vec<bool> {
    let commands = commands(computer);
    let bootc = commands.iter().filter(|c| is_the_installation(c));
    bootc.map(|c| c.contains("--source-imgref docker://127.0.0.1:5000/hale-linux/hale@")).collect()
}

fn is_the_installation(command: &str) -> bool {
    command.contains(" bootc install ")
}

#[test]
fn the_newer_system_is_installed_when_it_is_there() {
    let mut computer = Computer::new();
    assert_eq!(go(&mut computer, &newer()).0, End::Done);
    assert_eq!(sources(&computer), [false]);
}

#[test]
fn the_medium_steps_in_without_an_error() {
    for (program, answer) in [
        ("skopeo", "dial tcp: lookup ghcr.io: no such host"),
        ("skopeo", "manifest unknown"),
        ("ostree", "A signature was required, but no signature exists"),
    ] {
        let mut computer = Computer::new();
        computer.rule = Box::new(move |cmd| {
            let there = cmd.args.last().is_some_and(|a| a.contains("ghcr.io"));
            (cmd.program == program && there).then(|| Reply::Fail(answer.into()))
        });
        let (end, lines, log) = go(&mut computer, &newer());
        assert_eq!(end, End::Done, "{}", log.text());
        assert_eq!(sources(&computer), [true], "{answer}");
        assert!(lines.iter().all(|l| l["state"] != "failed"));
        // The installed system still looks for its updates on the internet.
        let commands = commands(&computer);
        assert!(commands.iter().any(|c| c.contains("--target-imgref ghcr.io/hale-linux/hale:45")));
    }
}

#[test]
fn a_lost_download_is_not_waited_for() {
    let mut computer = Computer::new();
    computer.rule = Box::new(|cmd| {
        let there = is_bootc(cmd) && cmd.args.iter().any(|a| a.starts_with("docker://ghcr.io"));
        there.then(|| Reply::Fail("error: Fetching: unexpected EOF".into()))
    });
    let (end, lines, log) = go(&mut computer, &newer());
    assert_eq!(end, End::Done, "{}", log.text());
    assert_eq!(sources(&computer), [false, true]);
    let commands = commands(&computer);
    let second = commands.iter().rfind(|c| is_the_installation(c)).unwrap();
    assert!(second.contains(" --replace alongside "));
    assert!(!commands.iter().any(|c| c.starts_with("sleep")));
    assert!(lines.iter().any(|l| l["text"]["tr"] == say::writing().tr.as_str()));
    let overall: Vec<f64> = lines.iter().map(|l| l["overall"].as_f64().unwrap()).collect();
    assert!(overall.windows(2).all(|two| two[0] <= two[1]), "{overall:?}");
}

#[test]
fn a_full_disk_is_full_for_the_medium_too() {
    let mut computer = Computer::new();
    computer.rule = Box::new(|cmd| {
        is_bootc(cmd).then(|| Reply::Fail("error: write: No space left on device".into()))
    });
    assert_eq!(go(&mut computer, &newer()).0, End::Failed);
    assert_eq!(sources(&computer), [false]);
}
