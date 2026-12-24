#!/usr/bin/env python3
"""Plays the installer on a real kernel, as the service of the medium, with keys from start to end.

The engine, the network and the disks are played by the scripts in `world/`; everything else is real. In the scene
`disks` the engine and the disks are real as well. Needs
the folder `tests/vm` of the repository `ui`, QEMU, and an unpacked image or medium to take the kernel from.

    make build && make install DESTDIR=out/dest PREFIX=/usr
    play.py --harness ../ui/tests/vm --tree /path/to/tree --dest out/dest --out out/vm [keys again auto broken disks]

The scene `medium` needs the unpacked medium as the tree. There the engine and the network are the real ones
and the disk is a file: it goes as far as the first download, which it is not allowed to make.
"""

import argparse
import json
import stat
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).parent
UNIT = "usr/lib/systemd/system"


def check(what, good=True):
    print(("ok      " if good else "FAILED  ") + what, flush=True)
    check.bad += not good


check.bad = 0


class Stage:
    """A machine that starts the installer, and a counter for its pictures."""

    memory = 1024

    def __init__(self, args, name, append="", extra=()):
        from machine import GPUS, VBE, Machine

        # The mode the boot menu of the medium asks for on computers with a BIOS: 16 bits per pixel.
        VBE[(1024, 768)] = 0x317
        self.out, self.name, self.count, self.last = Path(args.out), name, 0, None
        self.shared = ()
        pack = self.pack(args)
        pack.module(*GPUS[args.gpu][2])
        work = self.out / "work" / name
        work.mkdir(parents=True, exist_ok=True)
        initrd = pack.write(work / "initramfs.cpio")
        size = tuple(int(v) for v in args.size.split("x"))
        append = f"rd.live.image systemd.show_status=no {append}"
        self.vm = Machine(pack.vmlinuz, initrd, work, gpu=args.gpu, size=size, append=append, extra=(*extra, *self.shared), memory=self.memory)

    def pack(self, args):
        """A small system from the tree, with a world that only pretends."""
        from initramfs import Pack

        pack = Pack(args.tree)
        pack.base()
        pack.systemd()
        pack.add(*(f"usr/bin/{tool}" for tool in ("date", "touch", "cp", "tee", "lsblk", "umount")), "usr/share/zoneinfo")
        # Without it nobody learns the serial number of a disk, or what a stick is formatted with.
        pack.add("usr/lib/udev/rules.d/60-persistent-storage.rules")
        pack.folder(args.dest)
        pack.outside(HERE / "world/engine", "usr/libexec/hale/hale-install")
        pack.outside(HERE / "world" / "probe.json", "world/probe.json", 0o644)
        for tool in ("nmcli", "curl"):
            pack.outside(HERE / "world" / tool, f"usr/bin/{tool}")
        pack.outside(HERE / "world/setup", "usr/lib/memo/setup")
        pack.outside(HERE.parent / "lale.png", "usr/share/hale/avatars/lale.png", 0o644)
        pack.text("usr/share/hale/avatars/index.json", json.dumps([{"name": "lale", "tr": "Lale", "en": "Tulip"}]))
        pack.text("plan.json", json.dumps(PLAN))
        pack.link(f"{UNIT}/multi-user.target.wants/hale-installer.service", "../hale-installer.service")
        pack.module("usb_storage", "uas", "xhci_pci", "vfat", "nls_cp437", "nls_ascii", "nls_iso8859_1")
        return pack

    def __enter__(self):
        try:
            self.vm.shell_ready(600)
        except BaseException:
            self.vm.close()     # nobody else would
            raise
        return self

    def __exit__(self, *_):
        self.vm.close()

    def running(self, seconds=300):
        """Whether the pages are there; what they log is worth knowing when not."""
        self.until("journalctl -u hale-installer -o cat | grep -q ^display:", "the installer has the display", seconds)
        return self

    def until(self, command, what, seconds=60):
        end = time.time() + seconds
        while time.time() < end:
            code = self.vm.run(f"{command} >/dev/null 2>&1 && echo yes || echo no", 120)
            if code.endswith("yes"):
                return check(f"{self.name}: {what}")
            time.sleep(0.5)
        print(self.vm.run("journalctl -b --no-pager -o cat -n 40", check=False))
        check(f"{self.name}: {what}", False)
        raise SystemExit(1)

    def shot(self, what):
        """A picture of the next page. It has to look different from the one before."""
        self.count += 1
        path = self.out / f"{self.name}-{self.count:02}-{what}.png"
        self.vm.shot(path, settle=0.7, unlike=self.last)
        same = self.last is not None and path.read_bytes() == self.last.read_bytes()
        check(f"{self.name}: {what}", not same)
        self.last = path

    def page(self, name, seconds=180):
        """Waits until this page is there: a slow machine is far behind the keys. Then a picture of it."""
        last = "journalctl -u hale-installer -o cat --no-pager | grep ^page: | tail -n 1"
        self.until(f"{last} | grep -qx 'page: {name}'", f"the page {name} is there", seconds)
        self.shot(name)

    def keys(self, *names):
        self.vm.press(*names)

    def write(self, text):
        """Types slowly: a machine that has to share its processor loses keys otherwise."""
        from machine import US

        for c in text:
            self.vm.press(*(["shift", US[c.lower()]] if c.isupper() else [US[c]]), pause=0.12)

    def read(self, path):
        return self.vm.run(f"cat {path}; echo")


