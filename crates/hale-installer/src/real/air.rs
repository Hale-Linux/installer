//! Wireless networks through NetworkManager's `nmcli`.
//!
//! The password goes into the file of the connection, never onto a command line. The engine copies
//! these files into the new system, so a file that did not work is taken away again.

use std::fmt::Write;

use hale_install::files::Files;
use hale_install::image::Reference;
use hale_install::probe::{has_route, online};
use hale_install::runner::{Cmd, RunError, Runner};

use super::{output, runner};
use crate::world::{Access, Around, Guard, Image, Net, Refusal};

const CONNECTIONS: &str = "/etc/NetworkManager/system-connections";
/// How long NetworkManager may try, in seconds.
const PATIENCE: &str = "45";
/// How often to ask for the internet after connecting: names may need a moment.
const QUESTIONS: u32 = 4;

/// The page that answers when the system can be downloaded.
fn door(image: &Image) -> String {
    let there = Reference::parse(&image.source).filter(|r| !r.is_here());
    let there = there.map(|r| r.door(image.insecure));
    there.unwrap_or_else(|| "https://ghcr.io/v2/".into())
}

fn nmcli(args: &[&str]) -> Cmd {
    Cmd::look("nmcli").args(args.iter().copied())
}

pub fn around(files: &Files, image: &Image) -> Around {
    // Somebody may have switched it off in the system from before.
    if output(&nmcli(&["-t", "-f", "WIFI", "radio"])).is_some_and(|t| t.trim() == "disabled") {
        let _ = runner().call(&Cmd::act("nmcli").args(["radio", "wifi", "on"]));
    }
    let devices =
        output(&nmcli(&["-t", "-f", "TYPE,STATE,CONNECTION", "device"])).unwrap_or_default();
    let mut found = devices_of(&devices);
    if found.wifi {
        let list =
            ["-t", "-f", "SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "auto"];
        found.networks = networks(&output(&nmcli(&list)).unwrap_or_default());
    }
    found.online = has_route(files) && online(&mut runner(), &door(image));
    found
}

/// Splits a line of `nmcli -t`: `:` separates, `\:` is a colon, `\\` a backslash.
fn fields(line: &str) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut letters = line.chars();
    while let Some(c) = letters.next() {
        match c {
            ':' => all.push(String::new()),
            '\\' => all.last_mut().into_iter().for_each(|f| f.extend(letters.next())),
            c => all.last_mut().into_iter().for_each(|f| f.push(c)),
        }
    }
    all
}

fn devices_of(text: &str) -> Around {
    let mut found = Around::default();
    for line in text.lines() {
        let line = fields(line);
        let field = |n: usize| line.get(n).map(String::as_str).unwrap_or_default();
        let connected = field(1).starts_with("connected");
        match field(0) {
            "wifi" => {
                found.wifi = true;
                if connected {
                    found.joined = Some(field(2).to_owned());
                }
            }
            "ethernet" => found.cable |= connected || field(1).starts_with("connecting"),
            _ => {}
        }
    }
    found
}

/// Every network once, with its strongest station.
fn networks(text: &str) -> Vec<Net> {
    let mut all: Vec<Net> = Vec::new();
    for line in text.lines() {
        let line = fields(line);
        let [name, signal, security, ..] = line.as_slice() else { continue };
        // Those without a name do not want to be listed.
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            continue;
        }
        let strength = signal.trim().parse().unwrap_or(0).min(100);
        let net = Net { name: name.clone(), strength, guard: guard(security) };
        match all.iter_mut().find(|n| n.name == net.name) {
            Some(known) => {
                known.strength = known.strength.max(strength);
            }
            None => all.push(net),
        }
    }
    all.sort_by(|a, b| b.strength.cmp(&a.strength).then_with(|| a.name.cmp(&b.name)));
    all
}

fn guard(security: &str) -> Guard {
    let has = |word: &str| security.split_whitespace().any(|w| w == word);
    if security.contains("802.1X") {
        Guard::Account
    } else if has("WPA1") || has("WPA2") || has("WPA") {
        Guard::Password
    } else if has("WPA3") {
        Guard::Newest
    } else if has("WEP") {
        Guard::Old
    } else {
        Guard::Open
    }
}

/// A value for a key file: a backslash and spaces at the edges have to be written specially.
fn escaped(value: &str) -> String {
    let mut text = String::with_capacity(value.len() + 8);
    let last = value.chars().count().saturating_sub(1);
    for (n, c) in value.chars().enumerate() {
        match c {
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            ' ' if n == 0 || n == last => text.push_str("\\s"),
            c => text.push(c),
        }
    }
    text
}

/// The connection as NetworkManager keeps it.
fn profile(to: &Access, uuid: &str) -> String {
    let ssid = to.name.bytes().fold(String::new(), |mut all, byte| {
        let _ = write!(all, "{byte};");
        all
    });
    let mut text = format!(
        "[connection]\nid={}\nuuid={uuid}\ntype=wifi\n\n[wifi]\nmode=infrastructure\nssid={ssid}\n",
        escaped(&to.name)
    );
    if to.hidden {
        text.push_str("hidden=true\n");
    }
    let secret = escaped(to.password.reveal());
    let _ = match to.guard {
        Guard::Open | Guard::Account => Ok(()),
        Guard::Password => write!(text, "\n[wifi-security]\nkey-mgmt=wpa-psk\npsk={secret}\n"),
        Guard::Newest => write!(text, "\n[wifi-security]\nkey-mgmt=sae\npsk={secret}\n"),
        Guard::Old => write!(text, "\n[wifi-security]\nkey-mgmt=none\nwep-key0={secret}\n"),
    };
    text.push_str("\n[ipv4]\nmethod=auto\n\n[ipv6]\nmethod=auto\n");
    text
}

