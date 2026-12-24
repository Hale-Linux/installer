use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::testing::{Fake, Place, engine};

#[test]
fn hashes_look_like_those_of_the_system() {
    let hash = hash(&Secret::new("çok gizli parola")).unwrap();
    // `$y$`, cost, salt and hash, as crypt(5) describes it.
    let parts: Vec<&str> = hash.split('$').collect();
    assert_eq!(parts.len(), 5, "{hash}");
    assert_eq!((parts[0], parts[1], parts[2]), ("", "y", "j9T"));
    assert!(parts[3].len() >= 16 && parts[4].len() == 43, "{hash}");
    assert_ne!(hash, super::hash(&Secret::new("çok gizli parola")).unwrap(), "no fresh salt");
}

const WIFI: &str = "[connection]\nid=Ev\nuuid=1c2d\ntype=wifi\ninterface-name=wlp1s0\n\
    permissions=user:liveuser:;\ntimestamp=1797000000\n\n[wifi]\nmode=infrastructure\nssid=Ev\n\n\
    [wifi-security]\nkey-mgmt=wpa-psk\npsk=parola=1\n\n[ipv4]\nmethod=auto\n";

#[test]
fn a_network_profile_loses_what_belonged_to_the_live_system() {
    let kept = profile(WIFI).unwrap();
    for gone in ["interface-name", "permissions", "timestamp"] {
        assert!(!kept.contains(gone), "{kept}");
    }
    for stays in ["type=wifi\n", "ssid=Ev\n", "psk=parola=1\n", "[ipv4]\nmethod=auto\n"] {
        assert!(kept.contains(stays), "{kept}");
    }
}

#[test]
fn made_up_profiles_are_not_kept() {
    assert_eq!(profile("[connection]\ntype=loopback\n"), None);
    assert_eq!(profile("[connection]\ntype=ethernet\n\n[.nmmeta]\nnm-generated=true\n"), None);
    assert_eq!(profile("[connection]\ntype=ethernet\n\n[.nmmeta]\nvolatile=true\n"), None);
    assert_eq!(profile("[connection]\ntype=bridge\n"), None);
    assert_eq!(profile(""), None);
    let real = profile("[connection]\ntype=ethernet\n\n[.nmmeta]\nnm-generated=false\n").unwrap();
    assert!(!real.contains("nmmeta"));
}

#[test]
fn networks_go_to_the_new_system_for_root_alone() {
    let place = Place::new();
    place.put("/etc/NetworkManager/system-connections/Ev.nmconnection", WIFI);
    place.put("/run/NetworkManager/system-connections/Ev.nmconnection", "[connection]\ntype=gsm\n");
    place.put(
        "/run/NetworkManager/system-connections/lo.nmconnection",
        "[connection]\ntype=loopback\n",
    );
    place.put("/etc/NetworkManager/system-connections/README", "no");
    let mut fake = Fake::default();
    let cancel = fake.cancel.clone();
    let (mut e, _, log) = engine(&place, &mut fake, cancel);
    networks(&mut e, "/d").unwrap();
    let files = place.files();
    let dir = "/d/etc/NetworkManager/system-connections";
    assert_eq!(files.list(dir), ["Ev.nmconnection"]);
    let path = format!("{dir}/Ev.nmconnection");
    assert!(files.read(&path).unwrap().contains("type=wifi"), "the kept profile wins");
    assert_eq!(files.at(&path).metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!log.text().contains("parola"));
}

#[test]
fn the_deployment_must_be_one() {
    let place = Place::new();
    let files = place.files();
    let name = format!("{}.0", "0a".repeat(32));
    let mut fake = Fake::default();
    let cancel = fake.cancel.clone();
    let (mut e, ..) = engine(&place, &mut fake, cancel);
    assert!(deployment(&mut e).is_err());
    files.make_dir(&format!("{DEPLOYMENTS}/{name}"), 0o755).unwrap();
    // ostree keeps a file with its origin next to it.
    place.put(&format!("{DEPLOYMENTS}/{name}.origin"), "");
    assert_eq!(deployment(&mut e).unwrap(), format!("{DEPLOYMENTS}/{name}"));
    files.make_dir(&format!("{DEPLOYMENTS}/{}.1", "0b".repeat(32)), 0o755).unwrap();
    assert!(deployment(&mut e).is_err());
}

#[test]
fn a_system_nobody_could_log_in_to_is_refused() {
    let place = Place::new();
    let mut plan = Plan::default();
    plan.user.name = "memo".into();
    let mut fake = Fake::default();
    let cancel = fake.cancel.clone();
    let (mut e, _, log) = engine(&place, &mut fake, cancel);
    // Nobody there would read what is written now.
    assert!(
        matches!(accepts(&mut e, &plan, "/d"), Err(Stop::Failed(t)) if t == say::system_failed())
    );
    place.put(&format!("/d{READER}"), "");
    place.put("/d/usr/lib/passwd", "root:x:0:0::/root:/bin/bash\n");
    assert!(accepts(&mut e, &plan, "/d").is_ok());
    // By now the system has an account of its own with this name.
    place
        .put("/d/usr/lib/passwd", "root:x:0:0::/root:/bin/bash\nmemo:x:960:960::/:/sbin/nologin\n");
    let taken = say::user_taken("memo");
    assert!(matches!(accepts(&mut e, &plan, "/d"), Err(Stop::Failed(t)) if t == taken));
    assert_eq!(log.text().matches("FAILED").count(), 2);
}
