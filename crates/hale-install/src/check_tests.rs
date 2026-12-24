use serde_json::{Value, json};

use super::*;
use crate::layout::{GIB, Region};
use crate::probe::{Disk, Firmware, Network};
use crate::testing::Place;

fn plan(change: impl FnOnce(&mut Value)) -> Plan {
    let mut plan = json!({
        "version": 1, "language": "tr", "locale": "tr_TR.UTF-8", "timezone": "Europe/Istanbul",
        "keyboard": {"layout": "tr", "variant": "f"},
        "disk": {"mode": "erase", "path": "/dev/vda", "mark": "m1", "start": 0, "size": 0, "encrypt": false, "passphrase": ""},
        "user": {"name": "deniz", "full_name": "Deniz Kaya", "password": "123456", "autologin": false},
        "hostname": "hale", "apps": ["org.mozilla.firefox"],
        "memo": {"mode": "free", "provider": "", "api_key": "", "model": ""},
        "image": {"source": "docker://ghcr.io/hale-linux/hale:45", "target": "ghcr.io/hale-linux/hale:45", "insecure": false}
    });
    change(&mut plan);
    Plan::read(plan.to_string().as_bytes()).unwrap()
}

fn live() -> Place {
    let place = Place::new();
    place.put(
        "/usr/share/xkeyboard-config-2/rules/evdev.lst",
        "! model\n  pc105 Generic\n\n! layout\n  tr              Turkish\n  us              English (US)\n\n\
         ! variant\n  f               tr: Turkish (F)\n  dvorak          us: English (Dvorak)\n\n! option\n  grp:x tr: No\n",
    );
    place.put("/usr/share/zoneinfo/Europe/Istanbul", "TZif");
    place.put(
        "/etc/passwd",
        "root:x:0:0::/root:/bin/sh\nliveuser:x:1000:1000::/home/liveuser:/bin/sh\n",
    );
    place
}

/// The fields that are wrong after a change.
fn wrong(change: impl FnOnce(&mut Value)) -> Vec<String> {
    let problems = choices(&plan(change), &live().files());
    for problem in &problems {
        assert!(!problem.text.tr.is_empty() && !problem.text.en.is_empty());
    }
    problems.into_iter().map(|p| p.field).collect()
}

#[test]
fn a_good_plan_has_no_problems() {
    assert_eq!(wrong(|_| {}), [""; 0]);
    assert_eq!(wrong(|p| p["disk"]["encrypt"] = false.into()), [""; 0]);
}

#[test]
fn user_names() {
    for good in ["a", "deniz", "deniz-k", "deniz_k", "d2", "hale", &"a".repeat(31)] {
        assert_eq!(wrong(|p| p["user"]["name"] = good.into()), [""; 0], "{good}");
    }
    for bad in [
        "",
        "Deniz",
        "işık",
        "çağla",
        "2deniz",
        "-a",
        "_a",
        "a b",
        "a.b",
        "a$",
        "a:b",
        "a/b",
        "a\n",
        "root",
        "wheel",
        "liveuser",
        "systemd-home",
        &"a".repeat(32),
    ] {
        assert_eq!(wrong(|p| p["user"]["name"] = bad.into()), ["user.name"], "{bad:?}");
    }
}

#[test]
fn full_names_may_have_all_letters() {
    for good in
        ["", "İĞÜŞÖÇ ığüşöç", "Işık Çağla Öztürk-Şahin", "O'Neill", "山田 太郎", &"ğ".repeat(100)]
    {
        assert_eq!(wrong(|p| p["user"]["full_name"] = good.into()), [""; 0], "{good}");
    }
    for bad in ["a:b", "a\nb", "a\u{0}b", &"ğ".repeat(101)] {
        assert_eq!(wrong(|p| p["user"]["full_name"] = bad.into()), ["user.full_name"], "{bad:?}");
    }
}

#[test]
fn passwords() {
    for good in ["123456", "çok gizli parola", " spaces ", "ğğğğğğ", &"a".repeat(256)] {
        assert_eq!(wrong(|p| p["user"]["password"] = good.into()), [""; 0], "{good}");
    }
    for bad in ["", "12345", "ğğğğğ", "1234567\n", "1234\u{0}567", &"a".repeat(257)] {
        assert_eq!(wrong(|p| p["user"]["password"] = bad.into()), ["user.password"], "{bad:?}");
    }
}