pub fn join(files: &Files, to: &Access, image: &Image) -> Result<bool, Refusal> {
    // Too short for WPA: NetworkManager would refuse the file without saying why.
    let length = to.password.reveal().len();
    if matches!(to.guard, Guard::Password | Guard::Newest) && !(8..=64).contains(&length) {
        return Err(Refusal::WrongPassword);
    }
    let uuid = files.line("/proc/sys/kernel/random/uuid").ok_or(Refusal::Other)?;
    let path = format!("{CONNECTIONS}/{uuid}.nmconnection");
    let written = files.make_dir(CONNECTIONS, 0o700);
    let written = written.and_then(|()| files.write(&path, profile(to, &uuid).as_bytes(), 0o600));
    if let Err(why) = written {
        eprintln!("{path}: {why}");
        return Err(Refusal::Other);
    }
    let mut runner = runner();
    let up = runner.call(&Cmd::act("nmcli").args(["connection", "load", &path])).and_then(|_| {
        runner.call(&Cmd::act("nmcli").args([
            "--wait",
            PATIENCE,
            "connection",
            "up",
            "uuid",
            &uuid,
        ]))
    });
    if let Err(why) = up {
        let _ = runner.call(&Cmd::act("nmcli").args(["connection", "delete", "uuid", &uuid]));
        let _ = files.remove(&path);
        return Err(match why {
            RunError::Failed(answer) => refusal(&answer.text),
            _ => Refusal::Other,
        });
    }
    let door = door(image);
    for attempt in 0..QUESTIONS {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        if online(&mut runner, &door) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What NetworkManager gives as the reason, in its English words.
fn refusal(text: &str) -> Refusal {
    let text = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    if has(&["secrets were required", "supplicant", "no secrets", "password"]) {
        Refusal::WrongPassword
    } else if has(&["could not be found", "no network with ssid", "not found"]) {
        Refusal::OutOfReach
    } else if has(&["ip configuration", "dhcp"]) {
        Refusal::NoAddress
    } else {
        Refusal::Other
    }
}

#[cfg(test)]
mod tests {
    use hale_ui::Secret;

    use super::*;

    #[test]
    fn lists_every_network_once() {
        let text = "Ev\\: 5G:88:WPA2\nEv\\: 5G:40:WPA2\n:70:WPA2\nKafe:35:\nOkul:60:WPA2 802.1X\nYeni:52:WPA3\nEski:20:WEP\nİki:61:WPA2 WPA3\n";
        let all = networks(text);
        let names: Vec<&str> = all.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Ev: 5G", "İki", "Okul", "Yeni", "Kafe", "Eski"]);
        let guards: Vec<Guard> = all.iter().map(|n| n.guard).collect();
        assert_eq!(
            guards,
            [
                Guard::Password,
                Guard::Password,
                Guard::Account,
                Guard::Newest,
                Guard::Open,
                Guard::Old
            ]
        );
        assert_eq!(all[0].strength, 88);
    }

    #[test]
    fn knows_what_is_plugged_in() {
        let found = devices_of(
            "ethernet:connected:Wired connection 1\nwifi:disconnected:\nloopback:connected (externally):lo\n",
        );
        assert!(found.cable && found.wifi && found.joined.is_none());
        let found = devices_of("wifi:connected:Ev\nethernet:unavailable:\n");
        assert_eq!((found.cable, found.joined.as_deref()), (false, Some("Ev")));
    }

    #[test]
    fn strange_names_and_passwords_survive() {
        let access = Access {
            name: "Çay; Evi=1".into(),
            guard: Guard::Password,
            password: Secret::new(r" a\b;c ".into()),
            hidden: true,
        };
        let text = profile(&access, "u-u");
        assert!(text.contains("ssid=195;135;97;121;59;32;69;118;105;61;49;\n"), "{text}");
        assert!(text.contains("psk=\\sa\\\\b;c\\s\n"), "{text}");
        assert!(text.contains("hidden=true\n"));
        assert!(text.contains("id=Çay; Evi=1\n"));
    }

    #[test]
    fn reasons_are_understood() {
        for (text, why) in [
            (
                "Error: Connection activation failed: Secrets were required, but not provided.",
                Refusal::WrongPassword,
            ),
            (
                "Error: Connection activation failed: 802.1X supplicant took too long to authenticate.",
                Refusal::WrongPassword,
            ),
            (
                "Error: Connection activation failed: The Wi-Fi network could not be found.",
                Refusal::OutOfReach,
            ),
            (
                "Error: Connection activation failed: IP configuration could not be reserved (no available address, timeout, etc.).",
                Refusal::NoAddress,
            ),
            ("Error: Timeout 45 sec expired.", Refusal::Other),
        ] {
            assert_eq!(refusal(text), why, "{text}");
        }
    }

    #[test]
    fn the_door_is_where_the_system_comes_from() {
        let image = |source: &str, insecure| Image {
            source: source.into(),
            target: String::new(),
            insecure,
            spare: None,
        };
        assert_eq!(
            door(&image("docker://10.0.2.2:5000/hale:45", true)),
            "http://10.0.2.2:5000/v2/"
        );
        assert_eq!(door(&image("docker://127.0.0.1:5000/hale:45", true)), "https://ghcr.io/v2/");
    }
}
