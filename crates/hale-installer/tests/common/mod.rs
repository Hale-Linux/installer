//! A computer that does not exist, for playing the pages through.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use hale_install::files::Files;
use hale_installer::app::{Installer, Msg};
use hale_installer::auto::Auto;
use hale_installer::machine::{Disk, Gpu, Machine, Network, Part, Region};
use hale_installer::pages::{Page, work};
use hale_installer::world::{
    Access, Around, Avatar, Door, Guard, Image, Job, Leave, Line, Net, Newest, News, Refusal,
    SignInNews, Signing, Spare, Tell, TellSignIn, World,
};
use hale_ui::headless::Stage;
use hale_ui::{Code, Lang, Options, Portrait, Secret, Words, t};
use serde_json::Value;

/// What the pretend computer answers, and what it was asked to do.
pub struct Play {
    pub machine: Mutex<Result<Machine, String>>,
    pub around: Mutex<Around>,
    pub join: Mutex<Result<bool, Refusal>>,
    pub image: Image,
    pub newest: Mutex<Newest>,
    /// The medium has the program for signing in.
    pub signs_in: bool,
    /// Tells the screens how signing in goes.
    pub sign_in: Mutex<Option<TellSignIn>>,
    /// Which service was asked, what was typed, and `gone` when nobody wanted it any more.
    pub signing: Arc<Mutex<Vec<String>>>,
    pub log: Mutex<Result<String, Refusal>>,
    pub plan: Mutex<Result<String, String>>,
    pub joined: Mutex<Vec<(String, Guard, String, bool)>>,
    pub plans: Mutex<Vec<String>>,
    pub left: Mutex<Vec<Leave>>,
    /// The pictures on the medium.
    pub pictures: Vec<Avatar>,
    /// How often something was left for later.
    pub skipped: Mutex<u32>,
    tell: Mutex<Option<Tell>>,
}

/// The other device of the person.
struct Phone(Arc<Mutex<Vec<String>>>);

impl Signing for Phone {
    fn answer(&mut self, words: Secret) {
        self.0.lock().unwrap().push(words.reveal().into());
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.0.lock().unwrap().push("gone".into());
    }
}

impl World for Play {
    /// At once, so that nothing depends on the speed of the computer that runs the test.
    fn spawn(&self, job: Job) {
        job();
    }

    fn probe(&self) -> Result<Machine, String> {
        self.machine.lock().unwrap().clone()
    }

    fn image(&self) -> Image {
        self.image.clone()
    }

    fn newest(&self, _: &Image) -> Newest {
        self.newest.lock().unwrap().clone()
    }

    fn can_sign_in(&self) -> bool {
        self.signs_in
    }

    fn sign_in(&self, service: &str, tell: TellSignIn) -> Box<dyn Signing> {
        self.signing.lock().unwrap().push(service.into());
        *self.sign_in.lock().unwrap() = Some(tell);
        Box::new(Phone(Arc::clone(&self.signing)))
    }

    fn around(&self) -> Around {
        self.around.lock().unwrap().clone()
    }

    fn join(&self, to: &Access) -> Result<bool, Refusal> {
        self.joined.lock().unwrap().push((
            to.name.clone(),
            to.guard,
            to.password.reveal().into(),
            to.hidden,
        ));
        let answer = *self.join.lock().unwrap();
        let mut around = self.around.lock().unwrap();
        around.online = answer == Ok(true);
        around.joined = answer.is_ok().then(|| to.name.clone());
        answer
    }

    fn clock(&self, zone: &str) -> Option<String> {
        Some(if zone == "Europe/Istanbul" { "05:31" } else { "03:31" }.into())
    }

    fn install(&self, plan: Secret, tell: Tell) {
        self.plans.lock().unwrap().push(plan.reveal().into());
        *self.tell.lock().unwrap() = Some(tell);
    }

    fn save_log(&self) -> Result<String, Refusal> {
        self.log.lock().unwrap().clone()
    }

    fn fetch(&self, _: &str) -> Result<Secret, String> {
        self.plan.lock().unwrap().clone().map(Secret::new)
    }

