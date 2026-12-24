//! The state of the installer and the way through its pages.

mod way;

use std::sync::Arc;

use hale_install::files::Files;
use hale_ui::prelude::*;

use crate::auto::{self, Auto, End};
use crate::machine::{Disk, Machine};
use crate::pages::appearance::{Cards, Look};
use crate::pages::{
    self, Page, appearance, apps, disk, end, lock, look, memo, network, person, place, portrait,
    signin, stage, summary, work,
};
use crate::plan;
use crate::splash::Splash;
use crate::world::{Avatar, Image, Leave, Newest, World};

/// Everything that can happen.
#[derive(Clone)]
pub enum Msg {
    Next,
    Back,
    /// From the summary to a page; from there it goes straight back.
    Change(Page),
    /// The wish to switch the computer off, and that it is meant.
    Leave(bool),
    Off,
    Restart,
    /// To the other look, light or dark; pressed on the page.
    Mood,
    /// One of the looks, for the pages and for the system.
    Dress(Look),
    /// The pictures a person can choose from, and the one that was chosen.
    Portraits(Vec<Avatar>),
    Portrait(usize),
    /// Look at the computer again.
    Look,
    Machine(Result<Arc<Machine>, String>),
    /// Whether the internet has a newer system than the medium.
    Newest(Newest),
    Sign(signin::Msg),
    /// The plan of an installation nobody watches, and its language.
    Plan(Result<(Secret, Lang), String>),
    Place(place::Msg),
    Net(network::Msg),
    Disk(disk::Msg),
    Lock(lock::Msg),
    Person(person::Msg),
    Apps(apps::Msg),
    Memo(memo::Msg),
    /// The action was held for two seconds: now it counts.
    Start,
    Work(work::Msg),
    End(end::Msg),
    /// The end of an installation nobody watches.
    Goodbye,
}

/// How long the last page of an installation nobody watches stays, in milliseconds.
const GOODBYE: f64 = 3_000.0;

/// What is known about the computer.
pub enum Seen {
    Looking,
    Machine(Arc<Machine>),
    Failed,
}

/// A medium that carries the system asks whether the internet has a newer one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Newer {
    /// Nobody asked yet, or there was no internet.
    Unasked,
    Asking,
    Answered(Newest),
}

/// How often to ask when nobody can tell: the network may only just have come up.
const QUESTIONS: u8 = 3;

pub struct Installer {
    pub world: Arc<dyn World>,
    /// Where the checks look for names that are taken.
    pub files: Files,
    pub page: Page,
    pub seen: Seen,
    /// What the medium installs by itself.
    pub image: Image,
    pub newer: Newer,
    pub place: place::State,
    pub net: network::State,
    pub disk: disk::State,
    pub lock: lock::State,
    pub person: person::State,
    pub apps: apps::State,
    pub memo: memo::State,
    pub sign: signin::State,
    pub work: work::State,
    pub end: end::State,
    pub leaving: bool,
    /// The look of the pages now, and of the system later.
    pub look: Look,
    pub portrait: portrait::State,
    /// What the pages stand on, painted once.
    pub skies: stage::Skies,
    pub cards: Cards,
    /// Counts the pages shown, so that each one can appear softly.
    pub visit: u32,
    /// What was on the screen before.
    splash: Splash,
    /// The person came from the summary to change one thing.
    changing: bool,
    /// Where to go once the computer was looked at again.
    after_look: Option<Page>,
    /// How often the internet was asked for a newer system.
    asked: u8,
    /// Nobody sits here: where the plan lies, and what comes at the end.
    auto: Option<Auto>,
}

impl Installer {
    #[must_use]
    pub fn new(world: Arc<dyn World>, files: Files, lang: Lang) -> Self {
        Self {
            image: world.image(),
            newer: Newer::Unasked,
            world,
            files,
            page: Page::Place,
            seen: Seen::Looking,
            place: place::State::new(lang),
            net: network::State::default(),
            disk: disk::State::default(),
            lock: lock::State::default(),
            person: person::State::default(),
            apps: apps::State::new(),
            memo: memo::State::default(),
            sign: signin::State::default(),
            work: work::State::default(),
            end: end::State::default(),
            leaving: false,
            look: Look::default(),
            portrait: portrait::State::default(),
            skies: stage::Skies::default(),
            cards: Cards::default(),
            visit: 0,
            splash: Splash::default(),
            changing: false,
            after_look: None,
            asked: 0,
            auto: None,
        }
    }

