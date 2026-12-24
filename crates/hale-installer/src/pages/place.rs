//! Which language, which keyboard, which clock?

use std::rc::Rc;

use hale_ui::prelude::*;

use super::finder::Finder;
use super::{frame, question, quiet, setting};
use crate::app::{Installer, Msg as All};
use crate::places::{KEYBOARDS, Keyboard, LANGUAGES, Language, Zone, zones};

/// How often the clock on the page is set, in milliseconds.
const CLOCK: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Keyboard,
    Zone,
}

#[derive(Clone)]
pub enum Msg {
    Language(usize),
    Open(What),
    Search(String),
    Pick(usize),
    Take,
    Close,
    Try(String),
    Tick,
    Clock(usize, Option<String>),
}

pub struct State {
    language: usize,
    keyboard: usize,
    zone: usize,
    /// Chosen by the person: a new language no longer changes them.
    own_keyboard: bool,
    own_zone: bool,
    tried: String,
    /// The time in the zone, when somebody knows it.
    clock: Option<String>,
    ticking: bool,
    zones: Rc<Vec<Zone>>,
    pub open: Option<Open>,
}

/// The long list that is open, and what to go back to.
pub struct Open {
    what: What,
    finder: Finder,
    before: usize,
}

impl State {
    #[must_use]
    pub fn new(lang: Lang) -> Self {
        let language = usize::from(lang == Lang::En);
        let mut state = Self {
            language,
            keyboard: 0,
            zone: 0,
            own_keyboard: false,
            own_zone: false,
            tried: String::new(),
            clock: None,
            ticking: false,
            zones: Rc::new(zones()),
            open: None,
        };
        state.follow();
        state
    }

    #[must_use]
    pub fn language(&self) -> &'static Language {
        &LANGUAGES[self.language]
    }

    #[must_use]
    pub fn keyboard(&self) -> &'static Keyboard {
        &KEYBOARDS[self.keyboard]
    }

    #[must_use]
    pub fn zone(&self) -> &Zone {
        &self.zones[self.zone]
    }

    /// Keyboard and clock follow the language, until the person knows better.
    fn follow(&mut self) {
        if !self.own_keyboard {
            self.keyboard = self.language().keyboard();
        }
        if !self.own_zone {
            self.zone = self.zones.iter().position(|z| z.id == self.language().zone).unwrap_or(0);
        }
    }

    pub fn opened(&mut self, cx: &mut Cx<All>) {
        if !self.ticking {
            self.ticking = true;
            cx.after(0.0, All::Place(Msg::Tick));
        }
    }

    fn finder(&self, what: What) -> Finder {
        match what {
            What::Keyboard => {
                Finder::new(KEYBOARDS.len(), self.keyboard, rank_of_keyboard, keyboard_item)
            }
            What::Zone => {
                let zones = &self.zones;
                Finder::new(
                    zones.len(),
                    self.zone,
                    |i, s| zones[i].rank(s),
                    |i| zone_item(&zones[i]),
                )
            }
        }
    }
}

fn rank_of_keyboard(row: usize, search: &str) -> Option<u8> {
    KEYBOARDS[row].rank(search)
}

fn keyboard_item(row: usize) -> hale_ui::Item {
    item(KEYBOARDS[row].name())
}

fn zone_item(zone: &Zone) -> hale_ui::Item {
    item(&zone.city).right(&zone.country)
}

pub fn update(app: &mut Installer, msg: Msg, cx: &mut Cx<All>) {
    let state = &mut app.place;
    let (keyboard, zone) = (state.keyboard, state.zone);
    match msg {
        Msg::Language(row) if row < LANGUAGES.len() => {
            state.language = row;
            state.follow();
            cx.set_lang(state.language().speaks);
        }
        Msg::Language(_) => {}
        Msg::Open(what) => {
            let before = if what == What::Keyboard { keyboard } else { zone };
            state.open = Some(Open { what, finder: state.finder(what), before });
            cx.unfocus();
        }
        Msg::Search(search) => {
            let Some(open) = &mut state.open else { return };
            match open.what {
                What::Keyboard => {
                    open.finder.look_for(search, KEYBOARDS.len(), rank_of_keyboard, keyboard_item)
                }
                What::Zone => {
                    let zones = &state.zones;
                    open.finder.look_for(
                        search,
                        zones.len(),
                        |i, s| zones[i].rank(s),
                        |i| zone_item(&zones[i]),
                    );
                }
            }
            show(state);
            cx.to_top("found");
        }
        Msg::Pick(row) => {
            if let Some(open) = &mut state.open {
                open.finder.at = Some(row);
            }
            show(state);
        }
        Msg::Take => {
            if let Some(open) = state.open.take_if(|open| open.finder.chosen().is_some()) {
                match open.what {
                    What::Keyboard => state.own_keyboard = true,
                    What::Zone => state.own_zone = true,
                }
                cx.focus(if open.what == What::Keyboard { "keyboard" } else { "zone" });
            }
        }
        Msg::Close => {
            if let Some(open) = state.open.take() {
                match open.what {
                    What::Keyboard => state.keyboard = open.before,
                    What::Zone => state.zone = open.before,
                }
                cx.focus(if open.what == What::Keyboard { "keyboard" } else { "zone" });
            }
        }
        Msg::Try(text) => state.tried = text,
        Msg::Tick => {
            state.ticking = app.page == super::Page::Place;
            if state.ticking {
                cx.after(CLOCK, All::Place(Msg::Tick));
                set_clock(app, cx);
            }
            return;
        }
        Msg::Clock(of, time) => {
            if of == state.zone {
                state.clock = time;
            }
        }
    }
    let state = &mut app.place;
    if state.keyboard != keyboard {
        cx.set_keyboard(state.keyboard().layout, state.keyboard().variant);
    }
    if state.zone != zone {
        state.clock = None;
        set_clock(app, cx);
    }
}

