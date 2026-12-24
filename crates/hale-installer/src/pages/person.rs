//! Who is going to use it?

use hale_ui::prelude::*;

use super::{frame, question, wrong};
use crate::app::{Installer, Msg as All};
use crate::people::{account, computer, strength};
use crate::plan;

#[derive(Clone)]
pub enum Msg {
    FullName(String),
    Account(String),
    Password(Secret),
    Again(Secret),
    Computer(String),
    Reveal,
    Autologin,
    /// Enter in a field: to the next one that is not filled in.
    Onward(&'static str),
}

pub struct State {
    pub full_name: String,
    pub account: String,
    /// Typed by the person, so it no longer follows the full name.
    own_account: bool,
    pub password: Secret,
    again: Secret,
    shown: bool,
    pub computer: String,
    pub autologin: bool,
    /// The fields whose content was judged, with what is wrong.
    wrong: Vec<(&'static str, Words)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            full_name: String::new(),
            account: String::new(),
            own_account: false,
            password: Secret::default(),
            again: Secret::default(),
            shown: false,
            computer: "hale".into(),
            autologin: false,
            wrong: Vec::new(),
        }
    }
}

impl State {
    fn wrong(&self, field: &str) -> Words {
        self.wrong.iter().find(|w| w.0 == field).map(|w| w.1.clone()).unwrap_or_default()
    }

    /// Weak, but that is the person's decision: `None` for an empty one.
    fn strength(&self) -> Option<crate::people::Strength> {
        let about = [self.full_name.as_str(), &self.account, &self.computer];
        (!self.password.is_empty()).then(|| strength(self.password.reveal(), &about))
    }
}

/// The fields in the order of the page, with what is wrong with each.
fn trouble(app: &Installer) -> Vec<(&'static str, Words)> {
    let engine = plan::problems(app);
    let said = |field: &str| {
        engine
            .iter()
            .find(|p| p.field == field)
            .map(|p| t(p.text.tr.clone(), p.text.en.clone()))
            .unwrap_or_default()
    };
    let state = &app.person;
    let differ = !state.password.is_empty() && state.password != state.again;
    let full_name = if state.full_name.trim().is_empty() {
        t("Adını yaz; giriş ekranında görünür.", "Type your name; it is shown on the login screen.")
    } else {
        said("user.full_name")
    };
    vec![
        ("full_name", full_name),
        ("account", said("user.name")),
        ("computer", said("hostname")),
        ("password", said("user.password")),
        (
            "again",
            if differ {
                t("İkisi aynı değil.", "The two are not the same.")
            } else {
                Words::default()
            },
        ),
    ]
}

pub fn refuse(app: &mut Installer) -> Option<&'static str> {
    app.person.wrong = trouble(app).into_iter().filter(|(_, words)| !words.is_empty()).collect();
    app.person.wrong.first().map(|w| w.0)
}

pub fn update(app: &mut Installer, msg: Msg, cx: &mut Cx<All>) {
    let state = &mut app.person;
    let touched = match msg {
        Msg::FullName(name) => {
            state.full_name = name;
            if !state.own_account {
                state.account = account(&state.full_name);
                state.wrong.retain(|w| w.0 != "account");
            }
            "full_name"
        }
        Msg::Account(name) => {
            state.own_account = !name.is_empty();
            state.account = name;
            "account"
        }
        Msg::Password(secret) => {
            state.password = secret;
            state.wrong.retain(|w| w.0 != "again");
            "password"
        }
        Msg::Again(secret) => {
            state.again = secret;
            "again"
        }
        Msg::Computer(name) => {
            // A space or an accent is not a mistake, only something the network cannot carry.
            state.computer = computer(&name);
            "computer"
        }
        Msg::Reveal => {
            state.shown = !state.shown;
            return;
        }
        Msg::Autologin => {
            state.autologin = !state.autologin;
            return;
        }
        Msg::Onward(field) => return onward(app, field, cx),
    };
    state.wrong.retain(|w| w.0 != touched);
}

