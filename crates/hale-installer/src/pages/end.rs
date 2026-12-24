//! The end: it worked, or what now.

use hale_ui::prelude::*;

use super::Page;
use super::stage::{Foot, on_sheet, open, title};
use crate::app::{Installer, Msg as All};
use crate::world::Refusal;

#[derive(Clone)]
pub enum Msg {
    Restart,
    /// Look at the disks again and go back to the summary; without a person the plan runs again.
    Again,
    Save,
    Saved(Result<String, Refusal>),
}

#[derive(Default)]
pub struct State {
    restarting: bool,
    saving: bool,
    saved: Option<Result<String, Refusal>>,
}

pub fn update(app: &mut Installer, msg: Msg, cx: &mut Cx<All>) {
    match msg {
        Msg::Restart => {
            app.end.restarting = true;
            app.update(All::Restart, cx);
        }
        Msg::Again => {
            app.end = State::default();
            if app.is_unattended() {
                return app.fetch_plan(cx);
            }
            app.resume(Page::Summary, cx);
        }
        Msg::Save if app.end.saving => {}
        Msg::Save => {
            app.end.saving = true;
            app.end.saved = None;
            app.ask(cx, All::End(Msg::Saved(Err(Refusal::Other))), |world| {
                All::End(Msg::Saved(world.save_log()))
            });
        }
        Msg::Saved(answer) => {
            app.end.saving = false;
            app.end.saved = Some(answer);
        }
    }
}

/// What the engine added to its usual last sentence: applications that come later, or how Windows
/// starts from now on.
fn more_than_usual(said: &Words) -> Words {
    let usual = hale_install::messages::finished();
    let rest = |all: &str, usual: &str| all.strip_prefix(usual).unwrap_or(all).trim().to_owned();
    t(rest(&said.tr, &usual.tr), rest(&said.en, &usual.en))
}

#[must_use]
pub fn done(app: &Installer, env: &Env) -> Node<All> {
    let name = app.person.full_name.split_whitespace().next().unwrap_or_default().to_owned();
    let mut body = Vec::new();
    body.extend(app.portrait.in_a_ring(env.pick(112.0, 168.0), env).filter(|_| !name.is_empty()));
    let head = if name.is_empty() {
        t("Hale kuruldu", "Hale is installed")
    } else {
        t(format!("Hazır, {name}"), format!("All set, {name}"))
    };
    body.push(title(
        env,
        head,
        t(
            "Bilgisayarı yeniden başlat. Ekran kararınca kurulum belleğini çıkar; takılı kalırsa bu kurulum yeniden açılır.",
            "Restart the computer. When the screen goes dark, take out the installation stick; if it stays in, this installation opens again.",
        ),
    ));
    let more = more_than_usual(&app.work.said);
    if !more.is_empty() {
        body.push(text(more).size(15.0).ink(Ink::Text2).center().width(FILL));
    }
    let foot = if app.end.restarting {
        Foot::plain(RingState::Working).word(t("Yeniden başlatılıyor", "Restarting"))
    } else {
        Foot::plain(RingState::Idle).right(
            action(t("Yeniden başlat", "Restart"), All::End(Msg::Restart)).icon(Icon::Restart),
        )
    };
    let body = column(body).gap(env.pick(24.0, 36.0)).items(Align::Center);
    open(app, env, foot, body)
}

#[must_use]
pub fn failed(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.end;
    let mut body: Vec<Node<All>> = vec![
        text(app.work.said.clone()).size(18.0).into(),
        text(t(
            "Yeniden deneyebilirsin; cevapların duruyor. Yine olmazsa kaydı bir USB belleğe yaz, içinde ne olduğu adım adım yazar.",
            "You can try again; your answers are still there. If it fails once more, save the log to a USB stick: it tells step by step what happened.",
        ))
        .size(16.0)
        .ink(Ink::Text2)
        .into(),
    ];
    body.extend(match &state.saved {
        None => None,
        Some(Ok(stick)) => Some(note(
            Tone::Good,
            t("Kayıt yazıldı.", "The log is saved."),
            t(
                format!("{stick} üzerinde hale-install.log adıyla duruyor."),
                format!("It is on {stick} as hale-install.log."),
            ),
        )),
        Some(Err(Refusal::NoStick)) => Some(note(
            Tone::Care,
            t("Yazılabilecek bir USB bellek bulunamadı.", "No USB stick to write to was found."),
            t(
                "Kurulum belleğinin yanına bir tane daha tak ve yeniden dene.",
                "Plug in another one beside the installation stick and try again.",
            ),
        )),
        Some(Err(_)) => Some(note(
            Tone::Bad,
            t("Kayıt yazılamadı.", "The log was not saved."),
            t(
                "Bellek dolu ya da yazmaya kapalı olabilir. Başka bir bellek dene.",
                "The stick may be full or read-only. Try another one.",
            ),
        )),
    });
    let save = if state.saving {
        t("Kayıt yazılıyor", "Saving the log")
    } else {
        t("Kaydı USB belleğe yaz", "Save the log to a USB stick")
    };
    let restart = link(t("Yeniden başlat", "Restart"), All::End(Msg::Restart)).id("restart");
    let foot = Foot::plain(RingState::Failed)
        .left(restart.size(16.0))
        .right(link(save, All::End(Msg::Save)).id("save").enabled(!state.saving).size(16.0))
        .right(action(t("Yeniden dene", "Try again"), All::End(Msg::Again)));
    let head = t("Kurulum tamamlanmadı", "The installation did not finish");
    on_sheet(app, env, foot, head, false, column(body).gap(env.pick(18.0, 26.0)))
}
