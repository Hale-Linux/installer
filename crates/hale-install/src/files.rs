//! Files of the live system and of the new one, below a root that the tests can move.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::out::Out;

#[derive(Clone)]
pub struct Files {
    root: PathBuf,
    /// In a dry run nothing is written, only said.
    dry: Option<Out>,
}

impl Files {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into(), dry: None }
    }

    #[must_use]
    pub fn dry(mut self, out: Out) -> Self {
        self.dry = Some(out);
        self
    }

    /// Where an absolute path of the system really is.
    #[must_use]
    pub fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    #[must_use]
    pub fn exists(&self, path: &str) -> bool {
        self.at(path).exists()
    }

    #[must_use]
    pub fn is_file(&self, path: &str) -> bool {
        self.at(path).is_file()
    }

    pub fn read(&self, path: &str) -> io::Result<String> {
        fs::read_to_string(self.at(path))
    }

    /// The first line of a small file, such as those in `/sys`.
    #[must_use]
    pub fn line(&self, path: &str) -> Option<String> {
        let text = self.read(path).ok()?;
        Some(text.lines().next().unwrap_or_default().trim().to_owned())
    }

    /// The names in a directory, sorted; none when it does not exist.
    #[must_use]
    pub fn list(&self, path: &str) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.at(path)) else {
            return Vec::new();
        };
        let mut names: Vec<String> =
            entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
        names.sort();
        names
    }

    pub fn make_dir(&self, path: &str, mode: u32) -> io::Result<()> {
        if self.say(&format!("mkdir -p -m {mode:04o} {path}")) {
            return Ok(());
        }
        fs::DirBuilder::new().recursive(true).mode(mode).create(self.at(path))
    }

    /// Writes a whole file so that it is either the old or the new one, also after a power cut.
    pub fn write(&self, path: &str, content: &[u8], mode: u32) -> io::Result<()> {
        if self.say(&format!("write {path} ({mode:04o}, {} bytes)", content.len())) {
            return Ok(());
        }
        let place = self.at(path);
        let parent = place.parent().unwrap_or(Path::new("/"));
        let name = place.file_name().unwrap_or_default().to_string_lossy();
        let new = parent.join(format!(".{name}.new"));
        let _ = fs::remove_file(&new);
        let result = (|| {
            let mut file =
                fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&new)?;
            // The mode given above is reduced by the umask.
            file.set_permissions(fs::Permissions::from_mode(mode))?;
            file.write_all(content)?;
            file.sync_all()?;
            fs::rename(&new, &place)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&new);
        }
        result
    }

    /// Adds to a file in place, so that it keeps its owner and its label.
    pub fn append(&self, path: &str, content: &str) -> io::Result<()> {
        if self.say(&format!("append to {path}: {}", content.trim_end())) {
            return Ok(());
        }
        let mut file = fs::OpenOptions::new().append(true).create(true).open(self.at(path))?;
        file.write_all(content.as_bytes())?;
        file.sync_all()
    }

    pub fn remove(&self, path: &str) -> io::Result<()> {
        if self.say(&format!("rm {path}")) {
            return Ok(());
        }
        fs::remove_file(self.at(path))
    }

    pub fn remove_tree(&self, path: &str) -> io::Result<()> {
        if self.say(&format!("rm -r {path}")) {
            return Ok(());
        }
        fs::remove_dir_all(self.at(path))
    }

    /// Copies a directory of plain files, as on an EFI partition. Links are not followed.
    pub fn copy_tree(&self, from: &str, to: &str) -> io::Result<()> {
        if self.say(&format!("cp -r {from} {to}")) {
            return Ok(());
        }
        copy_tree(&self.at(from), &self.at(to), 0)
    }

    pub fn link(&self, target: &Path, path: &str) -> io::Result<()> {
        if self.say(&format!("ln -s {} {path}", target.display())) {
            return Ok(());
        }
        let place = self.at(path);
        let _ = fs::remove_file(&place);
        std::os::unix::fs::symlink(target, place)
    }

    /// In a dry run says what would happen and answers true.
    fn say(&self, what: &str) -> bool {
        self.dry.as_ref().is_some_and(|out| {
            out.line(&format!("# {what}"));
            true
        })
    }
}

fn copy_tree(from: &Path, to: &Path, depth: u8) -> io::Result<()> {
    if depth > 8 {
        return Err(io::Error::other("too many levels of directories"));
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (kind, target) = (entry.file_type()?, to.join(entry.file_name()));
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, depth + 1)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Place;

    fn mode(files: &Files, path: &str) -> u32 {
        fs::metadata(files.at(path)).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn writes_with_the_given_mode_and_leaves_nothing_behind() {
        let place = Place::new();
        let files = place.files();
        files.make_dir("/etc/hale", 0o755).unwrap();
        files.write("/etc/hale/a.json", b"one", 0o600).unwrap();
        files.write("/etc/hale/a.json", b"two", 0o600).unwrap();
        assert_eq!(files.read("/etc/hale/a.json").unwrap(), "two");
        assert_eq!(mode(&files, "/etc/hale/a.json"), 0o600);
        assert_eq!(files.list("/etc/hale"), ["a.json"]);
        assert!(files.write("/missing/a.json", b"x", 0o600).is_err());
    }

    #[test]
    fn a_dry_run_only_says_it() {
        let place = Place::new();
        let (out, said) = Out::memory();
        let files = place.files().dry(out);
        files.make_dir("/etc/hale", 0o755).unwrap();
        files.write("/etc/hale/a.json", b"one", 0o600).unwrap();
        assert!(!files.exists("/etc"));
        assert_eq!(
            said.text(),
            "# mkdir -p -m 0755 /etc/hale\n# write /etc/hale/a.json (0600, 3 bytes)\n"
        );
    }

    #[test]
    fn copies_files_but_not_links() {
        let place = Place::new();
        let files = place.files();
        files.make_dir("/a/b", 0o755).unwrap();
        files.write("/a/b/c", b"1", 0o644).unwrap();
        files.link(Path::new("/etc/passwd"), "/a/l").unwrap();
        files.copy_tree("/a", "/z").unwrap();
        assert_eq!(files.read("/z/b/c").unwrap(), "1");
        assert_eq!(files.list("/z"), ["b"]);
    }

    #[test]
    fn appends_in_place() {
        let place = Place::new();
        let files = place.files();
        files.make_dir("/etc", 0o755).unwrap();
        files.write("/etc/fstab", b"one\n", 0o644).unwrap();
        files.append("/etc/fstab", "two\n").unwrap();
        assert_eq!(files.read("/etc/fstab").unwrap(), "one\ntwo\n");
    }
}
