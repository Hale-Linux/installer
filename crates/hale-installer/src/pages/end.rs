//! The end: it worked, or what now.

use hale_ui::prelude::*;

use super::{Page, question, quiet};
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
    let mut body = vec![
        heading(t("Hale kuruldu", "Hale is installed")).size(env.pick(62.0, 92.0)).into(),
        text(t(
            "Bilgisayarı yeniden başlat. Ekran kararınca kurulum belleğini ya da diskini çıkar; takılı kalırsa bu kurulum yeniden açılır.",
            "Restart the computer. When the screen goes dark, take out the installation stick or disc; if it stays in, this installation opens again.",
        ))
        .size(18.0)
        .ink(Ink::Text2)
        .max_width(env.pick(640.0, 760.0)),
    ];
    let more = more_than_usual(&app.work.said);
    if !more.is_empty() {
        body.push(
            note(Tone::Plain, more, Words::default())
                .max_width(env.pick(640.0, 760.0)),
        );
    }
    let line = if app.end.restarting {
        horizon(RingState::Working).word(t("Yeniden başlatıyor", "Restarting"))
    } else {
        horizon(RingState::Idle).right(
            action(t("Yeniden başlat", "Restart"), All::End(Msg::Restart)).icon(Icon::Restart),
        )
    };
    let ring = env.pick(120.0, 200.0);
    page(column(body).gap(env.pick(26.0, 40.0)).pad_each(0.0, env.pick(40.0, 80.0), 0.0, 0.0))
        .title(t("Hale kurulumu", "Installing Hale"))
        .horizon(line.ring_size(ring))
        .into()
}

#[must_use]
pub fn failed(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.end;
    let mut body = vec![question(
        env,
        t("Kurulum tamamlanmadı", "The installation did not finish"),
        Words::default(),
    )];
    body.push(text(app.work.said.clone()).size(18.0).max_width(env.pick(760.0, 900.0)));
    body.push(
        text(t(
            "Yeniden deneyebilirsin; cevapların duruyor. Yine olmazsa kaydı bir USB belleğe yaz, içinde ne olduğu adım adım yazar.",
            "You can try again; your answers are still there. If it fails once more, save the log to a USB stick: it tells step by step what happened.",
        ))
        .size(16.0)
        .ink(Ink::Text2)
        .max_width(env.pick(760.0, 900.0)),
    );
    body.push(match &state.saved {
        Some(Ok(stick)) => note(
            Tone::Good,
            t("Kayıt yazıldı.", "The log is saved."),
            t(
                format!("{stick} üzerinde hale-install.log adıyla duruyor."),
                format!("It is on {stick} as hale-install.log."),
            ),
        ),
        Some(Err(Refusal::NoStick)) => note(
            Tone::Care,
            t("Yazılabilecek bir USB bellek bulunamadı.", "No USB stick to write to was found."),
            t(
                "Kurulum belleğinin yanına bir tane daha tak ve yeniden dene.",
                "Plug in another one beside the installation stick and try again.",
            ),
        ),
        Some(Err(_)) => note(
            Tone::Bad,
            t("Kayıt yazılamadı.", "The log was not saved."),
            t(
                "Bellek dolu ya da yazmaya kapalı olabilir. Başka bir bellek dene.",
                "The stick may be full or read-only. Try another one.",
            ),
        ),
        None => space(),
    });
    let save = if state.saving {
        t("Kayıt yazılıyor", "Saving the log")
    } else {
        t("Kaydı USB belleğe yaz", "Save the log to a USB stick")
    };
    page(column(body).gap(env.pick(22.0, 32.0)))
        .title(t("Hale kurulumu", "Installing Hale"))
        .horizon(
            horizon(RingState::Failed)
                .ring_size(env.pick(48.0, 64.0))
                .right(quiet(
                    link(t("Yeniden başlat", "Restart"), All::End(Msg::Restart)).id("restart"),
                ))
                .right(quiet(link(save, All::End(Msg::Save)).id("save").enabled(!state.saving)))
                .right(action(t("Yeniden dene", "Try again"), All::End(Msg::Again))),
        )
        .into()
}
