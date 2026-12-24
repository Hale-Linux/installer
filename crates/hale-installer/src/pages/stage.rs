//! What every page stands on: the sky of the wallpaper, the horizon, and on it the great ring that closes
//! a little more with every step. A page either takes place inside the ring ([`open`]) or, when it has
//! more to show, on a sheet that stands on the line in front of it ([`on_sheet`]).

use std::cell::RefCell;
use std::rc::Rc;

use hale_ui::prelude::*;
use hale_ui::tokens::{LINE_HAIRLINE, MOTION_SLOW, RADIUS};
use hale_ui::{Halo, Id, Picture, day_sky_around, fade, night_sky_around, picture};

use super::{MOOD_KEY, Page};
use crate::app::{Installer, Msg};

/// Where line and ring are, in logical units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// The upper edge of the line.
    pub line: f32,
    /// Outer radius of the ring. It stands on the line, in the middle.
    pub radius: f32,
    /// The weight of its line.
    pub weight: f32,
}

impl Ground {
    #[must_use]
    pub fn of(env: &Env) -> Self {
        let line = (env.height - env.pick(84.0, 112.0)).round();
        let air = env.pick(24.0, 40.0);
        let radius = ((line - air).min(env.width - 2.0 * air) / 2.0).floor();
        Self { line, radius, weight: env.pick(2.0, 3.0) }
    }

    /// The width of what stands inside the ring.
    #[must_use]
    pub fn inside(&self) -> f32 {
        (self.radius * 1.36).min(620.0).round()
    }

    /// The highest a sheet can be: the crest of the ring rises behind it, with the title in it.
    #[must_use]
    pub fn sheet(&self, env: &Env) -> f32 {
        (2.0 * self.radius - env.pick(120.0, 168.0)).round()
    }

    #[must_use]
    pub fn sheet_width(env: &Env) -> f32 {
        (env.width - 2.0 * env.pick(48.0, 96.0)).min(env.pick(1040.0, 1240.0)).round()
    }
}

/// The skies that were painted, one for each size of screen. Pages move across them in every frame, so they
/// are kept as pixels: 3 MB for a small screen, a third of the time of working them out again.
#[derive(Default)]
pub struct Skies(RefCell<Vec<Sky>>);

struct Sky {
    size: (u32, u32),
    mood: Mood,
    picture: Rc<Picture>,
}

impl Skies {
    fn of(&self, env: &Env, ground: &Ground) -> Rc<Picture> {
        let px = |v: f32| (v * env.scale).round();
        let size = (px(env.width) as u32, px(env.height) as u32);
        let mut all = self.0.borrow_mut();
        if let Some(sky) = all.iter().find(|s| s.size == size && s.mood == env.mood) {
            return Rc::clone(&sky.picture);
        }
        let halo = Halo {
            x: env.width / 2.0 * env.scale,
            y: (ground.line - ground.radius) * env.scale,
            r: ground.radius * env.scale,
        };
        let paint = if env.mood == Mood::Day { day_sky_around } else { night_sky_around };
        let picture = Rc::new(paint(size.0, size.1, halo).kept());
        all.retain(|s| s.size != size);
        // Sizes that are not in use any more, when monitors come and go.
        if all.len() >= 4 {
            all.remove(0);
        }
        all.push(Sky { size, mood: env.mood, picture: Rc::clone(&picture) });
        picture
    }
}

/// What stands below the line and how the ring is.
pub struct Foot {
    ring: RingState,
    word: Words,
    left: Vec<Node<Msg>>,
    right: Vec<Node<Msg>>,
    /// The part of the last gap that closes while a key is held.
    held: f32,
    /// Whether the look can be changed here.
    pub mood: bool,
}

/// How far the person is on the way, as a part of the ring.
fn progress(app: &Installer) -> f32 {
    let (number, of) = app.number();
    number.saturating_sub(1) as f32 / of.max(1) as f32
}

