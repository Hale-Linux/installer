//! Runs a program inside the new system before it has ever been started.
//!
//! The mounts it needs live in a namespace of their own and vanish with the program, so nothing
//! has to be taken down afterwards, also when it is killed.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use rustix::mount::{
    MountFlags, MountPropagationFlags, mount, mount_bind, mount_bind_recursive, mount_change,
};
use rustix::process::{chdir, chroot};

use crate::runner::{Cmd, PATH};
use crate::storage::TARGET;

/// The name of the hidden command of this program.
pub const COMMAND: &str = "in-target";
/// The new system may be a year newer than this medium. When one of its programs never ends, that
/// must not be the end of the installation; a slow disk gets all the time it needs.
pub const PATIENCE: Duration = Duration::from_secs(1800);
const STATEROOT: &str = "ostree/deploy/default";

/// Prepares a command for the new system. `deployment` is its root directory. With `esp` that EFI
/// partition is mounted at `/boot/efi`, whichever others the computer has.
#[must_use]
pub fn command(deployment: &str, esp: Option<&str>) -> Cmd {
    let own = std::env::current_exe().map_or_else(
        |_| "/usr/libexec/hale/hale-install".into(),
        |path| path.to_string_lossy().into_owned(),
    );
    Cmd::act("unshare")
        .within(PATIENCE)
        .args(["--mount", "--propagation", "private", &own, COMMAND])
        .args([deployment, esp.unwrap_or("-"), "--"])
}

/// The other side of [`command`]: only returns when something is wrong.
pub fn enter(args: &[String]) -> String {
    let [root, esp, dashes, program, args @ ..] = args else {
        return "usage: in-target ROOT ESP|- -- PROGRAM ARGUMENTS…".into();
    };
    if dashes != "--" || !root.starts_with(TARGET) {
        return "in-target works only below the new system".into();
    }
    if let Err(why) = prepare(root, esp) {
        return why;
    }
    let error = Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", PATH)
        .env("LC_ALL", "C.UTF-8")
        // Memory of the live system: nothing of it stays on the new disk.
        .env("TMPDIR", "/run")
        .exec();
    format!("{program}: {error}")
}

fn prepare(root: &str, esp: &str) -> Result<(), String> {
    let namespace = |who: &str| std::fs::read_link(format!("/proc/{who}/ns/mnt"));
    if !matches!((namespace("self"), namespace("1")), (Ok(own), Ok(first)) if own != first) {
        return Err("in-target needs a mount namespace of its own".into());
    }
    let step = |what: &str, result: rustix::io::Result<()>| {
        result.map_err(|e| format!("mounting {what} in the new system: {e}"))
    };
    let at = |path: &str| format!("{root}/{path}");
    step(
        "nothing",
        mount_change("/", MountPropagationFlags::PRIVATE | MountPropagationFlags::REC),
    )?;
    // Programs inside look for the mount that is their root, so there has to be one.
    step("/", mount_bind_recursive(root, root))?;
    step("/proc", mount("proc", at("proc"), "proc", MountFlags::empty(), None))?;
    for path in ["dev", "sys", "run"] {
        step(path, mount_bind_recursive(format!("/{path}"), at(path)))?;
    }
    step("/boot", mount_bind(format!("{TARGET}/boot"), at("boot")))?;
    step("/sysroot", mount_bind_recursive(TARGET, at("sysroot")))?;
    step("/var", mount_bind_recursive(format!("{TARGET}/{STATEROOT}/var"), at("var")))?;
    if esp != "-" {
        let point = at("boot/efi");
        std::fs::create_dir_all(Path::new(&point)).map_err(|e| format!("{point}: {e}"))?;
        let flags = MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC;
        let options = Some(c"umask=0077");
        step("/boot/efi", mount(esp, point, "vfat", flags, options))?;
    }
    step("the new root", chroot(root).and_then(|()| chdir("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_reads_well() {
        let deployment = format!("{TARGET}/ostree/deploy/default/deploy/abc.0");
        let line = command(&deployment, Some("/dev/sda1")).arg("true").to_string();
        assert!(line.starts_with("unshare --mount --propagation private "), "{line}");
        assert!(line.ends_with(&format!(" in-target {deployment} /dev/sda1 -- true")), "{line}");
        assert!(command(&deployment, None).to_string().ends_with(" - --"));
        assert_eq!(command(&deployment, None).limit, Some(PATIENCE));
    }

    #[test]
    fn refuses_to_work_anywhere_else() {
        let enter = |line: &str| {
            let args: Vec<String> = line.split(' ').map(Into::into).collect();
            super::enter(&args)
        };
        assert!(enter("/ - -- true").contains("only below the new system"));
        assert!(enter("/etc").contains("usage"));
        // The tests run in the namespace of everybody else.
        let inside = enter("/run/hale/install/target/x - -- true");
        assert!(!inside.contains("true:"), "{inside}");
    }
}
