# Hale installer

Puts Hale on a disk. `hale-install` is the engine that does the work, `hale-installer` the screens a
person sees. The screens start the engine and only talk to it through JSON, as described in
`CONTRACTS.md` (repository `core`), chapter 5. Both are on the installation medium only; the installed
system has nothing from here.

## The engine

```
hale-install probe                      what this computer has
hale-install check < plan.json          is the plan complete and possible?
hale-install run < plan.json            install; one JSON object per line
hale-install run --dry-run < plan.json  only print the commands
hale-install newest < image.json        does the registry have a newer system than the medium?
hale-install skip                       leave out the step that is running, if it can be left out
```

`run` needs root and a live system with the programs and files listed at the top of
`crates/hale-install/src/run.rs`; it looks for them before it writes anything. Its log is
`/run/hale/install.log`. It ends with 0 when Hale is installed, 1 when it failed and 3 when it was
stopped with SIGTERM.

A rule for signatures on the live system (`policy.json` of containers) is obeyed: an image without the
right signature is refused before anything is written.

A medium that carries the system asks the registry for a newer one (`newest`, at most 20 seconds, beside
the pages). A newer one goes into the plan as `image.source`, fixed to its digest, and the one on the
medium as `image.spare`: when the first cannot be had, or its signature is refused, the spare is
installed without an error. The summary says which one it is, and there the person can take the one of the
medium (on a slow line) or the newer one after all.

A medium is used for years, and the system it installs is always the newest one, so the program that
installs is older than what it installs. When that fails at any point, also after the system was unpacked,
the next try takes the one of the medium, with or without a person; what the failed one left on the disk is
cleared away. Only what fails before the system is begun, as with a disk that is gone or in use, changes
nothing about the choice. A program of the new system that does not end is ended after half an hour. A
system in which nobody could log in, because it has no `hale-firstboot` or uses the chosen name itself, is
refused. Flathub's address and key are taken from the new system; the copy in `data/` is for a system
without them, and its key ends on 14 June 2027.

The Memo of the system is the one that gets installed: a new one comes with a new image, and the engine
installs the newest image when there is internet. Only a system that was built with an address and a key of
its own for Memo looks for a newer one after its settings are written (`hale-memo-update`, step `memo`). The
step is shown when something comes or when the look takes longer than a moment. The published images have
neither address nor key, and nobody waits there.

Somebody who chose a model on this computer and has a network gets the engine of Memo right away, as the
step `engine` (`/usr/lib/memo/setup engine`); everybody else gets it at the first start, so it does not make
the installation longer. `hale-install skip` (or the link on the page) ends that step, and what is missing is
fetched at the first start. That is no error either.

The name of the profile picture (`user.picture`) and the look (`look`: `night`, `day` or `auto`) are checked
and passed on in `/etc/hale/firstboot.json`.

`check` and `run` only accept a disk that `probe` has shown since the computer was started, and the
plan has to repeat the `mark` of that disk (`disk.mark`): a hash of what the disk says about itself and
of its partition table. Without it, or when the disk or its partitions are others by now, nothing is
written. Two disks nobody could tell apart are both refused while they are plugged in. The name of a
disk stays with it: another disk that gets `/dev/sdb` later is shown under a name of its own, so a plan
never means a disk the person did not see. `probe` can be called at any time, for example to learn
about the network; while an installation is running it shows no disks.

## The screens

One question per page: language and keyboard, look, internet (only without a connection), disk (not when
there is only one and it is empty), encryption (only on a computer with a battery; the summary offers it
everywhere), person, profile picture, applications, Memo, summary. The sky is the ground of every page, and
the ring in it grows with the steps. The look that is chosen holds for the pages at once and for the installed
system; F2, or the words beside it at the top, changes between night and day from anywhere.

Nothing is written before the summary, and there only after Enter or the pointer was held for two seconds.
Then the ring closes with the progress of the engine, what is happening now stands in it, and beside it a slow
tour shows what Hale can do. What the engine writes down is behind “Details”. Enter goes on with what is
chosen, Esc goes back, Tab and the arrows move inside a page.

The pictures come from `/usr/share/hale/avatars` (`index.json` and PNG files, repository `brand`); without
them the page is left out.

