//! A way to the internet. Only shown when there is none yet.

use hale_ui::prelude::*;

use super::Page;
use super::stage::{Foot, lead, on_sheet};
use crate::app::{Installer, Msg as All};
use crate::machine;
use crate::world::{Access, Around, Guard, Net, Refusal};

/// How often to look around while the page is open, in milliseconds.
const AGAIN: f64 = 8_000.0;

#[derive(Clone)]
pub enum Msg {
    /// Time to look around again.
    Look,
    Around(Option<Around>),
    Pick(usize),
    Name(String),
    Password(Secret),
    Reveal,
    Join,
    Joined(Result<bool, Refusal>),
    /// The large medium has everything that is needed.
    Without,
}

#[derive(Default)]
pub struct State {
    /// There was no internet at the start, so this page is part of the way.
    pub needed: bool,
    around: Around,
    /// Somebody has looked around at least once.
    looked: bool,
    looking: bool,
    /// The chosen network by name: the list changes its order.
    chosen: Option<String>,
    /// A network that does not show itself: its name is typed.
    hidden: bool,
    name: String,
    password: Secret,
    shown: bool,
    /// Connecting to it right now.
    joining: Option<String>,
    trouble: Option<Refusal>,
    /// Connected, but nothing answers from the internet.
    nowhere: bool,
    without: bool,
}

impl State {
    /// What the first look at the computer said.
    pub fn found(&mut self, network: machine::Network) {
        self.needed |= !network.online;
        self.around.online = network.online;
        self.around.cable = network.wired;
        self.around.wifi = network.wifi;
    }

    #[must_use]
    pub fn is_online(&self) -> bool {
        self.around.online
    }

    fn net(&self) -> Option<&Net> {
        let name = self.chosen.as_ref()?;
        self.around.networks.iter().find(|n| n.name == *name)
    }

    /// The network as it is chosen or typed right now.
    fn access(&self) -> Option<Access> {
        let password = self.password.clone();
        if self.hidden {
            let guard = if password.is_empty() { Guard::Open } else { Guard::Password };
            let name = self.name.trim().to_owned();
            return (!name.is_empty()).then_some(Access { name, guard, password, hidden: true });
        }
        let net = self.net().filter(|n| n.guard != Guard::Account)?;
        Some(Access { name: net.name.clone(), guard: net.guard, password, hidden: false })
    }

    fn needs_password(&self) -> bool {
        self.hidden
            || self
                .net()
                .is_some_and(|n| matches!(n.guard, Guard::Password | Guard::Newest | Guard::Old))
    }

    fn take(&mut self, around: Around) {
        self.around = around;
        self.looked = true;
        if self.around.online {
            self.nowhere = false;
        }
        // The list may have lost the network, or there may be a first one now.
        if self.net().is_none() && !self.hidden {
            self.chosen = self
                .around
                .networks
                .iter()
                .find(|n| n.guard != Guard::Account)
                .map(|n| n.name.clone());
            self.password = Secret::default();
        }
    }
}

/// Looks around, and again as long as the page is open.
pub fn look(app: &mut Installer, cx: &mut Cx<All>) {
    if app.net.looking {
        return;
    }
    app.net.looking = true;
    app.ask(cx, All::Net(Msg::Around(None)), |world| All::Net(Msg::Around(Some(world.around()))));
}

/// Without the internet it only goes on when the medium has the system.
pub fn refuse(app: &mut Installer) -> Option<&'static str> {
    let pass = app.net.around.online || (app.net.without && app.image.is_here());
    (!pass).then_some("networks")
}