#[test]
fn host_names() {
    for good in ["hale", "deniz-laptop", "a", "x1", &"a".repeat(63)] {
        assert_eq!(wrong(|p| p["hostname"] = good.into()), [""; 0], "{good}");
    }
    for bad in ["", "Hale", "-a", "a-", "a.b", "a b", "ışık", "localhost", "a_b", &"a".repeat(64)]
    {
        assert_eq!(wrong(|p| p["hostname"] = bad.into()), ["hostname"], "{bad:?}");
    }
}

#[test]
fn disk_passwords_are_only_checked_when_there_is_one() {
    let with = |passphrase: &str| {
        wrong(|p| {
            p["disk"]["encrypt"] = true.into();
            p["disk"]["passphrase"] = passphrase.into();
        })
    };
    assert_eq!(with("en az 8 harf"), [""; 0]);
    assert_eq!(with(&"a".repeat(128)), [""; 0]);
    for bad in ["", "1234567", "şifreli disk", "12345678\n", &"a".repeat(129)] {
        assert_eq!(with(bad), ["disk.passphrase"], "{bad:?}");
    }
    assert_eq!(wrong(|p| p["disk"]["passphrase"] = "ş".into()), [""; 0]);
}

#[test]
fn language_time_and_keyboard() {
    for (change, field) in [
        (
            Box::new(|p: &mut Value| p["language"] = "de".into()) as Box<dyn FnOnce(&mut Value)>,
            "language",
        ),
        (Box::new(|p| p["locale"] = "tr_TR".into()), "locale"),
        (Box::new(|p| p["locale"] = "../x_TR.UTF-8".into()), "locale"),
        (Box::new(|p| p["timezone"] = "Europe/Nowhere".into()), "timezone"),
        (Box::new(|p| p["timezone"] = "../../etc/passwd".into()), "timezone"),
        (Box::new(|p| p["timezone"] = "".into()), "timezone"),
        (Box::new(|p| p["keyboard"]["layout"] = "xx".into()), "keyboard.layout"),
        (Box::new(|p| p["keyboard"]["layout"] = "tr;rm".into()), "keyboard.layout"),
        (Box::new(|p| p["keyboard"]["layout"] = "".into()), "keyboard.layout"),
        (Box::new(|p| p["keyboard"]["variant"] = "dvorak".into()), "keyboard.variant"),
        (Box::new(|p| p["version"] = 2.into()), "version"),
        (Box::new(|p| p["disk"]["mode"] = "resize".into()), "disk.mode"),
    ] {
        assert_eq!(wrong(change), [field]);
    }
    // A live system without lists cannot say no.
    assert_eq!(choices(&plan(|_| {}), &Place::new().files()), []);
}

