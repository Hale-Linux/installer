//! `hale-install probe`, `check` and `run`.

use std::fs::File;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::exit;

use hale_install::cancel::Cancel;
use hale_install::check::{self, Problem};
use hale_install::dry::Dry;
use hale_install::engine::Engine;
use hale_install::files::Files;
use hale_install::log::Log;
use hale_install::out::Out;
use hale_install::plan::Plan;
use hale_install::probe::{Machine, scan};
use hale_install::report::{LOG, Report};
use hale_install::run::{self, End};
use hale_install::runner::{Runner, System};
use hale_install::text::Text;
use hale_install::{messages, podman, seen, storage, target};
use rustix::fs::{FlockOperation, flock};

const STATE: &str = "/run/hale";
const LOCK: &str = "/run/hale/install.lock";
const USAGE: &str = "\
Puts Hale on a disk. Made for the installer's screens, see CONTRACTS.md, chapter 5.

  hale-install probe                      what this computer has, as JSON
  hale-install check < plan.json          is the plan complete and possible?
  hale-install run < plan.json            install; one JSON object per line
  hale-install run --dry-run < plan.json  only print the commands
";

fn main() {
    let mut args = std::env::args_os();
    let started_as = args.next();
    let args: Vec<String> = args.map(|a| a.to_string_lossy().into_owned()).collect();
    if podman::is_wanted(started_as.as_deref()) {
        exit(podman::answer(&args));
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let code = match words.as_slice() {
        ["probe"] => probe(),
        ["check"] => check(),
        ["run"] => install(false),
        ["run", "--dry-run"] => install(true),
        [target::COMMAND, ..] => {
            eprintln!("{}", target::enter(&args[1..]));
            1
        }
        ["--version" | "-V"] => {
            println!("hale-install {}", env!("CARGO_PKG_VERSION"));
            0
        }
        ["--help" | "-h"] => {
            print!("{USAGE}");
            0
        }
        _ => {
            eprint!("{USAGE}");
            2
        }
    };
    exit(code);
}

/// For commands that only look: nothing to log, nothing to stop.
fn looker() -> System {
    System { log: Log::none(), cancel: Cancel::default() }
}

fn probe() -> i32 {
    let (files, mut runner) = (Files::new("/"), looker());
    let machine = Machine::look(&files, &mut runner);
    if let Ok(blocks) = scan(&mut runner) {
        let _ = files.make_dir(STATE, 0o755);
        let _ = seen::remember(&files, &blocks);
    }
    print_json(&machine)
}

fn check() -> i32 {
    #[derive(serde::Serialize)]
    struct Answer {
        ok: bool,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        errors: Vec<Problem>,
    }
    let files = Files::new("/");
    let errors = match Plan::read(std::io::stdin().lock()) {
        Ok(plan) => {
            let mut errors = check::choices(&plan, &files);
            let machine = Machine::look_at_disks(&files, &mut looker());
            errors.extend(check::disk(&plan, &machine));
            errors
        }
        Err(why) => {
            eprintln!("{why}");
            vec![Problem::new("plan", messages::plan_unreadable())]
        }
    };
    print_json(&Answer { ok: errors.is_empty(), errors })
}

fn print_json(value: &impl serde::Serialize) -> i32 {
    let json = serde_json::to_string(value).unwrap_or_default();
    i32::from(writeln!(std::io::stdout(), "{json}").is_err())
}

fn install(dry: bool) -> i32 {
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));
    let (out, cancel, live) = (Out::new(std::io::stdout()), Cancel::default(), Files::new("/"));
    let mut report = Report::new(out.clone(), cancel.clone());
    let mut refuse = |text: &Text| {
        report.failed(text);
        End::Failed.code()
    };
    if !dry && !rustix::process::geteuid().is_root() {
        return refuse(&messages::not_root());
    }
    let Some(_lock) = lock(&live) else {
        return refuse(&messages::already_running());
    };
    let log = if dry { Ok(Log::none()) } else { new_log() };
    let Ok(log) = log else {
        return refuse(&messages::unexpected());
    };
    let plan = match Plan::read(std::io::stdin().lock()) {
        Ok(plan) => plan,
        Err(why) => {
            log.line(&why);
            return refuse(&messages::plan_unreadable());
        }
    };
    log.hide(plan.secrets());
    log.line(&format!("hale-install {}", env!("CARGO_PKG_VERSION")));
    if let Err(why) = cancel.on_signals() {
        log.line(&format!("signals: {why}"));
    }
    let for_panics = log.clone();
    std::panic::set_hook(Box::new(move |info| for_panics.line(&format!("PANIC: {info}"))));

    let system = System { log: log.clone(), cancel: cancel.clone() };
    let mut runner: Box<dyn Runner> = if dry {
        report = report.dry();
        Box::new(Dry { real: system, out: out.clone() })
    } else {
        Box::new(system)
    };
    let mut engine = Engine {
        files: if dry { live.clone().dry(out) } else { live.clone() },
        live,
        runner: runner.as_mut(),
        report,
        log,
        cancel,
        id: Box::new(new_id),
        dry,
    };
    let end = catch_unwind(AssertUnwindSafe(|| run::run(&mut engine, &plan)));
    end.unwrap_or_else(|_| {
        // A mistake in this program must not leave the disk open either.
        storage::abandon(&mut engine);
        engine.report.failed(&messages::unexpected());
        End::Failed
    })
    .code()
}

/// Two installations at once would destroy each other.
fn lock(live: &Files) -> Option<File> {
    let _ = live.make_dir(STATE, 0o755);
    let file = File::options().create(true).truncate(false).write(true).mode(0o600).open(LOCK);
    match file {
        Ok(file) => flock(&file, FlockOperation::NonBlockingLockExclusive).is_ok().then_some(file),
        // Only a dry run without rights gets here.
        Err(_) => File::open("/dev/null").ok(),
    }
}

fn new_log() -> std::io::Result<Log> {
    let _ = std::fs::remove_file(LOG);
    let file = File::options().create_new(true).append(true).mode(0o600).open(LOG)?;
    Ok(Log::to_file(file))
}

fn new_id() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/uuid")
        .map(|id| id.trim().to_owned())
        .expect("the kernel gives ids")
}
