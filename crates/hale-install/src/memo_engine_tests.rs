use serde_json::{Value, json};

use super::*;
use crate::cancel::Cancel;
use crate::testing::{Fake, Place, Reply, engine};

const DEPLOYMENT: &str = "/run/hale/install/target/ostree/deploy/default/deploy/x.0";

fn plan(mode: &str) -> Plan {
    Plan::read(json!({"memo": {"mode": mode}}).to_string().as_bytes()).unwrap()
}

fn online() -> Place {
    let place = Place::new();
    place.put(&format!("{DEPLOYMENT}{PROGRAM}"), "");
    place.put("/proc/net/route", "Iface\tDestination\nens3\t00000000\t0100A8C0\t0003\n");
    place
}

/// What the screens hear, what the log says, and the commands that were run.
fn played(
    place: &Place,
    plan: &Plan,
    mut reply: impl FnMut() -> Reply + 'static,
) -> (Vec<Value>, String, Vec<String>) {
    let mut fake = Fake::default();
    fake.on("unshare", move |_| reply());
    let seen = fake.seen.clone();
    let (mut e, lines, log) = engine(place, &mut fake, Cancel::default());
    run(&mut e, plan, DEPLOYMENT);
    drop(e);
    let lines = lines.text().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let seen = seen.borrow().clone();
    (lines, log.text(), seen)
}

fn lines(lines: &[&str]) -> Reply {
    Reply::Lines(lines.iter().map(|l| (*l).into()).collect())
}

const HALF: &str =
    r#"{"event":"progress","step":"downloading","percent":50,"done":200,"total":400}"#;

#[test]
fn it_comes_for_somebody_who_chose_this_computer() {
    let (said, _, seen) = played(&online(), &plan("local"), || {
        lines(&[
            HALF,
            r#"{"event":"progress","step":"unpacking"}"#,
            r#"{"event":"done","version":"b9000"}"#,
        ])
    });
    let states: Vec<&str> = said.iter().map(|l| l["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["start", "progress", "done"]);
    assert!(said.iter().all(|l| l["step"] == "engine"));
    assert_eq!((&said[1]["bytes"], &said[1]["total"]), (&200.into(), &400.into()));
    assert_eq!(said[2]["text"]["en"], say::engine_done().en.as_str());
    let wanted = format!("{DEPLOYMENT} - -- {PROGRAM} engine --data /var/lib/memo");
    assert!(seen[0].ends_with(&wanted), "{seen:?}");
}

#[test]
fn nobody_else_waits_for_it() {
    for mode in ["free", "key", "subscription", "agents", "later"] {
        let (said, _, seen) = played(&online(), &plan(mode), || lines(&[]));
        assert!(said.is_empty() && seen.is_empty(), "{mode}");
    }
    // Without a network, or with a system that cannot do it.
    let offline = Place::new();
    offline.put(&format!("{DEPLOYMENT}{PROGRAM}"), "");
    let older = Place::new();
    older.put("/proc/net/route", "Iface\tDestination\nens3\t00000000\t0100A8C0\t0003\n");
    for place in [offline, older] {
        let (said, _, seen) = played(&place, &plan("local"), || lines(&[]));
        assert!(said.is_empty() && seen.is_empty());
    }
}

#[test]
fn whatever_goes_wrong_it_comes_later() {
    type Way = (fn() -> Reply, &'static str);
    let replies: [Way; 3] = [
        (|| lines(&[HALF, r#"{"event":"failed","code":"offline"}"#]), "offline"),
        (|| Reply::Fail("usage: setup login".into()), "usage"),
        (|| lines(&["not json"]), "later"),
    ];
    for (reply, why) in replies {
        let (said, log, _) = played(&online(), &plan("local"), reply);
        let last = said.last().unwrap();
        assert_eq!((&last["state"], &last["step"]), (&"done".into(), &"engine".into()));
        assert_eq!(last["text"]["en"], say::engine_later().en.as_str());
        assert!(log.contains(why), "{log}");
    }
}

#[test]
fn it_can_be_skipped() {
    let place = online();
    // An old wish does not count.
    skip(&place.files()).unwrap();
    let (said, ..) = played(&place, &plan("local"), || lines(&[r#"{"event":"done"}"#]));
    assert_eq!(said.last().unwrap()["text"]["en"], say::engine_done().en.as_str());

    let there = Place::same(&place);
    let (said, log, _) = played(&place, &plan("local"), move || {
        skip(&there.files()).unwrap();
        lines(&[HALF])
    });
    assert_eq!(said.last().unwrap()["text"]["en"], say::engine_later().en.as_str());
    assert!(log.contains("skipped"), "{log}");
    assert!(!place.files().exists(SKIP), "the wish is used up");
}