/// Enter goes through the fields: this one is judged, the next one without an answer is shown.
fn onward(app: &mut Installer, field: &'static str, cx: &mut Cx<All>) {
    let found = trouble(app);
    let open = |name: &str| found.iter().any(|(f, words)| *f == name && !words.is_empty());
    if open(field) {
        app.person.wrong =
            found.into_iter().filter(|(f, words)| *f == field && !words.is_empty()).collect();
        return cx.focus(field);
    }
    match found.iter().find(|(name, _)| open(name)) {
        Some((next, _)) => cx.focus(*next),
        // The password was typed once and is fine: now the second time.
        None if field == "password" && app.person.again.is_empty() => cx.focus("again"),
        None => app.update(All::Next, cx),
    }
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.person;
    let to = |msg| All::Person(msg);
    let left = col![
        field("full_name", t("Adın", "Your name"), &*state.full_name, move |s| to(Msg::FullName(
            s
        )))
        .placeholder(t("Örneğin Elif Yılmaz", "For example Ada Byron"))
        .hint(t("Giriş ekranında görünür.", "Shown on the login screen."))
        .error(state.wrong("full_name"))
        .on_submit(to(Msg::Onward("full_name")))
        .limit(100)
        .autofocus(),
        field("account", t("Kullanıcı adı", "User name"), &*state.account, move |s| to(
            Msg::Account(s)
        ))
        .hint(t(
            "Klasörünün adı da bu olur; sonradan değişmez.",
            "Your folder has this name too; it cannot be changed later."
        ))
        .error(state.wrong("account"))
        .on_submit(to(Msg::Onward("account")))
        .limit(31),
        field(
            "computer",
            t("Bilgisayarın adı", "Name of the computer"),
            &*state.computer,
            move |s| to(Msg::Computer(s))
        )
        .hint(t(
            "Aynı ağdaki aygıtlar bu adı görür.",
            "Other devices on the network see this name."
        ))
        .error(state.wrong("computer"))
        .on_submit(to(Msg::Onward("computer")))
        .limit(63),
    ]
    .gap(env.pick(20.0, 28.0))
    .width(FILL);
    let hint = match state.strength() {
        Some(strength) => strength.words(),
        None => t(
            "En az 6 karakter. Bir cümle de olur.",
            "At least 6 characters. A sentence is fine too.",
        ),
    };
    let autologin = if app.lock.on {
        t(
            "Disk parolası zaten soruluyor; ikinci kez sorulmasın istersen aç.",
            "The disk password is asked for anyway; switch this on to skip the second one.",
        )
    } else {
        t(
            "Yalnız sen kullanıyorsan ve hep evdeyse uygun. Parolan önemli işlerde yine sorulur.",
            "Fine if only you use it and it stays at home. Your password is still asked for important things.",
        )
    };
    let right = col![
        password("password", t("Parola", "Password"), &state.password, move |s| to(Msg::Password(
            s
        )))
        .hint(hint)
        .error(wrong(env, state.wrong("password")))
        .reveal(state.shown, to(Msg::Reveal))
        .on_submit(to(Msg::Onward("password"))),
        password(
            "again",
            t("Parola, bir kez daha", "Password, once more"),
            &state.again,
            move |s| to(Msg::Again(s))
        )
        .error(wrong(env, state.wrong("again")))
        .on_submit(to(Msg::Onward("again"))),
        toggle(
            "autologin",
            t("Açılışta parola sorma", "Log in without a password"),
            state.autologin,
            to(Msg::Autologin)
        )
        .detail(autologin),
    ]
    .gap(env.pick(20.0, 28.0))
    .width(FILL);
    let body = col![
        question(env, t("Seni tanıyalım", "Who are you?"), Words::default()),
        row![left, right]
            .gap(env.pick(56.0, 96.0))
            .items(Align::Start)
            .width(FILL)
            .max_width(1320.0),
    ]
    .gap(env.pick(24.0, 44.0));
    frame(app, env, body, Vec::new(), action(t("Devam", "Continue"), All::Next).into())
}
