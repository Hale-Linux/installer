//! What Memo may use, who else may help, and which system is installed.

mod common;

use common::*;
use hale_installer::app::Msg;
use hale_installer::pages::Page;
use hale_installer::world::{Door, Line, Newest, SignInNews};
use hale_ui::{Code, Words, t};
use serde_json::json;

fn new_computer() -> Play {
    Play::new(laptop(vec![empty_disk()]))
}

/// On Memo's page.
fn at_memo(world: Play) -> Scene {
    let mut s = Scene::small(world);
    s.to(Page::Memo).shows("Memo ile tanış");
    s
}

/// On the page to sign in to ChatGPT.
fn at_sign_in() -> Scene {
    let mut s = at_memo(new_computer());
    s.times(Code::Down, 2).shows("Aboneliğimle").enter();
    s.shows("Abonelikle giriş").shows("ChatGPT").shows("telefonunla girersin").enter();
    s.shows("ChatGPT hesabına gir").shows("Giriş adresi alınıyor");
    s
}

fn asked(s: &Scene) -> Vec<String> {
    s.world.signing.lock().unwrap().clone()
}

#[test]
fn signing_in_goes_with_the_plan() {
    let mut s = at_sign_in();
    s.door().shows("auth.openai.com/codex/device").shows("7KQD-M4XRP").shows("bekleniyor");
    s.signed_in().shows("Giriş yapıldı").shows("isil@example.org").enter();
    s.shows("Kurmaya hazır")
        .shows("Aboneliğimle, ChatGPT")
        .shows("Giriş yapıldı: isil@example.org");
    // Whoever comes back is still signed in, and is not asked again.
    s.click("change-memo").enter().enter().shows("Giriş yapıldı").enter().shows("Kurmaya hazır");
    assert_eq!(asked(&s), ["codex", "gone"]);
    s.hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!((&memo["mode"], &memo["service"]), (&json!("subscription"), &json!("codex")));
    assert_eq!(
        (&memo["agents"], &memo["state"]),
        (&json!([]), &json!({"files": ["geheimes-zeichen"]}))
    );
    let read = hale_install::plan::Plan::read(s.plan().to_string().as_bytes()).unwrap();
    assert!(hale_install::check::choices(&read, &nowhere()).is_empty());
}

#[test]
fn signing_in_can_always_wait() {
    // Before there is an address, with one, and after it failed.
    let steps: [fn(&mut Scene); 3] = [
        |_| (),
        |s| {
            s.door();
        },
        |s| {
            s.hears(SignInNews::Failed(t("Süre doldu.", "Too late.")));
            s.shows("Giriş olmadı").shows("Süre doldu.");
        },
    ];
    for step in steps {
        let mut s = at_sign_in();
        step(&mut s);
        s.shows("Sonra giriş yap")
            .enter()
            .shows("Kurmaya hazır")
            .shows("ilk girişten sonra girersin");
        assert_eq!(asked(&s), ["codex", "gone"], "the program is not left running");
        // What comes too late does not count.
        s.signed_in().shows("ilk girişten sonra girersin").hold(2100.0);
        assert!(s.plan()["memo"].get("state").is_none());
    }
}

#[test]
fn signing_in_can_be_tried_again() {
    let mut s = at_sign_in();
    // Nobody knows why, so nobody says that it was the connection.
    s.hears(SignInNews::Failed(Words::default())).shows("Giriş olmadı").hides("Bağlantı");
    s.click("again");
    s.shows("Giriş adresi alınıyor").door().signed_in().shows("Giriş yapıldı").click("again");
    // The first account is forgotten as soon as another one is wanted.
    s.enter().shows("ilk girişten sonra girersin");
    assert_eq!(asked(&s), ["codex", "gone", "codex", "gone", "codex", "gone"]);
}

#[test]
fn a_page_can_show_something_to_type_here() {
    let mut s = at_sign_in();
    s.hears(SignInNews::Open(Door {
        url: format!("https://auth.example.org/authorize?state={}", "a1".repeat(80)),
        code: None,
        paste: true,
    }));
    s.enter().shows("Girişten sonra sayfanın gösterdiği kod").write("x-1#2").enter();
    s.shows("Giriş denetleniyor").signed_in().shows("Giriş yapıldı");
    assert_eq!(asked(&s), ["codex", "x-1#2", "gone"]);
}