class Disks(Stage):
    """The small system with the real engine and real disks."""

    def pack(self, args):
        pack = super().pack(args)
        pack.outside(Path(args.dest, "usr/libexec/hale/hale-install"), "usr/libexec/hale/hale-install")
        pack.add("usr/bin/udevadm", "usr/bin/sfdisk", "usr/bin/mkdir")
        pack.module("virtio_blk")
        return pack


class Medium(Stage):
    """The medium as it is, with the programs of this repository laid over it."""

    memory = 4096

    def pack(self, args):
        from initramfs import Pack

        pack = Pack(args.tree)
        pack.base(udev=False)
        pack.whole()
        lent = Pack(args.lend or args.tree)
        lent.folder(args.dest)
        for name, file in lent.files.items():
            # What was built here, and the libraries the medium does not have yet.
            if stat.S_ISREG(file[0]) and (Path(args.dest, name).exists() or not Path(args.tree, name).exists()):
                pack._folders(f"extra/{name}")
                pack.files[f"extra/{name}"] = file
            elif stat.S_ISLNK(file[0]) and not Path(args.tree, name).exists():
                pack.link(f"extra/{name}", file[1].decode())
        wants = "extra/etc/systemd/system/multi-user.target.wants"
        pack.link(f"{wants}/shell.service", "../shell.service")
        pack.link(f"{wants}/hale-installer.service", f"/{UNIT}/hale-installer.service")
        pack.link("extra/etc/systemd/system/display-manager.service", f"/{UNIT}/hale-installer.service")
        self.shared = pack.share()
        return pack


PLAN = {"version": 1, "language": "en", "disk": {"path": "/dev/vda"}}
# Everything the engine wants to know, except which disk it is.
WHOLE = {
    "version": 1, "language": "tr", "locale": "tr_TR.UTF-8", "timezone": "Europe/Istanbul",
    "keyboard": {"layout": "tr", "variant": ""}, "disk": {"mode": "erase"}, "hostname": "hale", "apps": [],
    "user": {"name": "ada", "full_name": "Ada", "password": "elma armut", "autologin": False},
    "memo": {"mode": "later"},
    "image": {"source": "docker://ghcr.io/hale-linux/hale:45", "target": "ghcr.io/hale-linux/hale:45"},
}


def fill_in_the_person(s):
    # On a Turkish keyboard: Işıl Güneş, and twice the password “mavi kapı”.
    s.write("I;il G]ne;")
    s.shot("person-name")
    s.keys("ret")
    s.write("mav' kapi")
    s.keys("ret")
    s.write("mav' kapi")


def sign_in(s):
    """To the third choice of Memo, and through its pages to the summary."""
    s.keys("down")
    s.keys("down")
    s.keys("ret")
    s.page("details")
    s.keys("ret")
    s.until("grep -q codex /run/setup", "the sign-in begins")
    s.page("signin")
    check(f"{s.name}: only root can look into its folder", s.vm.run("stat -c %a /run/hale/memo-sign-in-0") == "700")
    s.vm.run("touch /run/phone")
    s.until("! ls -d /run/hale/memo-sign-in-*", "nothing of the sign-in is left behind")
    s.shot("signed-in")
    said = s.vm.run("journalctl -b -o cat --no-pager | grep -c geheimes", check=False)
    check(f"{s.name}: the journal does not know it", said.strip().endswith("0"))
    s.keys("ret")
    s.page("summary")


