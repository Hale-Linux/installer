//! The way through the pages, played with keys as a person would.

mod common;

use common::*;
use hale_installer::pages::Page;
use hale_installer::world::{Around, Guard, Leave, Line, Refusal};
use hale_ui::{Code, Event, Mods, t};

fn new_computer() -> Play {
    Play::new(laptop(vec![empty_disk()]))
}

fn beside_windows() -> Play {
    Play::new(laptop(vec![stick(), windows_disk()]))
}

fn page(scene: &Scene) -> Page {
    scene.stage.app().page
}

#[test]
fn enter_leads_through_every_page() {
    let mut s = Scene::small(new_computer());
    s.shows("Hangi dili konuşuyorsun?");
    s.enter().shows("Nasıl görünsün?");
    // One empty disk inside: nothing to ask. The last page names it.
    s.enter().shows("Disk şifrelensin mi?");
    s.enter().shows("Seni tanıyalım");
    s.person().shows("Bir resim seç").shows("Işıl Güneş");
    s.enter().shows("Hangi uygulamalar gelsin?");
    s.enter().shows("Memo ile tanış");
    s.enter().shows("Kurmaya hazır").shows("Samsung SSD 980 PRO 1TB");
    s.shows("Diskin tamamı silinir ve kullanılır.");
    assert!(s.world.plans.lock().unwrap().is_empty(), "nothing may start before the last question");
    s.hold(2100.0).shows("Bilgisayar açık kalsın");
    let plan = s.plan();
    assert_eq!(plan["version"], 1);
    assert_eq!(plan["language"], "tr");
    assert_eq!(plan["locale"], "tr_TR.UTF-8");
    assert_eq!(plan["timezone"], "Europe/Istanbul");
    assert_eq!(plan["keyboard"]["layout"], "tr");
    assert_eq!(
        (&plan["disk"]["mode"], &plan["disk"]["path"]),
        (&"erase".into(), &"/dev/nvme0n1".into())
    );
    assert_eq!(plan["disk"]["mark"], "mark-of-samsung");
    assert_eq!(plan["disk"]["encrypt"], false);
    assert_eq!(plan["user"]["name"], "isil");
    assert_eq!(plan["user"]["full_name"], "Işıl Güneş");
    assert_eq!(plan["user"]["password"], "mavi kapı");
    assert_eq!(plan["user"]["autologin"], false);
    assert_eq!(plan["user"]["picture"], "resim-0");
    assert_eq!(plan["look"], "night");
    assert_eq!(plan["hostname"], "hale");
    assert_eq!(plan["apps"], serde_json::json!(["org.mozilla.firefox"]));
    assert_eq!(plan["memo"]["mode"], "free");
    assert_eq!(plan["image"]["source"], "docker://ghcr.io/hale-linux/hale:45");
    // The engine reads every plan the pages can write.
    let read = hale_install::plan::Plan::read(plan.to_string().as_bytes());
    assert!(read.is_ok());
}

#[test]
fn a_short_press_starts_nothing() {
    let mut s = Scene::small(new_computer());
    s.up_to_the_summary().shows("Enter’ı iki saniye basılı tut");
    s.enter().enter();
    s.hold(1500.0).shows("Halka kapanınca başlar");
    s.stage.release(Code::Enter);
    s.stage.advance(1000.0);
    assert_eq!(page(&s), Page::Summary);
    assert!(s.world.plans.lock().unwrap().is_empty());
}

/// The Enter that finished the page before is still down when the summary appears.
#[test]
fn a_key_that_stays_down_does_not_count() {
    let mut s = Scene::small(new_computer());
    s.to(Page::Memo);
    s.stage.hold(Code::Enter);
    s.stage.advance(4000.0);
    assert_eq!(page(&s), Page::Summary);
    assert!(s.world.plans.lock().unwrap().is_empty());
}

#[test]
fn answers_stay_when_somebody_goes_back() {
    let mut s = Scene::small(new_computer());
    s.up_to_the_summary();
    s.times(Code::Escape, 4).shows("Işıl Güneş").shows("isil");
    s.times(Code::Escape, 3).shows("Hangi dili konuşuyorsun?");
    s.to(Page::Summary).shows("Kurmaya hazır").shows("Işıl Güneş (isil)");
}