#[test]
fn applications_memo_and_image() {
    assert_eq!(wrong(|p| p["apps"] = json!([])), [""; 0]);
    for bad in ["firefox", "--system", "org.a b.c", "org.a.b/x86_64", "a..b", "org.1a.b"] {
        assert_eq!(wrong(|p| p["apps"] = json!([bad])), ["apps"], "{bad}");
    }
    assert_eq!(wrong(|p| p["apps"] = json!(["org.a.b", "org.a.b"])), ["apps"]);
    let key = |provider: &str, key: &str| {
        wrong(|p| {
            p["memo"] =
                json!({"mode": "key", "provider": provider, "api_key": key, "model": "gpt/x:1"})
        })
    };
    assert_eq!(key("openai", "sk-1"), [""; 0]);
    assert_eq!(key("", "sk-1"), ["memo.provider"]);
    assert_eq!(key("openai", ""), ["memo.api_key"]);
    assert_eq!(key("openai", "a b"), ["memo.api_key"]);
    assert_eq!(wrong(|p| p["memo"]["mode"] = "x".into()), ["memo.mode"]);
    assert_eq!(wrong(|p| p["memo"]["model"] = "a b".into()), ["memo.model"]);
    let service = |id: &str| {
        let id = id.to_owned();
        wrong(move |p| p["memo"] = json!({"mode": "subscription", "service": id}))
    };
    assert_eq!(service("codex"), [""; 0]);
    assert_eq!(service(""), ["memo.service"]);
    assert_eq!(service("nobody"), ["memo.service"]);
    let state = |mode: &str, service: &str, state: Value| {
        let memo = json!({"mode": mode, "service": service, "state": state});
        wrong(move |p| p["memo"] = memo)
    };
    assert_eq!(state("subscription", "codex", json!({"files": []})), [""; 0]);
    assert_eq!(state("subscription", "codex", json!(null)), [""; 0]);
    assert_eq!(state("subscription", "codex", json!("text")), ["memo.state"]);
    // Nobody can sign in to this one here, and nobody needs to with another choice.
    assert_eq!(state("subscription", "claude", json!({})), ["memo.state"]);
    assert_eq!(state("free", "", json!({})), ["memo.state"]);
    let alone = |ids: Value| wrong(move |p| p["memo"] = json!({"mode": "agents", "agents": ids}));
    assert_eq!(alone(json!(["opencode"])), [""; 0]);
    assert_eq!(alone(json!([])), ["memo.agents"]);
    let agents = |ids: Value| wrong(move |p| p["memo"]["agents"] = ids);
    assert_eq!(agents(json!([])), [""; 0]);
    assert_eq!(agents(json!(["claude-code", "opencode"])), [""; 0]);
    assert_eq!(agents(json!(["claude-code", "--all"])), ["memo.agents"]);
    assert_eq!(agents(json!(["opencode", "opencode"])), ["memo.agents"]);
    let spare = |source: &str| {
        let source = source.to_owned();
        wrong(move |p| p["image"]["spare"] = json!({"source": source, "insecure": true}))
    };
    assert_eq!(spare("docker://127.0.0.1:5000/hale-linux/hale:45"), [""; 0]);
    assert_eq!(spare("docker://registry.example.net/hale:45"), ["image.spare"]);
    assert_eq!(wrong(|p| p["image"]["source"] = "oci:/x".into()), ["image.source"]);
    assert_eq!(wrong(|p| p["image"]["target"] = "x y".into()), ["image.target"]);
    // Without encryption only from the medium itself or from a computer in the same house.
    for (host, problems) in [
        ("127.0.0.1:5000", &[][..]),
        ("192.168.1.10:5000", &[]),
        ("registry.example.net", &["image.source"]),
        ("203.0.113.5:5000", &["image.source"]),
    ] {
        let found = wrong(|p| {
            p["image"]["insecure"] = true.into();
            p["image"]["source"] = format!("docker://{host}/hale-linux/hale:45").into();
        });
        assert_eq!(found, problems, "{host}");
    }
}

#[test]
fn all_problems_are_told_at_once() {
    let found = wrong(|p| {
        p["user"]["name"] = "".into();
        p["hostname"] = "".into();
        p["user"]["password"] = "1".into();
    });
    assert_eq!(found, ["user.name", "user.password", "hostname"]);
}

fn machine(firmware: Firmware, table: &str, size: u64, free: Vec<Region>) -> Machine {
    Machine {
        firmware,
        secure_boot: false,
        memory_mb: 4000,
        cpu: String::new(),
        gpus: Vec::new(),
        battery: false,
        network: Network::default(),
        disks: vec![Disk {
            path: "/dev/vda".into(),
            mark: "m1".into(),
            device: "/dev/vda".into(),
            size,
            usable: true,
            free,
            table: table.into(),
            sector: 512,
            shown: true,
            ..Disk::default()
        }],
    }
}

fn wrong_disk(machine: &Machine, change: impl FnOnce(&mut Value)) -> Vec<Problem> {
    disk(&plan(change), machine)
}

#[test]
fn the_whole_disk() {
    let machine = machine(Firmware::Uefi, "", 64 * GIB, Vec::new());
    assert_eq!(wrong_disk(&machine, |_| {}), []);
    let one = |field: &str, text: Text| [Problem::new(field, text)];
    assert_eq!(
        wrong_disk(&machine, |p| p["disk"]["path"] = "".into()),
        one("disk.path", say::disk_none())
    );
    assert_eq!(
        wrong_disk(&machine, |p| p["disk"]["path"] = "/dev/vdb".into()),
        one("disk.path", say::disk_gone())
    );
    let mut live = machine.clone();
    live.disks[0].why_not = Some(say::disk_is_live());
    assert_eq!(wrong_disk(&live, |_| {}), one("disk.path", say::disk_is_live()));
}

