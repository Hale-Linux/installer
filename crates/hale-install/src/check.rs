//! Is the plan complete and possible? Nothing here changes anything.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::apps::Catalogue;
use crate::files::Files;
use crate::layout::{self, MIN_SPACE};
use crate::messages as say;
use crate::plan::{Memo, Mode, Plan};
use crate::probe::Machine;
use crate::text::Text;

pub const PLAN_VERSION: u32 = 1;

/// What is wrong, and in which field of the plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub field: String,
    pub text: Text,
}

impl Problem {
    pub fn new(field: &str, text: Text) -> Self {
        Self { field: field.into(), text }
    }
}

/// Names of accounts and groups that exist in the system or are created by its packages.
const TAKEN: &str = "abrt adm audio avahi avahi-autoipd bin cdrom ceph cgred chrony clevis clock \
    cockpit-ws colord daemon dbus dialout dip disk dnsmasq dockerroot empower etcd flatpak floppy \
    ftp games gdm geoclue greetd greeter haled hale-greeter halt input kmem kube kvm libvirt lock \
    lp mail man mem mysql named news nfsnobody nm-openvpn nobody openvpn operator passim pipewire \
    plasmalogin plugdev polkitd postgres power printadmin proxy qemu rdma render root rpc rpcuser \
    rtkit saned sddm sgx shutdown ssh_keys sshd sssd staff sudo sync sys systemd-bus-proxy \
    systemd-coredump systemd-journal systemd-network systemd-oom systemd-resolve systemd-timesync \
    tape tcpdump tss tty usbmux users utempter utmp uucp video voice wheel www-data";

/// Checks everything that does not depend on the disks.
#[must_use]
pub fn choices(plan: &Plan, live: &Files) -> Vec<Problem> {
    let mut found = Vec::new();
    let mut problem = |field: &str, text: Text| found.push(Problem::new(field, text));

    if plan.version != PLAN_VERSION {
        problem("version", say::plan_version());
    }
    if !["tr", "en"].contains(&plan.language.as_str()) {
        problem("language", say::language());
    }
    if !is_locale(&plan.locale) {
        problem("locale", say::locale());
    }
    if !is_timezone(&plan.timezone, live) {
        problem("timezone", say::timezone());
    }
    let keyboards = Keyboards::read(live);
    if !keyboards.has_layout(&plan.keyboard.layout) {
        problem("keyboard.layout", say::layout());
    } else if !keyboards.has_variant(&plan.keyboard.layout, &plan.keyboard.variant) {
        problem("keyboard.variant", say::variant());
    }
    if let Some(text) = user_name(&plan.user.name, live) {
        problem("user.name", text);
    }
    let full_name = &plan.user.full_name;
    if full_name.chars().count() > 100 || full_name.chars().any(|c| c == ':' || c.is_control()) {
        problem("user.full_name", say::full_name());
    }
    if let Some(text) = password(plan.user.password.reveal()) {
        problem("user.password", text);
    }
    if !is_picture(&plan.user.picture) {
        problem("user.picture", say::picture());
    }
    if !["", "auto", "night", "day"].contains(&plan.look.as_str()) {
        problem("look", say::look());
    }
    if !is_hostname(&plan.hostname) {
        problem("hostname", say::hostname());
    }
    let mut seen = BTreeSet::new();
    for id in &plan.apps {
        if !is_app(id) || !seen.insert(id) {
            problem("apps", say::app_unknown(id));
        }
    }
    if plan.disk.mode().is_none() {
        problem("disk.mode", say::disk_mode());
    }
    if plan.disk.encrypt
        && let Some(text) = passphrase(plan.disk.passphrase.reveal())
    {
        problem("disk.passphrase", text);
    }
    // Without an encrypted connection nobody knows whose system arrives. That is good enough for
    // the medium itself and for tests at home, not for the internet.
    let wrong = |source: &str, insecure: bool| {
        crate::image::Reference::parse(source).is_none_or(|s| insecure && !s.is_near())
    };
    if wrong(&plan.image.source, plan.image.insecure) {
        problem("image.source", say::image_address());
    }
    if plan.image.spare.as_ref().is_some_and(|spare| wrong(&spare.source, spare.insecure)) {
        problem("image.spare", say::image_address());
    }
    if crate::image::Reference::parse(&format!("docker://{}", plan.image.target)).is_none() {
        problem("image.target", say::image_address());
    }
    found.extend(memo(&plan.memo));
    found
}

