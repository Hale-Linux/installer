//! Runs `/usr/lib/memo/setup login`, which talks to the company while the person signs in on a phone.
//! What it leaves behind is as secret as a password: it lies in memory for a moment, and nothing the
//! program prints is written down.

use std::fs::{DirBuilder, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hale_ui::{Secret, Words};
use rustix::process::{Pid, Signal, kill_process};
use serde::Deserialize;

use crate::world::{Door, SignIn, SignInNews, Signing, TellSignIn};

pub const PROGRAM: &str = "/usr/lib/memo/setup";
/// In memory. Every sign-in gets a folder of its own below it.
pub const PLACE: &str = "/run/hale";
/// More than any sign-in needs, less than a plan may have.
const MOST: u64 = 256 << 10;

#[derive(Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
enum Line {
    Open(Door),
    Done {
        #[serde(default)]
        account: Option<String>,
    },
    Failed {
        #[serde(default)]
        text: Words,
    },
}

/// The program while it runs; `None` when it has ended or never started.
type Running = Arc<Mutex<Option<Pid>>>;

pub struct Login {
    running: Running,
    stdin: Option<ChildStdin>,
}

impl Signing for Login {
    fn answer(&mut self, words: Secret) {
        if let Some(stdin) = &mut self.stdin {
            // When it is gone, its last line says why.
            let _ = writeln!(stdin, "{}", words.reveal().trim());
        }
    }
}

impl Drop for Login {
    fn drop(&mut self) {
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pid) = *running {
            let _ = kill_process(pid, Signal::TERM);
        }
    }
}

/// Whether the program is on this medium and runs there. Without a question it only says how it is used.
pub fn works(program: &Path) -> bool {
    let quiet = Stdio::null;
    let end = Command::new(program).stdin(quiet()).stdout(quiet()).stderr(quiet()).status();
    // From 126 on it is not the program that speaks: something it needs is missing.
    let works = matches!(&end, Ok(end) if end.code().is_some_and(|code| code < 126));
    if !works {
        eprintln!(
            "signing in for Memo comes after the first login: {}: {end:?}",
            program.display()
        );
    }
    works
}

