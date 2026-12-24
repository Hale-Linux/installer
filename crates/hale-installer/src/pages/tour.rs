//! While the system goes onto the disk there is time: what is worth knowing on the first day, slowly,
//! one thing after the other.

use hale_ui::prelude::*;
use hale_ui::tokens::MOTION_SLOW;

use crate::app::Msg;

/// How long one thing stays, in milliseconds.
const STAY: f64 = 14_000.0;

struct Card {
    head: Words,
    words: Words,
    keys: &'static [&'static str],
}

fn cards() -> [Card; 7] {
    [
        Card {
            head: t("Her şey tek satırdan", "Everything from one line"),
            words: t(
                "Bu tuşa bas ve yaz: uygulama, dosya, ayar ya da Memo’ya bir soru. Klavyende üzerinde Windows işareti olabilir.",
                "Press this key and type: an application, a file, a setting or a question for Memo. On your keyboard it may carry the Windows sign.",
            ),
            keys: &["Meta"],
        },
        Card {
            head: t("Memo hep yanında", "Memo is always beside you"),
            words: t(
                "Bu tuşlar ekranın kenarında bir sohbet açar. Yaptığın işi bırakmadan sorabilirsin.",
                "These keys open a chat at the edge of the screen. Ask without leaving what you are doing.",
            ),
            keys: &["Meta", "M"],
        },
        Card {
            head: t("Beğendiğin gibi olsun", "Make it look like yours"),
            words: t(
                "Memo’ya nasıl bir masaüstü istediğini anlat ya da beğendiğin bir ekran görüntüsünü ver. Renkleri, duvar kağıdını ve satırı ona göre değiştirir; istersen hepsi geri gelir.",
                "Tell Memo what kind of desktop you want, or give it a screenshot you like. It changes colours, wallpaper and the line to match, and all of it can be undone.",
            ),
            keys: &[],
        },
        Card {
            head: t("Önemli işler sana sorulur", "Important things ask you first"),
            words: t(
                "Memo uygulama kurar, sesi ve ekranı ayarlar. Güvenliği ilgilendiren işler için Enter’ı basılı tutman, geri alınamayanlar için parolan gerekir.",
                "Memo installs applications and sets sound and display by itself. For anything about security you hold Enter, and what cannot be undone needs your password.",
            ),
            keys: &[],
        },
        Card {
            head: t("Ne olduysa akışta", "Activity shows what happened"),
            words: t(
                "Sistemin ve Memo’nun yaptıkları orada sırayla durur. Çoğunu oradan geri alabilirsin.",
                "What the system and Memo did is listed there in order. Most of it can be undone from there.",
            ),
            keys: &["Meta", "A"],
        },
        Card {
            head: t("Gerçek onay ekranı", "The real approval screen"),
            words: t(
                "Bir istek beklerken bu tuşlar gerçek onay ekranını açar. Hiçbir uygulama onun yerine geçemez.",
                "When a request is waiting, these keys open the real approval screen. No application can take its place.",
            ),
            keys: &["Ctrl", "Alt", "Shift", "Esc"],
        },
        Card {
            head: t("Güncellemeler seni bekletmez", "Updates do not keep you waiting"),
            words: t(
                "Yeni sürüm sen çalışırken hazırlanır, yeniden başlatınca devreye girer. Bir şey ters giderse açılışta öncekine dönersin.",
                "The new version is prepared while you work and used after a restart. If something is wrong, you go back to the one before.",
            ),
            keys: &[],
        },
    ]
}

/// The card that is on since `begin`, in the middle of what is around it.
#[must_use]
pub fn view(begin: f64, env: &Env) -> Node<Msg> {
    let since = (env.now - begin).max(0.0);
    let (turn, at) = ((since / STAY) as usize, since % STAY);
    let fade = f64::from(MOTION_SLOW);
    env.again_in(STAY - at + 1.0);
    // In and out, so that nothing jumps while somebody reads.
    let seen = if env.still { 1.0 } else { (at / fade).min((STAY - at) / fade).clamp(0.0, 1.0) };
    if seen < 1.0 {
        env.again_in(16.0);
    } else if !env.still {
        env.again_in(STAY - fade - at + 1.0);
    }
    let mut all = cards();
    let count = all.len();
    let Card { head, words, keys } = std::mem::replace(&mut all[turn % count], empty());
    let mut parts: Vec<Node<Msg>> = vec![
        text(head).size(env.pick(18.0, 22.0)).strong().center().width(FILL),
        text(words).size(16.0).ink(Ink::Text2).center().width(FILL),
    ];
    if !keys.is_empty() {
        let caps = keys.iter().map(|k| Node::from(key_cap(*k)));
        parts.push(row(caps).gap(8.0).align(Align::Center));
    }
    // As high as the longest one, so that what is above stays where it is.
    column(parts).gap(10.0).width(FILL).height(env.pick(168.0, 180.0)).opacity(seen as f32)
}

fn empty() -> Card {
    Card { head: Words::default(), words: Words::default(), keys: &[] }
}
