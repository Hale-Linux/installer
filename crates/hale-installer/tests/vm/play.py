#!/usr/bin/env python3
"""Plays the installer on a real kernel, as the service of the medium, with keys from start to end.

The engine, the network and the disks are played by the scripts in `world/`; everything else is real. Needs
the folder `tests/vm` of the repository `ui`, QEMU, and an unpacked image or medium to take the kernel from.

    make build && make install DESTDIR=out/dest PREFIX=/usr
    play.py --harness ../ui/tests/vm --tree /path/to/tree --dest out/dest --out out/vm [keys again auto broken]
"""

import argparse
import json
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

    def __init__(self, args, name, append="", extra=()):
        from initramfs import Pack
        from machine import GPUS, VBE, Machine

        # The mode the boot menu of the medium asks for on computers with a BIOS: 16 bits per pixel.
        VBE[(1024, 768)] = 0x317
        self.out, self.name, self.count, self.last = Path(args.out), name, 0, None
        pack = Pack(args.tree)
        pack.base()
        pack.systemd()
        pack.add(*(f"usr/bin/{tool}" for tool in ("date", "touch", "cp", "tee", "lsblk", "umount")), "usr/share/zoneinfo")
        pack.folder(args.dest)
        pack.outside(HERE / "world/engine", "usr/libexec/hale/hale-install")
        pack.outside(HERE / "world" / "probe.json", "world/probe.json", 0o644)
        for tool in ("nmcli", "curl"):
            pack.outside(HERE / "world" / tool, f"usr/bin/{tool}")
        pack.text("plan.json", json.dumps(PLAN))
        pack.link(f"{UNIT}/multi-user.target.wants/hale-installer.service", "../hale-installer.service")
        pack.module(*GPUS[args.gpu][2], "usb_storage", "uas", "xhci_pci", "vfat", "nls_cp437", "nls_ascii", "nls_iso8859_1")
        work = self.out / "work" / name
        work.mkdir(parents=True, exist_ok=True)
        initrd = pack.write(work / "initramfs.cpio")
        size = tuple(int(v) for v in args.size.split("x"))
        append = f"rd.live.image systemd.show_status=no {append}"
        self.vm = Machine(pack.vmlinuz, initrd, work, gpu=args.gpu, size=size, append=append, extra=extra)

    def __enter__(self):
        self.vm.shell_ready(240)
        return self

    def __exit__(self, *_):
        self.vm.close()

    def running(self):
        """Whether the pages are there; what they log is worth knowing when not."""
        self.until("systemctl is-active -q hale-installer.service && pidof hale-installer", "the installer runs")
        return self

    def until(self, command, what, seconds=60):
        end = time.time() + seconds
        while time.time() < end:
            code = self.vm.run(f"{command} >/dev/null 2>&1 && echo yes || echo no")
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

    def keys(self, *names):
        self.vm.press(*names)

    def read(self, path):
        return self.vm.run(f"cat {path}")


PLAN = {"version": 1, "language": "en", "disk": {"path": "/dev/vda"}}


def fill_in_the_person(s):
    # On a Turkish keyboard: Işıl Güneş, and twice the password “mavi kapı”.
    s.vm.write("I;il G]ne;")
    s.shot("person")
    s.keys("ret")
    s.vm.write("mav' kapi")
    s.keys("ret")
    s.vm.write("mav' kapi")


def keys(args):
    """Every page with its default answer, first without a network."""
    with Stage(args, "keys") as s:
        s.running()
        s.shot("language")
        s.keys("ret")
        s.shot("network")
        s.keys("ret")
        s.vm.write("yanlis bu")
        s.keys("ret")
        s.until("grep -q delete /run/nmcli", "a wrong password leaves no profile behind")
        s.shot("network-wrong")
        s.vm.press("ctrl", "a")
        s.vm.write("dogru parola")
        s.keys("ret")
        s.until("test -e /run/online", "the right password connects")
        s.shot("disk")
        s.keys("ret")
        s.shot("encryption")
        s.keys("ret")
        s.shot("person-empty")
        fill_in_the_person(s)
        s.keys("ret")
        s.shot("applications")
        s.keys("ret")
        s.shot("memo")
        s.keys("ret")
        s.shot("summary")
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
        s.shot("language")
        for page in ("disk", "encryption", "person-empty"):
            s.keys("ret")
            s.shot(page)
        fill_in_the_person(s)
        for page in ("applications", "memo", "summary"):
            s.keys("ret")
            s.shot(page)
        s.vm.down("ret")
        s.until("test -s /run/plan.json", "the installation began")
        s.vm.up("ret")
        time.sleep(2)
        s.shot("work")
        first, engine = s.vm.run("pidof hale-installer"), s.read("/run/engines")
        s.vm.run(f"kill -SEGV {first}")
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
        # The main action first, then the two links beside it.
        s.keys("tab")
        s.keys("tab")
        s.shot("save-focused")
        s.keys("ret")
        s.shot("saved")
        check("broken: the log is on the stick", b"system failed" in stick.read_bytes())


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="*", default=["keys", "again", "auto", "broken"])
    parser.add_argument("--harness", required=True)
    parser.add_argument("--tree", required=True)
    parser.add_argument("--dest", required=True)
    parser.add_argument("--out", default="out/vm")
    parser.add_argument("--gpu", default="firmware")
    parser.add_argument("--size", default="1024x768")
    args = parser.parse_args()
    sys.path.insert(0, args.harness)
    for scene in args.scenes:
        {"keys": keys, "again": again, "auto": auto, "broken": broken}[scene](args)
    sys.exit(1 if check.bad else 0)


if __name__ == "__main__":
    main()
