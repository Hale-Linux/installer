use super::*;
use crate::check::is_app;
use crate::testing::{Fake, Place, Reply, engine, fixture};

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn the_catalogue_is_complete() {
    let catalogue = Catalogue::built_in();
    assert_eq!(catalogue.version, 1);
    let date: Vec<&str> = catalogue.checked.split('-').collect();
    assert!(date.len() == 3 && date.iter().all(|p| p.parse::<u32>().is_ok()), "{date:?}");
    let groups: Vec<&str> = catalogue.groups.iter().map(|g| g.id.as_str()).collect();
    let expected = ["web", "office", "picture", "media", "chat", "games", "development", "tools"];
    assert_eq!(groups, expected);
    for group in &catalogue.groups {
        assert!(!group.name.tr.is_empty() && !group.name.en.is_empty());
        let count = catalogue.apps.iter().filter(|a| a.group == group.id).count();
        assert!((3..=6).contains(&count), "{count} applications in {}", group.id);
    }
    assert!((28..=36).contains(&catalogue.apps.len()));
    let mut seen = BTreeSet::new();
    let mut last_group = 0;
    for app in &catalogue.apps {
        let id = &app.id;
        assert!(is_app(id) && seen.insert(id), "{id}");
        let group = groups.iter().position(|g| *g == app.group);
        let group = group.unwrap_or_else(|| panic!("{id} is in no group"));
        assert!(group >= last_group, "{id} is not with its group");
        last_group = group;
        assert!(!app.name.is_empty() && app.name.len() <= 24, "{id}");
        for size in [app.download, app.installed] {
            assert!((1_000_000..20_000_000_000).contains(&size), "{id}: {size}");
        }
        assert!(app.needs[0].contains(".Platform//") || app.needs[0].contains(".Sdk//"), "{id}");
        for part in &app.needs {
            assert!(catalogue.shared.contains_key(part), "{id} needs {part}");
        }
        assert_eq!(app.selected, id == "org.mozilla.firefox", "{id}");
    }
    for (part, size) in &catalogue.shared {
        assert!(catalogue.apps.iter().any(|a| a.needs.contains(part)), "{part} is not needed");
        assert!(size.download > 1_000_000 && size.installed >= size.download, "{part}");
    }
}

/// The rules for words on the screens, see `brand/README.md`.
#[test]
fn the_catalogue_speaks_plainly() {
    for app in &Catalogue::built_in().apps {
        for line in [&app.line.tr, &app.line.en] {
            assert!((20..=100).contains(&line.chars().count()), "{line}");
            assert!(line.ends_with('.') && !line.contains(['!', '\'']), "{line}");
            assert!(!line.contains("  "), "{line}");
        }
        assert_ne!(app.line.tr, app.line.en);
        let small = app.line.tr.to_lowercase();
        for word in ["lütfen", "harika", "mükemmel", "en iyi", "size ", "sizin"] {
            assert!(!small.contains(word), "{}", app.line.tr);
        }
    }
}

#[test]
fn shared_parts_count_once() {
    let catalogue = Catalogue::built_in();
    let one = catalogue.download_size(&ids(&["org.libreoffice.LibreOffice"]));
    let other = catalogue.download_size(&ids(&["org.kde.krita"]));
    let both = catalogue.download_size(&ids(&["org.libreoffice.LibreOffice", "org.kde.krita"]));
    assert!(both < one + other - 500_000_000, "{one} {other} {both}");
    assert!(both > one);
    let unknown = catalogue.sizes(&ids(&["org.example.App"]));
    assert_eq!(unknown[0].download, USUAL_DOWNLOAD);
    assert_eq!(catalogue.download_size(&[]), 0);
}

#[test]
fn follows_what_flatpak_really_prints() {
    // Recorded from flatpak 1.18.6 while it installed a small application without a terminal.
    let text = fixture("flatpak-install.txt");
    let mut work = Operations::default();
    let mut last = 0.0;
    for line in text.split(['\n', '\r']) {
        work.read(line);
        let done = work.done();
        assert!(done >= last, "went back from {last} to {done} at {line}");
        last = done;
    }
    assert!(work.sizes.len() > 3, "{work:?}");
    assert_eq!(work.current, work.sizes.len());
    assert!(last > 0.99, "{last}");
}

#[test]
fn sizes_in_the_table() {
    for (line, size) in [
        (" 6.\t   \torg.gnome.Platform\t51\ti\tflathub\t< 435.0\u{a0}MB", Some(435e6)),
        (" 1.\t[✓]\torg.x.Y\tstable\ti\tflathub\t512\u{a0}bytes / 1.0\u{a0}kB", Some(512.0)),
        ("12.\t\torg.x.Y\tstable\ti\tflathub\t< 1.2\u{a0}GB (partial)", Some(1.2e9)),
        ("Installing 1/7…", None),
        ("", None),
        ("a.\tb", None),
    ] {
        assert_eq!(table_size(line), size, "{line}");
    }
}

/// Runs the installation of these applications; gives back what is missing and what was kept.
fn go(fake: &mut Fake, apps: &[&str]) -> (Vec<String>, Vec<Vec<String>>, String) {
    go_waiting(fake, apps, PATIENCE)
}

fn go_waiting(
    fake: &mut Fake,
    apps: &[&str],
    patience: u32,
) -> (Vec<String>, Vec<Vec<String>>, String) {
    let place = Place::new();
    place.files().make_dir(WORK, 0o755).unwrap();
    let cancel = fake.cancel.clone();
    let (mut e, _, log) = engine(&place, fake, cancel);
    let mut kept = Vec::new();
    let missing = install(&mut e, "/d", &ids(apps), "tr", patience, |_, missing| {
        kept.push(missing.to_vec());
        Ok(())
    });
    (missing.unwrap(), kept, log.text())
}

