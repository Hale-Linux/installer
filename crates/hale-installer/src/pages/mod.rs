//! The pages, one question each.

pub mod apps;
pub mod disk;
pub mod end;
pub mod finder;
pub mod lock;
pub mod look;
pub mod memo;
pub mod network;
pub mod person;
pub mod place;
pub mod summary;
pub mod work;

use hale_ui::prelude::*;
use hale_ui::{Id, tokens::MOTION_SLOW};

use crate::app::{Installer, Msg};
use crate::words;

/// Where the person is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Language, keyboard, time zone.
    Place,
    /// Still looking at the computer; goes on by itself.
    Look,
    Network,
    Disk,
    /// Encryption.
    Lock,
    Person,
    Apps,
    Memo,
    /// The key or the model, when Memo needs one.
    Details,
    /// The assistants of others; only for whoever asks for them on Memo's page.
    Others,
    Summary,
    Work,
    Done,
    Failed,
}

impl Page {
    /// What the page is about, next to the ring.
    #[must_use]
    pub fn name(self) -> Words {
        match self {
            Page::Place => t("Dil ve klavye", "Language and keyboard"),
            Page::Look => t("Bilgisayara bakıyor", "Looking at the computer"),
            Page::Network => t("İnternet", "Internet"),
            Page::Disk => t("Disk", "Disk"),
            Page::Lock => t("Şifreleme", "Encryption"),
            Page::Person => t("Sen", "You"),
            Page::Apps => t("Uygulamalar", "Applications"),
            Page::Memo | Page::Details => t("Memo", "Memo"),
            Page::Others => t("Başka yardımcılar", "Other assistants"),
            Page::Summary => t("Özet", "Summary"),
            Page::Work => t("Kuruyor", "Installing"),
            Page::Done => t("Kuruldu", "Installed"),
            Page::Failed => t("Olmadı", "Didn’t work"),
        }
    }
}

/// The key that changes the look. It types nothing, so it works inside a text field as well.
pub const MOOD_KEY: u8 = 2;

/// What all pages begin with: the name of the program, the keys that count here, and in the same
/// corner of every page the way to the other look.
#[must_use]
pub fn blank(env: &Env, keys: Vec<Node<Msg>>, body: Node<Msg>) -> hale_ui::Page<Msg> {
    let mut page = page(body).title(t("Hale kurulumu", "Hale installer"));
    for key in keys {
        page = page.top(key);
    }
    let other = if env.mood == Mood::Day {
        t("koyu görünüm", "dark look")
    } else {
        t("açık görünüm", "light look")
    };
    let switch = link(other, Msg::Mood).id("mood").size(14.0);
    page.top(row![key_cap(format!("F{MOOD_KEY}")), switch].gap(8.0).items(Align::Center))
}

/// What is wrong with a password. Where something is wrong the field no longer says that Caps Lock
/// is on, and just then it is worth knowing.
#[must_use]
pub fn wrong(env: &Env, words: Words) -> Words {
    if words.is_empty() || !env.caps {
        return words;
    }
    t(format!("{} Caps Lock açık.", words.tr), format!("{} Caps Lock is on.", words.en))
}

/// A key and what it does.
#[must_use]
pub fn hint(key: &'static str, words: Words) -> Node<Msg> {
    row![key_cap(key), text(words).size(14.0).ink(Ink::Text2)].gap(8.0).items(Align::Center)
}

/// The question of a page, with a quiet sentence below.
#[must_use]
pub fn question(env: &Env, title: Words, under: Words) -> Node<Msg> {
    let head = heading(title).size(env.pick(32.0, 44.0));
    if under.is_empty() {
        return head.into();
    }
    col![head, text(under).size(env.pick(16.0, 18.0)).ink(Ink::Text2)]
        .gap(env.pick(6.0, 10.0))
        .max_width(env.pick(760.0, 980.0))
}

/// A page with everything that is the same on all of them. `action` stands at the end of the line.
#[must_use]
pub fn frame(
    app: &Installer,
    env: &Env,
    body: Node<Msg>,
    links: Vec<Node<Msg>>,
    action: Node<Msg>,
) -> Node<Msg> {
    let (number, of) = app.number();
    let mut line = horizon(RingState::Progress((number - 1) as f32 / of as f32))
        .word(app.page.name())
        .detail(words::step(number, of));
    match app.page {
        // The open list has its own way back.
        Page::Place if app.place.open.is_some() => {}
        Page::Place => {
            line = line
                .right(quiet(link(t("Bilgisayarı kapat", "Shut down"), Msg::Leave(true)).id("off")))
        }
        _ => line = line.right(quiet(link(t("Geri", "Back"), Msg::Back).id("back"))),
    }
    for link in links {
        line = line.right(link);
    }
    let up = env.ease(Id::new(&format!("visit {}", app.visit)), 0.0, 1.0, MOTION_SLOW);
    let body = body.fill().opacity(up).shift(0.0, (1.0 - up) * 12.0);
    blank(env, hints(app), body).horizon(line.right(action)).into()
}

/// A link on the horizon line, as high as the words in the action beside it.
#[must_use]
pub fn quiet(link: impl Into<Node<Msg>>) -> Node<Msg> {
    link.into().pad_each(0.0, 0.0, 0.0, 10.0)
}

/// Which keys do what: nobody has to have a mouse.
fn hints(app: &Installer) -> Vec<Node<Msg>> {
    if app.page == Page::Place {
        vec![
            hint("Tab", t("ilerle", "move on")),
            row![key_cap("↑"), key_cap("↓"), text(t("seç", "choose")).size(14.0).ink(Ink::Text2)]
                .gap(8.0)
                .items(Align::Center),
            hint("Enter", t("devam", "continue")),
        ]
    } else {
        vec![hint("Esc", t("geri", "back"))]
    }
}

/// Asks before the computer goes off.
#[must_use]
pub fn leaving(env: &Env) -> Node<Msg> {
    let body = question(
        env,
        t("Bilgisayar kapansın mı?", "Shut the computer down?"),
        t(
            "Diske hiçbir şey yazılmadı. İstediğin zaman yeniden başlayabilirsin.",
            "Nothing was written to the disk. You can start again whenever you want.",
        ),
    );
    blank(env, Vec::new(), body)
        .horizon(
            horizon(RingState::Waiting)
                .right(quiet(
                    link(t("Kuruluma dön", "Back to the installation"), Msg::Leave(false))
                        .id("stay"),
                ))
                .right(action(t("Kapat", "Shut down"), Msg::Off).icon(Icon::Power)),
        )
        .into()
}

/// A setting with its value and a way to change it.
#[must_use]
pub fn setting(label: Words, value: Words, change: Node<Msg>) -> Node<Msg> {
    col![
        text(label).size(14.0).medium().ink(Ink::Text2),
        row![text(value).size(18.0).medium().lines(1).width(FILL), change]
            .gap(16.0)
            .items(Align::Baseline)
            .width(FILL),
    ]
    .gap(4.0)
    .width(FILL)
}