    /// Installs a finished plan without asking anything.
    #[must_use]
    pub fn unattended(mut self, auto: Auto) -> Self {
        self.auto = Some(auto);
        self
    }

    /// Asks the world something beside the screen; the answer comes as a message. Should the
    /// question itself break, `lost` comes instead, so that nobody waits for ever.
    pub fn ask(
        &self,
        cx: &Cx<Msg>,
        lost: Msg,
        question: impl FnOnce(&dyn World) -> Msg + Send + 'static,
    ) {
        let (world, sender) = (Arc::clone(&self.world), cx.sender());
        self.world.spawn(Box::new(move || {
            let answer =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| question(&*world)));
            sender.send(answer.unwrap_or(lost));
        }));
    }

    #[must_use]
    pub fn machine(&self) -> Option<&Machine> {
        match &self.seen {
            Seen::Machine(machine) => Some(machine),
            _ => None,
        }
    }

    #[must_use]
    pub fn chosen_disk(&self) -> Option<&Disk> {
        self.machine()?.disks.get(self.disk.at)
    }

    /// The system that is installed: the one of the medium, unless there is a newer one.
    #[must_use]
    pub fn chosen_image(&self) -> &Image {
        match &self.newer {
            Newer::Answered(Newest::Newer { image, .. }) => image,
            _ => &self.image,
        }
    }

    /// Whether the person can sign in to the chosen subscription right now, with a second device.
    #[must_use]
    pub fn signs_in_here(&self) -> bool {
        self.net.is_online() && self.memo.service().is_some_and(|s| self.sign.is_possible(s))
    }

    /// Asks for a newer system as soon as there is internet; nobody waits for the answer.
    fn seek_newer(&mut self, cx: &Cx<Msg>) {
        let open = matches!(self.newer, Newer::Unasked | Newer::Answered(Newest::Unknown));
        if !open || !self.image.is_here() || !self.net.is_online() || self.asked == QUESTIONS {
            return;
        }
        self.asked += 1;
        self.newer = Newer::Asking;
        let image = self.image.clone();
        self.ask(cx, Msg::Newest(Newest::Unknown), move |world| Msg::Newest(world.newest(&image)));
    }

    fn look(&mut self, cx: &mut Cx<Msg>) {
        self.seen = Seen::Looking;
        self.ask(cx, Msg::Machine(Err("the look at the computer broke off".into())), |world| {
            Msg::Machine(world.probe().map(Arc::new))
        });
    }

    fn found(&mut self, answer: Result<Arc<Machine>, String>, cx: &mut Cx<Msg>) {
        match answer {
            Ok(machine) => {
                self.net.found(machine.network);
                self.disk.found(&machine.disks);
                self.memo.found(&machine);
                self.lock.found(&machine);
                self.seen = Seen::Machine(machine);
                self.seek_newer(cx);
                match self.page {
                    Page::Look => match self.after_look.take() {
                        Some(page) => self.go(page, cx),
                        None => self.next(cx),
                    },
                    Page::Disk => self.go(Page::Disk, cx),
                    _ => {}
                }
            }
            Err(why) => {
                eprintln!("looking at the computer: {why}");
                self.seen = Seen::Failed;
            }
        }
    }

    /// Looks at the computer again and then shows this page.
    pub fn resume(&mut self, page: Page, cx: &mut Cx<Msg>) {
        self.after_look = Some(page);
        self.look(cx);
        self.go(Page::Look, cx);
    }

    /// Everything follows at once.
    fn dress(&mut self, look: Look, cx: &mut Cx<Msg>) {
        self.look = look;
        self.show_look(cx);
    }

    /// `Auto` goes by the clock of the chosen place.
    pub fn show_look(&self, cx: &mut Cx<Msg>) {
        cx.set_mood(self.look.mood(self.place.clock.as_deref()));
    }

    /// The key works everywhere and only knows two looks.
    fn change_mood(&mut self, cx: &mut Cx<Msg>) {
        let day = self.look.mood(self.place.clock.as_deref()) == Mood::Day;
        self.dress(if day { Look::Night } else { Look::Day }, cx);
    }

    fn leave(&self, cx: &Cx<Msg>, how: Leave) {
        self.ask(cx, Msg::Leave(false), move |world| {
            world.leave(how);
            Msg::Leave(false)
        });
    }

    #[must_use]
    pub fn is_unattended(&self) -> bool {
        self.auto.is_some()
    }

    /// Gets the plan of an installation nobody watches.
    pub fn fetch_plan(&mut self, cx: &mut Cx<Msg>) {
        let Some(address) = self.auto.as_ref().map(|auto| auto.plan.clone()) else { return };
        let lost = Msg::Plan(Err("reading the plan broke off".into()));
        self.ask(cx, lost, move |world| {
            // The engine only takes a disk that was shown before.
            Msg::Plan(world.probe().and_then(|machine| {
                let plan = world.fetch(&address)?;
                let mut image = world.image();
                if image.is_here()
                    && machine.network.online
                    && let Newest::Newer { image: newer, .. } = world.newest(&image)
                {
                    image = newer;
                }
                auto::complete(&plan, &image, &machine)
            }))
        });
        self.go(Page::Look, cx);
    }

    /// It is there, or the pages have to ask after all.
    fn take_plan(&mut self, plan: Result<(Secret, Lang), String>, cx: &mut Cx<Msg>) {
        if !self.is_unattended() {
            return;
        }
        match plan {
            Ok((plan, lang)) => {
                cx.set_lang(lang);
                self.start_work(plan, cx);
            }
            Err(why) => {
                eprintln!("the plan cannot be used: {why}");
                self.auto = None;
                self.page = Page::Place;
                self.start(cx);
            }
        }
    }

    /// Hands the plan to the engine.
    fn start_work(&mut self, plan: Secret, cx: &mut Cx<Msg>) {
        self.work = work::State::new(cx.now(), self.chosen_image().is_here());
        self.go(Page::Work, cx);
        let sender = cx.sender();
        self.world
            .install(plan, Box::new(move |news| sender.send(Msg::Work(work::Msg::News(news)))));
    }

    fn content(&self, env: &Env) -> Node<Msg> {
        if self.leaving {
            return pages::leaving(self, env);
        }
        match self.page {
            Page::Place => place::view(self, env),
            Page::Appearance => appearance::view(self, env),
            Page::Look => look::view(self, env),
            Page::Network => network::view(self, env),
            Page::Disk => disk::view(self, env),
            Page::Lock => lock::view(self, env),
            Page::Person => person::view(self, env),
            Page::Portrait => portrait::view(self, env),
            Page::Apps => apps::view(self, env),
            Page::Memo => memo::view(self, env),
            Page::Details => memo::details(self, env),
            Page::SignIn => signin::view(self, env),
            Page::Others => memo::others(self, env),
            Page::Summary => summary::view(self, env),
            Page::Work => work::view(self, env),
            Page::Done => end::done(self, env),
            Page::Failed => end::failed(self, env),
        }
    }
}

