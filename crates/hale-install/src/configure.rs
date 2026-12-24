//! Leaves the person's choices in the new system, for its first start.

use serde::Serialize;
use yescrypt::{PasswordHasher, Yescrypt};

use crate::check;
use crate::engine::{Done, Engine, Stop};
use crate::files::Files;
use crate::messages as say;
use crate::plan::{Keyboard, Plan, Secret, SignIn};
use crate::runner::Cmd;
use crate::storage::{Devices, TARGET};
use crate::target;

const FIRSTBOOT: &str = "etc/hale/firstboot.json";
/// The program of the new system that reads it and makes the account.
pub const READER: &str = "/usr/libexec/hale/hale-firstboot";
const CONNECTIONS: &str = "etc/NetworkManager/system-connections";
pub const DEPLOYMENTS: &str = "/run/hale/install/target/ostree/deploy/default/deploy";
/// What is `/var` in the new system.
pub const VAR: &str = "/run/hale/install/target/ostree/deploy/default/var";

/// The plan as `hale-firstboot` reads it: without disk and image, with a hash instead of the
/// password, and with the applications that are still missing.
#[derive(Serialize)]
struct FirstBoot<'a> {
    version: u32,
    language: &'a str,
    locale: &'a str,
    timezone: &'a str,
    keyboard: &'a Keyboard,
    user: User<'a>,
    #[serde(skip_serializing_if = "str::is_empty")]
    look: &'a str,
    hostname: &'a str,
    apps: &'a [String],
    memo: Memo<'a>,
}

#[derive(Serialize)]
struct User<'a> {
    name: &'a str,
    full_name: &'a str,
    password_hash: &'a str,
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
    agents: &'a [String],
    #[serde(skip_serializing_if = "SignIn::is_empty")]
    state: &'a SignIn,
}

/// Hashes a password the way the new system does it itself (`ENCRYPT_METHOD YESCRYPT`).
pub fn hash(password: &Secret) -> Result<String, String> {
    Yescrypt::default()
        .hash_password(password.reveal().as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| format!("hashing the password: {e}"))
}

/// The root directory of the installed system below its physical root. There has to be exactly one.
pub fn deployment(e: &mut Engine<'_>) -> Done<String> {
    if e.dry {
        return Ok(format!("{DEPLOYMENTS}/DEPLOYMENT.0"));
    }
    let mut found = deployments(&e.files);
    if found.len() > 1 {
        // A system that failed after it was unpacked stays when the one of the medium follows it.
        // ostree removes what the entries of the menu do not name, and `/boot` was emptied before.
        let sysroot = format!("--sysroot={TARGET}");
        e.try_run(&Cmd::act("ostree").args(["admin", "cleanup", &sysroot]));
        found = deployments(&e.files);
    }
    match found.as_slice() {
        [one] => Ok(format!("{DEPLOYMENTS}/{one}")),
        many => {
            Err(e.fail(say::system_failed(), &format!("expected one deployment, found {many:?}")))
        }
    }
}

/// The systems that were unpacked, as the names of their folders.
fn deployments(files: &Files) -> Vec<String> {
    let is_one = |name: &String| {
        name.split_once('.')
            .is_some_and(|(sum, serial)| sum.len() == 64 && serial.parse::<u32>().is_ok())
    };
    files.list(DEPLOYMENTS).into_iter().filter(is_one).collect()
}

/// Can somebody log in to this system? It may be newer than the medium, and use the chosen name for
/// itself by now, or read no settings of an installer any more. Only its first start would notice.
pub fn accepts(e: &mut Engine<'_>, plan: &Plan, deployment: &str) -> Done {
    let reader = format!("{deployment}{READER}");
    if !e.dry && !e.files.is_file(&reader) {
        return Err(e.fail(say::system_failed(), &format!("{reader} is missing")));
    }
    match check::user_name(&plan.user.name, &Files::new(e.files.at(deployment))) {
        Some(taken) => Err(e.fail(taken, "the new system has an account or group of this name")),
        None => Ok(()),
    }
}

/// Writes the settings. `apps` are those the first start still has to install.
pub fn write_firstboot(
    e: &mut Engine<'_>,
    plan: &Plan,
    deployment: &str,
    password_hash: &str,
    apps: &[String],
) -> Done {
    let content = FirstBoot {
        version: plan.version,
        language: &plan.language,
        locale: &plan.locale,
        timezone: &plan.timezone,
        keyboard: &plan.keyboard,
        user: User {
            name: &plan.user.name,
            full_name: plan.user.full_name.trim(),
            password_hash,
            autologin: plan.user.autologin,
            picture: &plan.user.picture,
        },
        look: &plan.look,
        hostname: &plan.hostname,
        apps,
        memo: Memo {
            mode: &plan.memo.mode,
            provider: &plan.memo.provider,
            api_key: plan.memo.api_key.reveal(),
            model: &plan.memo.model,
            service: &plan.memo.service,
            agents: &plan.memo.agents,
            state: &plan.memo.state,
        },
    };
    let json = serde_json::to_vec_pretty(&content);
    let json = e.io("firstboot.json", json, say::configure_failed())?;
    let result = e.files.write(&format!("{deployment}/{FIRSTBOOT}"), &json, 0o600);
    e.io("firstboot.json", result, say::configure_failed())
}

/// Everything beside `firstboot.json`: a place for personal files that can be kept apart, the
/// networks, and the EFI partition.
pub fn prepare(e: &mut Engine<'_>, deployment: &str, devices: &Devices) -> Done {
    let failed = say::configure_failed;
    let result = e.files.make_dir(&format!("{deployment}/etc/hale"), 0o755);
    e.io("etc/hale", result, failed())?;
    home(e)?;
    networks(e, deployment)?;
    if !devices.esp_is_new || !is_only_esp(e, devices) {
        mount_esp(e, deployment, devices)?;
    }
    Ok(())
}

