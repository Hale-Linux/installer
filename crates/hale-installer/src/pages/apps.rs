//! Which applications from the start?

use hale_install::apps::{App as Entry, Catalogue};
use hale_install::layout::{OVERHEAD, SYSTEM_SPACE};
use hale_ui::prelude::*;

use super::disk::Mode;
use super::{frame, question};
use crate::app::{Installer, Msg as All};
use crate::words::{count, size};

#[derive(Clone)]
pub enum Msg {
    Group(usize),
    /// A row in the open group.
    Toggle(usize),
}

pub struct State {
    list: &'static Catalogue,
    group: usize,
    /// One entry for each application of the catalogue.
    chosen: Vec<bool>,
    /// Somebody tried to go on with more than fits.
    refused: bool,
}

impl State {
    #[must_use]
    pub fn new() -> Self {
        let list = Catalogue::built_in();
        Self {
            list,
            group: 0,
            chosen: list.apps.iter().map(|a| a.selected).collect(),
            refused: false,
        }
    }

    /// The applications of a group with their number in the catalogue.
    fn group(&self, group: usize) -> impl Iterator<Item = (usize, &'static Entry)> + use<> {
        let id = self.list.groups.get(group).map(|g| g.id.as_str());
        self.list.apps.iter().enumerate().filter(move |(_, a)| Some(a.group.as_str()) == id)
    }

    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        self.entries().map(|a| a.name.as_str()).collect()
    }

    #[must_use]
    pub fn ids(&self) -> Vec<&'static str> {
        self.entries().map(|a| a.id.as_str()).collect()
    }

    fn entries(&self) -> impl Iterator<Item = &'static Entry> {
        self.list.apps.iter().zip(&self.chosen).filter(|(_, on)| **on).map(|(a, _)| a)
    }

    /// Bytes to download and bytes on the disk, with what the applications share.
    #[must_use]
    pub fn sizes(&self) -> (u64, u64) {
        let ids: Vec<String> = self.entries().map(|a| a.id.clone()).collect();
        (self.list.download_size(&ids), self.list.installed_size(&ids))
    }

    pub fn update(&mut self, msg: &Msg, cx: &mut Cx<All>) {
        self.refused = false;
        match *msg {
            Msg::Group(row) => {
                self.group = row;
                cx.to_top("apps");
            }
            Msg::Toggle(row) => {
                if let Some((at, _)) = self.group(self.group).nth(row) {
                    self.chosen[at] = !self.chosen[at];
                }
            }
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

/// What is left on the disk when everything is installed. `None` when it does not fit.
fn left(app: &Installer) -> Option<u64> {
    let disk = app.chosen_disk()?;
    let space = match app.disk.mode(Some(disk)) {
        Mode::Erase => disk.size,
        Mode::Alongside => disk.space()?.size,
    };
    space.checked_sub(OVERHEAD + SYSTEM_SPACE + app.apps.sizes().1)
}

pub fn refuse(app: &mut Installer) -> Option<&'static str> {
    app.apps.refused = left(app).is_none();
    app.apps.refused.then_some("apps")
}

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let state = &app.apps;
    let groups: Vec<_> = state
        .list
        .groups
        .iter()
        .enumerate()
        .map(|(n, group)| {
            let on = state.group(n).filter(|(at, _)| state.chosen[*at]).count();
            let row = item(t(group.name.tr.clone(), group.name.en.clone()));
            if on > 0 { row.right(on.to_string()) } else { row }
        })
        .collect();
    let rows: Vec<_> = state
        .group(state.group)
        .map(|(_, a)| {
            item(a.name.clone())
                .detail(t(a.line.tr.clone(), a.line.en.clone()))
                .right(size(a.download))
        })
        .collect();
    let on: Vec<bool> = state.group(state.group).map(|(at, _)| state.chosen[at]).collect();
    let under = t(
        "İşaretlediklerin kurulumla birlikte gelir. Hepsini sonradan da kurabilir ya da kaldırabilirsin.",
        "What you tick comes with the installation. You can add or remove all of it later.",
    );
    let lists = row![
        choice("groups", groups, Some(state.group), |row| All::Apps(Msg::Group(row)))
            .width(if env.width < 1200.0 { 214.0 } else { env.pick(270.0, 340.0) })
            .autofocus(),
        choices("apps", rows, on, |row| All::Apps(Msg::Toggle(row))).height(FILL).width(FILL),
    ]
    .gap(if env.width < 1200.0 { 20.0 } else { env.pick(28.0, 56.0) })
    .items(Align::Start)
    .fill();
    let body = col![
        question(env, t("Hangi uygulamalar gelsin?", "Which applications do you want?"), under),
        lists,
        total(app)
    ]
    .gap(env.pick(18.0, 28.0));
    frame(app, env, body, Vec::new(), action(t("Devam", "Continue"), All::Next).into())
}

/// The sum below the lists.
fn total(app: &Installer) -> Node<All> {
    let state = &app.apps;
    let (download, installed) = state.sizes();
    let chosen = state.names().len();
    let what = if chosen == 0 {
        t("Hiçbir uygulama seçilmedi", "No application is chosen")
    } else {
        count(chosen, "uygulama", "application", "applications")
    };
    let mut parts = vec![text(what).size(16.0).strong().into()];
    if chosen > 0 {
        let (down, there) = (size(download), size(installed));
        let sizes = t(
            format!("{} iner, {} yer tutar", down.tr, there.tr),
            format!("{} to download, {} on the disk", down.en, there.en),
        );
        parts.push(text(sizes).size(16.0).figures().ink(Ink::Text2).into());
    }
    parts.push(spring());
    match left(app) {
        Some(bytes) => {
            let bytes = size(bytes);
            let words = t(
                format!("Diskte {} boş kalır", bytes.tr),
                format!("{} stay free on the disk", bytes.en),
            );
            parts.push(text(words).size(16.0).figures().ink(Ink::Text2).into());
        }
        None => {
            let ink = if state.refused { Ink::Red } else { Ink::Orange };
            let words = t(
                "Bu kadarı diske sığmaz, birkaçını çıkar",
                "This does not fit on the disk, take some off",
            );
            parts.push(text(words).size(16.0).strong().ink(ink).into());
        }
    }
    row(parts).gap(16.0).items(Align::Baseline).width(FILL)
}
