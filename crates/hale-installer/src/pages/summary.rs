//! Everything once more, and the one moment that counts.

use hale_ui::prelude::*;

use super::Page;
use super::disk::Mode;
use super::stage::{Foot, lead, on_sheet};
use crate::app::{Installer, Msg, Newer};
use crate::words::{list, size};
use crate::world::Newest;

/// How long the action is held, in milliseconds.
pub const HOLD: f32 = 2000.0;

struct Row {
    /// What leads to something else: its name, its words and what it does.
    link: Option<(&'static str, Words, Msg)>,
    label: Words,
    value: Words,
    detail: Words,
    ink: Ink,
}

fn rows(app: &Installer) -> Vec<Row> {
    let row = |page, label, value, detail| Row {
        link: Some((id_of(page), t("Değiştir", "Change"), Msg::Change(page))),
        label,
        value,
        detail,
        ink: Ink::Text2,
    };
    let mut rows = Vec::new();
    if let (Some(machine), Some(disk)) = (app.machine(), app.chosen_disk()) {
        let there = disk.contents();
        let whole = size(disk.size);
        let locked = |words: Words| {
            if app.lock.on {
                t(format!("{}, şifreli", words.tr), format!("{}, encrypted", words.en))
            } else {
                t(format!("{}, şifresiz", words.tr), format!("{}, not encrypted", words.en))
            }
        };
        let name = machine.name_of(disk);
        let name = t(format!("{}, {}", name.tr, whole.tr), format!("{}, {}", name.en, whole.en));
        let mut first = row(Page::Disk, t("Disk", "Disk"), locked(name), Words::default());
        match (app.disk.mode(Some(disk)), disk.space()) {
            (Mode::Alongside, Some(space)) => {
                let free = size(space.size);
                first.detail = t(
                    format!("{} boş yere kurulur, {} olduğu gibi kalır.", free.tr, there.tr),
                    format!(
                        "Goes into {} of free space and leaves the rest as it is: {}.",
                        free.en, there.en
                    ),
                );
            }
            _ if there.is_empty() => {
                first.detail =
                    t("Diskin tamamı silinir ve kullanılır.", "The whole disk is erased and used.");
                first.ink = Ink::Orange;
            }
            _ => {
                first.detail = t(
                    format!("Tümü silinir: {}.", there.tr),
                    format!("All of it is erased: {}.", there.en),
                );
                first.ink = Ink::Red;
            }
        }
        rows.push(first);
    }
    let (language, keyboard, zone) =
        (app.place.language(), app.place.keyboard().name(), app.place.zone());
    rows.push(row(
        Page::Place,
        t("Dil", "Language"),
        t(
            format!("{}, {} klavye", language.name, keyboard.tr),
            format!("{}, {} keyboard", language.name, keyboard.en),
        ),
        t(format!("Saat {} saatine göre", zone.city.tr), format!("Clock set to {}", zone.city.en)),
    ));
    let person = &app.person;
    let login = if person.autologin {
        t("açılışta parola sorulmaz", "no password when it starts")
    } else {
        t("açılışta parola sorulur", "asks for your password when it starts")
    };
    rows.push(row(
        Page::Person,
        t("Hesap", "Account"),
        format!("{} ({})", person.full_name.trim(), person.account).into(),
        t(
            format!("Bilgisayarın adı {}, {}", person.computer, login.tr),
            format!("The computer is called {}, {}", person.computer, login.en),
        ),
    ));
    let look = app.look.words();
    let look = if app.portrait.is_needed() {
        let picture = app.portrait.words();
        t(
            format!("{}, resmin {}", look.tr, picture.tr),
            format!("{}, your picture is {}", look.en, picture.en),
        )
    } else {
        look
    };
    rows.push(row(Page::Appearance, t("Görünüm", "Appearance"), look, Words::default()));
    let names = app.apps.names();
    let apps = match names.len() {
        0 => t("Hiçbiri", "None"),
        1..=4 => list(&names.iter().map(|n| (*n).into()).collect::<Vec<_>>()),
        n => {
            let first = names[..3].join(", ");
            t(format!("{first} ve {} uygulama daha", n - 3), format!("{first} and {} more", n - 3))
        }
    };
    let (download, _) = app.apps.sizes();
    let down = size(download);
    let when = match (names.is_empty(), app.image.is_here() && !app.net.is_online()) {
        (true, _) => Words::default(),
        (false, true) => {
            t("İlk internet bağlantısında kurulur", "Installed with the first internet connection")
        }
        (false, false) => t(format!("{} iner", down.tr), format!("{} to download", down.en)),
    };
    rows.push(row(Page::Apps, t("Uygulamalar", "Applications"), apps, when));
    rows.push(row(
        Page::Memo,
        "Memo".into(),
        app.memo.told(),
        app.memo.later(app.sign.account(app.memo.service())),
    ));
    rows.push(system(app));
    rows
}

/// Which system comes onto the disk, and from where.
fn system(app: &Installer) -> Row {
    let medium = || t("Kurulum belleğindeki sürüm", "The version on this stick");
    let (value, detail) = if !app.image.is_here() {
        (
            t("En yeni sürüm", "The newest version"),
            t("İnternetten iner", "Downloaded from the internet"),
        )
    } else {
        match &app.newer {
            Newer::Answered(Newest::Newer { bytes, .. }) if !app.medium => {
                let down = size(*bytes);
                (
                    t("İnternetteki daha yeni sürüm", "The newer version from the internet"),
                    t(
                        format!("{} iner; inmezse kurulum belleğindeki kurulur", down.tr),
                        format!(
                            "{} to download; if that fails, the one on this stick is installed",
                            down.en
                        ),
                    ),
                )
            }
            Newer::Answered(Newest::Same) => {
                (medium(), t("İnternette daha yenisi yok", "The internet has no newer one"))
            }
            Newer::Asking => (
                medium(),
                t(
                    "İnternette daha yenisi var mı diye bakılıyor",
                    "Checking whether the internet has a newer one",
                ),
            ),
            _ => (
                medium(),
                t(
                    "Daha yenisi varsa ilk güncellemeyle gelir",
                    "A newer one, if there is any, comes with the first update",
                ),
            ),
        }
    };
    // Both are at hand. On a slow line the newer one takes hours, and it comes as an update anyway.
    let link = matches!(app.newer, Newer::Answered(Newest::Newer { .. })).then(|| {
        let other = if app.medium {
            t("Yeni sürümü indir", "Download the newer one")
        } else {
            t("Kurulum belleğindekini kur", "Use the one on this stick")
        };
        ("system", other, Msg::Medium(!app.medium))
    });
    Row { link, label: t("Sistem", "System"), value, detail, ink: Ink::Text2 }
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<Msg> {
    let label = env.pick(130.0, 190.0);
    let mut lines: Vec<Node<Msg>> = Vec::new();
    for (n, r) in rows(app).into_iter().enumerate() {
        if n > 0 {
            lines.push(rule());
        }
        let mut words: Vec<Node<Msg>> =
            vec![text(r.value).size(env.pick(16.0, 18.0)).medium().lines(1).into()];
        if !r.detail.is_empty() {
            words.push(text(r.detail).size(env.pick(14.0, 15.0)).ink(r.ink).into());
        }
        let change = r.link.map(|(id, words, msg)| Node::from(link(words, msg).id(id).size(15.0)));
        lines.push(
            row![
                text(r.label).size(15.0).ink(Ink::Text2).width(label),
                column(words).gap(2.0).width(FILL),
                change.unwrap_or_else(space),
            ]
            .gap(20.0)
            .items(Align::Baseline)
            .width(FILL)
            .pad_xy(0.0, env.pick(9.0, 14.0)),
        );
    }
    let head = t("Kurmaya hazır", "Ready to install");
    let under = t(
        "Şu ana kadar diske hiçbir şey yazılmadı. Enter’ı iki saniye basılı tutunca kurulum başlar.",
        "Nothing has been written to the disk so far. The installation starts when you hold Enter for two seconds.",
    );
    let body = col![lead(env, under), column(lines).width(FILL)].gap(env.pick(10.0, 20.0));
    let held = env.held("action");
    let start =
        action(t("Basılı tut ve kur", "Hold to install"), Msg::Start).hold(HOLD).icon(Icon::Return);
    let mut foot = Foot::new(app, start).held(held);
    if held > 0.0 {
        foot = foot.word(t("Halka kapanınca başlar", "It starts when the ring closes"));
    }
    on_sheet(app, env, foot, head, false, body)
}

fn id_of(page: Page) -> &'static str {
    match page {
        Page::Disk => "change-disk",
        Page::Place => "change-place",
        Page::Appearance => "change-look",
        Page::Person => "change-person",
        Page::Apps => "change-apps",
        _ => "change-memo",
    }
}
