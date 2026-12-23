//! Processor, memory, graphics, battery and firmware, read from the kernel.

use serde::Serialize;

use super::Firmware;
use crate::files::Files;

const PCI_IDS: &str = "/usr/share/hwdata/pci.ids";
const EFIVARS: &str = "/sys/firmware/efi/efivars";
const SECURE_BOOT: &str = "SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Gpu {
    pub vendor: String,
    pub name: String,
}

#[must_use]
pub fn firmware(files: &Files) -> Firmware {
    if files.exists("/sys/firmware/efi") { Firmware::Uefi } else { Firmware::Bios }
}

/// The variable is four bytes of attributes and then one byte: 1 when it is on.
#[must_use]
pub fn secure_boot(files: &Files) -> bool {
    std::fs::read(files.at(&format!("{EFIVARS}/{SECURE_BOOT}")))
        .is_ok_and(|bytes| bytes.get(4) == Some(&1))
}

#[must_use]
pub fn memory_mb(files: &Files) -> u64 {
    let info = files.read("/proc/meminfo").unwrap_or_default();
    info.lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
        .map_or(0, |kb| kb / 1024)
}

/// `Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz` is known to people as `Intel Core i5-8250U`.
#[must_use]
pub fn cpu(files: &Files) -> String {
    let info = files.read("/proc/cpuinfo").unwrap_or_default();
    let name = info
        .lines()
        .find(|line| line.starts_with("model name"))
        .and_then(|line| line.split_once(':'))
        .map_or("", |(_, name)| name);
    let name = name.split(" @ ").next().unwrap_or_default();
    let name = name.split(" with ").next().unwrap_or_default();
    let name = name.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|w| !["CPU", "Processor"].contains(w) && !w.ends_with("-Core"))
        .collect();
    words.join(" ")
}

/// A computer with a battery of its own; the battery of a mouse does not count.
#[must_use]
pub fn battery(files: &Files) -> bool {
    const SUPPLIES: &str = "/sys/class/power_supply";
    files.list(SUPPLIES).iter().any(|name| {
        let read = |what: &str| files.line(&format!("{SUPPLIES}/{name}/{what}"));
        read("type").as_deref() == Some("Battery") && read("scope").as_deref() != Some("Device")
    })
}

#[must_use]
pub fn gpus(files: &Files) -> Vec<Gpu> {
    const DEVICES: &str = "/sys/bus/pci/devices";
    let ids = files.read(PCI_IDS).unwrap_or_default();
    let mut gpus = Vec::new();
    for device in files.list(DEVICES) {
        let hex = |what: &str| {
            let line = files.line(&format!("{DEVICES}/{device}/{what}"))?;
            u32::from_str_radix(line.trim_start_matches("0x"), 16).ok()
        };
        // Class 03 is everything that makes a picture.
        if hex("class").is_none_or(|class| class >> 16 != 0x03) {
            continue;
        }
        if let (Some(vendor), Some(device)) = (hex("vendor"), hex("device")) {
            gpus.push(gpu(&ids, vendor, device));
        }
    }
    gpus
}

fn gpu(ids: &str, vendor: u32, device: u32) -> Gpu {
    let (vendor_name, name) = lookup(ids, vendor, device);
    let brand = match vendor {
        0x10de => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x1af4 | 0x1b36 => "QEMU",
        0x15ad => "VMware",
        0x80ee => "VirtualBox",
        _ => vendor_name,
    };
    let name = if name.is_empty() {
        format!("{vendor:04x}:{device:04x}")
    } else {
        // `AD102 [GeForce RTX 4090]`: people know what is in the brackets.
        name.split_once('[').and_then(|(_, rest)| rest.split(']').next()).unwrap_or(name).to_owned()
    };
    Gpu { vendor: brand.to_owned(), name }
}

/// Finds a device in the list that comes with every distribution: a vendor starts a line, its
/// devices follow with one tab.
fn lookup(ids: &str, vendor: u32, device: u32) -> (&str, &str) {
    let vendor_id = format!("{vendor:04x}  ");
    let device_id = format!("\t{device:04x}  ");
    let mut lines = ids.lines();
    let Some(vendor_name) = lines.find_map(|l| l.strip_prefix(&vendor_id)) else {
        return ("", "");
    };
    let name = lines
        .take_while(|l| l.starts_with(['\t', '#']) || l.is_empty())
        .find_map(|l| l.strip_prefix(&device_id));
    (vendor_name.trim(), name.unwrap_or_default().trim())
}