def keys(args):
    """Every page with its default answer, first without a network."""
    with Stage(args, "keys") as s:
        s.running()
        s.page("place")
        for page in ("appearance", "network"):
            s.keys("ret")
            s.page(page)
        s.keys("ret")
        s.write("yanlis bu")
        s.keys("ret")
        s.until("grep -q delete /run/nmcli", "a wrong password leaves no profile behind")
        s.shot("network-wrong")
        s.vm.press("ctrl", "a")
        s.write("dogru parola")
        s.keys("ret")
        s.until("test -e /run/online", "the right password connects")
        s.page("disk")
        for page in ("lock", "person"):
            s.keys("ret")
            s.page(page)
        fill_in_the_person(s)
        for page in ("portrait", "apps", "memo"):
            s.keys("ret")
            s.page(page)
        s.keys("f2")
        s.shot("light")
        sign_in(s)
        s.keys("ret")
        time.sleep(1.0)
        check("keys: a short press starts nothing", "no" == s.vm.run("test -e /run/plan.json && echo yes || echo no"))
        s.vm.down("ret")
        time.sleep(1.2)
        s.shot("held") if args.gpu == "virtio" else None
        s.until("test -s /run/plan.json", "held for two seconds it starts")
        s.vm.up("ret")
        plan = json.loads(s.read("/run/plan.json"))
        check("keys: the plan has the answers", plan["user"]["full_name"] == "Işıl Güneş" and plan["user"]["name"] == "isil")
        check("keys: the password came through", plan["user"]["password"] == "mavi kapı")
        check("keys: the picture and the look go along", plan["user"]["picture"] == "lale" and plan["look"] in ("night", "day", "auto"))
        check("keys: the sign-in goes with the plan", plan["memo"]["state"] == {"files": ["geheimes-zeichen"]})
        check("keys: Windows stays", plan["disk"]["mode"] == "alongside" and plan["disk"]["size"] > 0)
        time.sleep(4)
        s.shot("work")
        s.until("grep -q finish /run/said", "the engine comes to its end", 90)
        s.shot("done")
        # The machine is told to stop instead of starting again.
        s.keys("ret")
        s.vm.process.wait(60)
        check("keys: Enter on the last page restarts the computer")


def again(args):
    """The screens die in the middle of an installation."""
    with Stage(args, "again", append="test.online test.slow") as s:
        s.running()
        s.page("place")
        # A laptop is asked about encryption; the disks of these scenes are not empty.
        for page in ("appearance", "disk", "lock", "person"):
            s.keys("ret")
            s.page(page)
        fill_in_the_person(s)
        for page in ("portrait", "apps", "memo", "summary"):
            s.keys("ret")
            s.page(page)
        s.vm.down("ret")
        s.until("test -s /run/plan.json", "the installation began")
        s.vm.up("ret")
        time.sleep(2)
        s.shot("work")
        first, engine = s.vm.run("pidof hale-installer"), s.read("/run/engines")
        # Not SEGV: Rust looks at the first one itself and goes on when no memory was touched.
        s.vm.run(f"kill -ABRT {first}")
        s.until(f"pidof hale-installer | grep -v -w {first}", "the pages come back")
        s.shot("after-the-crash")
        gone = s.vm.run(f"test -d /proc/{engine} && echo no || echo yes")
        check("again: the engine was stopped, and in an orderly way", gone == "yes" and "stopped" in s.read("/run/said"))
        check("again: no second one runs", s.read("/run/engines") == engine)


def auto(args):
    """Nobody sits there."""
    with Stage(args, "auto", append="hale.auto=/plan.json hale.auto.end=poweroff") as s:
        s.until("test -s /run/plan.json", "the plan arrived")
        plan = json.loads(s.read("/run/plan.json"))
        check("auto: it got the image of the medium", plan["image"]["target"] == "ghcr.io/hale-linux/hale:45")
        time.sleep(3)
        s.shot("work")
        s.vm.process.wait(120)
        check("auto: the computer went off by itself")


def broken(args):
    """The installation fails, and the log goes to a USB stick."""
    stick = Path(args.out) / "work/stick.img"
    stick.parent.mkdir(parents=True, exist_ok=True)
    stick.write_bytes(b"")
    subprocess.run(["truncate", "-s", "64M", stick], check=True)
    subprocess.run(["mkfs.vfat", "-n", "BELLEGIM", stick], check=True, stdout=subprocess.DEVNULL)
    extra = ("-device", "qemu-xhci", "-drive", f"if=none,id=stick,format=raw,file={stick}", "-device", "usb-storage,drive=stick")
    with Stage(args, "broken", append="hale.auto=/plan.json test.fail", extra=extra) as s:
        s.until("grep -q failed /run/said", "the engine gives up")
        s.shot("failed")
        # The main action first, then the switch at the top and the two links beside the action.
        s.keys("tab")
        s.keys("tab")
        s.keys("tab")
        s.shot("save-focused")
        s.keys("ret")
        s.shot("saved")
        check("broken: the log is on the stick", b"system failed" in stick.read_bytes())


