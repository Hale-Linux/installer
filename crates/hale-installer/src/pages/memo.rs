//! What is Memo, what may it do, and how does it think?

use hale_ui::prelude::*;

use super::{frame, question};
use crate::app::{Installer, Msg as All};
use crate::machine::Machine;
use crate::setup::{Provider, SETUP, verdict};
use crate::words::size;

#[derive(Clone)]
pub enum Msg {
    Choice(usize),
    Provider(usize),
    Key(Secret),
    Reveal,
    Model(usize),
}

#[derive(Default)]
pub struct State {
    choice: usize,
    provider: usize,
    key: Secret,
    shown: bool,
    model: usize,
    own_model: bool,
    /// Enough memory for each model.
    fits: Vec<bool>,
    /// Somebody tried to go on without a usable key.
    judged: bool,
}

impl State {
    pub fn found(&mut self, machine: &Machine) {
        self.fits = SETUP.models.iter().map(|m| m.fits(machine)).collect();
        if !self.own_model {
            self.model = SETUP.suitable(machine);
        }
    }

    #[must_use]
    pub fn mode(&self) -> &'static str {
        SETUP.choices.get(self.choice).map_or("later", |c| c.mode.as_str())
    }

    /// Whether one more page is needed: for the key or for the model.
    #[must_use]
    pub fn has_details(&self) -> bool {
        matches!(self.mode(), "key" | "local")
    }

    /// Provider, key and model for the plan; empty where the choice does not need them.
    #[must_use]
    pub fn details(&self) -> (&'static str, Secret, &'static str) {
        match self.mode() {
            "key" => (self.provider().id.as_str(), self.key.clone(), ""),
            "local" => ("", Secret::default(), SETUP.models[self.model].id.as_str()),
            _ => ("", Secret::default(), ""),
        }
    }

    #[must_use]
    pub fn provider(&self) -> &'static Provider {
        &SETUP.providers[self.provider]
    }

    /// What the summary says.
    #[must_use]
    pub fn told(&self) -> Words {
        let name = SETUP.choices.get(self.choice).map(|c| c.name.clone()).unwrap_or_default();
        match self.mode() {
            "key" => {
                let who = &self.provider().name;
                t(format!("{}, {who}", name.tr), format!("{}, {who}", name.en))
            }
            "local" => {
                let model = &SETUP.models[self.model].name;
                t(format!("{}, {model}", name.tr), format!("{}, {model}", name.en))
            }
            _ => name,
        }
    }

    pub fn update(&mut self, msg: Msg) {
        self.judged = false;
        match msg {
            Msg::Choice(row) => self.choice = row,
            Msg::Provider(row) => self.provider = row,
            Msg::Key(key) => self.key = key,
            Msg::Reveal => self.shown = !self.shown,
            Msg::Model(row) => {
                self.model = row;
                self.own_model = true;
            }
        }
    }

    /// What is wrong with the key, without asking anybody.
    fn key_trouble(&self) -> Words {
        let key = self.key.reveal().trim();
        if key.is_empty() {
            return t(
                "Anahtar boş. Şimdi yazmak istemezsen geri dönüp “Sonra karar ver”i seç.",
                "The key is missing. If you do not want to type it now, go back and choose “Decide later”.",
            );
        }
        if !key.bytes().all(|b| b.is_ascii_graphic()) || key.len() < 12 {
            return t(
                "Bu bir anahtara benzemiyor: boşluksuz, uzun bir harf ve rakam dizisi olmalı.",
                "This does not look like a key: it should be a long row of letters and figures without spaces.",
            );
        }
        Words::default()
    }
}

