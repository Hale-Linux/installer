//! What Memo may use, who else may help, and which system is installed.

mod common;

use common::*;
use hale_installer::app::Msg;
use hale_installer::pages::Page;
use hale_installer::world::Newest;
use hale_ui::Code;
use serde_json::json;

fn new_computer() -> Play {
    Play::new(laptop(vec![empty_disk()]))
}

/// On Memo's page.
fn at_memo(world: Play) -> Scene {
    let mut s = Scene::small(world);
    s.enter().enter().enter().person().enter().shows("Memo ile tanış");
    s
}

#[test]
fn a_subscription_is_chosen_but_nobody_signs_in_here() {
    let mut s = at_memo(new_computer());
    s.times(Code::Down, 2).shows("Aboneliğimle").enter();
    s.shows("Abonelikle giriş").shows("şimdi değil").shows("ChatGPT").enter();
    s.shows("Kurmaya hazır").shows("Aboneliğimle, ChatGPT").shows("ilk girişten sonra girersin");
    s.hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!(
        (&memo["mode"], &memo["service"], &memo["agents"]),
        (&json!("subscription"), &json!("codex"), &json!([]))
    );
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
fn a_subscription_brings_the_assistant_it_needs() {
    let mut s = at_memo(new_computer());
    s.times(Code::Down, 2).enter().press(Code::Down).shows("Anthropic").press(Code::Escape);
    s.shows("Claude Code").click("others").shows("aboneliğin için gerekli");
    // It cannot be taken away here.
    s.press(Code::Space).press(Code::Space).press(Code::Escape).enter().enter();
    s.shows("Aboneliğimle, Claude").hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!((&memo["service"], &memo["agents"]), (&json!("claude"), &json!(["claude-code"])));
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

#[test]
fn otherwise_the_medium_is_taken_and_named() {
    let from_the_medium = |s: &mut Scene| {
        s.hold(2100.0);
        let image = s.plan()["image"].clone();
        assert_eq!(image["source"], "docker://127.0.0.1:5000/hale-linux/hale:45");
        assert!(image.get("spare").is_none());
    };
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
    s.enter().click("without").enter().enter().person().enter().enter();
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
fn an_installation_nobody_watches_takes_the_newer_one_too() {
    let play = new_computer().with_newer();
    *play.plan.lock().unwrap() = Ok(r#"{"version":1,"disk":{"path":"/dev/vda"}}"#.into());
    let s = Scene::unattended(play, "hale.auto=/run/plan.json");
    assert_eq!(s.plan()["image"]["spare"]["insecure"], true);
}
