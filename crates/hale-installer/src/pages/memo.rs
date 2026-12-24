//! What is Memo, what may it do, and how does it think?

use hale_ui::prelude::*;

use super::{Page, frame, question, setting};
use crate::app::{Installer, Msg as All};
use crate::machine::Machine;
use crate::setup::{Agent, Provider, SETUP, Service, verdict};
use crate::words::{list as listed, size};

#[derive(Clone)]
pub enum Msg {
    Choice(usize),
    Provider(usize),
    Key(Secret),
    Reveal,
    Model(usize),
    Service(usize),
    Agent(usize),
}

#[derive(Default)]
pub struct State {
    choice: usize,
    provider: usize,
    key: Secret,
    shown: bool,
    model: usize,
    own_model: bool,
    service: usize,
    /// The assistants of others somebody marked; none by itself.
    marked: Vec<usize>,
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

    /// Whether one more page is needed: for the key, the subscription, the model or the assistants.
    #[must_use]
    pub fn has_details(&self) -> bool {
        matches!(self.mode(), "key" | "subscription" | "local" | "agents")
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

    /// Whose subscription is used, when it is one.
    #[must_use]
    pub fn service(&self) -> Option<&'static Service> {
        SETUP.services.get(self.service).filter(|_| self.mode() == "subscription")
    }

    /// It comes along because the chosen subscription only works through it.
    fn is_needed(&self, agent: &Agent) -> bool {
        self.service().is_some_and(|s| s.agent == agent.id)
    }