impl Foot {
    /// For a page of the way: how far it is, the way back and the one main action.
    #[must_use]
    pub fn new(app: &Installer, action: impl Into<Node<Msg>>) -> Self {
        let (number, of) = app.number();
        let name = app.page.name();
        let word = if app.is_changing() {
            name
        } else {
            t(
                format!("{}  ·  {number} / {of}", name.tr),
                format!("{}  ·  {number} / {of}", name.en),
            )
        };
        let left = if app.page == Page::Place { Vec::new() } else { vec![back()] };
        let ring = RingState::Progress(progress(app));
        Self { ring, word, left, right: vec![action.into()], held: 0.0, mood: true }
    }

    /// For a page beside the way.
    #[must_use]
    pub fn plain(ring: RingState) -> Self {
        let (left, right) = (Vec::new(), Vec::new());
        Self { ring, word: Words::default(), left, right, held: 0.0, mood: true }
    }

    /// Beside the way, with the ring as it was.
    #[must_use]
    pub fn beside(app: &Installer) -> Self {
        Self::plain(RingState::Progress(progress(app)))
    }

    /// The rest of the ring closes while a key is held.
    #[must_use]
    pub fn held(mut self, part: f32) -> Self {
        self.held = part;
        self
    }

    #[must_use]
    pub fn word(mut self, word: Words) -> Self {
        self.word = word;
        self
    }

    /// Another quiet way on, beside the way back.
    #[must_use]
    pub fn left(mut self, node: impl Into<Node<Msg>>) -> Self {
        self.left.push(node.into());
        self
    }

    /// Something before the main action.
    #[must_use]
    pub fn link(mut self, node: impl Into<Node<Msg>>) -> Self {
        let at = self.right.len().saturating_sub(1);
        self.right.insert(at, node.into());
        self
    }

    #[must_use]
    pub fn right(mut self, node: impl Into<Node<Msg>>) -> Self {
        self.right.push(node.into());
        self
    }
}

/// The way back, with its key.
#[must_use]
pub fn back() -> Node<Msg> {
    row![key_cap("Esc"), link(t("Geri", "Back"), Msg::Back).id("back").size(16.0)]
        .gap(10.0)
        .items(Align::Center)
}

/// The question of a page and one quiet sentence, both in the middle.
#[must_use]
pub fn title(env: &Env, title: Words, under: Words) -> Node<Msg> {
    let head = heading(title).size(env.pick(26.0, 44.0)).center().width(FILL);
    if under.is_empty() {
        return head;
    }
    let under = text(under).size(env.pick(15.0, 18.0)).ink(Ink::Text2).center().width(FILL);
    col![head, under].gap(env.pick(6.0, 10.0)).width(FILL)
}

/// The sentence below the title of a sheet.
#[must_use]
pub fn lead(env: &Env, words: Words) -> Node<Msg> {
    text(words).size(env.pick(15.0, 18.0)).ink(Ink::Text2).into()
}

/// A page inside the ring.
#[must_use]
pub fn open(app: &Installer, env: &Env, foot: Foot, body: impl Into<Node<Msg>>) -> Node<Msg> {
    let ground = Ground::of(env);
    let body = body.into().width(ground.inside());
    // The middle of the ring, a little higher: that is where the eye expects it.
    let place = stack([body.at(Align::Center, Align::Center)])
        .width(FILL)
        .height(2.0 * ground.radius - env.pick(8.0, 16.0));
    whole(app, env, foot, place)
}

/// A page that places its content itself: `body` has the whole ring, from its top to the line.
#[must_use]
pub fn whole(app: &Installer, env: &Env, foot: Foot, body: Node<Msg>) -> Node<Msg> {
    let ground = Ground::of(env);
    let top = ground.line - 2.0 * ground.radius;
    let place = stack([appear(app, env, body)]).width(FILL).pad_each(0.0, top, 0.0, 0.0);
    scene(app, env, foot, place)
}