#[test]
fn one_answer_can_be_changed_from_the_summary() {
    let mut s = Scene::small(new_computer());
    s.up_to_the_summary();
    s.click("change-memo")
        .shows("Memo ile tanış")
        .press(Code::End)
        .enter()
        .shows("Kurmaya hazır")
        .shows("Sonra karar ver");
    // The disk page is followed by its encryption.
    s.click("change-disk")
        .enter()
        .shows("Disk şifrelensin mi?")
        .press(Code::Escape)
        .shows("Hale nereye kurulsun?");
    s.enter()
        .press(Code::Down)
        .press(Code::Tab)
        .write("elma armut")
        .enter()
        .write("elma armut")
        .enter();
    s.shows("Kurmaya hazır").shows("şifreli");
    s.click("change-apps").press(Code::Escape).shows("Kurmaya hazır");
    s.hold(2100.0);
    let plan = s.plan();
    assert_eq!(
        (&plan["disk"]["encrypt"], &plan["disk"]["passphrase"]),
        (&true.into(), &"elma armut".into())
    );
    assert_eq!(plan["memo"]["mode"], "later");
}

#[test]
fn windows_stays_unless_somebody_says_otherwise() {
    let mut s = Scene::small(beside_windows());
    s.to(Page::Disk).shows("Hiçbir şey silinmez.").shows("Windows 11");
    s.to(Page::Summary).shows("olduğu gibi kalır").hold(2100.0);
    let disk = s.plan()["disk"].clone();
    assert_eq!(disk["mode"], "alongside");
    assert_eq!(
        (disk["start"].as_u64(), disk["size"].as_u64()),
        (Some(621_000_000_000), Some(378_000_000_000))
    );

    let mut s = Scene::small(beside_windows());
    s.to(Page::Disk)
        .press(Code::Tab)
        .press(Code::Down)
        .shows("Silinecek: Windows 11, Belgeler ve 3 bölüm daha.");
    s.to(Page::Summary).shows("Tümü silinir: Windows 11, Belgeler ve 3 bölüm daha.").hold(2100.0);
    let disk = s.plan()["disk"].clone();
    assert_eq!((&disk["mode"], disk["start"].as_u64()), (&"erase".into(), Some(0)));
}

#[test]
fn one_of_two_like_disks_is_known_by_the_number_on_its_label() {
    let mut s = Scene::small(Play::new(laptop(vec![empty_disk(), second_disk(), windows_disk()])));
    s.to(Page::Disk)
        .shows("Samsung SSD 980 PRO 1TB, seri no …12345K")
        .shows("Samsung SSD 980 PRO 1TB, seri no …12977E")
        .press(Code::Down);
    s.to(Page::Summary);
    s.shows("Samsung SSD 980 PRO 1TB, seri no …12977E, 1\u{a0}TB").hold(2100.0);
    let disk = s.plan()["disk"].clone();
    assert_eq!(
        (&disk["path"], &disk["mark"]),
        (&"/dev/nvme1n1".into(), &"mark-of-the-second".into())
    );
}

#[test]
fn a_disk_with_data_but_no_partitions_does_not_look_empty() {
    let mut s = Scene::small(Play::new(laptop(vec![archive()])));
    s.to(Page::Disk)
        .shows("Üzerinde: Arşiv")
        .shows("Silinecek: Arşiv.")
        .hides("Üzerinde bir şey görünmüyor");
}

#[test]
fn without_a_disk_nobody_gets_on() {
    let mut s = Scene::small(Play::new(laptop(vec![stick()])));
    s.to(Page::Disk).shows("Kurulum bu diskten çalışıyor.").enter();
    assert_eq!(page(&s), Page::Disk);
    // Somebody plugs one in.
    *s.world.machine.lock().unwrap() = Ok(laptop(vec![stick(), empty_disk()]));
    s.click("again").enter().shows("Disk şifrelensin mi?");
}

#[test]
fn wireless_with_a_password() {
    let mut s = Scene::small(new_computer().offline());
    s.to(Page::Network).shows("İnternete bağlan").shows("3 / 9");
    // Enter in the list asks for the password first.
    s.enter().write("modem parolası");
    *s.world.join.lock().unwrap() = Err(Refusal::WrongPassword);
    s.enter().shows("Parola kabul edilmedi.");
    *s.world.join.lock().unwrap() = Ok(true);
    s.write("!").enter().shows("Disk şifrelensin mi?");
    let joined = s.world.joined.lock().unwrap().clone();
    let last = joined.last().unwrap();
    assert_eq!(
        (last.0.as_str(), last.1, last.2.as_str(), last.3),
        ("Işıl’ın evi", Guard::Password, "modem parolası!", false)
    );
    s.press(Code::Escape)
        .shows("“Işıl’ın evi” ağına bağlısın.")
        .enter()
        .shows("Disk şifrelensin mi?");
}