/// Personal files get a subvolume of their own: only then can they be copied in a moment and be
/// brought back without the rest of the system.
fn home(e: &mut Engine<'_>) -> Done {
    let home = format!("{VAR}/home");
    if e.files.exists(&home) {
        if !e.files.list(&home).is_empty() {
            return Ok(());
        }
        e.run(&Cmd::act("rmdir").arg(&home), say::configure_failed())?;
    }
    let create = Cmd::act("btrfs").args(["subvolume", "create", &home]);
    e.run(&create, say::configure_failed())?;
    e.run(&Cmd::act("chmod").args(["0755", &home]), say::configure_failed()).map(drop)
}

/// The networks that were used for the installation, with their passwords.
fn networks(e: &mut Engine<'_>, deployment: &str) -> Done {
    let mut done = Vec::new();
    for dir in ["/etc/NetworkManager/system-connections", "/run/NetworkManager/system-connections"]
    {
        for name in e.live.list(dir) {
            if !name.ends_with(".nmconnection") || done.contains(&name) {
                continue;
            }
            let Some(profile) =
                e.live.read(&format!("{dir}/{name}")).ok().and_then(|p| profile(&p))
            else {
                continue;
            };
            let place = format!("{deployment}/{CONNECTIONS}");
            let result = e.files.make_dir(&place, 0o700).and_then(|()| {
                e.files.write(&format!("{place}/{name}"), profile.as_bytes(), 0o600)
            });
            // Without it the person types the password of the network once more.
            if let Err(why) = result {
                e.log.line(&format!("network {name} is not kept: {why}"));
            }
            done.push(name);
        }
    }
    Ok(())
}

/// A profile without what only held in the live system. Nothing for profiles that were made up
/// for the moment.
fn profile(text: &str) -> Option<String> {
    let mut section = "";
    let (mut kind, mut lines) = ("", Vec::new());
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
        } else if let Some((key, value)) = line.split_once('=') {
            match (section, key.trim()) {
                (".nmmeta", "nm-generated" | "volatile") if value == "true" => return None,
                ("connection", "type") => kind = value,
                // Bound to a person or a device of the live system.
                ("connection", "permissions" | "timestamp" | "interface-name") => continue,
                _ => {}
            }
        }
        if section != ".nmmeta" {
            lines.push(line);
        }
    }
    let kept = ["wifi", "802-11-wireless", "ethernet", "802-3-ethernet", "gsm", "pppoe"];
    kept.contains(&kind).then(|| lines.join("\n") + "\n")
}

fn is_only_esp(e: &mut Engine<'_>, devices: &Devices) -> bool {
    let Ok(blocks) = crate::probe::scan(&e.live, e.runner) else {
        return true;
    };
    let esps = blocks
        .iter()
        .filter(|b| b.path() == devices.disk)
        .flat_map(crate::probe::Block::all)
        .filter(|b| {
            let kind = b.parttype.as_deref().unwrap_or_default();
            kind.eq_ignore_ascii_case(crate::layout::TYPE_ESP)
        });
    esps.count() <= 1
}

/// Updates of the boot loader go to every EFI partition of a disk, except when one of them is
/// mounted at this place. So the others stay untouched for ever.
fn mount_esp(e: &mut Engine<'_>, deployment: &str, devices: &Devices) -> Done {
    let line =
        format!("UUID={} /boot/efi vfat umask=0077,shortname=winnt,nofail 0 2\n", devices.esp_uuid);
    let result = e.files.append(&format!("{deployment}/etc/fstab"), &line);
    e.io("etc/fstab", result, say::configure_failed())?;
    let result = e.files.make_dir(&format!("{TARGET}/boot/efi"), 0o700);
    e.io("boot/efi", result, say::configure_failed())
}

/// Gives the files that were written here the labels the new system expects, and everything in
/// `/boot`: the live system runs without SELinux, so the boot loader's programs leave none. The
/// rest of `/var` is labelled by the first start.
pub fn label(e: &mut Engine<'_>, deployment: &str) {
    const RULES: &str = "/etc/selinux/targeted/contexts/files/file_contexts";
    let places = ["/etc/hale", "/etc/NetworkManager/system-connections", "/etc/fstab", "/var/home"];
    let mut setfiles = target::command(deployment, None).args(["setfiles", "-F", RULES, "/boot"]);
    for place in places {
        let real = place
            .strip_prefix("/var")
            .map_or_else(|| format!("{deployment}{place}"), |rest| format!("{VAR}{rest}"));
        if e.dry || e.files.exists(&real) {
            setfiles = setfiles.arg(place);
        }
    }
    if !e.try_run(&setfiles) {
        e.log.line("the first start has to label the settings itself");
    }
}

/// Keeps the log in the new system, for the case that somebody has to find out what happened.
pub fn keep_log(e: &Engine<'_>, files: &Files) {
    if e.dry {
        return;
    }
    let log = e.live.read(crate::report::LOG).unwrap_or_default();
    let _ = files.make_dir(&format!("{VAR}/log"), 0o755);
    if let Err(why) = files.write(&format!("{VAR}/log/hale-install.log"), log.as_bytes(), 0o600) {
        e.log.line(&format!("the log is not kept: {why}"));
    }
}

/// Hashes the password before anything is written, so that it cannot fail later.
pub fn password_hash(e: &mut Engine<'_>, plan: &Plan) -> Result<String, Stop> {
    let hash = hash(&plan.user.password);
    e.io("password", hash, say::configure_failed())
}

#[cfg(test)]
#[path = "configure_tests.rs"]
mod tests;