#[test]
fn a_disk_that_the_person_did_not_see() {
    let changed = [Problem::new("disk.path", say::disk_changed())];
    let mut new = machine(Firmware::Uefi, "", 64 * GIB, Vec::new());
    new.disks[0].shown = false;
    assert_eq!(wrong_disk(&new, |_| {}), changed);
    // Another disk got the name of the chosen one.
    let mut other = machine(Firmware::Uefi, "", 64 * GIB, Vec::new());
    other.disks[0].path = "/dev/disk/by-diskseq/9".into();
    assert_eq!(wrong_disk(&other, |_| {}), changed);
    let numbered = |p: &mut Value| p["disk"]["path"] = "/dev/disk/by-diskseq/9".into();
    assert_eq!(wrong_disk(&other, numbered), []);
}

/// The path alone is no proof: it can be a guess, or come from another computer.
#[test]
fn a_plan_has_to_know_the_mark_of_its_disk() {
    let changed = [Problem::new("disk.mark", say::disk_changed())];
    let machine = machine(Firmware::Uefi, "", 64 * GIB, Vec::new());
    for wrong in [Value::from("m2"), "".into(), "m1 ".into()] {
        assert_eq!(wrong_disk(&machine, |p| p["disk"]["mark"] = wrong), changed);
    }
    let missing = wrong_disk(&machine, |p| {
        p["disk"].as_object_mut().unwrap().remove("mark");
    });
    assert_eq!(missing, changed);
    // A disk without a mark is not one that everything fits.
    let mut bare = machine.clone();
    bare.disks[0].mark.clear();
    assert_eq!(wrong_disk(&bare, |p| p["disk"]["mark"] = "".into()), changed);
}

#[test]
fn next_to_another_system() {
    let gap = Region { start: 100 * GIB, size: 60 * GIB };
    let with = |start: u64, size: u64| {
        move |p: &mut Value| {
            p["disk"]["mode"] = "alongside".into();
            p["disk"]["start"] = start.into();
            p["disk"]["size"] = size.into();
        }
    };
    let uefi = machine(Firmware::Uefi, "gpt", 512 * GIB, vec![gap]);
    assert_eq!(wrong_disk(&uefi, with(100 * GIB, 0)), []);
    assert_eq!(wrong_disk(&uefi, with(100 * GIB, 40 * GIB)), []);
    let problem = |machine: &Machine, start, size| {
        let mut found = wrong_disk(machine, with(start, size));
        assert_eq!(found.len(), 1);
        found.remove(0)
    };
    assert_eq!(problem(&uefi, 0, 0).text, say::space_gone());
    assert_eq!(problem(&uefi, 100 * GIB, 61 * GIB).text, say::space_gone());
    assert_eq!(problem(&uefi, 100 * GIB, 20 * GIB).text, say::space_too_small(20 * GIB, MIN_SPACE));
    let bios = machine(Firmware::Bios, "gpt", 512 * GIB, vec![gap]);
    assert_eq!(problem(&bios, 100 * GIB, 0).text, say::space_bios());
    let mbr = machine(Firmware::Uefi, "dos", 512 * GIB, vec![gap]);
    assert_eq!(problem(&mbr, 100 * GIB, 0).text, say::space_mbr());
}

#[test]
fn applications_must_fit() {
    let machine = machine(Firmware::Uefi, "", 32 * GIB, Vec::new());
    assert_eq!(wrong_disk(&machine, |_| {}), []);
    let all: Vec<&str> = Catalogue::built_in().apps.iter().map(|a| a.id.as_str()).collect();
    let found = wrong_disk(&machine, |p| p["apps"] = json!(all));
    assert_eq!(found, [Problem::new("apps", say::apps_too_big())]);
}

#[test]
fn a_picture_and_a_look() {
    for good in ["", "tutulma", "kuzey-isigi", "a_1"] {
        assert_eq!(wrong(|p| p["user"]["picture"] = good.into()), [""; 0], "{good}");
    }
    for bad in ["../../etc/shadow", "a/b", "a.png", "ışık", "A", &"a".repeat(65)] {
        assert_eq!(wrong(|p| p["user"]["picture"] = bad.into()), ["user.picture"], "{bad}");
    }
    for good in ["", "auto", "night", "day"] {
        assert_eq!(wrong(|p| p["look"] = good.into()), [""; 0], "{good}");
    }
    for bad in ["dark", "Night", " "] {
        assert_eq!(wrong(|p| p["look"] = bad.into()), ["look"], "{bad}");
    }
}
