//! Where does it go, and what happens to what is there?

use hale_ui::prelude::*;

use super::stage::{Foot, on_sheet};
use crate::app::{Installer, Msg as All};
use crate::machine::{Disk, Kind, Machine};
use crate::words::{list, size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The whole disk, everything on it goes.
    #[default]
    Erase,
    /// Into the free space, nothing else is touched.
    Alongside,
}

#[derive(Clone)]
pub enum Msg {
    Pick(usize),
    Mode(usize),
}

#[derive(Default)]
pub struct State {
    /// The chosen disk in the list of the machine.
    pub at: usize,
    /// What the person wants; possible or not depends on the disk.
    wanted: Option<Mode>,
    picked: bool,
}

impl State {
    /// A new look at the computer: the choice stays when the disk is still there.
    pub fn found(&mut self, disks: &[Disk]) {
        if !self.picked || disks.get(self.at).is_none_or(|d| !d.usable) {
            // A stick somebody forgot is not where a system belongs.
            let inside = disks.iter().position(|d| d.usable && !d.removable);
            self.at = inside.or_else(|| disks.iter().position(|d| d.usable)).unwrap_or(0);
            self.picked = false;
        }
    }

    /// How the disk is used. Next to another system when there is one and room for both: nobody
    /// loses anything by pressing Enter too quickly.
    #[must_use]
    pub fn mode(&self, disk: Option<&Disk>) -> Mode {
        let Some(disk) = disk.filter(|d| d.space().is_some()) else { return Mode::Erase };
        self.wanted.unwrap_or(if disk.contents().is_empty() {
            Mode::Erase
        } else {
            Mode::Alongside
        })
    }

    pub fn update(&mut self, msg: &Msg) {
        match *msg {
            Msg::Pick(row) => {
                self.at = row;
                self.picked = true;
                self.wanted = None;
            }
            Msg::Mode(row) => {
                self.wanted = Some(if row == 0 { Mode::Alongside } else { Mode::Erase })
            }
        }
    }
}

/// Nobody has to be asked: there is one disk inside the computer and nothing to be seen on it. The last
/// page says what happens to it, and there it can still be changed.
#[must_use]
pub fn is_clear(disks: &[Disk]) -> bool {
    // A built-in disk that cannot be used has a reason, and the page tells it.
    let mut worth = disks.iter().filter(|d| d.usable || !d.removable);
    let (one, more) = (worth.next(), worth.next());
    one.is_some_and(|d| d.usable && !d.removable && d.contents().is_empty()) && more.is_none()
}

pub fn refuse(app: &mut Installer) -> Option<&'static str> {
    app.chosen_disk().is_none_or(|d| !d.usable).then_some("disks")
}

/// The height of a row with two lines.
const ROW: f32 = 68.0;

#[must_use]
pub fn view(app: &Installer, env: &Env) -> Node<All> {
    let title = t("Hale nereye kurulsun?", "Where should Hale go?");
    let again = || link(t("Yeniden bak", "Look again"), All::Look).id("again").size(16.0);
    let Some(disk) = app.chosen_disk() else {
        let body = Node::from(note(
            Tone::Care,
            t("Bu bilgisayarda disk görünmüyor.", "No disk can be seen in this computer."),
            t(
                "Disk yeni takıldıysa kabloları kontrol et. Bazı dizüstülerde BIOS’taki “RAID” ya da “VMD” ayarı diski gizler; “AHCI” seçince görünür.",
                "If the disk is new, check its cables. On some laptops a setting in the BIOS called “RAID” or “VMD” hides the disk; with “AHCI” it can be seen.",
            ),
        ));
        let main = action(t("Devam", "Continue"), All::Next).enabled(false);
        return on_sheet(app, env, Foot::new(app, main).link(again()), title, false, body);
    };
    let rows: Vec<_> = app.machine().map(rows).unwrap_or_default();
    let count = rows.len() as f32;
    let picker =
        choice("disks", rows, Some(app.disk.at), |row| All::Disk(Msg::Pick(row))).autofocus();
    // The list never pushes the consequences off the page.
    let most = env.pick(3.0, 5.0) + if disk.usable && disk.space().is_some() { 0.0 } else { 1.0 };
    let picker = if count > most { picker.height(ROW * most) } else { picker };
    let mut body = vec![picker];
    if disk.usable {
        body.push(bar(disk));
        body.push(consequences(app, disk, app.disk.mode(Some(disk))));
    }
    let main = action(t("Devam", "Continue"), All::Next).enabled(disk.usable);
    let foot = Foot::new(app, main).link(again());
    on_sheet(app, env, foot, title, false, column(body).gap(env.pick(16.0, 28.0)))
}

fn rows(machine: &Machine) -> Vec<hale_ui::Item> {
    machine.disks.iter().map(|disk| row_of(disk, machine.name_of(disk))).collect()
}

