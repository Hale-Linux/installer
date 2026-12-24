//! The way through the pages: which ones are needed here, and what comes before and after each.

use hale_ui::{App, Cx};

use super::{Installer, Msg, Seen};
use crate::pages::{Page, apps, disk, lock, memo, network, person, signin};

impl Installer {
    /// The pages in their order, as far as they are needed here.
    fn way(&self) -> Vec<Page> {
        let mut way = vec![Page::Place, Page::Appearance, Page::Network, Page::Disk, Page::Lock];
        way.extend([Page::Person, Page::Portrait, Page::Apps]);
        way.extend([Page::Memo, Page::Details, Page::SignIn, Page::Summary]);
        way.retain(|page| match page {
            Page::Network => self.net.needed,
            // Whoever wants to look finds both from the last page.
            Page::Disk => {
                self.changing
                    || self.page == Page::Disk
                    || !self.machine().is_some_and(|m| disk::is_clear(&m.disks))
            }
            Page::Lock => self.changing || self.page == Page::Lock || self.lock.is_needed(),
            Page::Portrait => self.portrait.is_needed(),
            Page::Details => self.memo.has_details(),
            Page::SignIn => self.signs_in_here(),
            _ => true,
        });
        way
    }

    /// The person came from the last page to change one thing.
    #[must_use]
    pub fn is_changing(&self) -> bool {
        self.changing
    }

    /// The number of this page and of all. A page with details belongs to the one before.
    #[must_use]
    pub fn number(&self) -> (usize, usize) {
        let way: Vec<Page> =
            self.way().into_iter().filter(|p| !matches!(p, Page::Details | Page::SignIn)).collect();
        if self.changing {
            return (way.len(), way.len());
        }
        let here = match self.page {
            Page::Details | Page::SignIn | Page::Others => Page::Memo,
            Page::Look => Page::Place,
            page => page,
        };
        (way.iter().position(|p| *p == here).map_or(way.len(), |n| n + 1), way.len())
    }

    pub(super) fn go(&mut self, page: Page, cx: &mut Cx<Msg>) {
        // For whoever reads the journal, and for the tests in a machine.
        eprintln!("page: {}", format!("{page:?}").to_lowercase());
        if self.page == Page::SignIn {
            self.sign.leave();
        }
        self.page = page;
        self.visit += 1;
        self.seek_newer(cx);
        cx.unfocus();
        match page {
            Page::Place => self.place.opened(cx),
            Page::Network => network::look(self, cx),
            Page::SignIn => signin::begin(self, cx),
            Page::Disk => {
                if let Seen::Machine(machine) = &self.seen {
                    self.disk.found(&machine.disks);
                }
            }
            _ => {}
        }
    }

    pub(super) fn next(&mut self, cx: &mut Cx<Msg>) {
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
        let more = match self.page {
            Page::Disk => true,
            Page::Memo => self.memo.has_details(),
            Page::Details => self.signs_in_here(),
            _ => false,
        };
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

    pub(super) fn back(&mut self, cx: &mut Cx<Msg>) {
        if self.is_unattended() {
            // Somebody does sit here.
            self.auto = None;
            self.page = Page::Place;
            return self.start(cx);
        }
        if self.page == Page::Others {
            return self.go(Page::Memo, cx);
        }
        if self.changing && !matches!(self.page, Page::Lock | Page::Details | Page::SignIn) {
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
}
