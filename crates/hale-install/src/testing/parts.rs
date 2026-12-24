//! The disks of the pretended computer.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub number: u32,
    /// In sectors.
    pub start: u64,
    pub size: u64,
    pub kind: String,
    pub uuid: String,
    pub fs: String,
    pub fs_uuid: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub path: String,
    pub serial: String,
    pub bytes: u64,
    pub sector: u64,
    pub label: String,
    /// The id of the partition table.
    pub table: String,
    pub parts: Vec<Part>,
}

/// What goes wrong, at the command with this number among those that change something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    Fail(usize),
    Cancel(usize),
}