    fn pictures(&self) -> Vec<Avatar> {
        self.pictures.clone()
    }

    fn skip(&self) {
        *self.skipped.lock().unwrap() += 1;
    }

    fn leave(&self, how: Leave) {
        self.left.lock().unwrap().push(how);
    }
}

pub fn part(path: &str, size: u64, fs: &str, label: &str, os: &str) -> Part {
    Part { path: path.into(), size, fs: fs.into(), label: label.into(), os: os.into() }
}

const GB: u64 = 1_000_000_000;

/// An empty disk in a new laptop that is connected already.
pub fn empty_disk() -> Disk {
    Disk {
        path: "/dev/nvme0n1".into(),
        mark: "mark-of-samsung".into(),
        serial: "S5GXNF0R912345K".into(),
        model: "Samsung SSD 980 PRO 1TB".into(),
        size: 1000 * GB,
        usable: true,
        ..Disk::default()
    }
}

/// Windows with room beside it.
pub fn windows_disk() -> Disk {
    Disk {
        path: "/dev/nvme0n1".into(),
        mark: "mark-of-windows".into(),
        serial: "23185F800123".into(),
        model: "WD_BLACK SN850X 1000GB".into(),
        size: 1000 * GB,
        usable: true,
        parts: vec![
            part("/dev/nvme0n1p1", GB / 5, "vfat", "SYSTEM", ""),
            part("/dev/nvme0n1p2", GB / 60, "", "", ""),
            part("/dev/nvme0n1p3", 420 * GB, "ntfs", "", "Windows 11"),
            part("/dev/nvme0n1p4", 200 * GB, "ntfs", "Belgeler", ""),
            part("/dev/nvme0n1p5", GB, "ntfs", "", ""),
        ],
        free: vec![Region { start: 621 * GB, size: 378 * GB }],
        ..Disk::default()
    }
}

/// The sixteen pictures of Hale. The repository `brand` paints them; here each is the same tulip, unless
/// `HALE_AVATARS` says where the real ones are.
pub fn pictures() -> Vec<Avatar> {
    if let Some(place) = std::env::var_os("HALE_AVATARS") {
        return hale_installer::real::pictures::read(place.as_ref());
    }
    let portrait = Portrait::decode(include_bytes!("../lale.png")).unwrap();
    let words = [("Tutulma", "Eclipse"), ("Balon", "Balloon"), ("Orman", "Forest")];
    (0..16)
        .map(|n| {
            let words = words.get(n).copied().unwrap_or(("Lale", "Tulip"));
            let name = format!("resim-{n}");
            Avatar { name, words: t(words.0, words.1), portrait: portrait.clone() }
        })
        .collect()
}

/// The second one of the same kind. The engine never gives two disks the same mark.
pub fn second_disk() -> Disk {
    Disk {
        path: "/dev/nvme1n1".into(),
        mark: "mark-of-the-second".into(),
        serial: "S5GXNF0R912977E".into(),
        ..empty_disk()
    }
}

/// What the engine says at the very end.
pub fn finished() -> Words {
    let said = hale_install::messages::finished();
    t(said.tr, said.en)
}

/// The stick the medium is on.
pub fn stick() -> Disk {
    Disk {
        path: "/dev/sda".into(),
        model: "SanDisk Ultra".into(),
        size: 32 * GB,
        removable: true,
        why_not: Some(t(
            "Kurulum bu diskten çalışıyor.",
            "The installer is running from this disk.",
        )),
        ..Disk::default()
    }
}

/// Somebody's archive, without partitions.
pub fn archive() -> Disk {
    Disk {
        path: "/dev/sdb".into(),
        model: "Seagate Barracuda ST4000DM004".into(),
        size: 4000 * GB,
        usable: true,
        parts: vec![part("/dev/sdb", 4000 * GB, "ext4", "Arşiv", "")],
        ..Disk::default()
    }
}

