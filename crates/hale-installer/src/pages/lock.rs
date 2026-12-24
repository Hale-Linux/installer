//! Should the disk be encrypted?

use hale_install::check;
use hale_ui::prelude::*;

use super::stage::{lead, on_sheet};
use crate::app::{Installer, Msg as All};
use crate::machine::Machine;
use crate::plan;

#[derive(Clone)]
pub enum Msg {
    /// The row of the answer: no, or yes.
    Answer(usize),
    First(Secret),
    Again(Secret),
    Reveal,
}

#[derive(Default)]
pub struct State {
    pub on: bool,
    pub first: Secret,
    again: Secret,
    shown: bool,
    /// Errors are only said once the person thinks to be done.
    judged: bool,
    /// It has a battery, so it leaves the house.
    portable: bool,
}

impl State {
    pub fn found(&mut self, machine: &Machine) {
        self.portable = machine.battery;
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Answer(row) => self.on = row == 1,
            Msg::First(secret) => self.first = secret,
            Msg::Again(secret) => self.again = secret,
            Msg::Reveal => self.shown = !self.shown,
        }
        self.judged = false;
    }

    /// Whoever carries the computer around is asked; the others find it beside the disk.
    #[must_use]
    pub fn is_needed(&self) -> bool {
        self.portable
    }

    fn differ(&self) -> bool {
        self.first != self.again
    }
}

/// What is wrong with the password, in the words of the engine.
fn trouble(app: &Installer) -> Words {
    let found: Vec<check::Problem> = plan::problems(app);
    let first = found.into_iter().find(|p| p.field == "disk.passphrase");
    first.map(|p| t(p.text.tr, p.text.en)).unwrap_or_default()
}

pub fn refuse(app: &mut Installer) -> Option<&'static str> {
    if !app.lock.on {
        return None;
    }
    if !trouble(app).is_empty() {
        app.lock.judged = !app.lock.first.is_empty();
        return Some("first");
    }
    if app.lock.differ() {
        app.lock.judged = !app.lock.again.is_empty();
        return Some("again");
    }
    None
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.lock;
    let advice = if state.portable {
        t(
            "Taşıdığın bir bilgisayar için önerilir.",
            "Recommended for a computer you carry with you.",
        )
    } else {
        t(
            "Evden çıkmayan bir bilgisayarda şart değil.",
            "Not essential for a computer that stays at home.",
        )
    };
    let answers = vec![
        item(t("Hayır, şifrelenmesin", "No, leave it unencrypted")).detail(t(
            "Bilgisayar çalınırsa içindeki dosyalar okunabilir.",
            "If the computer is stolen, the files in it can be read.",
        )),
        item(t("Evet, diski şifrele", "Yes, encrypt it")).detail(t(
            "Dosyaları parolayı bilmeyen açamaz. Bilgisayar her açılışta bir parola daha sorar.",
            "Nobody opens the files without the password. The computer asks for it at every start.",
        )),
    ];
    let mut body = vec![
        lead(env, advice),
        choice("lock", answers, Some(usize::from(state.on)), |row| All::Lock(Msg::Answer(row)))
            .autofocus(),
    ];
    if state.on {
        body.push(fields(app, env));
        body.push(note(
            Tone::Care,
            t("Bu parolayı unutursan dosyaların kaybolur.", "If you forget this password, your files are lost."),
            t(
                "Onları ne sen açabilirsin ne biz ne de bir servis; arka kapı yok. Parolayı güvendiğin bir yere yaz.",
                "Neither you nor we nor any repair shop can open them; there is no back door. Write it down in a place you trust.",
            ),
        ));
    }
    let head = t("Disk şifrelensin mi?", "Should the disk be encrypted?");
    on_sheet(app, env, super::next(app), head, false, column(body).gap(env.pick(18.0, 28.0)))
}

fn fields(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.lock;
    let trouble = if state.judged { trouble(app) } else { Words::default() };
    let differs = state.judged && trouble.is_empty() && state.differ();
    let first = password("first", t("Disk parolası", "Disk password"), &state.first, |s| {
        All::Lock(Msg::First(s))
    })
    .hint(t(
        "En az 8 karakter; ı, ş, ğ gibi harfler olmaz, çünkü sistem açılmadan sorulur.",
        "At least 8 characters; no accented letters, because it is asked for before the system starts.",
    ))
    .error(trouble)
    .reveal(state.shown, All::Lock(Msg::Reveal))
    .on_submit(All::Next)
    .limit(128);
    let again = password("again", t("Bir kez daha", "Once more"), &state.again, |s| {
        All::Lock(Msg::Again(s))
    })
    .hint(t(
        "Yanlış yazılmış bir parola diski sonsuza dek kapatır.",
        "A typo here would lock the disk for good.",
    ))
    .error(if differs {
        t("İkisi aynı değil.", "The two are not the same.")
    } else {
        Words::default()
    })
    .on_submit(All::Next)
    .limit(128);
    row![Node::from(first).width(FILL), Node::from(again).width(FILL)]
        .gap(env.pick(40.0, 72.0))
        .items(Align::Start)
        .width(FILL)
        .max_width(1200.0)
}