#[test]
fn a_sign_in_of_another_choice_stays_out_of_the_plan() {
    let mut s = at_sign_in();
    s.door().signed_in().enter().click("change-memo").press(Code::Home).enter();
    s.shows("Ücretsiz").hides("isil@example.org").hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!(memo["mode"], "free");
    assert!(memo.get("state").is_none());
}

#[test]
fn without_internet_signing_in_comes_later() {
    let mut s = Scene::small(new_computer().with_image().offline());
    s.to(Page::Network).click("without").to(Page::Memo);
    s.times(Code::Down, 2).enter().shows("internet yok").enter();
    s.shows("Kurmaya hazır").shows("ilk girişten sonra girersin");
    assert!(asked(&s).is_empty());
}

#[test]
fn a_medium_that_cannot_sign_in_does_not_promise_it() {
    for world in [new_computer(), new_computer().with_image().offline()] {
        let mut s = Scene::small(world.without_sign_in());
        if !s.world.around.lock().unwrap().online {
            s.to(Page::Network).click("without");
        }
        s.to(Page::Memo).times(Code::Down, 2).enter().shows("ChatGPT");
        // The internet has nothing to do with it.
        s.shows("masaüstüne ilk girişinden sonra")
            .hides("Bir sonraki sayfada")
            .hides("internet yok");
        s.enter().shows("Kurmaya hazır").shows("ilk girişten sonra girersin");
        assert!(asked(&s).is_empty());
    }
}

#[test]
fn only_who_can_sign_in_now_is_told_so() {
    let now = "ChatGPT'ye şimdi, telefonunla girebilirsin";
    at_memo(new_computer()).times(Code::Down, 2).shows("Aboneliğimle").shows(now);
    let offline = || new_computer().with_image().offline();
    for world in [new_computer().without_sign_in(), offline(), offline().without_sign_in()] {
        let mut s = Scene::small(world);
        if !s.world.around.lock().unwrap().online {
            s.to(Page::Network).click("without");
        }
        s.to(Page::Memo).times(Code::Down, 2).shows("Aboneliğimle").hides(now);
        s.shows("masaüstüne ilk girişinden sonra").shows("Abonelikler altında");
    }
}

#[test]
fn memo_can_work_for_an_assistant_of_ones_own() {
    let mut s = at_memo(new_computer());
    s.times(Code::Down, 4).shows("kendi yardımcımla").hides("Başka yardımcılar").enter();
    s.shows("Hangisini kullanacaksın?").enter().shows("En az birini işaretle.");
    s.press(Code::Down).press(Code::Space).hides("En az birini").enter();
    s.shows("Kurmaya hazır").shows("OpenCode iner").hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!((&memo["mode"], &memo["agents"]), (&json!("agents"), &json!(["opencode"])));
}

#[test]
fn others_come_only_when_they_are_marked() {
    let mut s = at_memo(new_computer());
    s.shows("Başka yardımcılar").shows("Yok").click("others").shows("hiçbiri kurulmaz");
    s.press(Code::Down).press(Code::Space).enter();
    s.shows("Memo ile tanış").shows("OpenCode").enter();
    s.shows("Kurmaya hazır").shows("OpenCode iner");
    // From the summary and back, and unmarked again.
    s.click("change-memo").click("others").press(Code::Escape).shows("Memo ile tanış");
    s.enter().shows("Kurmaya hazır").hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!((&memo["mode"], &memo["agents"]), (&json!("free"), &json!(["opencode"])));

    let mut s = at_memo(new_computer());
    s.click("others").press(Code::Space).press(Code::Space).enter().enter().hold(2100.0);
    assert_eq!(s.plan()["memo"]["agents"], json!([]));
}

