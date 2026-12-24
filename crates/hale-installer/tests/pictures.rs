//! Every page as a picture, in both languages and both looks.
//!
//! `HALE_UI_OUT=folder cargo test -p hale-installer --test pictures` writes all of them for looking
//! at, `HALE_UI_ACCEPT=1` keeps them as the new truth.

mod common;

use std::path::{Path, PathBuf};

use common::*;
use hale_installer::app::Msg;
use hale_installer::machine::Disk;
use hale_installer::pages::Page;
use hale_installer::world::{Around, Door, Line, Refusal, SignInNews};
use hale_ui::{Code, Event, Lang, Mood, t};

type State = (&'static str, fn() -> Play, fn(&mut Scene));

fn connected() -> Play {
    Play::new(laptop(vec![empty_disk()]))
}

fn offline() -> Play {
    connected().offline()
}

fn with_windows() -> Play {
    Play::new(laptop(vec![windows_disk(), stick()]))
}

fn sign_in(s: &mut Scene) -> &mut Scene {
    s.to(Page::Memo).times(Code::Down, 2).enter().enter()
}

fn newer() -> Play {
    with_windows().with_newer()
}

fn full_of_disks() -> Play {
    let mut machine = laptop(vec![empty_disk(), archive(), windows_disk(), stick()]);
    machine.disks[2].free.clear();
    machine.disks[2].path = "/dev/nvme1n1".into();
    Play::new(machine)
}

/// Two of the same kind, and one that is half of something.
fn like_disks() -> Play {
    let member = Disk {
        path: "/dev/sdc".into(),
        model: "Seagate Barracuda ST4000DM004".into(),
        parts: vec![part("/dev/sdc", 4_000_787_030_016, "linux_raid_member", "nas:0", "")],
        ..archive()
    };
    Play::new(laptop(vec![empty_disk(), second_disk(), member]))
}

/// Two nobody can tell apart: the engine lets nobody choose one.
fn twins() -> Play {
    let why = hale_install::messages::disk_twin();
    let twin = |path: &str| Disk {
        path: path.into(),
        model: "USB3.0 SSD".into(),
        size: 480_103_981_056,
        removable: true,
        why_not: Some(t(why.tr.clone(), why.en.clone())),
        ..Disk::default()
    };
    Play::new(laptop(vec![empty_disk(), twin("/dev/sda"), twin("/dev/sdb")]))
}

fn downloading() -> Line {
    Line {
        step: "system".into(),
        state: "progress".into(),
        overall: 0.42,
        bytes: 1_260_000_000,
        total: 2_980_000_000,
        rate: 24_300_000,
        eta: 170,
        text: t(
            "Sistem indiriliyor ve diske yazılıyor",
            "Downloading the system and writing it to the disk",
        ),
    }
}

const STATES: &[State] = &[
    ("01-place", connected, |_| {}),
    ("02-place-german", connected, |s| {
        s.times(Code::Down, 2);
    }),
    ("03-keyboards", connected, |s| {
        s.click("keyboard").write("ing");
    }),
    ("04-zones", connected, |s| {
        s.click("zone").write("alma");
    }),
    ("04-appearance", connected, |s| {
        s.enter();
    }),
    ("04-appearance-auto", connected, |s| {
        s.enter().times(Code::Right, 2);
    }),
    ("05-network", offline, |s| {
        s.to(Page::Network);
    }),
    ("06-network-wrong", offline, |s| {
        *s.world.join.lock().unwrap() = Err(Refusal::WrongPassword);
        s.to(Page::Network).enter().write("yanlış parola").enter();
    }),
    ("07-network-hidden", offline, |s| {
        s.to(Page::Network).press(Code::End).press(Code::Tab).write("Gizli ağ");
    }),
    (
        "08-network-none",
        || Play::new(laptop(vec![empty_disk()])).with_image().offline(),
        |s| {
            *s.world.around.lock().unwrap() = Around::default();
            s.to(Page::Network);
        },
    ),
    ("09-disk-empty", connected, |s| {
        s.up_to_the_summary().click("change-disk");
    }),
    ("10-disk-windows", with_windows, |s| {
        s.to(Page::Disk);
    }),
    ("11-disk-erase", with_windows, |s| {
        s.to(Page::Disk).press(Code::Tab).press(Code::Down);
    }),
    ("12-disks", full_of_disks, |s| {
        s.to(Page::Disk).press(Code::Down);
    }),
    (
        "13-disk-none",
        || Play::new(laptop(Vec::new())),
        |s| {
            s.to(Page::Disk);
        },
    ),
    ("14-lock", connected, |s| {
        s.to(Page::Lock);
    }),
    ("15-lock-on", connected, |s| {
        s.to(Page::Lock)
            .press(Code::Down)
            .press(Code::Tab)
            .write("elma-armut-ayva")
            .enter()
            .write("elma")
            .enter();
    }),
    ("16-person", connected, |s| {
        s.to(Page::Person);
    }),
    ("17-person-filled", connected, |s| {
        s.to(Page::Person).write("Işıl Güneş").enter().write("mavi kapı");
        s.stage.event(Event::Layout("TR".into()));
    }),
    ("18-person-wrong", connected, |s| {
        s.to(Page::Person).write("Kök").press(Code::Tab);
        s.times(Code::Backspace, 3)
            .write("root")
            .enter()
            .press(Code::Tab)
            .press(Code::Tab)
            .write("abc")
            .enter();
    }),
    ("18-person-caps", connected, |s| {
        s.stage.event(Event::Caps(true));
        s.to(Page::Portrait).press(Code::Escape);
        s.click("password").write("x").enter();
    }),
    ("18-person-more", connected, |s| {
        s.to(Page::Person).write("Işıl Güneş").click("more");
    }),
    ("18-portrait", connected, |s| {
        s.to(Page::Portrait).times(Code::Right, 6);
    }),
    ("19-apps", connected, |s| {
        s.to(Page::Apps);
    }),
    ("20-apps-more", connected, |s| {
        s.to(Page::Apps).times(Code::Down, 2).press(Code::Right).press(Code::Space);
        s.press(Code::Down).press(Code::Down).press(Code::Space);
    }),
    ("21-memo", connected, |s| {
        s.to(Page::Memo);
    }),
    ("22-memo-local", connected, |s| {
        s.to(Page::Memo).times(Code::Down, 3);
    }),
    ("22-memo-subscription", connected, |s| {
        s.to(Page::Memo).times(Code::Down, 2);
    }),
    (
        "22-memo-subscription-later",
        || offline().with_image(),
        |s| {
            s.to(Page::Network).click("without").to(Page::Memo).times(Code::Down, 2);
        },
    ),
    ("23-memo-key", connected, |s| {
        s.to(Page::Memo).press(Code::Down).enter().enter();
    }),
    ("24-memo-model", connected, |s| {
        s.to(Page::Memo).times(Code::Down, 3).enter();
    }),
    ("24-memo-service", connected, |s| {
        s.to(Page::Memo).times(Code::Down, 2).enter();
        s.press(Code::Down);
    }),
    ("24-memo-others", connected, |s| {
        s.to(Page::Memo).click("others");
    }),
    ("24-memo-others-marked", connected, |s| {
        s.to(Page::Memo).times(Code::Down, 2).enter();
        s.press(Code::Down).press(Code::Escape).click("others");
        s.press(Code::Down).press(Code::Space);
    }),
    ("24-memo-agents", connected, |s| {
        s.to(Page::Memo).times(Code::Down, 4).enter().enter();
    }),
    ("24-memo-signin", connected, |s| {
        sign_in(s).door();
    }),
    ("24-memo-signin-paste", connected, |s| {
        sign_in(s).hears(SignInNews::Open(Door {
            url: format!("https://auth.example.org/authorize?state={}", "a1".repeat(80)),
            code: None,
            paste: true,
        }));
    }),
    ("24-memo-signin-done", connected, |s| {
        sign_in(s).door().signed_in();
    }),
    ("24-memo-signin-failed", connected, |s| {
        sign_in(s).door().hears(SignInNews::Failed(t(
            "Kodun süresi doldu. Yeni bir kod al ya da sonra gir.",
            "The code has expired. Get a new one, or sign in later.",
        )));
    }),
    ("25-summary", with_windows, |s| {
        s.up_to_the_summary();
    }),
    ("25-summary-newer", newer, |s| {
        s.to(Page::Memo).times(Code::Down, 2).enter();
        s.press(Code::Down).enter();
    }),
    ("25-summary-medium", newer, |s| {
        s.up_to_the_summary().click("system");
    }),
    ("26-summary-hold", with_windows, |s| {
        s.to(Page::Disk).press(Code::Tab).press(Code::Down).up_to_the_summary().hold(900.0);
    }),
    ("27-work-start", connected, |s| {
        s.start();
    }),
    ("28-work", connected, |s| {
        s.start().line(downloading());
        s.stage.advance(13_500.0);
        s.line(Line { overall: 0.47, bytes: 1_500_000_000, eta: 150, ..downloading() });
        s.stage.advance(4_000.0);
    }),
    ("28-work-details", connected, |s| {
        s.start();
        s.news("partition", "progress", 0.02, t("Disk hazırlanıyor", "Preparing the disk"));
        s.line(downloading()).click("details");
    }),
    ("28-work-engine", connected, |s| {
        s.start();
        let said = hale_install::messages::engine_fetching();
        s.news("engine", "progress", 0.93, t(said.tr, said.en));
        s.stage.advance(29_000.0);
    }),
    ("29-done", connected, |s| {
        s.start().line(downloading()).news("finish", "done", 1.0, finished()).ended(Some(0));
    }),
    ("30-failed", connected, |s| {
        s.start().line(downloading());
        let text = t(
            "Sistem indirilemedi: internete ulaşılamıyor. Bağlantını denetle. Disk silindi, üzerinde henüz açılabilir bir sistem yok. Kurulumu yeniden başlatabilirsin.",
            "The system could not be downloaded: the internet cannot be reached. Check your connection. The disk is erased and has no working system on it yet. You can start the installation again.",
        );
        s.news("system", "failed", 0.42, text).ended(Some(1));
    }),
    ("31-failed-saved", connected, |s| {
        s.start().line(downloading()).ended(None).click("save");
    }),
    ("32-leaving", connected, |s| {
        s.press(Code::Escape);
    }),
    ("33-look-failed", connected, |s| {
        s.send(Msg::Machine(Err("lsblk".into()))).enter();
    }),
    ("34-disks-alike", like_disks, |s| {
        s.to(Page::Disk).press(Code::Down).press(Code::Down);
    }),
    ("35-disk-twins", twins, |s| {
        s.up_to_the_summary().click("change-disk");
    }),
];

const SIZES: [(&str, (u32, u32, f32)); 4] = [
    ("1024", (1024, 768, 1.0)),
    ("1366", (1366, 768, 1.0)),
    ("1920", (1920, 1080, 1.0)),
    ("3840", (3840, 2160, 2.0)),
];

fn draw(state: &State, lang: Lang, mood: Mood, size: (u32, u32, f32)) -> Scene {
    let mut scene = Scene::new(state.1(), lang, size);
    if mood == Mood::Day {
        scene.press(Code::F(2));
    }
    state.2(&mut scene);
    scene.stage.advance(1000.0);
    assert!(scene.stage.is_consistent(), "{} leaves something behind", state.0);
    scene
}

fn check(lang: Lang, mood: Mood) {
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let parts: Vec<_> =
            STATES.chunks(9).map(|part| scope.spawn(move || compare(part, lang, mood))).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn compare(states: &[State], lang: Lang, mood: Mood) -> Vec<String> {
    let out = std::env::var_os("HALE_UI_OUT").map(PathBuf::from);
    let mut wrong = Vec::new();
    // Drawing is slow; the large sizes are for somebody who looks at them.
    let all = std::env::var_os("HALE_UI_ALL").is_some();
    let sizes = if all { &SIZES[..] } else { &SIZES[..1] };
    for state in states {
        for (name, size) in sizes.iter().copied() {
            let scene = draw(state, lang, mood, size);
            let look = if mood == Mood::Day { "-day" } else { "" };
            let file = format!("{}-{}-{name}{look}.png", state.0, lang.code());
            if let Some(out) = &out {
                std::fs::create_dir_all(out).unwrap();
                scene.stage.save(out.join(&file)).unwrap();
            }
            // The other sizes show the same words with more air around them.
            if name == "1024" {
                let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pictures").join(&file);
                wrong.extend(scene.stage.compare(kept).err());
            }
        }
    }
    wrong
}

#[test]
fn turkish_pages() {
    check(Lang::Tr, Mood::Night);
}

#[test]
fn turkish_pages_by_day() {
    check(Lang::Tr, Mood::Day);
}

#[test]
fn english_pages() {
    check(Lang::En, Mood::Night);
}

#[test]
fn english_pages_by_day() {
    check(Lang::En, Mood::Day);
}

/// The other languages: every sentence has its translation. For looking at them there are no pictures
/// kept, only the ones written to `HALE_UI_OUT`.
fn speaks(row: usize, code: &str) {
    let tongue = hale_installer::tongues::of(Some(code)).unwrap();
    let out = std::env::var_os("HALE_UI_OUT").map(PathBuf::from);
    for state in STATES.iter().filter(|s| s.0 != "02-place-german") {
        let mut scene = Scene::new(state.1(), Lang::En, SIZES[0].1);
        scene.times(Code::Down, row - 1);
        state.2(&mut scene);
        scene.stage.advance(1000.0);
        if let Some(out) = &out {
            std::fs::create_dir_all(out).unwrap();
            scene.stage.save(out.join(format!("{}-{code}-1024.png", state.0))).unwrap();
        }
    }
    let missing = tongue.missing();
    assert!(missing.is_empty(), "{code}: {missing:#?}");
}

#[test]
fn german_pages() {
    speaks(2, "de");
}

#[test]
fn french_pages() {
    speaks(3, "fr");
}

#[test]
fn spanish_pages() {
    speaks(4, "es");
}

#[test]
fn azerbaijani_pages() {
    speaks(5, "az");
}

#[test]
fn no_page_is_forgotten() {
    // A new page needs a picture: this match stops compiling, and the list above grows.
    let _ = |page: Page| match page {
        Page::Place
        | Page::Appearance
        | Page::Portrait
        | Page::Look
        | Page::Network
        | Page::Disk
        | Page::Lock
        | Page::Person
        | Page::Apps => (),
        Page::Memo
        | Page::Details
        | Page::SignIn
        | Page::Others
        | Page::Summary
        | Page::Work
        | Page::Done
        | Page::Failed => (),
    };
}