pub fn refuse(app: &mut Installer) -> Option<&'static str> {
    let state = &mut app.memo;
    match state.mode() {
        "key" if !state.key_trouble().is_empty() => {
            state.judged = true;
            Some("key")
        }
        "local" if state.fits.get(state.model) != Some(&true) => Some("models"),
        _ => None,
    }
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.memo;
    let rows: Vec<_> = SETUP.choices.iter().map(|c| item(&c.name)).collect();
    let list =
        choice("memo", rows, Some(state.choice), |row| All::Memo(Msg::Choice(row))).autofocus();
    let does = |title: Words, words: Words, ink: Ink| {
        col![text(title).size(15.0).strong().ink(ink), text(words).size(15.0).ink(Ink::Text2)]
            .gap(2.0)
            .width(FILL)
    };
    let left = col![
        does(
            t("Sormadan yapar", "Does without asking"),
            t(
                "Uygulama kurar ve kaldırır; ses, ekran, görünüm ve güç ayarlarını değiştirir.",
                "Installs and removes applications; changes sound, display, appearance and power settings.",
            ),
            Ink::Text,
        ),
        does(
            t("Önce sana sorar", "Always asks you first"),
            t(
                "Hizmetler, güvenlik duvarı ve güncellemeler için Enter’ı basılı tutarsın. Geri alınamayan işler için şifreni ister.",
                "You hold Enter for services, the firewall and updates. For anything that cannot be undone it needs your password.",
            ),
            Ink::Text,
        ),
    ]
    .gap(14.0)
    .width(FILL);
    let picked = &SETUP.choices[state.choice];
    let mut told =
        vec![heading(&picked.name).size(22.0).into(), text(&picked.text).size(16.0).into()];
    if !picked.detail.is_empty() {
        told.push(text(&picked.detail).size(env.pick(14.0, 15.0)).ink(Ink::Text2).into());
    }
    if picked.mode == "local"
        && let Some(machine) = app.machine()
    {
        told.push(text(verdict(machine)).size(env.pick(14.0, 15.0)).medium().into());
    }
    let body = col![
        question(
            env,
            t("Memo ile tanış", "Meet Memo"),
            t(
                "Sisteme yerleşik yardımcı. Ne istediğini kendi sözlerinle yazarsın, o yapar. Nasıl düşüneceğini sen seçersin.",
                "The assistant inside the system. You write what you want in your own words and it does it. You choose how it thinks.",
            ),
        ),
        row![
            col![Node::from(list), left].gap(env.pick(20.0, 32.0)).width(FILL),
            column(told).gap(12.0).width(env.pick(440.0, 620.0)),
        ]
        .gap(env.pick(40.0, 88.0))
        .items(Align::Start)
        .width(FILL),
    ]
    .gap(env.pick(20.0, 36.0));
    frame(app, env, body, Vec::new(), action(t("Devam", "Continue"), All::Next).into())
}

/// The page after it: a key, or a model.
#[must_use]
pub fn details(app: &Installer, env: &Env) -> Node<All> {
    let body = if app.memo.mode() == "key" { key(app, env) } else { model(app, env) };
    frame(app, env, body, Vec::new(), action(t("Devam", "Continue"), All::Next).into())
}

fn key(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.memo;
    let provider = state.provider();
    let rows: Vec<_> = SETUP
        .providers
        .iter()
        .map(|p| {
            let row = item(p.name.clone());
            if p.free { row.right(t("ücretsizi var", "has a free tier")) } else { row }
        })
        .collect();
    let list = choice("providers", rows, Some(state.provider), |row| All::Memo(Msg::Provider(row)));
    let hint = match provider.key_prefixes.first() {
        Some(prefix) => t(
            format!("Genelde “{prefix}” ile başlar."),
            format!("It usually starts with “{prefix}”."),
        ),
        None => Words::default(),
    };
    let error = if state.judged { state.key_trouble() } else { Words::default() };
    let right = col![
        text(&provider.text).size(16.0),
        password("key", t("Anahtar", "Key"), &state.key, |key| All::Memo(Msg::Key(key)))
            .hint(hint)
            .error(error)
            .reveal(state.shown, All::Memo(Msg::Reveal))
            .limit(1024)
            .autofocus(),
        text(t("Anahtarı telefonunda ya da başka bir bilgisayarda şu adresten alabilirsin:", "You can get a key with your phone or another computer at this address:"))
            .size(15.0)
            .ink(Ink::Text2),
        text(provider.key_url.trim_start_matches("https://").to_owned()).size(16.0).mono(),
        text(t(
            "Yazması zor geliyorsa geri dönüp “Sonra karar ver”i seç; masaüstünde yapıştırırsın.",
            "If it is hard to type, go back and choose “Decide later”; on the desktop you can paste it.",
        ))
        .size(14.0)
        .ink(Ink::Text3),
    ]
    .gap(12.0)
    .width(env.pick(480.0, 640.0));
    col![
        question(
            env,
            t("Hangi anahtarı kullanacaksın?", "Which key will you use?"),
            Words::default()
        ),
        row![Node::from(list).width(FILL), right]
            .gap(env.pick(40.0, 88.0))
            .items(Align::Start)
            .width(FILL),
    ]
    .gap(env.pick(24.0, 40.0))
}

fn model(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.memo;
    let rows: Vec<_> = SETUP
        .models
        .iter()
        .enumerate()
        .map(|(n, m)| {
            let fits = state.fits.get(n) == Some(&true);
            let down = size(m.download_bytes);
            let row = item(m.name.clone()).off(!fits);
            if fits {
                row.right(t(format!("{} iner", down.tr), format!("{} to download", down.en)))
            } else {
                row.right(t("bellek yetmez", "not enough memory"))
            }
        })
        .collect();
    let said = app.machine().map(verdict).unwrap_or_default();
    let list =
        choice("models", rows, Some(state.model), |row| All::Memo(Msg::Model(row))).autofocus();
    let detail = SETUP.choice("local").map(|c| c.detail.clone()).unwrap_or_default();
    col![
        question(env, t("Hangi model çalışsın?", "Which model should run here?"), said),
        col![
            Node::from(list),
            text(&SETUP.models[state.model].text).size(16.0),
            text(detail).size(15.0).ink(Ink::Text2),
        ]
        .gap(20.0)
        .width(FILL)
        .max_width(900.0),
    ]
    .gap(env.pick(24.0, 40.0))
}