#[test]
fn an_open_or_a_hidden_network() {
    let mut s = Scene::small(new_computer().offline());
    *s.world.join.lock().unwrap() = Ok(false);
    s.to(Page::Network).times(Code::Down, 2).enter().shows("internete ulaşılamıyor");
    assert_eq!(page(&s), Page::Network);
    *s.world.join.lock().unwrap() = Ok(true);
    s.press(Code::End)
        .press(Code::Tab)
        .write("Gizli ağ")
        .press(Code::Tab)
        .write("sekiz harf")
        .enter();
    s.shows("Disk şifrelensin mi?");
    let joined = s.world.joined.lock().unwrap().clone();
    assert_eq!((joined[0].0.as_str(), joined[0].1), ("Kafe Çınar", Guard::Open));
    assert_eq!(
        (joined[1].0.as_str(), joined[1].1, joined[1].3),
        ("Gizli ağ", Guard::Password, true)
    );
}

#[test]
fn a_cable_is_noticed() {
    let mut s = Scene::small(new_computer().offline());
    s.to(Page::Network).shows("İnternete bağlan");
    *s.world.around.lock().unwrap() = Around { online: true, cable: true, ..Around::default() };
    s.stage.advance(9000.0);
    s.shows("Kablo ile bağlısın.").enter().shows("Disk şifrelensin mi?");
}

#[test]
fn the_large_medium_needs_no_internet() {
    let mut s = Scene::small(new_computer().with_image().offline());
    s.to(Page::Network)
        .shows("kurmak için internet gerekmez")
        .click("without")
        .shows("Disk şifrelensin mi?");
    s.to(Page::Summary).shows("İlk internet bağlantısında kurulur").hold(2100.0);
    assert_eq!(s.plan()["image"]["insecure"], true);
    s.line(Line {
        step: "system".into(),
        state: "progress".into(),
        overall: 0.3,
        bytes: 1,
        total: 5,
        text: t("Sistem indiriliyor", "Downloading the system"),
        ..Line::default()
    });
    s.shows("Sistem diske yazılıyor").hides("indiriliyor");

    // And without any network card Enter is enough.
    let mut s = Scene::small(new_computer().with_image().offline());
    *s.world.around.lock().unwrap() = Around::default();
    s.to(Page::Network).shows("İnternetsiz devam et").enter().shows("Disk şifrelensin mi?");
}

#[test]
fn the_person_is_asked_until_it_fits() {
    let mut s = Scene::small(new_computer());
    s.to(Page::Person);
    s.enter().shows("Adını yaz");
    s.write("Çağrı Şen").shows("cagri").enter();
    s.write("abc").enter();
    assert_eq!(page(&s), Page::Person, "too short");
    s.write("def1234").enter().write("başka").enter().shows("İkisi aynı değil.");
    s.times(Code::Backspace, 5).write("abcdef1234").enter().shows("Bir resim seç");
}

#[test]
fn applications_are_counted_together() {
    let mut s = Scene::small(new_computer());
    s.to(Page::Apps).shows("1 uygulama");
    s.press(Code::Right).press(Code::Down).press(Code::Space).shows("2 uygulama");
    s.press(Code::Left).press(Code::Down).press(Code::Right).press(Code::Space).shows("3 uygulama");
    s.enter().enter().hold(2100.0);
    assert_eq!(s.plan()["apps"].as_array().unwrap().len(), 3);
}

#[test]
fn a_key_for_memo() {
    let mut s = Scene::small(new_computer());
    s.to(Page::Memo).press(Code::Down).enter().shows("Hangi anahtarı kullanacaksın?");
    s.enter().shows("Anahtar boş.");
    s.write("sk-ant-0123456789")
        .enter()
        .shows("Kurmaya hazır")
        .hides("sk-ant-0123456789")
        .hold(2100.0);
    let memo = s.plan()["memo"].clone();
    assert_eq!((&memo["mode"], &memo["api_key"]), (&"key".into(), &"sk-ant-0123456789".into()));
    assert!(!memo["provider"].as_str().unwrap().is_empty());
}

#[test]
fn other_languages_bring_their_keyboard() {
    let mut s = Scene::small(new_computer());
    s.times(Code::Down, 2).shows("Which language do you speak?").shows("German").shows("Berlin");
    // A keyboard of one's own stays, whatever the language.
    s.click("keyboard")
        .write("dvor")
        .enter()
        .shows("Dvorak")
        .press(Code::Escape)
        .press(Code::Escape);
    s.click("language").times(Code::Home, 1).shows("Türkçe").shows("İngilizce (Dvorak)");
    s.up_to_the_summary().hold(2100.0);
    assert_eq!(s.plan()["keyboard"], serde_json::json!({ "layout": "us", "variant": "dvorak" }));
}

