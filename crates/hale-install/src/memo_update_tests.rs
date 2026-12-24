use serde_json::Value;

use super::*;
use crate::cancel::Cancel;
use crate::testing::{Fake, Place, Reply, engine};

const DEPLOYMENT: &str = "/run/hale/install/target/ostree/deploy/default/deploy/x.0";

/// A system that knows where a newer Memo would be.
fn with_program() -> Place {
    let place = Place::new();
    place.put(&format!("{DEPLOYMENT}{PROGRAM}"), "");
    place.put(&format!("{DEPLOYMENT}{KEY}"), "");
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
    let start = r#"{"state":"start","version":"1.0"}"#;
    // It ended before it was done, or could not go on.
    let (said, ..) = played(&with_program(), lines(&[start]));
    assert_eq!(said.last().unwrap()["state"], "done");
    assert_eq!(said.last().unwrap()["text"]["tr"], "Memo hazır");
    let kept = r#"{"state":"kept","version":"0.9.0","reason":"bad_archive"}"#;
    let (said, log, _) = played(&with_program(), lines(&[start, kept]));
    assert_eq!(said.last().unwrap()["text"]["tr"], "Memo hazır");
    assert!(log.contains("bad_archive"), "{log}");
}

#[test]
fn nobody_hears_of_a_memo_that_does_not_come() {
    // The images that are published know no address, and most of the time there is nothing newer.
    for reason in ["no_source", "no_key", "no_manifest", "offline", "newest"] {
        let line = format!(r#"{{"state":"kept","version":"0.9.0","reason":"{reason}"}}"#);
        let (said, log, _) = played(&with_program(), lines(&["not json", &line]));
        assert!(said.is_empty(), "{reason}: {said:?}");
        assert!(log.contains(reason), "{log}");
    }
    let (said, log, _) = played(&with_program(), Reply::Fail("cannot unpack".into()));
    assert!(said.is_empty(), "{said:?}");
    assert!(log.contains("cannot unpack"));
}

#[test]
fn a_long_look_is_told() {
    let place = with_program();
    let mut fake = Fake::default();
    fake.on("unshare", move |_| {
        std::thread::sleep(Duration::from_millis(1100));
        lines(&[r#"{"state":"kept","reason":"offline"}"#])
    });
    let (mut e, said, _) = engine(&place, &mut fake, Cancel::default());
    run(&mut e, DEPLOYMENT);
    drop(e);
    let said: Vec<Value> = said.text().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let states: Vec<&str> = said.iter().map(|l| l["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["start", "done"]);
}

#[test]
fn it_is_not_even_asked_without_a_network_or_by_a_system_that_never_gets_one() {
    let offline = Place::new();
    offline.put(&format!("{DEPLOYMENT}{PROGRAM}"), "");
    offline.put(&format!("{DEPLOYMENT}{KEY}"), "");
    let older = Place::new();
    let without_key = with_program();
    without_key.files().remove(&format!("{DEPLOYMENT}{KEY}")).unwrap();
    for place in [offline, older, without_key] {
        let (said, _, seen) = played(&place, lines(&[]));
        assert!(said.is_empty() && seen.is_empty(), "{said:?} {seen:?}");
    }
}

#[test]
fn a_version_is_only_shown_when_it_looks_like_one() {
    let version = |v: &str| News { version: v.into(), ..News::default() }.version().is_some();
    assert!(version("1.4.0-beta+3"));
    assert!(!version("") && !version("1.0 <b>") && !version(&"1".repeat(33)));
}