#[test]
fn each_finished_application_is_written_down() {
    let mut fake = Fake::default();
    let (missing, kept, _) = go(&mut fake, &["org.a.A", "org.b.B"]);
    assert_eq!(missing, [""; 0]);
    assert_eq!(kept, [ids(&["org.b.B"]), Vec::new()]);
}

#[test]
fn a_lost_connection_is_tried_once_more() {
    let mut fake = Fake::default();
    let mut tries = 0;
    fake.on("flatpak install", move |_| {
        tries += 1;
        if tries == 1 {
            Reply::Fail("error: Could not resolve host".into())
        } else {
            Reply::Text(String::new())
        }
    });
    let mut asked = 0;
    fake.on("curl", move |_| {
        asked += 1;
        if asked < 3 { Reply::Fail(String::new()) } else { Reply::Text(String::new()) }
    });
    let (missing, ..) = go(&mut fake, &["org.a.A"]);
    assert_eq!(missing, [""; 0]);
    let seen = fake.seen.borrow();
    assert_eq!(seen.iter().filter(|c| c.starts_with("flatpak install")).count(), 2);
    assert!(seen.contains(&"sleep 5".to_owned()));
}

#[test]
fn nobody_waits_for_every_application_again() {
    let offline = || {
        let mut fake = Fake::default();
        fake.on("flatpak install", |_| Reply::Fail("error: Could not resolve host".into()));
        fake.on("curl", |_| Reply::Fail(String::new()));
        fake
    };
    let apps = ["org.a.A", "org.b.B", "org.c.C", "org.d.D"];
    for patience in [PATIENCE, 0] {
        let mut fake = offline();
        let (missing, kept, _) = go_waiting(&mut fake, &apps, patience);
        assert_eq!(missing, ids(&apps));
        assert!(kept.is_empty(), "{kept:?}");
        let seen = fake.seen.borrow();
        let count = |start: &str| seen.iter().filter(|c| c.starts_with(start)).count();
        assert_eq!(count("flatpak install"), 1);
        assert_eq!(count("sleep"), patience as usize);
    }
}

#[test]
fn an_application_that_fails_alone_does_not_stop_the_others() {
    let mut fake = Fake::default();
    fake.on("flatpak install --system --assumeyes flathub org.a.A", |_| {
        Reply::Fail("error: Nothing matches org.a.A".into())
    });
    fake.on("curl", |_| Reply::Text(String::new()));
    let (missing, ..) = go_waiting(&mut fake, &["org.a.A", "org.b.B"], 0);
    assert_eq!(missing, ids(&["org.a.A"]));
}

#[test]
fn stopping_leaves_the_rest_for_later() {
    let mut fake = Fake::default();
    let cancel = fake.cancel.clone();
    fake.on("flatpak install --system --assumeyes flathub org.b.B", move |_| {
        cancel.set();
        Reply::Text(String::new())
    });
    let (missing, ..) = go(&mut fake, &["org.a.A", "org.b.B", "org.c.C"]);
    assert_eq!(missing, ids(&["org.b.B", "org.c.C"]));
}

#[test]
fn without_flathub_all_are_left_for_later() {
    let mut fake = Fake::default();
    fake.on("flatpak remote-add", |_| Reply::Fail("error: GPG".into()));
    let (missing, _, log) = go(&mut fake, &["org.a.A"]);
    assert_eq!(missing, ids(&["org.a.A"]));
    assert!(!log.contains("PANIC"));
    assert_eq!(fake.seen.borrow().len(), 1);
}

#[test]
fn flathub_comes_with_its_key() {
    assert!(REMOTE.contains("Url=https://dl.flathub.org/repo/"));
    assert!(
        REMOTE.contains("GPGKey=mQINBFlD2sABEADsiUZUOYBg1UdDaWkEdJYkTSZD68214m8Q1fbrP5AptaUfCl8K")
    );
}

/// The key ends on 14 June 2027. By then the newest system has the next one, an old medium does not.
#[test]
fn the_new_system_knows_flathub_better_than_an_old_medium() {
    const OWN: &str = "/d/etc/flatpak/remotes.d/flathub.flatpakrepo";
    const ADD: &str = "flatpak remote-add --system --if-not-exists flathub ";
    let medium = format!("{WORK}/flathub.flatpakrepo");
    for (there, good, used) in [
        (true, true, vec![OWN]),
        // Whatever is wrong with it: the one of the medium is still there.
        (true, false, vec![OWN, &medium]),
        (false, true, vec![&medium]),
    ] {
        let place = Place::new();
        place.files().make_dir(WORK, 0o755).unwrap();
        if there {
            place.put(OWN, "[Flatpak Repo]\n");
        }
        let mut fake = Fake::default();
        if !good {
            fake.on(&format!("{ADD}{OWN}"), |_| Reply::Fail("error: GPG".into()));
        }
        let (cancel, seen) = (fake.cancel.clone(), fake.seen.clone());
        let (mut e, ..) = engine(&place, &mut fake, cancel);
        assert!(prepare(&mut e, "/d", "tr"));
        let seen = seen.borrow();
        assert_eq!(seen.iter().filter_map(|c| c.strip_prefix(ADD)).collect::<Vec<_>>(), used);
    }
}
