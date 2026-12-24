//! The answers of the person, written down for the engine (`CONTRACTS.md`, chapter 5).

use hale_install::check::{self, Problem};
use hale_install::plan::Plan;
use hale_ui::Secret;
use serde::Serialize;

use crate::app::Installer;
use crate::pages::disk::Mode;
use crate::world::{Image, SignIn};

#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    language: &'a str,
    locale: &'a str,
    timezone: &'a str,
    keyboard: Keyboard<'a>,
    disk: Disk<'a>,
    user: User<'a>,
    hostname: &'a str,
    apps: Vec<&'a str>,
    memo: Memo<'a>,
    look: &'a str,
    image: &'a Image,
}

#[derive(Serialize)]
struct Keyboard<'a> {
    layout: &'a str,
    variant: &'a str,
}

#[derive(Serialize)]
struct Disk<'a> {
    mode: &'static str,
    path: &'a str,
    mark: &'a str,
    start: u64,
    size: u64,
    encrypt: bool,
    passphrase: &'a str,
}

#[derive(Serialize)]
struct User<'a> {
    name: &'a str,
    full_name: &'a str,
    password: &'a str,
    autologin: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    picture: &'a str,
}

#[derive(Serialize)]
struct Memo<'a> {
    mode: &'a str,
    provider: &'a str,
    api_key: &'a str,
    model: &'a str,
    service: &'a str,
    agents: Vec<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<&'a SignIn>,
}

/// The plan as JSON. It holds the passwords, so it only ever goes to the engine's standard input.
#[must_use]
pub fn write(app: &Installer) -> Secret {
    let language = app.place.language();
    let keyboard = app.place.keyboard();
    let disk = app.chosen_disk();
    let mode = app.disk.mode(disk);
    let region =
        disk.and_then(|d| d.space()).filter(|_| mode == Mode::Alongside).unwrap_or_default();
    let (provider, api_key, model) = app.memo.details();
    let written = Written {
        version: check::PLAN_VERSION,
        language: language.speaks.code(),
        locale: language.locale,
        timezone: app.place.zone().id,
        keyboard: Keyboard { layout: keyboard.layout, variant: keyboard.variant },
        disk: Disk {
            mode: if mode == Mode::Alongside { "alongside" } else { "erase" },
            path: disk.map(|d| d.path.as_str()).unwrap_or_default(),
            mark: disk.map(|d| d.mark.as_str()).unwrap_or_default(),
            start: region.start,
            size: region.size,
            encrypt: app.lock.on,
            passphrase: if app.lock.on { app.lock.first.reveal() } else { "" },
        },
        user: User {
            name: &app.person.account,
            full_name: app.person.full_name.trim(),
            password: app.person.password.reveal(),
            autologin: app.person.autologin,
            picture: app.portrait.name(),
        },
        hostname: &app.person.computer,
        apps: app.apps.ids(),
        memo: Memo {
            mode: app.memo.mode(),
            provider,
            api_key: api_key.reveal(),
            model,
            service: app.memo.service().map_or("", |s| s.id.as_str()),
            agents: app.memo.agents().map(|a| a.id.as_str()).collect(),
            state: app.memo.service().and_then(|s| app.sign.done(&s.id)).map(|(_, state)| state),
        },
        look: app.look.name(),
        image: app.chosen_image(),
    };
    // Large enough that it does not grow: a buffer that grows leaves copies behind.
    let mut text = Vec::with_capacity(64 << 10);
    if serde_json::to_writer(&mut text, &written).is_err() {
        text.clear();
    }
    Secret::new(String::from_utf8(text).unwrap_or_default())
}

/// What the engine would refuse, asked before the person goes on.
#[must_use]
pub fn problems(app: &Installer) -> Vec<Problem> {
    match Plan::read(write(app).reveal().as_bytes()) {
        Ok(plan) => check::choices(&plan, &app.files),
        Err(_) => Vec::new(),
    }
}
