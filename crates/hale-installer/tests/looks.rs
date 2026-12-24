//! What is chosen for the eyes, and the questions that are only asked where they are needed.

mod common;

use common::*;
use hale_installer::pages::Page;
use hale_installer::world::Refusal;
use hale_ui::{Code, Event, Mods, t};

fn new_computer() -> Play {
    Play::new(laptop(vec![empty_disk()]))
}

fn page(scene: &Scene) -> Page {
    scene.stage.app().page
}

fn is_light(s: &Scene) -> bool {
    let [_, r, g, b] = s.stage.pixels()[0].to_be_bytes();
    r.min(g).min(b) > 150
}

#[test]
fn the_look_changes_on_every_page_and_disturbs_nothing() {
    let mut s = Scene::small(new_computer());
    assert!(!is_light(&s));
    s.click("mood").shows("Gece");
    assert!(is_light(&s) && page(&s) == Page::Place);
    // Enter still means the page, not the link that was clicked.
    s.enter().shows("Nasıl görünsün?");
    assert!(is_light(&s), "it stays from page to page");
    s.to(Page::Person).write("Işıl").press(Code::F(2)).write(" Güneş").shows("Işıl Güneş");
    assert!(!is_light(&s) && page(&s) == Page::Person);
    s.click("mood").shows("Işıl Güneş");
    assert!(is_light(&s));
    // With Ctrl and Alt the key belongs to the terminals.
    s.stage.press_with(Code::F(2), Mods { ctrl: true, alt: true, ..Mods::default() });
    s.stage.advance(500.0);
    assert!(is_light(&s));
}

/// Nobody finds out alone why a password is wrong that looks like dots.
#[test]
fn caps_lock_is_told_at_every_password() {
    let mut s = Scene::small(new_computer().offline());
    s.stage.event(Event::Caps(true));
    s.to(Page::Network).enter().shows("Caps Lock açık");
    *s.world.join.lock().unwrap() = Err(Refusal::WrongPassword);
    s.write("MODEM").enter().shows("Parola kabul edilmedi.").shows("Caps Lock açık");
    *s.world.join.lock().unwrap() = Ok(true);
    s.write("x").enter();
    s.press(Code::Down).press(Code::Tab).shows("Caps Lock açık");
    s.write("ELMA ARMUT").enter().shows("Caps Lock açık");
    s.write("elma").enter().shows("İkisi aynı değil.").shows("Caps Lock açık");
    s.stage.event(Event::Caps(false));
    s.stage.advance(300.0);
    s.shows("İkisi aynı değil.").hides("Caps Lock");
    s.click("lock").press(Code::Home).enter().write("Ada").enter();
    s.stage.event(Event::Caps(true));
    s.write("ABC").enter().shows("Caps Lock açık");
}

#[test]
fn the_look_is_chosen_with_arrows_and_goes_with_the_plan() {
    let mut s = Scene::small(new_computer());
    s.enter().shows("Nasıl görünsün?").press(Code::Right);
    assert!(is_light(&s), "at once, everywhere");
    s.press(Code::Right).shows("akşam olunca koyu");
    // Half past five in the morning.
    assert!(!is_light(&s));
    s.press(Code::Right).up_to_the_summary().shows("Saate göre");
    s.click("change-look").click("look-day").enter().shows("Kurmaya hazır").hold(2100.0);
    assert_eq!(s.plan()["look"], "day");
}

#[test]
fn a_picture_is_chosen_with_arrows_or_the_pointer() {
    let mut s = Scene::small(new_computer());
    s.to(Page::Portrait).shows("Tutulma").press(Code::Right).shows("Balon");
    s.times(Code::Left, 2).shows("Lale");
    s.click("picture-2").shows("Orman").enter().shows("Hangi uygulamalar gelsin?");
    s.up_to_the_summary().shows("resmin Orman").hold(2100.0);
    assert_eq!(s.plan()["user"]["picture"], "resim-2");
}

#[test]
fn without_pictures_nobody_is_asked_for_one() {
    let mut play = new_computer();
    play.pictures.clear();
    let mut s = Scene::small(play);
    s.to(Page::Person).person().shows("Hangi uygulamalar gelsin?").to(Page::Summary).hold(2100.0);
    assert!(s.plan()["user"].get("picture").is_none());
}

#[test]
fn a_disk_nobody_asked_about_can_still_be_changed() {
    let mut s = Scene::small(new_computer());
    s.up_to_the_summary().click("change-disk").shows("Hale nereye kurulsun?");
    s.enter().shows("Disk şifrelensin mi?").enter().shows("Kurmaya hazır");
    // At home nobody is asked about encryption either, and it is still to be found.
    let mut play = new_computer();
    play.machine.get_mut().unwrap().as_mut().unwrap().battery = false;
    let mut s = Scene::small(play);
    s.enter().enter().shows("Seni tanıyalım").up_to_the_summary();
    s.click("change-disk").enter().shows("Disk şifrelensin mi?");
}

/// Two disks, or one with something on it, or one that may be pulled out: the person decides.
#[test]
fn a_disk_is_only_taken_for_granted_when_it_is_the_only_one_and_empty() {
    let mut pulled = empty_disk();
    pulled.removable = true;
    for disks in [vec![empty_disk(), second_disk()], vec![windows_disk()], vec![pulled], vec![]] {
        let mut s = Scene::small(Play::new(laptop(disks)));
        s.enter().enter().shows("Hale nereye kurulsun?");
    }
}

#[test]
fn what_is_wrong_behind_the_link_comes_out() {
    let mut s = Scene::small(new_computer());
    s.to(Page::Person).hides("Bilgisayarın adı").write("Root").enter();
    // The name of the account that came out of it is taken: it is shown at once, and has the keys.
    s.shows("Bilgisayarın adı").times(Code::Backspace, 4).write("ada").enter();
    s.write("mavi kapı").enter().write("mavi kapı").enter().shows("Bir resim seç");
}

#[test]
fn the_model_can_be_left_for_later() {
    let mut s = Scene::small(new_computer());
    s.start().hides("Bunu sonraya bırak");
    s.news("engine", "progress", 0.9, t("Yerel model motoru iniyor", ""));
    s.shows("Bunu sonraya bırak").click("skip").hides("Bunu sonraya bırak");
    assert_eq!(*s.world.skipped.lock().unwrap(), 1);
    // The numbers are there for whoever asks.
    s.hides("Hale kuruluyor").click("details").shows("Hale kuruluyor").shows("%90");
    s.press(Code::Escape).hides("Hale kuruluyor");
}