For Memo the person chooses how it thinks and, if wanted, assistants of others. To a subscription they
sign in with a phone, through `/usr/lib/memo/setup login`, or leave it for after the first login. A medium
without that program (part `memo-package-medium`), or one that cannot run it, only offers the latter. What the
sign-in leaves is kept in memory and goes to the engine as `memo.state`; no log and no debug output has it.

`hale-installer.service` shows them on the first terminal of the medium, in place of a login screen
(`Alias=display-manager.service`, which makes the boot screen hand over its picture). Should the
program crash, systemd ends a running installation with it and shows the first page again.

The medium has to have the packages `libinput`, `libxkbcommon`, `xkeyboard-config`, `NetworkManager`
(with `nmcli`), `curl`, `util-linux` and `tzdata`, beside those the engine asks for.

### Without a person

`hale.auto=PLAN` on the kernel command line installs a finished plan, where PLAN is a path or an
address: for tests, and for many computers at once. `hale.auto.end=restart` or `poweroff` says what
comes afterwards. A plan without `image` gets the one of the medium, and one without `disk.mark` that
of the disk which `disk.path`, `disk.serial` (the number on its label) or both of them name. Esc
before the plan has arrived leads to the pages. The journal of the service has a line `page: disk` for
every page that was opened.

### Languages

Turkish and English are written side by side in the code (`t("…", "…")`). German, French, Spanish and
Azerbaijani are in `crates/hale-installer/data/lang/`, one JSON file each with the English text as the key;
`{}` stands for what is filled in. A sentence without a translation is shown in English, and a test fails.
The installed system gets the language, the keyboard and the region that were chosen; the programs of Hale
speak Turkish and English so far, and the first page says so.

## Building

Rust 1.90 or newer.

```
make build                      build/hale-install and build/hale-installer
make check                      format, lints and all tests, without root or network
make choices                    take over the choices about Memo from ../memo-package
make pictures                   every page in Turkish and English, both looks and four sizes: build/pictures
make install DESTDIR=… PREFIX=/usr
cargo test -- --ignored flathub compare data/apps.json with Flathub
```

The kept pictures of the pages are in `crates/hale-installer/tests/pictures`; after a wanted change
`HALE_UI_ACCEPT=1 cargo test -p hale-installer --test pictures` replaces them.
`crates/hale-installer/tests/vm/play.py` plays the service in QEMU with keys from the first page to the
restart, with an engine that only pretends; its scene `medium` does it on the real medium.

## Where things are

| | |
|---|---|
| `crates/hale-install/src/run.rs` | the order of an installation, and what is undone after a failure |
| `…/probe/`, `check.rs` | looking at the computer, checking the plan |
| `…/seen.rs`, `lock.rs` | which disk a name means, and whose turn it is with the disks |
| `…/layout.rs`, `storage.rs` | partitions, encryption, file systems |
| `…/newest.rs`, `image.rs`, `system.rs` | whether there is a newer system, the image in the registry and its signature, `bootc install` and its progress |
| `…/boot.rs`, `menu.rs` | boot loader, firmware entry, other systems in the menu |
| `…/configure.rs`, `memo_update.rs`, `apps.rs` | settings for the first start, a newer Memo where the system has an address for one, applications from Flathub |
| `…/messages.rs` | every sentence a person can read, in Turkish and in English |
| `…/testing/` | a computer that exists only in memory, for the tests |
| `data/apps.json`, `memo.json` | the applications the installer offers; Memo’s choices, a copy of `data/setup.json` in `memo-package`, which `make check` compares when it lies beside this repository |
| `crates/hale-installer/src/app.rs`, `pages/` | the state of the screens and the way through them, one file for each page |
| `…/plan.rs` | the answers, written down for the engine |
| `…/app/way.rs`, `newer.rs` | which pages are needed here, and their order; the newer system or the one of the medium |
| `…/pages/stage.rs`, `tour.rs` | the sky and the ring behind every page; the cards beside the progress |
| `…/tongues.rs`, `data/lang/` | the other languages |
| `…/world.rs`, `real/` | what is outside: the engine, NetworkManager, the sign-in of Memo, a USB stick |
| `…/data/zones.txt` | places with their time zone |

`data/apps.json`: `download` and `installed` are the bytes of the application itself. `needs` names
parts in `shared` that several applications use and that are loaded once; for the size of a
selection add every needed part one time.

## Licence

GPL-3.0-or-later, see `LICENSE`.