pub fn laptop(disks: Vec<Disk>) -> Machine {
    Machine {
        firmware: "uefi".into(),
        secure_boot: true,
        memory_mb: 15_700,
        cpu: "AMD Ryzen 7 7840U".into(),
        gpus: vec![Gpu { vendor: "AMD".into(), name: "Radeon 780M Graphics".into() }],
        battery: true,
        network: Network { online: true, wired: false, wifi: true },
        disks,
    }
}

pub fn air() -> Around {
    let net = |name: &str, strength, guard| Net { name: name.into(), strength, guard };
    Around {
        wifi: true,
        networks: vec![
            net("Işıl’ın evi", 92, Guard::Password),
            net("TurkTelekom_T5G4K", 71, Guard::Password),
            net("Kafe Çınar", 55, Guard::Open),
            net("eduroam", 48, Guard::Account),
            net("SUPERONLINE_WiFi_2481", 22, Guard::Newest),
        ],
        ..Around::default()
    }
}

impl Play {
    pub fn new(machine: Machine) -> Self {
        Self {
            around: Mutex::new(Around { online: machine.network.online, ..air() }),
            machine: Mutex::new(Ok(machine)),
            join: Mutex::new(Ok(true)),
            image: Image::default(),
            newest: Mutex::default(),
            signs_in: true,
            sign_in: Mutex::default(),
            signing: Arc::default(),
            log: Mutex::new(Ok("DISKIM".into())),
            plan: Mutex::new(Err("none".into())),
            joined: Mutex::default(),
            plans: Mutex::default(),
            left: Mutex::default(),
            pictures: pictures(),
            skipped: Mutex::default(),
            tell: Mutex::default(),
        }
    }

    /// The large medium carries the system.
    pub fn with_image(mut self) -> Self {
        self.image = Image {
            source: "docker://127.0.0.1:5000/hale-linux/hale:45".into(),
            target: "ghcr.io/hale-linux/hale:45".into(),
            insecure: true,
            spare: None,
        };
        self
    }

    /// The large medium, and the internet has a newer system.
    pub fn with_newer(self) -> Self {
        let play = self.with_image();
        *play.newest.lock().unwrap() = Newest::Newer {
            image: Image {
                source: format!("docker://ghcr.io/hale-linux/hale@sha256:{}", "ab".repeat(32)),
                insecure: false,
                spare: Some(Spare { source: play.image.source.clone(), insecure: true }),
                ..play.image.clone()
            },
            bytes: 1_450_000_000,
        };
        play
    }

    /// A medium that was made without the program for signing in.
    pub fn without_sign_in(self) -> Self {
        Self { signs_in: false, ..self }
    }

    pub fn offline(self) -> Self {
        self.machine.lock().unwrap().as_mut().unwrap().network.online = false;
        self.around.lock().unwrap().online = false;
        self
    }
}

/// The installer on a screen in memory.
pub struct Scene {
    pub world: Arc<Play>,
    pub stage: Stage<Installer>,
}

impl Scene {
    pub fn new(world: Play, lang: Lang, size: (u32, u32, f32)) -> Self {
        Self::with(world, lang, size, |app| app)
    }

    /// Nobody sits here: the plan and the end come with the kernel arguments.
    pub fn unattended(world: Play, arguments: &str) -> Self {
        let auto = Auto::from_kernel(arguments).unwrap();
        Self::with(world, Lang::Tr, (1024, 768, 1.0), |app| app.unattended(auto))
    }

    fn with(
        world: Play,
        lang: Lang,
        (width, height, scale): (u32, u32, f32),
        change: impl FnOnce(Installer) -> Installer,
    ) -> Self {
        let world = Arc::new(world);
        let app = change(Installer::new(world.clone(), nowhere(), lang));
        let mut stage = Stage::new(
            app,
            width,
            height,
            scale,
            Options { lang, still: true, ..Options::default() },
        );
        stage.advance(600.0);
        Self { world, stage }
    }

    pub fn small(world: Play) -> Self {
        Self::new(world, Lang::Tr, (1024, 768, 1.0))
    }

    pub fn press(&mut self, code: Code) -> &mut Self {
        self.stage.press(code);
        self.stage.advance(500.0);
        self
    }

