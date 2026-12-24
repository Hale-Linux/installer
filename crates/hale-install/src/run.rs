//! The installation from the first look to the closed disk.

use crate::apps::{self, Catalogue};
use crate::check;
use crate::engine::{Done, Engine, Stop};
use crate::image::{self, Reference};
use crate::layout::{self, Layout, TYPE_ESP, Table, number};
use crate::messages as say;
use crate::plan::{Mode, Plan};
use crate::probe::{Block, Disk, Firmware, Machine, has_route, scan, table_command};
use crate::report::{Shares, Step};
use crate::runner::Cmd;
use crate::storage::{self, TARGET, WORK};
use crate::system::{self, Loader};
use crate::text::Text;
use crate::{boot, configure, memo_engine, memo_update, menu, seen};

/// How an installation ended, for the exit code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    Failed,
    Stopped,
}

impl End {
    #[must_use]
    pub fn code(self) -> i32 {
        match self {
            Self::Done => 0,
            Self::Failed => 1,
            Self::Stopped => 3,
        }
    }
}

/// How far it got: what has to be undone, and what to tell the person.
#[derive(Default)]
struct Trace {
    /// Set the moment before the first write.
    layout: Option<Layout>,
    /// Set the moment before the boot loader goes to an EFI partition of another system.
    esp: Option<boot::Before>,
    /// The new system is on the disk with all its settings.
    complete: bool,
}

/// Programs the live system has to have. Better to know before the disk is erased.
const PROGRAMS: &str = "lsblk sfdisk wipefs udevadm mkfs.vfat mkfs.ext4 mkfs.btrfs btrfs mount \
    umount unshare fstrim sync blockdev df sleep curl skopeo ostree bootc bootupctl";
/// Files `bootc install` reads from the system it runs in: how the new root is put together, and
/// the rules for the labels it writes.
const FILES: [&[&str]; 2] = [
    &["/usr/lib/ostree/prepare-root.conf", "/etc/ostree/prepare-root.conf"],
    &["/etc/selinux/config"],
];
const POLICY: &str = "/etc/selinux/targeted/policy";

pub fn run(e: &mut Engine<'_>, plan: &Plan) -> End {
    let mut trace = Trace::default();
    let result = steps(e, plan, &mut trace);
    let stop = match result {
        Ok(text) => {
            e.report.done(&text);
            return End::Done;
        }
        Err(stop) => stop,
    };
    e.log.line("cleaning up");
    let left = clean_up(e, &trace);
    let cause = match &stop {
        Stop::Cancelled => say::stopped(),
        Stop::Failed(text) => text.clone(),
    };
    e.report.failed(&cause.then(&left));
    if storage::is_cancelled(&stop) { End::Stopped } else { End::Failed }
}