/// Checks the disk against what is really connected right now.
#[must_use]
pub fn disk(plan: &Plan, machine: &Machine) -> Vec<Problem> {
    let Some(mode) = plan.disk.mode() else {
        return Vec::new(); // reported by `choices`
    };
    let one = |field: &str, text: Text| vec![Problem::new(field, text)];
    if plan.disk.path.is_empty() {
        return one("disk.path", say::disk_none());
    }
    let Some(disk) = machine.disks.iter().find(|d| d.path == plan.disk.path) else {
        // Does another disk have the name now?
        let other = machine.disks.iter().any(|d| d.device == plan.disk.path);
        return one("disk.path", if other { say::disk_changed() } else { say::disk_gone() });
    };
    if let Some(why) = &disk.why_not {
        return one("disk.path", why.clone());
    }
    if !disk.shown {
        return one("disk.path", say::disk_changed());
    }
    // The path only says where to look. Without the mark of the probe that showed this disk nobody
    // knows whether it is the one that was meant.
    if disk.mark.is_empty() || plan.disk.mark != disk.mark {
        return one("disk.mark", say::disk_changed());
    }
    let space = match mode {
        Mode::Erase => disk.size,
        Mode::Alongside => {
            if machine.firmware != crate::probe::Firmware::Uefi {
                return one("disk.mode", say::space_bios());
            }
            if disk.table != "gpt" {
                return one("disk.mode", say::space_mbr());
            }
            let Some(free) = layout::region(&disk.free, plan.disk.start, plan.disk.size) else {
                return one("disk.start", say::space_gone());
            };
            if free.size < MIN_SPACE {
                return one("disk.start", say::space_too_small(free.size, MIN_SPACE));
            }
            free.size
        }
    };
    let apps = Catalogue::built_in().installed_size(&plan.apps);
    if layout::OVERHEAD + layout::SYSTEM_SPACE + apps > space {
        return one("apps", say::apps_too_big());
    }
    Vec::new()
}

/// It becomes part of a path. Whether the new system has the picture shows at its first start, and one
/// that is not there is no error.
pub fn is_picture(name: &str) -> bool {
    let fits = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
    name.len() <= 64 && name.bytes().all(fits)
}

fn is_locale(locale: &str) -> bool {
    let Some(name) = locale.strip_suffix(".UTF-8") else {
        return false;
    };
    let Some((language, country)) = name.split_once('_') else {
        return false;
    };
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && country.len() == 2
        && country.bytes().all(|b| b.is_ascii_uppercase())
}

fn is_timezone(zone: &str, live: &Files) -> bool {
    const ZONES: &str = "/usr/share/zoneinfo";
    let well_formed = zone.len() <= 64
        && !zone.is_empty()
        && zone.split('/').count() <= 3
        && zone.split('/').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"_+-".contains(&b))
        });
    // A live system without the zone files leaves the last word to the new system.
    well_formed && (!live.exists(ZONES) || live.is_file(&format!("{ZONES}/{zone}")))
}

fn is_hostname(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name != "localhost"
}

/// A Flatpak application id: at least three parts of letters, digits, `_` and `-`.
#[must_use]
pub fn is_app(id: &str) -> bool {
    id.len() <= 255
        && id.split('.').count() >= 3
        && id.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
}

/// Why nobody can have this name. `system` is the one whose own accounts are looked at.
#[must_use]
pub fn user_name(name: &str, system: &Files) -> Option<Text> {
    if name.is_empty() {
        return Some(say::user_empty());
    }
    let well_formed = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !well_formed {
        return Some(say::user_letters());
    }
    if name.len() > 31 {
        return Some(say::user_long());
    }
    let taken = TAKEN.split_whitespace().any(|t| t == name)
        || name.starts_with("systemd-")
        || ["/etc/passwd", "/usr/lib/passwd", "/etc/group", "/usr/lib/group"]
            .iter()
            .filter_map(|file| system.read(file).ok())
            .any(|text| text.lines().any(|l| l.split(':').next() == Some(name)));
    taken.then(|| say::user_taken(name))
}