#[test]
fn a_subscription_installs_no_program_unasked() {
    let mut s = at_memo(new_computer());
    s.times(Code::Down, 2)
        .enter()
        .press(Code::Down)
        .shows("Anthropic")
        .shows("sana sormadan kurmaz");
    s.enter().shows("Aboneliğimle, Claude").hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!((&memo["service"], &memo["agents"]), (&json!("claude"), &json!([])));
    let read = hale_install::plan::Plan::read(s.plan().to_string().as_bytes()).unwrap();
    let wrong = hale_install::check::choices(&read, &nowhere());
    assert!(wrong.is_empty(), "{wrong:?}");
    // Another way needs nobody.
    let mut s = at_memo(new_computer());
    s.times(Code::Down, 2).enter().press(Code::Down).press(Code::Escape).press(Code::Home);
    s.enter().hides("Claude").hold(2100.0);
    assert_eq!(
        (&s.plan()["memo"]["service"], &s.plan()["memo"]["agents"]),
        (&json!(""), &json!([]))
    );
}

#[test]
fn the_newer_system_is_taken_and_named() {
    let mut s = Scene::small(new_computer().with_newer());
    s.up_to_the_summary().shows("İnternetteki daha yeni sürüm").shows("1,5\u{a0}GB iner");
    s.hold(2100.0);
    let image = s.plan()["image"].clone();
    assert!(image["source"].as_str().unwrap().starts_with("docker://ghcr.io/hale-linux/hale@"));
    assert_eq!(image["insecure"], false);
    assert_eq!(
        image["spare"],
        json!({"source": "docker://127.0.0.1:5000/hale-linux/hale:45", "insecure": true})
    );
}

/// Starts the installation, and it is the system of the medium.
#[track_caller]
fn from_the_medium(s: &mut Scene) {
    s.hold(2100.0);
    let image = s.plan()["image"].clone();
    assert_eq!(image["source"], "docker://127.0.0.1:5000/hale-linux/hale:45");
    assert!(image.get("spare").is_none());
}

#[test]
fn otherwise_the_medium_is_taken_and_named() {
    let world = new_computer().with_image();
    *world.newest.lock().unwrap() = Newest::Same;
    let mut s = Scene::small(world);
    s.up_to_the_summary().shows("Kurulum belleğindeki sürüm").shows("daha yenisi yok");
    from_the_medium(&mut s);
    // Nobody can tell, and it is no error.
    let mut s = Scene::small(new_computer().with_image());
    s.up_to_the_summary().shows("Kurulum belleğindeki sürüm").shows("ilk güncellemeyle gelir");
    from_the_medium(&mut s);
    // Without internet nobody asks.
    let mut s = Scene::small(new_computer().with_newer().offline());
    s.to(Page::Network).click("without").to(Page::Summary);
    s.shows("Kurulum belleğindeki sürüm");
    from_the_medium(&mut s);
    // The answer may come while the summary is open.
    let mut s = Scene::small(new_computer().with_image());
    s.up_to_the_summary();
    let newer = new_computer().with_newer().newest.into_inner().unwrap();
    s.send(Msg::Newest(newer)).shows("İnternetteki daha yeni sürüm");
    assert_eq!(s.stage.app().page, Page::Summary);
    // The small medium has nothing of its own.
    let mut s = Scene::small(new_computer());
    s.up_to_the_summary().shows("En yeni sürüm");
}

#[test]
fn on_a_slow_line_the_medium_can_be_taken() {
    let mut s = Scene::small(new_computer().with_newer());
    s.up_to_the_summary().shows("İnternetteki daha yeni sürüm");
    s.click("system")
        .shows("Kurulum belleğindeki sürüm")
        .shows("ilk güncellemeyle gelir")
        .hides("GB iner;");
    // And back, and it stays while something else is changed.
    s.click("system").shows("İnternetteki daha yeni sürüm").click("system");
    s.click("change-person").enter().shows("Kurulum belleğindeki sürüm");
    from_the_medium(&mut s);
    // Without a choice there is none to make.
    let mut s = Scene::small(new_computer().with_image());
    s.up_to_the_summary().hides("Yeni sürümü indir").hides("Kurulum belleğindekini kur");
}

