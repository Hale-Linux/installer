//! Signing in to the subscription Memo will use. No browser runs here, so the person does it with a
//! phone, and never has to: it can always wait until the desktop is there.

use std::cell::RefCell;
use std::rc::Rc;

use hale_ui::Picture;
use hale_ui::prelude::*;
use qrcodegen::{QrCode, QrCodeEcc};

use super::stage::{Foot, lead, on_sheet};
use crate::app::{Installer, Msg as All};
use crate::setup::Service;
use crate::world::{Door, SignIn, SignInNews, Signing};

#[derive(Clone)]
pub enum Msg {
    /// Whether the medium can do it.
    Possible(bool),
    /// From the sign-in with this number; an earlier one has nothing to say any more.
    News(u32, SignInNews),
    Typed(Secret),
    Send,
    Again,
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    /// The company was asked for a code.
    Asking,
    Open(Door, Option<Square>),
    /// What was typed here is on its way.
    Checking,
    Done {
        account: String,
        state: SignIn,
    },
    Failed(Words),
}

#[derive(Default)]
pub struct State {
    /// The medium can do it. Until that is known nothing is promised.
    possible: bool,
    stage: Stage,
    /// The id of the service all of this is about.
    service: String,
    turn: u32,
    /// Dropping it gives up.
    running: Option<Box<dyn Signing>>,
    typed: Secret,
}

impl State {
    /// Whether somebody can sign in to this service here, once there is internet.
    #[must_use]
    pub fn is_possible(&self, service: &Service) -> bool {
        self.possible && service.during_install
    }

    /// The account and what Memo needs, once somebody signed in to this service.
    #[must_use]
    pub fn done(&self, service: &str) -> Option<(&str, &SignIn)> {
        match &self.stage {
            Stage::Done { account, state } if self.service == service => Some((account, state)),
            _ => None,
        }
    }

    /// The name of the account, or of the service when the company did not say it.
    #[must_use]
    pub fn account(&self, service: Option<&'static Service>) -> Option<&str> {
        let service = service?;
        let (account, _) = self.done(&service.id)?;
        Some(if account.is_empty() { &service.name } else { account })
    }

    /// Nobody waits for an answer on another page.
    pub fn leave(&mut self) {
        self.running = None;
        self.typed = Secret::default();
        if !matches!(self.stage, Stage::Done { .. }) {
            self.stage = Stage::Idle;
        }
    }

    fn heard(&mut self, news: SignInNews) {
        self.stage = match news {
            SignInNews::Open(door) => {
                let code = Square::new(&door.url);
                Stage::Open(door, code)
            }
            SignInNews::Done { account, state } => {
                let account = hale_install::text::plain(&account, 60);
                Stage::Done { account, state }
            }
            SignInNews::Failed(why) => Stage::Failed(why),
        };
        if !matches!(self.stage, Stage::Open(..)) {
            self.running = None;
        }
    }
}

/// The page was opened: whoever signed in already stays signed in.
pub fn begin(app: &mut Installer, cx: &Cx<All>) {
    let Some(service) = app.memo.service() else { return };
    if app.sign.done(&service.id).is_none() {
        start(app, &service.id, cx);
    }
}

fn start(app: &mut Installer, service: &str, cx: &Cx<All>) {
    let state = &mut app.sign;
    // The one before has to be gone before the next one comes.
    state.running = None;
    state.turn += 1;
    state.stage = Stage::Asking;
    state.service = service.into();
    state.typed = Secret::default();
    let (turn, sender) = (state.turn, cx.sender());
    let tell = move |news| sender.send(All::Sign(Msg::News(turn, news)));
    state.running = Some(app.world.sign_in(service, Box::new(tell)));
}

pub fn update(app: &mut Installer, msg: Msg, cx: &mut Cx<All>) {
    let state = &mut app.sign;
    match msg {
        Msg::Possible(possible) => state.possible = possible,
        Msg::News(turn, news) => {
            if turn == state.turn && state.running.is_some() {
                state.heard(news);
                cx.unfocus();
            }
        }
        Msg::Typed(words) => state.typed = words,
        Msg::Send => {
            if state.typed.reveal().trim().is_empty() {
                return cx.focus("answer");
            }
            if let Some(running) = &mut state.running {
                running.answer(std::mem::take(&mut state.typed));
                state.stage = Stage::Checking;
                cx.unfocus();
            }
        }
        Msg::Again => {
            let service = state.service.clone();
            start(app, &service, cx);
            cx.unfocus();
        }
    }
}

