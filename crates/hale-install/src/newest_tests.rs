use super::*;
use crate::cancel::Cancel;
use crate::testing::{Fake, MANIFEST, Place, Reply, engine};

const OTHER: &str = r#"{"schemaVersion":2,"config":{"digest":"sha256:0a","size":1},"layers":[{"digest":"sha256:0b","size":700}]}"#;

fn medium() -> Image {
    Image {
        source: "docker://127.0.0.1:5000/hale-linux/hale:45".into(),
        target: "ghcr.io/hale-linux/hale:45".into(),
        insecure: true,
        spare: None,
    }
}

/// The medium has a system of the morning of the 24th; the registry has the one given.
fn asked(manifest: &'static str, created: &'static str, rule: Reply) -> (Newest, Vec<String>) {
    let mut fake = Fake::default();
    let mut rule = Some(rule);
    fake.on("skopeo inspect --raw --tls-verify=false", |_| Reply::Text(OTHER.into()));
    fake.on("skopeo inspect --raw docker://ghcr.io", move |_| Reply::Text(manifest.into()));
    fake.on("skopeo inspect --config --tls-verify=false", |_| {
        Reply::Text(r#"{"created":"2026-12-24T03:28:25Z"}"#.into())
    });
    fake.on("skopeo inspect --config docker://ghcr.io", move |_| {
        Reply::Text(format!(r#"{{"created":"{created}"}}"#))
    });
    fake.on("ostree container info", move |_| rule.take().unwrap());
    let seen = fake.seen.clone();
    let place = with_key();
    let (mut e, ..) = engine(&place, &mut fake, Cancel::default());
    let answer = look(&mut e, &medium());
    drop(e);
    let seen = seen.borrow().clone();
    (answer, seen)
}

fn with_key() -> Place {
    let place = Place::new();
    place.put(KEY, "key");
    place
}

fn yes() -> Reply {
    Reply::Text(String::new())
}

#[test]
fn a_newer_system_is_taken_and_the_medium_stays_its_spare() {
    let (answer, seen) = asked(MANIFEST, "2026-12-24T03:28:26.5Z", yes());
    assert_eq!((answer.state, answer.bytes), (State::Newer, 2_400_000_000));
    let digest = image::digest_of(MANIFEST);
    // Exactly the version that was looked at, with an encrypted connection.
    assert_eq!(answer.image.source, format!("docker://ghcr.io/hale-linux/hale@{digest}"));
    assert_eq!((answer.image.target.as_str(), answer.image.insecure), (&*medium().target, false));
    assert_eq!(answer.image.spare(), Some(medium()));
    assert!(
        seen.iter().any(|c| c.contains("container info ostree-unverified-image:docker://ghcr"))
    );
    assert!(seen.iter().all(|c| !c.contains("--retry-times")), "nobody waits: {seen:?}");
}

#[test]
fn the_medium_is_taken_when_it_is_as_new_or_newer() {
    let as_asked = |answer: Newest, state| {
        assert_eq!(answer, Newest { state, image: medium(), bytes: 0 });
    };
    as_asked(asked(OTHER, "2027-01-01T00:00:00Z", yes()).0, State::Same);
    as_asked(asked(MANIFEST, "2026-12-24T03:28:25.9Z", yes()).0, State::Same);
    as_asked(asked(MANIFEST, "2026-12-01T00:00:00Z", yes()).0, State::Same);
    // A time in another form cannot be compared.
    as_asked(asked(MANIFEST, "2027-01-01T00:00:00+03:00", yes()).0, State::Unknown);
}

#[test]
fn without_a_clear_yes_to_the_signature_it_is_not_taken() {
    for why in ["A signature was required, but no signature exists", "error: unknown command"] {
        let (answer, _) = asked(MANIFEST, "2027-01-01T00:00:00Z", Reply::Fail(why.into()));
        assert_eq!((answer.state, answer.image), (State::Unknown, medium()), "{why}");
    }
}

#[test]
fn an_unreachable_or_closed_registry_is_no_error() {
    for why in ["dial tcp: lookup ghcr.io: no such host", "unauthorized", "manifest unknown"] {
        let mut fake = Fake::default();
        fake.on("skopeo", move |_| Reply::Fail(why.into()));
        let place = with_key();
        let (mut e, ..) = engine(&place, &mut fake, Cancel::default());
        assert_eq!(look(&mut e, &medium()).state, State::Unknown);
    }
}

#[test]
fn only_the_large_medium_asks() {
    let mut fake = Fake::default();
    let seen = fake.seen.clone();
    let place = with_key();
    let (mut e, ..) = engine(&place, &mut fake, Cancel::default());
    let small = Image { source: "docker://ghcr.io/hale-linux/hale:45".into(), ..medium() };
    assert_eq!(look(&mut e, &small).state, State::Unknown);
    drop(e);
    assert!(seen.borrow().is_empty());
}

#[test]
fn without_a_key_on_the_medium_nobody_is_asked() {
    let mut fake = Fake::default();
    let seen = fake.seen.clone();
    let place = Place::new();
    let (mut e, ..) = engine(&place, &mut fake, Cancel::default());
    assert_eq!(
        look(&mut e, &medium()),
        Newest { state: State::Unknown, image: medium(), bytes: 0 }
    );
    drop(e);
    assert!(seen.borrow().is_empty());
}

/// Whoever sits at the summary does not wait for a slow line: the time is over, and the medium counts.
#[test]
fn a_slow_line_is_not_waited_for() {
    for slow in ["skopeo inspect --raw docker://ghcr.io", "ostree container info"] {
        let mut fake = Fake::default();
        fake.on("skopeo inspect --raw", |_| Reply::Text(MANIFEST.into()));
        // It is still talking when the time is over.
        fake.on(slow, |_| Reply::Lines(vec!["still at it".into()]));
        let seen = fake.seen.clone();
        let place = with_key();
        let (mut e, ..) = engine(&place, &mut fake, Cancel::default());
        let answer = look_until(&mut e, &medium(), Instant::now());
        drop(e);
        assert_eq!(answer, Newest { state: State::Unknown, image: medium(), bytes: 0 }, "{slow}");
        // It was the last question.
        assert!(seen.borrow().last().unwrap().starts_with(slow), "{seen:?}");
    }
}