impl App for Installer {
    type Msg = Msg;

    fn start(&mut self, cx: &mut Cx<Msg>) {
        cx.set_lang(self.place.language().speaks);
        if self.is_unattended() {
            return self.fetch_plan(cx);
        }
        let keyboard = self.place.keyboard();
        cx.set_keyboard(keyboard.layout, keyboard.variant);
        self.ask(cx, Msg::Portraits(Vec::new()), |world| Msg::Portraits(world.pictures()));
        let possible = |yes| Msg::Sign(signin::Msg::Possible(yes));
        self.ask(cx, possible(false), move |world| possible(world.can_sign_in()));
        self.look(cx);
        self.go(self.page, cx);
    }

    fn view(&self, env: &Env) -> Node<Msg> {
        // The page is always the first of the pile, so that nothing in it changes its name.
        let page = std::iter::once(self.content(env));
        stack(page.chain(self.splash.over(env))).fill()
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Next => self.next(cx),
            Msg::Back => self.back(cx),
            Msg::Newest(answer) => self.newer = Newer::Answered(answer),
            Msg::Change(page) => {
                self.changing |= self.page == Page::Summary;
                self.go(page, cx);
            }
            Msg::Leave(open) => {
                self.leaving = open;
                cx.unfocus();
            }
            Msg::Off => self.leave(cx, Leave::PowerOff),
            Msg::Restart => self.leave(cx, Leave::Restart),
            Msg::Mood => {
                self.change_mood(cx);
                // The pointer took the focus with it; Enter has to mean the page again.
                cx.unfocus();
            }
            Msg::Dress(look) => {
                self.dress(look, cx);
                cx.unfocus();
            }
            Msg::Portraits(all) => self.portrait.found(all),
            Msg::Portrait(at) => {
                self.portrait.pick(at);
                cx.unfocus();
            }
            Msg::Look => self.look(cx),
            Msg::Machine(answer) => self.found(answer, cx),
            Msg::Plan(plan) => self.take_plan(plan, cx),
            Msg::Place(msg) => place::update(self, msg, cx),
            Msg::Net(msg) => network::update(self, msg, cx),
            Msg::Disk(msg) => self.disk.update(&msg),
            Msg::Lock(msg) => self.lock.update(msg),
            Msg::Person(msg) => person::update(self, msg, cx),
            Msg::Apps(msg) => self.apps.update(&msg, cx),
            Msg::Memo(msg) => self.memo.update(msg),
            Msg::Sign(msg) => signin::update(self, msg, cx),
            Msg::Start if self.page == Page::Summary => {
                let plan = plan::write(self);
                self.start_work(plan, cx);
            }
            Msg::Start => {}
            Msg::Work(msg) => {
                if matches!(msg, work::Msg::Skip) && self.work.can_skip() {
                    let world = Arc::clone(&self.world);
                    self.world.spawn(Box::new(move || world.skip()));
                }
                if let Some(page) = self.work.update(msg, cx) {
                    self.go(page, cx);
                    if page == Page::Done
                        && self.auto.as_ref().is_some_and(|auto| auto.end != End::Stay)
                    {
                        cx.after(GOODBYE, Msg::Goodbye);
                    }
                }
            }
            Msg::End(msg) => end::update(self, msg, cx),
            Msg::Goodbye => match self.auto.as_ref().map(|auto| auto.end) {
                Some(End::Restart) => self.update(Msg::End(end::Msg::Restart), cx),
                Some(End::PowerOff) => self.update(Msg::Off, cx),
                _ => {}
            },
        }
    }

    fn key(&mut self, key: &Key, cx: &mut Cx<Msg>) {
        if key.press != Press::Down {
            return;
        }
        match (key.code, self.page) {
            (Code::F(pages::MOOD_KEY), _) if !(key.mods.ctrl || key.mods.alt || key.mods.logo) => {
                self.change_mood(cx);
            }
            (Code::Escape, _) if self.leaving => self.update(Msg::Leave(false), cx),
            (Code::Escape, Page::Place) if self.place.open.is_some() => {
                self.update(Msg::Place(place::Msg::Close), cx);
            }
            (Code::Escape, Page::Place) => self.update(Msg::Leave(true), cx),
            (Code::Escape, Page::Work) if self.work.details => {
                self.update(Msg::Work(work::Msg::Details), cx);
            }
            (Code::Escape, Page::Work | Page::Done | Page::Failed) => {}
            (Code::Escape, _) => self.back(cx),
            (Code::Right | Code::Down, Page::Appearance) => self.dress(self.look.beside(1), cx),
            (Code::Left | Code::Up, Page::Appearance) => self.dress(self.look.beside(-1), cx),
            (Code::Right | Code::Down, Page::Portrait) => self.portrait.turn(1),
            (Code::Left | Code::Up, Page::Portrait) => self.portrait.turn(-1),
            (Code::Right, Page::Apps) => cx.focus("apps"),
            (Code::Left, Page::Apps) => cx.focus("groups"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn messages_can_come_from_other_threads() {
        fn sendable<T: Send>() {}
        sendable::<super::Msg>();
    }
}