    pub fn times(&mut self, code: Code, times: usize) -> &mut Self {
        for _ in 0..times {
            self.press(code);
        }
        self
    }

    pub fn write(&mut self, text: &str) -> &mut Self {
        self.stage.write(text);
        self.stage.advance(300.0);
        self
    }

    pub fn click(&mut self, id: &str) -> &mut Self {
        assert!(self.stage.click(id), "{id} is not on the page: {:?}", self.stage.words());
        self.stage.advance(500.0);
        self
    }

    pub fn send(&mut self, msg: Msg) -> &mut Self {
        self.stage.engine().send(msg);
        self.stage.advance(500.0);
        self
    }

    pub fn enter(&mut self) -> &mut Self {
        self.press(Code::Enter)
    }

    /// What the program that signs in says.
    pub fn hears(&mut self, news: SignInNews) -> &mut Self {
        self.world.sign_in.lock().unwrap().as_ref().expect("nobody signs in")(news);
        self.stage.advance(500.0);
        self
    }

    /// The way to sign in as a company gives it out.
    pub fn door(&mut self) -> &mut Self {
        self.hears(SignInNews::Open(Door {
            url: "https://auth.openai.com/codex/device".into(),
            code: Some("7KQD-M4XRP".into()),
            paste: false,
        }))
    }

    pub fn signed_in(&mut self) -> &mut Self {
        let state = serde_json::from_str(r#"{"files": ["geheimes-zeichen"]}"#).unwrap();
        self.hears(SignInNews::Done { account: "isil@example.org".into(), state })
    }

    /// Fills in the page about the person.
    pub fn person(&mut self) -> &mut Self {
        self.write("Işıl Güneş").enter().write("mavi kapı").enter().write("mavi kapı").enter()
    }

    /// Goes on with the default answers until this page is there.
    #[track_caller]
    pub fn to(&mut self, page: Page) -> &mut Self {
        for _ in 0..14 {
            match self.stage.app().page {
                here if here == page => return self,
                Page::Person if self.stage.app().person.full_name.is_empty() => self.person(),
                Page::Person => self.click("action"),
                _ => self.enter(),
            };
        }
        panic!("{page:?} never came: {:?}", self.stage.words());
    }

    /// From the first page to the summary with the default answers.
    pub fn up_to_the_summary(&mut self) -> &mut Self {
        self.to(Page::Summary)
    }

    pub fn hold(&mut self, ms: f64) -> &mut Self {
        self.stage.hold(Code::Enter);
        self.stage.advance(ms);
        self
    }

    pub fn start(&mut self) -> &mut Self {
        self.up_to_the_summary().hold(2100.0);
        self.stage.release(Code::Enter);
        self.stage.advance(500.0);
        self
    }

    /// A line of the engine.
    pub fn news(&mut self, step: &str, state: &str, overall: f32, text: Words) -> &mut Self {
        self.line(Line { step: step.into(), state: state.into(), overall, text, ..Line::default() })
    }

    pub fn line(&mut self, line: Line) -> &mut Self {
        self.send(Msg::Work(work::Msg::News(News::Line(line))))
    }

    pub fn ended(&mut self, code: Option<i32>) -> &mut Self {
        self.send(Msg::Work(work::Msg::News(News::Ended(code))))
    }

    /// The plan the engine got.
    pub fn plan(&self) -> Value {
        let plans = self.world.plans.lock().unwrap();
        serde_json::from_str(plans.last().expect("the engine was not started")).unwrap()
    }

    #[track_caller]
    pub fn shows(&mut self, text: &str) -> &mut Self {
        assert!(self.stage.shows(text), "“{text}” is not on the page: {:?}", self.stage.words());
        self
    }

    #[track_caller]
    pub fn hides(&mut self, text: &str) -> &mut Self {
        assert!(!self.stage.shows(text), "“{text}” is on the page");
        self
    }
}

/// A folder with nothing in it: the checks find no names that are taken.
pub fn nowhere() -> Files {
    Files::new("/nonexistent")
}
