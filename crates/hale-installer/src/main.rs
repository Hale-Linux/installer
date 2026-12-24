//! Shows the installer on the display. Runs on the installation medium as `hale-installer.service`.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use hale_install::files::Files;
use hale_installer::app::Installer;
use hale_installer::auto::Auto;
use hale_installer::real::Real;
use hale_ui::{Lang, Options, kms};

const USAGE: &str = "\
usage: hale-installer [OPTION]...
  --auto PLAN         install this plan (a file or an address) without asking anything
  --terminal N        the virtual terminal to use, instead of a free one
  --lang tr|en        the language of the first page
  --engine PROGRAM    instead of /usr/libexec/hale/hale-install
  --scale NUMBER      the size of everything, instead of what fits the monitor
  --still             nothing moves
Kernel arguments: hale.auto=PLAN, hale.auto.end=stay|restart|poweroff, locale.LANG=NAME";

struct Wanted {
    engine: PathBuf,
    auto: Option<Auto>,
    options: Options,
    setup: kms::Setup,
}

fn read(mut args: impl Iterator<Item = String>, kernel: &str) -> Result<Wanted, String> {
    let mut wanted = Wanted {
        engine: "/usr/libexec/hale/hale-install".into(),
        auto: Auto::from_kernel(kernel),
        options: Options { lang: language(kernel), ..Options::default() },
        // On this medium there is nothing behind the other terminals that anybody should meet, and
        // monitors stay in the mode the start screen chose.
        setup: kms::Setup {
            switch_keys: false,
            keep_mode: true,
            patience: Some(Duration::from_secs(60)),
            ..kms::Setup::default()
        },
    };
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--auto" => {
                let plan = value()?;
                let file = std::path::absolute(&plan).map_err(|e| e.to_string())?;
                let plan =
                    if plan.contains("://") { plan } else { file.to_string_lossy().into_owned() };
                wanted.auto =
                    Some(Auto::new(&plan, "").ok_or("--auto needs a file or a web address")?);
            }
            "--terminal" => {
                let number = value()?.parse().map_err(|_| "--terminal needs a number")?;
                wanted.setup.terminal = kms::Terminal::Number(number);
            }
            "--lang" => wanted.options.lang = Lang::from_locale(&value()?),
            "--engine" => wanted.engine = value()?.into(),
            "--scale" => {
                let scale = value()?.parse().ok().filter(|s| (0.5..=4.0).contains(s));
                wanted.setup.scale = Some(scale.ok_or("--scale needs a number from 0.5 to 4")?);
            }
            "--still" => wanted.options.still = true,
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(wanted)
}

/// Turkish unless the start menu says otherwise.
fn language(kernel: &str) -> Lang {
    let named = kernel.split_whitespace().rev().find_map(|word| word.strip_prefix("locale.LANG="));
    named.map_or(Lang::Tr, Lang::from_locale)
}

fn main() -> ExitCode {
    let kernel = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let wanted = match read(std::env::args().skip(1), &kernel) {
        Ok(wanted) => wanted,
        Err(why) => {
            eprintln!("hale-installer: {why}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let world = Arc::new(Real::new(wanted.engine));
    let mut app = Installer::new(world, Files::new("/"), wanted.options.lang);
    if let Some(auto) = wanted.auto {
        app = app.unattended(auto);
    }
    match kms::run(app, wanted.options, wanted.setup) {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        Err(why) => {
            eprintln!("hale-installer: no display: {why}");
            ExitCode::FAILURE
        }
    }
}
