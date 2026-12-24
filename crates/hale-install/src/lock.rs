//! Whose turn it is with the disks.
//!
//! The screens may look at any time, also right before an installation or during one, for example to
//! learn whether there is a network. A look opens partitions for a moment and would be in the way.
//! So looks wait for each other, an installation waits for the look that is going on, and while it
//! runs nobody else looks.

use std::fs::File;
use std::os::unix::fs::OpenOptionsExt;

use rustix::fs::{FlockOperation, flock};
use rustix::io::retry_on_intr;

use crate::files::Files;

const STATE: &str = "/run/hale";
const INSTALL: &str = "/run/hale/install.lock";
const TURN: &str = "/run/hale/look.lock";

/// Held until it is dropped. There is nothing to hold for somebody without rights, who can only
/// check a plan or print the commands.
pub struct Lock {
    _file: Option<File>,
}

/// For looking at the disks. Nothing while an installation is running.
#[must_use]
pub fn to_look(live: &Files) -> Option<(Lock, Lock)> {
    let turn = take(live, TURN, FlockOperation::LockExclusive)?;
    let nobody_installs = take(live, INSTALL, FlockOperation::NonBlockingLockShared)?;
    // They are given back in this order: whoever gets the turn has to find the other one free.
    Some((nobody_installs, turn))
}

/// For an installation. Nothing when there is one already: two would destroy each other.
#[must_use]
pub fn to_install(live: &Files) -> Option<Lock> {
    let _turn = take(live, TURN, FlockOperation::LockExclusive)?;
    take(live, INSTALL, FlockOperation::NonBlockingLockExclusive)
}

fn take(live: &Files, path: &str, how: FlockOperation) -> Option<Lock> {
    let _ = live.make_dir(STATE, 0o755);
    let mut options = File::options();
    options.create(true).truncate(false).write(true).mode(0o600);
    let Ok(file) = options.open(live.at(path)) else {
        return Some(Lock { _file: None });
    };
    retry_on_intr(|| flock(&file, how)).ok().map(|()| Lock { _file: Some(file) })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;
    use crate::testing::Place;

    /// Other tests start programs at the same time, which hold copies of all files for a moment.
    fn soon<T>(mut lock: impl FnMut() -> Option<T>) -> T {
        for _ in 0..200 {
            if let Some(lock) = lock() {
                return lock;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the lock is never free");
    }

    #[test]
    fn a_look_hands_over_to_an_installation() {
        let place = Place::new();
        let files = place.files();
        for _ in 0..300 {
            let look = soon(|| to_look(&files));
            let root = files.at("/");
            let installation = std::thread::spawn(move || to_install(&Files::new(root)).is_some());
            std::thread::yield_now();
            drop(look);
            assert!(installation.join().unwrap(), "it was told that another one is running");
        }
    }

    #[test]
    fn an_installation_waits_for_a_look_and_then_has_the_disks_for_itself() {
        let place = Place::new();
        let files = place.files();
        let look = to_look(&files).unwrap();
        let (tell, told) = channel();
        let root = files.at("/");
        let installation = std::thread::spawn(move || {
            let lock = to_install(&Files::new(root));
            tell.send(lock.is_some()).unwrap();
            lock
        });
        assert!(told.recv_timeout(Duration::from_millis(200)).is_err(), "it did not wait");
        drop(look);
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(true));
        let lock = installation.join().unwrap();
        assert!(to_look(&files).is_none());
        assert!(to_install(&files).is_none());
        drop(lock);
        drop(soon(|| to_look(&files)));
        drop(soon(|| to_install(&files)));
    }
}