fn password(password: &str) -> Option<Text> {
    let length = password.chars().count();
    match length {
        0 => Some(say::password_empty()),
        _ if password.chars().any(char::is_control) => Some(say::password_control()),
        1..=5 => Some(say::password_short()),
        257.. => Some(say::password_long()),
        _ => None,
    }
}

/// The disk password is typed before the system runs, with a keymap of the text console. Only
/// plain ASCII is certain to give the same bytes there as on the installer's screen.
fn passphrase(passphrase: &str) -> Option<Text> {
    if !passphrase.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
        return Some(say::passphrase_letters());
    }
    match passphrase.len() {
        0..=7 => Some(say::passphrase_short()),
        129.. => Some(say::passphrase_long()),
        _ => None,
    }
}

fn memo(memo: &Memo) -> Vec<Problem> {
    let mut found = Vec::new();
    let word = |s: &str, more: &[u8]| {
        s.len() <= 128 && s.bytes().all(|b| b.is_ascii_alphanumeric() || more.contains(&b))
    };
    match memo.mode.as_str() {
        "free" | "local" | "later" => {}
        "subscription" => {
            if !crate::memo::SETUP.has_service(&memo.service) {
                found.push(Problem::new("memo.service", say::memo_service()));
            }
        }
        "agents" if memo.agents.is_empty() => {
            found.push(Problem::new("memo.agents", say::memo_agents()));
        }
        "agents" => {}
        "key" => {
            if memo.provider.is_empty() || !word(&memo.provider, b"._-") {
                found.push(Problem::new("memo.provider", say::memo_provider()));
            }
            let key = memo.api_key.reveal();
            if key.is_empty() || key.len() > 1024 || !key.bytes().all(|b| b.is_ascii_graphic()) {
                found.push(Problem::new("memo.api_key", say::memo_key()));
            }
        }
        _ => found.push(Problem::new("memo.mode", say::memo_mode())),
    }
    if !word(&memo.model, b"._:/@+-") {
        found.push(Problem::new("memo.model", say::memo_model()));
    }
    let is_signed_in = memo.mode == "subscription"
        && memo.state.is_object()
        && crate::memo::SETUP.signs_in_here(&memo.service);
    if !memo.state.is_empty() && !is_signed_in {
        found.push(Problem::new("memo.state", say::memo_state()));
    }
    let mut seen = BTreeSet::new();
    if !memo.agents.iter().all(|id| crate::memo::SETUP.has_agent(id) && seen.insert(id)) {
        found.push(Problem::new("memo.agents", say::memo_agents()));
    }
    found
}

/// The keyboard layouts the new system knows, as far as the live system can tell.
struct Keyboards(Option<Vec<(String, String)>>);

impl Keyboards {
    /// Pairs of layout and variant; the plain layout has an empty variant.
    fn read(live: &Files) -> Self {
        let list =
            ["/usr/share/xkeyboard-config-2/rules/evdev.lst", "/usr/share/X11/xkb/rules/evdev.lst"]
                .iter()
                .find_map(|path| live.read(path).ok());
        let Some(list) = list else {
            return Self(None);
        };
        let mut section = "";
        let mut known = Vec::new();
        for line in list.lines() {
            if let Some(name) = line.strip_prefix('!') {
                section = name.trim();
                continue;
            }
            let mut words = line.split_whitespace();
            let (Some(first), Some(second)) = (words.next(), words.next()) else {
                continue;
            };
            match section {
                "layout" => known.push((first.to_owned(), String::new())),
                "variant" => {
                    if let Some(layout) = second.strip_suffix(':') {
                        known.push((layout.to_owned(), first.to_owned()));
                    }
                }
                _ => {}
            }
        }
        Self((!known.is_empty()).then_some(known))
    }

    fn has_layout(&self, layout: &str) -> bool {
        self.has(layout, "")
    }

    fn has_variant(&self, layout: &str, variant: &str) -> bool {
        self.has(layout, variant)
    }

    fn has(&self, layout: &str, variant: &str) -> bool {
        let word = |s: &str| {
            s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        };
        !layout.is_empty()
            && word(layout)
            && word(variant)
            && self
                .0
                .as_ref()
                .is_none_or(|known| known.iter().any(|(l, v)| l == layout && v == variant))
    }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
