use serde_json::Value;

use super::*;
use crate::cancel::Cancel;
use crate::testing::{Fake, Place, Reply, engine};

const DEPLOYMENT: &str = "/run/hale/install/target/ostree/deploy/default/deploy/x.0";

fn with_program() -> Place {
    let place = Place::new();
    place.put(&format!("{DEPLOYMENT}{PROGRAM}"), "");
    // The way to the internet.
    place.put("/proc/net/route", "Iface\tDestination\nens3\t00000000\t0100A8C0\t0003\n");
    place
}

/// What the screens hear, what the log says, and the commands that were run.
fn played(place: &Place, reply: Reply) -> (Vec<Value>, String, Vec<String>) {
    let mut fake = Fake::default();
    let mut reply = Some(reply);
    fake.on("unshare", move |_| reply.take().unwrap());
    let seen = fake.seen.clone();
    let (mut e, lines, log) = engine(place, &mut fake, Cancel::default());
    run(&mut e, DEPLOYMENT);
    drop(e);
    let lines = lines.text().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let seen = seen.borrow().clone();
    (lines, log.text(), seen)
}

fn lines(lines: &[&str]) -> Reply {
    Reply::Lines(lines.iter().map(|l| (*l).into()).collect())
}

#[test]
fn the_newest_memo_comes_with_the_installation() {
    let (said, _, seen) = played(
        &with_program(),
        lines(&[
            r#"{"state":"start","version":"0.9.1"}"#,
            r#"{"state":"progress","version":"0.9.1","bytes":30,"total":60}"#,
            r#"{"state":"done","version":"0.9.1"}"#,
        ]),
    );
    let states: Vec<&str> = said.iter().map(|l| l["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["start", "progress", "done"]);
    assert!(said.iter().all(|l| l["step"] == "memo"));
    assert_eq!((&said[1]["bytes"], &said[1]["total"]), (&30.into(), &60.into()));
    assert_eq!(said[2]["text"]["tr"], "Memo 0.9.1 hazır");
    assert!(seen[0].starts_with("unshare --mount"));
    assert!(
        seen[0].ends_with(&format!("{DEPLOYMENT} - -- {PROGRAM} --root /proc/self/root")),
        "{seen:?}"
    );
}

#[test]
fn whatever_goes_wrong_the_memo_of_the_system_stays() {
    for reason in ["no_key", "no_manifest", "offline", "newest"] {
        let line = format!(r#"{{"state":"kept","version":"0.9.0","reason":"{reason}"}}"#);
        let (said, log, _) = played(&with_program(), lines(&["not json", &line]));
        assert_eq!(said.last().unwrap()["state"], "done");
        assert_eq!(said.last().unwrap()["text"]["tr"], "Memo hazır");
        assert!(log.contains(reason), "{log}");
    }
    let (said, log, _) = played(&with_program(), Reply::Fail("cannot unpack".into()));
    assert_eq!(said.last().unwrap()["state"], "done");
    assert!(log.contains("cannot unpack"));
    // It ended before it was done.
    let (said, ..) = played(&with_program(), lines(&[r#"{"state":"start","version":"1.0"}"#]));
    assert_eq!(said.last().unwrap()["text"]["tr"], "Memo hazır");
}

#[test]
fn it_is_not_even_asked_without_a_network_or_by_an_older_system() {
    let offline = Place::new();
    offline.put(&format!("{DEPLOYMENT}{PROGRAM}"), "");
    let older = Place::new();
    for place in [offline, older] {
        let (said, _, seen) = played(&place, lines(&[]));
        assert!(said.is_empty() && seen.is_empty());
    }
}

#[test]
fn a_version_is_only_shown_when_it_looks_like_one() {
    let version = |v: &str| News { version: v.into(), ..News::default() }.version().is_some();
    assert!(version("1.4.0-beta+3"));
    assert!(!version("") && !version("1.0 <b>") && !version(&"1".repeat(33)));
}