pub fn update(app: &mut Installer, msg: Msg, cx: &mut Cx<All>) {
    let state = &mut app.net;
    match msg {
        Msg::Look => {
            if app.page == Page::Network && state.joining.is_none() {
                look(app, cx);
            }
        }
        Msg::Around(around) => {
            state.looking = false;
            if let Some(around) = around.filter(|_| state.joining.is_none()) {
                state.take(around);
            }
            if app.page == Page::Network {
                cx.after(AGAIN, All::Net(Msg::Look));
            }
        }
        Msg::Pick(row) => {
            let picked = state.around.networks.get(row).map(|n| n.name.clone());
            state.hidden = picked.is_none();
            if picked != state.chosen {
                state.password = Secret::default();
            }
            state.chosen = picked;
            state.trouble = None;
            state.nowhere = false;
        }
        Msg::Name(name) => {
            state.name = name;
            state.trouble = None;
        }
        Msg::Password(password) => {
            state.password = password;
            state.trouble = None;
        }
        Msg::Reveal => state.shown = !state.shown,
        Msg::Join => {
            if state.joining.is_some() {
                return;
            }
            let Some(access) = state.access() else {
                cx.focus(if state.hidden { "name" } else { "networks" });
                return;
            };
            if state.needs_password() && !state.hidden && state.password.is_empty() {
                cx.focus("password");
                return;
            }
            state.joining = Some(access.name.clone());
            state.trouble = None;
            state.nowhere = false;
            app.ask(cx, All::Net(Msg::Joined(Err(Refusal::Other))), move |world| {
                All::Net(Msg::Joined(world.join(&access)))
            });
        }
        Msg::Joined(answer) => {
            let name = state.joining.take();
            match answer {
                Ok(online) => {
                    state.around.online = online;
                    state.around.joined = name;
                    state.nowhere = !online;
                    if online && app.page == Page::Network {
                        return app.update(All::Next, cx);
                    }
                }
                Err(why) => {
                    state.trouble = Some(why);
                    cx.focus(if state.needs_password() { "password" } else { "networks" });
                }
            }
            cx.after(AGAIN, All::Net(Msg::Look));
        }
        Msg::Without => {
            state.without = true;
            app.update(All::Next, cx);
        }
    }
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.net;
    let here = app.image.is_here();
    let under = if here {
        t(
            "Sistem kurulum belleğinde hazır, kurmak için internet gerekmez. Uygulamalar ilk bağlantıda kurulur.",
            "The system is on this stick, so no internet is needed to install it. Applications are installed the first time you are online.",
        )
    } else {
        t(
            "Sistemin en yeni hali internetten iner, yaklaşık 1,5 GB. Kablo takarsan kendiliğinden bağlanır.",
            "The newest version of the system will be downloaded, about 1.5 GB. If you plug in a cable, it connects by itself.",
        )
    };
    let mut body = vec![lead(env, under)];
    if state.around.online {
        let how = match &state.around.joined {
            Some(name) => {
                t(format!("“{name}” ağına bağlısın."), format!("You are connected to “{name}”."))
            }
            None => t("Kablo ile bağlısın.", "You are connected with a cable."),
        };
        body.push(note(Tone::Good, t("İnternet bağlantısı var.", "You are online."), how));
    } else if !state.around.wifi {
        body.push(no_wifi(state));
    } else {
        body.push(wireless(state, env));
    }
    let mut without = None;
    // Without a card there is nothing to connect to: then this is the way on.
    if here && !state.around.online && state.around.wifi {
        let words = t("İnternetsiz devam et", "Continue without internet");
        without = Some(link(words, All::Net(Msg::Without)).id("without").size(16.0));
    }
    let main = if state.around.online {
        action(t("Devam", "Continue"), All::Next)
    } else if here && !state.around.wifi {
        action(t("İnternetsiz devam et", "Continue without internet"), All::Net(Msg::Without))
    } else if state.joining.is_some() {
        action(t("Bağlanıyor", "Connecting"), All::Net(Msg::Join)).enabled(false)
    } else {
        action(t("Bağlan", "Connect"), All::Net(Msg::Join))
            .enabled(state.around.wifi && (state.chosen.is_some() || state.hidden))
    };
    let mut foot = Foot::new(app, main);
    if let Some(without) = without {
        foot = foot.link(without);
    }
    // The list scrolls; the other states are a sentence or two.
    let tall = state.around.wifi && !state.around.online;
    let head = t("İnternete bağlan", "Connect to the internet");
    on_sheet(app, env, foot, head, tall, {
        let body = column(body).gap(env.pick(18.0, 28.0));
        if tall { body.fill() } else { body }
    })
}

fn no_wifi(state: &State) -> Node<All> {
    if state.around.cable {
        return note(
            Tone::Care,
            t(
                "Kablo takılı ama internete ulaşılamıyor.",
                "A cable is connected, but the internet cannot be reached.",
            ),
            t(
                "Modemi kontrol et; bağlantı gelince bu sayfa kendi anlar.",
                "Check the router; this page notices when the connection is there.",
            ),
        );
    }
    note(
        Tone::Care,
        t(
            "Bu bilgisayarda çalışan bir kablosuz ağ kartı görünmüyor.",
            "No working wireless adapter can be seen in this computer.",
        ),
        t(
            "Ağ kablosu tak ya da telefonunu USB ile bağlayıp internetini paylaş. Bağlantı gelince bu sayfa kendi anlar.",
            "Plug in a network cable, or connect your phone with USB and share its internet. This page notices when the connection is there.",
        ),
    )
}

