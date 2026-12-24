# Hale installer

Puts Hale on a disk. This repository has the engine; the screens start it and only talk to it
through JSON, as described in `CONTRACTS.md` (repository `core`), chapter 5.

```
hale-install probe                      what this computer has
hale-install check < plan.json          is the plan complete and possible?
hale-install run < plan.json            install; one JSON object per line
hale-install run --dry-run < plan.json  only print the commands
```

`run` needs root and a live system with the programs and files listed at the top of
`crates/hale-install/src/run.rs`; it looks for them before it writes anything. Its log is
`/run/hale/install.log`. It ends with 0 when Hale is installed, 1 when it failed and 3 when it was
stopped with SIGTERM.

A rule for signatures on the live system (`policy.json` of containers) is obeyed: an image without the
right signature is refused before anything is written.

`check` and `run` only accept a disk that `probe` has shown since the computer was started. Its name
stays with it: another disk that gets `/dev/sdb` later is shown under a name of its own, so a plan
never means a disk the person did not see. `probe` can be called at any time, for example to learn
about the network; while an installation is running it shows no disks.

## Building

Rust 1.90 or newer.

```
make build                      build/hale-install
make check                      format, lints and all tests, without root or network
make install DESTDIR=… PREFIX=/usr
cargo test -- --ignored flathub compare data/apps.json with Flathub
```

## Where things are

| | |
|---|---|
| `crates/hale-install/src/run.rs` | the order of an installation, and what is undone after a failure |
| `…/probe/`, `check.rs` | looking at the computer, checking the plan |
| `…/seen.rs`, `lock.rs` | which disk a name means, and whose turn it is with the disks |
| `…/layout.rs`, `storage.rs` | partitions, encryption, file systems |
| `…/image.rs`, `system.rs` | the image in the registry and its signature, `bootc install` and its progress |
| `…/boot.rs`, `menu.rs` | boot loader, firmware entry, other systems in the menu |
| `…/configure.rs`, `apps.rs` | settings for the first start, applications from Flathub |
| `…/messages.rs` | every sentence a person can read, in Turkish and in English |
| `…/testing/` | a computer that exists only in memory, for the tests |
| `data/apps.json` | the applications the installer offers |

`data/apps.json`: `download` and `installed` are the bytes of the application itself. `needs` names
parts in `shared` that several applications use and that are loaded once; for the size of a
selection add every needed part one time.