fn steps(e: &mut Engine<'_>, plan: &Plan, trace: &mut Trace) -> Done<Text> {
    let here = Reference::parse(&plan.image.source).is_some_and(|address| address.is_here());
    e.report.start(Step::Partition, &if here { say::opening() } else { say::looking_up() });
    let machine = Machine::look_at_disks(&e.live, e.runner);
    let uefi = machine.firmware == Firmware::Uefi;
    preflight(e, plan, uefi)?;
    let problems = check::choices(plan, &e.live);
    refuse(e, &problems)?;
    let password_hash = configure::password_hash(e, plan)?;
    let found = image::choose(e, &plan.image)?;
    let apps_size = Catalogue::built_in().download_size(&plan.apps);
    let shares = Shares::new(found.size, found.here, apps_size, plan.apps.len());
    e.report.set_shares(if memo_engine::is_wanted(e, plan) {
        shares.with_engine()
    } else {
        shares
    });

    e.go_on()?;
    boot::close_points(e);
    storage::close_leftovers(e)?;
    let result = boot::forget_kept(&e.files);
    e.io("files of an earlier try", result, say::unexpected())?;

    // Asking for the image may have taken a while, so the disk is looked at again right here.
    let machine = Machine::look_at_disks(&e.live, e.runner);
    let problems = check::disk(plan, &machine);
    refuse(e, &problems)?;
    let blocks = scan(&e.live, e.runner);
    let blocks = e.io("lsblk", blocks, say::disk_gone())?;
    let disk = machine.disks.iter().find(|d| d.path == plan.disk.path);
    let is_it = |b: &Block, d: &Disk| b.path() == d.device && seen::mark(b) == d.mark;
    let block = disk.and_then(|d| blocks.iter().find(|b| is_it(b, d)));
    let (Some(block), Some(disk)) = (block, disk) else {
        return Err(e.fail(say::disk_gone(), "the disk is gone"));
    };
    let mode = plan.disk.mode();
    let (layout, shared) = match mode {
        Some(Mode::Erase) => {
            let layout = Layout::erase(block.path(), disk.size, disk.sector, &mut e.id);
            (layout, None)
        }
        Some(Mode::Alongside) => next_to(e, plan, block)?,
        None => return Err(e.fail(say::disk_mode(), "no mode")),
    };
    // The menu stays, a stick that happens to be plugged in does not.
    let stays = |d: &&Disk| if d.path == disk.path { !layout.erase } else { !d.removable };
    let others: Vec<&Disk> = machine.disks.iter().filter(stays).collect();
    let windows_locked = uefi && menu::is_windows_locked(&others);
    let others = if uefi { menu::find(e, &others) } else { Vec::new() };

    e.go_on()?;
    e.report.say(&say::preparing());
    storage::release(e, block)?;
    // Nothing was written so far. From here on the name has to mean the right disk.
    if seen::number(&e.live, block.kname()) != block.seq {
        return Err(e.fail(say::disk_changed(), "another disk has this name now"));
    }
    trace.layout = Some(layout.clone());
    let old: Vec<String> = block.children.iter().map(|b| b.path().to_owned()).collect();
    let layout = storage::partition(e, layout, &old, machine.firmware)?;
    trace.layout = Some(layout.clone());
    e.report.done(&say::disk_ready());

    e.go_on()?;
    e.report.start(Step::Format, &say::formatting());
    let passphrase = plan.disk.encrypt.then_some(&plan.disk.passphrase);
    let devices = storage::format(e, &layout, shared, passphrase)?;
    storage::mount(e, &devices)?;
    e.report.done(&say::disk_ready());

    e.go_on()?;
    e.report.start(Step::System, &system::arriving(&found));
    // The loader for old computers needs a partition of its own and sectors of 512 bytes; next to
    // another system it would also write to the start of the disk.
    let loader = if layout.erase && layout.sector == 512 { Loader::Both } else { Loader::Later };
    let found = system::install(e, plan, found, &devices, loader)?;
    let deployment = configure::deployment(e)?;
    configure::accepts(e, plan, &deployment)?;
    if loader == Loader::Later {
        e.go_on()?;
        e.report.say(&say::boot_loader());
        boot::install_loader(e, &devices, &deployment, &mut trace.esp)?;
    }
    boot::verify(e, &devices, machine.firmware)?;
    e.report.done(&say::system_done());

    e.go_on()?;
    e.report.start(Step::Configure, &say::configuring());
    configure::prepare(e, &deployment, &devices)?;
    if !others.is_empty() {
        let menu = e.files.write(
            &format!("{TARGET}/{}", menu::FILE),
            menu::text(&others).as_bytes(),
            0o644,
        );
        e.io("custom.cfg", menu, say::configure_failed())?;
    }
    configure::write_firstboot(e, plan, &deployment, &password_hash, &plan.apps)?;
    if uefi {
        boot::add_to_list(e, &devices, mode == Some(Mode::Alongside))?;
    }
    boot::prepare_menu(e, &deployment, &plan.locale);
    configure::label(e, &deployment);
    e.run(&Cmd::act("sync").args(["--file-system", TARGET]), say::configure_failed())?;
    trace.complete = true;
    e.report.done(&say::configured());

    memo_update::run(e, &deployment);

    e.report.start(Step::Apps, &say::apps_prepare());
    // A medium that brings the system along is for computers without a network.
    let patience = if found.here && !has_route(&e.live) { 0 } else { apps::PATIENCE };
    let missing =
        apps::install(e, &deployment, &plan.apps, &plan.language, patience, |e, missing| {
            configure::write_firstboot(e, plan, &deployment, &password_hash, missing)
        })?;
    let apps = if missing.is_empty() { say::apps_done() } else { say::apps_later() };
    e.report.done(&apps);

    memo_engine::run(e, plan, &deployment);

    e.report.start(Step::Finish, &say::closing());
    configure::label(e, &deployment);
    configure::keep_log(e, &e.files);
    storage::close(e, &devices)?;
    let mut text = say::finished();
    if !missing.is_empty() {
        let catalogue = Catalogue::built_in();
        let names: Vec<&str> = missing.iter().map(|id| catalogue.name(id)).collect();
        text = text.then(&say::apps_missing(&names));
    }
    if windows_locked {
        text = text.then(&say::windows_locked());
    }
    Ok(text)
}