/// The address as a QR code, one pixel for a module, with the white edge a camera needs. Always dark
/// on white, in both looks.
fn modules(url: &str) -> Option<(u32, Vec<bool>)> {
    const EDGE: i32 = 4;
    let code = QrCode::encode_text(url, QrCodeEcc::Medium).ok()?;
    let size = code.size() + 2 * EDGE;
    let dark =
        (0..size * size).map(|n| code.get_module(n % size - EDGE, n / size - EDGE)).collect();
    Some((size as u32, dark))
}

/// The QR code, drawn once for the screen it is on.
struct Square {
    size: u32,
    dark: Rc<[bool]>,
    drawn: RefCell<Option<Rc<Picture>>>,
}

impl Square {
    fn new(url: &str) -> Option<Self> {
        let (size, dark) = modules(url)?;
        Some(Self { size, dark: dark.into(), drawn: RefCell::default() })
    }

    /// At most so many pixels wide, and every module just as large as the others.
    fn picture(&self, most: u32) -> Rc<Picture> {
        let (size, scale) = (self.size, (most / self.size).max(1));
        let mut drawn = self.drawn.borrow_mut();
        if let Some(picture) = drawn.as_ref().filter(|p| p.width() == size * scale) {
            return Rc::clone(picture);
        }
        let dark = Rc::clone(&self.dark);
        let paint = move |x: u32, y: u32, out: &mut [u32]| {
            for (n, pixel) in out.iter_mut().enumerate() {
                let at = (y / scale) * size + (x + n as u32) / scale;
                *pixel = if dark[at as usize] { 0xFF00_0000 } else { 0xFFFF_FFFF };
            }
        };
        let picture = Rc::new(Picture::painted(size * scale, size * scale, paint));
        *drawn = Some(Rc::clone(&picture));
        picture
    }
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let name = app.memo.service().map_or("", |s| s.name.as_str());
    let title = t(format!("{name} hesabına gir"), format!("Sign in to {name}"));
    let under = if matches!(app.sign.stage, Stage::Done { .. }) {
        Words::default()
    } else {
        t(
            "Parolan burada sorulmaz; telefonunda, şirketin kendi sayfasında girersin.",
            "Your password is not asked for here; you sign in on your phone, on the company’s own page.",
        )
    };
    let later = || t("Sonra giriş yap", "Sign in later");
    let mut beside: Option<Node<All>> = None;
    let again =
        |words: Words| Some(link(words, All::Sign(Msg::Again)).id("again").size(16.0).into());
    let quiet_text = |words: Words| text(words).size(16.0).ink(Ink::Text2);
    let mut go = action(later(), All::Next);
    let content = match &app.sign.stage {
        Stage::Idle | Stage::Asking => {
            waiting(t("Giriş adresi alınıyor", "Getting the address to sign in at"))
        }
        Stage::Checking => waiting(t("Giriş denetleniyor", "Checking the sign-in")),
        Stage::Open(door, code) => {
            if door.paste {
                beside = Some(link(later(), All::Next).id("later").size(16.0).into());
                go = action(t("Gönder", "Send"), All::Sign(Msg::Send));
            }
            open(&app.sign, env, door, code.as_ref())
        }
        Stage::Done { account, .. } => {
            beside = again(t("Başka hesapla gir", "Use another account"));
            go = action(t("Devam", "Continue"), All::Next);
            let who = if account.is_empty() { name.into() } else { account.clone() };
            col![
                heading(t("Giriş yapıldı", "You are signed in")).size(26.0),
                text(who).size(18.0),
                quiet_text(t(
                    "Memo masaüstüne ilk girişinde bu hesapla çalışır.",
                    "Memo will use this account from your first login.",
                )),
            ]
            .gap(10.0)
        }
        Stage::Failed(why) => {
            beside = again(t("Yeniden dene", "Try again"));
            let mut told: Vec<Node<All>> =
                vec![heading(t("Giriş olmadı", "The sign-in did not work")).size(26.0).into()];
            if !why.is_empty() {
                let most = env.pick(640.0, 800.0);
                told.push(text(why.clone()).size(16.0).max_width(most));
            }
            told.push(
                quiet_text(t(
                    "Yeniden deneyebilir ya da sonraya bırakabilirsin; Memo ilk girişinden sonra yeniden sorar.",
                    "Try again or leave it for later; Memo asks again after your first login.",
                ))
                .into(),
            );
            column(told).gap(10.0)
        }
    };
    let mut foot = Foot::new(app, go);
    if let Some(node) = beside {
        foot = foot.link(node);
    }
    let body = if under.is_empty() { content } else { col![lead(env, under), content] };
    on_sheet(app, env, foot, title, false, body.gap(env.pick(24.0, 36.0)).width(FILL))
}

