//! The ring closes while the system goes onto the disk.

use hale_ui::lang::{bytes, percent, rate};
use hale_ui::prelude::*;

use super::Page;
use crate::app::{Installer, Msg as All};
use crate::pace::Pace;
use crate::world::{Line, News};

#[derive(Clone)]
pub enum Msg {
    News(News),
}

#[derive(Default)]
pub struct State {
    /// The latest news.
    line: Line,
    pace: Pace,
    begin: f64,
    /// The medium carries the system: nothing is downloaded for it.
    here: bool,
    /// Something was written to the disk already, as far as anybody can tell.
    pub touched: bool,
    /// What the engine said last about how it ended.
    pub said: Words,
    failed: bool,
}

impl State {
    #[must_use]
    pub fn new(now: f64, here: bool) -> Self {
        Self { begin: now, here, ..Self::default() }
    }

    /// Takes in the news; at the end it says where to go.
    pub fn update(&mut self, msg: Msg, cx: &mut Cx<All>) -> Option<Page> {
        let Msg::News(news) = msg;
        match news {
            News::Line(line) => {
                self.pace.tell(cx.now(), line.eta);
                self.failed = line.state == "failed";
                if self.failed || (line.step == "finish" && line.state == "done") {
                    self.said = line.text.clone();
                }
                self.touched |= !self.failed && (line.step != "partition" || line.state != "start");
                let before = self.line.overall;
                let words = (!line.text.is_empty()).then(|| line.text.clone());
                let text = words.unwrap_or_else(|| self.line.text.clone());
                self.line = Line { overall: line.overall.clamp(before, 1.0), text, ..line };
                None
            }
            News::Ended(Some(0)) if !self.failed => Some(Page::Done),
            News::Ended(code) => {
                if !self.failed {
                    eprintln!("the engine ended with {code:?} and gave no reason");
                    self.said = self.nobody_knows();
                }
                Some(Page::Failed)
            }
        }
    }

    /// The engine is gone without a word.
    fn nobody_knows(&self) -> Words {
        if self.touched {
            t(
                "Kurulum programı yarıda durdu. Diske yazılmaya başlanmıştı; kurulan yer yarım, eski içeriği silinmiş olabilir.",
                "The program stopped halfway. It had begun to write: what it installed is not complete, and what was there may be erased.",
            )
        } else {
            t(
                "Kurulum programı başlayamadı. Diske hiçbir şey yazılmadı.",
                "The program could not start. Nothing was written to the disk.",
            )
        }
    }

    /// The step in words. Nothing comes over the network when the medium has the system.
    fn step(&self) -> Words {
        if self.here
            && self.line.step == "system"
            && self.line.total > 0
            && self.line.bytes < self.line.total
        {
            return t("Sistem diske yazılıyor", "Writing the system to the disk");
        }
        if self.line.text.is_empty() { t("Başlıyor", "Starting") } else { self.line.text.clone() }
    }
}

/// What is worth knowing on the first day, one after the other.
fn tips() -> [(Words, Words); 4] {
    [
        (
            t("Meta tuşuna bas ve yaz", "Press the Meta key and type"),
            t(
                "Uygulama, dosya, ayar ya da Memo’ya bir soru: hepsi aynı satırdan. Klavyende bu tuşta Windows işareti olabilir.",
                "An application, a file, a setting or a question for Memo: all from the same line. On your keyboard this key may carry the Windows sign.",
            ),
        ),
        (
            t("Ctrl+Alt+Shift+Esc yalnız sana ait", "Ctrl+Alt+Shift+Esc belongs to you alone"),
            t(
                "Önemli bir iş onayını beklerken bu tuşlar gerçek onay ekranını açar. Hiçbir uygulama onun yerine geçemez.",
                "When something important waits for you, these keys open the real approval screen. No application can take its place.",
            ),
        ),
        (
            t("Akış olan biteni gösterir", "Activity shows what happened"),
            t(
                "Sistemin ve Memo’nun yaptıkları orada sırayla durur; çoğunu oradan geri alabilirsin.",
                "What the system and Memo did is listed there in order, and most of it can be undone from there.",
            ),
        ),
        (
            t("Güncellemeler seni bekletmez", "Updates do not keep you waiting"),
            t(
                "Yeni sürüm sen çalışırken hazırlanır, yeniden başlatınca devreye girer. Bir şey ters giderse açılışta öncekine dönersin.",
                "The new version is prepared while you work and used after a restart. If something is wrong, you go back to the one before.",
            ),
        ),
    ]
}

/// How long a tip stays, in milliseconds.
const TIP: f64 = 14_000.0;

fn tip(state: &State, env: &Env) -> Node<All> {
    let all = tips();
    let since = (env.now - state.begin).max(0.0);
    let (turn, at) = ((since / TIP) as usize % all.len(), since % TIP);
    env.again_in(TIP - at + 1.0);
    let fade = f64::from(hale_ui::tokens::MOTION_SLOW);
    // In and out, so that nothing jumps while somebody reads.
    let seen = if env.still { 1.0 } else { (at / fade).min((TIP - at) / fade).clamp(0.0, 1.0) };
    if seen < 1.0 {
        env.again_in(16.0);
    } else if !env.still {
        env.again_in(TIP - fade - at + 1.0);
    }
    let (title, words) = all[turn].clone();
    col![text(title).size(16.0).strong(), text(words).size(16.0).ink(Ink::Text2)]
        .gap(4.0)
        .max_width(env.pick(560.0, 680.0))
        .opacity(seen as f32)
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.work;
    let line = &state.line;
    let part = env.ease("part", 0.0, line.overall, hale_ui::tokens::MOTION_SLOW);
    let mut figures: Vec<Node<All>> = Vec::new();
    let figure = |words: Words| Node::from(text(words).size(16.0).figures().ink(Ink::Text2));
    if line.total > 0 {
        let (done, total) = (bytes(line.bytes.min(line.total)), bytes(line.total));
        figures.push(figure(t(
            format!("{} / {}", done.tr, total.tr),
            format!("{} / {}", done.en, total.en),
        )));
    }
    if line.rate > 0 {
        figures.push(figure(rate(line.rate)));
    }
    figures.push(figure(state.pace.words()));
    let body = col![
        heading(t("Hale kuruluyor", "Installing Hale")).size(env.pick(44.0, 62.0)),
        col![text(state.step()).size(18.0).medium(), row(figures).gap(28.0)].gap(6.0),
        tip(state, env),
    ]
    .gap(env.pick(26.0, 44.0));
    let ring = env.pick(200.0, 320.0);
    let whole = page(body).title(t("Hale kurulumu", "Installing Hale")).horizon(
        horizon(RingState::Progress(part))
            .word(t("Kuruyor", "Working"))
            .detail(t("Bilgisayarı kapatma", "Do not switch the computer off"))
            .ring_size(ring),
    );
    let inside = stack([heading(percent(line.overall))
        .size(env.pick(44.0, 62.0))
        .at(Align::Center, Align::Center)]);
    let inside = row([inside.width(ring).height(ring)]).pad_each(
        env.margin(),
        0.0,
        0.0,
        env.pick(36.0, 72.0),
    );
    stack![whole, inside.at(Align::Start, Align::End)].fill()
}