/// Finds out before the first write whether this live system can do the job at all.
fn preflight(e: &mut Engine<'_>, plan: &Plan, uefi: bool) -> Done {
    let mut programs: Vec<&str> = PROGRAMS.split_whitespace().collect();
    if plan.disk.encrypt {
        programs.push("cryptsetup");
    }
    if uefi {
        programs.push("efibootmgr");
    }
    if !plan.apps.is_empty() {
        programs.push("flatpak");
    }
    let mut missing: Vec<String> = programs
        .into_iter()
        .filter(|program| {
            !crate::runner::PATH.split(':').any(|dir| e.live.is_file(&format!("{dir}/{program}")))
        })
        .map(Into::into)
        .collect();
    for choices in FILES {
        if !choices.iter().any(|file| e.live.is_file(file)) {
            missing.push(choices[0].into());
        }
    }
    if e.live.list(POLICY).is_empty() {
        missing.push(POLICY.into());
    }
    if missing.is_empty() {
        return Ok(());
    }
    let missing = format!("the live system does not have: {}", missing.join(", "));
    if e.dry {
        e.log.line(&missing);
        return Ok(());
    }
    Err(e.fail(say::medium_incomplete(), &missing))
}

fn refuse(e: &mut Engine<'_>, problems: &[check::Problem]) -> Done {
    let Some(first) = problems.first() else {
        return Ok(());
    };
    let fields: Vec<&str> = problems.iter().map(|p| p.field.as_str()).collect();
    Err(e.fail(first.text.clone(), &format!("the plan is wrong in {fields:?}")))
}

/// The layout in free space, and the EFI partition to share: its device and the id of its file
/// system.
fn next_to(
    e: &mut Engine<'_>,
    plan: &Plan,
    block: &Block,
) -> Done<(Layout, Option<(String, String)>)> {
    let disk = block.path();
    let answer = e.run(&table_command(disk), say::disk_gone())?;
    let table = Table::parse(&answer.text);
    let table = e.io("the partition table", table, say::space_mbr())?;
    let space = layout::region(&table.free(), plan.disk.start, plan.disk.size);
    let Some(space) = space.filter(|space| space.size >= layout::MIN_SPACE) else {
        return Err(e.fail(say::space_gone(), "the free space is not there any more"));
    };
    let mut shared = None;
    for part in &block.children {
        let kind = part.parttype.as_deref().unwrap_or_default();
        let is_esp = kind.eq_ignore_ascii_case(TYPE_ESP) && number(disk, part.path()).is_some();
        if let Some(uuid) = part.uuid.clone()
            && is_esp
            && part.mounts().next().is_none()
            && boot::can_share(e, part)
        {
            shared = Some((part.path().to_owned(), uuid));
            break;
        }
    }
    let layout = Layout::alongside(disk, &table, space, shared.is_none(), &mut e.id);
    Ok((layout, shared))
}

/// Closes and undoes what can be undone, and says in what state the disk is.
fn clean_up(e: &mut Engine<'_>, trace: &Trace) -> Text {
    if e.dry {
        return say::nothing_written();
    }
    boot::close_points(e);
    let closed = storage::abandon(e);
    let _ = e.files.remove_tree(&format!("{WORK}/bin"));
    match &trace.layout {
        None => say::nothing_written(),
        Some(_) if trace.complete => say::maybe_incomplete(),
        Some(layout) if layout.erase => say::disk_erased(),
        Some(layout) => {
            let loader = trace.esp.as_ref().is_none_or(|before| boot::take_back(e, before));
            if closed && storage::take_back(e, layout) && loader {
                say::other_untouched()
            } else {
                say::other_untouched_leftover()
            }
        }
    }
}

#[cfg(test)]
#[path = "run_failure_tests.rs"]
mod failure_tests;
#[cfg(test)]
#[path = "leftover_tests.rs"]
mod leftover_tests;
#[cfg(test)]
#[path = "spare_tests.rs"]
mod spare_tests;
#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