def the_right_disk(s):
    """The real probe and the real check, with real disks: only the one that was shown is accepted."""
    disks = {d["path"]: d for d in json.loads(s.vm.run("/usr/libexec/hale/hale-install probe 2>/dev/null", 240))["disks"]}
    first, *twins = [disks[f"/dev/vd{letter}"] for letter in "abc"]
    check(f"{s.name}: the disk has its serial number", first["serial"] == "HALETEST" and first["usable"])
    check(f"{s.name}: neither of two like disks can be chosen", all(not d["usable"] and d["why_not"] for d in twins))

    def answer(disk, mark):
        plan = WHOLE | {"disk": {"mode": "erase", "path": disk["path"], "mark": mark}}
        said = s.vm.run(f"echo '{json.dumps(plan)}' | /usr/libexec/hale/hale-install check 2>/dev/null", 240)
        return [error["field"] for error in json.loads(said).get("errors", [])]

    check(f"{s.name}: the disk that was shown is accepted", answer(first, first["mark"]) == [])
    check(f"{s.name}: a wrong mark is refused", answer(first, first["mark"][::-1]) == ["disk.mark"])
    check(f"{s.name}: no mark is refused", answer(first, "") == ["disk.mark"])
    check(f"{s.name}: one of two like disks is refused", answer(twins[0], twins[0]["mark"]) == ["disk.path"])


def three_disks(args):
    """One with files and a serial number, and two that are the same."""
    work = Path(args.out) / "work"
    work.mkdir(parents=True, exist_ok=True)
    extra = []
    for name, size, serial in (("disk", "64G", ",serial=HALETEST"), ("twin1", "40G", ""), ("twin2", "40G", "")):
        disk = work / f"{name}.img"
        disk.unlink(missing_ok=True)
        subprocess.run(["truncate", "-s", size, disk], check=True)
        extra += ["-drive", f"if=none,id={name},format=raw,file={disk},discard=unmap", "-device", f"virtio-blk-pci,drive={name}{serial}"]
    subprocess.run(["mkfs.ext4", "-q", "-L", "Belgeler", work / "disk.img"], check=True)
    return extra


def disks(args):
    """The real engine looks at real disks and says which one a plan may mean."""
    with Disks(args, "disks", extra=three_disks(args)) as s:
        s.running()
        s.page("place")
        s.keys("ret")
        s.page("appearance")
        s.keys("ret")
        # The real engine sees that this machine has no network; only the pretended NetworkManager has one.
        s.page("network")
        s.keys("ret")
        s.write("dogru parola")
        s.keys("ret")
        s.page("disk")
        the_right_disk(s)


def medium(args):
    """Everything is real, except that the disks are files and nobody lets this machine download the system."""
    extra = ["-netdev", "user,id=net", "-device", "virtio-net-pci,netdev=net", *three_disks(args)]
    with Medium(args, "medium", append="selinux=0", extra=extra) as s:
        s.running()
        s.page("place")
        s.until("nmcli -t -f STATE general | grep -q ^connected", "NetworkManager is connected", 120)
        the_right_disk(s)
        # This machine has no battery, so nobody asks about encryption.
        for page in ("appearance", "disk", "person"):
            s.keys("ret")
            s.page(page)
        fill_in_the_person(s)
        for page in ("portrait", "apps", "memo", "summary"):
            s.keys("ret")
            s.page(page)
        s.vm.down("ret")
        s.until("test -s /run/hale/install.log", "the installation began")
        s.vm.up("ret")
        time.sleep(1.5)
        s.shot("work")
        s.until("grep -q failed /run/hale/install.log || ! pidof hale-install", "it ended", 400)
        time.sleep(2)
        s.shot("failed")
        print(s.vm.run("tail -n 60 /run/hale/install.log; journalctl -u hale-installer -o cat --no-pager | tail -n 20", check=False))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="*", default=["keys", "again", "auto", "broken", "disks"])
    parser.add_argument("--harness", required=True)
    parser.add_argument("--tree", required=True)
    parser.add_argument("--dest", required=True)
    parser.add_argument("--lend", help="another tree, for libraries the medium does not have")
    parser.add_argument("--out", default="out/vm")
    parser.add_argument("--gpu", default="firmware")
    parser.add_argument("--size", default="1024x768")
    args = parser.parse_args()
    sys.path.insert(0, args.harness)
    for scene in args.scenes:
        {"keys": keys, "again": again, "auto": auto, "broken": broken, "disks": disks, "medium": medium}[scene](args)
    sys.exit(1 if check.bad else 0)


if __name__ == "__main__":
    main()
