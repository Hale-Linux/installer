//! Runs `hale-install run`: the plan goes in once, news come out line by line.
//!
//! The engine stops by itself when nobody reads its news any more, and it refuses to run twice. So
//! a crash of the screens never leaves an installation running that nobody can see.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use hale_ui::Secret;

use crate::world::{News, Tell};

/// Starts the engine and returns at once.
pub fn run(engine: PathBuf, plan: Secret, tell: Tell) {
    std::thread::spawn(move || {
        let ended = follow(&engine, &plan, &tell).unwrap_or_else(|why| {
            eprintln!("{}: {why}", engine.display());
            None
        });
        tell(News::Ended(ended));
    });
}

fn follow(engine: &Path, plan: &Secret, tell: &Tell) -> std::io::Result<Option<i32>> {
    let mut child =
        Command::new(engine).arg("run").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    // Dropping it closes the pipe, so the engine knows that the plan is complete. An engine that
    // refuses early does not read it; what it says then is more use than this error.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(plan.reveal().as_bytes());
    }
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines() {
            let line = line?;
            match serde_json::from_str(&line) {
                Ok(news) => tell(News::Line(news)),
                Err(why) => eprintln!("the engine said something strange: {why}"),
            }
        }
    }
    child.wait().map(|status| status.code())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    fn played(script: &str) -> Vec<News> {
        let dir = std::env::temp_dir().join(format!(
            "hale-engine-{}-{}",
            std::process::id(),
            script.len()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("engine");
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (to, from) = channel();
        run(program, Secret::new("the plan".into()), Box::new(move |news| to.send(news).unwrap()));
        let mut all = Vec::new();
        loop {
            let news = from.recv_timeout(Duration::from_secs(20)).unwrap();
            let last = matches!(news, News::Ended(_));
            all.push(news);
            if last {
                std::fs::remove_dir_all(&dir).unwrap();
                return all;
            }
        }
    }

    #[test]
    fn the_plan_goes_in_and_the_news_come_out() {
        let news = played(
            r#"[ "$1" = run ] || exit 9; plan=$(cat)
printf '{"step":"system","state":"progress","overall":0.5,"text":{"tr":"%s","en":""}}\n' "$plan"
echo not json
exit 3"#,
        );
        assert_eq!(news.len(), 2);
        assert!(
            matches!(&news[0], News::Line(line) if line.text.tr == "the plan" && line.overall == 0.5)
        );
        assert_eq!(news[1], News::Ended(Some(3)));
    }

    #[test]
    fn an_engine_that_is_not_there_is_no_mystery() {
        let (to, from) = channel();
        run(
            "/nonexistent/engine".into(),
            Secret::default(),
            Box::new(move |news| to.send(news).unwrap()),
        );
        assert_eq!(from.recv_timeout(Duration::from_secs(20)).unwrap(), News::Ended(None));
    }

    #[test]
    fn a_killed_engine_has_no_exit_code() {
        assert_eq!(played("kill -9 $$"), [News::Ended(None)]);
    }
}
