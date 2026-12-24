//! The block devices as `lsblk` describes them.

use serde::Deserialize;

use crate::runner::Cmd;

const COLUMNS: &str = "NAME,KNAME,PATH,TYPE,SIZE,MODEL,VENDOR,SERIAL,WWN,TRAN,RM,HOTPLUG,RO,FSTYPE,LABEL,UUID,\
    PARTTYPE,PARTLABEL,PARTUUID,PARTN,PTTYPE,PTUUID,START,LOG-SEC,MAJ:MIN,MOUNTPOINTS";

/// One device with everything that lies on it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Block {
    pub name: Option<String>,
    pub kname: Option<String>,
    pub path: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub size: Option<u64>,
    pub model: Option<String>,
    pub vendor: Option<String>,
    pub serial: Option<String>,
    pub wwn: Option<String>,
    pub tran: Option<String>,
    pub rm: Option<bool>,
    pub hotplug: Option<bool>,
    pub ro: Option<bool>,
    pub fstype: Option<String>,
    pub label: Option<String>,
    pub uuid: Option<String>,
    pub parttype: Option<String>,
    pub partlabel: Option<String>,
    pub partuuid: Option<String>,
    pub partn: Option<u32>,
    pub pttype: Option<String>,
    /// The id of the partition table: a new one with every new table.
    pub ptuuid: Option<String>,
    /// In sectors of 512 bytes, whatever the disk uses.
    pub start: Option<u64>,
    #[serde(rename = "log-sec")]
    pub sector: Option<u64>,
    #[serde(rename = "maj:min")]
    pub number: Option<String>,
    pub mountpoints: Vec<Option<String>>,
    pub children: Vec<Self>,
    /// The kernel's number for this disk, see [`crate::seen`].
    #[serde(skip)]
    pub seq: Option<u64>,
}

impl Block {
    #[must_use]
    pub fn command() -> Cmd {
        Cmd::look("lsblk").args(["--json", "--bytes", "--tree", "--output", COLUMNS])
    }

    pub fn parse(json: &str) -> Result<Vec<Self>, String> {
        #[derive(Deserialize)]
        struct Outer {
            blockdevices: Vec<Block>,
        }
        serde_json::from_str::<Outer>(json)
            .map(|o| o.blockdevices)
            .map_err(|e| format!("lsblk's answer is not understood: {e}"))
    }

    #[must_use]
    pub fn path(&self) -> &str {
        self.path.as_deref().unwrap_or_default()
    }

    #[must_use]
    pub fn kname(&self) -> &str {
        self.kname.as_deref().unwrap_or_default()
    }

    #[must_use]
    pub fn is(&self, kind: &str) -> bool {
        self.kind.as_deref() == Some(kind)
    }

    #[must_use]
    pub fn fs(&self) -> &str {
        self.fstype.as_deref().unwrap_or_default()
    }

    pub fn mounts(&self) -> impl Iterator<Item = &str> {
        self.mountpoints.iter().flatten().map(String::as_str)
    }

    /// This device and everything on it.
    #[must_use]
    pub fn all(&self) -> Vec<&Self> {
        let mut all = vec![self];
        for child in &self.children {
            all.extend(child.all());
        }
        all
    }
}
