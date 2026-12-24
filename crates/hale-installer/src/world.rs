//! Everything the screens need from the outside. The pages know only this trait, so the tests can
//! play a computer that does not exist.

use hale_ui::{Portrait, Secret, Words};
use serde::{Deserialize, Serialize};

use crate::machine::Machine;

pub type Job = Box<dyn FnOnce() + Send>;

/// Gets what the engine says while it installs.
pub type Tell = Box<dyn Fn(News) + Send>;

/// Gets how signing in goes.
pub type TellSignIn = Box<dyn Fn(SignInNews) + Send>;

/// All calls may take long, so they run beside the screen.
pub trait World: Send + Sync + 'static {
    /// Does something beside the screen.
    fn spawn(&self, job: Job) {
        std::thread::spawn(job);
    }

    /// What this computer has. Takes some seconds.
    fn probe(&self) -> Result<Machine, String>;

    /// Which system is installed, and from where.
    fn image(&self) -> Image;

    /// Whether the internet has a newer system than the medium, which carries `image`. Ends after a
    /// while without an answer.
    fn newest(&self, image: &Image) -> Newest;

    /// Whether the medium has the program for signing in, and can run it.
    fn can_sign_in(&self) -> bool;

    /// Signs in to a subscription with a second device. `tell` gets the news until
    /// [`SignInNews::Done`] or [`SignInNews::Failed`]; dropping what comes back gives up.
    fn sign_in(&self, service: &str, tell: TellSignIn) -> Box<dyn Signing>;

    /// The networks around, and whether the internet can be reached already.
    fn around(&self) -> Around;

    /// Connects to a wireless network. `Ok(false)`: connected, but the internet is not there.
    fn join(&self, to: &Access) -> Result<bool, Refusal>;

    /// The time there, as `05:31`.
    fn clock(&self, zone: &str) -> Option<String>;

    /// Starts the installation and returns at once; `tell` gets the news until [`News::Ended`].
    fn install(&self, plan: Secret, tell: Tell);

    /// Writes the log to a USB stick and says to which one.
    fn save_log(&self) -> Result<String, Refusal>;

    /// A plan somebody prepared: a file, or an address on the network.
    fn fetch(&self, address: &str) -> Result<Secret, String>;

    /// The pictures a person can choose from.
    fn pictures(&self) -> Vec<Avatar>;

    /// What is done right now can wait until the first start: the engine goes on without it.
    fn skip(&self);

    /// Ends the live system.
    fn leave(&self, how: Leave);
}

/// A picture for a person, from `/usr/share/hale/avatars`.
#[derive(Clone, Debug)]
pub struct Avatar {
    /// What the plan calls it.
    pub name: String,
    pub words: Words,
    pub portrait: Portrait,
}

/// Where the system comes from, see `CONTRACTS.md`, chapter 5.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub insecure: bool,
    /// The system on the medium, for when `source` cannot be had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spare: Option<Spare>,
}

pub use hale_install::plan::Spare;

/// What the question for a newer system came to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Newest {
    /// This one, with so many bytes to download.
    Newer { image: Image, bytes: u64 },
    /// The medium has the newest.
    Same,
    /// Nobody could tell.
    #[default]
    Unknown,
}

impl Default for Image {
    fn default() -> Self {
        const PUBLISHED: &str = "ghcr.io/hale-linux/hale:45";
        Self {
            source: format!("docker://{PUBLISHED}"),
            target: PUBLISHED.into(),
            insecure: false,
            spare: None,
        }
    }
}

impl Image {
    /// The medium carries it: no internet is needed, and nothing is downloaded.
    #[must_use]
    pub fn is_here(&self) -> bool {
        hale_install::image::Reference::parse(&self.source).is_some_and(|r| r.is_here())
    }
}

/// A sign-in that is under way.
pub trait Signing: Send {
    /// What the page of the company showed at the end, for services that want it typed here.
    fn answer(&mut self, words: Secret);
}

pub use hale_install::plan::SignIn;

#[derive(Clone, Debug, PartialEq)]
pub enum SignInNews {
    Open(Door),
    /// Signed in, to this account.
    Done {
        account: String,
        state: SignIn,
    },
    /// The words may be empty.
    Failed(Words),
}

/// Where the person signs in with another device.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Door {
    pub url: String,
    /// What to type there, when there is something.
    pub code: Option<String>,
    /// The page shows something at the end that has to be typed here.
    pub paste: bool,
}

/// What a look around finds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    pub online: bool,
    pub cable: bool,
    /// There is something to receive wireless networks with.
    pub wifi: bool,
    /// The strongest first.
    pub networks: Vec<Net>,
    /// The one this computer is connected to.
    pub joined: Option<String>,
}

/// A wireless network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Net {
    pub name: String,
    /// 0 to 100.
    pub strength: u8,
    pub guard: Guard,
}

/// How a network is protected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Open,
    /// WPA with a password.
    Password,
    /// WPA3 alone.
    Newest,
    /// WEP: hardly a protection, but some old routers have nothing else.
    Old,
    /// Everybody has an account, as at universities.
    Account,
}

/// A network to connect to.
#[derive(Clone)]
pub struct Access {
    pub name: String,
    pub guard: Guard,
    pub password: Secret,
    /// It does not show itself, its name was typed.
    pub hidden: bool,
}

/// Why something did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    WrongPassword,
    OutOfReach,
    /// The network did not give this computer an address.
    NoAddress,
    /// There is no stick a file can be written to.
    NoStick,
    /// It is full or cannot be written to.
    StickRefused,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Restart,
    PowerOff,
}

/// One line of the engine.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Line {
    pub step: String,
    pub state: String,
    pub overall: f32,
    pub bytes: u64,
    pub total: u64,
    pub rate: u64,
    pub eta: u64,
    pub text: Words,
}

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Line(Line),
    /// The engine is gone, with this exit code. `None` when it was killed or never started.
    Ended(Option<i32>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_large_medium_needs_no_internet() {
        let here = Image {
            source: "docker://127.0.0.1:5000/hale-linux/hale:45".into(),
            ..Image::default()
        };
        assert!(here.is_here());
        assert!(!Image::default().is_here());
    }

    #[test]
    fn reads_the_lines_of_the_contract() {
        let text = r#"{"step":"system","state":"progress","overall":0.42,"bytes":5,"total":10,"rate":2,"eta":30,
            "text":{"tr":"Sistem indiriliyor","en":"Downloading the system"},"log":"/run/hale/install.log"}"#;
        let line: Line = serde_json::from_str(text).unwrap();
        assert_eq!(
            (line.step.as_str(), line.eta, &*line.text.tr),
            ("system", 30, "Sistem indiriliyor")
        );
    }
}