#[test]
fn a_list_can_be_left_without_a_choice() {
    let mut s = Scene::small(new_computer());
    s.click("zone").write("tokyo").shows("Japonya").press(Code::Escape).shows("İstanbul, 05:31");
    s.click("zone").write("tokyo").enter().shows("Tokyo, 03:31");
}

#[test]
fn escape_on_the_first_page_asks_before_the_computer_goes_off() {
    let mut s = Scene::small(new_computer());
    s.press(Code::Escape)
        .shows("Bilgisayar kapansın mı?")
        .press(Code::Escape)
        .shows("Hangi dili konuşuyorsun?");
    s.press(Code::Escape).enter();
    assert_eq!(*s.world.left.lock().unwrap(), [Leave::PowerOff]);
}

#[test]
fn progress_never_goes_back() {
    let mut s = Scene::small(new_computer());
    s.start().shows("Başlıyor");
    let at = |overall, text: &str| Line {
        step: "system".into(),
        state: "progress".into(),
        overall,
        text: t(text.to_owned(), ""),
        ..Line::default()
    };
    s.line(at(0.4, "Sistem indiriliyor")).shows("40").shows("Sistem indiriliyor");
    s.line(at(0.2, "")).shows("40").shows("Sistem indiriliyor");
    // The keys that led here do nothing any more.
    s.press(Code::Escape).enter().press(Code::Space);
    assert_eq!(page(&s), Page::Work);
    s.news("finish", "done", 1.0, finished()).ended(Some(0));
    s.shows("Hazır, Işıl").enter();
    assert_eq!(*s.world.left.lock().unwrap(), [Leave::Restart]);
}

#[test]
fn a_failure_is_explained_and_can_be_tried_again() {
    let mut s = Scene::small(new_computer());
    s.start().news("system", "failed", 0.3, t("Bağlantı koptu. Disk değişti.", "")).ended(Some(1));
    s.shows("Kurulum tamamlanmadı").shows("Bağlantı koptu. Disk değişti.");
    s.click("save").shows("DISKIM üzerinde");
    *s.world.log.lock().unwrap() = Err(Refusal::NoStick);
    s.click("save").shows("Yazılabilecek bir USB bellek bulunamadı.");
    // The disk looks different now, so it is looked at again.
    *s.world.machine.lock().unwrap() = Ok(laptop(vec![archive()]));
    s.click("action")
        .shows("Kurmaya hazır")
        .shows("Tümü silinir: Arşiv.")
        .shows("Işıl Güneş (isil)");
    s.hold(2100.0).shows("Bilgisayar açık kalsın");
    assert_eq!(s.world.plans.lock().unwrap().len(), 2);
}

#[test]
fn an_engine_that_dies_leaves_a_sentence() {
    let mut s = Scene::small(new_computer());
    s.start().ended(None).shows("Diske hiçbir şey yazılmadı.");
    let mut s = Scene::small(new_computer());
    s.start()
        .news("system", "progress", 0.3, t("Sistem indiriliyor", ""))
        .ended(None)
        .shows("yarıda durdu");
}

#[test]
fn a_computer_that_cannot_be_read() {
    let play = new_computer();
    *play.machine.lock().unwrap() = Err("lsblk is gone".into());
    let mut s = Scene::small(play);
    s.enter().shows("Bilgisayara bakılamadı");
    *s.world.machine.lock().unwrap() = Ok(laptop(vec![empty_disk()]));
    s.enter().shows("Nasıl görünsün?");
}

#[test]
fn nobody_has_to_sit_there() {
    let play = new_computer();
    *play.plan.lock().unwrap() =
        Ok(r#"{"version":1,"language":"en","disk":{"path":"/dev/vda"}}"#.into());
    let mut s = Scene::unattended(play, "quiet hale.auto=/run/plan.json hale.auto.end=restart");
    s.shows("Keep the computer on");
    assert_eq!(
        (&s.plan()["disk"]["path"], &s.plan()["image"]["target"]),
        (&"/dev/vda".into(), &"ghcr.io/hale-linux/hale:45".into())
    );
    s.news("system", "failed", 0.1, t("", "It broke.")).ended(Some(1)).shows("It broke.");
    // Trying again means the same plan.
    s.enter().shows("Keep the computer on");
    assert_eq!(s.world.plans.lock().unwrap().len(), 2);
    s.ended(Some(0)).shows("Hale is installed");
    s.stage.advance(3500.0);
    assert_eq!(*s.world.left.lock().unwrap(), [Leave::Restart]);
}

#[test]
fn a_plan_that_never_comes_leaves_the_pages() {
    let mut s = Scene::unattended(new_computer(), "hale.auto=http://10.0.2.2/plan.json");
    s.shows("Hangi dili konuşuyorsun?");
    s.up_to_the_summary().shows("Kurmaya hazır");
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
