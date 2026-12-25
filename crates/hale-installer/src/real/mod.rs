//! The real world: the engine, NetworkManager, disks.

mod air;
mod engine;
pub mod pictures;
mod signin;
mod stick;

use std::path::PathBuf;

use hale_install::cancel::Cancel;
use hale_install::files::Files;
use hale_install::log::Log;
use hale_install::runner::{Answer, Cmd, Runner, System};
use hale_ui::Secret;

use crate::machine::Machine;
use crate::world::{
    Access, Around, Avatar, Image, Leave, Newest, Refusal, Signing, Tell, TellSignIn, World,
};

/// Where the address of the system can stand, first one first.
const IMAGE: [&str; 2] = ["/run/hale/image.json", "/etc/hale/image.json"];
/// Nobody prepares a longer plan.
const MAX_PLAN: usize = 1 << 20;

pub struct Real {
    /// The program that does the work.
    engine: PathBuf,
    files: Files,
}

impl Real {
    #[must_use]
    pub fn new(engine: PathBuf) -> Self {
        Self { engine, files: Files::new("/") }
    }
}

/// Runs programs without writing down what they say.
fn runner() -> System {
    System { log: Log::none(), cancel: Cancel::default() }
}

/// Runs a program that only looks, and returns what it printed.
fn output(cmd: &Cmd) -> Option<String> {
    runner().call(cmd).ok().map(|Answer { text, .. }| text)
}

/// Puts a program there for a test, by way of another process. What this one has open for writing is
/// open too in whatever another test starts at that moment, and then the system refuses to run it.
#[cfg(test)]
fn put_program(path: &std::path::Path, text: &str) {
    let put = r#"printf %s "$2" >"$1" && chmod 755 "$1""#;
    let mut shell = std::process::Command::new("sh");
    assert!(shell.args(["-c", put, "sh"]).arg(path).arg(text).status().unwrap().success());
}

impl World for Real {
    fn probe(&self) -> Result<Machine, String> {
        let program = self.engine.to_string_lossy();
        let answer = runner().call(&Cmd::look(&program).arg("probe")).map_err(|e| e.to_string())?;
        serde_json::from_str(&answer.text).map_err(|e| format!("the answer of the engine: {e}"))
    }

    fn image(&self) -> Image {
        let found = IMAGE.iter().find_map(|path| {
            let text = self.files.read(path).ok()?;
            let image = serde_json::from_str(&text);
            if let Err(why) = &image {
                eprintln!("{path}: {why}");
            }
            image.ok()
        });
        found.unwrap_or_default()
    }

    fn newest(&self, image: &Image) -> Newest {
        let ask = || -> Result<Newest, String> {
            let question = serde_json::to_string(image).map_err(|e| e.to_string())?;
            let cmd = Cmd::look(&self.engine.to_string_lossy()).arg("newest").script(question);
            let answer = runner().call(&cmd).map_err(|e| e.to_string())?;
            serde_json::from_str(&answer.text).map_err(|e| e.to_string())
        };
        ask().unwrap_or_else(|why| {
            eprintln!("the question for a newer system: {why}");
            Newest::Unknown
        })
    }

    fn can_sign_in(&self) -> bool {
        signin::works(signin::PROGRAM.as_ref())
    }

    fn sign_in(&self, service: &str, tell: TellSignIn) -> Box<dyn Signing> {
        Box::new(signin::start(signin::PROGRAM.as_ref(), signin::PLACE.as_ref(), service, tell))
    }

    fn around(&self) -> Around {
        air::around(&self.files, &self.image())
    }

    fn join(&self, to: &Access) -> Result<bool, Refusal> {
        air::join(&self.files, to, &self.image())
    }

    fn clock(&self, zone: &str) -> Option<String> {
        // The leading colon: always a file, never a rule in the variable itself.
        let time = output(&Cmd::look("date").env("TZ", format!(":{zone}")).arg("+%H:%M"))?;
        let time = time.trim();
        (time.len() == 5).then(|| time.to_owned())
    }

    fn install(&self, plan: Secret, tell: Tell) {
        engine::run(self.engine.clone(), plan, tell);
    }

    fn save_log(&self) -> Result<String, Refusal> {
        stick::save(&self.files)
    }

    fn fetch(&self, address: &str) -> Result<Secret, String> {
        let text = if address.starts_with('/') {
            self.files.read(address).map_err(|e| format!("{address}: {e}"))?
        } else {
            // The network may still be on its way.
            let cmd = Cmd::look("curl").args(["--silent", "--show-error", "--fail", "--location"]);
            let cmd = cmd.args([
                "--retry",
                "30",
                "--retry-delay",
                "2",
                "--retry-all-errors",
                "--max-time",
                "30",
            ]);
            runner()
                .call(&cmd.args(["--max-filesize", &MAX_PLAN.to_string(), "--", address]))
                .map_err(|e| e.to_string())?
                .text
        };
        if text.len() > MAX_PLAN { Err("it is too long".into()) } else { Ok(Secret::new(text)) }
    }

    fn pictures(&self) -> Vec<Avatar> {
        pictures::read(pictures::PLACE.as_ref())
    }

    fn skip(&self) {
        if let Err(why) = runner().call(&Cmd::act(&self.engine.to_string_lossy()).arg("skip")) {
            eprintln!("skipping: {why}");
        }
    }

    fn leave(&self, how: Leave) {
        let verb = if how == Leave::Restart { "reboot" } else { "poweroff" };
        if let Err(why) = runner().call(&Cmd::act("systemctl").arg(verb)) {
            eprintln!("systemctl {verb}: {why}");
        }
    }
}
