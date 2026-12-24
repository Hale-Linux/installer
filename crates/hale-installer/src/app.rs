//! The state of the installer and the way through its pages.

use std::sync::Arc;

use hale_install::files::Files;
use hale_ui::prelude::*;

use crate::auto::{self, Auto, End};
use crate::machine::{Disk, Machine};
use crate::pages::{
    self, Page, apps, disk, end, lock, look, memo, network, person, place, summary, work,
};
use crate::plan;
use crate::splash::Splash;
use crate::world::{Image, Leave, Newest, World};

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
    /// Look at the computer again.
    Look,
    Machine(Result<Arc<Machine>, String>),
    /// Whether the internet has a newer system than the medium.
    Newest(Newest),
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
    world: Arc<dyn World>,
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
    pub work: work::State,
    pub end: end::State,
    pub leaving: bool,
    /// The look of the pages. The plan has no place for it, so it ends with them.
    mood: Mood,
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
            work: work::State::default(),
            end: end::State::default(),
            leaving: false,
            mood: Mood::Night,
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

    /// The pages in their order, as far as they are needed here.
    fn way(&self) -> Vec<Page> {
        let mut way =
            vec![Page::Place, Page::Network, Page::Disk, Page::Lock, Page::Person, Page::Apps];
        way.extend([Page::Memo, Page::Details, Page::Summary]);
        way.retain(|page| match page {
            Page::Network => self.net.needed,
            Page::Details => self.memo.has_details(),
            _ => true,
        });
        way
    }

    /// The number of this page and of all. A page with details belongs to the one before.
    #[must_use]
    pub fn number(&self) -> (usize, usize) {
        let way: Vec<Page> = self.way().into_iter().filter(|p| *p != Page::Details).collect();
        let here = match self.page {
            Page::Details | Page::Others => Page::Memo,
            Page::Look => Page::Place,
            page => page,
        };
        (way.iter().position(|p| *p == here).map_or(way.len(), |n| n + 1), way.len())
    }

    fn go(&mut self, page: Page, cx: &mut Cx<Msg>) {
        // For whoever reads the journal, and for the tests in a machine.
        eprintln!("page: {}", format!("{page:?}").to_lowercase());
        self.page = page;
        self.visit += 1;
        self.seek_newer(cx);
        cx.unfocus();
        match page {
            Page::Place => self.place.opened(cx),
            Page::Network => network::look(self, cx),
            Page::Disk => {
                if let Seen::Machine(machine) = &self.seen {
                    self.disk.found(&machine.disks);
                }
            }
            _ => {}
        }
    }

    fn next(&mut self, cx: &mut Cx<Msg>) {
        if self.page == Page::Others {
            return self.go(Page::Memo, cx);
        }
        let refused = match self.page {
            Page::Network => network::refuse(self),
            Page::Disk => disk::refuse(self),
            Page::Lock => lock::refuse(self),
            Page::Person => person::refuse(self),
            Page::Apps => apps::refuse(self),
            Page::Details => memo::refuse(self),
            _ => None,
        };
        if let Some(component) = refused {
            cx.focus(component);
            return;
        }
        if self.page == Page::Place && self.machine().is_none() {
            return self.go(Page::Look, cx);
        }
        // What was changed may ask for one more answer.
        let more = self.page == Page::Disk || (self.page == Page::Memo && self.memo.has_details());
        if self.changing && !more {
            self.changing = false;
            return self.go(Page::Summary, cx);
        }
        let way = self.way();
        let here = if self.page == Page::Look { Page::Place } else { self.page };
        let next = way.iter().position(|p| *p == here).and_then(|n| way.get(n + 1));
        if let Some(next) = next {
            self.go(*next, cx);
        }
    }

    fn back(&mut self, cx: &mut Cx<Msg>) {
        if self.is_unattended() {
            // Somebody does sit here.
            self.auto = None;
            self.page = Page::Place;
            return self.start(cx);
        }
        if self.page == Page::Others {
            return self.go(Page::Memo, cx);
        }
        if self.changing && !matches!(self.page, Page::Lock | Page::Details) {
            self.changing = false;
            return self.go(Page::Summary, cx);
        }
        let way = self.way();
        let before = match self.page {
            Page::Look => Some(&Page::Place),
            page => {
                way.iter().position(|p| *p == page).and_then(|n| n.checked_sub(1)).map(|n| &way[n])
            }
        };
        if let Some(before) = before {
            self.go(*before, cx);
        }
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

    fn change_mood(&mut self, cx: &mut Cx<Msg>) {
        self.mood = if self.mood == Mood::Day { Mood::Night } else { Mood::Day };
        cx.set_mood(self.mood);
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
            return pages::leaving(env);
        }
        match self.page {
            Page::Place => place::view(self, env),
            Page::Look => look::view(self, env),
            Page::Network => network::view(self, env),
            Page::Disk => disk::view(self, env),
            Page::Lock => lock::view(self, env),
            Page::Person => person::view(self, env),
            Page::Apps => apps::view(self, env),
            Page::Memo => memo::view(self, env),
            Page::Details => memo::details(self, env),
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
            Msg::Start if self.page == Page::Summary => {
                let plan = plan::write(self);
                self.start_work(plan, cx);
            }
            Msg::Start => {}
            Msg::Work(msg) => {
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
            (Code::Escape, Page::Work | Page::Done | Page::Failed) => {}
            (Code::Escape, _) => self.back(cx),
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
