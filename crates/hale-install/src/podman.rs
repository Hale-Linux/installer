//! `bootc install` insists on a `podman` and lets it prepare a store for container images that
//! come with a system. Hale has none of those and its small live system has no `podman`; there this
//! program stands in under that name. An empty store is prepared by leaving it empty.

/// Does the name this program was started with ask for it?
#[must_use]
pub fn is_wanted(started_as: Option<&std::ffi::OsStr>) -> bool {
    started_as
        .map(std::path::Path::new)
        .and_then(|path| path.file_name())
        .is_some_and(|name| name == "podman")
}

/// The exit code: only the two questions bootc has for an empty store are answered.
#[must_use]
pub fn answer(args: &[String]) -> i32 {
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            // These have a value.
            "--root" | "--runroot" | "--storage-opt" => _ = args.next(),
            option if option.starts_with('-') => {}
            word => words.push(word),
        }
    }
    if matches!(words.as_slice(), ["images"] | ["system", "info"]) {
        0
    } else {
        eprintln!("podman is not part of the installer: {}", words.join(" "));
        125
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn answers_only_what_bootc_needs() {
        let ask = |line: &str| {
            let args: Vec<String> = line.split(' ').map(Into::into).collect();
            answer(&args)
        };
        assert_eq!(ask("--root /run/bootc/storage --runroot /proc/self/fd/3 images"), 0);
        assert_eq!(ask("system info"), 0);
        assert_eq!(ask("--root /x --runroot /y pull quay.io/x"), 125);
        assert_eq!(ask("run -it x"), 125);
    }

    #[test]
    fn goes_by_the_name_it_was_started_with() {
        assert!(is_wanted(Some(OsStr::new("/run/hale/install/bin/podman"))));
        assert!(is_wanted(Some(OsStr::new("podman"))));
        assert!(!is_wanted(Some(OsStr::new("/usr/libexec/hale/hale-install"))));
        assert!(!is_wanted(None));
    }
}