fn wireless(state: &State, env: &Env) -> Node<All> {
    let mut rows: Vec<_> = state.around.networks.iter().map(row_of).collect();
    if rows.is_empty() && !state.looked {
        let words = text(t("Kablosuz ağlar aranıyor", "Looking for wireless networks"))
            .size(16.0)
            .ink(Ink::Text2);
        return row![ring(RingState::Working).size(26.0), words].gap(14.0).items(Align::Center);
    }
    rows.push(item(t("Listede olmayan bir ağ", "A network that is not listed")).icon(Icon::Search));
    let at = if state.hidden {
        Some(rows.len() - 1)
    } else {
        state.around.networks.iter().position(|n| Some(&n.name) == state.chosen.as_ref())
    };
    let list =
        choice("networks", rows, at, |row| All::Net(Msg::Pick(row))).height(FILL).autofocus();
    row![list, side(state).width(env.pick(380.0, 480.0))]
        .gap(env.pick(40.0, 80.0))
        .items(Align::Start)
        .fill()
}

fn row_of(net: &Net) -> hale_ui::Item {
    let strength = match net.strength {
        67.. => t("güçlü", "strong"),
        34..=66 => t("orta", "fair"),
        _ => t("zayıf", "weak"),
    };
    let row = item(net.name.clone());
    match net.guard {
        Guard::Open => row
            .icon(Icon::Wifi)
            .right(t(format!("parolasız, {}", strength.tr), format!("open, {}", strength.en))),
        Guard::Account => row
            .icon(Icon::Lock)
            .right(t("hesap ister, burada olmaz", "needs an account, not possible here"))
            .off(true),
        _ => row.icon(Icon::Lock).right(strength),
    }
}

/// What the chosen network needs.
fn side(state: &State) -> Node<All> {
    let mut parts: Vec<Node<All>> = Vec::new();
    let secret = |label: Words, hint: Words| {
        password("password", label, &state.password, |p| All::Net(Msg::Password(p)))
            .reveal(state.shown, All::Net(Msg::Reveal))
            .hint(hint)
            .limit(64)
            .error(match state.trouble {
                Some(why) => words_for(why),
                None => Words::default(),
            })
    };
    if state.hidden {
        parts.push(
            field("name", t("Ağın adı", "Name of the network"), &*state.name, |name| {
                All::Net(Msg::Name(name))
            })
            .limit(32)
            .into(),
        );
        parts.push(
            secret(
                t("Ağın parolası", "Its password"),
                t("Parolası yoksa boş bırak.", "Leave it empty if there is none."),
            )
            .into(),
        );
    } else if let Some(net) = state.net() {
        parts.push(heading(net.name.clone()).size(22.0).lines(1).into());
        if state.needs_password() {
            let hint =
                t("Modemin altında yazıyor olabilir.", "It may be written under the router.");
            parts.push(secret(t("Ağın parolası", "Its password"), hint).into());
        } else if net.guard == Guard::Open {
            let words = t(
                "Bu ağın parolası yok. Otel ve kafelerdeki ağlar çoğu zaman bir web sayfası açtırır; kurulum bunu yapamaz.",
                "This network has no password. Networks in hotels and cafés often open a sign-in page first, and that is not possible here.",
            );
            parts.push(text(words).size(15.0).ink(Ink::Text2).into());
        }
    }
    if let (Some(why), false) = (state.trouble, state.needs_password()) {
        parts.push(note(Tone::Bad, t("Bağlanamadı.", "Could not connect."), words_for(why)));
    }
    if state.nowhere {
        parts.push(note(
            Tone::Care,
            t("Ağa bağlandın ama internete ulaşılamıyor.", "You are connected, but the internet cannot be reached."),
            t(
                "Ağ bir web sayfasında onay istiyor olabilir. Başka bir ağ seç ya da telefonunun internetini paylaş.",
                "The network may be waiting for you to accept something on a web page. Choose another one or share the internet of your phone.",
            ),
        ));
    }
    if let Some(name) = &state.joining {
        let words = t(format!("“{name}” ağına bağlanıyor"), format!("Connecting to “{name}”"));
        parts.push(
            row![ring(RingState::Working).size(26.0), text(words).size(16.0).ink(Ink::Text2)]
                .gap(14.0)
                .items(Align::Center),
        );
    }
    column(parts).gap(16.0)
}

fn words_for(why: Refusal) -> Words {
    match why {
        Refusal::WrongPassword => t(
            "Parola kabul edilmedi. Büyük küçük harfe dikkat et.",
            "The password was not accepted. Check upper and lower case.",
        ),
        Refusal::OutOfReach => t(
            "Ağ bulunamadı. Modeme yaklaş ya da adını kontrol et.",
            "The network was not found. Move closer or check its name.",
        ),
        Refusal::NoAddress => t(
            "Ağ bu bilgisayara adres vermedi. Modemi yeniden başlatmak yardım edebilir.",
            "The network gave this computer no address. Restarting the router may help.",
        ),
        _ => t(
            "Bağlanamadı. Yeniden dene ya da başka bir ağ seç.",
            "Could not connect. Try again or choose another network.",
        ),
    }
}