    /// The assistants of others that are fetched after the first login.
    pub fn agents(&self) -> impl Iterator<Item = &'static Agent> {
        let all = SETUP.agents.iter().enumerate();
        all.filter(|(n, a)| self.marked.contains(n) || self.is_needed(a)).map(|(_, a)| a)
    }

    fn agent_names(&self) -> Words {
        listed(&self.agents().map(|a| a.name.clone().into()).collect::<Vec<_>>())
    }

    /// What is done, and what is left to do or still to come after the first login. `account` is
    /// the one somebody signed in to already.
    #[must_use]
    pub fn later(&self, account: Option<&str>) -> Words {
        let names = self.agent_names();
        let coming = t(
            format!("İlk girişten sonra {} iner", names.tr),
            format!("{} is downloaded after the first login", names.en),
        );
        if self.mode() == "agents" {
            return coming;
        }
        if let Some(account) = account {
            let done = t(format!("Giriş yapıldı: {account}"), format!("Signed in: {account}"));
            if names.is_empty() {
                return done;
            }
            return t(format!("{}. {}", done.tr, coming.tr), format!("{}. {}", done.en, coming.en));
        }
        match (self.service().is_some(), names.is_empty()) {
            (true, true) => t(
                "Hesabına ilk girişten sonra girersin",
                "You sign in to your account after the first login",
            ),
            (true, false) => t(
                format!("Hesabına ilk girişten sonra girersin, {} de o zaman iner", names.tr),
                format!("You sign in after the first login, {} is downloaded then too", names.en),
            ),
            (false, true) => Words::default(),
            (false, false) => t(
                format!("Yanına ilk girişten sonra {} iner", names.tr),
                format!("{} is downloaded beside it after the first login", names.en),
            ),
        }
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
            _ => match self.service() {
                Some(Service { name: who, .. }) => {
                    t(format!("{}, {who}", name.tr), format!("{}, {who}", name.en))
                }
                None => name,
            },
        }
    }

    pub fn update(&mut self, msg: Msg) {
        self.judged = false;
        match msg {
            Msg::Choice(row) => self.choice = row,
            Msg::Provider(row) => self.provider = row,
            Msg::Key(key) => self.key = key,
            Msg::Reveal => self.shown = !self.shown,
            Msg::Service(row) => self.service = row,
            Msg::Agent(row) => match self.marked.iter().position(|n| *n == row) {
                Some(at) => drop(self.marked.remove(at)),
                None => self.marked.push(row),
            },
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
        "agents" if state.marked.is_empty() => {
            state.judged = true;
            Some("agents")
        }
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
                "Hizmetler, güvenlik duvarı ve güncellemeler için Enter’ı basılı tutarsın. Geri alınamayan işler için parolanı ister.",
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
    // With that choice they are the next question.
    if picked.mode != "agents" {
        told.push(others_line(state).pad_each(0.0, env.pick(12.0, 24.0), 0.0, 0.0));
    }
    let body = col![
        question(
            env,
            t("Memo ile tanış", "Meet Memo"),
            t(
                "Sistemin yardımcısı. Ne istediğini kendi sözlerinle yazarsın, o yapar. Nasıl düşüneceğini seç.",
                "The assistant of this system. You say what you want, it does it. Choose how it thinks.",
            ),
        ),
        row![
            col![list, left].gap(env.pick(20.0, 32.0)).width(FILL),
            column(told).gap(12.0).width(env.pick(440.0, 620.0)),
        ]
        .gap(env.pick(40.0, 88.0))
        .items(Align::Start)
        .width(FILL),
    ]
    .gap(env.pick(20.0, 36.0));
    frame(app, env, body, Vec::new(), action(t("Devam", "Continue"), All::Next).into())
}

/// A quiet line below the texts: who does not look for it loses nothing.
fn others_line(state: &State) -> Node<All> {
    let names = state.agent_names();
    let now = if names.is_empty() { t("Yok", "None") } else { names };
    let choose = link(t("Seç", "Choose"), All::Change(Page::Others)).id("others");
    setting(t("Başka yardımcılar", "Other assistants"), now, choose.into())
}

/// The assistants of others. Nothing is marked by itself.
#[must_use]
pub fn others(app: &Installer, env: &Env) -> Node<All> {
    let body = agents(
        app,
        env,
        t("Başka yardımcılar", "Other assistants"),
        t(
            "İstersen bunları da Memo’nun yanında kullanabilirsin. Sen işaretlemedikçe hiçbiri kurulmaz.",
            "If you like, use these beside Memo. None is installed unless you mark it.",
        ),
    );
    frame(app, env, body, Vec::new(), action(t("Tamam", "Done"), All::Next).into())
}

fn agents(app: &Installer, env: &Env, title: Words, under: Words) -> Node<All> {
    let state = &app.memo;
    let chosen = |(n, a): (usize, &Agent)| state.marked.contains(&n) || state.is_needed(a);
    let rows: Vec<_> = SETUP
        .agents
        .iter()
        .map(|a| {
            let row = item(a.name.clone()).detail(&a.text);
            if state.is_needed(a) {
                row.right(t("aboneliğin için gerekli", "needed for your subscription"))
            } else {
                row
            }
        })
        .collect();
    let marks = SETUP.agents.iter().enumerate().map(chosen).collect();
    let missing: Node<All> = if state.judged && state.mode() == "agents" {
        text(t("En az birini işaretle.", "Mark at least one.")).size(16.0).ink(Ink::Red).into()
    } else {
        space()
    };
    col![
        question(env, title, under),
        choices("agents", rows, marks, |row| All::Memo(Msg::Agent(row))).autofocus(),
        text(t(
            "İşaretlediklerin ilk girişten sonra kendi yapımcısının adresinden iner ve Memo’ya kendiliğinden bağlanır: Memo’nun bu bilgisayarda yapabildiği her şeyi, aynı onaylarla, onlar da yapabilir.",
            "What you mark is downloaded from its maker after the first login and connects to Memo by itself: it can then do everything Memo can on this computer, with the same approvals.",
        ))
        .size(15.0)
        .ink(Ink::Text2)
        .max_width(env.pick(760.0, 900.0)),
        missing,
    ]
    .gap(env.pick(24.0, 40.0))
}

/// The page after it: a key, a subscription, or a model.
#[must_use]
pub fn details(app: &Installer, env: &Env) -> Node<All> {
    let body = match app.memo.mode() {
        "key" => key(app, env),
        "subscription" => subscription(app, env),
        "agents" => agents(
            app,
            env,
            t("Hangisini kullanacaksın?", "Which one will you use?"),
            t(
                "Memo’nun kendisi soru yanıtlamaz; yapabildiği her şey seçtiğin aracın elinde olur.",
                "Memo itself answers no questions; everything it can do is in the hands of the tool you choose.",
            ),
        ),
        _ => model(app, env),
    };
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

fn subscription(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.memo;
    let service = &SETUP.services[state.service];
    let rows: Vec<_> = SETUP.services.iter().map(|s| item(s.name.clone())).collect();
    let list = choice("services", rows, Some(state.service), |row| All::Memo(Msg::Service(row)))
        .autofocus();
    let when = if app.signs_in_here() {
        t(
            "Bir sonraki sayfada telefonunla girersin. İstersen sonraya bırakabilirsin.",
            "You sign in with your phone on the next page. You can also leave it for later.",
        )
    } else if service.during_install {
        t(
            "Şu an internet yok. Bu yüzden hesabına masaüstüne ilk girişinden sonra girersin.",
            "There is no internet right now, so you sign in after your first login to the desktop.",
        )
    } else {
        t(
            "Bu hesaba burada girilemez; masaüstüne ilk girişinden sonra girersin.",
            "You cannot sign in to this one here; you do it after your first login to the desktop.",
        )
    };
    let right = col![
        heading(service.name.clone()).size(22.0),
        text(&service.text).size(16.0),
        text(when).size(16.0).medium(),
        text(t(
            "Vazgeçersen Memo’nun ayarlarından istediğin zaman başka bir yol seçebilirsin.",
            "If you change your mind, choose another way in Memo’s settings whenever you want.",
        ))
        .size(env.pick(14.0, 15.0))
        .ink(Ink::Text2),
    ]
    .gap(12.0)
    .width(env.pick(480.0, 640.0));
    col![
        question(
            env,
            t("Abonelikle giriş", "Sign in with a subscription"),
            t(
                "Memo, zaten ödediğin hangi abonelikle çalışsın?",
                "Which subscription that you already pay for should Memo use?",
            ),
        ),
        row![list.width(FILL), right].gap(env.pick(40.0, 88.0)).items(Align::Start).width(FILL),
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
            list,
            text(&SETUP.models[state.model].text).size(16.0),
            text(detail).size(15.0).ink(Ink::Text2),
        ]
        .gap(20.0)
        .width(FILL)
        .max_width(900.0),
    ]
    .gap(env.pick(24.0, 40.0))
}