/// Starts the program and returns at once.
pub fn start(program: &Path, place: &Path, service: &str, tell: TellSignIn) -> Login {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let dir = place.join(format!("memo-sign-in-{}", COUNT.fetch_add(1, Ordering::Relaxed)));
    let refuse = |why: std::io::Error| {
        eprintln!("signing in for Memo: {why}");
        Login { running: Running::default(), stdin: None }
    };
    let made = std::fs::create_dir_all(place)
        .and_then(|()| remove(&dir))
        .and_then(|()| DirBuilder::new().mode(0o700).create(&dir));
    let child = made.and_then(|()| {
        Command::new(program)
            .args(["login", "--service", service, "--state"])
            .arg(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // It may name what must not stand in a journal.
            .stderr(Stdio::null())
            .spawn()
    });
    let mut child = match child {
        Ok(child) => child,
        Err(why) => {
            let _ = remove(&dir);
            tell(SignInNews::Failed(Words::default()));
            return refuse(why);
        }
    };
    let running: Running = Arc::new(Mutex::new(Pid::from_raw(child.id().cast_signed())));
    let login = Login { running: Arc::clone(&running), stdin: child.stdin.take() };
    let stdout = child.stdout.take();
    std::thread::spawn(move || {
        let news = stdout.map_or(SignInNews::Failed(Words::default()), |out| {
            follow(BufReader::new(out), &dir, &tell)
        });
        // As long as nobody waited for it the number belongs to this program.
        running.lock().unwrap_or_else(PoisonError::into_inner).take();
        let _ = child.wait();
        if let Err(why) = remove(&dir) {
            eprintln!("{}: {why}", dir.display());
        }
        tell(news);
    });
    login
}

/// Tells the way in, and returns how it ended.
fn follow(out: impl BufRead, dir: &Path, tell: &dyn Fn(SignInNews)) -> SignInNews {
    let mut end = SignInNews::Failed(Words::default());
    for line in out.lines() {
        let Ok(line) = line else { break };
        match serde_json::from_str(&line) {
            Ok(Line::Open(door)) if door.url.starts_with("https://") => {
                tell(SignInNews::Open(door));
            }
            Ok(Line::Open(_)) => eprintln!("signing in for Memo: an address without encryption"),
            Ok(Line::Done { account }) => {
                end = match read(&dir.join("sign-in.json")) {
                    Some(state) => SignInNews::Done { account: account.unwrap_or_default(), state },
                    None => SignInNews::Failed(Words::default()),
                };
            }
            Ok(Line::Failed { text }) => end = SignInNews::Failed(text),
            // Never what it said: that may be a secret.
            Err(_) => eprintln!("signing in for Memo: a line that nobody understands"),
        }
    }
    end
}

fn read(file: &PathBuf) -> Option<SignIn> {
    let mut text = zeroize::Zeroizing::new(String::new());
    let size = File::open(file).ok()?.take(MOST + 1).read_to_string(&mut text).ok()?;
    let state: SignIn = serde_json::from_str(&text).ok()?;
    (size as u64 <= MOST && state.is_object()).then_some(state)
}

fn remove(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    use super::*;

    const OPEN: &str = r#"echo '{"event":"open","url":"https://example.org/device","code":"ABCD-1234","paste":false,"expires":"2026-12-24T12:00:00Z"}'"#;

    struct Played {
        place: PathBuf,
        login: Login,
        news: Receiver<SignInNews>,
    }

    impl Played {
        fn new(name: &str, script: &str) -> Self {
            let place =
                std::env::temp_dir().join(format!("hale-signin-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&place).unwrap();
            let program = place.join("setup");
            std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let (to, news) = channel();
            let tell = Box::new(move |n| drop(to.send(n)));
            let login = start(&program, &place, "codex", tell);
            Self { place, login, news }
        }

        fn next(&self) -> SignInNews {
            self.news.recv_timeout(Duration::from_secs(20)).unwrap()
        }

        fn left(&self) -> usize {
            // Beside the program itself.
            std::fs::read_dir(&self.place).unwrap().count() - 1
        }
    }

    impl Drop for Played {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.place);
        }
    }

    #[test]
    fn signs_in_and_leaves_nothing_behind() {
        let played = Played::new(
            "done",
            &format!(
                r#"[ "$1 $2 $3 $4" = "login --service codex --state" ] || exit 2
[ "$(stat -c %a "$5")" = 700 ] || exit 3
{OPEN}
echo nonsense
echo '{{"files":["geheim"]}}' > "$5/sign-in.json"
echo '{{"event":"done","account":"ada@example.org"}}'"#
            ),
        );
        let door = Door {
            url: "https://example.org/device".into(),
            code: Some("ABCD-1234".into()),
            paste: false,
        };
        assert_eq!(played.next(), SignInNews::Open(door));
        let SignInNews::Done { account, state } = played.next() else { panic!("not signed in") };
        assert_eq!(account, "ada@example.org");
        assert_eq!(serde_json::to_string(&state).unwrap(), r#"{"files":["geheim"]}"#);
        assert_eq!(played.left(), 0);
    }

    #[test]
    fn hands_over_what_the_page_showed() {
        let mut played = Played::new(
            "paste",
            r#"echo '{"event":"open","url":"https://example.org/a","code":null,"paste":true}'
read -r code
echo "{\"code\":\"$code\"}" > "$5/sign-in.json"
echo '{"event":"done","account":null}'"#,
        );
        assert!(matches!(played.next(), SignInNews::Open(door) if door.paste));
        played.login.answer(Secret::new(" x-1#2 \n".into()));
        let SignInNews::Done { account, state } = played.next() else { panic!("not signed in") };
        assert_eq!(
            (account.as_str(), serde_json::to_string(&state).unwrap()),
            ("", r#"{"code":"x-1#2"}"#.into())
        );
    }

    #[test]
    fn giving_up_ends_the_program() {
        let mut played = Played::new("off", &format!("{OPEN}\nexec sleep 60"));
        assert!(matches!(played.next(), SignInNews::Open(_)));
        let gone = Login { running: Running::default(), stdin: None };
        drop(std::mem::replace(&mut played.login, gone));
        assert_eq!(played.next(), SignInNews::Failed(Words::default()));
        assert_eq!(played.left(), 0);
    }

    #[test]
    fn a_medium_that_cannot_do_it_is_noticed() {
        // As the real one does without a question: it runs, and ends with an error.
        assert!(works("/bin/false".as_ref()));
        assert!(!works("/nowhere/setup".as_ref()));
        let place = std::env::temp_dir().join(format!("hale-signin-{}-works", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        let program = place.join("setup");
        // The first is what the loader says when the medium lacks a library.
        for text in ["#!/bin/sh\nexit 127\n", "#!/nowhere/loader\n", "#!/bin/sh\nkill -9 $$\n"] {
            std::fs::write(&program, text).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(!works(&program), "{text}");
        }
        std::fs::remove_dir_all(&place).unwrap();
    }

    #[test]
    fn says_why_it_did_not_work() {
        let failed =
            r#"echo '{"event":"failed","text":{"tr":"Süre doldu.","en":"Too late."}}'; exit 1"#;
        let played = Played::new("late", failed);
        assert!(matches!(played.next(), SignInNews::Failed(why) if why.tr == "Süre doldu."));
        // Signed in, it says, but there is nothing.
        let played = Played::new("empty", r#"echo '{"event":"done","account":"x"}'"#);
        assert_eq!(played.next(), SignInNews::Failed(Words::default()));
        // A medium without this part of Memo.
        let (to, news) = channel();
        let place = std::env::temp_dir().join(format!("hale-signin-{}-none", std::process::id()));
        start("/nowhere/setup".as_ref(), &place, "codex", Box::new(move |n| to.send(n).unwrap()));
        assert_eq!(news.recv().unwrap(), SignInNews::Failed(Words::default()));
        std::fs::remove_dir_all(&place).unwrap();
    }
}
