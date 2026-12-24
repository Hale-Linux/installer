//! Is there a way to the internet?

use serde::Serialize;

use crate::files::Files;
use crate::runner::{Cmd, Runner};

/// Where the system is downloaded from; nobody else learns that this computer exists.
const REGISTRY: &str = "https://ghcr.io/v2/";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Network {
    /// The server that has the system answers.
    pub online: bool,
    /// A cable is connected.
    pub wired: bool,
    /// There is a Wi-Fi adapter.
    pub wifi: bool,
}

pub fn look(files: &Files, runner: &mut dyn Runner) -> Network {
    const DEVICES: &str = "/sys/class/net";
    let (mut wired, mut wifi) = (false, false);
    for name in files.list(DEVICES) {
        let device = format!("{DEVICES}/{name}");
        // Bridges, tunnels and the loopback have no device behind them.
        if !files.exists(&format!("{device}/device")) {
            continue;
        }
        let ethernet = files.line(&format!("{device}/type")).as_deref() == Some("1");
        if files.exists(&format!("{device}/phy80211"))
            || files.exists(&format!("{device}/wireless"))
        {
            wifi = true;
        } else if ethernet && files.line(&format!("{device}/carrier")).as_deref() == Some("1") {
            wired = true;
        }
    }
    Network { online: has_route(files) && online(runner, REGISTRY), wired, wifi }
}

/// There is a way out of this computer, wherever it leads.
pub fn has_route(files: &Files) -> bool {
    let v4 = files.read("/proc/net/route").unwrap_or_default();
    let v6 = files.read("/proc/net/ipv6_route").unwrap_or_default();
    // Fields: interface, destination, gateway, flags. The default route goes to 0.
    v4.lines().skip(1).any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.get(1) == Some(&"00000000") && fields.first() != Some(&"lo")
    }) || v6.lines().any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.first().is_some_and(|d| d.bytes().all(|b| b == b'0'))
            && fields.get(1) == Some(&"00")
            && fields.last() != Some(&"lo")
    })
}

/// Any answer of the server counts, also a refusal.
pub fn online(runner: &mut dyn Runner, url: &str) -> bool {
    runner
        .call(&Cmd::look("curl").args([
            "--silent",
            "--head",
            "--connect-timeout",
            "4",
            "--max-time",
            "6",
            "--output",
            "/dev/null",
            url,
        ]))
        .is_ok()
}
