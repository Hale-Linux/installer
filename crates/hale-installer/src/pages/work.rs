//! The ring closes while the system goes onto the disk.

use hale_ui::icon;
use hale_ui::lang::{bytes, percent, rate};
use hale_ui::prelude::*;

use super::stage::{Foot, on_sheet, open};
use super::{Page, tour};
use crate::app::{Installer, Msg as All};
use crate::pace::Pace;
use crate::world::{Line, News};

#[derive(Clone)]
pub enum Msg {
    News(News),
    /// Shows or hides what was done so far.
    Details,
    /// The engine of Memo can come later.
    Skip,
}

#[derive(Default)]
pub struct State {
    /// The latest news.
    line: Line,
    pace: Pace,
    begin: f64,
    /// The medium carries the system: nothing is downloaded for it.
    pub here: bool,
    /// Something was written to the disk already, as far as anybody can tell.
    pub touched: bool,
    /// What the engine said last about how it ended.
    pub said: Words,
    failed: bool,
    /// Each step with the last sentence about it.
    steps: Vec<(String, Words)>,
    pub details: bool,
    skipped: bool,
}

impl State {
    #[must_use]
    pub fn new(now: f64, here: bool) -> Self {
        Self { begin: now, here, ..Self::default() }
    }

    /// Takes in the news; at the end it says where to go.
    pub fn update(&mut self, msg: Msg, cx: &mut Cx<All>) -> Option<Page> {
        let news = match msg {
            Msg::News(news) => news,
            Msg::Details => {
                self.details = !self.details;
                cx.unfocus();
                return None;
            }
            // Asked for by the page itself, which knows the world.
            Msg::Skip => {
                self.skipped = true;
                cx.unfocus();
                return None;
            }
        };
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
                match self.steps.last_mut() {
                    Some((step, said)) if *step == line.step => *said = text.clone(),
                    _ => self.steps.push((line.step.clone(), text.clone())),
                }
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

    /// The engine said itself that it did not come as far as the system.
    #[must_use]
    pub fn failed_early(&self) -> bool {
        self.failed && ["partition", "format"].contains(&self.line.step.as_str())
    }

    /// What is done now can wait until the desktop is there.
    #[must_use]
    pub fn can_skip(&self) -> bool {
        self.line.step == "engine" && !self.skipped
    }

    /// The step in words. Nothing comes over the network when the medium has the system.
    /// How far the work came.
    #[must_use]
    pub fn reached(&self) -> f32 {
        self.line.overall
    }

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

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.work;
    let mut foot = Foot::plain(RingState::Progress(state.line.overall))
        .word(t("Bilgisayar açık kalsın", "Keep the computer on"));
    let words = if state.details {
        t("Ayrıntıları gizle", "Hide details")
    } else {
        t("Ayrıntılar", "Details")
    };
    foot = foot.left(link(words, All::Work(Msg::Details)).id("details").size(16.0));
    if state.can_skip() {
        let words = t("Bunu sonraya bırak", "Leave this for later");
        foot = foot.right(link(words, All::Work(Msg::Skip)).id("skip").size(16.0));
    }
    if state.details { details(app, env, foot) } else { plain(app, env, foot) }
}

fn plain(app: &Installer, env: &Env, foot: Foot) -> Node<All> {
    let state = &app.work;
    let body = col![
        heading(percent(state.line.overall)).size(env.pick(92.0, 128.0)).figures(),
        col![
            text(state.step()).size(env.pick(18.0, 22.0)).medium().center().width(FILL),
            text(state.pace.words()).size(16.0).figures().ink(Ink::Text2),
        ]
        .gap(4.0)
        .items(Align::Center)
        .width(FILL),
        tour::view(state.begin, env).pad_each(0.0, env.pick(28.0, 48.0), 0.0, 0.0),
    ]
    .gap(env.pick(6.0, 12.0))
    .items(Align::Center);
    open(app, env, foot, body)
}

/// For whoever wants to know: every step so far, and the numbers of the one that is under way.
fn details(app: &Installer, env: &Env, foot: Foot) -> Node<All> {
    let state = &app.work;
    let figure = |words: Words| Node::from(text(words).size(15.0).figures().ink(Ink::Text2));
    let mut lines: Vec<Node<All>> = Vec::new();
    let last = state.steps.len().saturating_sub(1);
    for (n, (_, said)) in state.steps.iter().enumerate() {
        let mark: Node<All> = if n == last {
            ring(RingState::Working).size(18.0).into()
        } else {
            icon(Icon::Check, 18.0, 1.5, Ink::Accent)
        };
        let words = if n == last { state.step() } else { said.clone() };
        lines.push(
            row![mark, text(words).size(16.0).width(FILL)]
                .gap(14.0)
                .items(Align::Center)
                .width(FILL),
        );
    }
    let line = &state.line;
    let mut figures = vec![figure(state.pace.words())];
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
    let head = t("Hale kuruluyor", "Installing Hale");
    let percent = heading(percent(line.overall)).size(32.0).figures();
    let body = col![
        row![percent, row(figures).gap(28.0)].gap(28.0).items(Align::Baseline),
        rule(),
        column(lines).gap(env.pick(10.0, 14.0)).width(FILL),
    ]
    .gap(env.pick(16.0, 24.0));
    on_sheet(app, env, foot, head, false, body)
}