fn row_of(disk: &Disk, name: Words) -> hale_ui::Item {
    let detail = match (&disk.why_not, disk.contents()) {
        (Some(why), _) => why.clone(),
        (None, there) if there.is_empty() => t("Üzerinde bir şey görünmüyor", "It looks empty"),
        (None, there) => t(format!("Üzerinde: {}", there.tr), format!("On it: {}", there.en)),
    };
    let name = if disk.removable {
        t(format!("{} (USB)", name.tr), format!("{} (USB)", name.en))
    } else {
        name
    };
    item(name).detail(detail).right(size(disk.size)).icon(Icon::Disk).off(!disk.usable)
}

/// What is on the disk now. A bar has room for a handful of names.
fn bar(disk: &Disk) -> Node<All> {
    const NAMES: usize = 5;
    let mut pieces = disk.pieces();
    while pieces.len() > NAMES {
        // The smallest two neighbours become one.
        let at =
            (1..pieces.len()).min_by_key(|i| pieces[i - 1].size + pieces[*i].size).unwrap_or(1);
        let gone = pieces.remove(at);
        let kept = &mut pieces[at - 1];
        kept.size += gone.size;
        kept.kind = if kept.kind == Kind::Free { gone.kind } else { kept.kind };
        kept.name = t("Diğer bölümler", "Other partitions");
    }
    disk_bar(pieces.into_iter().map(|piece| {
        let ink = match piece.kind {
            Kind::System => Some(Ink::Text2),
            Kind::Data => Some(Ink::Text3),
            Kind::Helper => Some(Ink::Border),
            Kind::Free => None,
        };
        segment(piece.name, piece.size, ink)
    }))
}

/// What happens to it, said before anybody has to ask.
fn consequences(app: &Installer, disk: &Disk, mode: Mode) -> Node<All> {
    let there = disk.contents();
    let gone = if there.is_empty() {
        note(
            Tone::Plain,
            t("Diskin tamamı kullanılır.", "The whole disk is used."),
            t(
                "Üzerinde gözden kaçan bir şey varsa o da silinir.",
                "If there is something on it that cannot be seen, it is erased as well.",
            ),
        )
    } else {
        let more = if disk.is_member() {
            t(
                "Geri getirilemez. Birlikte çalıştığı disklerdeki dosyalar da açılamaz hale gelebilir.",
                "It cannot be brought back. Files on the disks that work together with it may become unreadable, too.",
            )
        } else {
            t(
                "Geri getirilemez. Gereken dosyaları önce başka bir diske al.",
                "It cannot be brought back. Copy what you need to another disk first.",
            )
        };
        let what =
            t(format!("Silinecek: {}.", there.tr), format!("This will be erased: {}.", there.en));
        note(Tone::Care, what, more)
    };
    let Some(space) = disk.space() else {
        let has_hint = !there.is_empty() && !disk.is_member();
        let why = if has_hint { no_room(app) } else { Words::default() };
        return col![gone, text(why).size(14.0).ink(Ink::Text2)].gap(12.0).width(FILL);
    };
    let systems = disk.systems();
    let others = if systems.is_empty() { there.clone() } else { list(&systems) };
    let free = size(space.size);
    let rows = vec![
        item(t("Yanına kur", "Install next to it"))
            .detail(t(
                format!("{} boş yere kurulur; {} olduğu gibi kalır", free.tr, others.tr),
                format!("Goes into {} of free space and leaves {} as it is", free.en, others.en),
            ))
            .right(&free),
        item(t("Tüm diski kullan", "Use the whole disk"))
            .detail(t(format!("Silinir: {}", there.tr), format!("Erased: {}", there.en)))
            .right(size(disk.size)),
    ];
    let at = usize::from(mode == Mode::Erase);
    let picker = choice("mode", rows, Some(at), |row| All::Disk(Msg::Mode(row)));
    let after = if mode == Mode::Erase {
        gone
    } else {
        note(
            Tone::Good,
            t("Hiçbir şey silinmez.", "Nothing is erased."),
            t(
                "Bilgisayar açılırken hangi sistemin başlayacağını seçebilirsin.",
                "When the computer starts you can choose which system you want.",
            ),
        )
    };
    col![Node::from(picker), after].gap(16.0).width(FILL)
}

/// Why it cannot go next to what is there.
fn no_room(app: &Installer) -> Words {
    let least = size(hale_install::layout::MIN_SPACE);
    if app.machine().is_some_and(|m| m.firmware == "bios") {
        return t(
            "Bu bilgisayar eski yöntemle (BIOS) açıldığı için başka bir sistemin yanına kurulamaz.",
            "This computer starts the old way (BIOS), so Hale cannot go next to another system.",
        );
    }
    t(
        format!(
            "Yanına kurmak için diskte en az {} bölümlenmemiş yer gerekir. Windows’ta Disk Yönetimi’nden bir bölümü küçültüp geri gelebilirsin.",
            least.tr
        ),
        format!(
            "To install next to it, the disk needs {} that belong to no partition. In Windows you can shrink one in Disk Management and come back.",
            least.en
        ),
    )
}