/// A page on a sheet, with its title above. A `tall` one takes all the height there is, for lists that
/// scroll; the others are as high as their content.
#[must_use]
pub fn on_sheet(
    app: &Installer,
    env: &Env,
    foot: Foot,
    head: Words,
    tall: bool,
    body: impl Into<Node<Msg>>,
) -> Node<Msg> {
    let ground = Ground::of(env);
    let most = ground.sheet(env);
    let line = LINE_HAIRLINE;
    let sheet = stack([body.into().width(FILL)])
        .width(Ground::sheet_width(env))
        .pad_xy(env.pick(32.0, 48.0), env.pick(24.0, 40.0));
    let sheet = if tall { sheet.height(most) } else { sheet.max_height(most) };
    let sheet =
        sheet.back(Ink::Sheet).round_top(RADIUS).edge(Ink::Hairline, [line, line, line, 0.0]);
    let all = col![title(env, head, Words::default()), appear(app, env, sheet)]
        .gap(env.pick(18.0, 28.0))
        .items(Align::Center)
        .width(FILL);
    let place = stack([all.at(Align::Center, Align::End)]).width(FILL).height(ground.line);
    scene(app, env, foot, place)
}

/// Each page comes softly, once.
fn appear(app: &Installer, env: &Env, node: Node<Msg>) -> Node<Msg> {
    let up = env.ease(Id::new(&format!("visit {}", app.visit)), 0.0, 1.0, MOTION_SLOW);
    if up >= 1.0 { node } else { node.opacity(up).shift(0.0, (1.0 - up) * 12.0) }
}

/// Sky, line and ring with what stands there.
#[must_use]
pub fn scene(app: &Installer, env: &Env, foot: Foot, place: Node<Msg>) -> Node<Msg> {
    let ground = Ground::of(env);
    let Foot { ring: state, word, left, right, held, mood } = foot;
    // The two halves of the broken ring would run through the title. At this size it stays whole, red,
    // and stands where the work stopped.
    let broken = state == RingState::Failed;
    let state = match state {
        RingState::Failed => RingState::Progress(app.work.reached()),
        // It grows from step to step, and starts from nothing when the work begins.
        RingState::Progress(part) => {
            let part = env.ease("great", 0.0, part, 1.5 * MOTION_SLOW);
            RingState::Progress(part + (1.0 - part) * held)
        }
        other => other,
    };
    let size = 2.0 * ground.radius;
    let mut great = ring(state).size(size).stroke(ground.weight);
    if broken {
        great = great.ink(Ink::Red);
    }
    let great =
        stack([great.into()]).pad_each((env.width - size) / 2.0, ground.line - size, 0.0, 0.0);
    let ink = env.palette().ring;
    let stops = vec![
        (0.0, ink.fade(0.0)),
        (0.22, ink.fade(0.3)),
        (0.5, ink.fade(0.92)),
        (0.78, ink.fade(0.3)),
        (1.0, ink.fade(0.0)),
    ];
    let line = stack([fade(stops).width(FILL).height(2.0)]).width(FILL).pad_each(
        0.0,
        ground.line,
        0.0,
        0.0,
    );
    let side = env.pick(48.0, 96.0);
    let word = text(word).size(env.pick(14.0, 16.0)).figures().ink(Ink::Text2).lines(1);
    let below = stack([
        row(left).gap(28.0).items(Align::Center).at(Align::Start, Align::Center),
        word.at(Align::Center, Align::Center),
        row(right).gap(28.0).items(Align::Center).at(Align::End, Align::Center),
    ])
    .fill()
    .pad_xy(side, 0.0);
    let below = stack([below]).fill().pad_each(0.0, ground.line + 2.0, 0.0, 0.0);
    let mut layers = vec![picture(&app.skies.of(env, &ground)), great, line, place, below];
    if mood {
        let other = if env.mood == Mood::Day { t("Gece", "Night") } else { t("Gündüz", "Day") };
        let switch =
            row![key_cap(format!("F{MOOD_KEY}")), link(other, Msg::Mood).id("mood").size(14.0)]
                .gap(8.0)
                .items(Align::Center);
        let top = env.pick(24.0, 40.0);
        layers.push(stack([switch.at(Align::End, Align::Start)]).fill().pad_xy(side, top));
    }
    stack(layers).fill()
}