/// What is picked in the open list counts at once, so that it can be tried.
fn show(state: &mut State) {
    let Some(open) = &state.open else { return };
    let row = open.finder.chosen().unwrap_or(open.before);
    match open.what {
        What::Keyboard => state.keyboard = row,
        What::Zone => state.zone = row,
    }
}

fn set_clock(app: &Installer, cx: &Cx<All>) {
    let (row, id) = (app.place.zone, app.place.zone().id);
    app.ask(cx, All::Place(Msg::Clock(row, None)), move |world| {
        All::Place(Msg::Clock(row, world.clock(id)))
    });
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.place;
    if let Some(open) = &state.open {
        return list(app, env, open);
    }
    let languages: Vec<_> = LANGUAGES.iter().map(|l| item(l.name)).collect();
    let left = col![
        choice("language", languages, Some(state.language), |row| All::Place(Msg::Language(row)))
            .autofocus(),
        text(state.language().note).size(14.0).ink(Ink::Text2).pad_each(20.0, 12.0, 0.0, 0.0),
    ]
    .width(FILL);
    let change = |id: &'static str, what| {
        link(t("Değiştir", "Change"), All::Place(Msg::Open(what))).id(id).into()
    };
    let right = col![
        setting(
            t("Klavye", "Keyboard"),
            state.keyboard().name(),
            change("keyboard", What::Keyboard)
        ),
        trial(state),
        setting(t("Saat dilimi", "Time zone"), zone_words(state), change("zone", What::Zone)),
        appearance(env),
    ]
    .gap(env.pick(22.0, 32.0))
    .width(env.pick(400.0, 520.0));
    let body = col![
        question(
            env,
            t("Hangi dili konuşuyorsun?", "Which language do you speak?"),
            Words::default()
        ),
        row![left, right].gap(env.pick(56.0, 120.0)).items(Align::Start).width(FILL),
    ]
    .gap(env.pick(24.0, 44.0));
    frame(app, env, body, Vec::new(), action(t("Devam", "Continue"), All::Next).into())
}

/// Light or dark, also here in the middle of the first page, where nobody can miss it.
fn appearance(env: &Env) -> Node<All> {
    let (now, other) = if env.mood == Mood::Day {
        (t("Açık", "Light"), t("Koyuya geç", "Switch to dark"))
    } else {
        (t("Koyu", "Dark"), t("Açığa geç", "Switch to light"))
    };
    setting(t("Görünüm", "Appearance"), now, link(other, All::Mood).id("appearance").into())
}

fn trial(state: &State) -> Node<All> {
    field("try", t("Burada dene", "Try it here"), &*state.tried, |text| All::Place(Msg::Try(text)))
        .placeholder(t("ı i ş ğ ü ö ç @ ? /", "a z y @ # ? / -"))
        .hint(t("Yazdıkların hiçbir yere gitmez.", "What you type here goes nowhere."))
        .limit(40)
        .into()
}

/// `İstanbul, Türkiye, saat 05:31`.
fn zone_words(state: &State) -> Words {
    let zone = state.zone();
    let place = |city: &str, country: &str| {
        if city == country { city.to_owned() } else { format!("{city}, {country}") }
    };
    let (tr, en) = (place(&zone.city.tr, &zone.country.tr), place(&zone.city.en, &zone.country.en));
    match &state.clock {
        Some(time) => t(format!("{tr}, saat {time}"), format!("{en}, {time}")),
        None => t(tr, en),
    }
}

/// The long list of keyboards or places.
fn list(app: &Installer, env: &Env, open: &Open) -> Node<All> {
    let state = &app.place;
    let pick = |row| All::Place(Msg::Pick(row));
    let search = |text| All::Place(Msg::Search(text));
    let (title, left, right) = match open.what {
        What::Keyboard => (
            t("Klavyeni seç", "Choose your keyboard"),
            open.finder.view(t("Ara", "Search"), t("Örneğin Türkçe F", "For example Dvorak"), search, pick),
            col![
                trial(state),
                text(t(
                    "Kiril ya da Arap harfli gibi ikinci bir klavyeyi kurulumdan sonra Ayarlar’dan ekleyebilirsin.",
                    "A second keyboard, such as a Cyrillic or an Arabic one, can be added in the settings after the installation.",
                ))
                .size(14.0)
                .ink(Ink::Text2),
            ]
            .gap(20.0),
        ),
        What::Zone => (
            t("Neredesin?", "Where are you?"),
            open.finder.view(t("Ara", "Search"), t("Şehir ya da ülke", "City or country"), search, pick),
            col![
                heading(state.clock.clone().unwrap_or_default()).size(env.pick(62.0, 92.0)),
                text(&state.zone().city).size(18.0).medium(),
                text(t("Saat orada şu an bu olmalı.", "It should be this time there now.")).size(14.0).ink(Ink::Text2),
            ]
            .gap(8.0),
        ),
    };
    let body = col![
        question(env, title, Words::default()),
        row![left, right.width(env.pick(360.0, 480.0))]
            .gap(env.pick(56.0, 120.0))
            .items(Align::Start)
            .fill(),
    ]
    .gap(env.pick(16.0, 28.0));
    let close = quiet(link(t("Vazgeç", "Cancel"), All::Place(Msg::Close)).id("close"));
    let take =
        action(t("Seç", "Choose"), All::Place(Msg::Take)).enabled(open.finder.chosen().is_some());
    frame(app, env, body, vec![close], take.into())
}
