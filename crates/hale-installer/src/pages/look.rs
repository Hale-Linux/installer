//! A moment of patience: the computer is being looked at.

use hale_ui::prelude::*;

use super::stage::{Foot, back, open, title};
use crate::app::{Installer, Msg, Seen};

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<Msg> {
    let failed = matches!(app.seen, Seen::Failed);
    let (asked, under) = if app.is_unattended() {
        (
            t("Hazırlanan plan bekleniyor", "Waiting for the prepared plan"),
            t(
                "Bu bilgisayar için bir kurulum planı verilmiş; gelince kurulum kendiliğinden başlar. Geri dönersen her şeyi kendin seçersin.",
                "A plan was given for this computer, and the installation starts by itself when it arrives. Go back to choose everything yourself.",
            ),
        )
    } else if failed {
        (
            t("Bilgisayara bakılamadı", "The computer could not be looked at"),
            t(
                "Diskler ve bağlantı okunamadı. Hiçbir şey değişmedi. Yeniden dene; yine olmazsa bilgisayarı yeniden başlat.",
                "The disks and the connection could not be read. Nothing was changed. Try again, and if that does not help, restart the computer.",
            ),
        )
    } else {
        (
            t("Bilgisayarına bakılıyor", "Looking at your computer"),
            t(
                "Diskler, internet bağlantısı ve üzerindeki sistemler. Birkaç saniye sürer, hiçbir şey değişmez.",
                "The disks, the connection and the systems on it. This takes a few seconds and changes nothing.",
            ),
        )
    };
    let mut parts = Vec::new();
    if !failed {
        parts.push(Node::from(ring(RingState::Working).size(44.0)).align(Align::Center));
    }
    parts.push(title(env, asked, under));
    let mut foot = if failed { Foot::plain(RingState::Failed) } else { Foot::beside(app) };
    foot = foot.left(back());
    if failed {
        foot = foot.right(action(t("Yeniden dene", "Try again"), Msg::Look));
    }
    open(app, env, foot, column(parts).gap(28.0))
}
