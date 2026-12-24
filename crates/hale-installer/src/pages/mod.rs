//! The pages, one question each.

pub mod appearance;
pub mod apps;
pub mod details;
pub mod disk;
pub mod end;
pub mod finder;
pub mod lock;
pub mod look;
pub mod memo;
pub mod network;
pub mod person;
pub mod place;
pub mod portrait;
pub mod signin;
pub mod stage;
pub mod summary;
pub mod tour;
pub mod work;

use hale_ui::prelude::*;

use crate::app::{Installer, Msg};
use stage::{Foot, open, title};

/// Where the person is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Language, keyboard, time zone.
    Place,
    /// Night, day, or by the hour.
    Appearance,
    /// Still looking at the computer; goes on by itself.
    Look,
    Network,
    Disk,
    /// Encryption.
    Lock,
    Person,
    /// The picture of the person.
    Portrait,
    Apps,
    Memo,
    /// The key or the model, when Memo needs one.
    Details,
    /// To the account of the subscription, with a second device.
    SignIn,
    /// The assistants of others; only for whoever asks for them on Memo's page.
    Others,
    Summary,
    Work,
    Done,
    Failed,
}

impl Page {
    /// What the page is about, below the line.
    #[must_use]
    pub fn name(self) -> Words {
        match self {
            Page::Place => t("Dil", "Language"),
            Page::Appearance => t("Görünüm", "Appearance"),
            Page::Look => t("Bilgisayar", "Computer"),
            Page::Network => t("İnternet", "Internet"),
            Page::Disk => t("Disk", "Disk"),
            Page::Lock => t("Şifreleme", "Encryption"),
            Page::Person => t("Sen", "You"),
            Page::Portrait => t("Resmin", "Your picture"),
            Page::Apps => t("Uygulamalar", "Applications"),
            Page::Memo | Page::Details | Page::SignIn => t("Memo", "Memo"),
            Page::Others => t("Başka yardımcılar", "Other assistants"),
            Page::Summary => t("Son bakış", "Last look"),
            Page::Work => t("Kuruluyor", "Installing"),
            Page::Done => t("Kuruldu", "Installed"),
            Page::Failed => t("Olmadı", "Didn’t work"),
        }
    }
}

/// The key that changes the look. It types nothing, so it works inside a text field as well.
pub const MOOD_KEY: u8 = 2;

/// The way on that most pages have.
#[must_use]
pub fn next(app: &Installer) -> Foot {
    Foot::new(app, action(t("Devam", "Continue"), Msg::Next))
}

/// Asks before the computer goes off.
#[must_use]
pub fn leaving(app: &Installer, env: &Env) -> Node<Msg> {
    let body = title(
        env,
        t("Bilgisayar kapansın mı?", "Shut the computer down?"),
        t(
            "Diske hiçbir şey yazılmadı. İstediğin zaman yeniden başlayabilirsin.",
            "Nothing was written to the disk. You can start again whenever you want.",
        ),
    );
    let stay = row![
        key_cap("Esc"),
        link(t("Kuruluma dön", "Back to the installation"), Msg::Leave(false)).id("stay").size(16.0)
    ]
    .gap(10.0)
    .items(Align::Center);
    let foot = Foot::plain(RingState::Idle)
        .left(stay)
        .right(action(t("Kapat", "Shut down"), Msg::Off).icon(Icon::Power));
    open(app, env, foot, body)
}

/// A setting with its value and a way to change it.
#[must_use]
pub fn setting(label: Words, value: Words, change: Node<Msg>) -> Node<Msg> {
    col![
        text(label).size(14.0).medium().ink(Ink::Text2),
        row![text(value).size(16.0).medium().lines(1).width(FILL), change]
            .gap(16.0)
            .items(Align::Baseline)
            .width(FILL),
    ]
    .gap(4.0)
    .width(FILL)
}