fn waiting(words: Words) -> Node<All> {
    let words = text(words).size(16.0).ink(Ink::Text2);
    row![ring(RingState::Working).size(26.0), words].gap(14.0).items(Align::Center)
}

/// Address, QR code and code, large enough to be read from the phone's side of the desk.
fn open(state: &State, env: &Env, door: &Door, code: Option<&Square>) -> Node<All> {
    let step = |number: &'static str, words: Words| {
        row![text(number).size(16.0).strong().ink(Ink::Text2).width(18.0), text(words).size(16.0)]
            .gap(8.0)
            .items(Align::Start)
    };
    let below = |node: Node<All>| node.pad_each(26.0, 0.0, 0.0, 10.0);
    let address = door.url.trim_start_matches("https://").to_owned();
    let long = address.chars().count() > 48;
    let mut parts = vec![
        step(
            "1",
            t(
                "Telefonunun kamerasını kareye tut ya da şu adresi aç:",
                "Point your phone’s camera at the square, or open this address:",
            ),
        ),
        below(text(address).size(if long { 14.0 } else { 22.0 }).mono().into()),
    ];
    if let Some(words) = &door.code {
        parts.push(step("2", t("Sorulunca bu kodu yaz:", "When it asks, type this code:")));
        parts.push(below(heading(words.clone()).size(env.pick(32.0, 44.0)).into()));
    }
    if door.paste {
        let label =
            t("Girişten sonra sayfanın gösterdiği kod", "The code the page shows afterwards");
        parts.push(
            password("answer", label, &state.typed, |words| All::Sign(Msg::Typed(words)))
                .on_submit(All::Sign(Msg::Send))
                .limit(4096)
                .autofocus(),
        );
    } else {
        parts.push(
            text(t(
                "Girişin bekleniyor. Bitince bu sayfa kendiliğinden değişir.",
                "Waiting for you to sign in. This page changes by itself when you are done.",
            ))
            .size(16.0)
            .ink(Ink::Text2)
            .into(),
        );
    }
    let side = env.pick(260.0, 340.0);
    let mut both: Vec<Node<All>> = Vec::new();
    if let Some(code) = code {
        both.push(picture(&code.picture((side * env.scale) as u32)));
    }
    both.push(column(parts).gap(8.0).width(FILL));
    row(both).gap(env.pick(40.0, 72.0)).items(Align::Start).width(FILL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_reads_the_address() {
        let long = format!("https://auth.example.com/authorize?state={}", "aB3-_".repeat(60));
        for url in ["https://auth.openai.com/codex/device", &long] {
            let (size, dark) = modules(url).unwrap();
            let large = size as usize * 4;
            let mut image = rqrr::PreparedImage::prepare_from_greyscale(large, large, |x, y| {
                if dark[(y / 4) * size as usize + x / 4] { 0 } else { 255 }
            });
            let grids = image.detect_grids();
            assert_eq!(grids.len(), 1);
            assert_eq!(grids[0].decode().unwrap().1, url);
        }
    }

    #[test]
    fn an_endless_address_has_no_square() {
        assert!(modules(&"x".repeat(5000)).is_none());
    }
}