/// Whatever the newer system failed at, it would fail at it again.
#[test]
fn after_a_failure_the_next_try_takes_the_medium() {
    let mut s = Scene::small(new_computer().with_newer());
    s.start().news("system", "failed", 0.6, t("Sistem kurulamadı.", "")).ended(Some(1));
    s.shows("Sistem kurulamadı.").click("action");
    s.shows("Kurulum belleğindeki sürüm").shows("ilk güncellemeyle gelir");
    from_the_medium(&mut s);
    s.stage.release(Code::Enter);
    // Whoever knows that it was the disk can still have the newer one.
    s.ended(None)
        .click("action")
        .click("system")
        .shows("İnternetteki daha yeni sürüm")
        .hold(2100.0);
    assert_eq!(s.plan()["image"]["spare"]["insecure"], true);
}

/// Somebody pulled the disk out, or something else had it open: the newer system was not even begun.
#[test]
fn what_failed_before_the_system_is_not_held_against_the_newer_one() {
    for step in ["partition", "format"] {
        let mut s = Scene::small(new_computer().with_newer());
        s.start().news(step, "failed", 0.1, t("Bu disk artık yok.", "")).ended(Some(1));
        s.shows("Bu disk artık yok.").click("action").shows("İnternetteki daha yeni sürüm");

        let play = new_computer().with_newer();
        *play.plan.lock().unwrap() = Ok(r#"{"version":1,"disk":{"path":"/dev/vda"}}"#.into());
        let mut s = Scene::unattended(play, "hale.auto=/run/plan.json");
        s.news(step, "failed", 0.1, t("Bu disk artık yok.", "")).ended(Some(1)).enter();
        assert_eq!(s.world.plans.lock().unwrap().len(), 2);
        assert_eq!(s.plan()["image"]["spare"]["insecure"], true, "{step}");
    }
    // Nobody knows what an engine that is gone without a word stumbled over.
    for step in ["partition", "format"] {
        let mut s = Scene::small(new_computer().with_newer());
        s.start().news(step, "start", 0.0, t("Sistemin son sürümü bulunuyor", "")).ended(None);
        s.click("action").shows("Kurulum belleğindeki sürüm");
    }
}

/// Many people click everything twice. The link names the other system as soon as it was pressed, so
/// the second click would take the choice back, and they would never get the one they want.
#[test]
fn a_double_click_chooses_once() {
    let mut s = Scene::small(new_computer().with_newer());
    s.up_to_the_summary();
    for system in ["Kurulum belleğindeki sürüm", "İnternetteki daha yeni sürüm"] {
        assert!(s.stage.click("system"));
        s.stage.advance(150.0);
        s.click("system").shows(system);
    }
}

/// It was the medium that failed. The cable was plugged in only then, or the answer came late.
#[test]
fn after_a_failure_of_the_medium_the_newer_one_is_still_wanted() {
    let mut s = Scene::small(new_computer().with_newer().offline());
    s.to(Page::Network).click("without").start().ended(Some(1));
    s.world.machine.lock().unwrap().as_mut().unwrap().network.online = true;
    s.click("action").shows("İnternetteki daha yeni sürüm");

    let world = new_computer().with_newer();
    let newer = std::mem::take(&mut *world.newest.lock().unwrap());
    let mut s = Scene::small(world);
    s.start().send(Msg::Newest(newer)).ended(Some(1));
    s.click("action").shows("İnternetteki daha yeni sürüm");
}

#[test]
fn an_installation_nobody_watches_takes_the_newer_one_too() {
    let play = new_computer().with_newer();
    *play.plan.lock().unwrap() = Ok(r#"{"version":1,"disk":{"path":"/dev/vda"}}"#.into());
    let mut s = Scene::unattended(play, "hale.auto=/run/plan.json");
    assert_eq!(s.plan()["image"]["spare"]["insecure"], true);
    s.line(Line {
        step: "system".into(),
        state: "progress".into(),
        bytes: 1,
        total: 5,
        text: t("Sistem indiriliyor", "Downloading the system"),
        ..Line::default()
    });
    s.shows("Sistem indiriliyor");
    // The next try takes the medium here as well.
    s.ended(Some(1)).enter().shows("Bilgisayar açık kalsın");
    assert_eq!(s.world.plans.lock().unwrap().len(), 2);
    from_the_medium(&mut s);
}
